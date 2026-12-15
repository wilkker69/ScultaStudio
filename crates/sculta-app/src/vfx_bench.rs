use crate::app::{PendingUiCapture, ScultaApp, WorkspacePreset};
use sculta_core::{load_scene_from_path, ViewPreset};
use sculta_vfx::{apply_scultafx_to_system, load_scultafx, VfxQualityTier};
use serde::Serialize;
use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, Serialize)]
pub struct VfxPassSampleSummary {
    pub name: String,
    pub path: String,
    pub objects: usize,
    pub triangles: usize,
    pub resolution: [u32; 2],
    pub active_profile: String,
    pub vfx_tier: String,
    pub repetition: u32,
    pub vfx_enabled: bool,
    pub duration_s: f64,
    pub samples: usize,
    pub fps_avg: f32,
    pub fps_1pct_low: f32,
    pub p50_ms: f32,
    pub p95_ms: f32,
    pub p99_ms: f32,
    pub egui_ms: f32,
    pub cpu_submit_ms: f32,
    pub gpu_shadow_ms: f32,
    pub gpu_main_ms: f32,
    pub gpu_vfx_ms: f32,
    pub gpu_bloom_ms: f32,
    pub gpu_post_ms: f32,
    pub gpu_total_ms: f32,
    pub draw_calls: usize,
    pub vfx_draw_calls: usize,
    pub vfx_live_particles: usize,
    pub vfx_gpu_compute_active: bool,
    pub ram_mb: f32,
    pub shared_mem_mb: f32,
    pub vram_mb: f32,
}

#[derive(Clone)]
struct BenchRunPlan {
    label: &'static str,
    glb_path: &'static str,
    fx_path: &'static str,
    animate_scene: bool,
    repetition: u32,
    vfx_on: bool,
    tier: VfxQualityTier,
    capture_shots: bool,
}

pub enum VfxBenchPhase {
    InitRun { run_idx: usize },
    Warmup { run_idx: usize, started_at: Instant },
    Measure { run_idx: usize, started_at: Instant, next_shot_idx: usize },
    FinishRun { run_idx: usize },
    Done,
}

pub struct VfxBenchRunner {
    pub out_json: String,
    pub out_dir: PathBuf,
    runs: Vec<BenchRunPlan>,
    phase: VfxBenchPhase,
    frame_wait: u32,
    results: Vec<VfxPassSampleSummary>,
    cur_objects: usize,
    cur_tris: usize,
    // Per-frame accumulators over 30s
    s_fps: Vec<f32>,
    s_low1: Vec<f32>,
    s_p50: Vec<f32>,
    s_p95: Vec<f32>,
    s_p99: Vec<f32>,
    s_egui: Vec<f32>,
    s_cpu: Vec<f32>,
    s_sh: Vec<f32>,
    s_mn: Vec<f32>,
    s_vfx: Vec<f32>,
    s_blm: Vec<f32>,
    s_pst: Vec<f32>,
    s_tot: Vec<f32>,
    s_draws: Vec<usize>,
    s_vdraws: Vec<usize>,
    s_vparts: Vec<usize>,
    cur_gpu_compute: bool,
}

impl VfxBenchRunner {
    pub fn new(out_json: String) -> Self {
        let out_dir = Path::new(&out_json)
            .parent()
            .unwrap_or_else(|| Path::new("bench/out"))
            .to_path_buf();
        let _ = fs::create_dir_all(&out_dir);

        let mut runs = Vec::new();
        let demos = [
            ("LuaDeIris", "demos/LuaDeIris/LuaDeIris.glb", "demos/LuaDeIris/LuaDeIris.scultafx", true),
            (
                "DEMO01_VacaSaturno",
                "VacaSaturno/VacaSaturno.glb",
                "demos/demo01_vacasaturno_cosmic.scultafx",
                false,
            ),
            (
                "DEMO02_BrasaMovimento",
                "Roblox/EstilosAnime/Atelie/GLB/BrasaMovimento.glb",
                "demos/demo02_brasa_anime_vfx.scultafx",
                true,
            ),
            (
                "DEMO03_ChaleV2",
                "lowpoly_cottage_v2/cottage_v2_animated.glb",
                "demos/demo03_chale_atmosphere.scultafx",
                true,
            ),
        ];

        for &(label, glb_path, fx_path, anim) in &demos {
            for rep in 1..=2 {
                runs.push(BenchRunPlan {
                    label,
                    glb_path,
                    fx_path,
                    animate_scene: anim,
                    repetition: rep,
                    vfx_on: false,
                    tier: VfxQualityTier::Equilibrado,
                    capture_shots: false,
                });
                runs.push(BenchRunPlan {
                    label,
                    glb_path,
                    fx_path,
                    animate_scene: anim,
                    repetition: rep,
                    vfx_on: true,
                    tier: VfxQualityTier::Equilibrado,
                    capture_shots: rep == 1,
                });
            }
        }

        // UHD 730 particle budget validation tiers on VacaSaturno
        for (lbl, tier) in [
            ("TIER_Economico_2k", VfxQualityTier::Economico),
            ("TIER_Alto_30k", VfxQualityTier::Alto),
        ] {
            runs.push(BenchRunPlan {
                label: lbl,
                glb_path: "VacaSaturno/VacaSaturno.glb",
                fx_path: "demos/demo01_vacasaturno_cosmic.scultafx",
                animate_scene: false,
                repetition: 1,
                vfx_on: true,
                tier,
                capture_shots: false,
            });
        }

        Self {
            out_json,
            out_dir,
            runs,
            phase: VfxBenchPhase::InitRun { run_idx: 0 },
            frame_wait: 4,
            results: Vec::new(),
            cur_objects: 0,
            cur_tris: 0,
            s_fps: Vec::new(),
            s_low1: Vec::new(),
            s_p50: Vec::new(),
            s_p95: Vec::new(),
            s_p99: Vec::new(),
            s_egui: Vec::new(),
            s_cpu: Vec::new(),
            s_sh: Vec::new(),
            s_mn: Vec::new(),
            s_vfx: Vec::new(),
            s_blm: Vec::new(),
            s_pst: Vec::new(),
            s_tot: Vec::new(),
            s_draws: Vec::new(),
            s_vdraws: Vec::new(),
            s_vparts: Vec::new(),
            cur_gpu_compute: false,
        }
    }

    fn clear_samples(&mut self) {
        self.s_fps.clear();
        self.s_low1.clear();
        self.s_p50.clear();
        self.s_p95.clear();
        self.s_p99.clear();
        self.s_egui.clear();
        self.s_cpu.clear();
        self.s_sh.clear();
        self.s_mn.clear();
        self.s_vfx.clear();
        self.s_blm.clear();
        self.s_pst.clear();
        self.s_tot.clear();
        self.s_draws.clear();
        self.s_vdraws.clear();
        self.s_vparts.clear();
        self.cur_gpu_compute = false;
    }

    pub fn step(app: &mut ScultaApp, ctx: &egui::Context) {
        let Some(mut runner) = app.vfx_bench.take() else {
            return;
        };
        if runner.frame_wait > 0 {
            runner.frame_wait -= 1;
            app.vfx_bench = Some(runner);
            ctx.request_repaint();
            return;
        }

        match runner.phase {
            VfxBenchPhase::InitRun { run_idx } => {
                if run_idx >= runner.runs.len() {
                    runner.phase = VfxBenchPhase::Done;
                } else {
                    let plan = runner.runs[run_idx].clone();
                    if !sculta_core::project::sample_path(plan.glb_path).is_file() {
                        app.log(format!("VFX Bench missing GLB: {}", plan.glb_path));
                        runner.phase = VfxBenchPhase::InitRun { run_idx: run_idx + 1 };
                    } else {
                        app.show_home = false;
                        app.set_workspace(WorkspacePreset::Vfx);
                        let sc = load_scene_from_path(sculta_core::project::sample_path(plan.glb_path), app.settings.max_texture_dim)
                            .expect("Falha ao carregar asset de benchmark V3");
                        runner.cur_tris = sc.meshes.iter().map(|m| m.tri_count()).sum();
                        runner.cur_objects = sc.nodes.iter().filter(|n| !n.primitives.is_empty()).count();
                        assert!(runner.cur_objects > 0 && runner.cur_tris > 0, "Cena carregada vazia!");
                        app.install_scene(sc, plan.label, None);
                        app.camera.apply_preset(ViewPreset::Iso);
                        app.camera.frame_aabb(&app.scene.world_aabb);

                        app.vfx.effects.clear();
                        app.vfx.quality = plan.tier;
                        app.vfx.enabled = plan.vfx_on;
                        app.vfx.playing = plan.vfx_on;
                        app.settings.bloom_enabled = plan.vfx_on;
                        if plan.vfx_on && sculta_core::project::sample_path(plan.fx_path).is_file() {
                            if let Ok(file) = load_scultafx(&sculta_core::project::sample_path(plan.fx_path)) {
                                apply_scultafx_to_system(file, &mut app.vfx, &app.scene);
                                app.vfx.quality = plan.tier;
                                app.settings.bloom_enabled = app.vfx.post.bloom_enabled;
                            }
                        }
                        app.anim_playing = plan.animate_scene;
                        runner.clear_samples();
                        if let Ok(mut r) = app.renderer.lock() {
                            r.clear_frame_history();
                            r.invalidate(true);
                        }
                        runner.phase = VfxBenchPhase::Warmup {
                            run_idx,
                            started_at: Instant::now(),
                        };
                    }
                }
            }
            VfxBenchPhase::Warmup { run_idx, started_at } => {
                app.camera.yaw += 0.015;
                app.render_params.camera_moving = false;
                if let Ok(mut r) = app.renderer.lock() {
                    r.invalidate(false);
                }
                if started_at.elapsed() >= Duration::from_secs_f32(3.0) {
                    if let Ok(mut r) = app.renderer.lock() {
                        r.clear_frame_history();
                    }
                    runner.clear_samples();
                    runner.phase = VfxBenchPhase::Measure {
                        run_idx,
                        started_at: Instant::now(),
                        next_shot_idx: 0,
                    };
                }
            }
            VfxBenchPhase::Measure {
                run_idx,
                started_at,
                mut next_shot_idx,
            } => {
                let elapsed = started_at.elapsed().as_secs_f32();
                app.camera.yaw += 0.012;
                app.render_params.camera_moving = false;

                if let Ok(mut r) = app.renderer.lock() {
                    let d = &r.diagnostics;
                    if d.fps > 0.1 {
                        runner.s_fps.push(d.fps);
                        runner.s_low1.push(d.fps_1pct_low);
                        runner.s_p50.push(d.p50_ms);
                        runner.s_p95.push(d.p95_ms);
                        runner.s_p99.push(d.p99_ms);
                        runner.s_egui.push(d.egui_ms);
                        runner.s_cpu.push(d.cpu_submit_ms);
                        runner.s_sh.push(d.gpu_shadow_ms);
                        runner.s_mn.push(d.gpu_main_ms);
                        runner.s_vfx.push(d.gpu_vfx_ms);
                        runner.s_blm.push(d.gpu_bloom_ms);
                        runner.s_pst.push(d.gpu_post_ms);
                        runner.s_tot.push(d.gpu_total_ms);
                        runner.s_draws.push(d.draw_calls);
                        runner.s_vdraws.push(d.vfx_draw_calls);
                        runner.s_vparts.push(d.vfx_live_particles);
                        runner.cur_gpu_compute |= d.vfx_gpu_compute_active;
                    }
                    r.invalidate(false);
                }

                // Multi-timestamp visual inspection captures at 0.8s, 2.0s, 3.5s
                let plan = &runner.runs[run_idx];
                if plan.capture_shots {
                    let shot_times = [0.8_f32, 2.0_f32, 3.5_f32];
                    if next_shot_idx < shot_times.len() && elapsed >= shot_times[next_shot_idx] {
                        let out_png = runner
                            .out_dir
                            .join(format!("{}_t{}.png", plan.label, next_shot_idx + 1));
                        if let Ok(mut r) = app.renderer.lock() {
                            if let Ok(bytes) = r.render_to_png_bytes(
                                &mut app.scene,
                                &app.camera,
                                &app.settings,
                                &app.render_params,
                                Some(&mut app.vfx),
                                1024,
                                576,
                            ) {
                                let _ = fs::write(out_png, bytes);
                            }
                        }
                        if plan.label == "DEMO01_VacaSaturno" && next_shot_idx == 1 {
                            app.pending_ui_captures.push(PendingUiCapture {
                                save_path: Some(
                                    runner.out_dir.join("v3_ui_vfx_workspace.png").to_string_lossy().to_string(),
                                ),
                                reply: None,
                                requested_at: Instant::now(),
                            });
                            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
                        }
                        next_shot_idx += 1;
                    }
                }

                if elapsed >= 30.0 {
                    runner.phase = VfxBenchPhase::FinishRun { run_idx };
                } else {
                    runner.phase = VfxBenchPhase::Measure {
                        run_idx,
                        started_at,
                        next_shot_idx,
                    };
                }
            }
            VfxBenchPhase::FinishRun { run_idx } => {
                let plan = &runner.runs[run_idx];
                let avg_f32 = |v: &[f32]| -> f32 {
                    if v.is_empty() { 0.0 } else { v.iter().sum::<f32>() / v.len() as f32 }
                };
                let avg_usize = |v: &[usize]| -> usize {
                    if v.is_empty() { 0 } else { (v.iter().sum::<usize>() as f64 / v.len() as f64).round() as usize }
                };
                let diag = app.renderer.lock().map(|r| r.diagnostics.clone()).unwrap_or_default();
                let round2 = |x: f32| (x * 100.0).round() / 100.0;
                runner.results.push(VfxPassSampleSummary {
                    name: plan.label.to_string(),
                    path: plan.glb_path.to_string(),
                    objects: runner.cur_objects,
                    triangles: runner.cur_tris,
                    resolution: [diag.viewport_width, diag.viewport_height],
                    active_profile: diag.profile_name.clone(),
                    vfx_tier: plan.tier.label().to_string(),
                    repetition: plan.repetition,
                    vfx_enabled: plan.vfx_on,
                    duration_s: 30.0,
                    samples: runner.s_fps.len(),
                    fps_avg: (avg_f32(&runner.s_fps) * 10.0).round() / 10.0,
                    fps_1pct_low: (avg_f32(&runner.s_low1) * 10.0).round() / 10.0,
                    p50_ms: round2(avg_f32(&runner.s_p50)),
                    p95_ms: round2(avg_f32(&runner.s_p95)),
                    p99_ms: round2(avg_f32(&runner.s_p99)),
                    egui_ms: round2(avg_f32(&runner.s_egui)),
                    cpu_submit_ms: round2(avg_f32(&runner.s_cpu)),
                    gpu_shadow_ms: round2(avg_f32(&runner.s_sh)),
                    gpu_main_ms: round2(avg_f32(&runner.s_mn)),
                    gpu_vfx_ms: round2(avg_f32(&runner.s_vfx)),
                    gpu_bloom_ms: round2(avg_f32(&runner.s_blm)),
                    gpu_post_ms: round2(avg_f32(&runner.s_pst)),
                    gpu_total_ms: round2(avg_f32(&runner.s_tot)),
                    draw_calls: avg_usize(&runner.s_draws),
                    vfx_draw_calls: avg_usize(&runner.s_vdraws),
                    vfx_live_particles: avg_usize(&runner.s_vparts),
                    vfx_gpu_compute_active: runner.cur_gpu_compute,
                    ram_mb: diag.ram_mb,
                    shared_mem_mb: diag.shared_mem_mb,
                    vram_mb: diag.vram_estimated_mb,
                });
                runner.phase = VfxBenchPhase::InitRun { run_idx: run_idx + 1 };
                runner.frame_wait = 3;
            }
            VfxBenchPhase::Done => {
                if app.pending_ui_captures.is_empty() {
                    let diag = app.renderer.lock().map(|r| r.diagnostics.clone()).unwrap_or_default();
                    let report = json!({
                        "adapter": diag.adapter_name,
                        "backend": diag.backend,
                        "profile": diag.profile_name,
                        "gpu_timestamps_supported": diag.gpu_timestamps_supported,
                        "runs": runner.results,
                    });
                    let _ = fs::write(&runner.out_json, serde_json::to_string_pretty(&report).unwrap_or_default());
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    return;
                }
            }
        }

        app.vfx_bench = Some(runner);
        ctx.request_repaint();
    }
}
