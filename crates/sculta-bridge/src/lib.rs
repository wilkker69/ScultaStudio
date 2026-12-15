pub mod manager;

use anyhow::Result;
use crossbeam_channel::{Receiver, Sender};
pub use manager::{
    generate_instance_id, generate_session_token, is_pid_alive, now_ms, InstanceRecord,
    StudioInstanceManager, WindowStateInfo,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, RwLock};
use std::thread;
use std::time::Duration;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BridgeResponse {
    pub status: u16,
    pub body: Value,
}

impl BridgeResponse {
    pub fn ok(body: Value) -> Self {
        Self { status: 200, body }
    }

    pub fn err(status: u16, msg: impl Into<String>) -> Self {
        Self {
            status,
            body: json!({ "ok": false, "error": msg.into() }),
        }
    }
}

#[derive(Debug)]
pub struct BridgeRequest {
    pub action: String,
    pub payload: Value,
    pub reply: Sender<BridgeResponse>,
}

pub struct StudioBridgeHandle {
    pub rx: Receiver<BridgeRequest>,
    pub bound_addr: String,
    pub port: u16,
    pub instance_id: String,
    pub session_token: String,
    record: Arc<RwLock<InstanceRecord>>,
    manager: StudioInstanceManager,
}

impl StudioBridgeHandle {
    /// Updates the in-memory live record immediately and flushes atomically to disk.
    pub fn update_record(&self, f: impl FnOnce(&mut InstanceRecord)) {
        if let Ok(mut guard) = self.record.write() {
            f(&mut guard);
            guard.last_active_ms = now_ms();
            let snapshot = guard.clone();
            drop(guard);
            let _ = self.manager.register_or_update(&snapshot);
        }
    }

    pub fn snapshot(&self) -> InstanceRecord {
        self.record
            .read()
            .map(|g| g.clone())
            .unwrap_or_default()
    }
}

impl Drop for StudioBridgeHandle {
    fn drop(&mut self) {
        self.manager.unregister(&self.instance_id);
    }
}

pub type WakeCallback = Arc<dyn Fn() + Send + Sync>;

pub fn start_studio_bridge_managed(
    preferred_port: Option<u16>,
    mut initial_record: InstanceRecord,
    wake_cb: WakeCallback,
) -> Result<StudioBridgeHandle> {
    let manager = StudioInstanceManager::default();
    let _ = manager.prune_stale();

    let listener = bind_available_port(preferred_port)?;
    let actual_port = listener.local_addr()?.port();
    let addr = format!("127.0.0.1:{actual_port}");

    initial_record.host = "127.0.0.1".to_string();
    initial_record.port = actual_port;
    initial_record.last_active_ms = now_ms();
    if initial_record.session_token.is_empty() {
        initial_record.session_token = generate_session_token();
    }
    if initial_record.instance_id.is_empty() {
        initial_record.instance_id = generate_instance_id(std::process::id());
    }

    let instance_id = initial_record.instance_id.clone();
    let session_token = initial_record.session_token.clone();

    manager.register_or_update(&initial_record)?;
    let record_arc = Arc::new(RwLock::new(initial_record));

    let (tx, rx) = crossbeam_channel::unbounded::<BridgeRequest>();
    let record_for_srv = record_arc.clone();

    thread::Builder::new()
        .name(format!("sculta-mcp-bridge-{actual_port}"))
        .spawn(move || {
            for stream in listener.incoming().flatten() {
                let tx_clone = tx.clone();
                let wake = wake_cb.clone();
                let rec = record_for_srv.clone();
                thread::spawn(move || handle_client(stream, tx_clone, wake, rec));
            }
        })?;

    Ok(StudioBridgeHandle {
        rx,
        bound_addr: addr,
        port: actual_port,
        instance_id,
        session_token,
        record: record_arc,
        manager,
    })
}

/// Backward-compatible helper binding a specific port with default instance metadata.
pub fn start_studio_bridge(port: u16, wake_cb: WakeCallback) -> Option<StudioBridgeHandle> {
    let rec = InstanceRecord::default();
    start_studio_bridge_managed(Some(port), rec, wake_cb).ok()
}

fn bind_available_port(preferred_port: Option<u16>) -> Result<TcpListener> {
    if let Some(p) = preferred_port {
        if p > 0 {
            if let Ok(l) = TcpListener::bind(format!("127.0.0.1:{p}")) {
                return Ok(l);
            }
        }
    }
    for p in 8787u16..=8830u16 {
        if let Ok(l) = TcpListener::bind(format!("127.0.0.1:{p}")) {
            return Ok(l);
        }
    }
    Ok(TcpListener::bind("127.0.0.1:0")?)
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn handle_client(
    mut stream: TcpStream,
    tx: Sender<BridgeRequest>,
    wake: WakeCallback,
    record: Arc<RwLock<InstanceRecord>>,
) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let mut reader = BufReader::new(match stream.try_clone() {
        Ok(s) => s,
        Err(_) => return,
    });

    let mut request_line = String::new();
    if reader.read_line(&mut request_line).unwrap_or(0) == 0 {
        return;
    }
    let parts: Vec<&str> = request_line.trim().split_whitespace().collect();
    if parts.len() < 2 {
        return;
    }
    let method = parts[0];
    let path = parts[1].split('?').next().unwrap_or("/");

    let mut content_len = 0usize;
    let mut provided_token = String::new();
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            break;
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            let key = k.trim();
            let val = v.trim();
            if key.eq_ignore_ascii_case("content-length") {
                content_len = val.parse().unwrap_or(0);
            } else if key.eq_ignore_ascii_case("x-sculta-token") {
                provided_token = val.to_string();
            } else if key.eq_ignore_ascii_case("authorization") && provided_token.is_empty() {
                if let Some(bearer) = val.strip_prefix("Bearer ").or_else(|| val.strip_prefix("bearer ")) {
                    provided_token = bearer.trim().to_string();
                }
            }
        }
    }

    if method == "OPTIONS" {
        write_http(&mut stream, 405, &json!({ "ok": false, "error": "Method not allowed" }));
        return;
    }

    let payload = if content_len > 0 && content_len <= 64 * 1024 * 1024 {
        let mut buf = vec![0u8; content_len];
        if reader.read_exact(&mut buf).is_err() {
            write_http(&mut stream, 400, &json!({ "ok": false, "error": "Corpo HTTP incompleto" }));
            return;
        }
        serde_json::from_slice(&buf).unwrap_or_else(|_| json!({}))
    } else {
        json!({})
    };

    // Unauthenticated local discovery endpoints (strictly omit session_token)
    if path == "/studio/ping" || path == "/studio/identity" || path == "/vfx/ping" {
        let ident = record
            .read()
            .map(|r| r.public_identity())
            .unwrap_or_else(|_| json!({ "ok": true, "studio": "ScultaStudio", "version": "0.4.0" }));
        write_http(&mut stream, 200, &ident);
        return;
    }

    let expected_token = record
        .read()
        .map(|r| r.session_token.clone())
        .unwrap_or_default();
    if expected_token.is_empty()
        || !constant_time_eq(provided_token.as_bytes(), expected_token.as_bytes())
    {
        write_http(
            &mut stream,
            401,
            &json!({
                "ok": false,
                "error": "Unauthorized: header X-Sculta-Token ausente ou inválido"
            }),
        );
        return;
    }

    let action = if let Some(a) = path.strip_prefix("/studio/") {
        a.trim().to_string()
    } else if let Some(a) = path.strip_prefix("/vfx/") {
        format!("vfx:{}", a.trim())
    } else {
        String::new()
    };
    if action.is_empty() || action == "vfx:" {
        write_http(
            &mut stream,
            404,
            &json!({ "ok": false, "error": "Rota inválida. Use /studio/<acao> ou /vfx/<acao>" }),
        );
        return;
    }

    let timeout_secs = match action.as_str() {
        "open_project" | "wait_ready" | "capture_sequence" | "vfx:export" | "export" => 65,
        _ => 30,
    };

    let (rep_tx, rep_rx) = crossbeam_channel::bounded(1);
    if tx
        .send(BridgeRequest {
            action,
            payload,
            reply: rep_tx,
        })
        .is_err()
    {
        write_http(&mut stream, 503, &json!({ "ok": false, "error": "Studio fechado" }));
        return;
    }
    wake();

    match rep_rx.recv_timeout(Duration::from_secs(timeout_secs)) {
        Ok(resp) => write_http(&mut stream, resp.status, &resp.body),
        Err(_) => write_http(
            &mut stream,
            504,
            &json!({ "ok": false, "error": "Timeout aguardando resposta da UI/viewport do Studio" }),
        ),
    }
}

fn write_http(stream: &mut TcpStream, status: u16, body: &Value) {
    let reason = match status {
        200 => "OK",
        204 => "No Content",
        400 => "Bad Request",
        401 => "Unauthorized",
        404 => "Not Found",
        405 => "Method Not Allowed",
        409 => "Conflict",
        503 => "Service Unavailable",
        504 => "Gateway Timeout",
        _ => "Internal Server Error",
    };
    let json_bytes = if status == 204 {
        Vec::new()
    } else {
        serde_json::to_vec(body).unwrap_or_else(|_| b"{}".to_vec())
    };
    let hdr = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json; charset=utf-8\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        json_bytes.len()
    );
    let _ = stream.write_all(hdr.as_bytes());
    if !json_bytes.is_empty() {
        let _ = stream.write_all(&json_bytes);
    }
    let _ = stream.flush();
}
