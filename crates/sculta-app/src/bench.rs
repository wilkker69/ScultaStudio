use anyhow::{anyhow, Result};
use sculta_core::{load_scene_from_path, CameraState, ViewPreset};
use sculta_render::{GraphicsPreset, GraphicsSettings, LodBias, RenderParams, ScultaRenderer, ShadingMode};
use serde::Serialize;
use std::fs;
use std::future::Future;
use std::path::Path;
use std::task::{Context, Poll, RawWaker, RawWakerVTable, Waker};
use std::time::Instant;

#[derive(Serialize)]
struct AssetBenchResult {
    name: String,
    path: String,
    load_ms: f64,
    gpu_upload_ms: f64,
    render_first_ms: f64,
    avg_frame_ms: f64,
    p50_frame_ms: f64,
    p95_frame_ms: f64,
    p99_frame_ms: f64,
    fps_active: f64,
    fps_1pct_low: f64,
    gpu_shadow_ms: f32,
    gpu_main_ms: f32,
    gpu_fxaa_ms: f32,
    gpu_total_ms: f32,
    idle_skip_ms: f64,
    draw_calls_batched: usize,
    draw_calls_unbatched: usize,
    instanced_draws: usize,
    triangles: usize,
    vertices: usize,
    objects: usize,
    ram_mb: f32,
    shared_mem_mb: f32,
    vram_mb: f32,
    skins: usize,
    animations: usize,
    capture_png: Option<String>,
}

#[derive(Serialize)]
struct BenchSuiteReport {
    gpu_adapter: String,
    backend: String,
    gpu_timestamps_supported: bool,
    profile: String,
    resolution: [u32; 2],
    assets: Vec<AssetBenchResult>,
}

fn block_on<F: Future>(fut: F) -> F::Output {
    fn clone_w(_: *const ()) -> RawWaker {
        RawWaker::new(std::ptr::null(), &VTABLE)
    }
    fn noop(_: *const ()) {}
    static VTABLE: RawWakerVTable = RawWakerVTable::new(clone_w, noop, noop, noop);
    let waker = unsafe { Waker::from_raw(RawWaker::new(std::ptr::null(), &VTABLE)) };
    let mut cx = Context::from_waker(&waker);
    let mut fut = std::pin::pin!(fut);
    loop {
        match fut.as_mut().poll(&mut cx) {
            Poll::Ready(v) => return v,
            Poll::Pending => std::thread::yield_now(),
        }
    }
}

fn create_headless_device() -> Result<(wgpu::Device, wgpu::Queue, wgpu::AdapterInfo)> {
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
        backends: wgpu::Backends::DX12 | wgpu::Backends::VULKAN,
        ..Default::default()
    });
    let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        force_fallback_adapter: false,
        compatible_surface: None,
    }))
    .ok_or_else(|| anyhow!("Nenhum adaptador wgpu DX12/Vulkan disponível"))?;
    let info = adapter.get_info();
    let req_feats = if adapter.features().contains(wgpu::Features::TIMESTAMP_QUERY) {
        wgpu::Features::TIMESTAMP_QUERY
    } else {
        wgpu::Features::empty()
    };
    let (device, queue) = block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("sculta_bench_device"),
            required_features: req_feats,
            required_limits: wgpu::Limits::default(),
            memory_hints: wgpu::MemoryHints::Performance,
        },
        None,
    ))?;
    Ok((device, queue, info))
}

pub fn run_headless_bench(out_json: &str, preset_name: &str) -> Result<()> {
    let (device, queue, info) = create_headless_device()?;
    let preset = match preset_name.to_lowercase().as_str() {
        "auto" | "inteluhd730" | "uhd730" => GraphicsPreset::IntelUhd730,
        "economico" | "econômico" => GraphicsPreset::Economico,
        "alto" => GraphicsPreset::Alto,
        "ultra" => GraphicsPreset::Ultra,
        _ => GraphicsPreset::Equilibrado,
    };
    let settings: GraphicsSettings = preset.settings();

    let mut renderer = ScultaRenderer::new(device, queue, &info, &settings)?;
    let _ = renderer.resize_targets_if_needed(1280, 720, &settings, false, false);

    let targets = [
        ("LuaDeIris", "demos/LuaDeIris/LuaDeIris.glb", Some(1.5)),
        ("VacaSaturno", "VacaSaturno/VacaSaturno.glb", Some(0.0)),
        ("SubaruAnime", "Roblox/EstilosAnime/Atelie/Subaru/SubaruAnime.glb", None),
        ("SubaruMovimento", "Roblox/EstilosAnime/Atelie/Subaru/SubaruMovimento.glb", Some(0.45)),
        ("BrasaMovimento", "Roblox/EstilosAnime/Atelie/GLB/BrasaMovimento.glb", Some(0.35)),
        ("ChaleLowPoly_Codex", "codex_cottage_skill/cottage_textured.glb", None),
        ("ChaleV2_Animated", "lowpoly_cottage_v2/cottage_v2_animated.glb", Some(0.9)),
        ("GuinchoManual", "GuinchoManual/guincho_animated.glb", Some(0.8)),
    ];

    let out_dir = Path::new(out_json)
        .parent()
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(out_dir)?;

    let mut results = Vec::new();
    for (name, path_str, anim_t) in targets {
        let asset = sculta_core::project::sample_path(path_str);
        if !asset.is_file() {
            continue;
        }
        let t_load = Instant::now();
        let mut scene = load_scene_from_path(&asset, settings.max_texture_dim)?;
        let load_ms = t_load.elapsed().as_secs_f64() * 1000.0;

        if let Some(t) = anim_t {
            if !scene.animations.is_empty() {
                scene.evaluate_animation(0, t);
            }
        }

        let mut cam = CameraState::default();
        cam.apply_preset(ViewPreset::Iso);
        cam.frame_aabb(&scene.world_aabb);

        let mut params = RenderParams {
            shading: ShadingMode::Rendered,
            animating: !scene.animations.is_empty(),
            ..Default::default()
        };

        let t_up = Instant::now();
        renderer.upload_scene(&scene, &settings);
        let gpu_upload_ms = t_up.elapsed().as_secs_f64() * 1000.0;

        let t_first = Instant::now();
        renderer.render_scene(&mut scene, &cam, &settings, &params, None, true);
        renderer.wait_gpu_idle();
        let render_first_ms = t_first.elapsed().as_secs_f64() * 1000.0;

        let mut frame_times = Vec::with_capacity(40);
        for i in 0..40 {
            cam.yaw += 0.03;
            params.camera_moving = true;
            if !scene.animations.is_empty() {
                scene.evaluate_animation(0, (i as f32) * 0.033);
            }
            let _ = renderer.resize_targets_if_needed(1280, 720, &settings, true, params.animating);
            renderer.invalidate(false);
            let tf = Instant::now();
            renderer.render_scene(&mut scene, &cam, &settings, &params, None, true);
            renderer.wait_gpu_idle();
            frame_times.push(tf.elapsed().as_secs_f64() * 1000.0);
        }
        frame_times.sort_by(|a, b| a.total_cmp(b));
        let avg_frame_ms = frame_times.iter().sum::<f64>() / frame_times.len() as f64;
        let p50_idx = (frame_times.len() / 2).min(frame_times.len() - 1);
        let p95_idx = ((frame_times.len() as f64 * 0.95) as usize).min(frame_times.len() - 1);
        let p99_idx = ((frame_times.len() as f64 * 0.99) as usize).min(frame_times.len() - 1);
        let fps_active = if avg_frame_ms > 0.05 { 1000.0 / avg_frame_ms } else { 0.0 };
        let worst_ms = frame_times[p99_idx];
        let fps_1pct_low = if worst_ms > 0.05 { 1000.0 / worst_ms } else { 0.0 };

        // Idle skip cost
        params.camera_moving = false;
        let t_idle = Instant::now();
        renderer.render_scene(&mut scene, &cam, &settings, &params, None, false);
        let idle_skip_ms = t_idle.elapsed().as_secs_f64() * 1000.0;

        // Visual verification captures: standard Iso PNG + VacaSaturno LOD0/LOD1/LOD2 renders
        cam.apply_preset(ViewPreset::Iso);
        cam.frame_aabb(&scene.world_aabb);
        if let Some(t) = anim_t {
            if !scene.animations.is_empty() {
                scene.evaluate_animation(0, t);
            }
        }
        let png_path = out_dir.join(format!("v2_native_{name}.png"));
        let png_bytes = renderer.render_to_png_bytes(&mut scene, &cam, &settings, &params, None, 1280, 720)?;
        fs::write(&png_path, png_bytes)?;

        if name == "VacaSaturno" {
            for (lod_lbl, bias) in [("lod0", LodBias::Lod0), ("lod1", LodBias::Lod1), ("lod2", LodBias::Lod2)] {
                let mut ls = settings.clone();
                ls.lod_bias = bias;
                let lp = out_dir.join(format!("v2_vaca_{lod_lbl}.png"));
                let bytes = renderer.render_to_png_bytes(&mut scene, &cam, &ls, &params, None, 1280, 720)?;
                fs::write(lp, bytes)?;
            }
        }

        let d = &renderer.diagnostics;
        println!(
            "{name:20} | load={load_ms:6.1}ms | draw={:3} (inst={:2}) | avg={avg_frame_ms:5.2}ms ({fps_active:5.1} FPS) | GPU={:.2}ms (Sh={:.2} Mn={:.2} AA={:.2}) | VRAM={:.1}MB",
            d.draw_calls, d.instanced_draws, d.gpu_total_ms, d.gpu_shadow_ms, d.gpu_main_ms, d.gpu_fxaa_ms, d.vram_estimated_mb
        );

        results.push(AssetBenchResult {
            name: name.to_string(),
            path: path_str.to_string(),
            load_ms: (load_ms * 100.0).round() / 100.0,
            gpu_upload_ms: (gpu_upload_ms * 100.0).round() / 100.0,
            render_first_ms: (render_first_ms * 100.0).round() / 100.0,
            avg_frame_ms: (avg_frame_ms * 100.0).round() / 100.0,
            p50_frame_ms: (frame_times[p50_idx] * 100.0).round() / 100.0,
            p95_frame_ms: (frame_times[p95_idx] * 100.0).round() / 100.0,
            p99_frame_ms: (frame_times[p99_idx] * 100.0).round() / 100.0,
            fps_active: (fps_active * 10.0).round() / 10.0,
            fps_1pct_low: (fps_1pct_low * 10.0).round() / 10.0,
            gpu_shadow_ms: d.gpu_shadow_ms,
            gpu_main_ms: d.gpu_main_ms,
            gpu_fxaa_ms: d.gpu_fxaa_ms,
            gpu_total_ms: d.gpu_total_ms,
            idle_skip_ms: (idle_skip_ms * 1000.0).round() / 1000.0,
            draw_calls_batched: d.draw_calls,
            draw_calls_unbatched: d.unbatched_primitives,
            instanced_draws: d.instanced_draws,
            triangles: d.triangles,
            vertices: d.vertices,
            objects: d.objects,
            ram_mb: d.ram_mb,
            shared_mem_mb: d.shared_mem_mb,
            vram_mb: d.vram_estimated_mb,
            skins: scene.skins.len(),
            animations: scene.animations.len(),
            capture_png: Some(png_path.to_string_lossy().to_string()),
        });
    }

    let report = BenchSuiteReport {
        gpu_adapter: info.name,
        backend: format!("{:?}", info.backend),
        gpu_timestamps_supported: renderer.gpu_timestamps_supported(),
        profile: preset.label().to_string(),
        resolution: [1280, 720],
        assets: results,
    };
    fs::write(out_json, serde_json::to_string_pretty(&report)?)?;
    Ok(())
}


/// Regression for stale strips in the live texture after orbiting a static model.
#[test]
fn adaptive_viewport_redraws_on_recovery_and_then_sleeps() -> Result<()> {
    let Ok((device, queue, info)) = create_headless_device() else {
        eprintln!("No DX12/Vulkan adapter available");
        return Ok(());
    };
    let mut settings = GraphicsPreset::IntelUhd730.settings();
    settings.adaptive_orbit_scale = 0.70;
    let mut renderer = ScultaRenderer::new(device, queue, &info, &settings)?;
    let mut scene = match std::env::var("SCULTA_TEST_GLB") {
        Ok(path) => load_scene_from_path(&path, settings.max_texture_dim)?,
        Err(_) => sculta_core::Scene::default(),
    };
    let mut cam = CameraState::default();
    if scene.world_aabb.is_valid() {
        cam.frame_aabb(&scene.world_aabb);
    }
    eprintln!("Adapter {} · {} objects", info.name, scene.nodes.len());
    let mut params = RenderParams::default();
    for (width, height, orbit, fxaa, expected, skip) in [
        (991, 853, true, true, (694, 597), false),
        (991, 853, false, true, (991, 853), false),
        (991, 853, false, true, (991, 853), true),
        (981, 840, false, true, (981, 840), false),
        (981, 840, false, false, (981, 840), false),
        (981, 840, false, false, (981, 840), true),
    ] {
        settings.fxaa_enabled = fxaa;
        params.camera_moving = orbit;
        renderer.resize_targets_if_needed(width, height, &settings, orbit, false);
        renderer.render_scene(&mut scene, &cam, &settings, &params, None, false);
        renderer.wait_gpu_idle();
        let d = &renderer.diagnostics;
        let rendered = (d.active_render_width, d.active_render_height);
        eprintln!("target {expected:?} · rendered {rendered:?} · idle {}", d.idle_skipped);
        assert_eq!(renderer.viewport_size(), expected);
        assert_eq!(rendered, expected);
        assert_eq!(d.idle_skipped, skip);
    }
    Ok(())
}


#[test]
fn orbit_material_stays_consistent_at_the_same_view() -> Result<()> {
    let Ok((device, queue, info)) = create_headless_device() else {
        eprintln!("No DX12/Vulkan adapter available");
        return Ok(());
    };
    let settings = GraphicsPreset::IntelUhd730.settings();
    // Exercise the actual Intel preset, including its orbit resolution.
    assert_eq!(settings.adaptive_orbit_scale, settings.render_scale);
    let mut renderer = ScultaRenderer::new(device, queue, &info, &settings)?;
    let mut scene = match std::env::var("SCULTA_TEST_GLB") {
        Ok(path) => load_scene_from_path(&path, settings.max_texture_dim)?,
        Err(_) => sculta_core::Scene::default(),
    };
    let mut camera = CameraState::default();
    if scene.world_aabb.is_valid() {
        camera.frame_aabb(&scene.world_aabb);
    }
    camera.pitch = 0.22;
    camera.yaw = 0.31;
    // Allocate the final backing texture before sampling. Avoid the timed
    // shrink from 1280x768 during slower debug readbacks.
    renderer.resize_targets_if_needed(800, 832, &settings, false, false);
    let mut differences = 0;
    for mode in [ShadingMode::Rendered, ShadingMode::MaterialPreview, ShadingMode::Solid] {
        let mut frames = Vec::new();
        for moving in [false, true] {
            let params = RenderParams { shading: mode, show_grid: false, show_axes: false, camera_moving: moving, ..Default::default() };
            renderer.resize_targets_if_needed(800, 640, &settings, moving, false);
            renderer.render_scene(&mut scene, &camera, &settings, &params, None, true);
            let d = &renderer.diagnostics;
            assert!(!d.fast_nav_active);
            assert_eq!((d.active_render_width,d.active_render_height), (800,640));
            eprintln!("{mode:?} moving={moving} alloc={}x{} {} fast={}", d.alloc_render_width, d.alloc_render_height, d.lod_level_used, d.fast_nav_active);
            let png = renderer.read_viewport_png()?;
            if let Ok(folder) = std::env::var("SCULTA_TEST_FRAMES") {
                let phase = std::env::var("SCULTA_PHASE").unwrap_or_default();
                let state = if moving { "Giro" } else { "Parada" };
                fs::write(Path::new(&folder).join(format!("{phase}-{mode:?}-{state}.png")), &png)?;
            }
            frames.push(image::load_from_memory(&png)?.to_rgba8());
        }
        assert_eq!(frames[0].dimensions(), frames[1].dimensions());
        let changed = frames[0].pixels().zip(frames[1].pixels()).filter(|(a,b)| a != b).count();
        eprintln!("{mode:?} · {changed} / 512000 pixels changed");
        differences += changed;
    }
    assert_eq!(differences, 0);
    Ok(())
}
