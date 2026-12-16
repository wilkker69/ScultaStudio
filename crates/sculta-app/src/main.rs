#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod alloc_tracker;
mod app;
mod asset_cache;
mod diag_worker;
mod gizmo;
mod home;
mod icons;
mod keymap;
mod outliner;
mod studio_bridge_actions;
mod theme;
mod timeline;
mod vfx_bench;
mod vfx_bridge;
mod vfx_graph_ui;
mod vfx_ui;
mod widgets;
mod win32_window;
mod bench;

#[global_allocator]
static ALLOC: alloc_tracker::CountingAllocator = alloc_tracker::CountingAllocator;

use app::ScultaApp;
use std::sync::Arc;

#[derive(Clone, Debug, Default)]
pub struct LaunchOptions {
    pub open_path: Option<String>,
    pub open_vfx_path: Option<String>,
    pub bench_interactive_out: Option<String>,
    pub bench_vfx_out: Option<String>,
    pub profile_override: Option<String>,
    pub port_override: Option<u16>,
    pub workspace_override: Option<String>,
    pub instance_id_override: Option<String>,
    pub start_maximized: bool,
    pub start_hidden: bool,
    pub no_grid: bool,
    pub no_auto_load: bool,
    pub auto_play: bool,
}

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let profile_override = args
        .iter()
        .position(|a| a == "--profile")
        .and_then(|p| args.get(p + 1))
        .cloned();

    if let Some(pos) = args.iter().position(|a| a == "--bench") {
        let out_json = args
            .get(pos + 1)
            .cloned()
            .unwrap_or_else(|| "bench/out/native_bench_v2.json".to_string());
        let profile = profile_override.as_deref().unwrap_or("IntelUhd730");
        if let Err(e) = bench::run_headless_bench(&out_json, profile) {
            eprintln!("Erro no benchmark: {e:?}");
            std::process::exit(1);
        }
        return Ok(());
    }

    let bench_interactive_out = args
        .iter()
        .position(|a| a == "--bench-interactive")
        .and_then(|p| args.get(p + 1))
        .cloned();
    let bench_vfx_out = args
        .iter()
        .position(|a| a == "--bench-vfx")
        .and_then(|p| args.get(p + 1))
        .cloned();
    let open_path = args
        .iter()
        .position(|a| a == "--open")
        .and_then(|p| args.get(p + 1))
        .cloned();
    let open_vfx_path = args
        .iter()
        .position(|a| a == "--vfx")
        .and_then(|p| args.get(p + 1))
        .cloned();
    let port_override = args
        .iter()
        .position(|a| a == "--port")
        .and_then(|p| args.get(p + 1))
        .and_then(|v| v.parse::<u16>().ok());
    let workspace_override = args
        .iter()
        .position(|a| a == "--workspace")
        .and_then(|p| args.get(p + 1))
        .cloned();
    let instance_id_override = args
        .iter()
        .position(|a| a == "--instance-id")
        .and_then(|p| args.get(p + 1))
        .cloned();
    let start_maximized = args.iter().any(|a| a == "--maximize");
    let start_hidden = args.iter().any(|a| a == "--hidden");
    let no_grid = args.iter().any(|a| a == "--no-grid");
    let no_auto_load = args.iter().any(|a| a == "--no-auto-load");
    let auto_play = args.iter().any(|a| a == "--play");

    let launch = LaunchOptions {
        open_path,
        open_vfx_path,
        bench_interactive_out: bench_interactive_out.clone(),
        bench_vfx_out: bench_vfx_out.clone(),
        profile_override,
        port_override,
        workspace_override,
        instance_id_override,
        start_maximized,
        start_hidden,
        no_grid,
        no_auto_load,
        auto_play,
    };

    let init_size = if bench_interactive_out.is_some() || bench_vfx_out.is_some() {
        [1280.0, 720.0]
    } else {
        [1440.0, 900.0]
    };

    let mut wgpu_opts = eframe::egui_wgpu::WgpuConfiguration::default();
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(mut setup) = wgpu_opts.wgpu_setup {
        setup.instance_descriptor.backends = wgpu::Backends::DX12 | wgpu::Backends::VULKAN;
        setup.power_preference = wgpu::PowerPreference::HighPerformance;
        setup.device_descriptor = Arc::new(|adapter| {
            let feats = if adapter.features().contains(wgpu::Features::TIMESTAMP_QUERY) {
                wgpu::Features::TIMESTAMP_QUERY
            } else {
                wgpu::Features::empty()
            };
            wgpu::DeviceDescriptor {
                label: Some("sculta_studio_device"),
                required_features: feats,
                required_limits: wgpu::Limits::default(),
                memory_hints: wgpu::MemoryHints::Performance,
            }
        });
        wgpu_opts.wgpu_setup = eframe::egui_wgpu::WgpuSetup::CreateNew(setup);
    }

    let mut vp = egui::ViewportBuilder::default()
        .with_title("Sculta Studio — Engine 3D Nativo")
        .with_inner_size(init_size)
        .with_min_inner_size([960.0, 600.0])
        .with_visible(!start_hidden);
    if start_maximized {
        vp = vp.with_maximized(true);
    }

    let native_options = eframe::NativeOptions {
        viewport: vp,
        renderer: eframe::Renderer::Wgpu,
        wgpu_options: wgpu_opts,
        ..Default::default()
    };

    eframe::run_native(
        "Sculta Studio",
        native_options,
        Box::new(move |cc| Ok(Box::new(ScultaApp::new(cc, launch)))),
    )
}
