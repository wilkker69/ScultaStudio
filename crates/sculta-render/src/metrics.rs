use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct RenderDiagnostics {
    pub adapter_name: String,
    pub backend: String,
    pub profile_name: String,
    pub fps: f32,
    pub fps_1pct_low: f32,
    pub frame_ms: f32,
    pub p50_ms: f32,
    pub p95_ms: f32,
    pub p99_ms: f32,
    pub egui_ms: f32,
    pub cpu_submit_ms: f32,
    pub gpu_pass_ms: f32,
    pub gpu_shadow_ms: f32,
    pub gpu_main_ms: f32,
    pub gpu_vfx_ms: f32,
    pub gpu_bloom_ms: f32,
    pub gpu_post_ms: f32,
    pub gpu_fxaa_ms: f32,
    pub gpu_total_ms: f32,
    pub vfx_live_particles: usize,
    pub vfx_draw_calls: usize,
    pub vfx_active_effects: usize,
    pub vfx_gpu_compute_active: bool,
    pub gpu_timestamps_supported: bool,
    pub input_latency_ms: f32,
    pub allocs_per_frame: u64,
    pub alloc_bytes_per_frame: u64,
    pub cpu_to_gpu_bytes_frame: u64,
    pub cpu_to_gpu_uploads_frame: u32,
    pub idle_skipped: bool,
    pub ram_mb: f32,
    pub private_ram_mb: f32,
    pub shared_mem_mb: f32,
    pub vram_estimated_mb: f32,
    pub draw_calls: usize,
    pub batched_draws: usize,
    pub instanced_draws: usize,
    pub individual_draws: usize,
    pub unbatched_primitives: usize,
    pub culled_objects: usize,
    pub triangles: usize,
    pub vertices: usize,
    pub objects: usize,
    pub viewport_width: u32,
    pub viewport_height: u32,
    pub active_render_width: u32,
    pub active_render_height: u32,
    pub alloc_render_width: u32,
    pub alloc_render_height: u32,
    pub effective_render_scale: f32,
    pub lod_level_used: String,
    pub shadow_pass_ran: bool,
    pub fast_nav_active: bool,
    pub selection_ms: f32,
    pub project_switch_ms: f32,
}

pub struct FrameTimer {
    history_ms: VecDeque<f32>,
    last_tick: std::time::Instant,
    scratch: Vec<f32>,
}

impl Default for FrameTimer {
    fn default() -> Self {
        Self {
            history_ms: VecDeque::with_capacity(256),
            last_tick: std::time::Instant::now(),
            scratch: Vec::with_capacity(256),
        }
    }
}

impl FrameTimer {
    pub fn reset_clock(&mut self) {
        self.last_tick = std::time::Instant::now();
    }

    pub fn clear(&mut self) {
        self.history_ms.clear();
        self.last_tick = std::time::Instant::now();
    }

    /// Record an active frame duration in milliseconds without polluting percentiles during idle skips.
    pub fn record_ms(&mut self, ms: f32) {
        let clamped = ms.clamp(0.1, 250.0);
        if self.history_ms.len() >= 240 {
            self.history_ms.pop_front();
        }
        self.history_ms.push_back(clamped);
    }

    pub fn tick_active(&mut self) -> f32 {
        let now = std::time::Instant::now();
        let ms = (now - self.last_tick).as_secs_f32() * 1000.0;
        self.last_tick = now;
        self.record_ms(ms);
        ms
    }

    pub fn history_slice(&self) -> impl Iterator<Item = f32> + '_ {
        self.history_ms.iter().copied()
    }

    pub fn stats(&mut self) -> (f32, f32, f32, f32, f32, f32) {
        if self.history_ms.is_empty() {
            return (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        }
        let n = self.history_ms.len();
        let sum: f32 = self.history_ms.iter().sum();
        let avg = sum / n as f32;
        let fps = if avg > 0.05 { 1000.0 / avg } else { 0.0 };

        self.scratch.clear();
        self.scratch.extend(self.history_ms.iter().copied());
        self.scratch.sort_by(|a, b| a.total_cmp(b));

        let pct = |q: f32| -> f32 {
            let idx = ((n as f32 - 1.0) * q).round() as usize;
            self.scratch[idx.min(n - 1)]
        };
        let p50 = pct(0.50);
        let p95 = pct(0.95);
        let p99 = pct(0.99);

        let top1_count = (n / 100).max(1);
        let worst_avg: f32 = self.scratch[n - top1_count..].iter().sum::<f32>() / top1_count as f32;
        let fps_1pct_low = if worst_avg > 0.05 { 1000.0 / worst_avg } else { 0.0 };

        (avg, fps, p50, p95, p99, fps_1pct_low)
    }
}

#[cfg(windows)]
#[repr(C)]
#[allow(non_snake_case)]
struct ProcessMemoryCountersEx {
    cb: u32,
    PageFaultCount: u32,
    PeakWorkingSetSize: usize,
    WorkingSetSize: usize,
    QuotaPeakPagedPoolUsage: usize,
    QuotaPagedPoolUsage: usize,
    QuotaPeakNonPagedPoolUsage: usize,
    QuotaNonPagedPoolUsage: usize,
    PagefileUsage: usize,
    PeakPagefileUsage: usize,
    PrivateUsage: usize,
}

#[cfg(windows)]
#[link(name = "psapi")]
extern "system" {
    fn GetCurrentProcess() -> *mut core::ffi::c_void;
    fn K32GetProcessMemoryInfo(
        process: *mut core::ffi::c_void,
        ppsmemCounters: *mut ProcessMemoryCountersEx,
        cb: u32,
    ) -> i32;
}

/// Returns (working_set_mb, private_mb).
pub fn query_process_memory_mb() -> (f32, f32) {
    #[cfg(windows)]
    unsafe {
        let mut pmc = std::mem::zeroed::<ProcessMemoryCountersEx>();
        pmc.cb = std::mem::size_of::<ProcessMemoryCountersEx>() as u32;
        if K32GetProcessMemoryInfo(GetCurrentProcess(), &mut pmc, pmc.cb) != 0 {
            let ws = (pmc.WorkingSetSize as f32) / (1024.0 * 1024.0);
            let priv_mb = (pmc.PrivateUsage as f32) / (1024.0 * 1024.0);
            return (ws, priv_mb);
        }
    }
    (0.0, 0.0)
}

pub fn query_process_ram_mb() -> f32 {
    query_process_memory_mb().0
}
