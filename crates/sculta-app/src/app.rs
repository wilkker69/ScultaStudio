#![allow(clippy::too_many_arguments)]
use crate::alloc_tracker;
use crate::asset_cache::AsyncImageCache;
use crate::diag_worker::AsyncDiagWorker;
use crate::gizmo::{
    apply_gizmo_drag, draw_3d_gizmo, hit_test_gizmo, interact_and_draw_orientation_gizmo,
    GizmoDragState, GizmoHandle, TransformTool,
};
use crate::home::{self, HomeAction};
use crate::icons::{self, Icon};
use crate::keymap::{KeyAction, Keymap};
use crate::outliner::OutlinerCache;
use crate::theme::{
    self, ACCENT_CYAN, ACCENT_GREEN, ACCENT_ORANGE, ACCENT_RED, BG_DEEP, BG_SURFACE,
    BORDER_SUBTLE, TEXT_DIM, TEXT_PRIMARY, TEXT_SECONDARY,
};
use crate::timeline::TimelineState;
use crate::vfx_bench::VfxBenchRunner;
use crate::vfx_graph_ui::{self, VfxGraphUiState};
use crate::vfx_ui::{self, VfxUiAction, VfxUiState};
use crate::widgets;
use crate::LaunchOptions;
use crossbeam_channel::{Receiver, Sender};
use egui::{vec2, Color32, Pos2, Rect, Sense, Stroke};
use egui_dock::{DockArea, DockState, NodeIndex, TabViewer};
use glam::{Quat, Vec3};
use sculta_bridge::{
    generate_instance_id, generate_session_token, now_ms, start_studio_bridge_managed,
    BridgeResponse, InstanceRecord, StudioBridgeHandle, WindowStateInfo,
};
use sculta_core::{
    discover_workspace_assets, export_glb, export_obj, export_uv_guides, load_project_file,
    load_recent_projects, load_scene_from_bytes, load_scene_from_path,
    mesh_ops::{apply_edit_op, EditMode, EditOp},
    pack_uvs, push_recent_project, save_project_file, unwrap_box, CameraState, FormaRuntime,
    HistoryStack, MaterialData, MeshDiagnostics, MeshSelection, ProjectFile, ReferenceImage,
    ReferenceMode, Scene, StudioAssetEntry, UvAnalysis, UvOverlap, ViewPreset,
};
use sculta_render::{
    GraphicsPreset, GraphicsSettings, LodBias, RenderParams, ScultaRenderer, ShadingMode,
    TextureChannelView,
};
use sculta_vfx::{
    apply_scultafx_to_system, load_scultafx, save_scultafx, ScultaFxFile, VfxAttachTarget,
    VfxPreset, VfxSystem,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum StudioTab {
    Viewport,
    AssetBrowser,
    Outliner,
    Inspector,
    Modelagem,
    UvReferencia,
    Animacao,
    RenderDiagnostico,
    IaBridge,
    VfxLibrary,
    VfxInspector,
    VfxTimeline,
    VfxGraph,
}

impl StudioTab {
    fn title(&self) -> &'static str {
        match self {
            Self::Viewport => "Viewport 3D",
            Self::AssetBrowser => "Assets",
            Self::Outliner => "Outliner",
            Self::Inspector => "Inspector",
            Self::Modelagem => "Modelagem / Forma",
            Self::UvReferencia => "UV & Referências",
            Self::Animacao => "Timeline & Graph",
            Self::RenderDiagnostico => "Render & Diagnóstico",
            Self::IaBridge => "IA Live & Console",
            Self::VfxLibrary => "Biblioteca VFX",
            Self::VfxInspector => "Propriedades VFX",
            Self::VfxTimeline => "VFX Timeline",
            Self::VfxGraph => "Grafo de Nós VFX",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum WorkspacePreset {
    Modelagem,
    Materiais,
    UvEditing,
    Animacao,
    Renderizacao,
    Ia,
    Vfx,
}

impl WorkspacePreset {
    pub(crate) fn all() -> &'static [Self] {
        &[
            Self::Modelagem,
            Self::Materiais,
            Self::UvEditing,
            Self::Animacao,
            Self::Renderizacao,
            Self::Ia,
            Self::Vfx,
        ]
    }

    pub(crate) fn label(&self) -> &'static str {
        match self {
            Self::Modelagem => "Modelagem",
            Self::Materiais => "Materiais",
            Self::UvEditing => "UV Editing",
            Self::Animacao => "Animação",
            Self::Renderizacao => "Renderização",
            Self::Ia => "IA",
            Self::Vfx => "VFX",
        }
    }
}

enum AsyncLoadResult {
    Loaded {
        gen: u64,
        label: String,
        path: String,
        scene: Box<Scene>,
        forma_code: Option<String>,
        ref_path: Option<String>,
        elapsed_ms: f64,
    },
    Failed(String),
}

struct AiLogItem {
    time: String,
    action: String,
    detail: String,
    ok: bool,
}

pub(crate) struct PendingUiCapture {
    pub(crate) save_path: Option<String>,
    pub(crate) reply: Option<Sender<BridgeResponse>>,
    pub(crate) requested_at: Instant,
}

pub(crate) struct PendingReadyWaiter {
    pub(crate) target_frame: u64,
    pub(crate) reply: Sender<BridgeResponse>,
    pub(crate) base_payload: Value,
    pub(crate) requested_at: Instant,
    pub(crate) timeout: Duration,
}

#[derive(Clone, Debug, Serialize)]
struct InteractiveAssetReport {
    name: String,
    switch_load_ms: f64,
    gpu_upload_ms: f64,
    selection_ms: f64,
    draw_calls_idle: usize,
    draw_calls_selected: usize,
    batched_draws: usize,
    instanced_draws: usize,
    unbatched_primitives: usize,
    fps_avg: f32,
    fps_1pct_low: f32,
    p50_ms: f32,
    p95_ms: f32,
    p99_ms: f32,
    egui_ms: f32,
    cpu_submit_ms: f32,
    gpu_shadow_ms: f32,
    gpu_main_ms: f32,
    gpu_fxaa_ms: f32,
    gpu_total_ms: f32,
    input_latency_ms: f32,
    allocs_per_frame: u64,
    alloc_kb_per_frame: f64,
    cpu_to_gpu_kb_frame: f64,
    ram_mb: f32,
    shared_mem_mb: f32,
    vram_mb: f32,
    effective_scale_orbit: f32,
    triangles: usize,
    objects: usize,
}

enum BenchPhase {
    CaptureHome,
    RunAsset { idx: usize, step: u32 },
    Done,
}

struct InteractiveBenchRunner {
    out_json: String,
    out_dir: std::path::PathBuf,
    targets: Vec<(&'static str, &'static str, bool, WorkspacePreset, Option<&'static str>)>,
    phase: BenchPhase,
    frame_wait: u32,
    results: Vec<InteractiveAssetReport>,
    cur_load_ms: f64,
    cur_up_ms: f64,
    cur_sel_ms: f64,
    cur_draws_idle: usize,
    cur_draws_sel: usize,
    orbit_fps: Vec<f32>,
    orbit_p50: Vec<f32>,
    orbit_p95: Vec<f32>,
    orbit_p99: Vec<f32>,
    orbit_low1: Vec<f32>,
    orbit_egui: Vec<f32>,
    orbit_cpu: Vec<f32>,
    orbit_gpu_sh: Vec<f32>,
    orbit_gpu_mn: Vec<f32>,
    orbit_gpu_aa: Vec<f32>,
    orbit_gpu_tot: Vec<f32>,
    orbit_input: Vec<f32>,
    orbit_allocs: Vec<u64>,
    orbit_alloc_bytes: Vec<u64>,
    orbit_gpu_bytes: Vec<u64>,
}

impl InteractiveBenchRunner {
    fn new(out_json: String) -> Self {
        let out_dir = Path::new(&out_json)
            .parent()
            .unwrap_or_else(|| Path::new("bench/out"))
            .to_path_buf();
        let _ = fs::create_dir_all(&out_dir);
        Self {
            out_json,
            out_dir,
            targets: vec![
                ("LuaDeIris", "demos/LuaDeIris/LuaDeIris.glb", true, WorkspacePreset::Animacao, None),
                ("VacaSaturno", "VacaSaturno/VacaSaturno.glb", false, WorkspacePreset::Modelagem, Some("v2_ui_vaca_gizmo.png")),
                ("SubaruAnime", "Roblox/EstilosAnime/Atelie/Subaru/SubaruAnime.glb", false, WorkspacePreset::Modelagem, None),
                ("SubaruMovimento", "Roblox/EstilosAnime/Atelie/Subaru/SubaruMovimento.glb", true, WorkspacePreset::Animacao, Some("v2_ui_subaru_anim.png")),
                ("BrasaMovimento", "Roblox/EstilosAnime/Atelie/GLB/BrasaMovimento.glb", true, WorkspacePreset::Animacao, None),
                ("ChaleLowPoly_Codex", "codex_cottage_skill/cottage_textured.glb", false, WorkspacePreset::Modelagem, Some("v2_ui_chale.png")),
                ("ChaleV2_Animated", "lowpoly_cottage_v2/cottage_v2_animated.glb", true, WorkspacePreset::Modelagem, None),
                ("GuinchoManual", "GuinchoManual/guincho_animated.glb", true, WorkspacePreset::Animacao, Some("v2_ui_guincho.png")),
            ],
            phase: BenchPhase::CaptureHome,
            frame_wait: 0,
            results: Vec::new(),
            cur_load_ms: 0.0,
            cur_up_ms: 0.0,
            cur_sel_ms: 0.0,
            cur_draws_idle: 0,
            cur_draws_sel: 0,
            orbit_fps: Vec::new(),
            orbit_p50: Vec::new(),
            orbit_p95: Vec::new(),
            orbit_p99: Vec::new(),
            orbit_low1: Vec::new(),
            orbit_egui: Vec::new(),
            orbit_cpu: Vec::new(),
            orbit_gpu_sh: Vec::new(),
            orbit_gpu_mn: Vec::new(),
            orbit_gpu_aa: Vec::new(),
            orbit_gpu_tot: Vec::new(),
            orbit_input: Vec::new(),
            orbit_allocs: Vec::new(),
            orbit_alloc_bytes: Vec::new(),
            orbit_gpu_bytes: Vec::new(),
        }
    }

    fn reset_orbit_samples(&mut self) {
        self.orbit_fps.clear();
        self.orbit_p50.clear();
        self.orbit_p95.clear();
        self.orbit_p99.clear();
        self.orbit_low1.clear();
        self.orbit_egui.clear();
        self.orbit_cpu.clear();
        self.orbit_gpu_sh.clear();
        self.orbit_gpu_mn.clear();
        self.orbit_gpu_aa.clear();
        self.orbit_gpu_tot.clear();
        self.orbit_input.clear();
        self.orbit_allocs.clear();
        self.orbit_alloc_bytes.clear();
        self.orbit_gpu_bytes.clear();
    }
}

pub struct ScultaApp {
    pub(crate) wgpu_rs: eframe::egui_wgpu::RenderState,
    pub(crate) renderer: Arc<Mutex<ScultaRenderer>>,
    pub(crate) viewport_tex_id: egui::TextureId,

    pub(crate) scene: Scene,
    pub(crate) camera: CameraState,
    pub(crate) settings: GraphicsSettings,
    pub(crate) render_params: RenderParams,
    pub(crate) history: HistoryStack,
    selection: MeshSelection,
    selected_nodes: Vec<usize>,
    pub(crate) active_node: Option<usize>,
    transform_tool: TransformTool,
    gizmo_hover: Option<GizmoHandle>,
    gizmo_drag: Option<GizmoDragState>,
    snap_enabled: bool,
    snap_step: f32,

    // Workspace & Persistent Layouts
    pub(crate) layouts: HashMap<WorkspacePreset, DockState<StudioTab>>,
    pub(crate) workspace: WorkspacePreset,
    pub(crate) fullscreen: bool,
    pub(crate) presentation_mode: bool,

    // Home screen & Keymap
    pub(crate) show_home: bool,
    show_home_on_startup: bool,
    home_search: String,
    home_category: String,
    keymap: Keymap,
    rebinding_action: Option<KeyAction>,
    material_preview: widgets::MaterialPreview,
    pub(crate) show_commands: bool,
    command_filter: String,
    command_row: usize,
    show_shortcuts: bool,
    show_about: bool,

    // Assets, Async loading & Workers
    workspace_root: String,
    assets: Vec<StudioAssetEntry>,
    asset_filter: String,
    image_cache: AsyncImageCache,
    diag_worker: AsyncDiagWorker,
    pub(crate) loading_active: bool,
    async_load_gen: u64,
    load_tx: Sender<AsyncLoadResult>,
    load_rx: Receiver<AsyncLoadResult>,
    pub(crate) recent_projects: Vec<String>,

    // Outliner & Modeling
    outliner_filter: String,
    pub(crate) outliner_cache: OutlinerCache,
    last_diag: Option<MeshDiagnostics>,
    extrude_dist: f32,
    inset_amt: f32,
    bevel_amt: f32,

    // Forma native WASM runtime
    forma: Option<FormaRuntime>,
    pub(crate) forma_code: String,
    forma_strict: bool,
    forma_output: String,

    // UV & References
    uv_wire: Option<egui::TextureHandle>,
    pub(crate) uv_analysis: Option<UvAnalysis>,
    pub(crate) uv_overlaps: Vec<UvOverlap>,
    pub(crate) references: Vec<ReferenceImage>,
    pub(crate) active_ref_idx: Option<usize>,

    // Animation & Timeline
    pub(crate) active_clip: usize,
    pub(crate) anim_playing: bool,
    anim_loop: bool,
    anim_speed: f32,
    pub(crate) anim_time: f32,
    last_anim_tick: Instant,
    pub(crate) timeline: TimelineState,
    video_export_status: String,

    // Real-Time VFX System (V3)
    pub(crate) vfx: VfxSystem,
    pub(crate) vfx_ui: VfxUiState,
    pub(crate) vfx_graph_ui: VfxGraphUiState,
    pub(crate) vfx_undo_stack: Vec<(String, String)>,
    pub(crate) vfx_redo_stack: Vec<(String, String)>,
    pub(crate) vfx_tx_snapshot: Option<(String, String)>,
    pub(crate) pending_vfx_path: Option<String>,
    pub(crate) loaded_vfx_path: Option<String>,
    pub(crate) vfx_bench: Option<VfxBenchRunner>,

    // Multi-Instance Identity, AI Bridge, UI Screenshots & Console
    pub(crate) instance_id: String,
    pub(crate) own_hwnd: isize,
    shared_hwnd: Arc<AtomicIsize>,
    pub(crate) show_gizmos: bool,
    pub(crate) dirty_scene: bool,
    pub(crate) dirty_vfx: bool,
    pub(crate) rendered_frame_count: u64,
    last_registry_sync: Instant,
    bridge: Option<StudioBridgeHandle>,
    ai_logs: Vec<AiLogItem>,
    console_logs: Vec<String>,
    pub(crate) pending_ui_captures: Vec<PendingUiCapture>,
    pub(crate) pending_ready_waiters: Vec<PendingReadyWaiter>,
    last_autosave: Instant,
    last_egui_ms: f32,
    last_input_latency_ms: f32,
    interactive_bench: Option<InteractiveBenchRunner>,
}

impl ScultaApp {
    pub fn new(cc: &eframe::CreationContext<'_>, launch: LaunchOptions) -> Self {
        theme::apply_sculta_theme(&cc.egui_ctx);

        let wgpu_rs = cc
            .wgpu_render_state
            .as_ref()
            .expect("Sculta Studio requer backend wgpu ativo");
        let adapter_info = wgpu_rs.adapter.get_info();

        let auto_preset = match launch.profile_override.as_deref().map(str::to_lowercase).as_deref() {
            Some("economico") | Some("econômico") => GraphicsPreset::Economico,
            Some("equilibrado") => GraphicsPreset::Equilibrado,
            Some("alto") => GraphicsPreset::Alto,
            Some("ultra") => GraphicsPreset::Ultra,
            Some("inteluhd730") | Some("auto") => GraphicsPreset::IntelUhd730,
            _ => GraphicsPreset::auto_for_adapter(&adapter_info.name),
        };
        let settings = auto_preset.settings();

        let mut renderer = ScultaRenderer::new(
            wgpu_rs.device.clone(),
            wgpu_rs.queue.clone(),
            &adapter_info,
            &settings,
        )
        .expect("Falha ao inicializar ScultaRenderer wgpu");

        let tex_id = wgpu_rs.renderer.write().register_native_texture(
            &wgpu_rs.device,
            renderer.color_view(),
            wgpu::FilterMode::Linear,
        );

        let workspace_root = sculta_core::project::workspace_root().to_string_lossy().into_owned();
        let assets = discover_workspace_assets(&workspace_root);
        let forma = FormaRuntime::load_default().ok();

        let own_hwnd = crate::win32_window::extract_hwnd_from_cc(cc);
        let shared_hwnd = Arc::new(AtomicIsize::new(own_hwnd));
        let pid = std::process::id();
        let instance_id = launch
            .instance_id_override
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| generate_instance_id(pid));

        let (load_tx, load_rx) = crossbeam_channel::unbounded();
        let mut scene = Scene::default();
        scene.name = "Cena Inicial".to_string();
        renderer.upload_scene(&scene, &settings);

        let (saved_ws, mut layouts) = load_layouts_v3();
        let initial_ws = launch
            .workspace_override
            .as_deref()
            .and_then(crate::studio_bridge_actions::parse_workspace)
            .unwrap_or(saved_ws);
        layouts
            .entry(initial_ws)
            .or_insert_with(|| build_workspace_dock(initial_ws));

        let show_home_pref = load_show_home_pref();
        let open_path_given = launch.open_path.is_some();
        let bench_runner = launch.bench_interactive_out.map(InteractiveBenchRunner::new);
        let vfx_bench_runner = launch.bench_vfx_out.map(VfxBenchRunner::new);
        let show_home = if bench_runner.is_some() {
            true
        } else if vfx_bench_runner.is_some() || open_path_given {
            false
        } else {
            show_home_pref
        };

        let mut render_params = RenderParams::default();
        if launch.no_grid {
            render_params.show_grid = false;
        }

        if launch.start_maximized {
            crate::win32_window::maximize_window(own_hwnd, false, false, 0);
        } else if !launch.start_hidden && bench_runner.is_none() && vfx_bench_runner.is_none() {
            crate::win32_window::show_window_normal(own_hwnd, false, false, 0);
        }

        let init_win_state = crate::win32_window::query_window_state(own_hwnd, false, false, 0);
        let init_record = InstanceRecord {
            instance_id: instance_id.clone(),
            pid,
            hwnd: own_hwnd.max(0) as u64,
            port: launch.port_override.unwrap_or(8787),
            host: "127.0.0.1".to_string(),
            session_token: generate_session_token(),
            project_name: scene.name.clone(),
            project_path: launch.open_path.clone(),
            vfx_path: launch.open_vfx_path.clone(),
            window_title: format!("Sculta Studio — {} [{}]", scene.name, instance_id),
            window_state: init_win_state,
            workspace: initial_ws.label().to_string(),
            show_home,
            unsaved_changes: false,
            started_at_ms: now_ms(),
            last_active_ms: now_ms(),
            version: "0.4.0".to_string(),
            api_version: 2,
            capabilities: crate::studio_bridge_actions::studio_capabilities_list(),
        };

        let wake_ctx = cc.egui_ctx.clone();
        let wake_hwnd = shared_hwnd.clone();
        let bridge = start_studio_bridge_managed(
            launch.port_override,
            init_record,
            Arc::new(move || {
                wake_ctx.request_repaint();
                crate::win32_window::nudge_window_loop(wake_hwnd.load(Ordering::Relaxed));
            }),
        )
        .ok();

        let mut app = Self {
            wgpu_rs: wgpu_rs.clone(),
            renderer: Arc::new(Mutex::new(renderer)),
            viewport_tex_id: tex_id,
            scene,
            camera: CameraState::default(),
            settings,
            render_params,
            history: HistoryStack::new(40),
            selection: MeshSelection::default(),
            selected_nodes: Vec::new(),
            active_node: None,
            transform_tool: TransformTool::Select,
            gizmo_hover: None,
            gizmo_drag: None,
            snap_enabled: false,
            snap_step: 0.1,
            layouts,
            workspace: initial_ws,
            fullscreen: false,
            presentation_mode: false,
            show_home,
            show_home_on_startup: show_home_pref,
            home_search: String::new(),
            home_category: String::new(),
            keymap: Keymap::load(),
            rebinding_action: None,
            material_preview: Default::default(),
            show_commands: false,
            command_filter: String::new(),
            command_row: 0,
            show_shortcuts: false,
            show_about: false,
            workspace_root,
            assets,
            asset_filter: String::new(),
            image_cache: AsyncImageCache::new(80 * 1024 * 1024, cc.egui_ctx.clone()),
            diag_worker: AsyncDiagWorker::new(cc.egui_ctx.clone()),
            loading_active: false,
            async_load_gen: 0,
            load_tx,
            load_rx,
            recent_projects: load_recent_projects(),
            outliner_filter: String::new(),
            outliner_cache: OutlinerCache::default(),
            last_diag: None,
            extrude_dist: 0.15,
            inset_amt: 0.25,
            bevel_amt: 0.08,
            forma,
            forma_code: String::from("# Exemplo Forma-Pipe nativo\nbox_demo = box(1.2, 0.8, 0.8) | mat(\"steel\", color=(0.82, 0.48, 0.14), metallic=0.6, roughness=0.35)\n"),
            forma_strict: true,
            forma_output: "Runtime nativo Forma (wasmi) pronto.".to_string(),
            uv_wire: None,
            uv_analysis: None,
            uv_overlaps: Vec::new(),
            references: Vec::new(),
            active_ref_idx: None,
            active_clip: 0,
            anim_playing: launch.auto_play,
            anim_loop: true,
            anim_speed: 1.0,
            anim_time: 0.0,
            last_anim_tick: Instant::now(),
            timeline: TimelineState::default(),
            video_export_status: String::new(),
            vfx: {
                let mut v = VfxSystem::default();
                v.playing = launch.auto_play;
                v
            },
            vfx_ui: VfxUiState::default(),
            vfx_graph_ui: VfxGraphUiState::default(),
            vfx_undo_stack: Vec::new(),
            vfx_redo_stack: Vec::new(),
            vfx_tx_snapshot: None,
            pending_vfx_path: launch.open_vfx_path,
            loaded_vfx_path: None,
            vfx_bench: vfx_bench_runner,
            instance_id,
            own_hwnd,
            shared_hwnd,
            show_gizmos: true,
            dirty_scene: false,
            dirty_vfx: false,
            rendered_frame_count: 0,
            last_registry_sync: Instant::now(),
            bridge,
            ai_logs: Vec::new(),
            console_logs: vec![format!(
                "[GPU] {} ({:?}) | Perfil: {} | TimestampQuery: {}",
                adapter_info.name,
                adapter_info.backend,
                auto_preset.label(),
                cc.wgpu_render_state.as_ref().map_or(false, |w| w.device.features().contains(wgpu::Features::TIMESTAMP_QUERY))
            )],
            pending_ui_captures: Vec::new(),
            pending_ready_waiters: Vec::new(),
            last_autosave: Instant::now(),
            last_egui_ms: 0.0,
            last_input_latency_ms: 0.0,
            interactive_bench: bench_runner,
        };

        if let Some(b) = &app.bridge {
            app.console_logs.push(format!("[IA Bridge] MCP {} escutando em http://{}", b.instance_id, b.bound_addr));
        }

        if let Some(op) = launch.open_path {
            app.start_async_load_path(op, Some(cc.egui_ctx.clone()));
        } else if !launch.no_auto_load && app.interactive_bench.is_none() && app.vfx_bench.is_none() {
            if let Some(first) = app.assets.first().cloned() {
                app.start_async_load_asset(&first, Some(cc.egui_ctx.clone()));
            }
        }
        cc.egui_ctx.send_viewport_cmd(egui::ViewportCommand::Title(app.window_title_string()));

        app
    }

    pub(crate) fn log(&mut self, msg: impl Into<String>) {
        let s = msg.into();
        self.console_logs.push(s);
        if self.console_logs.len() > 200 {
            self.console_logs.remove(0);
        }
    }

    fn start_async_load_asset(&mut self, entry: &StudioAssetEntry, wake_ctx: Option<egui::Context>) {
        self.loading_active = true;
        self.async_load_gen = self.async_load_gen.wrapping_add(1);
        let gen = self.async_load_gen;
        let path = entry.glb_path.clone();
        let label = entry.label.clone();
        let forma_path = entry.forma_path.clone();
        let ref_path = entry.reference_path.clone();
        let max_dim = self.settings.max_texture_dim;
        let tx = self.load_tx.clone();

        std::thread::spawn(move || {
            let t0 = Instant::now();
            match load_scene_from_path(&path, max_dim) {
                Ok(scene) => {
                    let forma_code = forma_path.and_then(|fp| fs::read_to_string(fp).ok());
                    let _ = tx.send(AsyncLoadResult::Loaded {
                        gen,
                        label,
                        path,
                        scene: Box::new(scene),
                        forma_code,
                        ref_path,
                        elapsed_ms: t0.elapsed().as_secs_f64() * 1000.0,
                    });
                }
                Err(e) => {
                    let _ = tx.send(AsyncLoadResult::Failed(format!("Erro ao carregar {path}: {e}")));
                }
            }
            if let Some(c) = wake_ctx {
                c.request_repaint();
            }
        });
    }

    fn start_async_load_path(&mut self, path: String, wake_ctx: Option<egui::Context>) {
        self.loading_active = true;
        self.async_load_gen = self.async_load_gen.wrapping_add(1);
        let gen = self.async_load_gen;
        let max_dim = self.settings.max_texture_dim;
        let tx = self.load_tx.clone();
        let label = Path::new(&path)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Modelo")
            .to_string();

        std::thread::spawn(move || {
            let t0 = Instant::now();
            match load_scene_from_path(&path, max_dim) {
                Ok(scene) => {
                    let _ = tx.send(AsyncLoadResult::Loaded {
                        gen,
                        label,
                        path,
                        scene: Box::new(scene),
                        forma_code: None,
                        ref_path: None,
                        elapsed_ms: t0.elapsed().as_secs_f64() * 1000.0,
                    });
                }
                Err(e) => {
                    let _ = tx.send(AsyncLoadResult::Failed(format!("Erro ao carregar {path}: {e}")));
                }
            }
            if let Some(c) = wake_ctx {
                c.request_repaint();
            }
        });
    }

    pub(crate) fn install_scene(&mut self, scene: Scene, label: &str, switch_ms: Option<f64>) -> f64 {
        let t_up = Instant::now();
        self.async_load_gen = self.async_load_gen.wrapping_add(1);
        self.loading_active = false;
        self.history.clear();
        self.vfx_undo_stack.clear();
        self.vfx_redo_stack.clear();
        self.vfx_tx_snapshot = None;
        self.diag_worker.clear_cache();
        self.gizmo_drag = None;
        self.material_preview = Default::default();
        self.scene = scene;
        self.active_node = self.scene.nodes.iter().position(|n| !n.primitives.is_empty());
        self.selected_nodes = self.active_node.into_iter().collect();
        self.render_params.selected_node = self.active_node;
        self.selection.clear();
        self.active_clip = 0;
        self.anim_time = 0.0;
        self.anim_playing = !self.scene.animations.is_empty();
        self.camera.apply_preset(ViewPreset::Iso);
        self.camera.frame_aabb(&self.scene.world_aabb);
        self.outliner_cache.mark_dirty();

        self.request_active_mesh_analysis();

        let mut gpu_up_ms = 0.0;
        if let Ok(mut r) = self.renderer.lock() {
            r.upload_scene(&self.scene, &self.settings);
            gpu_up_ms = t_up.elapsed().as_secs_f64() * 1000.0;
            if let Some(sw) = switch_ms {
                r.diagnostics.project_switch_ms = sw as f32;
            }
            r.invalidate(true);
            r.clear_frame_history();
        }
        self.log(format!(
            "Cena '{label}' pronta ({} objetos, GPU upload {:.1} ms).",
            self.scene.nodes.len(),
            gpu_up_ms
        ));
        gpu_up_ms
    }

    fn select_single_node(&mut self, node_idx: Option<usize>, multi: bool) -> f64 {
        let t0 = Instant::now();
        let next = update_node_selection(&mut self.selected_nodes, node_idx, multi);
        if next.is_none() || self.active_node != next {
            self.selection.clear();
            self.gizmo_hover = None;
            self.render_params.edit_selection = None;
        }
        self.active_node = next;
        self.render_params.selected_node = next;
        self.request_active_mesh_analysis();
        let sel_ms = t0.elapsed().as_secs_f64() * 1000.0;
        if let Ok(mut r) = self.renderer.lock() {
            r.diagnostics.selection_ms = sel_ms as f32;
            r.invalidate(false);
        }
        sel_ms
    }

    /// Requests cached or background-computed mesh/UV diagnostics (never stalls the UI thread!).
    pub(crate) fn request_active_mesh_analysis(&mut self) {
        self.last_diag=None;
        self.uv_wire=None;
        self.uv_analysis=None;
        self.uv_overlaps.clear();
        self.diag_worker.cancel_pending();
        let Some(n_idx) = self.active_node else {
            return;
        };
        let Some(&p_idx) = self.scene.nodes.get(n_idx).and_then(|n| n.primitives.first()) else {
            return;
        };
        let Some(mesh) = self.scene.meshes.get(p_idx) else {
            return;
        };
        if let Some(cached) = self.diag_worker.request_or_get(p_idx, mesh) {
            self.uv_wire=cached.wire.clone();
            self.last_diag = Some(cached.diag.clone());
            self.uv_analysis = Some(cached.uv.clone());
            self.uv_overlaps = cached.overlaps.clone();
        }
    }

    fn active_mesh(&self) -> Option<&sculta_core::MeshData> {
        let n_idx = self.active_node?;
        let p_idx = *self.scene.nodes.get(n_idx)?.primitives.first()?;
        self.scene.meshes.get(p_idx)
    }

    fn active_mesh_mut(&mut self) -> Option<&mut sculta_core::MeshData> {
        let n_idx = self.active_node?;
        let p_idx = *self.scene.nodes.get(n_idx)?.primitives.first()?;
        self.scene.meshes.get_mut(p_idx)
    }

    fn run_edit_op(&mut self, op: EditOp, label: &str) {
        self.history.push(&self.scene, label, false);
        let mut sel = self.selection.clone();
        let Some(mesh) = self.active_mesh_mut() else {
            self.log("Selecione um objeto com malha primeiro.");
            return;
        };
        let msg = apply_edit_op(mesh, &mut sel, &op);
        self.selection = sel;
        self.scene.scene_version += 1;
        self.scene.update_world_transforms();
        if let Some(idx) = self.active_node {
            if let Ok(mut r) = self.renderer.lock() {
                r.notify_static_node_modified(idx);
            }
        }
        self.request_active_mesh_analysis();
        self.log(msg);
    }

    pub(crate) fn compile_forma_live(&mut self, code: &str, strict: bool) -> Result<String, String> {
        let Some(rt) = &self.forma else {
            return Err("Runtime forma.wasm não encontrado".to_string());
        };
        let res = rt.eval_pipe(code, strict).map_err(|e| e.to_string())?;
        if let Some(bytes) = res.glb_bytes {
            let new_scene = load_scene_from_bytes(&bytes, "Forma_Live", self.settings.max_texture_dim)
                .map_err(|e| e.to_string())?;
            self.history.push(&self.scene, "Compilar .forma", false);
            self.material_preview = Default::default();
            self.scene = new_scene;
            self.active_node = self.scene.nodes.iter().position(|n| !n.primitives.is_empty());
            self.selected_nodes = self.active_node.into_iter().collect();
            self.render_params.selected_node = self.active_node;
            self.outliner_cache.mark_dirty();
            self.request_active_mesh_analysis();
            if let Ok(mut r) = self.renderer.lock() {
                r.upload_scene(&self.scene, &self.settings);
                r.invalidate(true);
            }
        }
        Ok(format!("OK ({:.1} ms)\n{}", res.duration_ms, res.summary_text))
    }

    pub(crate) fn set_workspace(&mut self, ws: WorkspacePreset) {
        self.workspace = ws;
        if !self.layouts.contains_key(&ws) {
            self.layouts.insert(ws, build_workspace_dock(ws));
        }
    }

    pub(crate) fn bridge_port(&self) -> u16 {
        self.bridge.as_ref().map(|b| b.port).unwrap_or(0)
    }

    pub(crate) fn refresh_hwnd(&mut self) {
        if self.own_hwnd == 0 {
            let h = crate::win32_window::find_own_hwnd_by_pid();
            if h != 0 {
                self.own_hwnd = h;
                self.shared_hwnd.store(h, Ordering::Relaxed);
            }
        }
    }

    pub(crate) fn current_window_state(&self) -> WindowStateInfo {
        crate::win32_window::query_window_state(
            self.own_hwnd,
            self.fullscreen,
            !self.loading_active && self.rendered_frame_count > 0,
            self.rendered_frame_count,
        )
    }

    pub(crate) fn window_title_string(&self) -> String {
        let short_id = self
            .instance_id
            .rsplit('-')
            .next()
            .unwrap_or(&self.instance_id);
        format!("Sculta Studio — {} [{}]", self.scene.name, short_id)
    }

    pub(crate) fn sync_instance_registry(&mut self) {
        self.refresh_hwnd();
        let ws = self.current_window_state();
        let title = self.window_title_string();
        let proj_name = self.scene.name.clone();
        let proj_path = self.scene.source_path.clone();
        let vfx_path = self.loaded_vfx_path.clone();
        let workspace_lbl = self.workspace.label().to_string();
        let show_home = self.show_home;
        let unsaved = self.dirty_scene || self.dirty_vfx;
        let hwnd_u64 = self.own_hwnd.max(0) as u64;
        if let Some(b) = &self.bridge {
            b.update_record(|rec| {
                rec.hwnd = hwnd_u64;
                rec.project_name = proj_name;
                rec.project_path = proj_path;
                rec.vfx_path = vfx_path;
                rec.window_title = title;
                rec.window_state = ws;
                rec.workspace = workspace_lbl;
                rec.show_home = show_home;
                rec.unsaved_changes = unsaved;
            });
        }
        self.last_registry_sync = Instant::now();
    }

    pub(crate) fn reset_current_workspace_layout(&mut self) {
        self.layouts.insert(self.workspace, build_workspace_dock(self.workspace));
    }

    pub(crate) fn ensure_tab_open(&mut self, tab: StudioTab) {
        let dock = self
            .layouts
            .entry(self.workspace)
            .or_insert_with(|| build_workspace_dock(self.workspace));
        if dock.find_tab(&tab).is_none() {
            dock.push_to_focused_leaf(tab);
        }
    }

    pub(crate) fn focus_tab(&mut self, tab: StudioTab) {
        self.ensure_tab_open(tab);
        if let Some(dock) = self.layouts.get_mut(&self.workspace) {
            if let Some(loc) = dock.find_tab(&tab) {
                dock.set_active_tab(loc);
            }
        }
    }

    pub(crate) fn close_tab(&mut self, tab: StudioTab) {
        if let Some(dock) = self.layouts.get_mut(&self.workspace) {
            if let Some(loc) = dock.find_tab(&tab) {
                dock.remove_tab(loc);
            }
        }
    }

    pub(crate) fn open_tab_titles(&self) -> Vec<&'static str> {
        let Some(dock) = self.layouts.get(&self.workspace) else {
            return Vec::new();
        };
        dock.iter_all_tabs().map(|(_, t)| t.title()).collect()
    }

    pub(crate) fn set_transform_tool_by_name(&mut self, name: &str) {
        self.transform_tool = match name.trim().to_lowercase().as_str() {
            "move" | "mover" | "translate" => TransformTool::Move,
            "rotate" | "rotacionar" => TransformTool::Rotate,
            "scale" | "escalar" => TransformTool::Scale,
            _ => TransformTool::Select,
        };
    }

    pub(crate) fn set_anim_loop(&mut self, lp: bool) {
        self.anim_loop = lp;
    }

    pub(crate) fn set_anim_speed(&mut self, sp: f32) {
        self.anim_speed = sp.clamp(0.05, 10.0);
    }

    pub(crate) fn add_reference_from_bridge(&mut self, path: &str) {
        let name = Path::new(path)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Ref")
            .to_string();
        self.references.push(ReferenceImage {
            name,
            path: path.to_string(),
            view_binding: "Iso".to_string(),
            offset: [0.0, 0.0],
            scale: 1.0,
            rotation_deg: 0.0,
            opacity: 0.45,
            visible: true,
            mode: ReferenceMode::Overlay,
        });
        self.active_ref_idx = Some(self.references.len() - 1);
    }

    fn drain_ready_waiters(&mut self) {
        if self.pending_ready_waiters.is_empty() {
            return;
        }
        let mut remaining = Vec::new();
        let waiters = std::mem::take(&mut self.pending_ready_waiters);
        for w in waiters {
            let ready = !self.loading_active && self.rendered_frame_count >= w.target_frame;
            let timed_out = w.requested_at.elapsed() >= w.timeout;
            if ready || timed_out {
                let body = crate::studio_bridge_actions::build_project_ready_payload(self, w.base_payload);
                let _ = w.reply.send(BridgeResponse::ok(body));
            } else {
                remaining.push(w);
            }
        }
        self.pending_ready_waiters = remaining;
    }

    pub(crate) fn push_vfx_undo(&mut self, label: &str) {
        let f = ScultaFxFile::from_system(self.scene.name.clone(), self.scene.source_path.clone(), &self.vfx);
        if let Ok(raw) = serde_json::to_string(&f) {
            self.vfx_undo_stack.push((label.to_string(), raw));
            if self.vfx_undo_stack.len() > 30 {
                self.vfx_undo_stack.remove(0);
            }
            self.vfx_redo_stack.clear();
        }
    }

    fn step_vfx_history(&mut self, redo: bool) -> Option<String> {
        let (from, to) = if redo {
            (&mut self.vfx_redo_stack, &mut self.vfx_undo_stack)
        } else {
            (&mut self.vfx_undo_stack, &mut self.vfx_redo_stack)
        };
        // Keep both stacks intact if either snapshot cannot be read or written.
        let file = serde_json::from_str::<ScultaFxFile>(&from.last()?.1).ok()?;
        let cur = ScultaFxFile::from_system(self.scene.name.clone(), self.scene.source_path.clone(), &self.vfx);
        let raw = serde_json::to_string(&cur).ok()?;
        let (label, _) = from.pop()?;
        to.push((label.clone(), raw));
        apply_scultafx_to_system(file, &mut self.vfx, &self.scene);
        self.settings.bloom_enabled = self.vfx.post.bloom_enabled;
        self.dirty_vfx = true;
        if let Ok(mut r) = self.renderer.lock() { r.invalidate(false); }
        Some(label)
    }

    fn can_step_history(&self, redo: bool) -> bool {
        if self.workspace == WorkspacePreset::Vfx {
            if redo { !self.vfx_redo_stack.is_empty() } else { !self.vfx_undo_stack.is_empty() }
        } else if redo { self.history.can_redo() } else { self.history.can_undo() }
    }

    fn step_history(&mut self, redo: bool) {
        let action = if redo { "Refeito" } else { "Desfeito" };
        if self.workspace == WorkspacePreset::Vfx {
            if let Some(label) = self.step_vfx_history(redo) {
                self.log(format!("{action} VFX: {label}"));
            }
            return;
        }
        let change = if redo { self.history.redo(&mut self.scene) } else { self.history.undo(&mut self.scene) };
        if let Some(label) = change {
            self.log(format!("{action}: {label}"));
            self.material_preview = Default::default();
            self.diag_worker.clear_cache();
            self.outliner_cache.mark_dirty();
            self.request_active_mesh_analysis();
            if let Ok(mut r) = self.renderer.lock() { r.invalidate(true); }
        }
    }

    fn handle_vfx_ui_action(&mut self, act: VfxUiAction) {
        match act {
            VfxUiAction::None => {}
            VfxUiAction::Edit(edit) => {
                self.push_vfx_undo(edit.label());
                edit.apply(&mut self.vfx, &self.scene);
                self.dirty_vfx = true;
                self.settings.bloom_enabled = self.vfx.post.bloom_enabled;
                if let Ok(mut r) = self.renderer.lock() {
                    r.invalidate(false);
                }
            }
            VfxUiAction::SaveScultaFxDialog => {
                if let Some(p) = rfd::FileDialog::new().add_filter("Sculta VFX", &["scultafx"]).save_file() {
                    let f = ScultaFxFile::from_system(self.scene.name.clone(), self.scene.source_path.clone(), &self.vfx);
                    if let Err(e) = save_scultafx(&p, &f) {
                        self.log(format!("Erro ao salvar .scultafx: {e}"));
                    } else {
                        self.log(format!("VFX salvo em {}", p.display()));
                    }
                }
            }
            VfxUiAction::LoadScultaFxDialog => {
                if let Some(p) = rfd::FileDialog::new().add_filter("Sculta VFX", &["scultafx"]).pick_file() {
                    match load_scultafx(&p) {
                        Ok(f) => {
                            self.push_vfx_undo("Abrir .scultafx");
                            apply_scultafx_to_system(f, &mut self.vfx, &self.scene);
                            self.settings.bloom_enabled = self.vfx.post.bloom_enabled;
                            self.log(format!("VFX carregado de {}", p.display()));
                        }
                        Err(e) => self.log(format!("Erro ao carregar .scultafx: {e}")),
                    }
                }
            }
            VfxUiAction::ExportPngSeqDialog => {
                if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                    let _ = crate::vfx_bridge::export_vfx_artifact(self, "png_sequence", &dir.to_string_lossy(), 512, 512, 24, 16);
                }
            }
            VfxUiAction::ExportSpriteSheetDialog => {
                if let Some(p) = rfd::FileDialog::new().add_filter("PNG Sprite Sheet", &["png"]).save_file() {
                    let _ = crate::vfx_bridge::export_vfx_artifact(self, "sprite_sheet", &p.to_string_lossy(), 512, 512, 24, 16);
                }
            }
            VfxUiAction::ExportFlipbookDialog => {
                if let Some(p) = rfd::FileDialog::new().add_filter("PNG Flipbook", &["png"]).save_file() {
                    let _ = crate::vfx_bridge::export_vfx_artifact(self, "flipbook", &p.to_string_lossy(), 512, 512, 24, 16);
                }
            }
            VfxUiAction::ExportMp4Dialog => {
                if let Some(p) = rfd::FileDialog::new().add_filter("MP4", &["mp4"]).save_file() {
                    match crate::vfx_bridge::export_vfx_artifact(self, "mp4", &p.to_string_lossy(), 1280, 720, 30, 60) {
                        Ok(_) => self.log(format!("VFX MP4 exportado em {}", p.display())),
                        Err(e) => self.log(format!("Exportação MP4: {e}")),
                    }
                }
            }
            VfxUiAction::ExportGlbDialog => {
                if let Some(p) = rfd::FileDialog::new().add_filter("GLB", &["glb"]).save_file() {
                    let _ = crate::vfx_bridge::export_vfx_artifact(self, "glb", &p.to_string_lossy(), 512, 512, 24, 16);
                }
            }
            VfxUiAction::ExportJsonDialog => {
                if let Some(p) = rfd::FileDialog::new().add_filter("JSON", &["json"]).save_file() {
                    let _ = crate::vfx_bridge::export_vfx_artifact(self, "json", &p.to_string_lossy(), 512, 512, 24, 16);
                }
            }
        }
    }

    fn poll_async_loads(&mut self, ctx: &egui::Context) {
        while let Ok(msg) = self.load_rx.try_recv() {
            self.loading_active = false;
            match msg {
                AsyncLoadResult::Loaded {
                    gen,
                    label,
                    path,
                    scene,
                    forma_code,
                    ref_path,
                    elapsed_ms,
                } => {
                    if gen != self.async_load_gen {
                        continue;
                    }
                    if let Some(fc) = forma_code {
                        self.forma_code = fc;
                    }
                    if let Some(rp) = ref_path {
                        if !self.references.iter().any(|r| r.path == rp) {
                            self.references.push(ReferenceImage {
                                name: label.clone(),
                                path: rp,
                                view_binding: "Iso".to_string(),
                                offset: [0.0, 0.0],
                                scale: 1.0,
                                rotation_deg: 0.0,
                                opacity: 0.45,
                                visible: false,
                                mode: ReferenceMode::Overlay,
                            });
                            self.active_ref_idx = Some(self.references.len() - 1);
                        }
                    }
                    push_recent_project(&path);
                    self.recent_projects = load_recent_projects();
                    self.install_scene(*scene, &label, Some(elapsed_ms));
                    if let Some(vp) = self.pending_vfx_path.take() {
                        match load_scultafx(Path::new(&vp)) {
                            Ok(file) => {
                                apply_scultafx_to_system(file, &mut self.vfx, &self.scene);
                                self.vfx.enabled = true;
                                self.vfx.playing = true;
                                self.settings.bloom_enabled = self.vfx.post.bloom_enabled;
                                self.loaded_vfx_path = Some(vp.clone());
                                self.dirty_vfx = false;
                                if launch_ws_vfx_needed(self.workspace) {
                                    self.set_workspace(WorkspacePreset::Vfx);
                                }
                                self.log(format!("VFX inicial carregado: {vp}"));
                            }
                            Err(e) => self.log(format!("Falha ao abrir --vfx {vp}: {e}")),
                        }
                    }
                    self.dirty_scene = false;
                    self.sync_instance_registry();
                    ctx.send_viewport_cmd(egui::ViewportCommand::Title(self.window_title_string()));
                    self.log(format!("Carregado '{label}' em {elapsed_ms:.1} ms."));
                }
                AsyncLoadResult::Failed(err) => {
                    self.log(err);
                }
            }
        }
    }

    fn poll_bridge_requests(&mut self, frame_ctx: &egui::Context) {
        let mut pending = Vec::new();
        if let Some(b) = &self.bridge {
            while let Ok(req) = b.rx.try_recv() {
                pending.push(req);
            }
        }
        for req in pending {
            if req.action == "capture_ui" {
                self.refresh_hwnd();
                let ws_now = self.current_window_state();
                if ws_now.minimized || !ws_now.visible {
                    let _ = req.reply.send(BridgeResponse::err(
                        409,
                        "Janela desta instância está minimizada ou oculta; use focus/restore antes de capture_ui.",
                    ));
                    continue;
                }
                let save_path = req
                    .payload
                    .get("save_path")
                    .or_else(|| req.payload.get("path"))
                    .and_then(|v| v.as_str())
                    .map(str::to_string);
                self.pending_ui_captures.push(PendingUiCapture {
                    save_path,
                    reply: Some(req.reply),
                    requested_at: Instant::now(),
                });
                frame_ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
                frame_ctx.request_repaint();
                self.ai_logs.push(AiLogItem {
                    time: timestamp_now(),
                    action: req.action,
                    detail: compact_json(&req.payload),
                    ok: true,
                });
                continue;
            }
            let action = req.action;
            let payload = req.payload;
            let mut reply_slot = Some(req.reply);
            if let Some(outcome) = crate::studio_bridge_actions::dispatch_extended_studio_action(
                self,
                &action,
                &payload,
                frame_ctx,
                &mut reply_slot,
            ) {
                match outcome {
                    crate::studio_bridge_actions::DispatchOutcome::Replied(mut resp) => {
                        self.attach_instance_meta(&mut resp.body);
                        let ok = resp.status < 400;
                        self.ai_logs.push(AiLogItem {
                            time: timestamp_now(),
                            action,
                            detail: compact_json(&payload),
                            ok,
                        });
                        if let Some(rep) = reply_slot {
                            let _ = rep.send(resp);
                        }
                    }
                    crate::studio_bridge_actions::DispatchOutcome::Deferred => {
                        self.ai_logs.push(AiLogItem {
                            time: timestamp_now(),
                            action,
                            detail: compact_json(&payload),
                            ok: true,
                        });
                    }
                }
                if self.ai_logs.len() > 120 {
                    self.ai_logs.remove(0);
                }
                frame_ctx.request_repaint();
                continue;
            }
            let mut resp = self.handle_bridge_request(&action, &payload, frame_ctx);
            self.attach_instance_meta(&mut resp.body);
            let ok = resp.status < 400;
            self.ai_logs.push(AiLogItem {
                time: timestamp_now(),
                action,
                detail: compact_json(&payload),
                ok,
            });
            if self.ai_logs.len() > 120 {
                self.ai_logs.remove(0);
            }
            if let Some(rep) = reply_slot {
                let _ = rep.send(resp);
            }
            frame_ctx.request_repaint();
        }
    }

    fn attach_instance_meta(&self, body: &mut Value) {
        if let Some(obj) = body.as_object_mut() {
            if !obj.contains_key("_instance") {
                if let Some(b) = &self.bridge {
                    obj.insert("_instance".to_string(), b.snapshot().compact_meta());
                }
            }
        }
    }

    fn process_ui_screenshots(&mut self, ctx: &egui::Context) {
        if self.pending_ui_captures.is_empty() {
            return;
        }
        let captured: Option<Arc<egui::ColorImage>> = ctx.input(|i| {
            i.events.iter().find_map(|ev| {
                if let egui::Event::Screenshot { image, .. } = ev {
                    Some(image.clone())
                } else {
                    None
                }
            })
        });

        self.refresh_hwnd();
        let (w, h, rgba_bytes) = if let Some(img) = captured {
            let w = img.size[0] as u32;
            let h = img.size[1] as u32;
            let mut rgba = Vec::with_capacity((w * h * 4) as usize);
            for px in &img.pixels {
                rgba.extend_from_slice(&px.to_array());
            }
            (w, h, rgba)
        } else if self.pending_ui_captures[0].requested_at.elapsed().as_millis() > 450 {
            if let Some((w, h, rgba)) = crate::win32_window::capture_window_rgba(self.own_hwnd) {
                (w, h, rgba)
            } else {
                let pending = std::mem::take(&mut self.pending_ui_captures);
                for cap in pending {
                    if let Some(rep) = cap.reply {
                        let _ = rep.send(BridgeResponse::err(504, "Janela da UI indisponível para screenshot neste HWND"));
                    }
                }
                return;
            }
        } else {
            ctx.request_repaint();
            return;
        };

        let pending = std::mem::take(&mut self.pending_ui_captures);
        let inst_meta = self.bridge.as_ref().map(|b| b.snapshot().compact_meta());
        let inst_id = self.instance_id.clone();
        let pid = std::process::id();
        let hwnd_u64 = self.own_hwnd.max(0) as u64;
        let proj_name = self.scene.name.clone();
        let proj_path = self.scene.source_path.clone();
        let win_state = self.current_window_state();

        // Encode PNG off the UI thread so frame rate stays undisturbed
        std::thread::spawn(move || {
            let encoded = image::RgbaImage::from_raw(w, h, rgba_bytes).and_then(|im| {
                let mut buf = std::io::Cursor::new(Vec::new());
                image::DynamicImage::ImageRgba8(im)
                    .write_to(&mut buf, image::ImageFormat::Png)
                    .ok()
                    .map(|_| buf.into_inner())
            });
            for cap in pending {
                match &encoded {
                    Some(bytes) => {
                        if let Some(sp) = &cap.save_path {
                            if let Some(par) = Path::new(sp).parent() {
                                let _ = fs::create_dir_all(par);
                            }
                            let _ = fs::write(sp, bytes);
                        }
                        if let Some(rep) = cap.reply {
                            let b64 = encode_base64(bytes);
                            let _ = rep.send(BridgeResponse::ok(json!({
                                "ok": true,
                                "mime": "image/png",
                                "width": w,
                                "height": h,
                                "saved_path": cap.save_path,
                                "instance_id": inst_id,
                                "pid": pid,
                                "hwnd": hwnd_u64,
                                "project_name": proj_name,
                                "project_path": proj_path,
                                "window_state": win_state,
                                "_instance": inst_meta,
                                "base64": b64,
                            })));
                        }
                    }
                    None => {
                        if let Some(rep) = cap.reply {
                            let _ = rep.send(BridgeResponse::err(500, "Falha ao codificar screenshot PNG da UI"));
                        }
                    }
                }
            }
        });
    }

    fn handle_bridge_request(&mut self, action: &str, payload: &Value, ctx: &egui::Context) -> BridgeResponse {
        if let Some(sub) = action.strip_prefix("vfx:") {
            let resp = crate::vfx_bridge::handle_vfx_action(self, sub, payload, ctx);
            if !matches!(sub, "list" | "inspect" | "capture" | "diagnostics") {
                self.sync_instance_registry();
            }
            return resp;
        }
        match action {
            "diagnostics" => {
                let diag = self.renderer.lock().map(|r| r.diagnostics.clone()).unwrap_or_default();
                let cache = self.image_cache.stats();
                BridgeResponse::ok(json!({
                    "ok": true,
                    "instance_id": self.instance_id,
                    "pid": std::process::id(),
                    "hwnd": self.own_hwnd.max(0) as u64,
                    "port": self.bridge_port(),
                    "workspace": self.workspace.label(),
                    "show_home": self.show_home,
                    "window_state": self.current_window_state(),
                    "diagnostics": diag,
                    "image_cache": cache,
                }))
            }
            "state" => {
                let objs: Vec<Value> = self
                    .scene
                    .nodes
                    .iter()
                    .filter(|n| !n.primitives.is_empty())
                    .map(|n| {
                        json!({
                            "id": n.id,
                            "name": n.name,
                            "visible": n.visible,
                            "translation": n.translation.to_array(),
                            "scale": n.scale.to_array(),
                            "aabb_min": n.aabb_world.min.to_array(),
                            "aabb_max": n.aabb_world.max.to_array(),
                        })
                    })
                    .collect();
                let mats: Vec<Value> = self
                    .scene
                    .materials
                    .iter()
                    .enumerate()
                    .map(|(i, m)| {
                        json!({
                            "index": i,
                            "name": m.name,
                            "base_color": m.base_color,
                            "metallic": m.metallic,
                            "roughness": m.roughness,
                        })
                    })
                    .collect();
                let clips: Vec<Value> = self
                    .scene
                    .animations
                    .iter()
                    .map(|a| json!({ "name": a.name, "duration": a.duration, "channels": a.channels.len() }))
                    .collect();
                let diag = self.renderer.lock().map(|r| r.diagnostics.clone()).unwrap_or_default();
                BridgeResponse::ok(json!({
                    "ok": true,
                    "instance_id": self.instance_id,
                    "pid": std::process::id(),
                    "hwnd": self.own_hwnd.max(0) as u64,
                    "port": self.bridge_port(),
                    "window_state": self.current_window_state(),
                    "scene_name": self.scene.name,
                    "source_path": self.scene.source_path,
                    "vfx_path": self.loaded_vfx_path,
                    "unsaved_changes": self.dirty_scene || self.dirty_vfx,
                    "show_home": self.show_home,
                    "workspace": self.workspace.label(),
                    "selected_node": self.active_node.and_then(|i| self.scene.nodes.get(i)).map(|n| &n.name),
                    "camera": self.camera,
                    "objects": objs,
                    "materials": mats,
                    "animations": clips,
                    "active_clip": self.active_clip,
                    "timeline_time": self.anim_time,
                    "references": self.references,
                    "vfx_effects": self.vfx.effects.len(),
                    "diagnostics": diag,
                }))
            }
            "load" => {
                let Some(path) = payload.get("path").and_then(|v| v.as_str()) else {
                    return BridgeResponse::err(400, "Campo 'path' obrigatório");
                };
                let t0 = Instant::now();
                match load_scene_from_path(path, self.settings.max_texture_dim) {
                    Ok(sc) => {
                        let load_ms = t0.elapsed().as_secs_f64() * 1000.0;
                        let total_tris: usize = sc.meshes.iter().map(|m| m.tri_count()).sum();
                        let obj_cnt = sc.nodes.iter().filter(|n| !n.primitives.is_empty()).count();
                        self.show_home = false;
                        push_recent_project(path);
                        self.recent_projects = load_recent_projects();
                        let gpu_up_ms = self.install_scene(sc, path, Some(load_ms));
                        self.dirty_scene = false;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Title(self.window_title_string()));
                        self.sync_instance_registry();
                        BridgeResponse::ok(json!({
                            "ok": true,
                            "loaded": path,
                            "load_ms": (load_ms * 100.0).round() / 100.0,
                            "gpu_upload_ms": (gpu_up_ms * 100.0).round() / 100.0,
                            "objects": obj_cnt,
                            "triangles": total_tris,
                        }))
                    }
                    Err(e) => BridgeResponse::err(400, format!("{e}")),
                }
            }
            "select" => {
                let names: Vec<String> = payload
                    .get("names")
                    .and_then(|v| v.as_array())
                    .map(|arr| arr.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
                    .unwrap_or_default();
                let mut found = Vec::new();
                for n in &self.scene.nodes {
                    if names.iter().any(|q| q.eq_ignore_ascii_case(&n.name)) {
                        found.push(n.id);
                    }
                }
                let first = found.first().copied();
                let sel_ms = self.select_single_node(first, false);
                if !found.is_empty() {
                    self.selected_nodes = found;
                }
                BridgeResponse::ok(json!({ "ok": true, "selected": self.selected_nodes, "selection_ms": sel_ms }))
            }
            "camera" => {
                if let Some(view) = payload.get("view").and_then(|v| v.as_str()) {
                    let p = match view.to_lowercase().as_str() {
                        "front" | "frente" => ViewPreset::Front,
                        "back" | "tras" => ViewPreset::Back,
                        "right" | "dir" => ViewPreset::Right,
                        "left" | "esq" => ViewPreset::Left,
                        "top" | "topo" => ViewPreset::Top,
                        "bottom" | "base" => ViewPreset::Bottom,
                        _ => ViewPreset::Iso,
                    };
                    self.camera.apply_preset(p);
                }
                if let Some(y) = payload.get("yaw").and_then(|v| v.as_f64()) { self.camera.yaw = y as f32; }
                if let Some(p) = payload.get("pitch").and_then(|v| v.as_f64()) { self.camera.pitch = (p as f32).clamp(-1.55, 1.55); }
                if let Some(d) = payload.get("distance").and_then(|v| v.as_f64()) { self.camera.distance = (d as f32).max(0.2); }
                if let Some(o) = payload.get("ortho").and_then(|v| v.as_bool()) { self.camera.orthographic = o; }
                if let Some(t) = payload.get("target").and_then(|v| v.as_array()) {
                    if t.len() == 3 {
                        self.camera.target = Vec3::new(
                            t[0].as_f64().unwrap_or(0.0) as f32,
                            t[1].as_f64().unwrap_or(0.0) as f32,
                            t[2].as_f64().unwrap_or(0.0) as f32,
                        );
                    }
                }
                if let Ok(mut r) = self.renderer.lock() {
                    r.invalidate(false);
                }
                BridgeResponse::ok(json!({ "ok": true, "camera": self.camera }))
            }
            "capture" => {
                if let Some(t) = payload.get("time").and_then(|v| v.as_f64()) {
                    let tf = t as f32;
                    if !self.scene.animations.is_empty() {
                        self.anim_time = tf;
                        self.scene.evaluate_animation(self.active_clip, tf);
                    }
                    if !self.vfx.effects.is_empty() {
                        self.vfx.seek(tf, &self.scene);
                    }
                }
                let w = payload.get("width").and_then(|v| v.as_u64()).unwrap_or(1024) as u32;
                let h = payload.get("height").and_then(|v| v.as_u64()).unwrap_or(768) as u32;
                let transp = payload.get("transparent").and_then(|v| v.as_bool()).unwrap_or(false);
                let save_path = payload
                    .get("save_path")
                    .or_else(|| payload.get("path"))
                    .and_then(|v| v.as_str());
                let mut p = self.render_params.clone();
                p.transparent_bg = transp;
                let res = self
                    .renderer
                    .lock()
                    .map_err(|_| anyhow::anyhow!("Lock renderer"))
                    .and_then(|mut r| r.render_to_png_bytes(&mut self.scene, &self.camera, &self.settings, &p, Some(&mut self.vfx), w, h));
                match res {
                    Ok(bytes) => {
                        if let Some(sp) = save_path {
                            if let Some(par) = Path::new(sp).parent() {
                                let _ = fs::create_dir_all(par);
                            }
                            let _ = fs::write(sp, &bytes);
                        }
                        let b64 = encode_base64(&bytes);
                        BridgeResponse::ok(json!({ "ok": true, "mime": "image/png", "width": w, "height": h, "saved_path": save_path, "base64": b64 }))
                    }
                    Err(e) => BridgeResponse::err(500, format!("{e}")),
                }
            }
            "references" => {
                let sub = payload.get("subaction").and_then(|v| v.as_str()).unwrap_or("list");
                match sub {
                    "add" => {
                        let Some(path) = payload.get("path").and_then(|v| v.as_str()) else {
                            return BridgeResponse::err(400, "Campo 'path' obrigatório para references/add");
                        };
                        let name = payload.get("name").and_then(|v| v.as_str()).unwrap_or("Ref").to_string();
                        self.references.push(ReferenceImage {
                            name,
                            path: path.to_string(),
                            view_binding: payload.get("view").and_then(|v| v.as_str()).unwrap_or("Iso").to_string(),
                            offset: [0.0, 0.0],
                            scale: payload.get("scale").and_then(|v| v.as_f64()).unwrap_or(1.0) as f32,
                            rotation_deg: 0.0,
                            opacity: payload.get("opacity").and_then(|v| v.as_f64()).unwrap_or(0.45) as f32,
                            visible: true,
                            mode: ReferenceMode::Overlay,
                        });
                        self.active_ref_idx = Some(self.references.len() - 1);
                        BridgeResponse::ok(json!({ "ok": true, "count": self.references.len(), "references": self.references }))
                    }
                    "update" => {
                        let idx = payload.get("index").and_then(|v| v.as_u64()).map(|u| u as usize).or(self.active_ref_idx).unwrap_or(0);
                        let Some(rf) = self.references.get_mut(idx) else {
                            return BridgeResponse::err(404, "Referência não encontrada");
                        };
                        if let Some(v) = payload.get("visible").and_then(|v| v.as_bool()) { rf.visible = v; }
                        if let Some(v) = payload.get("opacity").and_then(|v| v.as_f64()) { rf.opacity = v as f32; }
                        if let Some(v) = payload.get("scale").and_then(|v| v.as_f64()) { rf.scale = v as f32; }
                        if let Some(m) = payload.get("mode").and_then(|v| v.as_str()) {
                            rf.mode = match m {
                                "side_by_side" | "side" => ReferenceMode::SideBySide,
                                "silhouette" => ReferenceMode::Silhouette,
                                _ => ReferenceMode::Overlay,
                            };
                        }
                        BridgeResponse::ok(json!({ "ok": true, "reference": self.references[idx] }))
                    }
                    "remove" => {
                        let idx = payload.get("index").and_then(|v| v.as_u64()).map(|u| u as usize).unwrap_or(0);
                        if idx < self.references.len() {
                            self.references.remove(idx);
                            self.active_ref_idx = if self.references.is_empty() { None } else { Some(0) };
                        }
                        BridgeResponse::ok(json!({ "ok": true, "references": self.references }))
                    }
                    "view" => {
                        let idx = payload.get("index").and_then(|v| v.as_u64()).map(|u| u as usize).or(self.active_ref_idx).unwrap_or(0);
                        let Some(rf) = self.references.get(idx) else {
                            return BridgeResponse::err(404, "Nenhuma referência ativa para visualizar");
                        };
                        match image::open(&rf.path) {
                            Ok(img) => {
                                let scaled = if img.width() > 1280 || img.height() > 1280 {
                                    img.resize(1280, 1280, image::imageops::FilterType::Triangle)
                                } else {
                                    img
                                };
                                let mut buf = std::io::Cursor::new(Vec::new());
                                if scaled.write_to(&mut buf, image::ImageFormat::Png).is_err() {
                                    return BridgeResponse::err(500, "Falha ao codificar imagem de referência");
                                }
                                let b64 = encode_base64(&buf.into_inner());
                                BridgeResponse::ok(json!({
                                    "ok": true,
                                    "mime": "image/png",
                                    "name": rf.name,
                                    "path": rf.path,
                                    "width": scaled.width(),
                                    "height": scaled.height(),
                                    "base64": b64,
                                }))
                            }
                            Err(e) => BridgeResponse::err(404, format!("Erro lendo {}: {e}", rf.path)),
                        }
                    }
                    _ => BridgeResponse::ok(json!({ "ok": true, "active_index": self.active_ref_idx, "references": self.references })),
                }
            }
            "transform" => {
                let node_name = payload.get("node").and_then(|v| v.as_str()).unwrap_or("");
                let idx_opt = if node_name.is_empty() {
                    self.active_node
                } else {
                    self.scene.nodes.iter().position(|n| n.name.eq_ignore_ascii_case(node_name))
                };
                let Some(idx) = idx_opt else {
                    return BridgeResponse::err(404, format!("Objeto '{node_name}' não encontrado"));
                };
                self.history.push(&self.scene, format!("IA Transform {}", self.scene.nodes[idx].name), true);
                let rel = payload.get("relative").and_then(|v| v.as_bool()).unwrap_or(false);
                {
                    let node = &mut self.scene.nodes[idx];
                    if let Some(pos) = parse_vec3(payload.get("pos")) {
                        node.translation = if rel { node.translation + pos } else { pos };
                    }
                    if let Some(rot_deg) = parse_vec3(payload.get("rot_deg")) {
                        let q = Quat::from_euler(glam::EulerRot::XYZ, rot_deg.x.to_radians(), rot_deg.y.to_radians(), rot_deg.z.to_radians());
                        node.rotation = if rel { (node.rotation * q).normalize() } else { q };
                    }
                    if let Some(sc) = parse_vec3(payload.get("scale")) {
                        node.scale = if rel { node.scale * sc } else { sc };
                    }
                }
                self.scene.update_world_transforms();
                self.select_single_node(Some(idx), false);
                if let Ok(mut r) = self.renderer.lock() {
                    r.notify_static_node_modified(idx);
                }
                self.dirty_scene = true;
                self.sync_instance_registry();
                BridgeResponse::ok(json!({ "ok": true, "node": self.scene.nodes[idx].name }))
            }
            "material" => {
                let mat_name = payload.get("material").and_then(|v| v.as_str()).unwrap_or("");
                let m_idx = if let Some(i) = payload.get("index").and_then(|v| v.as_u64()) {
                    i as usize
                } else if !mat_name.is_empty() {
                    self.scene.materials.iter().position(|m| m.name.eq_ignore_ascii_case(mat_name)).unwrap_or(0)
                } else {
                    0
                };
                if m_idx >= self.scene.materials.len() {
                    return BridgeResponse::err(404, "Material não encontrado");
                }
                self.history.push(&self.scene, format!("IA Material {}", self.scene.materials[m_idx].name), true);
                let m = &mut self.scene.materials[m_idx];
                if let Some(arr) = payload.get("base_color").and_then(|v| v.as_array()) {
                    for k in 0..arr.len().min(4) {
                        m.base_color[k] = arr[k].as_f64().unwrap_or(m.base_color[k] as f64) as f32;
                    }
                }
                if let Some(val) = payload.get("metallic").and_then(|v| v.as_f64()) { m.metallic = val as f32; }
                if let Some(val) = payload.get("roughness").and_then(|v| v.as_f64()) { m.roughness = val as f32; }
                if let Some(arr) = payload.get("emissive").and_then(|v| v.as_array()) {
                    for k in 0..arr.len().min(3) {
                        m.emissive[k] = arr[k].as_f64().unwrap_or(m.emissive[k] as f64) as f32;
                    }
                }
                self.scene.material_version = self.scene.material_version.wrapping_add(1);
                self.dirty_scene = true;
                if let Ok(mut r) = self.renderer.lock() {
                    r.invalidate(false);
                }
                self.sync_instance_registry();
                BridgeResponse::ok(json!({ "ok": true, "material": self.scene.materials[m_idx] }))
            }
            "edit_mesh" => {
                let node_name = payload.get("node").and_then(|v| v.as_str()).unwrap_or("");
                if !node_name.is_empty() {
                    if let Some(idx) = self.scene.nodes.iter().position(|n| n.name.eq_ignore_ascii_case(node_name)) {
                        self.select_single_node(Some(idx), false);
                    }
                }
                let Ok(op) = serde_json::from_value::<EditOp>(payload.clone()) else {
                    return BridgeResponse::err(400, "Operação EditOp inválida");
                };
                self.run_edit_op(op, "IA Edit Mesh");
                self.dirty_scene = true;
                self.sync_instance_registry();
                BridgeResponse::ok(json!({ "ok": true, "diagnostics": self.last_diag }))
            }
            "forma_eval" => {
                let Some(code) = payload.get("code").and_then(|v| v.as_str()) else {
                    return BridgeResponse::err(400, "Campo 'code' obrigatório");
                };
                let strict = payload.get("strict").and_then(|v| v.as_bool()).unwrap_or(true);
                self.forma_code = code.to_string();
                match self.compile_forma_live(code, strict) {
                    Ok(out) => {
                        self.forma_output = out.clone();
                        self.show_home = false;
                        self.dirty_scene = true;
                        self.sync_instance_registry();
                        BridgeResponse::ok(json!({ "ok": true, "output": out }))
                    }
                    Err(e) => {
                        self.forma_output = e.clone();
                        BridgeResponse::err(400, e)
                    }
                }
            }
            "tx" => {
                let act = payload.get("action").and_then(|v| v.as_str()).unwrap_or("undo");
                let lbl = payload.get("label").and_then(|v| v.as_str()).unwrap_or("Transação IA");
                match act {
                    "begin" => {
                        self.history.begin_tx(&self.scene, lbl);
                        let vfx_file = ScultaFxFile::from_system(self.scene.name.clone(), self.scene.source_path.clone(), &self.vfx);
                        if let Ok(raw) = serde_json::to_string(&vfx_file) {
                            self.vfx_tx_snapshot = Some((lbl.to_string(), raw));
                        }
                        BridgeResponse::ok(json!({ "ok": true, "tx": "begun" }))
                    }
                    "commit" => {
                        self.history.commit_tx();
                        self.vfx_tx_snapshot = None;
                        BridgeResponse::ok(json!({ "ok": true, "tx": "committed" }))
                    }
                    "rollback" => {
                        let res = self.history.rollback_tx(&mut self.scene);
                        let mut vfx_rolled = false;
                        if let Some((_vlbl, raw)) = self.vfx_tx_snapshot.take() {
                            if let Ok(file) = serde_json::from_str::<ScultaFxFile>(&raw) {
                                apply_scultafx_to_system(file, &mut self.vfx, &self.scene);
                                self.settings.bloom_enabled = self.vfx.post.bloom_enabled;
                                vfx_rolled = true;
                            }
                        }
                        self.outliner_cache.mark_dirty();
                        self.request_active_mesh_analysis();
                        if let Ok(mut r) = self.renderer.lock() { r.invalidate(true); }
                        BridgeResponse::ok(json!({ "ok": res.is_some() || vfx_rolled, "rolled_back": res, "vfx_rolled_back": vfx_rolled }))
                    }
                    "redo" => {
                        let res = self.history.redo(&mut self.scene);
                        let vres = self.step_vfx_history(true);
                        self.outliner_cache.mark_dirty();
                        self.request_active_mesh_analysis();
                        if let Ok(mut r) = self.renderer.lock() { r.invalidate(true); }
                        BridgeResponse::ok(json!({ "ok": res.is_some() || vres.is_some(), "redone": res, "vfx_redone": vres }))
                    }
                    _ => {
                        let res = self.history.undo(&mut self.scene);
                        let vres = self.step_vfx_history(false);
                        self.outliner_cache.mark_dirty();
                        self.request_active_mesh_analysis();
                        if let Ok(mut r) = self.renderer.lock() { r.invalidate(true); }
                        BridgeResponse::ok(json!({ "ok": res.is_some() || vres.is_some(), "undone": res, "vfx_undone": vres }))
                    }
                }
            }
            "export" => {
                let Some(path) = payload.get("path").and_then(|v| v.as_str()) else {
                    return BridgeResponse::err(400, "Campo 'path' obrigatório");
                };
                let fmt = payload
                    .get("format")
                    .and_then(|v| v.as_str())
                    .unwrap_or_else(|| if path.to_lowercase().ends_with(".obj") { "obj" } else { "glb" });
                let r = if fmt.eq_ignore_ascii_case("obj") {
                    export_obj(&self.scene, path)
                } else {
                    export_glb(&self.scene, path)
                };
                match r {
                    Ok(_) => BridgeResponse::ok(json!({ "ok": true, "path": path })),
                    Err(e) => BridgeResponse::err(500, format!("{e}")),
                }
            }
            other => BridgeResponse::err(404, format!("Ação desconhecida: {other}")),
        }
    }

    fn step_interactive_bench(&mut self, ctx: &egui::Context) {
        let Some(mut bench) = self.interactive_bench.take() else {
            return;
        };
        if bench.frame_wait > 0 {
            bench.frame_wait -= 1;
            self.interactive_bench = Some(bench);
            ctx.request_repaint();
            return;
        }

        match bench.phase {
            BenchPhase::CaptureHome => {
                self.show_home = true;
                self.pending_ui_captures.push(PendingUiCapture {
                    save_path: Some(bench.out_dir.join("v2_ui_home.png").to_string_lossy().to_string()),
                    reply: None,
                    requested_at: Instant::now(),
                });
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
                bench.frame_wait = 6;
                bench.phase = BenchPhase::RunAsset { idx: 0, step: 0 };
            }
            BenchPhase::RunAsset { mut idx, mut step } => {
                while idx < bench.targets.len() && !sculta_core::project::sample_path(bench.targets[idx].1).is_file() {
                    idx += 1;
                    step = 0;
                }
                if idx >= bench.targets.len() {
                    bench.phase = BenchPhase::Done;
                } else {
                    let (name, glb_path, anim, ws, shot_name) = bench.targets[idx];
                    if step == 0 {
                        // Load model synchronously to measure true project_switch_ms inside open UI
                        self.show_home = false;
                        self.set_workspace(ws);
                        let t0 = Instant::now();
                        match load_scene_from_path(sculta_core::project::sample_path(glb_path), self.settings.max_texture_dim) {
                            Ok(sc) => {
                                let load_ms = t0.elapsed().as_secs_f64() * 1000.0;
                                bench.cur_load_ms = load_ms;
                                bench.cur_up_ms = self.install_scene(sc, name, Some(load_ms));
                                self.anim_playing = anim;
                                self.transform_tool = if name == "VacaSaturno" { TransformTool::Move } else { TransformTool::Select };
                                self.timeline.mode = if name == "GuinchoManual" {
                                    crate::timeline::TimelineViewMode::GraphEditor
                                } else {
                                    crate::timeline::TimelineViewMode::DopeSheet
                                };
                                bench.reset_orbit_samples();
                                bench.frame_wait = 3;
                                bench.phase = BenchPhase::RunAsset { idx, step: 1 };
                            }
                            Err(e) => {
                                self.log(format!("Bench error {name}: {e}"));
                                bench.phase = BenchPhase::RunAsset { idx: idx + 1, step: 0 };
                            }
                        }
                    } else if step == 1 {
                        // Measure idle draw calls and selection time + batch preservation
                        bench.cur_draws_idle = self.renderer.lock().map(|r| r.diagnostics.draw_calls).unwrap_or(0);
                        let target_node = self.scene.nodes.iter().enumerate().skip(1).find(|(_, n)| !n.primitives.is_empty()).map(|(i, _)| i).or(self.active_node);
                        bench.cur_sel_ms = self.select_single_node(target_node, false);
                        bench.frame_wait = 2;
                        bench.phase = BenchPhase::RunAsset { idx, step: 2 };
                    } else if step >= 2 && step < 46 {
                        // Continuous camera orbit + animation
                        if step == 2 {
                            bench.cur_draws_sel = self.renderer.lock().map(|r| r.diagnostics.draw_calls).unwrap_or(0);
                            if let Ok(mut r) = self.renderer.lock() {
                                r.clear_frame_history();
                            }
                        }
                        self.camera.yaw += 0.06;
                        self.render_params.camera_moving = true;
                        if let Ok(mut r) = self.renderer.lock() {
                            if step >= 6 {
                                let d = &r.diagnostics;
                                bench.orbit_fps.push(d.fps);
                                bench.orbit_p50.push(d.p50_ms);
                                bench.orbit_p95.push(d.p95_ms);
                                bench.orbit_p99.push(d.p99_ms);
                                bench.orbit_low1.push(d.fps_1pct_low);
                                bench.orbit_egui.push(d.egui_ms);
                                bench.orbit_cpu.push(d.cpu_submit_ms);
                                bench.orbit_gpu_sh.push(d.gpu_shadow_ms);
                                bench.orbit_gpu_mn.push(d.gpu_main_ms);
                                bench.orbit_gpu_aa.push(d.gpu_fxaa_ms);
                                bench.orbit_gpu_tot.push(d.gpu_total_ms);
                                bench.orbit_input.push(d.input_latency_ms);
                                bench.orbit_allocs.push(d.allocs_per_frame);
                                bench.orbit_alloc_bytes.push(d.alloc_bytes_per_frame);
                                bench.orbit_gpu_bytes.push(d.cpu_to_gpu_bytes_frame);
                            }
                            r.invalidate(false);
                        }
                        bench.phase = BenchPhase::RunAsset { idx, step: step + 1 };
                    } else if step == 46 {
                        // Stop camera so quality recovers 1.0 cleanly, then capture UI screenshot if configured
                        self.render_params.camera_moving = false;
                        self.camera.apply_preset(ViewPreset::Iso);
                        self.camera.frame_aabb(&self.scene.world_aabb);
                        if let Ok(mut r) = self.renderer.lock() { r.invalidate(false); }
                        bench.frame_wait = 10; // allow 110ms adaptive recovery hysteresis
                        bench.phase = BenchPhase::RunAsset { idx, step: 47 };
                    } else {
                        if let Some(sn) = shot_name {
                            self.pending_ui_captures.push(PendingUiCapture {
                                save_path: Some(bench.out_dir.join(sn).to_string_lossy().to_string()),
                                reply: None,
                                requested_at: Instant::now(),
                            });
                            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
                        }
                        let avg_f32 = |v: &[f32]| -> f32 { if v.is_empty() { 0.0 } else { v.iter().sum::<f32>() / v.len() as f32 } };
                        let avg_u64 = |v: &[u64]| -> f64 { if v.is_empty() { 0.0 } else { v.iter().map(|&x| x as f64).sum::<f64>() / v.len() as f64 } };
                        let diag = self.renderer.lock().map(|r| r.diagnostics.clone()).unwrap_or_default();
                        bench.results.push(InteractiveAssetReport {
                            name: name.to_string(),
                            switch_load_ms: (bench.cur_load_ms * 100.0).round() / 100.0,
                            gpu_upload_ms: (bench.cur_up_ms * 100.0).round() / 100.0,
                            selection_ms: (bench.cur_sel_ms * 1000.0).round() / 1000.0,
                            draw_calls_idle: bench.cur_draws_idle,
                            draw_calls_selected: bench.cur_draws_sel,
                            batched_draws: diag.batched_draws,
                            instanced_draws: diag.instanced_draws,
                            unbatched_primitives: diag.unbatched_primitives,
                            fps_avg: (avg_f32(&bench.orbit_fps) * 10.0).round() / 10.0,
                            fps_1pct_low: (avg_f32(&bench.orbit_low1) * 10.0).round() / 10.0,
                            p50_ms: (avg_f32(&bench.orbit_p50) * 100.0).round() / 100.0,
                            p95_ms: (avg_f32(&bench.orbit_p95) * 100.0).round() / 100.0,
                            p99_ms: (avg_f32(&bench.orbit_p99) * 100.0).round() / 100.0,
                            egui_ms: (avg_f32(&bench.orbit_egui) * 100.0).round() / 100.0,
                            cpu_submit_ms: (avg_f32(&bench.orbit_cpu) * 100.0).round() / 100.0,
                            gpu_shadow_ms: (avg_f32(&bench.orbit_gpu_sh) * 100.0).round() / 100.0,
                            gpu_main_ms: (avg_f32(&bench.orbit_gpu_mn) * 100.0).round() / 100.0,
                            gpu_fxaa_ms: (avg_f32(&bench.orbit_gpu_aa) * 100.0).round() / 100.0,
                            gpu_total_ms: (avg_f32(&bench.orbit_gpu_tot) * 100.0).round() / 100.0,
                            input_latency_ms: (avg_f32(&bench.orbit_input) * 100.0).round() / 100.0,
                            allocs_per_frame: avg_u64(&bench.orbit_allocs).round() as u64,
                            alloc_kb_per_frame: (avg_u64(&bench.orbit_alloc_bytes) / 1024.0 * 10.0).round() / 10.0,
                            cpu_to_gpu_kb_frame: (avg_u64(&bench.orbit_gpu_bytes) / 1024.0 * 10.0).round() / 10.0,
                            ram_mb: diag.ram_mb,
                            shared_mem_mb: diag.shared_mem_mb,
                            vram_mb: diag.vram_estimated_mb,
                            effective_scale_orbit: diag.effective_render_scale,
                            triangles: diag.triangles,
                            objects: diag.objects,
                        });
                        bench.frame_wait = 6;
                        bench.phase = BenchPhase::RunAsset { idx: idx + 1, step: 0 };
                    }
                }
            }
            BenchPhase::Done => {
                if self.pending_ui_captures.is_empty() {
                    let diag = self.renderer.lock().map(|r| r.diagnostics.clone()).unwrap_or_default();
                    let report = json!({
                        "adapter": diag.adapter_name,
                        "backend": diag.backend,
                        "profile": diag.profile_name,
                        "gpu_timestamps_supported": diag.gpu_timestamps_supported,
                        "resolution": [1280, 720],
                        "assets": bench.results,
                    });
                    let _ = fs::write(&bench.out_json, serde_json::to_string_pretty(&report).unwrap_or_default());
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    return;
                }
            }
        }

        self.interactive_bench = Some(bench);
        ctx.request_repaint();
    }

    fn export_animation_sequence_or_video(&mut self, out_path: &str, as_mp4: bool) {
        let Some(clip) = self.scene.animations.get(self.active_clip).cloned() else {
            self.video_export_status = "Nenhum clip de animação ativo.".to_string();
            return;
        };
        let fps = clip.fps.max(24.0) as u32;
        let frames = ((clip.duration.max(0.5) * fps as f32).ceil() as u32).min(300);
        let tmp_dir = std::env::temp_dir().join("sculta_anim_export");
        let _ = fs::remove_dir_all(&tmp_dir);
        let _ = fs::create_dir_all(&tmp_dir);

        let was_playing = self.anim_playing;
        self.anim_playing = false;

        for f in 0..frames {
            let t = (f as f32) / (fps as f32);
            self.scene.evaluate_animation(self.active_clip, t);
            if let Ok(mut r) = self.renderer.lock() {
                if let Ok(png) = r.render_to_png_bytes(&mut self.scene, &self.camera, &self.settings, &self.render_params, Some(&mut self.vfx), 1280, 720) {
                    let _ = fs::write(tmp_dir.join(format!("frame_{f:04}.png")), png);
                }
            }
        }
        self.anim_playing = was_playing;

        if as_mp4 {
            let pattern = tmp_dir.join("frame_%04d.png");
            let status = std::process::Command::new("ffmpeg")
                .args([
                    "-y",
                    "-framerate",
                    &fps.to_string(),
                    "-i",
                    &pattern.to_string_lossy(),
                    "-c:v",
                    "libx264",
                    "-pix_fmt",
                    "yuv420p",
                    out_path,
                ])
                .status();
            self.video_export_status = match status {
                Ok(s) if s.success() => format!("Vídeo exportado em {out_path} ({frames} frames)"),
                Ok(s) => format!("ffmpeg saiu com código {s}"),
                Err(e) => format!("Falha ao executar ffmpeg: {e}"),
            };
        } else {
            let dest_dir = Path::new(out_path);
            let _ = fs::create_dir_all(dest_dir);
            for f in 0..frames {
                let name = format!("frame_{f:04}.png");
                let _ = fs::copy(tmp_dir.join(&name), dest_dir.join(&name));
            }
            self.video_export_status = format!("Sequência PNG salva em {} ({frames} frames)", dest_dir.display());
        }
    }

    fn save_current_project(&mut self, path: &Path) {
        let proj = ProjectFile {
            version: 1,
            name: self.scene.name.clone(),
            model_path: self.scene.source_path.clone().unwrap_or_default(),
            camera: self.camera.clone(),
            references: self.references.clone(),
            forma_code: self.forma_code.clone(),
            active_clip: self.active_clip,
            timeline_time: self.anim_time,
            workspace: self.workspace.label().to_string(),
        };
        if let Err(e) = save_project_file(path, &proj) {
            self.log(format!("Erro ao salvar projeto: {e}"));
        } else {
            self.log(format!("Projeto salvo em {}", path.display()));
        }
    }
}

fn take_history_shortcut(input: &mut egui::InputState) -> Option<bool> {
    let mut redo = None;
    input.events.retain(|event| {
        if let egui::Event::Key { key, pressed: true, repeat, modifiers, .. } = event {
            if modifiers.ctrl && !modifiers.alt && matches!(key, egui::Key::Z | egui::Key::Y) {
                if !repeat {
                    redo = Some(*key == egui::Key::Y || modifiers.shift);
                }
                return false;
            }
        }
        true
    });
    redo
}

impl eframe::App for ScultaApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let (frame_allocs, frame_alloc_bytes) = alloc_tracker::reset_and_take_frame_allocs();
        let ui_t0 = Instant::now();

        self.refresh_hwnd();
        self.process_ui_screenshots(ctx);
        self.poll_async_loads(ctx);
        self.poll_bridge_requests(ctx);
        self.image_cache.poll_uploads(ctx, 2);

        if let Some((_mi, _gv, cached)) = self.diag_worker.poll() {
            self.uv_wire=cached.wire.clone();
            self.last_diag = Some(cached.diag.clone());
            self.uv_analysis = Some(cached.uv.clone());
            self.uv_overlaps = cached.overlaps.clone();
        }

        self.step_interactive_bench(ctx);
        crate::vfx_bench::VfxBenchRunner::step(self, ctx);

        let minimized = ctx.input(|i| i.viewport().minimized.unwrap_or(false));
        if minimized && self.settings.pause_when_minimized {
            std::thread::sleep(Duration::from_millis(60));
            return;
        }

        // Advance active animation timeline & VFX simulation
        let dt = self.last_anim_tick.elapsed().as_secs_f32().min(0.1);
        self.last_anim_tick = Instant::now();
        let animating_now = self.anim_playing && !self.scene.animations.is_empty();
        let vfx_active = self.vfx.enabled && !self.vfx.effects.is_empty();
        let vfx_playing_now = vfx_active && self.vfx.playing;
        self.render_params.animating = animating_now || vfx_playing_now;
        if animating_now {
            let dur = self.scene.animations.get(self.active_clip).map(|c| c.duration).unwrap_or(0.0);
            self.anim_time += dt * self.anim_speed;
            if dur > 1e-4 {
                if self.anim_loop {
                    self.anim_time = self.anim_time.rem_euclid(dur);
                } else if self.anim_time >= dur {
                    self.anim_time = dur;
                    self.anim_playing = false;
                }
            }
            self.scene.evaluate_animation(self.active_clip, self.anim_time);
            if let Ok(mut r) = self.renderer.lock() {
                r.invalidate(true);
            }
            ctx.request_repaint();
        }
        if vfx_active {
            let aspect = {
                let d = self.renderer.lock().map(|r| (r.diagnostics.viewport_width, r.diagnostics.viewport_height)).unwrap_or((1280, 720));
                d.0.max(1) as f32 / d.1.max(1) as f32
            };
            let frustum = self.camera.frustum_planes(aspect);
            self.vfx.step(dt, &self.scene, Some(&frustum));
            self.settings.bloom_enabled = self.vfx.post.bloom_enabled;
            if vfx_playing_now {
                if let Ok(mut r) = self.renderer.lock() {
                    r.invalidate(false);
                }
                ctx.request_repaint();
            }
        }

        // Periodic autosave
        if self.last_autosave.elapsed() > Duration::from_secs(45) {
            self.last_autosave = Instant::now();
            if self.scene.source_path.is_some() {
                let p = sculta_core::project::autosave_path();
                let _ = save_project_file(
                    p,
                    &ProjectFile {
                        version: 1,
                        name: self.scene.name.clone(),
                        model_path: self.scene.source_path.clone().unwrap_or_default(),
                        camera: self.camera.clone(),
                        references: self.references.clone(),
                        forma_code: self.forma_code.clone(),
                        active_clip: self.active_clip,
                        timeline_time: self.anim_time,
                        workspace: self.workspace.label().to_string(),
                    },
                );
            }
        }

        // Global shortcuts via configurable Keymap (skip when typing or rebinding)
        if !self.show_home && !self.show_shortcuts && !self.show_about &&
            ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::K)) {
            self.show_commands = !self.show_commands;
            self.command_filter.clear();
            self.command_row=0;
        }
        if !ctx.wants_keyboard_input() && self.rebinding_action.is_none() && !self.show_home && !self.show_commands {
            if !self.show_about && !self.show_shortcuts && self.gizmo_drag.is_none()
                && self.active_node.is_some() && !ctx.memory(|m| m.any_popup_open())
                && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
            {
                self.select_single_node(None, false);
            }
            let km = self.keymap.clone();
            ctx.input(|i| {
                if km.pressed(i, KeyAction::Fullscreen) {
                    self.fullscreen = !self.fullscreen;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fullscreen));
                }
                if km.pressed(i, KeyAction::TogglePresentation) {
                    self.presentation_mode = !self.presentation_mode;
                }
                if km.pressed(i, KeyAction::OpenHome) {
                    self.show_home = true;
                }
                if km.pressed(i, KeyAction::ToolSelect) {
                    self.transform_tool = TransformTool::Select;
                }
                if km.pressed(i, KeyAction::ToggleEditMode) {
                    self.selection.mode = if self.selection.mode == EditMode::Object {
                        EditMode::Face
                    } else {
                        EditMode::Object
                    };
                }
                if km.pressed(i, KeyAction::ResetCamera) {
                    self.camera.apply_preset(ViewPreset::Iso);
                    self.camera.frame_aabb(&self.scene.world_aabb);
                    if let Ok(mut r) = self.renderer.lock() { r.invalidate(false); }
                }
                if km.pressed(i, KeyAction::FrameSelected) {
                    if let Some(idx) = self.active_node {
                        if let Some(n) = self.scene.nodes.get(idx) {
                            self.camera.frame_aabb(&n.aabb_world);
                            if let Ok(mut r) = self.renderer.lock() { r.invalidate(false); }
                        }
                    }
                }
                if km.pressed(i, KeyAction::ToggleOrtho) {
                    self.camera.orthographic = !self.camera.orthographic;
                    if let Ok(mut r) = self.renderer.lock() { r.invalidate(false); }
                }
                if km.pressed(i, KeyAction::ViewFront) {
                    self.camera.apply_preset(ViewPreset::Front);
                    if let Ok(mut r) = self.renderer.lock() { r.invalidate(false); }
                }
                if km.pressed(i, KeyAction::ViewRight) {
                    self.camera.apply_preset(ViewPreset::Right);
                    if let Ok(mut r) = self.renderer.lock() { r.invalidate(false); }
                }
                if km.pressed(i, KeyAction::ViewTop) {
                    self.camera.apply_preset(ViewPreset::Top);
                    if let Ok(mut r) = self.renderer.lock() { r.invalidate(false); }
                }
                if km.pressed(i, KeyAction::PlayPause) && !self.scene.animations.is_empty() {
                    self.anim_playing = !self.anim_playing;
                }
                if km.pressed(i, KeyAction::ToggleWireframe) {
                    self.render_params.show_wire_overlay = !self.render_params.show_wire_overlay;
                    if let Ok(mut r) = self.renderer.lock() { r.invalidate(false); }
                }
                if km.pressed(i, KeyAction::ToggleGrid) {
                    self.render_params.show_grid = !self.render_params.show_grid;
                    if let Ok(mut r) = self.renderer.lock() { r.invalidate(false); }
                }
                if km.pressed(i, KeyAction::HideSelected) {
                    if let Some(idx) = self.active_node {
                        if let Some(n) = self.scene.nodes.get_mut(idx) {
                            n.visible = false;
                            self.outliner_cache.mark_dirty();
                            if let Ok(mut r) = self.renderer.lock() { r.notify_static_node_modified(idx); }
                        }
                    }
                }
                if km.pressed(i, KeyAction::UnhideAll) {
                    for n in &mut self.scene.nodes { n.visible = true; }
                    self.outliner_cache.mark_dirty();
                    if let Ok(mut r) = self.renderer.lock() { r.invalidate(true); }
                }
            });
            if !self.show_shortcuts && !self.show_about && self.gizmo_drag.is_none() {
                if let Some(redo) = ctx.input_mut(take_history_shortcut) {
                    self.step_history(redo);
                }
            }
        }

        // Top Menu Bar
        egui::TopBottomPanel::top("sculta_menubar").exact_height(42.0).show(ctx, |ui| {
            self.draw_top_menu(ui, ctx);
        });

        // Bottom Telemetry Strip
        egui::TopBottomPanel::bottom("sculta_statusbar").exact_height(30.0).show(ctx, |ui| {
            let d = self.renderer.lock().map(|r| r.diagnostics.clone()).unwrap_or_default();
            let wide = ui.available_width() >= 1150.;
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 9.;
                let fps_col = if d.fps >= 55. { ACCENT_GREEN } else if d.fps >= 29. { ACCENT_ORANGE } else { ACCENT_RED };
                let fps = if d.idle_skipped { "Em repouso".to_owned() } else { format!("{:.0} FPS", d.fps) };
                ui.colored_label(if d.idle_skipped { TEXT_DIM } else { fps_col }, fps)
                    .on_hover_text(format!("1% low {:.1} FPS   P50 {:.1} ms   P95 {:.1} ms", d.fps_1pct_low, d.p50_ms, d.p95_ms));
                ui.separator();
                ui.colored_label(TEXT_SECONDARY, format!("GPU  {:.2} ms", d.gpu_total_ms))
                    .on_hover_text(format!("Interface  {:.2} ms", d.egui_ms));
                ui.colored_label(TEXT_SECONDARY, format!("{} draws", d.draw_calls))
                    .on_hover_text(format!("Batch {}  ·  Instâncias {}  ·  {}", d.batched_draws, d.instanced_draws, d.lod_level_used));
                if d.vfx_active_effects > 0 || d.vfx_live_particles > 0 {
                    ui.separator();
                    ui.colored_label(ACCENT_CYAN, format!("{} partículas", d.vfx_live_particles))
                        .on_hover_text(format!("VFX {:.2} ms   Bloom {:.2} ms   Simulação {}", d.gpu_vfx_ms, d.gpu_bloom_ms,
                            if d.vfx_gpu_compute_active { "GPU" } else { "CPU" }));
                }
                if self.loading_active { ui.colored_label(ACCENT_ORANGE, "Carregando…"); }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.colored_label(if self.bridge.is_some() { ACCENT_GREEN } else { TEXT_DIM },
                        if self.bridge.is_some() { "● MCP" } else { "MCP offline" })
                        .on_hover_text(self.window_title_string());
                    ui.separator();
                    ui.colored_label(TEXT_DIM, format!("{}  ·  {}", d.backend, d.profile_name));
                    if wide {
                        ui.separator();
                        ui.colored_label(TEXT_DIM, format!("RAM  {:.0} MB", d.ram_mb))
                            .on_hover_text(format!("Compartilhada  {:.0} MB", d.shared_mem_mb));
                    }
                });
            });
        });

        // Main Workspace Dock Area
        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| {
            if self.presentation_mode {
                self.draw_viewport_panel(ui, ctx);
            } else {
                let style = theme::dock_style(ctx.style().as_ref());
                let ws = self.workspace;
                let mut dock = self.layouts.remove(&ws).unwrap_or_else(|| build_workspace_dock(ws));
                {
                    let mut viewer = StudioDockViewer { app: self, ctx };
                    DockArea::new(&mut dock).style(style).show_inside(ui, &mut viewer);
                }
                self.layouts.insert(ws, dock);
            }
        });

        // Home Overlay
        if self.show_home {
            let prev_startup = self.show_home_on_startup;
            let act = home::draw_home_overlay(
                ctx,
                &self.assets,
                &self.recent_projects,
                &mut self.home_search,
                &mut self.home_category,
                &mut self.show_home_on_startup,
                &mut self.image_cache,
            );
            if prev_startup != self.show_home_on_startup {
                save_show_home_pref(self.show_home_on_startup);
            }
            match act {
                HomeAction::Close => self.show_home = false,
                HomeAction::OpenFileDialog => {
                    if let Some(p) = rfd::FileDialog::new().add_filter("3D", &["glb", "gltf", "obj"]).pick_file() {
                        self.show_home = false;
                        self.start_async_load_path(p.to_string_lossy().to_string(), Some(ctx.clone()));
                    }
                }
                HomeAction::NewFormaScene => {
                    self.show_home = false;
                    self.set_workspace(WorkspacePreset::Modelagem);
                    let code = self.forma_code.clone();
                    let res = self.compile_forma_live(&code, self.forma_strict);
                    self.forma_output = res.unwrap_or_else(|e| e);
                }
                HomeAction::LoadPath(p) => {
                    self.show_home = false;
                    self.start_async_load_path(p, Some(ctx.clone()));
                }
                HomeAction::LoadAsset(entry) => {
                    self.show_home = false;
                    self.start_async_load_asset(&entry, Some(ctx.clone()));
                }
                HomeAction::None => {}
            }
        }

        if self.show_about {
            egui::Window::new("Sobre o Sculta Studio").collapsible(false).resizable(false).show(ctx, |ui| {
                ui.strong("Sculta Studio v0.2.0 — Motor Nativo em Rust");
                ui.label("Renderizador wgpu DX12/Vulkan · UI egui/eframe · Runtime Forma WASM · Bridge MCP.");
                ui.label("Otimizado para Intel UHD Graphics 730 integrada.");
                if ui.button("Fechar").clicked() {
                    self.show_about = false;
                }
            });
        }

        if self.show_shortcuts {
            self.draw_shortcuts_modal(ctx);
        }

        if self.show_commands && !self.show_home { self.draw_commands(ctx); }
        self.last_egui_ms = ui_t0.elapsed().as_secs_f32() * 1000.0;
        if let Ok(mut r) = self.renderer.lock() {
            r.diagnostics.egui_ms = self.last_egui_ms;
            r.diagnostics.input_latency_ms = self.last_input_latency_ms;
            r.diagnostics.allocs_per_frame = frame_allocs;
            r.diagnostics.alloc_bytes_per_frame = frame_alloc_bytes;
        }
        self.drain_ready_waiters();
        if self.last_registry_sync.elapsed() > Duration::from_secs(1) {
            self.sync_instance_registry();
        }
    }

    fn on_exit(&mut self) {
        save_layouts_v3(self.workspace, &self.layouts);
    }
}

struct StudioDockViewer<'a> {
    app: &'a mut ScultaApp,
    ctx: &'a egui::Context,
}

impl<'a> TabViewer for StudioDockViewer<'a> {
    type Tab = StudioTab;

    fn title(&mut self, tab: &mut Self::Tab) -> egui::WidgetText {
        tab.title().into()
    }

    fn ui(&mut self, ui: &mut egui::Ui, tab: &mut Self::Tab) {
        match tab {
            StudioTab::Viewport => self.app.draw_viewport_panel(ui, self.ctx),
            StudioTab::AssetBrowser => self.app.draw_asset_browser_panel(ui, self.ctx),
            StudioTab::Outliner => self.app.draw_outliner_panel(ui),
            StudioTab::Inspector => self.app.draw_inspector_panel(ui),
            StudioTab::Modelagem => self.app.draw_modeling_forma_panel(ui),
            StudioTab::UvReferencia => self.app.draw_uv_reference_panel(ui),
            StudioTab::Animacao => self.app.draw_animation_panel(ui),
            StudioTab::RenderDiagnostico => self.app.draw_render_diagnostics_panel(ui),
            StudioTab::IaBridge => self.app.draw_ia_bridge_panel(ui),
            StudioTab::VfxLibrary => {
                let diag = self.app.renderer.lock().map(|r| r.diagnostics.clone()).unwrap_or_default();
                let act = vfx_ui::draw_vfx_library_panel(
                    ui,
                    &mut self.app.vfx,
                    &mut self.app.vfx_ui,
                    &diag,
                );
                self.app.handle_vfx_ui_action(act);
            }
            StudioTab::VfxInspector => {
                let act = vfx_ui::draw_vfx_inspector_panel(
                    ui,
                    &mut self.app.vfx,
                    &self.app.scene,
                    &mut self.app.vfx_ui,
                );
                self.app.handle_vfx_ui_action(act);
            }
            StudioTab::VfxTimeline => {
                let prev = (self.app.vfx.time, self.app.vfx.playing, self.app.vfx.quality);
                vfx_ui::draw_vfx_timeline_panel(ui, &mut self.app.vfx, &self.app.scene);
                if prev != (self.app.vfx.time, self.app.vfx.playing, self.app.vfx.quality) {
                    if let Ok(mut r) = self.app.renderer.lock() { r.invalidate(false); }
                    ui.ctx().request_repaint();
                }
            }
            StudioTab::VfxGraph => {
                if vfx_graph_ui::draw_vfx_graph_panel(ui, &mut self.app.vfx, &mut self.app.vfx_graph_ui) {
                    if let Ok(mut r) = self.app.renderer.lock() {
                        r.invalidate(false);
                    }
                }
            }
        }
    }
}

impl ScultaApp {
    fn draw_commands(&mut self, ctx: &egui::Context) {
        #[derive(Clone,Copy)]
        enum Action {
            Workspace(WorkspacePreset), Shade(ShadingMode), Frame, Studio, Grid, Present, Home,
            Tool(TransformTool), Graph, Keys,
        }
        let mut commands=vec![
            ("Enquadrar cena", "Câmera", Action::Frame),
            ("Fundo de estúdio", "Viewport", Action::Studio),
            ("Mostrar ou ocultar grade", "Viewport", Action::Grid),
            ("Modo apresentação", "Janela", Action::Present),
            ("Início", "Janela", Action::Home),
            ("Mover", "Ferramenta", Action::Tool(TransformTool::Move)),
            ("Girar", "Ferramenta", Action::Tool(TransformTool::Rotate)),
            ("Escalar", "Ferramenta", Action::Tool(TransformTool::Scale)),
            ("Grafo de nós VFX", "Efeitos", Action::Graph),
            ("Atalhos de teclado", "Janela", Action::Keys),
        ];
        for &ws in WorkspacePreset::all(){commands.push((ws.label(),"Área",Action::Workspace(ws)));}
        for &mode in ShadingMode::all(){commands.push((mode.label(),"Visualização",Action::Shade(mode)));}
        let normalize=|s:&str|s.to_lowercase().replace(['ã','á','â'],"a").replace('ç',"c").replace(['é','ê'],"e")
            .replace('í',"i").replace(['ó','õ'],"o").replace('ú',"u");
        let mut picked=None;
        let modal=egui::Modal::new(egui::Id::new("command_palette")).show(ctx,|ui|{
            ui.set_width((ctx.screen_rect().width()-72.).clamp(230.,495.));
            let field=ui.add(egui::TextEdit::singleline(&mut self.command_filter)
                .hint_text("Buscar área, ferramenta ou modo de visualização…").desired_width(f32::INFINITY));
            field.request_focus();
            if field.changed(){self.command_row=0;}
            let query=normalize(self.command_filter.trim());
            commands.retain(|(name,group,_)|normalize(&format!("{group} {name}")).contains(&query));
            if commands.is_empty() {ui.label("Nenhum comando encontrado.");return;}
            let last=commands.len()-1;
            self.command_row=self.command_row.min(last);
            let (up,down,enter)=ui.input(|i|(i.key_pressed(egui::Key::ArrowUp),i.key_pressed(egui::Key::ArrowDown),i.key_pressed(egui::Key::Enter)));
            if up {self.command_row=self.command_row.checked_sub(1).unwrap_or(last);}
            if down {self.command_row=(self.command_row+1)%commands.len();}
            if enter {picked=Some(commands[self.command_row].2);}
            ui.separator();
            egui::ScrollArea::vertical().max_height((ctx.screen_rect().height()*0.50).min(320.)).show(ui,|ui|{
                for (i,(name,group,act)) in commands.into_iter().enumerate(){
                    let (r,resp)=ui.allocate_exact_size(vec2(ui.available_width(),30.),Sense::click());
                    if i==self.command_row || resp.hovered(){
                        ui.painter().rect_filled(r,4.,if i==self.command_row{theme::ACCENT_ORANGE_DIM}else{theme::BG_HOVER});
                        if (up||down||field.changed()) && i==self.command_row {resp.scroll_to_me(None);}
                    }
                    let icon=match act {
                        Action::Workspace(WorkspacePreset::UvEditing)=>Icon::Reference,
                        Action::Workspace(WorkspacePreset::Renderizacao)=>Icon::Gauge,
                        Action::Present=>Icon::Maximize, Action::Frame=>Icon::FocusFrame,
                        Action::Grid=>Icon::Grid, Action::Studio=>Icon::Sun, Action::Graph=>Icon::Curve,
                        Action::Home=>Icon::Home, Action::Shade(_)=>Icon::Material,
                        Action::Tool(TransformTool::Move)=>Icon::Move,Action::Tool(TransformTool::Rotate)=>Icon::Rotate,
                        Action::Tool(TransformTool::Scale)=>Icon::Scale,_=>Icon::Mesh,
                    };
                    icons::paint(ui.painter(), Rect::from_center_size(r.left_center()+vec2(16.,0.),vec2(16.,16.)),icon,if self.command_row==i{ACCENT_ORANGE}else{TEXT_DIM});
                    ui.painter().text(r.left_center()+vec2(33.,0.),egui::Align2::LEFT_CENTER,name,egui::FontId::proportional(14.),TEXT_PRIMARY);
                    ui.painter().text(r.right_center()-vec2(10.,0.),egui::Align2::RIGHT_CENTER,group,egui::FontId::proportional(12.),TEXT_DIM);
                    if resp.clicked() {picked=Some(act);}
                }
            });
            ui.separator();
            ui.small("↑ ↓   Navegar       Enter   Executar       Esc   Fechar");
        });
        if modal.should_close() || ctx.input(|i|i.key_pressed(egui::Key::Escape)) {self.show_commands=false;}
        if let Some(act)=picked {
            self.show_commands=false;
            match act {
                Action::Workspace(ws)=>{self.presentation_mode=false; self.set_workspace(ws);}
                Action::Shade(m)=>self.render_params.shading=m,
                Action::Frame=>self.camera.frame_aabb(&self.scene.world_aabb),
                Action::Grid=>self.render_params.show_grid=!self.render_params.show_grid,
                Action::Studio=>self.render_params.studio_backdrop=!self.render_params.studio_backdrop,
                Action::Present=>self.presentation_mode=!self.presentation_mode,
                Action::Home=>self.show_home=true,
                Action::Tool(tool)=>self.transform_tool=tool,
                Action::Graph=>{self.presentation_mode=false; self.set_workspace(WorkspacePreset::Vfx);self.focus_tab(StudioTab::VfxGraph);}
                Action::Keys=>self.show_shortcuts=true,
            }
            if let Ok(mut r)=self.renderer.lock(){r.invalidate(true);}
        }
    }

    fn draw_shortcuts_modal(&mut self, ctx: &egui::Context) {
        let mut open = self.show_shortcuts;
        egui::Window::new("Atalhos Configuráveis")
            .open(&mut open)
            .resizable(false)
            .default_width(430.0)
            .show(ctx, |ui| {
                ui.colored_label(TEXT_DIM, "Viewport Blender: MMB Orbitar · Shift+MMB / RMB Pan · Scroll Zoom · G/R/S + X/Y/Z Modal");
                ui.separator();
                if let Some(rebind_act) = self.rebinding_action {
                    ui.colored_label(ACCENT_ORANGE, format!("Pressione qualquer tecla para '{}' (Esc cancela)...", rebind_act.label()));
                    let pressed = ctx.input(|i| i.keys_down.iter().next().copied());
                    if let Some(k) = pressed {
                        if k != egui::Key::Escape {
                            self.keymap.set_binding(rebind_act, k);
                        }
                        self.rebinding_action = None;
                    }
                }
                egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                    for &act in KeyAction::all() {
                        ui.horizontal(|ui| {
                            ui.label(act.label());
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let lbl = if self.rebinding_action == Some(act) {
                                    "Aguardando...".to_string()
                                } else {
                                    self.keymap.key_name(act).to_string()
                                };
                                if ui.button(lbl).clicked() {
                                    self.rebinding_action = Some(act);
                                }
                            });
                        });
                    }
                });
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("Restaurar Padrões").clicked() {
                        self.keymap = Keymap::default();
                        self.keymap.save();
                    }
                    if ui.button("Fechar").clicked() {
                        self.show_shortcuts = false;
                    }
                });
            });
        self.show_shortcuts = open;
    }

    fn draw_top_menu(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        egui::menu::bar(ui, |ui| {
            ui.set_min_height(37.);
            if widgets::icon_button(ui, Icon::Home, self.show_home, "Tela Inicial (F1)").clicked() {
                self.show_home = !self.show_home;
            }
            ui.colored_label(ACCENT_ORANGE, egui::RichText::new("SCULTA").strong().size(14.).extra_letter_spacing(1.3));
            ui.colored_label(TEXT_DIM, egui::RichText::new("STUDIO").size(11.).extra_letter_spacing(1.));
            ui.separator();

            ui.menu_button("Arquivo", |ui| {
                if ui.button("Tela Inicial...").clicked() { ui.close_menu(); self.show_home = true; }
                if ui.button("Abrir Modelo (.glb/.gltf/.obj)...").clicked() {
                    ui.close_menu();
                    if let Some(p) = rfd::FileDialog::new().add_filter("3D", &["glb", "gltf", "obj"]).pick_file() {
                        self.start_async_load_path(p.to_string_lossy().to_string(), Some(ctx.clone()));
                    }
                }
                if ui.button("Abrir Script .forma...").clicked() {
                    ui.close_menu();
                    if let Some(p) = rfd::FileDialog::new().add_filter("Forma", &["forma"]).pick_file() {
                        if let Ok(code) = fs::read_to_string(&p) {
                            self.forma_code = code;
                            let res = self.compile_forma_live(&self.forma_code.clone(), self.forma_strict);
                            self.forma_output = res.unwrap_or_else(|e| e);
                        }
                    }
                }
                if ui.button("Salvar Projeto (.sculta.json)...").clicked() {
                    ui.close_menu();
                    if let Some(p) = rfd::FileDialog::new().add_filter("Projeto Sculta", &["sculta.json"]).save_file() {
                        self.save_current_project(&p);
                    }
                }
                if ui.button("Abrir Projeto (.sculta.json)...").clicked() {
                    ui.close_menu();
                    if let Some(p) = rfd::FileDialog::new().add_filter("Projeto Sculta", &["json"]).pick_file() {
                        if let Ok(pf) = load_project_file(&p) {
                            if !pf.forma_code.is_empty() { self.forma_code = pf.forma_code; }
                            self.references = pf.references;
                            self.camera = pf.camera;
                            if !pf.model_path.is_empty() {
                                self.start_async_load_path(pf.model_path, Some(ctx.clone()));
                            }
                        }
                    }
                }
                ui.menu_button("Projetos Recentes", |ui| {
                    let recs = self.recent_projects.clone();
                    if recs.is_empty() { ui.label("Nenhum projeto recente"); }
                    for r in recs {
                        if ui.button(&r).clicked() {
                            ui.close_menu();
                            self.start_async_load_path(r, Some(ctx.clone()));
                        }
                    }
                });
                ui.separator();
                if ui.button("Exportar .GLB...").clicked() {
                    ui.close_menu();
                    if let Some(p) = rfd::FileDialog::new().add_filter("GLB", &["glb"]).save_file() {
                        match export_glb(&self.scene, &p) {
                            Ok(_) => self.log(format!("Exportado GLB: {}", p.display())),
                            Err(e) => self.log(format!("Erro GLB: {e}")),
                        }
                    }
                }
                if ui.button("Exportar .OBJ...").clicked() {
                    ui.close_menu();
                    if let Some(p) = rfd::FileDialog::new().add_filter("OBJ", &["obj"]).save_file() {
                        match export_obj(&self.scene, &p) {
                            Ok(_) => self.log(format!("Exportado OBJ: {}", p.display())),
                            Err(e) => self.log(format!("Erro OBJ: {e}")),
                        }
                    }
                }
                ui.separator();
                if ui.button("Sair").clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });

            ui.menu_button("Editar", |ui| {
                if ui.add_enabled(self.can_step_history(false), egui::Button::new("Desfazer (Ctrl+Z)")).clicked() {
                    ui.close_menu();
                    self.step_history(false);
                }
                if ui.add_enabled(self.can_step_history(true), egui::Button::new("Refazer (Ctrl+Y)")).clicked() {
                    ui.close_menu();
                    self.step_history(true);
                }
                if ui.button("Ocultar Selecionado (H)").clicked() {
                    ui.close_menu();
                    if let Some(idx) = self.active_node {
                        if let Some(n) = self.scene.nodes.get_mut(idx) {
                            n.visible = false;
                            self.outliner_cache.mark_dirty();
                            if let Ok(mut r) = self.renderer.lock() { r.notify_static_node_modified(idx); }
                        }
                    }
                }
                if ui.button("Mostrar Todos (U)").clicked() {
                    ui.close_menu();
                    for n in &mut self.scene.nodes { n.visible = true; }
                    self.outliner_cache.mark_dirty();
                    if let Ok(mut r) = self.renderer.lock() { r.invalidate(true); }
                }
            });

            ui.menu_button("Modelagem", |ui| {
                if ui.button("Extrude (+0.15m)").clicked() { ui.close_menu(); self.run_edit_op(EditOp::Extrude { distance: 0.15 }, "Extrude"); }
                if ui.button("Inset (0.25)").clicked() { ui.close_menu(); self.run_edit_op(EditOp::Inset { amount: 0.25, depth: 0.0 }, "Inset"); }
                if ui.button("Bevel (0.08)").clicked() { ui.close_menu(); self.run_edit_op(EditOp::Bevel { amount: 0.08 }, "Bevel"); }
                if ui.button("Mirror X").clicked() { ui.close_menu(); self.run_edit_op(EditOp::Mirror { axis: 0 }, "Mirror X"); }
                if ui.button("Subdivide").clicked() { ui.close_menu(); self.run_edit_op(EditOp::Subdivide, "Subdivide"); }
                if ui.button("Smooth Shading").clicked() { ui.close_menu(); self.run_edit_op(EditOp::SmoothNormals, "Smooth"); }
                if ui.button("Flat Shading").clicked() { ui.close_menu(); self.run_edit_op(EditOp::FlatNormals, "Flat"); }
            });

            ui.menu_button("Materiais", |ui| {
                if ui.button("Novo Material PBR").clicked() {
                    ui.close_menu();
                    self.history.push(&self.scene, "Novo Material", false);
                    let idx = self.scene.materials.len();
                    self.scene.materials.push(MaterialData { name: format!("Material_{idx}"), ..Default::default() });
                    self.scene.material_version += 1;
                    self.log(format!("Criado Material_{idx}"));
                }
                if ui.button("Modo Material Preview").clicked() {
                    ui.close_menu();
                    self.render_params.shading = ShadingMode::MaterialPreview;
                    if let Ok(mut r) = self.renderer.lock() { r.invalidate(false); }
                }
            });

            ui.menu_button("Animação", |ui| {
                if ui.button(if self.anim_playing { "Pausar (Espaço)" } else { "Reproduzir (Espaço)" }).clicked() {
                    ui.close_menu();
                    self.anim_playing = !self.anim_playing;
                }
                if ui.button("Voltar ao Início").clicked() {
                    ui.close_menu();
                    self.anim_time = 0.0;
                    self.scene.evaluate_animation(self.active_clip, 0.0);
                    if let Ok(mut r) = self.renderer.lock() { r.invalidate(true); }
                }
            });

            ui.menu_button("Renderização", |ui| {
                if ui.button("Capturar PNG 1080p...").clicked() {
                    ui.close_menu();
                    if let Some(p) = rfd::FileDialog::new().add_filter("PNG", &["png"]).save_file() {
                        let rendered = self.renderer.lock().ok().and_then(|mut r| {
                            r.render_to_png_bytes(&mut self.scene, &self.camera, &self.settings, &self.render_params, Some(&mut self.vfx), 1920, 1080).ok()
                        });
                        if let Some(bytes) = rendered {
                            let _ = fs::write(&p, bytes);
                            self.log(format!("Render 1080p salvo em {}", p.display()));
                        }
                    }
                }
                ui.checkbox(&mut self.render_params.transparent_bg, "Fundo Transparente na Captura");
            });

            ui.menu_button("Janela", |ui| {
                if ui.button(if self.fullscreen { "Sair da Tela Cheia (F11)" } else { "Tela Cheia (F11)" }).clicked() {
                    ui.close_menu();
                    self.fullscreen = !self.fullscreen;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fullscreen));
                }
                if ui.button(if self.presentation_mode { "Mostrar Painéis (F9)" } else { "Modo Apresentação (F9)" }).clicked() {
                    ui.close_menu();
                    self.presentation_mode = !self.presentation_mode;
                }
                if ui.button("Resetar Layout deste Workspace").clicked() {
                    ui.close_menu();
                    self.layouts.insert(self.workspace, build_workspace_dock(self.workspace));
                }
            });

            ui.menu_button("Ajuda", |ui| {
                if ui.button("Buscar comando    Ctrl+K").clicked() {
                    ui.close_menu();
                    self.show_commands=true;
                    self.command_filter.clear();
                    self.command_row=0;
                }
                if ui.button("Atalhos Configuráveis...").clicked() { ui.close_menu(); self.show_shortcuts = true; }
                if ui.button("Sobre o Sculta Studio").clicked() { ui.close_menu(); self.show_about = true; }
            });

            if ui.available_width()>880. {
                ui.separator();
                for (undo,icon,hint,enabled) in [
                    (true,Icon::Undo,"Desfazer (Ctrl+Z)",self.can_step_history(false)),
                    (false,Icon::Redo,"Refazer (Ctrl+Y)",self.can_step_history(true)),
                ] {
                    let button=ui.add_enabled_ui(enabled,|ui|widgets::icon_button(ui,icon,false,hint)).inner;
                    if button.clicked() {
                        self.step_history(!undo);
                    }
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 2.;
                if ui.available_width()>783. {
                    if widgets::icon_button(ui,Icon::Search,false,"Buscar comando (Ctrl+K)").clicked(){
                        self.show_commands=true;
                        self.command_filter.clear();
                        self.command_row=0;
                    }
                    ui.separator();
                }
                if ui.available_width() < 705. {
                    egui::ComboBox::from_id_salt("workspace_switch")
                        .selected_text(self.workspace.label()).show_ui(ui, |ui| {
                            for &ws in WorkspacePreset::all() {
                                if ui.selectable_label(self.workspace == ws, ws.label()).clicked() {
                                    self.set_workspace(ws);
                                }
                            }
                        });
                } else {
                    for &ws in WorkspacePreset::all().iter().rev() {
                        if widgets::workspace_tab(ui, ws.label(), self.workspace == ws).clicked() {
                            self.set_workspace(ws);
                        }
                    }
                }
            });
        });
    }

    fn draw_viewport_panel(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        // 1) Compact Header Bar
        ui.horizontal_wrapped(|ui| {
            egui::ComboBox::from_id_salt("shading_cb_v2")
                .selected_text(self.render_params.shading.label())
                .width(120.0)
                .show_ui(ui, |ui| {
                    for mode in ShadingMode::all() {
                        if ui.selectable_value(&mut self.render_params.shading, *mode, mode.label()).changed() {
                            if let Ok(mut r) = self.renderer.lock() { r.invalidate(true); }
                        }
                    }
                });

            if self.render_params.shading == ShadingMode::TextureMaps {
                egui::ComboBox::from_id_salt("tex_ch_cb_v2")
                    .selected_text(format!("{:?}", self.render_params.tex_channel))
                    .width(85.0)
                    .show_ui(ui, |ui| {
                        for ch in [
                            TextureChannelView::Albedo,
                            TextureChannelView::Normal,
                            TextureChannelView::Roughness,
                            TextureChannelView::Metallic,
                            TextureChannelView::Ao,
                        ] {
                            if ui.selectable_value(&mut self.render_params.tex_channel, ch, format!("{ch:?}")).changed() {
                                if let Ok(mut r) = self.renderer.lock() { r.invalidate(false); }
                            }
                        }
                    });
            }

            if widgets::icon_button(ui, Icon::Wireframe, self.render_params.show_wire_overlay, "Wireframe (Z)").clicked() {
                self.render_params.show_wire_overlay = !self.render_params.show_wire_overlay;
                if let Ok(mut r) = self.renderer.lock() { r.invalidate(false); }
            }
            if widgets::icon_button(ui, Icon::Grid, self.render_params.show_grid, "Grade (V)").clicked() {
                self.render_params.show_grid = !self.render_params.show_grid;
                if let Ok(mut r) = self.renderer.lock() { r.invalidate(false); }
            }
            if widgets::icon_button(ui, Icon::Sun, self.render_params.studio_backdrop,
                "Fundo de estúdio e sombra de contato na viewport").clicked() {
                self.render_params.studio_backdrop = !self.render_params.studio_backdrop;
                if let Ok(mut r) = self.renderer.lock() { r.invalidate(false); }
            }
            let ortho_ic = if self.camera.orthographic { Icon::Ortho } else { Icon::Persp };
            if widgets::icon_button(ui, ortho_ic, self.camera.orthographic, "Orto / Persp (Num5)").clicked() {
                self.camera.orthographic = !self.camera.orthographic;
                if let Ok(mut r) = self.renderer.lock() { r.invalidate(false); }
            }
            ui.separator();
            for (lbl, preset) in [("3/4", ViewPreset::Iso), ("Frente", ViewPreset::Front), ("Lado", ViewPreset::Right), ("Topo", ViewPreset::Top)] {
                if ui.small_button(lbl).clicked() {
                    self.camera.apply_preset(preset);
                    if let Ok(mut r) = self.renderer.lock() { r.invalidate(false); }
                }
            }
            if ui.available_width() < 108. { return; }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let d = self.renderer.lock().map(|r| r.diagnostics.clone()).unwrap_or_default();
                let res_lbl = if d.effective_render_scale < 0.99 {
                    format!("{}x{} ({:.0}%)", d.active_render_width, d.active_render_height, d.effective_render_scale * 100.0)
                } else {
                    format!("{}x{}", d.active_render_width, d.active_render_height)
                };
                ui.colored_label(TEXT_DIM, egui::RichText::new(res_lbl).size(10.5));
            });
        });

        // 2) Body = Left Vertical Icon Tool Rail (36px) + Viewport Canvas
        ui.horizontal_top(|ui| {
            let rail_h = ui.available_height().max(120.0);
            ui.allocate_ui_with_layout(
                vec2(42.0, rail_h),
                egui::Layout::top_down(egui::Align::Center),
                |ui| {
                    ui.set_width(42.0);
                    ui.set_max_width(42.0);
                    egui::Frame::NONE
                        .fill(BG_DEEP)
                        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                        .inner_margin(egui::Margin::same(4))
                        .show(ui, |ui| {
                            ui.set_width(32.0);
                            ui.set_max_width(32.0);
                            ui.set_min_height((rail_h - 10.0).max(100.0));
                            ui.vertical_centered(|ui| {
                                if widgets::tool_rail_button(ui, Icon::Select, self.transform_tool == TransformTool::Select, "Selecionar (Q)").clicked() {
                                    self.transform_tool = TransformTool::Select;
                                }
                                if widgets::tool_rail_button(ui, Icon::Move, self.transform_tool == TransformTool::Move, "Mover XYZ (G)").clicked() {
                                    self.transform_tool = TransformTool::Move;
                                }
                                if widgets::tool_rail_button(ui, Icon::Rotate, self.transform_tool == TransformTool::Rotate, "Girar XYZ (R)").clicked() {
                                    self.transform_tool = TransformTool::Rotate;
                                }
                                if widgets::tool_rail_button(ui, Icon::Scale, self.transform_tool == TransformTool::Scale, "Escalar XYZ (S)").clicked() {
                                    self.transform_tool = TransformTool::Scale;
                                }
                                let (sep_rect, _) = ui.allocate_exact_size(vec2(24.0, 8.0), Sense::hover());
                                ui.painter().hline(
                                    sep_rect.min.x + 2.0..=sep_rect.max.x - 2.0,
                                    sep_rect.center().y,
                                    Stroke::new(1.0_f32, BORDER_SUBTLE),
                                );
                                let is_edit = self.selection.mode != EditMode::Object;
                                let mode_ic = if is_edit { Icon::EditMode } else { Icon::ObjectMode };
                                if widgets::tool_rail_button(ui, mode_ic, is_edit, "Alternar Object / Edit Mode (Tab)").clicked() {
                                    self.selection.mode = if is_edit { EditMode::Object } else { EditMode::Face };
                                }
                                if widgets::tool_rail_button(ui, Icon::Snap, self.snap_enabled, "Snap na Grade / Ângulo").clicked() {
                                    self.snap_enabled = !self.snap_enabled;
                                }
                                if widgets::tool_rail_button(ui, Icon::FocusFrame, false, "Enquadrar Seleção (F)").clicked() {
                                    if let Some(idx) = self.active_node {
                                        if let Some(n) = self.scene.nodes.get(idx) {
                                            self.camera.frame_aabb(&n.aabb_world);
                                            if let Ok(mut r) = self.renderer.lock() { r.invalidate(false); }
                                        }
                                    }
                                }
                                if widgets::tool_rail_button(ui, Icon::Refresh, false, "Resetar Câmera (Home)").clicked() {
                                    self.camera.apply_preset(ViewPreset::Iso);
                                    self.camera.frame_aabb(&self.scene.world_aabb);
                                    if let Ok(mut r) = self.renderer.lock() { r.invalidate(false); }
                                }
                            });
                        });
                },
            );

            let vp_rect = ui.available_rect_before_wrap();
            let active_ref = self.active_ref_idx.and_then(|i| self.references.get(i).cloned()).filter(|r| r.visible);
            let show_side = active_ref.as_ref().map_or(false, |r| r.mode == ReferenceMode::SideBySide);
            let img_rect = if show_side {
                Rect::from_min_max(vp_rect.min, Pos2::new(vp_rect.center().x - 2.0, vp_rect.max.y))
            } else {
                vp_rect
            };

            // =========================================================================
            // STRICT INPUT-BEFORE-RENDER PIPELINE (zero 1-frame camera/gizmo lag!)
            // =========================================================================
            let input_t0 = Instant::now();
            let resp = ui.allocate_rect(vp_rect, Sense::click_and_drag());
            let mut moved = false;
            let mut scene_changed = false;

            // Blender Modal G/R/S keyboard triggers
            if !ctx.wants_keyboard_input() && self.gizmo_drag.is_none() && self.active_node.is_some() {
                let km = self.keymap.clone();
                let trigger = ctx.input(|i| {
                    if km.pressed(i, KeyAction::ToolMove) { Some(TransformTool::Move) }
                    else if km.pressed(i, KeyAction::ToolRotate) { Some(TransformTool::Rotate) }
                    else if km.pressed(i, KeyAction::ToolScale) { Some(TransformTool::Scale) }
                    else { None }
                });
                if let Some(tool) = trigger {
                    self.transform_tool = tool;
                    if let Some(n_idx) = self.active_node {
                        if let Some(n) = self.scene.nodes.get(n_idx) {
                            self.history.push(&self.scene, format!("Modal {tool:?}"), false);
                            let ptr = ctx.input(|i| i.pointer.hover_pos()).unwrap_or(img_rect.center());
                            self.gizmo_drag = Some(GizmoDragState {
                                node_idx: n_idx,
                                tool,
                                handle: GizmoHandle::Free,
                                start_translation: n.translation,
                                start_rotation: n.rotation,
                                start_scale: n.scale,
                                start_mouse: ptr,
                                current_mouse: ptr,
                                is_modal: true,
                                delta_label: format!("{tool:?} Livre (X/Y/Z trava, Enter confirma, Esc cancela)"),
                            });
                        }
                    }
                }
            }

            // Active Gizmo or Modal drag processing
            let active_pivot = self.active_node.and_then(|i| self.scene.nodes.get(i)).map(|n| n.world_matrix.transform_point3(Vec3::ZERO));
            self.gizmo_hover = if !self.show_gizmos {
                None
            } else if self.gizmo_drag.is_none() {
                active_pivot.and_then(|pv| {
                    ctx.input(|i| i.pointer.hover_pos())
                        .and_then(|ptr| hit_test_gizmo(&self.camera, img_rect, pv, self.transform_tool, ptr))
                })
            } else {
                self.gizmo_drag.as_ref().map(|d| d.handle)
            };

            // Orientation widget interaction first if hovered/dragged
            let orient_changed = self.show_gizmos && interact_and_draw_orientation_gizmo(ui, img_rect, &mut self.camera);
            if orient_changed {
                moved = true;
            }

            // Handle modal transform updates (mouse move + X/Y/Z lock + confirm/cancel)
            let mut commit_modal = false;
            let mut cancel_modal = false;
            if let Some(drag) = &mut self.gizmo_drag {
                if drag.is_modal {
                    ctx.input(|i| {
                        if i.key_pressed(egui::Key::X) { drag.set_axis_constraint(GizmoHandle::AxisX); }
                        if i.key_pressed(egui::Key::Y) { drag.set_axis_constraint(GizmoHandle::AxisY); }
                        if i.key_pressed(egui::Key::Z) { drag.set_axis_constraint(GizmoHandle::AxisZ); }
                        if let Some(p) = i.pointer.hover_pos() {
                            if drag.current_mouse != p {
                                drag.current_mouse = p;
                                moved = true;
                            }
                        }
                        if i.key_pressed(egui::Key::Enter) || i.pointer.primary_clicked() {
                            commit_modal = true;
                        }
                        if i.key_pressed(egui::Key::Escape) || i.pointer.secondary_clicked() {
                            cancel_modal = true;
                        }
                    });
                    if cancel_modal {
                        if let Some(n) = self.scene.nodes.get_mut(drag.node_idx) {
                            n.translation = drag.start_translation;
                            n.rotation = drag.start_rotation;
                            n.scale = drag.start_scale;
                            self.scene.update_world_transforms();
                            scene_changed = true;
                        }
                        self.gizmo_drag = None;
                    } else {
                        let (t, r, s) = apply_gizmo_drag(&self.camera, img_rect, drag, self.snap_enabled, self.snap_step);
                        if let Some(n) = self.scene.nodes.get_mut(drag.node_idx) {
                            n.translation = t;
                            n.rotation = r;
                            n.scale = s;
                            self.scene.update_world_transforms();
                            scene_changed = true;
                        }
                        if commit_modal {
                            self.gizmo_drag = None;
                        }
                    }
                }
            }

            // Direct gizmo drag start
            if self.show_gizmos && self.gizmo_drag.is_none() && resp.drag_started_by(egui::PointerButton::Primary) {
                if let (Some(pv), Some(ptr), Some(n_idx)) = (active_pivot, resp.interact_pointer_pos(), self.active_node) {
                    if let Some(h) = hit_test_gizmo(&self.camera, img_rect, pv, self.transform_tool, ptr) {
                        if let Some(n) = self.scene.nodes.get(n_idx) {
                            self.history.push(&self.scene, format!("Gizmo {:?}", self.transform_tool), false);
                            self.gizmo_drag = Some(GizmoDragState {
                                node_idx: n_idx,
                                tool: self.transform_tool,
                                handle: h,
                                start_translation: n.translation,
                                start_rotation: n.rotation,
                                start_scale: n.scale,
                                start_mouse: ptr,
                                current_mouse: ptr,
                                is_modal: false,
                                delta_label: String::new(),
                            });
                        }
                    }
                }
            }

            if let Some(drag) = &mut self.gizmo_drag {
                if !drag.is_modal {
                    if resp.dragged_by(egui::PointerButton::Primary) {
                        if let Some(ptr) = resp.interact_pointer_pos() {
                            drag.current_mouse = ptr;
                            let (t, r, s) = apply_gizmo_drag(&self.camera, img_rect, drag, self.snap_enabled, self.snap_step);
                            if let Some(n) = self.scene.nodes.get_mut(drag.node_idx) {
                                n.translation = t;
                                n.rotation = r;
                                n.scale = s;
                                self.scene.update_world_transforms();
                                scene_changed = true;
                                moved = true;
                            }
                        }
                    } else {
                        self.gizmo_drag = None;
                    }
                }
            }

            // Camera Orbit / Pan (only when not dragging gizmo and not dragging orientation cube)
            if self.gizmo_drag.is_none() && !orient_changed && resp.dragged() {
                let delta = resp.drag_delta();
                if delta.length_sq() > 0.0 {
                    let shift = ui.input(|i| i.modifiers.shift);
                    let right_or_pan = resp.dragged_by(egui::PointerButton::Secondary)
                        || (resp.dragged_by(egui::PointerButton::Middle) && shift);
                    if right_or_pan {
                        let view_dir = (self.camera.target - self.camera.eye()).normalize_or_zero();
                        let right = view_dir.cross(Vec3::Y).normalize_or(Vec3::X);
                        let up = right.cross(view_dir).normalize_or(Vec3::Y);
                        let pan_speed = self.camera.distance * 0.0014;
                        self.camera.target -= right * (delta.x * pan_speed);
                        self.camera.target += up * (delta.y * pan_speed);
                        moved = true;
                    } else if resp.dragged_by(egui::PointerButton::Middle)
                        || resp.dragged_by(egui::PointerButton::Primary)
                    {
                        self.camera.yaw -= delta.x * 0.0075;
                        self.camera.pitch = (self.camera.pitch + delta.y * 0.0075).clamp(-1.55, 1.55);
                        moved = true;
                    }
                }
            }

            if resp.hovered() {
                let scroll = ui.input(|i| i.raw_scroll_delta.y);
                if scroll.abs() > 0.01 {
                    let zoom = (-scroll * 0.0015).exp();
                    self.camera.distance = (self.camera.distance * zoom).clamp(0.15, 250.0);
                    moved = true;
                }
            }

            // Picking on LMB Click (when not dragging gizmo/camera)
            if resp.clicked_by(egui::PointerButton::Primary) && self.gizmo_hover.is_none()
                && self.gizmo_drag.is_none() && !commit_modal && !cancel_modal && !orient_changed
                && !self.show_home && !self.show_commands && !self.show_shortcuts && !self.show_about
            {
                if let Some(pos) = resp.interact_pointer_pos() {
                    let compass = Rect::from_center_size(img_rect.right_top()+vec2(-42.,42.),vec2(66.,66.));
                    if img_rect.contains(pos) && !(self.show_gizmos && compass.contains(pos)) {
                        let nx = ((pos.x - img_rect.min.x) / img_rect.width()) * 2.0 - 1.0;
                        let ny = 1.0 - ((pos.y - img_rect.min.y) / img_rect.height()) * 2.0;
                        let aspect = img_rect.width() / img_rect.height().max(1.0);
                        let (ro, rd) = self.camera.ray_from_ndc(nx, ny, aspect);
                        let multi = ui.input(|i| i.modifiers.shift || i.modifiers.ctrl);
                        if let Some((node_idx, _)) = self.scene.pick_node(ro, rd) {
                            self.select_single_node(Some(node_idx), multi);
                            if self.active_node == Some(node_idx) && self.selection.mode != EditMode::Object {
                                self.pick_edit_element(node_idx, ro, rd);
                            }
                        } else if !multi && self.active_node.is_some() {
                            self.select_single_node(None, false);
                        }
                    }
                }
            }

            if !self.interactive_bench.is_some() {
                self.render_params.camera_moving = moved;
            }
            if scene_changed {
                if let (Some(idx), Ok(mut r)) = (self.active_node, self.renderer.lock()) {
                    r.notify_static_node_modified(idx);
                }
            } else if moved {
                if let Ok(mut r) = self.renderer.lock() {
                    r.invalidate(false);
                }
            }

            // Now render immediately with the fresh camera & transform state!
            let pw = (img_rect.width().max(64.0)).round() as u32;
            let ph = (img_rect.height().max(64.0)).round() as u32;
            let mut uv_max = [1.0f32, 1.0f32];
            if let Ok(mut r) = self.renderer.lock() {
                let target_recreated = r.resize_targets_if_needed(
                    pw,
                    ph,
                    &self.settings,
                    self.render_params.camera_moving,
                    self.render_params.animating,
                );
                if target_recreated {
                    self.wgpu_rs.renderer.write().update_egui_texture_from_wgpu_texture(
                        &self.wgpu_rs.device,
                        r.color_view(),
                        wgpu::FilterMode::Linear,
                        self.viewport_tex_id,
                    );
                }
                r.render_scene(&mut self.scene, &self.camera, &self.settings, &self.render_params, Some(&mut self.vfx), false);
                uv_max = r.active_uv_max();
                self.rendered_frame_count = self.rendered_frame_count.saturating_add(1);
            }
            if let Some(dropped_preset) = resp.dnd_release_payload::<VfxPreset>() {
                self.push_vfx_undo("Soltar Preset VFX");
                self.vfx.add_preset(None, *dropped_preset, VfxAttachTarget::Global, 42, &self.scene);
                self.vfx.enabled = true;
                self.vfx.playing = true;
                self.settings.bloom_enabled = self.vfx.post.bloom_enabled;
                if let Ok(mut r) = self.renderer.lock() { r.invalidate(false); }
                ctx.request_repaint();
            }
            if moved || scene_changed || self.render_params.camera_moving {
                self.last_input_latency_ms = input_t0.elapsed().as_secs_f32() * 1000.0;
                ctx.request_repaint();
            }

            // Paint GPU viewport texture using active sub-viewport UV
            ui.painter().image(
                self.viewport_tex_id,
                img_rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(uv_max[0], uv_max[1])),
                Color32::WHITE,
            );

            // Paint Reference Overlay / Side-by-Side (async cached, never blocks main thread)
            if let Some(ref_img) = active_ref {
                if let Some(tex) = self.image_cache.get_ref(&ref_img.path) {
                    if ref_img.mode == ReferenceMode::SideBySide {
                        let right_rect = Rect::from_min_max(Pos2::new(vp_rect.center().x + 2.0, vp_rect.min.y), vp_rect.max);
                        ui.painter().rect_filled(right_rect, 0.0, BG_DEEP);
                        let fit = fit_aspect_rect(right_rect.shrink(8.0), tex.size_vec2());
                        ui.painter().image(tex.id(), fit, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                    } else {
                        let mut tint = if ref_img.mode == ReferenceMode::Silhouette {
                            Color32::from_rgba_unmultiplied(240, 142, 36, (ref_img.opacity * 255.0) as u8)
                        } else {
                            Color32::from_rgba_unmultiplied(255, 255, 255, (ref_img.opacity * 255.0) as u8)
                        };
                        if ref_img.opacity <= 0.01 { tint = Color32::TRANSPARENT; }
                        let mut fit = fit_aspect_rect(img_rect, tex.size_vec2());
                        let c = fit.center() + vec2(ref_img.offset[0] * 100.0, ref_img.offset[1] * 100.0);
                        let half = fit.size() * 0.5 * ref_img.scale.max(0.1);
                        fit = Rect::from_center_size(c, half * 2.0);
                        ui.painter().image(tex.id(), fit, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), tint);
                    }
                }
            }

            // Paint interactive 3D XYZ Gizmo on top of selected node & orientation widget last
            if self.show_gizmos {
                if let Some(n_idx) = self.active_node {
                    if let Some(n) = self.scene.nodes.get(n_idx) {
                        let pv = n.world_matrix.transform_point3(Vec3::ZERO);
                        draw_3d_gizmo(
                            ui.painter(),
                            &self.camera,
                            img_rect,
                            pv,
                            self.transform_tool,
                            self.gizmo_hover,
                            self.gizmo_drag.as_ref(),
                        );
                    }
                }
                let _ = interact_and_draw_orientation_gizmo(ui, img_rect, &mut self.camera);
            }
        });
    }

    fn pick_edit_element(&mut self, node_idx: usize, ro: Vec3, rd: Vec3) {
        let Some(node) = self.scene.nodes.get(node_idx) else { return; };
        let Some(&p_idx) = node.primitives.first() else { return; };
        let Some(mesh) = self.scene.meshes.get(p_idx) else { return; };
        let inv_m = node.world_matrix.inverse();
        let l_ro = inv_m.transform_point3(ro);
        let l_rd = inv_m.transform_vector3(rd).normalize_or_zero();

        let mut best_t = f32::INFINITY;
        let mut best_tri = None;
        for (f_idx, tri) in mesh.indices.chunks_exact(3).enumerate() {
            let p0 = Vec3::from_array(mesh.vertices[tri[0] as usize].pos);
            let p1 = Vec3::from_array(mesh.vertices[tri[1] as usize].pos);
            let p2 = Vec3::from_array(mesh.vertices[tri[2] as usize].pos);
            if let Some(t) = sculta_core::ray_tri(l_ro, l_rd, p0, p1, p2) {
                if t < best_t {
                    best_t = t;
                    best_tri = Some((f_idx, tri[0], tri[1], tri[2]));
                }
            }
        }
        if let Some((f_idx, v0, v1, v2)) = best_tri {
            self.selection.faces.clear();
            self.selection.faces.insert(f_idx);
            self.selection.vertices.clear();
            self.selection.vertices.insert(v0);
            self.selection.vertices.insert(v1);
            self.selection.vertices.insert(v2);
        }
    }

    fn draw_asset_browser_panel(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.horizontal(|ui| {
            widgets::search_field(ui, &mut self.asset_filter, "Buscar projeto...", ui.available_width() - 32.0);
            if widgets::icon_button(ui, Icon::Refresh, false, "Reescanear projetos").clicked() {
                self.assets = discover_workspace_assets(&self.workspace_root);
            }
        });
        ui.separator();

        let filter = self.asset_filter.to_lowercase();
        let items: Vec<StudioAssetEntry> = self
            .assets
            .iter()
            .filter(|a| filter.is_empty() || a.label.to_lowercase().contains(&filter) || a.category.to_lowercase().contains(&filter))
            .cloned()
            .collect();

        egui::ScrollArea::vertical().show(ui, |ui| {
            for entry in items {
                let active = self.scene.source_path.as_deref().is_some_and(|path| Path::new(path)==Path::new(&entry.glb_path));
                let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 61.), Sense::click());
                let p = ui.painter();
                p.rect_filled(rect, 5., if active { theme::ACCENT_ORANGE_DIM }
                    else if response.hovered() { theme::BG_HOVER } else { BG_SURFACE });
                if active { p.rect_filled(Rect::from_center_size(rect.left_center()+vec2(1.5,0.),vec2(3.,36.)),1.5,ACCENT_ORANGE); }
                let thumb = Rect::from_center_size(rect.left_center()+vec2(33.,0.),vec2(48.,48.));
                if let Some(tex) = entry.thumbnail_path.as_ref().and_then(|tp| self.image_cache.get_thumb(tp)) {
                    p.image(tex.id(), thumb, Rect::from_min_max(Pos2::ZERO,egui::pos2(1.,1.)), Color32::WHITE);
                } else {
                    p.rect_filled(thumb, 4., BG_DEEP);
                    icons::paint(p, thumb.shrink(12.), Icon::Mesh, TEXT_DIM);
                }
                let label = Rect::from_min_max(rect.min+vec2(65.,0.),rect.max-vec2(23.,0.));
                let text = p.with_clip_rect(label.intersect(ui.clip_rect()));
                text.text(label.min+vec2(0.,10.),egui::Align2::LEFT_TOP,&entry.label, egui::FontId::proportional(14.),
                    if active { ACCENT_ORANGE } else { TEXT_PRIMARY });
                let meta = format!("{}{}{}", entry.category, if entry.has_animation { "  ·  Anim" } else { "" },
                    if entry.forma_path.is_some() { "  ·  Forma" } else { "" });
                text.text(label.min+vec2(0.,32.),egui::Align2::LEFT_TOP,meta,egui::FontId::proportional(11.5), TEXT_DIM);
                icons::paint(p, Rect::from_center_size(rect.right_center()-vec2(13.,0.),vec2(13.,13.)),Icon::ChevronRight,
                    if response.hovered() { ACCENT_ORANGE } else { TEXT_DIM });
                if response.on_hover_text(format!("Abrir {}", entry.label)).clicked() {
                    self.start_async_load_asset(&entry, Some(ctx.clone()));
                }
                ui.add_space(4.0);
            }
        });
    }

    fn draw_outliner_panel(&mut self, ui: &mut egui::Ui) {
        let act = self.outliner_cache.draw(
            ui,
            &mut self.scene,
            &mut self.outliner_filter,
            &self.selected_nodes,
            self.active_node,
        );
        if let Some((id, multi)) = act.select {
            self.select_single_node(Some(id), multi);
        }
        if act.visibility_changed {
            if let Ok(mut r) = self.renderer.lock() {
                r.invalidate(true);
            }
        }
        if let Some(fid) = act.frame_node {
            if let Some(n) = self.scene.nodes.get(fid) {
                self.camera.frame_aabb(&n.aabb_world);
                if let Ok(mut r) = self.renderer.lock() { r.invalidate(false); }
            }
        }
    }

    fn draw_inspector_panel(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().show(ui, |ui| {
            let Some(idx) = self.active_node else {
                ui.colored_label(TEXT_DIM, "Selecione um objeto na Viewport ou Outliner.");
                return;
            };
            if idx >= self.scene.nodes.len() {
                return;
            }
            let mut clear = false;
            ui.horizontal_wrapped(|ui| {
                ui.heading(&self.scene.nodes[idx].name);
                clear = ui.add_enabled(self.gizmo_drag.is_none(), egui::Button::new("Limpar seleção  ·  Esc"))
                    .on_hover_text("Também é possível clicar no fundo vazio da viewport").clicked();
            });
            if clear {
                self.select_single_node(None, false);
                return;
            }

            widgets::section_header(ui, "Transformação");
            let mut tr = self.scene.nodes[idx].translation;
            let mut changed = widgets::vec3_scrub_row(ui, "Posição", &mut tr, 0.02, 0.0);
            if changed {
                self.scene.nodes[idx].translation = tr;
            }

            let (rx, ry, rz) = self.scene.nodes[idx].rotation.to_euler(glam::EulerRot::XYZ);
            let mut rot_deg = Vec3::new(rx.to_degrees(), ry.to_degrees(), rz.to_degrees());
            if widgets::vec3_scrub_row(ui, "Rotação", &mut rot_deg, 1.0, 0.0) {
                self.scene.nodes[idx].rotation = Quat::from_euler(
                    glam::EulerRot::XYZ,
                    rot_deg.x.to_radians(),
                    rot_deg.y.to_radians(),
                    rot_deg.z.to_radians(),
                );
                changed = true;
            }

            let mut sc = self.scene.nodes[idx].scale;
            if widgets::vec3_scrub_row(ui, "Escala", &mut sc, 0.02, 1.0) {
                self.scene.nodes[idx].scale = sc;
                changed = true;
            }

            if changed {
                self.scene.update_world_transforms();
                if let Ok(mut r) = self.renderer.lock() {
                    r.notify_static_node_modified(idx);
                }
            }

            if let Some(diag) = &self.last_diag {
                widgets::section_header(ui, "Malha & Medidas");
                ui.label(format!("Dimensões: {:.3} × {:.3} × {:.3} m", diag.dimensions_m[0], diag.dimensions_m[1], diag.dimensions_m[2]));
                ui.label(format!("Vértices: {} | Triângulos: {} | Arestas: {}", diag.vertices, diag.triangles, diag.edges));
                ui.horizontal_wrapped(|ui| {
                    for (title, n) in [("Não manifold",diag.non_manifold_edges), ("Abertas",diag.boundary_edges), ("Degeneradas",diag.degenerate_tris)] {
                        ui.colored_label(if n==0 { TEXT_DIM } else { ACCENT_ORANGE },format!("{title}  {n}"));
                    }
                });
            }

            let mat_idx_opt = self.scene.nodes[idx]
                .primitives
                .first()
                .and_then(|&pi| self.scene.meshes.get(pi))
                .and_then(|m| m.material_idx);
            if let Some(m_idx) = mat_idx_opt {
                widgets::section_header(ui, "Material");
                self.material_preview.draw(ui, &self.scene, m_idx);
                if let Some(mat) = self.scene.materials.get_mut(m_idx) {
                    ui.add_space(4.);
                    let mut m_changed = false;
                    ui.horizontal(|ui| {
                        ui.label("Cor base");
                        m_changed |= ui.color_edit_button_rgba_unmultiplied(&mut mat.base_color).changed();
                    });
                    m_changed |= widgets::parameter(ui, "Metálico", &mut mat.metallic, 0.0..=1.0);
                    m_changed |= widgets::parameter(ui, "Rugosidade", &mut mat.roughness, 0.04..=1.0);
                    m_changed |= widgets::parameter(ui, "Normal", &mut mat.normal_scale, 0.0..=2.5);
                    m_changed |= widgets::parameter(ui, "Oclusão", &mut mat.ao_strength, 0.0..=1.0);
                    ui.horizontal(|ui| {
                        ui.label("Emissivo");
                        m_changed |= ui.color_edit_button_rgb(&mut mat.emissive).changed();
                    });
                    if m_changed {
                        self.scene.material_version += 1;
                        if let Ok(mut r) = self.renderer.lock() { r.invalidate(false); }
                    }
                }
            }
        });
    }

    fn draw_modeling_forma_panel(&mut self, ui: &mut egui::Ui) {
        widgets::section_header(ui, "Seleção");
        ui.horizontal_wrapped(|ui| {
            for (lbl, mode) in [("Objeto", EditMode::Object), ("Vértice", EditMode::Vertex), ("Aresta", EditMode::Edge), ("Face", EditMode::Face)] {
                ui.selectable_value(&mut self.selection.mode, mode, lbl);
            }
            ui.checkbox(&mut self.snap_enabled, "Snap");
            if self.snap_enabled {
                ui.add(egui::DragValue::new(&mut self.snap_step).speed(0.01).range(0.01..=10.0).suffix("m"));
            }
        });

        widgets::section_header(ui, "Operações de malha");
        let w=(ui.available_width()-130.).clamp(85.,160.);
        ui.horizontal(|ui|{
            if ui.add_sized([w,26.],egui::Button::new("Extrudar")).clicked(){self.run_edit_op(EditOp::Extrude{distance:self.extrude_dist},"Extrude");}
            ui.add(egui::DragValue::new(&mut self.extrude_dist).speed(0.01).suffix(" m"));
        });
        ui.horizontal(|ui|{
            if ui.add_sized([w,26.],egui::Button::new("Inset")).clicked(){self.run_edit_op(EditOp::Inset{amount:self.inset_amt,depth:0.},"Inset");}
            ui.add(egui::DragValue::new(&mut self.inset_amt).speed(0.01).range(0.02..=0.9));
        });
        ui.horizontal(|ui|{
            if ui.add_sized([w,26.],egui::Button::new("Chanfro")).clicked(){self.run_edit_op(EditOp::Bevel{amount:self.bevel_amt},"Bevel");}
            ui.add(egui::DragValue::new(&mut self.bevel_amt).speed(0.01).range(0.02..=0.45));
        });
        ui.horizontal_wrapped(|ui|{
            if ui.button("Mirror X").clicked() { self.run_edit_op(EditOp::Mirror { axis: 0 }, "Mirror X"); }
            if ui.button("Subdivide").clicked() { self.run_edit_op(EditOp::Subdivide, "Subdivide"); }
            if ui.button("Smooth").clicked() { self.run_edit_op(EditOp::SmoothNormals, "Smooth"); }
            if ui.button("Flat").clicked() { self.run_edit_op(EditOp::FlatNormals, "Flat"); }
            if ui.button(egui::RichText::new("Excluir faces").color(ACCENT_RED)).clicked() { self.run_edit_op(EditOp::DeleteSelected, "DeleteFaces"); }
        });

        widgets::section_header(ui, "Editor Forma");
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut self.forma_strict, "Strict");
            if ui.button("Compilar e atualizar").clicked() {
                let code = self.forma_code.clone();
                let res = self.compile_forma_live(&code, self.forma_strict);
                self.forma_output = res.unwrap_or_else(|e| e);
            }
        });
        ui.columns(2, |cols| {
            egui::ScrollArea::vertical().id_salt("forma_code_scroll").show(&mut cols[0], |ui| {
                ui.add(
                    egui::TextEdit::multiline(&mut self.forma_code)
                        .code_editor()
                        .desired_rows(12)
                        .desired_width(f32::INFINITY),
                );
            });
            egui::ScrollArea::vertical().id_salt("forma_out_scroll").show(&mut cols[1], |ui| {
                ui.monospace(&self.forma_output);
            });
        });
    }

    fn draw_uv_reference_panel(&mut self, ui: &mut egui::Ui) {
        ui.columns(2, |cols| {
            cols[0].horizontal_wrapped(|ui| {
                if ui.button("Unwrap Box").clicked() {
                    self.history.push(&self.scene, "UV Unwrap Box", false);
                    if let Some(m) = self.active_mesh_mut() { unwrap_box(m); }
                    self.request_active_mesh_analysis();
                    if let Ok(mut r) = self.renderer.lock() { r.invalidate(false); }
                }
                if ui.button("Pack Ilhas").clicked() {
                    self.history.push(&self.scene, "UV Pack", false);
                    if let Some(m) = self.active_mesh_mut() { pack_uvs(m, 0.012); }
                    self.request_active_mesh_analysis();
                    if let Ok(mut r) = self.renderer.lock() { r.invalidate(false); }
                }
                if ui.button("Exportar Guias UV...").clicked() {
                    if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                        if let Some(m) = self.active_mesh() {
                            match export_uv_guides(m, 1024, &dir) {
                                Ok((a, b)) => self.log(format!("Guias UV exportados: {a}, {b}")),
                                Err(e) => self.log(format!("Erro UV export: {e}")),
                            }
                        }
                    }
                }
            });
            if let Some(ana) = &self.uv_analysis {
                let ov_col = if ana.overlap_pairs == 0 { ACCENT_GREEN } else { ACCENT_RED };
                cols[0].colored_label(
                    ov_col,
                    format!(
                        "Ilhas: {} | Sobreposições: {} | Cobertura: {:.1}% | Texel(1k): {:.0} px/m | Distorção: {:.2}",
                        ana.islands, ana.overlap_pairs, ana.coverage, ana.texel_density_1024, ana.avg_distortion
                    ),
                );
            }

            let uv_rect = cols[0].available_rect_before_wrap();
            let size = uv_rect.width().min(uv_rect.height()).max(120.0);
            let canvas_rect = Rect::from_min_size(uv_rect.min, vec2(size, size));
            cols[0].allocate_rect(canvas_rect, Sense::hover());
            let p = cols[0].painter().with_clip_rect(canvas_rect.intersect(cols[0].clip_rect()));
            p.rect_filled(canvas_rect, 4.0, theme::BG_INPUT);
            let cell = size / 16.;
            for y in 0..16 {
                for x in 0..16 {
                    let pt = canvas_rect.min + vec2(x as f32, y as f32)*cell;
                    p.rect_filled(Rect::from_min_size(pt,vec2(cell,cell)),0.,
                        if (x+y)%2 == 0 { theme::BG_PANEL } else { BG_SURFACE });
                }
            }
            for i in 1..4 {
                let offset = size * i as f32 * 0.25;
                p.vline(canvas_rect.left()+offset,canvas_rect.y_range(),Stroke::new(1_f32,theme::BORDER_STRONG));
                p.hline(canvas_rect.x_range(),canvas_rect.top()+offset,Stroke::new(1_f32,theme::BORDER_STRONG));
            }
            p.rect_stroke(canvas_rect, 4.0, Stroke::new(1.0_f32, BORDER_SUBTLE), egui::StrokeKind::Inside);

            if let Some(wire)=&self.uv_wire {
                p.image(wire.id(),canvas_rect,Rect::from_min_max(Pos2::ZERO,egui::pos2(1.,1.)),Color32::WHITE);
            } else if let Some(mesh) = self.active_mesh().filter(|m|m.indices.len()<=12000) {
                let overlap_tris: std::collections::HashSet<usize> = self
                    .uv_overlaps
                    .iter()
                    .flat_map(|o| [o.tri_a, o.tri_b])
                    .collect();
                let to_px = |uv: [f32; 2]| {
                    Pos2::new(
                        canvas_rect.min.x + uv[0].clamp(0.0, 1.0) * size,
                        canvas_rect.min.y + uv[1].clamp(0.0, 1.0) * size,
                    )
                };
                for (t_idx, tri) in mesh.indices.chunks_exact(3).enumerate() {
                    let a = to_px(mesh.vertices[tri[0] as usize].uv);
                    let b = to_px(mesh.vertices[tri[1] as usize].uv);
                    let c = to_px(mesh.vertices[tri[2] as usize].uv);
                    let col = if overlap_tris.contains(&t_idx) {
                        Color32::from_rgba_unmultiplied(239, 68, 68, 190)
                    } else {
                        Color32::from_rgba_unmultiplied(94, 202, 252, 165)
                    };
                    let st = Stroke::new(1.0_f32, col);
                    p.line_segment([a, b], st);
                    p.line_segment([b, c], st);
                    p.line_segment([c, a], st);
                }
            }

            if let Some(m) = self.active_mesh() {
                if self.uv_analysis.as_ref().is_some_and(|uv|uv.coverage<=0.0) {
                    cols[0].colored_label(ACCENT_ORANGE, "UVs sem área. Use Unwrap Box para abrir a malha.");
                } else if m.indices.len() > 12000 && self.uv_wire.is_none() {
                    cols[0].colored_label(TEXT_DIM, "Preparando mapa UV…");
                } else {
                    cols[0].colored_label(TEXT_DIM,format!("{} triângulos", m.indices.len()/3));
                }
            }
            cols[1].horizontal(|ui| {
                if ui.button("+ Importar Referência...").clicked() {
                    if let Some(f) = rfd::FileDialog::new().add_filter("Imagem", &["png", "jpg", "jpeg", "webp"]).pick_file() {
                        let name = f.file_name().and_then(|s| s.to_str()).unwrap_or("Ref").to_string();
                        self.references.push(ReferenceImage {
                            name,
                            path: f.to_string_lossy().to_string(),
                            view_binding: "Iso".to_string(),
                            offset: [0.0, 0.0],
                            scale: 1.0,
                            rotation_deg: 0.0,
                            opacity: 0.5,
                            visible: true,
                            mode: ReferenceMode::Overlay,
                        });
                        self.active_ref_idx = Some(self.references.len() - 1);
                    }
                }
            });
            egui::ScrollArea::vertical().id_salt("ref_mgr_scroll").show(&mut cols[1], |ui| {
                for i in 0..self.references.len() {
                    let is_act = self.active_ref_idx == Some(i);
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut self.references[i].visible, "");
                        if ui.selectable_label(is_act, &self.references[i].name).clicked() {
                            self.active_ref_idx = Some(i);
                        }
                    });
                }
                if let Some(ai) = self.active_ref_idx {
                    let preview_path = if let Some(rf) = self.references.get_mut(ai) {
                        ui.separator();
                        ui.horizontal(|ui| {
                            ui.selectable_value(&mut rf.mode, ReferenceMode::Overlay, "Sobreposição");
                            ui.selectable_value(&mut rf.mode, ReferenceMode::SideBySide, "Lado a Lado");
                            ui.selectable_value(&mut rf.mode, ReferenceMode::Silhouette, "Silhueta");
                        });
                        ui.add(egui::Slider::new(&mut rf.opacity, 0.05..=1.0).text("Opacidade"));
                        ui.add(egui::Slider::new(&mut rf.scale, 0.2..=2.5).text("Escala"));
                        ui.horizontal(|ui| {
                            ui.label("Offset");
                            ui.add(egui::DragValue::new(&mut rf.offset[0]).speed(0.02).prefix("X "));
                            ui.add(egui::DragValue::new(&mut rf.offset[1]).speed(0.02).prefix("Y "));
                        });
                        Some(rf.path.clone())
                    } else {
                        None
                    };
                    if let Some(p) = preview_path {
                        if let Some(tex) = self.image_cache.get_ref(&p) {
                            let sz = tex.size_vec2();
                            let w = 180.0;
                            let h = (w * sz.y / sz.x.max(1.0)).min(150.0);
                            ui.image((tex.id(), vec2(w, h)));
                        }
                    }
                }
            });
        });
    }

    fn draw_animation_panel(&mut self, ui: &mut egui::Ui) {
        let ev = self.timeline.draw(
            ui,
            &mut self.scene,
            &mut self.active_clip,
            self.active_node,
            &mut self.anim_playing,
            &mut self.anim_loop,
            &mut self.anim_speed,
            &mut self.anim_time,
            &self.video_export_status,
        );
        if ev.modified_pose {
            if let Ok(mut r) = self.renderer.lock() {
                r.invalidate(true);
            }
        }
        if let Some(m) = ev.log_msg {
            self.log(m);
        }
        if ev.request_export_mp4 {
            if let Some(p) = rfd::FileDialog::new().add_filter("MP4", &["mp4"]).save_file() {
                self.export_animation_sequence_or_video(&p.to_string_lossy(), true);
            }
        }
        if ev.request_export_png_seq {
            if let Some(d) = rfd::FileDialog::new().pick_folder() {
                self.export_animation_sequence_or_video(&d.to_string_lossy(), false);
            }
        }
    }

    fn draw_render_diagnostics_panel(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().show(ui, |ui| {
            widgets::section_header(ui, "Perfil Gráfico (Alvo: Intel UHD Graphics 730)");
            ui.horizontal_wrapped(|ui| {
                for preset in [
                    GraphicsPreset::IntelUhd730,
                    GraphicsPreset::Economico,
                    GraphicsPreset::Equilibrado,
                    GraphicsPreset::Alto,
                    GraphicsPreset::Ultra,
                ] {
                    if ui.selectable_label(self.settings.preset == preset, preset.label()).clicked() {
                        self.settings = preset.settings();
                        if let Ok(mut r) = self.renderer.lock() { r.invalidate(true); }
                    }
                }
            });

            widgets::section_header(ui, "Qualidade da viewport");
            if ui.checkbox(&mut self.render_params.studio_backdrop, "Fundo de estúdio e sombra de contato").changed() {
                if let Ok(mut r) = self.renderer.lock() { r.invalidate(false); }
            }
            let mut changed = false;
            changed |= ui.add(egui::Slider::new(&mut self.settings.render_scale, 0.5..=1.0).text("Resolução Base")).changed();
            changed |= ui.add(egui::Slider::new(&mut self.settings.adaptive_orbit_scale, 0.5..=1.0).text("Limite de resolução ao girar")).changed();
            changed |= ui.checkbox(&mut self.settings.fxaa_enabled, "FXAA Leve").changed();
            changed |= ui.checkbox(&mut self.settings.fast_nav_shading, "Simplificar iluminação ao girar")
                .on_hover_text("Modo opcional para cenas pesadas. Reduz o relevo e altera a luz durante o movimento.").changed();
            changed |= ui.checkbox(&mut self.settings.use_instancing, "Hardware Instancing").changed();
            changed |= ui.checkbox(&mut self.settings.batch_static_meshes, "Batching Estático").changed();
            changed |= ui.checkbox(&mut self.settings.frustum_culling, "Frustum Culling").changed();
            changed |= ui.checkbox(&mut self.settings.render_on_demand, "Render sob Demanda").changed();

            widgets::section_header(ui, "Iluminação");
            changed |= widgets::parameter(ui, "Exposição", &mut self.render_params.exposure, 0.3..=2.5);
            changed |= widgets::parameter(ui, "Luz Principal", &mut self.render_params.key_intensity, 0.0..=5.0);
            changed |= widgets::parameter(ui, "HDRI Estúdio", &mut self.render_params.studio_hdri_intensity, 0.0..=2.0);
            ui.horizontal(|ui| {
                ui.label("LOD:");
                for (l, b) in [("Auto", LodBias::Auto), ("LOD0", LodBias::Lod0), ("LOD1", LodBias::Lod1), ("LOD2", LodBias::Lod2)] {
                    changed |= ui.selectable_value(&mut self.settings.lod_bias, b, l).changed();
                }
            });
            if changed {
                self.settings.preset = GraphicsPreset::Personalizado;
                if let Ok(mut r) = self.renderer.lock() { r.invalidate(true); }
            }

            widgets::section_header(ui, "Telemetria Real por Quadro");
            let (d, hist) = self
                .renderer
                .lock()
                .map(|r| (r.diagnostics.clone(), r.frame_history()))
                .unwrap_or_default();
            widgets::perf_graph(ui, &hist, 78.0);
            ui.label(format!("GPU: {} ({}) | Timestamps: {}", d.adapter_name, d.backend, if d.gpu_timestamps_supported { "Ativos" } else { "Indisponíveis" }));
            ui.label(format!("FPS Média: {:.1} | 1% Low: {:.1} | P50/P95/P99: {:.2}/{:.2}/{:.2} ms", d.fps, d.fps_1pct_low, d.p50_ms, d.p95_ms, d.p99_ms));
            ui.label(format!("egui: {:.2} ms | CPU Submit: {:.2} ms | Input: {:.2} ms", d.egui_ms, d.cpu_submit_ms, d.input_latency_ms));
            ui.label(format!(
                "GPU Real: Total {:.2} ms (Shadow {:.2} · Main {:.2} · VFX {:.2} · Bloom {:.2} · Post {:.2} · FXAA {:.2})",
                d.gpu_total_ms, d.gpu_shadow_ms, d.gpu_main_ms, d.gpu_vfx_ms, d.gpu_bloom_ms, d.gpu_post_ms, d.gpu_fxaa_ms
            ));
            ui.label(format!(
                "VFX: {} ativos · {} partículas · {} draws · Compute {}",
                d.vfx_active_effects,
                d.vfx_live_particles,
                d.vfx_draw_calls,
                if d.vfx_gpu_compute_active { "GPU WGSL" } else { "CPU Sim" }
            ));
            ui.label(format!("Alocações/quadro: {} ({:.1} KB) | Uploads CPU→GPU: {} ({:.1} KB)", d.allocs_per_frame, d.alloc_bytes_per_frame as f32 / 1024.0, d.cpu_to_gpu_uploads_frame, d.cpu_to_gpu_bytes_frame as f32 / 1024.0));
            ui.label(format!("RAM: {:.1} MB (Privada {:.1} MB · Shared {:.1} MB) | VRAM: {:.1} MB", d.ram_mb, d.private_ram_mb, d.shared_mem_mb, d.vram_estimated_mb));
            ui.label(format!("Draws: {} (Batch {} · Inst {} · Ind {} · Raw {}) | Culled: {}", d.draw_calls, d.batched_draws, d.instanced_draws, d.individual_draws, d.unbatched_primitives, d.culled_objects));
            ui.label(format!("Seleção: {:.2} ms | Troca de projeto: {:.1} ms | Cache LRU Imagens: {:.1}/{:.0} MB ({} itens)", d.selection_ms, d.project_switch_ms, self.image_cache.stats().bytes_used as f32 / (1024.0 * 1024.0), self.image_cache.stats().budget_bytes as f32 / (1024.0 * 1024.0), self.image_cache.stats().entries));
        });
    }

    fn draw_ia_bridge_panel(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            if let Some(b) = &self.bridge {
                ui.colored_label(ACCENT_GREEN, format!("●  MCP conectado   ·   {}", b.bound_addr));
            } else {
                ui.colored_label(ACCENT_RED, "● Porta 8787 ocupada — bridge desativada");
            }
            if ui.button("Desfazer transação").clicked() {
                if let Some(lbl) = self.history.rollback_tx(&mut self.scene) {
                    self.log(format!("Rollback IA: {lbl}"));
                    self.outliner_cache.mark_dirty();
                    self.request_active_mesh_analysis();
                    if let Ok(mut r) = self.renderer.lock() { r.invalidate(true); }
                }
            }
        });
        ui.separator();
        ui.columns(2, |cols| {
            widgets::section_header(&mut cols[0], "Atividade da IA");
            egui::ScrollArea::vertical().id_salt("ai_ops_scroll").show(&mut cols[0], |ui| {
                for item in self.ai_logs.iter().rev() {
                    let col = if item.ok { ACCENT_CYAN } else { ACCENT_RED };
                    ui.horizontal_wrapped(|ui| {
                        ui.colored_label(TEXT_DIM,egui::RichText::new(&item.time).monospace());
                        ui.colored_label(col,egui::RichText::new(&item.action).strong());
                        ui.add(egui::Label::new(&item.detail).truncate()).on_hover_text(&item.detail);
                    });
                }
            });
            widgets::section_header(&mut cols[1], "Console do Studio");
            egui::ScrollArea::vertical().id_salt("engine_log_scroll").show(&mut cols[1], |ui| {
                for l in self.console_logs.iter().rev() {
                    ui.monospace(l);
                }
            });
        });
    }
}

// Keep viewport and Outliner selection semantics identical. A modifier toggles
// membership. When the active object is removed, reactivate the previous one.
fn update_node_selection(nodes: &mut Vec<usize>, hit: Option<usize>, toggle: bool) -> Option<usize> {
    if !toggle { nodes.clear(); }
    if let Some(id) = hit {
        if let Some(pos) = nodes.iter().position(|&n| n == id) {
            nodes.remove(pos);
        } else {
            nodes.push(id);
        }
    }
    nodes.last().copied()
}

#[test]
fn history_shortcut_is_consumed_once_and_ignores_repeats() {
    use egui::{Event, InputState, Key, Modifiers};
    for (key, ctrl, shift, repeat, expected) in [
        (Key::Z, true, false, false, Some(false)),
        (Key::Y, true, false, false, Some(true)),
        (Key::Z, true, true, false, Some(true)),
        (Key::Z, true, false, true, None),
        (Key::Z, false, false, false, None),
    ] {
        let mut input = InputState::default();
        input.events.push(Event::Key {
            key, physical_key: Some(key), pressed: true, repeat,
            modifiers: Modifiers { ctrl, shift, ..Default::default() },
        });
        assert_eq!(take_history_shortcut(&mut input), expected);
        assert_eq!(take_history_shortcut(&mut input), None);
        assert_eq!(input.events.is_empty(), ctrl);
    }
}

#[test]
fn clear_and_toggle_selection() {
    let mut nodes = vec![3];
    assert_eq!(update_node_selection(&mut nodes, Some(6), true), Some(6));
    assert_eq!(update_node_selection(&mut nodes, Some(6), true), Some(3));
    assert_eq!(update_node_selection(&mut nodes, Some(3), true), None);
    assert!(nodes.is_empty());
    assert_eq!(update_node_selection(&mut nodes, Some(4), false), Some(4));
    assert_eq!(update_node_selection(&mut nodes, None, true), Some(4));
    assert_eq!(update_node_selection(&mut nodes, None, false), None);
    assert!(nodes.is_empty());
}

fn fit_aspect_rect(container: Rect, img_size: egui::Vec2) -> Rect {
    let asp = (img_size.x / img_size.y.max(1.0)).max(0.01);
    let c_asp = (container.width() / container.height().max(1.0)).max(0.01);
    let sz = if asp > c_asp {
        vec2(container.width(), container.width() / asp)
    } else {
        vec2(container.height() * asp, container.height())
    };
    Rect::from_center_size(container.center(), sz)
}

fn build_workspace_dock(ws: WorkspacePreset) -> DockState<StudioTab> {
    match ws {
        WorkspacePreset::Modelagem => {
            let mut dock = DockState::new(vec![StudioTab::Viewport]);
            let surface = dock.main_surface_mut();
            let [center, _left] = surface.split_left(NodeIndex::root(), 0.20, vec![StudioTab::AssetBrowser, StudioTab::Outliner]);
            let [center, _right] = surface.split_right(center, 0.74, vec![StudioTab::Inspector, StudioTab::Modelagem]);
            let [_center, _bot] = surface.split_below(center, 0.74, vec![StudioTab::Animacao, StudioTab::RenderDiagnostico, StudioTab::IaBridge]);
            dock
        }
        WorkspacePreset::Materiais => {
            let mut dock = DockState::new(vec![StudioTab::Viewport]);
            let surface = dock.main_surface_mut();
            let [center, _left] = surface.split_left(NodeIndex::root(), 0.21, vec![StudioTab::AssetBrowser, StudioTab::Outliner]);
            let [_center, _right] = surface.split_right(center, 0.70, vec![StudioTab::Inspector, StudioTab::RenderDiagnostico]);
            dock
        }
        WorkspacePreset::UvEditing => {
            let mut dock = DockState::new(vec![StudioTab::UvReferencia]);
            let surface = dock.main_surface_mut();
            let [left, _right] = surface.split_right(NodeIndex::root(), 0.50, vec![StudioTab::Viewport]);
            let [_uv, _out] = surface.split_left(left, 0.25, vec![StudioTab::Outliner, StudioTab::Inspector]);
            dock
        }
        WorkspacePreset::Animacao => {
            let mut dock = DockState::new(vec![StudioTab::Viewport]);
            let surface = dock.main_surface_mut();
            let [center, _left] = surface.split_left(NodeIndex::root(), 0.19, vec![StudioTab::Outliner, StudioTab::AssetBrowser]);
            let [center, _right] = surface.split_right(center, 0.78, vec![StudioTab::Inspector]);
            let [_center, _bot] = surface.split_below(center, 0.65, vec![StudioTab::Animacao]);
            dock
        }
        WorkspacePreset::Renderizacao => {
            let mut dock = DockState::new(vec![StudioTab::Viewport]);
            let surface = dock.main_surface_mut();
            let [_center, _right] = surface.split_right(NodeIndex::root(), 0.72, vec![StudioTab::RenderDiagnostico, StudioTab::Inspector]);
            dock
        }
        WorkspacePreset::Ia => {
            let mut dock = DockState::new(vec![StudioTab::Viewport]);
            let surface = dock.main_surface_mut();
            let [center, _left] = surface.split_left(NodeIndex::root(), 0.21, vec![StudioTab::AssetBrowser, StudioTab::Outliner]);
            let [center, _right] = surface.split_right(center, 0.70, vec![StudioTab::Modelagem, StudioTab::UvReferencia]);
            let [_center, _bot] = surface.split_below(center, 0.72, vec![StudioTab::IaBridge]);
            dock
        }
        WorkspacePreset::Vfx => {
            let mut dock = DockState::new(vec![StudioTab::Viewport]);
            let surface = dock.main_surface_mut();
            let [center, _left] = surface.split_left(NodeIndex::root(), 0.22, vec![StudioTab::VfxLibrary]);
            let [center, _right] = surface.split_right(center, 0.73, vec![StudioTab::VfxInspector]);
            let [_center, _bot] = surface.split_below(center, 0.66, vec![StudioTab::VfxTimeline, StudioTab::VfxGraph]);
            dock
        }
    }
}

#[derive(Serialize, Deserialize)]
struct SavedLayoutsV3 {
    active: WorkspacePreset,
    layouts: HashMap<WorkspacePreset, DockState<StudioTab>>,
}

fn layouts_v3_path() -> std::path::PathBuf {
    sculta_core::project::app_data_dir().join("layouts_v3.json")
}

fn show_home_pref_path() -> std::path::PathBuf {
    sculta_core::project::app_data_dir().join("show_home.txt")
}

fn load_show_home_pref() -> bool {
    fs::read_to_string(show_home_pref_path())
        .map(|s| s.trim() != "0")
        .unwrap_or(true)
}

fn save_show_home_pref(show: bool) {
    let p = show_home_pref_path();
    if let Some(d) = p.parent() { let _ = fs::create_dir_all(d); }
    let _ = fs::write(p, if show { "1" } else { "0" });
}

fn save_layouts_v3(active: WorkspacePreset, layouts: &HashMap<WorkspacePreset, DockState<StudioTab>>) {
    let p = layouts_v3_path();
    if let Some(dir) = p.parent() { let _ = fs::create_dir_all(dir); }
    let sl = SavedLayoutsV3 { active, layouts: layouts.clone() };
    if let Ok(json) = serde_json::to_string(&sl) {
        let _ = fs::write(p, json);
    }
}

fn load_layouts_v3() -> (WorkspacePreset, HashMap<WorkspacePreset, DockState<StudioTab>>) {
    if let Ok(raw) = fs::read_to_string(layouts_v3_path()) {
        if let Ok(mut saved) = serde_json::from_str::<SavedLayoutsV3>(&raw) {
            for &ws in WorkspacePreset::all() {
                saved.layouts.entry(ws).or_insert_with(|| build_workspace_dock(ws));
            }
            return (saved.active, saved.layouts);
        }
    }
    let mut m = HashMap::new();
    for &ws in WorkspacePreset::all() {
        m.insert(ws, build_workspace_dock(ws));
    }
    (WorkspacePreset::Modelagem, m)
}

fn launch_ws_vfx_needed(ws: WorkspacePreset) -> bool {
    ws == WorkspacePreset::Modelagem
}

fn parse_vec3(v: Option<&Value>) -> Option<Vec3> {
    let arr = v?.as_array()?;
    if arr.len() < 3 { return None; }
    Some(Vec3::new(
        arr[0].as_f64()? as f32,
        arr[1].as_f64()? as f32,
        arr[2].as_f64()? as f32,
    ))
}

fn timestamp_now() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("{:02}:{:02}:{:02}", (secs / 3600) % 24, (secs / 60) % 60, secs % 60)
}

fn compact_json(v: &Value) -> String {
    let s = v.to_string();
    if s.len() > 80 { format!("{}...", &s[..80]) } else { s }
}

pub(crate) fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((input.len() + 2) / 3 * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as usize;
        let b1 = *chunk.get(1).unwrap_or(&0) as usize;
        let b2 = *chunk.get(2).unwrap_or(&0) as usize;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[(n >> 18) & 63] as char);
        out.push(TABLE[(n >> 12) & 63] as char);
        out.push(if chunk.len() > 1 { TABLE[(n >> 6) & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[n & 63] as char } else { '=' });
    }
    out
}
