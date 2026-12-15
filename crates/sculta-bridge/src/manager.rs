use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowStateInfo {
    pub hwnd: u64,
    pub visible: bool,
    pub minimized: bool,
    pub maximized: bool,
    pub fullscreen: bool,
    pub focused: bool,
    pub foreground_hwnd: u64,
    pub foreground_pid: u32,
    /// [left, top, right, bottom] in screen coordinates
    pub window_rect: [i32; 4],
    /// [width, height] in physical client pixels
    pub client_size: [u32; 2],
    pub title: String,
    pub render_ready: bool,
    pub rendered_frame_count: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct InstanceRecord {
    pub instance_id: String,
    pub pid: u32,
    pub hwnd: u64,
    pub port: u16,
    pub host: String,
    pub session_token: String,
    pub project_name: String,
    pub project_path: Option<String>,
    pub vfx_path: Option<String>,
    pub window_title: String,
    pub window_state: WindowStateInfo,
    pub workspace: String,
    pub show_home: bool,
    pub unsaved_changes: bool,
    pub started_at_ms: u64,
    pub last_active_ms: u64,
    pub version: String,
    pub api_version: u32,
    pub capabilities: Vec<String>,
}

impl Default for InstanceRecord {
    fn default() -> Self {
        let pid = std::process::id();
        let now = now_ms();
        Self {
            instance_id: generate_instance_id(pid),
            pid,
            hwnd: 0,
            port: 8787,
            host: "127.0.0.1".to_string(),
            session_token: generate_session_token(),
            project_name: "Cena Inicial".to_string(),
            project_path: None,
            vfx_path: None,
            window_title: "Sculta Studio — Engine 3D Nativo".to_string(),
            window_state: WindowStateInfo::default(),
            workspace: "Modelagem".to_string(),
            show_home: false,
            unsaved_changes: false,
            started_at_ms: now,
            last_active_ms: now,
            version: "0.4.0".to_string(),
            api_version: 2,
            capabilities: Vec::new(),
        }
    }
}

impl InstanceRecord {
    /// Returns public identity metadata safe for unauthenticated localhost discovery
    /// and MCP tool outputs (explicitly omits `session_token`).
    pub fn public_identity(&self) -> Value {
        json!({
            "ok": true,
            "studio": "ScultaStudio",
            "version": self.version,
            "api_version": self.api_version,
            "instance_id": self.instance_id,
            "pid": self.pid,
            "hwnd": self.hwnd,
            "port": self.port,
            "host": self.host,
            "project_name": self.project_name,
            "project_path": self.project_path,
            "vfx_path": self.vfx_path,
            "window_title": self.window_title,
            "window_state": self.window_state,
            "workspace": self.workspace,
            "show_home": self.show_home,
            "unsaved_changes": self.unsaved_changes,
            "started_at_ms": self.started_at_ms,
            "last_active_ms": self.last_active_ms,
            "auth_required": true,
            "capabilities": self.capabilities,
        })
    }

    /// Compact instance summary attached to action responses.
    pub fn compact_meta(&self) -> Value {
        json!({
            "instance_id": self.instance_id,
            "pid": self.pid,
            "hwnd": self.hwnd,
            "port": self.port,
            "project_name": self.project_name,
            "project_path": self.project_path,
            "workspace": self.workspace,
            "visible": self.window_state.visible,
            "minimized": self.window_state.minimized,
            "focused": self.window_state.focused,
        })
    }
}

#[derive(Clone, Debug)]
pub struct StudioInstanceManager {
    registry_dir: PathBuf,
}

impl Default for StudioInstanceManager {
    fn default() -> Self {
        Self {
            registry_dir: default_registry_dir(),
        }
    }
}

impl StudioInstanceManager {
    pub fn with_dir(dir: impl Into<PathBuf>) -> Self {
        Self {
            registry_dir: dir.into(),
        }
    }

    pub fn registry_dir(&self) -> &Path {
        &self.registry_dir
    }

    pub fn register_or_update(&self, rec: &InstanceRecord) -> Result<()> {
        fs::create_dir_all(&self.registry_dir)?;
        let safe_id: String = rec
            .instance_id
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .collect();
        let target = self.registry_dir.join(format!("{safe_id}.json"));
        let tmp = self.registry_dir.join(format!("{safe_id}.{}.tmp", std::process::id()));
        let bytes = serde_json::to_vec_pretty(rec)?;
        fs::write(&tmp, &bytes)?;
        if target.exists() {
            let _ = fs::remove_file(&target);
        }
        fs::rename(&tmp, &target)?;
        Ok(())
    }

    pub fn unregister(&self, instance_id: &str) {
        let safe_id: String = instance_id
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .collect();
        let target = self.registry_dir.join(format!("{safe_id}.json"));
        let _ = fs::remove_file(target);
    }

    /// Removes stale registry files whose PIDs are no longer running and returns removed IDs.
    pub fn prune_stale(&self) -> Vec<String> {
        let mut removed = Vec::new();
        let Ok(entries) = fs::read_dir(&self.registry_dir) else {
            return removed;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
            if ext == "tmp" {
                let _ = fs::remove_file(&path);
                continue;
            }
            if ext != "json" {
                continue;
            }
            let Ok(raw) = fs::read_to_string(&path) else {
                let _ = fs::remove_file(&path);
                continue;
            };
            let Ok(rec) = serde_json::from_str::<InstanceRecord>(&raw) else {
                let _ = fs::remove_file(&path);
                continue;
            };
            if !is_pid_alive(rec.pid) {
                removed.push(rec.instance_id.clone());
                let _ = fs::remove_file(&path);
            }
        }
        removed
    }

    pub fn list_live(&self) -> Vec<InstanceRecord> {
        self.prune_stale();
        let mut out = Vec::new();
        let Ok(entries) = fs::read_dir(&self.registry_dir) else {
            return out;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            if let Ok(raw) = fs::read_to_string(&path) {
                if let Ok(rec) = serde_json::from_str::<InstanceRecord>(&raw) {
                    if is_pid_alive(rec.pid) {
                        out.push(rec);
                    }
                }
            }
        }
        out.sort_by(|a, b| b.last_active_ms.cmp(&a.last_active_ms));
        out
    }
}

pub fn default_registry_dir() -> PathBuf {
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let trimmed = local.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed).join("ScultaStudio").join("instances");
        }
    }
    std::env::temp_dir().join("ScultaStudio").join("instances")
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn generate_instance_id(pid: u32) -> String {
    let mut bytes = [0u8; 4];
    fill_random_bytes(&mut bytes);
    format!(
        "st-{}-{:02x}{:02x}{:02x}{:02x}",
        pid, bytes[0], bytes[1], bytes[2], bytes[3]
    )
}

pub fn generate_session_token() -> String {
    let mut bytes = [0u8; 32];
    fill_random_bytes(&mut bytes);
    let mut out = String::with_capacity(64);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

#[cfg(windows)]
fn fill_random_bytes(dst: &mut [u8]) {
    #[link(name = "bcrypt")]
    extern "system" {
        fn BCryptGenRandom(
            h_algorithm: *mut core::ffi::c_void,
            pb_buffer: *mut u8,
            cb_buffer: u32,
            dw_flags: u32,
        ) -> i32;
    }
    const BCRYPT_USE_SYSTEM_PREFERRED_RNG: u32 = 0x0000_0002;
    let status = unsafe {
        BCryptGenRandom(
            std::ptr::null_mut(),
            dst.as_mut_ptr(),
            dst.len() as u32,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        )
    };
    if status != 0 {
        fallback_random_bytes(dst);
    }
}

#[cfg(not(windows))]
fn fill_random_bytes(dst: &mut [u8]) {
    fallback_random_bytes(dst);
}

fn fallback_random_bytes(dst: &mut [u8]) {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(1);
    let mut x = (now_ms() ^ ((std::process::id() as u64) << 16))
        .wrapping_add(COUNTER.fetch_add(0x9E37_79B9_7F4A_7C15, Ordering::Relaxed));
    for chunk in dst.chunks_mut(8) {
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        let v = x.wrapping_mul(0x2545_F491_4F6C_DD1D).to_le_bytes();
        for (i, b) in chunk.iter_mut().enumerate() {
            *b = v[i];
        }
    }
}

#[cfg(windows)]
pub fn is_pid_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    if pid == std::process::id() {
        return true;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn OpenProcess(dw_desired_access: u32, b_inherit_handle: i32, dw_process_id: u32) -> *mut core::ffi::c_void;
        fn GetExitCodeProcess(h_process: *mut core::ffi::c_void, lp_exit_code: *mut u32) -> i32;
        fn CloseHandle(h_object: *mut core::ffi::c_void) -> i32;
    }
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const STILL_ACTIVE: u32 = 259;
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return false;
        }
        let mut code: u32 = 0;
        let ok = GetExitCodeProcess(handle, &mut code);
        CloseHandle(handle);
        ok != 0 && code == STILL_ACTIVE
    }
}

#[cfg(not(windows))]
pub fn is_pid_alive(pid: u32) -> bool {
    pid > 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_and_instance_id_are_unique() {
        let t1 = generate_session_token();
        let t2 = generate_session_token();
        assert_eq!(t1.len(), 64);
        assert_ne!(t1, t2);
        let id1 = generate_instance_id(std::process::id());
        let id2 = generate_instance_id(std::process::id());
        assert!(id1.starts_with("st-"));
        assert_ne!(id1, id2);
    }

    #[test]
    fn registry_crud_and_stale_prune() {
        let dir = std::env::temp_dir().join(format!("sculta_mgr_test_{}", generate_session_token()));
        let mgr = StudioInstanceManager::with_dir(&dir);

        let mut live_rec = InstanceRecord::default();
        live_rec.port = 8791;
        live_rec.project_name = "VacaSaturno".to_string();
        mgr.register_or_update(&live_rec).unwrap();

        let mut dead_rec = InstanceRecord::default();
        dead_rec.instance_id = "st-99999999-deadbeef".to_string();
        dead_rec.pid = 99_999_999; // dead / invalid PID
        dead_rec.port = 8792;
        mgr.register_or_update(&dead_rec).unwrap();

        let live = mgr.list_live();
        assert_eq!(live.len(), 1);
        assert_eq!(live[0].instance_id, live_rec.instance_id);
        assert!(!dir.join("st-99999999-deadbeef.json").exists());

        mgr.unregister(&live_rec.instance_id);
        assert!(mgr.list_live().is_empty());
        let _ = fs::remove_dir_all(&dir);
    }
}
