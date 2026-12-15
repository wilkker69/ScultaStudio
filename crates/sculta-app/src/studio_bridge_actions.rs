use crate::app::{encode_base64, PendingReadyWaiter, ScultaApp, StudioTab, WorkspacePreset};
use crate::win32_window;
use glam::Quat;
use sculta_bridge::BridgeResponse;
use sculta_core::{
    export_glb, load_scene_from_bytes, load_scene_from_path, pack_uvs, push_recent_project,
    save_project_file, unwrap_box, AnimChannel, AnimInterp, AnimPath, AnimValues, AnimationClip,
    ProjectFile, Scene, ViewPreset,
};
use sculta_render::{GraphicsPreset, LodBias, ShadingMode, TextureChannelView};
use sculta_vfx::{
    apply_scultafx_to_system, load_scultafx, pack_sprite_sheet_png, parse_hex_color, save_scultafx,
    ScultaFxFile, VfxQualityTier,
};
use serde_json::{json, Value};
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

pub(crate) enum DispatchOutcome {
    Replied(BridgeResponse),
    Deferred,
}

pub(crate) fn studio_capabilities_list() -> Vec<String> {
    [
        "instances",
        "active_instance",
        "connect",
        "disconnect",
        "window_state",
        "open_project",
        "open",
        "ensure_running",
        "focus",
        "maximize",
        "minimize",
        "restore",
        "fullscreen",
        "workspace",
        "panels",
        "viewport",
        "lighting",
        "post_processing",
        "graphics_profile",
        "wait_ready",
        "capabilities",
        "ping",
        "identity",
        "state",
        "load",
        "import",
        "select",
        "camera",
        "capture",
        "capture_ui",
        "capture_sequence",
        "references",
        "diagnostics",
        "transform",
        "material",
        "edit_mesh",
        "timeline",
        "forma_eval",
        "sync_scene_glb",
        "export_glb_bytes",
        "tx",
        "export",
        "vfx:create",
        "vfx:list",
        "vfx:inspect",
        "vfx:update",
        "vfx:remove",
        "vfx:duplicate",
        "vfx:attach",
        "vfx:detach",
        "vfx:emitter_create",
        "vfx:emitter_update",
        "vfx:material",
        "vfx:gradient",
        "vfx:curve",
        "vfx:graph",
        "vfx:preset",
        "vfx:play",
        "vfx:pause",
        "vfx:stop",
        "vfx:seek",
        "vfx:capture",
        "vfx:diagnostics",
        "vfx:export",
    ]
    .into_iter()
    .map(str::to_string)
    .collect()
}

pub(crate) fn parse_workspace(s: &str) -> Option<WorkspacePreset> {
    match s.trim().to_lowercase().as_str() {
        "modelagem" | "modeling" => Some(WorkspacePreset::Modelagem),
        "materiais" | "materials" => Some(WorkspacePreset::Materiais),
        "uv" | "uv editing" | "uv_editing" | "uvediting" => Some(WorkspacePreset::UvEditing),
        "animacao" | "animação" | "animation" => Some(WorkspacePreset::Animacao),
        "renderizacao" | "renderização" | "render" | "rendering" => Some(WorkspacePreset::Renderizacao),
        "ia" | "ai" => Some(WorkspacePreset::Ia),
        "vfx" => Some(WorkspacePreset::Vfx),
        _ => None,
    }
}

fn parse_tab(s: &str) -> Option<StudioTab> {
    match s.trim().to_lowercase().as_str() {
        "viewport" | "viewport 3d" => Some(StudioTab::Viewport),
        "assets" | "asset_browser" => Some(StudioTab::AssetBrowser),
        "outliner" => Some(StudioTab::Outliner),
        "inspector" => Some(StudioTab::Inspector),
        "modelagem" | "forma" => Some(StudioTab::Modelagem),
        "uv" | "referencias" | "uv_referencia" => Some(StudioTab::UvReferencia),
        "animacao" | "timeline" => Some(StudioTab::Animacao),
        "render" | "diagnostico" | "render_diagnostico" => Some(StudioTab::RenderDiagnostico),
        "ia" | "console" | "ia_bridge" => Some(StudioTab::IaBridge),
        "vfx_library" | "biblioteca vfx" => Some(StudioTab::VfxLibrary),
        "vfx_inspector" | "propriedades vfx" => Some(StudioTab::VfxInspector),
        "vfx_timeline" => Some(StudioTab::VfxTimeline),
        "vfx_graph" | "grafo" => Some(StudioTab::VfxGraph),
        _ => None,
    }
}

fn parse_shading(s: &str) -> Option<ShadingMode> {
    match s.trim().to_lowercase().as_str() {
        "solid" => Some(ShadingMode::Solid),
        "material" | "material_preview" | "materialpreview" => Some(ShadingMode::MaterialPreview),
        "rendered" => Some(ShadingMode::Rendered),
        "wireframe" | "wire" => Some(ShadingMode::Wireframe),
        "xray" | "x-ray" | "x_ray" => Some(ShadingMode::XRay),
        "clay" => Some(ShadingMode::Clay),
        "matcap" => Some(ShadingMode::MatCap),
        "uv" | "uv_checker" | "uvchecker" => Some(ShadingMode::UvChecker),
        "normals" | "normais" => Some(ShadingMode::Normals),
        "face_orientation" | "faceorientation" | "faces" => Some(ShadingMode::FaceOrientation),
        "texture_maps" | "texturemaps" | "maps" => Some(ShadingMode::TextureMaps),
        _ => None,
    }
}

fn parse_graphics_preset(s: &str) -> Option<GraphicsPreset> {
    match s.trim().to_lowercase().as_str() {
        "inteluhd730" | "intel_uhd_730" | "auto" => Some(GraphicsPreset::IntelUhd730),
        "economico" | "econômico" | "economic" | "low" => Some(GraphicsPreset::Economico),
        "equilibrado" | "balanced" | "medium" => Some(GraphicsPreset::Equilibrado),
        "alto" | "high" => Some(GraphicsPreset::Alto),
        "ultra" => Some(GraphicsPreset::Ultra),
        "personalizado" | "custom" => Some(GraphicsPreset::Personalizado),
        _ => None,
    }
}

fn save_recovery_backup(app: &ScultaApp) -> Option<String> {
    let rec_dir = sculta_core::project::app_data_dir().join("recovery");
    let _ = fs::create_dir_all(&rec_dir);
    let ts = sculta_bridge::now_ms();
    let base_name = format!("{}_{ts}", app.instance_id);
    if app.dirty_scene {
        let proj_path = rec_dir.join(format!("{base_name}.scultaproj"));
        let proj = ProjectFile {
            version: 1,
            name: app.scene.name.clone(),
            model_path: app.scene.source_path.clone().unwrap_or_default(),
            camera: app.camera.clone(),
            references: app.references.clone(),
            forma_code: app.forma_code.clone(),
            active_clip: app.active_clip,
            timeline_time: app.anim_time,
            workspace: app.workspace.label().to_string(),
        };
        let _ = save_project_file(&proj_path, &proj);
        if !app.scene.nodes.is_empty() {
            let glb_path = rec_dir.join(format!("{base_name}.glb"));
            let _ = export_glb(&app.scene, &glb_path);
        }
    }
    if app.dirty_vfx {
        let vfx_path = rec_dir.join(format!("{base_name}.scultafx"));
        let fx = ScultaFxFile::from_system(
            app.scene.name.clone(),
            app.scene.source_path.clone(),
            &app.vfx,
        );
        let _ = save_scultafx(&vfx_path, &fx);
        return Some(vfx_path.to_string_lossy().to_string());
    }
    Some(rec_dir.join(format!("{base_name}.scultaproj")).to_string_lossy().to_string())
}

pub(crate) fn build_project_ready_payload(app: &ScultaApp, base: Value) -> Value {
    let win_state = app.current_window_state();
    let diag = app.renderer.lock().map(|r| r.diagnostics.clone()).unwrap_or_default();
    let total_tris: usize = app.scene.meshes.iter().map(|m| m.tri_count()).sum();
    let obj_cnt = app.scene.nodes.iter().filter(|n| !n.primitives.is_empty()).count();
    let mut obj = match base {
        Value::Object(m) => m,
        _ => serde_json::Map::new(),
    };
    obj.insert("ok".into(), Value::Bool(true));
    obj.insert("ready".into(), Value::Bool(!app.loading_active && app.rendered_frame_count > 0));
    obj.insert("instance_id".into(), json!(app.instance_id));
    obj.insert("pid".into(), json!(std::process::id()));
    obj.insert("hwnd".into(), json!(app.own_hwnd.max(0) as u64));
    obj.insert("port".into(), json!(app.bridge_port()));
    obj.insert("project_name".into(), json!(app.scene.name));
    obj.insert("project_path".into(), json!(app.scene.source_path));
    obj.insert("vfx_path".into(), json!(app.loaded_vfx_path));
    obj.insert("workspace".into(), json!(app.workspace.label()));
    obj.insert("show_home".into(), json!(app.show_home));
    obj.insert("show_grid".into(), json!(app.render_params.show_grid));
    obj.insert("show_gizmos".into(), json!(app.show_gizmos));
    obj.insert("playing".into(), json!(app.anim_playing || app.vfx.playing));
    obj.insert("objects".into(), json!(obj_cnt));
    obj.insert("triangles".into(), json!(total_tris));
    obj.insert("materials".into(), json!(app.scene.materials.len()));
    obj.insert("textures".into(), json!(app.scene.textures.len()));
    obj.insert("animations".into(), json!(app.scene.animations.len()));
    obj.insert("vfx_effects".into(), json!(app.vfx.effects.len()));
    obj.insert("live_particles".into(), json!(diag.vfx_live_particles.max(app.vfx.live_particles_total)));
    obj.insert("rendered_frame_count".into(), json!(app.rendered_frame_count));
    obj.insert("window_state".into(), json!(win_state));
    Value::Object(obj)
}

pub(crate) fn dispatch_extended_studio_action(
    app: &mut ScultaApp,
    action: &str,
    payload: &Value,
    ctx: &egui::Context,
    reply_slot: &mut Option<crossbeam_channel::Sender<BridgeResponse>>,
) -> Option<DispatchOutcome> {
    match action {
        "capabilities" => Some(DispatchOutcome::Replied(BridgeResponse::ok(json!({
            "ok": true,
            "studio": "ScultaStudio",
            "version": "0.4.0",
            "api_version": 2,
            "instance_id": app.instance_id,
            "pid": std::process::id(),
            "hwnd": app.own_hwnd.max(0) as u64,
            "port": app.bridge_port(),
            "capabilities": studio_capabilities_list(),
            "vfx_export_formats": ["scultafx", "json", "glb", "png_sequence", "sprite_sheet", "flipbook", "mp4"],
            "scene_export_formats": ["glb", "obj"],
            "workspaces": WorkspacePreset::all().iter().map(|w| w.label()).collect::<Vec<_>>(),
        })))),

        "window_state" => {
            app.refresh_hwnd();
            if let Some(vis) = payload.get("visible").and_then(|v| v.as_bool()) {
                if vis {
                    win32_window::show_window_normal(app.own_hwnd, app.fullscreen, !app.loading_active && app.rendered_frame_count > 0, app.rendered_frame_count);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                } else {
                    win32_window::hide_window(app.own_hwnd, app.fullscreen, !app.loading_active && app.rendered_frame_count > 0, app.rendered_frame_count);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                }
            }
            app.sync_instance_registry();
            let ws = app.current_window_state();
            Some(DispatchOutcome::Replied(BridgeResponse::ok(json!({
                "ok": true,
                "instance_id": app.instance_id,
                "pid": std::process::id(),
                "hwnd": app.own_hwnd.max(0) as u64,
                "port": app.bridge_port(),
                "window_state": ws,
            }))))
        }

        "focus" => {
            app.refresh_hwnd();
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            let (focused, ws) = win32_window::focus_window(
                app.own_hwnd,
                app.fullscreen,
                !app.loading_active && app.rendered_frame_count > 0,
                app.rendered_frame_count,
            );
            app.sync_instance_registry();
            Some(DispatchOutcome::Replied(BridgeResponse::ok(json!({
                "ok": true,
                "focused": focused,
                "activation_blocked": !focused,
                "instance_id": app.instance_id,
                "pid": std::process::id(),
                "hwnd": app.own_hwnd.max(0) as u64,
                "window_state": ws,
            }))))
        }

        "maximize" => {
            app.refresh_hwnd();
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
            let ws = win32_window::maximize_window(
                app.own_hwnd,
                app.fullscreen,
                !app.loading_active && app.rendered_frame_count > 0,
                app.rendered_frame_count,
            );
            app.sync_instance_registry();
            Some(DispatchOutcome::Replied(BridgeResponse::ok(json!({
                "ok": true,
                "maximized": ws.maximized,
                "window_state": ws,
            }))))
        }

        "minimize" => {
            app.refresh_hwnd();
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
            let ws = win32_window::minimize_window(
                app.own_hwnd,
                app.fullscreen,
                !app.loading_active && app.rendered_frame_count > 0,
                app.rendered_frame_count,
            );
            app.sync_instance_registry();
            Some(DispatchOutcome::Replied(BridgeResponse::ok(json!({
                "ok": true,
                "minimized": ws.minimized,
                "window_state": ws,
            }))))
        }

        "restore" => {
            app.refresh_hwnd();
            app.fullscreen = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(false));
            let ws = win32_window::restore_window(
                app.own_hwnd,
                app.fullscreen,
                !app.loading_active && app.rendered_frame_count > 0,
                app.rendered_frame_count,
            );
            app.sync_instance_registry();
            Some(DispatchOutcome::Replied(BridgeResponse::ok(json!({
                "ok": true,
                "window_state": ws,
            }))))
        }

        "fullscreen" => {
            app.refresh_hwnd();
            let enable = payload
                .get("enabled")
                .or_else(|| payload.get("fullscreen"))
                .and_then(|v| v.as_bool())
                .unwrap_or(!app.fullscreen);
            app.fullscreen = enable;
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(enable));
            app.sync_instance_registry();
            let ws = app.current_window_state();
            Some(DispatchOutcome::Replied(BridgeResponse::ok(json!({
                "ok": true,
                "fullscreen": app.fullscreen,
                "window_state": ws,
            }))))
        }

        "workspace" => {
            if let Some(name) = payload
                .get("workspace")
                .or_else(|| payload.get("name"))
                .and_then(|v| v.as_str())
            {
                let Some(ws) = parse_workspace(name) else {
                    return Some(DispatchOutcome::Replied(BridgeResponse::err(
                        400,
                        format!("Workspace inválido: {name}"),
                    )));
                };
                app.set_workspace(ws);
                app.show_home = false;
            }
            if payload.get("reset_layout").and_then(|v| v.as_bool()).unwrap_or(false) {
                app.reset_current_workspace_layout();
            }
            app.sync_instance_registry();
            Some(DispatchOutcome::Replied(BridgeResponse::ok(json!({
                "ok": true,
                "workspace": app.workspace.label(),
                "available_workspaces": WorkspacePreset::all().iter().map(|w| w.label()).collect::<Vec<_>>(),
            }))))
        }

        "panels" => {
            if let Some(v)=payload.get("show_commands").and_then(|v|v.as_bool()) {app.show_commands=v;}
            if let Some(pres) = payload.get("presentation_mode").and_then(|v| v.as_bool()) {
                app.presentation_mode = pres;
            }
            if let Some(sh) = payload.get("show_home").and_then(|v| v.as_bool()) {
                app.show_home = sh;
            }
            if let Some(tab_name) = payload.get("open_tab").and_then(|v| v.as_str()) {
                if let Some(tab) = parse_tab(tab_name) {
                    app.ensure_tab_open(tab);
                }
            }
            if let Some(tab_name) = payload.get("focus_tab").and_then(|v| v.as_str()) {
                if let Some(tab) = parse_tab(tab_name) {
                    app.focus_tab(tab);
                }
            }
            if let Some(tab_name) = payload.get("close_tab").and_then(|v| v.as_str()) {
                if let Some(tab) = parse_tab(tab_name) {
                    app.close_tab(tab);
                }
            }
            let open_tabs = app.open_tab_titles();
            app.sync_instance_registry();
            Some(DispatchOutcome::Replied(BridgeResponse::ok(json!({
                "ok": true,
                "workspace": app.workspace.label(),
                "presentation_mode": app.presentation_mode,
                "show_home": app.show_home,
                "show_commands": app.show_commands,
                "open_tabs": open_tabs,
            }))))
        }

        "viewport" => {
            if let Some(v) = payload.get("show_grid").and_then(|v| v.as_bool()) {
                app.render_params.show_grid = v;
            }
            if let Some(v) = payload.get("show_axes").and_then(|v| v.as_bool()) {
                app.render_params.show_axes = v;
            }
            if let Some(v) = payload.get("show_gizmos").and_then(|v| v.as_bool()) {
                app.show_gizmos = v;
            }
            if let Some(v) = payload.get("show_wire_overlay").or_else(|| payload.get("wireframe")).and_then(|v| v.as_bool()) {
                app.render_params.show_wire_overlay = v;
            }
            if let Some(v) = payload.get("transparent_bg").and_then(|v| v.as_bool()) {
                app.render_params.transparent_bg = v;
            }
            if let Some(sh) = payload.get("shading").and_then(|v| v.as_str()) {
                if let Some(m) = parse_shading(sh) {
                    app.render_params.shading = m;
                }
            }
            if let Some(ch) = payload.get("tex_channel").and_then(|v| v.as_str()) {
                app.render_params.tex_channel = match ch.to_lowercase().as_str() {
                    "albedo" => TextureChannelView::Albedo,
                    "normal" => TextureChannelView::Normal,
                    "roughness" => TextureChannelView::Roughness,
                    "metallic" => TextureChannelView::Metallic,
                    "ao" => TextureChannelView::Ao,
                    _ => TextureChannelView::All,
                };
            }
            if let Some(bg) = payload.get("bg_color") {
                if let Some(arr) = bg.as_array() {
                    if arr.len() >= 3 {
                        app.render_params.bg_color = [
                            arr[0].as_f64().unwrap_or(0.095) as f32,
                            arr[1].as_f64().unwrap_or(0.105) as f32,
                            arr[2].as_f64().unwrap_or(0.128) as f32,
                        ];
                    }
                } else if let Some(hex) = bg.as_str() {
                    if let Some(rgba) = parse_hex_color(hex) {
                        app.render_params.bg_color = [rgba[0], rgba[1], rgba[2]];
                    }
                }
            }
            if let Some(value)=payload.get("studio_backdrop").and_then(|v|v.as_bool()) {
                app.render_params.studio_backdrop=value;
            } else if payload.get("bg_color").is_some() {
                app.render_params.studio_backdrop=false;
            }
            if let Some(tool) = payload.get("transform_tool").and_then(|v| v.as_str()) {
                app.set_transform_tool_by_name(tool);
            }
            if payload.get("frame_all").and_then(|v| v.as_bool()).unwrap_or(false) {
                app.camera.frame_aabb(&app.scene.world_aabb);
            }
            if let Ok(mut r) = app.renderer.lock() {
                r.invalidate(true);
            }
            Some(DispatchOutcome::Replied(BridgeResponse::ok(json!({
                "ok": true,
                "shading": app.render_params.shading.label(),
                "tex_channel": format!("{:?}", app.render_params.tex_channel),
                "show_grid": app.render_params.show_grid,
                "show_axes": app.render_params.show_axes,
                "show_gizmos": app.show_gizmos,
                "show_wire_overlay": app.render_params.show_wire_overlay,
                "transparent_bg": app.render_params.transparent_bg,
                "studio_backdrop": app.render_params.studio_backdrop,
                "bg_color": app.render_params.bg_color,
            }))))
        }

        "lighting" => {
            if let Some(v) = payload.get("exposure").and_then(|v| v.as_f64()) {
                app.render_params.exposure = (v as f32).clamp(0.1, 5.0);
                app.vfx.post.exposure = app.render_params.exposure;
            }
            if let Some(v) = payload.get("key_azimuth_deg").and_then(|v| v.as_f64()) {
                app.render_params.key_azimuth_deg = v as f32;
            }
            if let Some(v) = payload.get("key_elevation_deg").and_then(|v| v.as_f64()) {
                app.render_params.key_elevation_deg = (v as f32).clamp(-89.0, 89.0);
            }
            if let Some(v) = payload.get("key_intensity").and_then(|v| v.as_f64()) {
                app.render_params.key_intensity = (v as f32).clamp(0.0, 12.0);
            }
            if let Some(v) = payload.get("studio_hdri_intensity").and_then(|v| v.as_f64()) {
                app.render_params.studio_hdri_intensity = (v as f32).clamp(0.0, 5.0);
            }
            if let Some(v) = payload.get("ao_strength").and_then(|v| v.as_f64()) {
                app.settings.ao_strength = (v as f32).clamp(0.0, 2.0);
            }
            if let Ok(mut r) = app.renderer.lock() {
                r.invalidate(true);
            }
            Some(DispatchOutcome::Replied(BridgeResponse::ok(json!({
                "ok": true,
                "exposure": app.render_params.exposure,
                "key_azimuth_deg": app.render_params.key_azimuth_deg,
                "key_elevation_deg": app.render_params.key_elevation_deg,
                "key_intensity": app.render_params.key_intensity,
                "studio_hdri_intensity": app.render_params.studio_hdri_intensity,
                "ao_strength": app.settings.ao_strength,
            }))))
        }

        "post_processing" => {
            let p = &mut app.vfx.post;
            if let Some(v) = payload.get("bloom_enabled").and_then(|v| v.as_bool()) { p.bloom_enabled = v; }
            if let Some(v) = payload.get("bloom_intensity").and_then(|v| v.as_f64()) { p.bloom_intensity = (v as f32).clamp(0.0, 3.0); }
            if let Some(v) = payload.get("bloom_threshold").and_then(|v| v.as_f64()) { p.bloom_threshold = (v as f32).clamp(0.1, 4.0); }
            if let Some(v) = payload.get("bloom_soft_knee").and_then(|v| v.as_f64()) { p.bloom_soft_knee = (v as f32).clamp(0.0, 1.0); }
            if let Some(v) = payload.get("bloom_half_res").and_then(|v| v.as_bool()) { p.bloom_half_res = v; }
            if let Some(v) = payload.get("exposure").and_then(|v| v.as_f64()) {
                p.exposure = (v as f32).clamp(0.2, 5.0);
                app.render_params.exposure = p.exposure;
            }
            if let Some(v) = payload.get("contrast").and_then(|v| v.as_f64()) { p.contrast = (v as f32).clamp(0.5, 2.0); }
            if let Some(v) = payload.get("saturation").and_then(|v| v.as_f64()) { p.saturation = (v as f32).clamp(0.0, 2.5); }
            if let Some(v) = payload.get("temperature").and_then(|v| v.as_f64()) { p.temperature = (v as f32).clamp(-1.0, 1.0); }
            if let Some(v) = payload.get("vignette_intensity").and_then(|v| v.as_f64()) { p.vignette_intensity = (v as f32).clamp(0.0, 1.0); }
            if let Some(v) = payload.get("chromatic_aberration").and_then(|v| v.as_f64()) { p.chromatic_aberration = (v as f32).clamp(0.0, 0.05); }
            if let Some(v) = payload.get("motion_blur_strength").and_then(|v| v.as_f64()) { p.motion_blur_strength = (v as f32).clamp(0.0, 1.0); }
            if let Some(v) = payload.get("distortion_enabled").and_then(|v| v.as_bool()) { p.distortion_enabled = v; }
            if let Some(v) = payload.get("tonemap_enabled").and_then(|v| v.as_bool()) { p.tonemap_enabled = v; }
            app.settings.bloom_enabled = p.bloom_enabled;
            app.dirty_vfx = true;
            if let Ok(mut r) = app.renderer.lock() {
                r.invalidate(false);
            }
            Some(DispatchOutcome::Replied(BridgeResponse::ok(json!({
                "ok": true,
                "post": app.vfx.post,
            }))))
        }

        "graphics_profile" => {
            if let Some(p_name) = payload.get("preset").or_else(|| payload.get("profile")).and_then(|v| v.as_str()) {
                let Some(gp) = parse_graphics_preset(p_name) else {
                    return Some(DispatchOutcome::Replied(BridgeResponse::err(
                        400,
                        format!("Perfil gráfico inválido: {p_name}"),
                    )));
                };
                app.settings = gp.settings();
                app.settings.bloom_enabled = app.vfx.post.bloom_enabled;
            }
            if let Some(v) = payload.get("fxaa_enabled").and_then(|v| v.as_bool()) {
                app.settings.fxaa_enabled = v;
                app.settings.preset = GraphicsPreset::Personalizado;
            }
            if let Some(v) = payload.get("render_scale").and_then(|v| v.as_f64()) {
                app.settings.render_scale = (v as f32).clamp(0.4, 2.0);
                app.settings.preset = GraphicsPreset::Personalizado;
            }
            if let Some(v) = payload.get("shadow_map_size").and_then(|v| v.as_u64()) {
                app.settings.shadow_map_size = v as u32;
                app.settings.preset = GraphicsPreset::Personalizado;
            }
            if let Some(v) = payload.get("lod_bias").and_then(|v| v.as_str()) {
                app.settings.lod_bias = match v.to_lowercase().as_str() {
                    "lod0" => LodBias::Lod0,
                    "lod1" => LodBias::Lod1,
                    "lod2" => LodBias::Lod2,
                    _ => LodBias::Auto,
                };
            }
            if let Some(vq) = payload.get("vfx_quality").and_then(|v| v.as_str()) {
                app.vfx.quality = match vq.to_lowercase().as_str() {
                    "economico" | "econômico" => VfxQualityTier::Economico,
                    "alto" => VfxQualityTier::Alto,
                    "ultra" => VfxQualityTier::Ultra,
                    _ => VfxQualityTier::Equilibrado,
                };
            }
            if let Ok(mut r) = app.renderer.lock() {
                r.invalidate(true);
            }
            Some(DispatchOutcome::Replied(BridgeResponse::ok(json!({
                "ok": true,
                "preset": app.settings.preset.label(),
                "settings": app.settings,
                "vfx_quality": app.vfx.quality.label(),
            }))))
        }

        "open_project" => {
            let force = payload.get("force").and_then(|v| v.as_bool()).unwrap_or(false);
            let save_before = payload.get("save_before_switch").and_then(|v| v.as_bool()).unwrap_or(false);
            let path_opt = payload.get("path").and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty());
            let vfx_opt = payload.get("vfx_path").and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty());

            let switching_scene = path_opt.is_some();
            if (app.dirty_scene || app.dirty_vfx) && switching_scene && !force {
                let backup_path = save_recovery_backup(app);
                if !save_before {
                    return Some(DispatchOutcome::Replied(BridgeResponse {
                        status: 409,
                        body: json!({
                            "ok": false,
                            "unsaved_changes": true,
                            "dirty_scene": app.dirty_scene,
                            "dirty_vfx": app.dirty_vfx,
                            "backup_path": backup_path,
                            "error": "Existem alterações não salvas no projeto atual. Passe force=true ou save_before_switch=true para prosseguir sem perder dados.",
                        }),
                    }));
                }
            }

            let mut load_ms = 0.0;
            let mut gpu_up_ms = 0.0;
            if let Some(p) = path_opt {
                let t0 = Instant::now();
                match load_scene_from_path(p, app.settings.max_texture_dim) {
                    Ok(sc) => {
                        load_ms = t0.elapsed().as_secs_f64() * 1000.0;
                        let label = Path::new(p)
                            .file_stem()
                            .and_then(|s| s.to_str())
                            .unwrap_or("Projeto")
                            .to_string();
                        app.show_home = false;
                        push_recent_project(p);
                        app.recent_projects = sculta_core::load_recent_projects();
                        gpu_up_ms = app.install_scene(sc, &label, Some(load_ms));
                        app.dirty_scene = false;
                        if vfx_opt.is_none() && !payload.get("keep_vfx").and_then(|v| v.as_bool()).unwrap_or(false) {
                            app.vfx.effects.clear();
                            app.vfx.live_particles_total = 0;
                            app.loaded_vfx_path = None;
                            app.dirty_vfx = false;
                        }
                    }
                    Err(e) => {
                        return Some(DispatchOutcome::Replied(BridgeResponse::err(
                            400,
                            format!("Erro ao carregar '{p}': {e}"),
                        )));
                    }
                }
            }

            if let Some(vp) = vfx_opt {
                match load_scultafx(Path::new(vp)) {
                    Ok(file) => {
                        apply_scultafx_to_system(file, &mut app.vfx, &app.scene);
                        app.vfx.enabled = true;
                        let prev = app.vfx.playing;
                        app.vfx.playing = true;
                        for _ in 0..10 {
                            app.vfx.step(1.0 / 30.0, &app.scene, None);
                        }
                        app.vfx.playing = payload.get("play").and_then(|v| v.as_bool()).unwrap_or(prev);
                        app.settings.bloom_enabled = app.vfx.post.bloom_enabled;
                        app.loaded_vfx_path = Some(vp.to_string());
                        app.dirty_vfx = false;
                    }
                    Err(e) => {
                        return Some(DispatchOutcome::Replied(BridgeResponse::err(
                            400,
                            format!("Erro ao carregar VFX '{vp}': {e}"),
                        )));
                    }
                }
            }

            if let Some(ws_name) = payload.get("workspace").and_then(|v| v.as_str()) {
                if let Some(ws) = parse_workspace(ws_name) {
                    app.set_workspace(ws);
                }
            } else if vfx_opt.is_some() {
                app.set_workspace(WorkspacePreset::Vfx);
            }

            if let Some(sg) = payload.get("show_grid").and_then(|v| v.as_bool()) {
                app.render_params.show_grid = sg;
            }
            if let Some(sz) = payload.get("show_gizmos").and_then(|v| v.as_bool()) {
                app.show_gizmos = sz;
            }
            if let Some(sa) = payload.get("show_axes").and_then(|v| v.as_bool()) {
                app.render_params.show_axes = sa;
            }
            if payload.get("frame_all").and_then(|v| v.as_bool()).unwrap_or(false) {
                app.camera.apply_preset(ViewPreset::Iso);
                app.camera.frame_aabb(&app.scene.world_aabb);
            }
            if let Some(pl) = payload.get("play").and_then(|v| v.as_bool()) {
                app.vfx.playing = pl;
                if !app.scene.animations.is_empty() {
                    app.anim_playing = pl;
                }
            }

            app.show_home = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(app.window_title_string()));

            app.refresh_hwnd();
            if let Some(vis) = payload.get("visible").and_then(|v| v.as_bool()) {
                if vis {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                    win32_window::show_window_normal(app.own_hwnd, app.fullscreen, false, app.rendered_frame_count);
                } else {
                    win32_window::hide_window(app.own_hwnd, app.fullscreen, false, app.rendered_frame_count);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                }
            }
            if payload.get("maximize").and_then(|v| v.as_bool()).unwrap_or(false) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
                win32_window::maximize_window(app.own_hwnd, app.fullscreen, false, app.rendered_frame_count);
            }
            let focus_req = payload.get("focus").and_then(|v| v.as_bool()).unwrap_or(false);
            if focus_req {
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                win32_window::focus_window(app.own_hwnd, app.fullscreen, false, app.rendered_frame_count);
            }

            if let Ok(mut r) = app.renderer.lock() {
                r.invalidate(true);
            }
            app.sync_instance_registry();

            let base = json!({
                "load_ms": (load_ms * 100.0).round() / 100.0,
                "gpu_upload_ms": (gpu_up_ms * 100.0).round() / 100.0,
                "save_before_switch": save_before,
            });
            let wait_ready = payload.get("wait_ready").and_then(|v| v.as_bool()).unwrap_or(true);
            if wait_ready {
                if let Some(rep) = reply_slot.take() {
                    app.pending_ready_waiters.push(PendingReadyWaiter {
                        target_frame: app.rendered_frame_count + 1,
                        reply: rep,
                        base_payload: base,
                        requested_at: Instant::now(),
                        timeout: Duration::from_secs(20),
                    });
                    ctx.request_repaint();
                    return Some(DispatchOutcome::Deferred);
                }
            }
            Some(DispatchOutcome::Replied(BridgeResponse::ok(
                build_project_ready_payload(app, base),
            )))
        }

        "wait_ready" => {
            let require_next = payload.get("require_next_frame").and_then(|v| v.as_bool()).unwrap_or(false);
            if !require_next && !app.loading_active && app.rendered_frame_count > 0 {
                return Some(DispatchOutcome::Replied(BridgeResponse::ok(
                    build_project_ready_payload(app, json!({})),
                )));
            }
            if let Some(rep) = reply_slot.take() {
                let target_frame = if require_next || app.rendered_frame_count == 0 {
                    app.rendered_frame_count + 1
                } else {
                    app.rendered_frame_count
                };
                app.pending_ready_waiters.push(PendingReadyWaiter {
                    target_frame,
                    reply: rep,
                    base_payload: json!({}),
                    requested_at: Instant::now(),
                    timeout: Duration::from_secs(20),
                });
                ctx.request_repaint();
                return Some(DispatchOutcome::Deferred);
            }
            Some(DispatchOutcome::Replied(BridgeResponse::ok(
                build_project_ready_payload(app, json!({})),
            )))
        }

        "timeline" => {
            let sub = payload.get("subaction").and_then(|v| v.as_str()).unwrap_or("control");
            match sub {
                "list_keyframes" => {
                    let c_idx = payload.get("clip").and_then(|v| v.as_u64()).map(|u| u as usize).unwrap_or(app.active_clip);
                    let Some(clip) = app.scene.animations.get(c_idx) else {
                        return Some(DispatchOutcome::Replied(BridgeResponse::ok(json!({
                            "ok": true, "clips": 0, "channels": []
                        }))));
                    };
                    let channels: Vec<Value> = clip
                        .channels
                        .iter()
                        .enumerate()
                        .map(|(ci, ch)| {
                            let node_name = app.scene.nodes.get(ch.target_node).map(|n| n.name.clone()).unwrap_or_default();
                            json!({
                                "channel_index": ci,
                                "node_index": ch.target_node,
                                "node_name": node_name,
                                "path": format!("{:?}", ch.path),
                                "times": ch.times,
                                "keyframe_count": ch.times.len(),
                            })
                        })
                        .collect();
                    Some(DispatchOutcome::Replied(BridgeResponse::ok(json!({
                        "ok": true,
                        "clip": c_idx,
                        "name": clip.name,
                        "duration": clip.duration,
                        "fps": clip.fps,
                        "channels": channels,
                    }))))
                }
                "add_keyframe" => {
                    let node_q = payload.get("node").and_then(|v| v.as_str()).unwrap_or("");
                    let node_idx = if node_q.is_empty() {
                        app.active_node.unwrap_or(0)
                    } else if let Some(i) = app.scene.nodes.iter().position(|n| n.name.eq_ignore_ascii_case(node_q)) {
                        i
                    } else {
                        return Some(DispatchOutcome::Replied(BridgeResponse::err(404, format!("Objeto '{node_q}' não encontrado"))));
                    };
                    let t = payload.get("time").and_then(|v| v.as_f64()).unwrap_or(app.anim_time as f64) as f32;
                    let path_str = payload.get("path").and_then(|v| v.as_str()).unwrap_or("translation").to_lowercase();
                    let path = match path_str.as_str() {
                        "rotation" | "rot" => AnimPath::Rotation,
                        "scale" => AnimPath::Scale,
                        _ => AnimPath::Translation,
                    };
                    let vals_arr = payload.get("value").and_then(|v| v.as_array()).cloned().unwrap_or_default();
                    let clip_name = payload.get("clip_name").and_then(|v| v.as_str()).unwrap_or("MCP_Clip").to_string();
                    app.history.push(&app.scene, "IA Add Keyframe", true);
                    if app.scene.animations.is_empty() {
                        app.scene.animations.push(AnimationClip {
                            name: clip_name,
                            duration: t.max(1.0),
                            fps: 30.0,
                            channels: Vec::new(),
                        });
                        app.active_clip = 0;
                    }
                    let c_idx = payload.get("clip").and_then(|v| v.as_u64()).map(|u| u as usize).unwrap_or(app.active_clip)
                        .min(app.scene.animations.len().saturating_sub(1));
                    let clip = &mut app.scene.animations[c_idx];
                    clip.duration = clip.duration.max(t);
                    let ch_idx = if let Some(i) = clip.channels.iter().position(|c| c.target_node == node_idx && c.path == path) {
                        i
                    } else {
                        let empty_vals = match path {
                            AnimPath::Rotation => AnimValues::Quat(Vec::new()),
                            _ => AnimValues::Vec3(Vec::new()),
                        };
                        clip.channels.push(AnimChannel {
                            target_node: node_idx,
                            path,
                            interpolation: AnimInterp::Linear,
                            times: Vec::new(),
                            values: empty_vals,
                            in_tangents: Vec::new(),
                            out_tangents: Vec::new(),
                        });
                        clip.channels.len() - 1
                    };
                    let ch = &mut clip.channels[ch_idx];
                    let pos = ch.times.partition_point(|&x| x < t - 1e-4);
                    let replace = ch.times.get(pos).map_or(false, |&x| (x - t).abs() <= 1e-4);
                    if !replace {
                        ch.times.insert(pos, t);
                    }
                    match &mut ch.values {
                        AnimValues::Vec3(vs) => {
                            let v = [
                                vals_arr.first().and_then(|x| x.as_f64()).unwrap_or(0.0) as f32,
                                vals_arr.get(1).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32,
                                vals_arr.get(2).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32,
                            ];
                            if replace { vs[pos] = v; } else { vs.insert(pos, v); }
                        }
                        AnimValues::Quat(qs) => {
                            let q = if vals_arr.len() == 4 {
                                [
                                    vals_arr[0].as_f64().unwrap_or(0.0) as f32,
                                    vals_arr[1].as_f64().unwrap_or(0.0) as f32,
                                    vals_arr[2].as_f64().unwrap_or(0.0) as f32,
                                    vals_arr[3].as_f64().unwrap_or(1.0) as f32,
                                ]
                            } else {
                                let rx = vals_arr.first().and_then(|x| x.as_f64()).unwrap_or(0.0) as f32;
                                let ry = vals_arr.get(1).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32;
                                let rz = vals_arr.get(2).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32;
                                Quat::from_euler(glam::EulerRot::XYZ, rx.to_radians(), ry.to_radians(), rz.to_radians()).to_array()
                            };
                            if replace { qs[pos] = q; } else { qs.insert(pos, q); }
                        }
                        _ => {}
                    }
                    app.dirty_scene = true;
                    app.scene.evaluate_animation(c_idx, app.anim_time);
                    if let Ok(mut r) = app.renderer.lock() { r.invalidate(true); }
                    Some(DispatchOutcome::Replied(BridgeResponse::ok(json!({
                        "ok": true,
                        "clip": c_idx,
                        "node_index": node_idx,
                        "time": t,
                        "keyframe_count": app.scene.animations[c_idx].channels[ch_idx].times.len(),
                    }))))
                }
                _ => {
                    if let Some(c) = payload.get("clip").and_then(|v| v.as_u64()) {
                        app.active_clip = (c as usize).min(app.scene.animations.len().saturating_sub(1));
                    }
                    if let Some(t) = payload.get("time").and_then(|v| v.as_f64()) {
                        app.anim_time = t as f32;
                        app.scene.evaluate_animation(app.active_clip, app.anim_time);
                    }
                    if let Some(pl) = payload.get("playing").and_then(|v| v.as_bool()) {
                        app.anim_playing = pl;
                    }
                    if let Some(lp) = payload.get("loop").and_then(|v| v.as_bool()) {
                        app.set_anim_loop(lp);
                    }
                    if let Some(sp) = payload.get("speed").and_then(|v| v.as_f64()) {
                        app.set_anim_speed(sp as f32);
                    }
                    if let Ok(mut r) = app.renderer.lock() {
                        r.invalidate(true);
                    }
                    Some(DispatchOutcome::Replied(BridgeResponse::ok(json!({
                        "ok": true,
                        "clip": app.active_clip,
                        "time": app.anim_time,
                        "playing": app.anim_playing,
                        "animations": app.scene.animations.len(),
                    }))))
                }
            }
        }

        "capture_sequence" => {
            let w = payload.get("width").and_then(|v| v.as_u64()).unwrap_or(640) as u32;
            let h = payload.get("height").and_then(|v| v.as_u64()).unwrap_or(480) as u32;
            let transp = payload.get("transparent").and_then(|v| v.as_bool()).unwrap_or(false);
            let save_dir = payload.get("save_dir").and_then(|v| v.as_str());
            let sheet_path = payload.get("contact_sheet_path").and_then(|v| v.as_str());
            let times: Vec<f32> = if let Some(arr) = payload.get("times").and_then(|v| v.as_array()) {
                arr.iter().filter_map(|x| x.as_f64().map(|f| f as f32)).take(24).collect()
            } else {
                let frames = payload.get("frames").and_then(|v| v.as_u64()).unwrap_or(4).clamp(1, 24) as usize;
                let t0 = payload.get("start_time").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
                let t1 = payload.get("end_time").and_then(|v| v.as_f64()).unwrap_or(1.5) as f32;
                if frames == 1 {
                    vec![t0]
                } else {
                    (0..frames)
                        .map(|i| t0 + (t1 - t0) * (i as f32 / (frames - 1) as f32))
                        .collect()
                }
            };
            if let Some(dir) = save_dir {
                let _ = fs::create_dir_all(dir);
            }
            let was_anim = app.anim_playing;
            let saved_anim_t = app.anim_time;
            let was_vfx = app.vfx.playing;
            let saved_vfx_t = app.vfx.time;
            app.anim_playing = false;
            app.vfx.playing = false;

            let mut p = app.render_params.clone();
            p.transparent_bg = transp;
            let mut imgs = Vec::with_capacity(times.len());
            let mut frame_records = Vec::with_capacity(times.len());

            for (i, &t) in times.iter().enumerate() {
                if !app.scene.animations.is_empty() {
                    app.scene.evaluate_animation(app.active_clip, t);
                }
                if !app.vfx.effects.is_empty() {
                    app.vfx.seek(t, &app.scene);
                }
                let png_res = app.renderer.lock().map_err(|_| anyhow::anyhow!("Renderer lock")).and_then(|mut r| {
                    r.render_to_png_bytes(&mut app.scene, &app.camera, &app.settings, &p, Some(&mut app.vfx), w, h)
                });
                match png_res {
                    Ok(bytes) => {
                        let fp = save_dir.map(|d| Path::new(d).join(format!("seq_{i:03}.png")).to_string_lossy().to_string());
                        if let Some(ref path_s) = fp {
                            let _ = fs::write(path_s, &bytes);
                        }
                        if let Ok(im) = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png) {
                            imgs.push(im.to_rgba8());
                        }
                        frame_records.push(json!({ "index": i, "time": t, "saved_path": fp }));
                    }
                    Err(e) => {
                        return Some(DispatchOutcome::Replied(BridgeResponse::err(500, format!("{e}"))));
                    }
                }
            }

            if !app.scene.animations.is_empty() {
                app.scene.evaluate_animation(app.active_clip, saved_anim_t);
            }
            if !app.vfx.effects.is_empty() {
                app.vfx.seek(saved_vfx_t, &app.scene);
            }
            app.anim_playing = was_anim;
            app.vfx.playing = was_vfx;

            let mut contact_b64: Option<String> = None;
            if !imgs.is_empty() {
                let cols = (imgs.len() as f32).sqrt().ceil().max(1.0) as u32;
                let sheet_out = sheet_path
                    .map(std::path::PathBuf::from)
                    .unwrap_or_else(|| std::env::temp_dir().join(format!("sculta_seq_{}.png", app.instance_id)));
                if pack_sprite_sheet_png(&imgs, cols, &sheet_out).is_ok() {
                    if let Ok(sb) = fs::read(&sheet_out) {
                        contact_b64 = Some(encode_base64(&sb));
                    }
                }
            }

            Some(DispatchOutcome::Replied(BridgeResponse::ok(json!({
                "ok": true,
                "width": w,
                "height": h,
                "frames": frame_records,
                "contact_sheet_path": sheet_path,
                "mime": "image/png",
                "base64": contact_b64,
            }))))
        }

        "import" => {
            let Some(path) = payload.get("path").and_then(|v| v.as_str()) else {
                return Some(DispatchOutcome::Replied(BridgeResponse::err(400, "Campo 'path' obrigatório para import")));
            };
            let mode = payload.get("mode").and_then(|v| v.as_str()).unwrap_or("replace");
            let low = path.to_lowercase();
            if low.ends_with(".scultafx") {
                match load_scultafx(Path::new(path)) {
                    Ok(file) => {
                        apply_scultafx_to_system(file, &mut app.vfx, &app.scene);
                        app.loaded_vfx_path = Some(path.to_string());
                        app.dirty_vfx = true;
                        app.settings.bloom_enabled = app.vfx.post.bloom_enabled;
                        return Some(DispatchOutcome::Replied(BridgeResponse::ok(json!({
                            "ok": true, "imported": path, "kind": "scultafx", "vfx_effects": app.vfx.effects.len()
                        }))));
                    }
                    Err(e) => return Some(DispatchOutcome::Replied(BridgeResponse::err(400, format!("{e}")))),
                }
            }
            if low.ends_with(".png") || low.ends_with(".jpg") || low.ends_with(".jpeg") || low.ends_with(".webp") {
                app.add_reference_from_bridge(path);
                return Some(DispatchOutcome::Replied(BridgeResponse::ok(json!({
                    "ok": true, "imported": path, "kind": "reference"
                }))));
            }
            if low.ends_with(".forma") {
                match fs::read_to_string(path) {
                    Ok(code) => {
                        app.forma_code = code.clone();
                        match app.compile_forma_live(&code, true) {
                            Ok(out) => {
                                app.dirty_scene = true;
                                return Some(DispatchOutcome::Replied(BridgeResponse::ok(json!({
                                    "ok": true, "imported": path, "kind": "forma", "output": out
                                }))));
                            }
                            Err(e) => return Some(DispatchOutcome::Replied(BridgeResponse::err(400, e))),
                        }
                    }
                    Err(e) => return Some(DispatchOutcome::Replied(BridgeResponse::err(404, format!("{e}")))),
                }
            }

            match load_scene_from_path(path, app.settings.max_texture_dim) {
                Ok(mut incoming) => {
                    if mode.eq_ignore_ascii_case("merge") {
                        app.history.push(&app.scene, "IA Import Merge", true);
                        merge_scene_into(&mut app.scene, &mut incoming);
                        app.dirty_scene = true;
                        if let Ok(mut r) = app.renderer.lock() {
                            r.upload_scene(&app.scene, &app.settings);
                            r.invalidate(true);
                        }
                    } else {
                        let lbl = Path::new(path).file_stem().and_then(|s| s.to_str()).unwrap_or("Import");
                        app.install_scene(incoming, lbl, None);
                        app.dirty_scene = true;
                    }
                    app.sync_instance_registry();
                    Some(DispatchOutcome::Replied(BridgeResponse::ok(json!({
                        "ok": true,
                        "imported": path,
                        "mode": mode,
                        "objects": app.scene.nodes.iter().filter(|n| !n.primitives.is_empty()).count(),
                    }))))
                }
                Err(e) => Some(DispatchOutcome::Replied(BridgeResponse::err(400, format!("{e}")))),
            }
        }

        "sync_scene_glb" => {
            let Some(b64) = payload.get("glb_base64").and_then(|v| v.as_str()) else {
                return Some(DispatchOutcome::Replied(BridgeResponse::err(400, "Campo 'glb_base64' obrigatório")));
            };
            let bytes = match decode_base64(b64) {
                Ok(b) => b,
                Err(e) => return Some(DispatchOutcome::Replied(BridgeResponse::err(400, format!("Base64 inválido: {e}")))),
            };
            let label = payload.get("name").and_then(|v| v.as_str()).unwrap_or("Forma_Synced");
            let preserve_materials = payload.get("preserve_materials").and_then(|v| v.as_bool()).unwrap_or(true);
            let preserve_animations = payload.get("preserve_animations").and_then(|v| v.as_bool()).unwrap_or(true);
            let preserve_vfx = payload.get("preserve_vfx").and_then(|v| v.as_bool()).unwrap_or(true);
            let mode = payload.get("mode").and_then(|v| v.as_str()).unwrap_or("replace");

            let mut incoming = match load_scene_from_bytes(&bytes, label, app.settings.max_texture_dim) {
                Ok(sc) => sc,
                Err(e) => return Some(DispatchOutcome::Replied(BridgeResponse::err(400, format!("GLB inválido: {e}")))),
            };

            app.history.push(&app.scene, "Sync Forma <-> Studio", true);
            if mode.eq_ignore_ascii_case("merge") {
                merge_scene_into(&mut app.scene, &mut incoming);
            } else {
                if preserve_materials {
                    for imat in &mut incoming.materials {
                        if let Some(old) = app.scene.materials.iter().find(|m| !m.name.is_empty() && m.name.eq_ignore_ascii_case(&imat.name)) {
                            imat.metallic = old.metallic;
                            imat.roughness = old.roughness;
                            imat.emissive = old.emissive;
                        }
                    }
                }
                if preserve_animations && incoming.animations.is_empty() && !app.scene.animations.is_empty() {
                    let remapped = remap_animations_by_name(&app.scene, &incoming);
                    incoming.animations = remapped;
                }
                incoming.source_path = app.scene.source_path.clone();
                let saved_cam = app.camera.clone();
                let saved_clip = app.active_clip;
                let saved_time = app.anim_time;
                app.install_scene(incoming, label, None);
                app.camera = saved_cam;
                app.active_clip = saved_clip.min(app.scene.animations.len().saturating_sub(1));
                app.anim_time = saved_time;
                if !preserve_vfx {
                    app.vfx.effects.clear();
                    app.loaded_vfx_path = None;
                }
            }

            if let Some(fc) = payload.get("forma_code").and_then(|v| v.as_str()) {
                app.forma_code = fc.to_string();
            }
            app.dirty_scene = true;
            app.show_home = false;
            if let Ok(mut r) = app.renderer.lock() {
                r.upload_scene(&app.scene, &app.settings);
                r.invalidate(true);
            }
            app.sync_instance_registry();
            Some(DispatchOutcome::Replied(BridgeResponse::ok(json!({
                "ok": true,
                "synced": true,
                "mode": mode,
                "preserve_materials": preserve_materials,
                "preserve_animations": preserve_animations,
                "preserve_vfx": preserve_vfx,
                "project_name": app.scene.name,
                "objects": app.scene.nodes.iter().filter(|n| !n.primitives.is_empty()).count(),
                "materials": app.scene.materials.len(),
                "animations": app.scene.animations.len(),
                "vfx_effects": app.vfx.effects.len(),
            }))))
        }

        "export_glb_bytes" => {
            let tmp = std::env::temp_dir().join(format!("sculta_sync_pull_{}.glb", app.instance_id));
            match export_glb(&app.scene, &tmp) {
                Ok(_) => match fs::read(&tmp) {
                    Ok(bytes) => {
                        let _ = fs::remove_file(&tmp);
                        Some(DispatchOutcome::Replied(BridgeResponse::ok(json!({
                            "ok": true,
                            "scene_name": app.scene.name,
                            "source_path": app.scene.source_path,
                            "objects": app.scene.nodes.iter().filter(|n| !n.primitives.is_empty()).count(),
                            "materials": app.scene.materials.len(),
                            "animations": app.scene.animations.len(),
                            "glb_base64": encode_base64(&bytes),
                        }))))
                    }
                    Err(e) => Some(DispatchOutcome::Replied(BridgeResponse::err(500, format!("{e}")))),
                },
                Err(e) => Some(DispatchOutcome::Replied(BridgeResponse::err(500, format!("{e}")))),
            }
        }

        "uv" => {
            let op = payload.get("op").and_then(|v| v.as_str()).unwrap_or("analyze");
            let Some(n_idx) = app.active_node else {
                return Some(DispatchOutcome::Replied(BridgeResponse::err(400, "Nenhum objeto ativo selecionado")));
            };
            let Some(&p_idx) = app.scene.nodes.get(n_idx).and_then(|n| n.primitives.first()) else {
                return Some(DispatchOutcome::Replied(BridgeResponse::err(400, "Objeto sem malha")));
            };
            match op {
                "unwrap" => {
                    app.history.push(&app.scene, "IA UV Unwrap", true);
                    if let Some(m) = app.scene.meshes.get_mut(p_idx) {
                        unwrap_box(m);
                    }
                    app.dirty_scene = true;
                }
                "pack" => {
                    app.history.push(&app.scene, "IA UV Pack", true);
                    if let Some(m) = app.scene.meshes.get_mut(p_idx) {
                        pack_uvs(m, 0.01);
                    }
                    app.dirty_scene = true;
                }
                _ => {}
            }
            app.request_active_mesh_analysis();
            if let Ok(mut r) = app.renderer.lock() { r.invalidate(true); }
            Some(DispatchOutcome::Replied(BridgeResponse::ok(json!({
                "ok": true,
                "op": op,
                "uv_analysis": app.uv_analysis,
                "overlaps": app.uv_overlaps.len(),
            }))))
        }

        _ => None,
    }
}

fn merge_scene_into(dst: &mut Scene, src: &mut Scene) {
    let mesh_off = dst.meshes.len();
    let mat_off = dst.materials.len();
    let tex_off = dst.textures.len();
    let node_off = dst.nodes.len();

    for t in src.textures.drain(..) {
        dst.textures.push(t);
    }
    for mut m in src.materials.drain(..) {
        m.albedo_tex = m.albedo_tex.map(|i| i + tex_off);
        m.normal_tex = m.normal_tex.map(|i| i + tex_off);
        m.orm_tex = m.orm_tex.map(|i| i + tex_off);
        m.emissive_tex = m.emissive_tex.map(|i| i + tex_off);
        dst.materials.push(m);
    }
    for mut mesh in src.meshes.drain(..) {
        mesh.material_idx = mesh.material_idx.map(|i| i + mat_off);
        dst.meshes.push(mesh);
    }
    for mut n in src.nodes.drain(..) {
        n.id += node_off;
        n.parent = n.parent.map(|p| p + node_off);
        n.children = n.children.into_iter().map(|c| c + node_off).collect();
        n.primitives = n.primitives.into_iter().map(|p| p + mesh_off).collect();
        let tr = (n.translation, n.rotation, n.scale);
        dst.nodes.push(n);
        dst.rest_transforms.push(tr);
    }
    dst.scene_version = dst.scene_version.wrapping_add(1);
    dst.update_world_transforms();
}

fn remap_animations_by_name(old_scene: &Scene, new_scene: &Scene) -> Vec<AnimationClip> {
    let mut out = Vec::new();
    for clip in &old_scene.animations {
        let mut chs = Vec::new();
        for ch in &clip.channels {
            let Some(old_name) = old_scene.nodes.get(ch.target_node).map(|n| &n.name) else {
                continue;
            };
            if let Some(new_idx) = new_scene.nodes.iter().position(|n| n.name == *old_name) {
                let mut cloned = ch.clone();
                cloned.target_node = new_idx;
                chs.push(cloned);
            }
        }
        if !chs.is_empty() {
            out.push(AnimationClip {
                name: clip.name.clone(),
                duration: clip.duration,
                fps: clip.fps,
                channels: chs,
            });
        }
    }
    out
}

fn decode_base64(input: &str) -> anyhow::Result<Vec<u8>> {
    let clean: Vec<u8> = input.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    let mut out = Vec::with_capacity(clean.len() * 3 / 4);
    let val = |c: u8| -> anyhow::Result<u8> {
        match c {
            b'A'..=b'Z' => Ok(c - b'A'),
            b'a'..=b'z' => Ok(c - b'a' + 26),
            b'0'..=b'9' => Ok(c - b'0' + 52),
            b'+' => Ok(62),
            b'/' => Ok(63),
            _ => Err(anyhow::anyhow!("Caractere base64 inválido")),
        }
    };
    for chunk in clean.chunks(4) {
        if chunk.len() < 4 {
            return Err(anyhow::anyhow!("Comprimento base64 inválido"));
        }
        let b0 = val(chunk[0])?;
        let b1 = val(chunk[1])?;
        out.push((b0 << 2) | (b1 >> 4));
        if chunk[2] != b'=' {
            let b2 = val(chunk[2])?;
            out.push((b1 << 4) | (b2 >> 2));
            if chunk[3] != b'=' {
                let b3 = val(chunk[3])?;
                out.push((b2 << 6) | b3);
            }
        }
    }
    Ok(out)
}
