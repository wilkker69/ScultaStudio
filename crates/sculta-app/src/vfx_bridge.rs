use crate::app::{encode_base64, ScultaApp};
use anyhow::{anyhow, Result};
use sculta_bridge::BridgeResponse;
use sculta_core::Scene;
use sculta_vfx::{
    apply_scultafx_to_system, export_vfx_baked_glb, export_vfx_json, load_scultafx,
    pack_sprite_sheet_png, parse_hex_color, save_scultafx, ColorGradient, CurveKey, EmissionShape,
    FloatCurve, GradientStop, ScultaFxFile, VfxAttachTarget, VfxBlendMode, VfxEmitter, VfxNodeKind,
    VfxPreset, VfxQualityTier, VfxRenderMode, VfxRibbonKind, VfxSystem, VfxTextureKind,
    VfxTrailConfig,
};
use serde_json::{json, Value};
use std::fs;
use std::path::Path;

pub fn parse_attach_target(s: &str, scene: &Scene) -> VfxAttachTarget {
    let low = s.trim().to_lowercase();
    match low.as_str() {
        "" | "global" | "world" => VfxAttachTarget::Global,
        "head" | "cabeca" | "cabeça" => VfxAttachTarget::Head,
        "hand_r" | "righthand" | "handright" | "mao_direita" | "maodireita" => VfxAttachTarget::HandRight,
        "hand_l" | "lefthand" | "handleft" | "mao_esquerda" | "maoesquerda" => VfxAttachTarget::HandLeft,
        "feet" | "foot" | "pes" | "pés" => VfxAttachTarget::Feet,
        _ if low.starts_with("bone:") => VfxAttachTarget::Bone(s[5..].trim().to_string()),
        _ if low.starts_with("surface:") => VfxAttachTarget::Surface { node: s[8..].trim().to_string() },
        _ if low.starts_with("vertex:") => {
            let rest = s[7..].trim();
            let mut sp = rest.rsplitn(2, ':');
            let idx = sp.next().and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
            let node = sp.next().unwrap_or("").to_string();
            VfxAttachTarget::Vertex { node, vertex_index: idx }
        }
        _ if low == "character" || low == "personagem" => {
            if let Some(n) = scene.nodes.iter().find(|n| n.name.eq_ignore_ascii_case("character")) {
                VfxAttachTarget::Node(n.name.clone())
            } else {
                VfxAttachTarget::Global
            }
        }
        _ => VfxAttachTarget::Node(s.trim().to_string()),
    }
}

fn find_effect_idx(vfx: &VfxSystem, payload: &Value) -> Option<usize> {
    if let Some(idx) = payload.get("effect_index").and_then(|v| v.as_u64()) {
        if (idx as usize) < vfx.effects.len() {
            return Some(idx as usize);
        }
    }
    if let Some(ev) = payload.get("effect") {
        if let Some(idx) = ev.as_u64() {
            if (idx as usize) < vfx.effects.len() {
                return Some(idx as usize);
            }
        }
        if let Some(name) = ev.as_str() {
            if let Some(i) = vfx.effects.iter().position(|f| f.name.eq_ignore_ascii_case(name)) {
                return Some(i);
            }
        }
    }
    if let Some(name) = payload.get("name").and_then(|v| v.as_str()) {
        if let Some(i) = vfx.effects.iter().position(|f| f.name.eq_ignore_ascii_case(name)) {
            return Some(i);
        }
    }
    if let Some(id) = payload.get("id").and_then(|v| v.as_u64()) {
        if let Some(i) = vfx.effects.iter().position(|f| f.id == id) {
            return Some(i);
        }
    }
    vfx.selected_effect.filter(|&i| i < vfx.effects.len()).or_else(|| {
        if vfx.effects.is_empty() { None } else { Some(0) }
    })
}

fn apply_params_object(app: &mut ScultaApp, fx_idx: usize, params: &Value) {
    let Some(fx) = app.vfx.effects.get_mut(fx_idx) else {
        return;
    };
    let primary = params
        .get("color")
        .or_else(|| params.get("primary_color"))
        .and_then(|v| v.as_str())
        .and_then(parse_hex_color);
    let secondary = params
        .get("secondary_color")
        .and_then(|v| v.as_str())
        .and_then(parse_hex_color);

    if let Some(intensity) = params.get("intensity").and_then(|v| v.as_f64()) {
        fx.intensity = (intensity as f32).clamp(0.05, 10.0);
        for em in &mut fx.emitters {
            em.material.emissive_hdr = (em.material.emissive_hdr * (intensity as f32 / 1.5).max(0.4)).clamp(0.4, 8.0);
        }
    }
    if let Some(scale) = params.get("scale").and_then(|v| v.as_f64()) {
        fx.global_scale = (scale as f32).clamp(0.1, 10.0);
    }
    if let Some(looping) = params.get("loop").and_then(|v| v.as_bool()) {
        fx.loop_playback = looping;
        fx.timeline.looping = looping;
    }
    if let Some(seed) = params.get("seed").and_then(|v| v.as_u64()) {
        fx.seed = seed.max(1);
    }

    let radius_opt = params.get("radius").and_then(|v| v.as_f64()).map(|v| (v as f32).clamp(0.05, 25.0));
    let particles_opt = params.get("particles").and_then(|v| v.as_u64()).map(|v| (v as u32).clamp(8, 50_000));
    let turb_opt = params.get("turbulence").and_then(|v| v.as_f64()).map(|v| (v as f32).clamp(0.0, 10.0));
    let spawn_rate_opt = params.get("spawn_rate").and_then(|v| v.as_f64()).map(|v| (v as f32).clamp(0.0, 20_000.0));

    let num_emitters = fx.emitters.len() as u32;
    for (ei, em) in fx.emitters.iter_mut().enumerate() {
        if let Some(c0) = primary {
            let c1 = secondary.unwrap_or([c0[0] * 0.25, c0[1] * 0.25, c0[2] * 0.25, 0.0]);
            em.color_over_life = ColorGradient::from_two(c0, c1);
            em.material.color_primary = c0;
            em.material.color_secondary = c1;
            em.material.fresnel_color = c0;
        } else if let Some(c1) = secondary {
            em.material.color_secondary = c1;
            if let Some(last) = em.color_over_life.stops.last_mut() {
                last.color = [c1[0], c1[1], c1[2], 0.0];
            }
        }

        if let Some(r) = radius_opt {
            match &mut em.shape {
                EmissionShape::Sphere { radius, .. } => *radius = r,
                EmissionShape::Hemisphere { radius } => *radius = r,
                EmissionShape::Cone { radius, .. } => *radius = r,
                EmissionShape::Circle { radius } => *radius = r,
                EmissionShape::Cylinder { radius, .. } => *radius = r,
                EmissionShape::Ring { inner_radius, outer_radius } => {
                    *inner_radius = r * 0.72;
                    *outer_radius = r * 1.15;
                }
                EmissionShape::Box { extents } => *extents = [r, r, r],
                _ => {}
            }
        }

        if let Some(max_p) = particles_opt {
            let share = if ei == 0 {
                max_p
            } else {
                (max_p / (num_emitters + 1)).max(32)
            };
            let prev_max = em.max_particles.max(1) as f32;
            let ratio = (share as f32 / prev_max).clamp(0.15, 8.0);
            em.max_particles = share;
            em.spawn_rate = (em.spawn_rate * ratio).max(8.0);
        }
        if let Some(sr) = spawn_rate_opt {
            em.spawn_rate = sr;
        }
        if let Some(t) = turb_opt {
            em.turbulence_strength = t;
            em.curl_noise_strength = (t * 0.85).max(em.curl_noise_strength * 0.5);
        }
    }

    if primary.is_some() || secondary.is_some() || radius_opt.is_some() {
        for tr in &mut fx.trails {
            if let Some(c0) = primary {
                let c1 = secondary.unwrap_or([c0[0] * 0.25, c0[1] * 0.25, c0[2] * 0.25, 0.0]);
                tr.color_gradient = ColorGradient::from_two(c0, c1);
            }
            if let Some(r) = radius_opt {
                tr.radius = r;
            }
        }
    }

    if let Some(lightning) = params.get("lightning").and_then(|v| v.as_bool()) {
        let has_bolt = fx.trails.iter().any(|t| t.kind == VfxRibbonKind::ElectricBeam);
        if lightning && !has_bolt {
            let c0 = primary.unwrap_or([0.55, 0.35, 1.0, 1.0]);
            let mut tr = VfxTrailConfig {
                name: "Lightning Arcs".to_string(),
                enabled: true,
                kind: VfxRibbonKind::ElectricBeam,
                attach_target: fx.attach_target.clone(),
                radius: radius_opt.unwrap_or(1.1),
                length: radius_opt.unwrap_or(1.2) * 1.6,
                width: 0.075,
                branches: 3,
                noise_amp: 0.24,
                flicker_hz: 24.0,
                emissive_hdr: 3.6,
                color_gradient: ColorGradient::from_two(c0, [c0[0] * 0.3, c0[1] * 0.3, c0[2] * 0.5, 0.0]),
                texture: VfxTextureKind::LightningBolt,
                blend: VfxBlendMode::Additive,
                ..Default::default()
            };
            tr.tilt_deg = [0.0, 0.0, 0.0];
            fx.trails.push(tr);
            fx.sync_runtimes();
        } else {
            for tr in &mut fx.trails {
                if tr.kind == VfxRibbonKind::ElectricBeam {
                    tr.enabled = lightning;
                }
            }
        }
    }

    if let Some(bloom) = params.get("bloom").and_then(|v| v.as_bool()) {
        app.vfx.post.bloom_enabled = bloom;
        app.settings.bloom_enabled = bloom;
    }

    if let Some(fx) = app.vfx.effects.get_mut(fx_idx) {
        fx.sim.reset(fx.seed, &fx.emitters);
    }
}

pub fn handle_vfx_action(app: &mut ScultaApp, subaction: &str, payload: &Value, _ctx: &egui::Context) -> BridgeResponse {
    if !matches!(subaction, "list" | "inspect" | "capture" | "diagnostics" | "play" | "pause" | "stop" | "seek") {
        app.dirty_vfx = true;
    }
    match subaction {
        "create" => {
            app.push_vfx_undo("MCP VFX Create");
            let preset_str = payload.get("preset").and_then(|v| v.as_str()).unwrap_or("blue_energy_aura");
            let preset = VfxPreset::from_name(preset_str).unwrap_or(VfxPreset::BlueEnergyAura);
            let name = payload.get("name").and_then(|v| v.as_str()).map(str::to_string);
            let target_str = payload.get("target").and_then(|v| v.as_str()).unwrap_or("Global");
            let target = parse_attach_target(target_str, &app.scene);
            let seed = payload
                .get("params")
                .and_then(|p| p.get("seed"))
                .and_then(|v| v.as_u64())
                .or_else(|| payload.get("seed").and_then(|v| v.as_u64()))
                .unwrap_or(42);

            let idx = app.vfx.add_preset(name, preset, target, seed, &app.scene);
            if let Some(params) = payload.get("params") {
                apply_params_object(app, idx, params);
            } else {
                apply_params_object(app, idx, payload);
            }
            // Pre-step 0.5s deterministically so initial snapshot / capture immediately shows live particles
            let prev_playing = app.vfx.playing;
            app.vfx.playing = true;
            for _ in 0..15 {
                app.vfx.step(1.0 / 30.0, &app.scene, None);
            }
            app.vfx.playing = prev_playing;
            app.show_home = false;
            if let Ok(mut r) = app.renderer.lock() {
                r.invalidate(false);
            }
            let fx = &app.vfx.effects[idx];
            BridgeResponse::ok(json!({
                "ok": true,
                "effect_index": idx,
                "id": fx.id,
                "name": fx.name,
                "preset": fx.preset_id,
                "target": fx.attach_target.label(),
                "emitters": fx.emitters.len(),
                "trails": fx.trails.len(),
                "live_particles": app.vfx.live_particles_total,
                "bloom": app.vfx.post.bloom_enabled,
            }))
        }
        "list" => {
            let items: Vec<Value> = app
                .vfx
                .effects
                .iter()
                .enumerate()
                .map(|(i, fx)| {
                    json!({
                        "index": i,
                        "id": fx.id,
                        "name": fx.name,
                        "preset": fx.preset_id,
                        "enabled": fx.enabled,
                        "solo": fx.solo,
                        "muted": fx.muted,
                        "target": fx.attach_target.label(),
                        "emitters": fx.emitters.len(),
                        "trails": fx.trails.len(),
                        "live_particles": fx.sim.live_count(),
                    })
                })
                .collect();
            let presets: Vec<&'static str> = VfxPreset::all().iter().map(|p| p.id()).collect();
            BridgeResponse::ok(json!({
                "ok": true,
                "playing": app.vfx.playing,
                "time": app.vfx.time,
                "quality": app.vfx.quality.label(),
                "live_particles_total": app.vfx.live_particles_total,
                "effects": items,
                "available_presets": presets,
            }))
        }
        "inspect" => {
            let Some(idx) = find_effect_idx(&app.vfx, payload) else {
                return BridgeResponse::err(404, "Nenhum efeito VFX selecionado ou encontrado");
            };
            let fx = &app.vfx.effects[idx];
            BridgeResponse::ok(json!({
                "ok": true,
                "index": idx,
                "effect": fx,
                "graph_errors": fx.graph.validate(),
                "live_particles": fx.sim.live_count(),
                "post": app.vfx.post,
            }))
        }
        "update" => {
            let Some(idx) = find_effect_idx(&app.vfx, payload) else {
                return BridgeResponse::err(404, "Efeito VFX não encontrado");
            };
            app.push_vfx_undo("MCP VFX Update");
            if let Some(params) = payload.get("params") {
                apply_params_object(app, idx, params);
            } else {
                apply_params_object(app, idx, payload);
            }
            if let Some(enabled) = payload.get("enabled").and_then(|v| v.as_bool()) {
                app.vfx.effects[idx].enabled = enabled;
            }
            if let Some(solo) = payload.get("solo").and_then(|v| v.as_bool()) {
                app.vfx.effects[idx].solo = solo;
            }
            if let Some(muted) = payload.get("muted").and_then(|v| v.as_bool()) {
                app.vfx.effects[idx].muted = muted;
            }
            if let Some(qual) = payload.get("quality").and_then(|v| v.as_str()) {
                app.vfx.quality = match qual.to_lowercase().as_str() {
                    "economico" | "econômico" => VfxQualityTier::Economico,
                    "alto" => VfxQualityTier::Alto,
                    "ultra" => VfxQualityTier::Ultra,
                    _ => VfxQualityTier::Equilibrado,
                };
            }
            if let Ok(mut r) = app.renderer.lock() {
                r.invalidate(false);
            }
            BridgeResponse::ok(json!({ "ok": true, "effect_index": idx, "name": app.vfx.effects[idx].name }))
        }
        "remove" => {
            let Some(idx) = find_effect_idx(&app.vfx, payload) else {
                return BridgeResponse::err(404, "Efeito VFX não encontrado");
            };
            app.push_vfx_undo("MCP VFX Remove");
            let removed = app.vfx.effects.remove(idx);
            app.vfx.selected_effect = if app.vfx.effects.is_empty() { None } else { Some(0) };
            if let Ok(mut r) = app.renderer.lock() {
                r.invalidate(false);
            }
            BridgeResponse::ok(json!({ "ok": true, "removed": removed.name }))
        }
        "duplicate" => {
            let Some(idx) = find_effect_idx(&app.vfx, payload) else {
                return BridgeResponse::err(404, "Efeito VFX não encontrado");
            };
            app.push_vfx_undo("MCP VFX Duplicate");
            let new_idx = app.vfx.duplicate_effect(idx);
            if let Ok(mut r) = app.renderer.lock() {
                r.invalidate(false);
            }
            BridgeResponse::ok(json!({ "ok": true, "effect_index": new_idx }))
        }
        "attach" => {
            let Some(idx) = find_effect_idx(&app.vfx, payload) else {
                return BridgeResponse::err(404, "Efeito VFX não encontrado");
            };
            let target_str = payload.get("target").and_then(|v| v.as_str()).unwrap_or("Global");
            let target = parse_attach_target(target_str, &app.scene);
            app.push_vfx_undo("MCP VFX Attach");
            if let Some(fx) = app.vfx.effects.get_mut(idx) {
                fx.attach_target = target.clone();
                for em in &mut fx.emitters {
                    em.attach_target = target.clone();
                }
                for tr in &mut fx.trails {
                    tr.attach_target = target.clone();
                }
                fx.sample_mesh_surfaces(&app.scene);
            }
            BridgeResponse::ok(json!({ "ok": true, "target": target.label() }))
        }
        "detach" => {
            let Some(idx) = find_effect_idx(&app.vfx, payload) else {
                return BridgeResponse::err(404, "Efeito VFX não encontrado");
            };
            app.push_vfx_undo("MCP VFX Detach");
            if let Some(fx) = app.vfx.effects.get_mut(idx) {
                fx.attach_target = VfxAttachTarget::Global;
                for em in &mut fx.emitters {
                    em.attach_target = VfxAttachTarget::Global;
                }
                for tr in &mut fx.trails {
                    tr.attach_target = VfxAttachTarget::Global;
                }
            }
            BridgeResponse::ok(json!({ "ok": true, "target": "Posição Global" }))
        }
        "emitter_create" => {
            let Some(idx) = find_effect_idx(&app.vfx, payload) else {
                return BridgeResponse::err(404, "Efeito VFX não encontrado");
            };
            app.push_vfx_undo("MCP VFX Emitter Create");
            let mut em = VfxEmitter::default();
            if let Some(n) = payload.get("name").and_then(|v| v.as_str()) {
                em.name = n.to_string();
            }
            if let Some(sr) = payload.get("spawn_rate").and_then(|v| v.as_f64()) {
                em.spawn_rate = sr as f32;
            }
            if let Some(mp) = payload.get("max_particles").and_then(|v| v.as_u64()) {
                em.max_particles = mp as u32;
            }
            if let Some(sh) = payload.get("shape").and_then(|v| v.as_str()) {
                let rad = payload.get("radius").and_then(|v| v.as_f64()).unwrap_or(0.8) as f32;
                em.shape = match sh.to_lowercase().as_str() {
                    "point" => EmissionShape::Point,
                    "hemisphere" => EmissionShape::Hemisphere { radius: rad },
                    "cone" => EmissionShape::Cone { angle_deg: 28.0, radius: rad },
                    "box" => EmissionShape::Box { extents: [rad, rad, rad] },
                    "circle" => EmissionShape::Circle { radius: rad },
                    "ring" => EmissionShape::Ring { inner_radius: rad * 0.7, outer_radius: rad * 1.1 },
                    "cylinder" => EmissionShape::Cylinder { radius: rad, height: rad * 2.0 },
                    _ => EmissionShape::Sphere { radius: rad, shell_only: false },
                };
            }
            let em_idx = {
                let fx = &mut app.vfx.effects[idx];
                fx.emitters.push(em);
                fx.sync_runtimes();
                fx.emitters.len() - 1
            };
            BridgeResponse::ok(json!({ "ok": true, "effect_index": idx, "emitter_index": em_idx }))
        }
        "emitter_update" => {
            let Some(idx) = find_effect_idx(&app.vfx, payload) else {
                return BridgeResponse::err(404, "Efeito VFX não encontrado");
            };
            let ei = payload.get("emitter_index").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            if ei >= app.vfx.effects[idx].emitters.len() {
                return BridgeResponse::err(404, "Emissor não encontrado");
            }
            app.push_vfx_undo("MCP VFX Emitter Update");
            let em = &mut app.vfx.effects[idx].emitters[ei];
            if let Some(sr) = payload.get("spawn_rate").and_then(|v| v.as_f64()) {
                em.spawn_rate = sr as f32;
            }
            if let Some(mp) = payload.get("max_particles").and_then(|v| v.as_u64()) {
                em.max_particles = (mp as u32).clamp(8, 50_000);
            }
            if let Some(t) = payload.get("turbulence").and_then(|v| v.as_f64()) {
                em.turbulence_strength = t as f32;
            }
            if let Some(c) = payload.get("curl_noise").and_then(|v| v.as_f64()) {
                em.curl_noise_strength = c as f32;
            }
            if let Some(v) = payload.get("vortex").and_then(|v| v.as_f64()) {
                em.vortex_strength = v as f32;
            }
            if let Some(d) = payload.get("drag").and_then(|v| v.as_f64()) {
                em.drag = d as f32;
            }
            if let Some(g) = payload.get("gravity_y").and_then(|v| v.as_f64()) {
                em.gravity[1] = g as f32;
            }
            if let Some(col) = payload.get("collision").and_then(|v| v.as_bool()) {
                em.collision_enabled = col;
            }
            app.vfx.effects[idx].sync_runtimes();
            BridgeResponse::ok(json!({ "ok": true, "emitter_index": ei }))
        }
        "material" => {
            let Some(idx) = find_effect_idx(&app.vfx, payload) else {
                return BridgeResponse::err(404, "Efeito VFX não encontrado");
            };
            let ei = payload.get("emitter_index").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            if ei >= app.vfx.effects[idx].emitters.len() {
                return BridgeResponse::err(404, "Emissor não encontrado");
            }
            app.push_vfx_undo("MCP VFX Material");
            let em = &mut app.vfx.effects[idx].emitters[ei];
            let m = payload.get("material").unwrap_or(payload);
            if let Some(hdr) = m.get("emissive_hdr").and_then(|v| v.as_f64()) {
                em.material.emissive_hdr = hdr as f32;
            }
            if let Some(dis) = m.get("dissolve").and_then(|v| v.as_f64()) {
                em.material.dissolve_amount = (dis as f32).clamp(0.0, 1.0);
            }
            if let Some(dist) = m.get("distortion").and_then(|v| v.as_f64()) {
                em.material.distortion_strength = (dist as f32).clamp(0.0, 0.25);
            }
            if let Some(fr) = m.get("fresnel_power").and_then(|v| v.as_f64()) {
                em.material.fresnel_power = fr as f32;
            }
            if let Some(rim) = m.get("rim_strength").and_then(|v| v.as_f64()) {
                em.material.rim_strength = rim as f32;
            }
            if let Some(blend) = m.get("blend").and_then(|v| v.as_str()) {
                em.material.blend = match blend.to_lowercase().as_str() {
                    "alpha" => VfxBlendMode::Alpha,
                    "premultiplied" => VfxBlendMode::Premultiplied,
                    "multiplicative" => VfxBlendMode::Multiplicative,
                    _ => VfxBlendMode::Additive,
                };
            }
            if let Some(rm) = m.get("render_mode").and_then(|v| v.as_str()) {
                em.material.render_mode = match rm.to_lowercase().as_str() {
                    "stretched" | "stretch" => VfxRenderMode::StretchedBillboard,
                    "sphere" | "mesh_sphere" => VfxRenderMode::MeshSphere,
                    "shard" | "mesh_shard" => VfxRenderMode::MeshShard,
                    "ring" | "mesh_ring" => VfxRenderMode::MeshRing,
                    "quad" | "mesh_quad" => VfxRenderMode::MeshQuad,
                    _ => VfxRenderMode::Billboard,
                };
            }
            if let Some(uv_x) = m.get("uv_scroll_x").and_then(|v| v.as_f64()) {
                em.material.uv_scroll[0] = uv_x as f32;
            }
            if let Some(uv_y) = m.get("uv_scroll_y").and_then(|v| v.as_f64()) {
                em.material.uv_scroll[1] = uv_y as f32;
            }
            BridgeResponse::ok(json!({ "ok": true, "material": em.material }))
        }
        "gradient" => {
            let Some(idx) = find_effect_idx(&app.vfx, payload) else {
                return BridgeResponse::err(404, "Efeito VFX não encontrado");
            };
            let ei = payload.get("emitter_index").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            if ei >= app.vfx.effects[idx].emitters.len() {
                return BridgeResponse::err(404, "Emissor não encontrado");
            }
            let stops_val = payload
                .get("gradient")
                .and_then(|g| g.get("stops"))
                .or_else(|| payload.get("stops"))
                .and_then(|v| v.as_array());
            let Some(arr) = stops_val else {
                return BridgeResponse::err(400, "Informe 'stops': [{t, color:'#RRGGBB'}]");
            };
            let mut stops = Vec::new();
            for item in arr {
                let t = item.get("t").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
                let col = if let Some(hex) = item.get("color").and_then(|v| v.as_str()) {
                    let mut c = parse_hex_color(hex).unwrap_or([1.0, 1.0, 1.0, 1.0]);
                    if let Some(a) = item.get("alpha").and_then(|v| v.as_f64()) {
                        c[3] = a as f32;
                    }
                    c
                } else if let Some(c_arr) = item.get("color").and_then(|v| v.as_array()) {
                    [
                        c_arr.first().and_then(|v| v.as_f64()).unwrap_or(1.0) as f32,
                        c_arr.get(1).and_then(|v| v.as_f64()).unwrap_or(1.0) as f32,
                        c_arr.get(2).and_then(|v| v.as_f64()).unwrap_or(1.0) as f32,
                        c_arr.get(3).and_then(|v| v.as_f64()).unwrap_or(1.0) as f32,
                    ]
                } else {
                    [1.0, 1.0, 1.0, 1.0]
                };
                stops.push(GradientStop { t: t.clamp(0.0, 1.0), color: col });
            }
            if stops.len() < 2 {
                return BridgeResponse::err(400, "Gradiente requer pelo menos 2 stops");
            }
            app.push_vfx_undo("MCP VFX Gradient");
            let em = &mut app.vfx.effects[idx].emitters[ei];
            em.color_over_life.stops = stops;
            em.color_over_life.sort();
            BridgeResponse::ok(json!({ "ok": true, "stops": em.color_over_life.stops }))
        }
        "curve" => {
            let Some(idx) = find_effect_idx(&app.vfx, payload) else {
                return BridgeResponse::err(404, "Efeito VFX não encontrado");
            };
            let ei = payload.get("emitter_index").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            if ei >= app.vfx.effects[idx].emitters.len() {
                return BridgeResponse::err(404, "Emissor não encontrado");
            }
            let target_curve = payload
                .get("curve")
                .and_then(|c| c.get("target"))
                .or_else(|| payload.get("curve_name"))
                .and_then(|v| v.as_str())
                .unwrap_or("size");
            let pts_val = payload
                .get("curve")
                .and_then(|c| c.get("keys"))
                .or_else(|| payload.get("keys"))
                .and_then(|v| v.as_array());
            let Some(arr) = pts_val else {
                return BridgeResponse::err(400, "Informe 'keys': [{t, value}]");
            };
            let mut fc = FloatCurve {
                keys: arr
                    .iter()
                    .map(|k| CurveKey {
                        t: k.get("t").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32,
                        value: k.get("value").and_then(|v| v.as_f64()).unwrap_or(1.0) as f32,
                        in_tangent: k.get("in_tangent").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32,
                        out_tangent: k.get("out_tangent").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32,
                    })
                    .collect(),
            };
            fc.sort();
            fc.auto_tangents();
            app.push_vfx_undo("MCP VFX Curve");
            let em = &mut app.vfx.effects[idx].emitters[ei];
            match target_curve.to_lowercase().as_str() {
                "opacity" | "alpha" => em.opacity_over_life = fc.clone(),
                "velocity" | "speed" => em.velocity_over_life = fc.clone(),
                _ => em.size_over_life = fc.clone(),
            }
            BridgeResponse::ok(json!({ "ok": true, "curve": target_curve, "keys": fc.keys }))
        }
        "graph" => {
            let Some(idx) = find_effect_idx(&app.vfx, payload) else {
                return BridgeResponse::err(404, "Efeito VFX não encontrado");
            };
            let op = payload
                .get("graph")
                .and_then(|g| g.get("op"))
                .or_else(|| payload.get("op"))
                .and_then(|v| v.as_str())
                .unwrap_or("compile");
            let fx = &mut app.vfx.effects[idx];
            match op {
                "add_node" => {
                    let kind_str = payload
                        .get("graph")
                        .and_then(|g| g.get("kind"))
                        .or_else(|| payload.get("kind"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("Vortex");
                    let kind = VfxNodeKind::all()
                        .iter()
                        .copied()
                        .find(|k| k.label().eq_ignore_ascii_case(kind_str) || format!("{k:?}").eq_ignore_ascii_case(kind_str))
                        .unwrap_or(VfxNodeKind::Vortex);
                    let val = payload
                        .get("graph")
                        .and_then(|g| g.get("float_param"))
                        .or_else(|| payload.get("float_param"))
                        .and_then(|v| v.as_f64())
                        .unwrap_or(1.5) as f32;
                    let nid = fx.graph.add_node(kind, [620.0, 260.0], val, [0.0, val, 0.0]);
                    if let Some(em) = fx.emitters.first_mut() {
                        fx.graph.compile_into_emitter(em);
                    }
                    BridgeResponse::ok(json!({ "ok": true, "node_id": nid, "kind": kind.label(), "errors": fx.graph.validate() }))
                }
                "connect" => {
                    let g = payload.get("graph").unwrap_or(payload);
                    let from_node = g.get("from_node").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                    let from_port = g.get("from_port").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                    let to_node = g.get("to_node").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                    let to_port = g.get("to_port").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                    match fx.graph.connect(from_node, from_port, to_node, to_port) {
                        Ok(_) => BridgeResponse::ok(json!({ "ok": true, "links": fx.graph.links.len() })),
                        Err(e) => BridgeResponse::err(400, e),
                    }
                }
                _ => {
                    if let Some(em) = fx.emitters.first_mut() {
                        fx.graph.compile_into_emitter(em);
                    }
                    BridgeResponse::ok(json!({
                        "ok": true,
                        "nodes": fx.graph.nodes.len(),
                        "links": fx.graph.links.len(),
                        "errors": fx.graph.validate(),
                    }))
                }
            }
        }
        "preset" => {
            let op = payload.get("op").and_then(|v| v.as_str()).unwrap_or("list");
            if op == "load" {
                let Some(path) = payload.get("path").and_then(|v| v.as_str()) else {
                    return BridgeResponse::err(400, "Campo 'path' obrigatório para preset load");
                };
                match load_scultafx(Path::new(path)) {
                    Ok(file) => {
                        app.push_vfx_undo("MCP Load .scultafx");
                        apply_scultafx_to_system(file, &mut app.vfx, &app.scene);
                        app.settings.bloom_enabled = app.vfx.post.bloom_enabled;
                        app.vfx.seek(0.6, &app.scene);
                        app.show_home = false;
                        if let Ok(mut r) = app.renderer.lock() {
                            r.invalidate(false);
                        }
                        BridgeResponse::ok(json!({ "ok": true, "loaded": path, "effects": app.vfx.effects.len() }))
                    }
                    Err(e) => BridgeResponse::err(400, format!("{e}")),
                }
            } else {
                let list: Vec<Value> = VfxPreset::all()
                    .iter()
                    .map(|p| json!({ "id": p.id(), "label": p.title(), "category": p.category().label() }))
                    .collect();
                BridgeResponse::ok(json!({ "ok": true, "presets": list }))
            }
        }
        "play" => {
            app.vfx.enabled = true;
            app.vfx.playing = true;
            BridgeResponse::ok(json!({ "ok": true, "playing": true, "time": app.vfx.time }))
        }
        "pause" => {
            app.vfx.playing = false;
            BridgeResponse::ok(json!({ "ok": true, "playing": false, "time": app.vfx.time }))
        }
        "stop" => {
            app.vfx.playing = false;
            app.vfx.reset_all();
            if let Ok(mut r) = app.renderer.lock() {
                r.invalidate(false);
            }
            BridgeResponse::ok(json!({ "ok": true, "playing": false, "time": 0.0 }))
        }
        "seek" => {
            let t = payload.get("time").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
            app.vfx.playing = false;
            app.vfx.seek(t, &app.scene);
            if !app.scene.animations.is_empty() {
                app.anim_time = t;
                app.scene.evaluate_animation(app.active_clip, t);
            }
            if let Ok(mut r) = app.renderer.lock() {
                r.invalidate(true);
            }
            BridgeResponse::ok(json!({
                "ok": true,
                "time": app.vfx.time,
                "live_particles": app.vfx.live_particles_total,
            }))
        }
        "capture" => {
            if let Some(t) = payload.get("time").and_then(|v| v.as_f64()) {
                app.vfx.seek(t as f32, &app.scene);
            }
            let w = payload.get("width").and_then(|v| v.as_u64()).unwrap_or(1024) as u32;
            let h = payload.get("height").and_then(|v| v.as_u64()).unwrap_or(768) as u32;
            let transp = payload.get("transparent").and_then(|v| v.as_bool()).unwrap_or(false);
            let save_path = payload
                .get("save_path")
                .or_else(|| payload.get("path"))
                .and_then(|v| v.as_str());
            let mut p = app.render_params.clone();
            p.transparent_bg = transp;
            let res = app
                .renderer
                .lock()
                .map_err(|_| anyhow!("Lock renderer"))
                .and_then(|mut r| r.render_to_png_bytes(&mut app.scene, &app.camera, &app.settings, &p, Some(&mut app.vfx), w, h));
            match res {
                Ok(bytes) => {
                    if let Some(sp) = save_path {
                        if let Some(par) = Path::new(sp).parent() {
                            let _ = fs::create_dir_all(par);
                        }
                        let _ = fs::write(sp, &bytes);
                    }
                    let b64 = encode_base64(&bytes);
                    BridgeResponse::ok(json!({
                        "ok": true,
                        "mime": "image/png",
                        "width": w,
                        "height": h,
                        "time": app.vfx.time,
                        "live_particles": app.vfx.live_particles_total,
                        "saved_path": save_path,
                        "base64": b64,
                    }))
                }
                Err(e) => BridgeResponse::err(500, format!("{e}")),
            }
        }
        "diagnostics" => {
            let diag = app.renderer.lock().map(|r| r.diagnostics.clone()).unwrap_or_default();
            BridgeResponse::ok(json!({
                "ok": true,
                "vfx_enabled": app.vfx.enabled,
                "vfx_playing": app.vfx.playing,
                "vfx_time": app.vfx.time,
                "vfx_quality": app.vfx.quality.label(),
                "vfx_effects": app.vfx.effects.len(),
                "vfx_live_particles": diag.vfx_live_particles.max(app.vfx.live_particles_total),
                "vfx_draw_calls": diag.vfx_draw_calls,
                "vfx_gpu_compute_active": diag.vfx_gpu_compute_active,
                "gpu_vfx_ms": diag.gpu_vfx_ms,
                "gpu_bloom_ms": diag.gpu_bloom_ms,
                "gpu_post_ms": diag.gpu_post_ms,
                "gpu_total_ms": diag.gpu_total_ms,
                "fps": diag.fps,
                "fps_1pct_low": diag.fps_1pct_low,
                "p50_ms": diag.p50_ms,
                "p95_ms": diag.p95_ms,
                "p99_ms": diag.p99_ms,
                "ram_mb": diag.ram_mb,
                "shared_mem_mb": diag.shared_mem_mb,
            }))
        }
        "export" => {
            let Some(path) = payload.get("path").and_then(|v| v.as_str()) else {
                return BridgeResponse::err(400, "Campo 'path' obrigatório para vfx/export");
            };
            let fmt = payload
                .get("format")
                .and_then(|v| v.as_str())
                .unwrap_or_else(|| {
                    let low = path.to_lowercase();
                    if low.ends_with(".scultafx") {
                        "scultafx"
                    } else if low.ends_with(".glb") {
                        "glb"
                    } else if low.ends_with(".mp4") {
                        "mp4"
                    } else if low.ends_with(".json") {
                        "json"
                    } else {
                        "sprite_sheet"
                    }
                });
            let w = payload.get("width").and_then(|v| v.as_u64()).unwrap_or(512) as u32;
            let h = payload.get("height").and_then(|v| v.as_u64()).unwrap_or(512) as u32;
            let fps = payload.get("fps").and_then(|v| v.as_u64()).unwrap_or(24) as u32;
            let frames = payload.get("frames").and_then(|v| v.as_u64()).unwrap_or(16) as u32;
            match export_vfx_artifact(app, fmt, path, w, h, fps, frames) {
                Ok(info) => BridgeResponse::ok(info),
                Err(e) => BridgeResponse::err(500, format!("{e}")),
            }
        }
        other => BridgeResponse::err(404, format!("Subação VFX desconhecida: {other}")),
    }
}

pub fn export_vfx_artifact(
    app: &mut ScultaApp,
    fmt: &str,
    path: &str,
    width: u32,
    height: u32,
    fps: u32,
    frames: u32,
) -> Result<Value> {
    let f = fmt.to_lowercase();
    match f.as_str() {
        "scultafx" => {
            let file = ScultaFxFile::from_system(app.scene.name.clone(), app.scene.source_path.clone(), &app.vfx);
            save_scultafx(Path::new(path), &file)?;
            Ok(json!({ "ok": true, "format": "scultafx", "path": path, "effects": file.effects.len() }))
        }
        "json" => {
            export_vfx_json(Path::new(path), &app.vfx)?;
            Ok(json!({ "ok": true, "format": "json", "path": path }))
        }
        "glb" => {
            export_vfx_baked_glb(Path::new(path), &app.scene, &app.vfx)?;
            Ok(json!({
                "ok": true,
                "format": "glb",
                "path": path,
                "limitation": "GLB exporta geometria estática baked (ribbons e quads de partículas); shaders WGSL compute e bloom HDR permanecem exclusivos do .scultafx.",
            }))
        }
        "png_sequence" => {
            let out_dir = Path::new(path);
            fs::create_dir_all(out_dir)?;
            let imgs = capture_vfx_frames(app, width, height, fps, frames, true)?;
            for (i, im) in imgs.iter().enumerate() {
                im.save(out_dir.join(format!("vfx_{i:04}.png")))?;
            }
            Ok(json!({ "ok": true, "format": "png_sequence", "path": path, "frames": imgs.len(), "transparent": true }))
        }
        "sprite_sheet" | "flipbook" => {
            let cols = (frames as f32).sqrt().ceil().max(1.0) as u32;
            let imgs = capture_vfx_frames(app, width, height, fps, frames, true)?;
            let out = Path::new(path);
            pack_sprite_sheet_png(&imgs, cols, out)?;
            let rows = (imgs.len() as u32 + cols - 1) / cols;
            if f == "flipbook" {
                let meta_path = out.with_extension("flipbook.json");
                let meta = json!({
                    "cols": cols,
                    "rows": rows,
                    "frames": imgs.len(),
                    "frame_width": width,
                    "frame_height": height,
                    "fps": fps,
                });
                let _ = fs::write(&meta_path, serde_json::to_string_pretty(&meta)?);
            }
            Ok(json!({
                "ok": true,
                "format": f,
                "path": path,
                "cols": cols,
                "rows": rows,
                "frames": imgs.len(),
            }))
        }
        "mp4" => {
            let tmp_dir = std::env::temp_dir().join("sculta_vfx_mp4_frames");
            let _ = fs::remove_dir_all(&tmp_dir);
            fs::create_dir_all(&tmp_dir)?;
            let imgs = capture_vfx_frames(app, width, height, fps, frames, false)?;
            for (i, im) in imgs.iter().enumerate() {
                im.save(tmp_dir.join(format!("frame_{i:04}.png")))?;
            }
            if let Some(p) = Path::new(path).parent() {
                fs::create_dir_all(p)?;
            }
            let pattern = tmp_dir.join("frame_%04d.png");
            let out_cmd = std::process::Command::new("ffmpeg")
                .args([
                    "-y",
                    "-framerate",
                    &fps.max(12).to_string(),
                    "-i",
                    &pattern.to_string_lossy(),
                    "-c:v",
                    "libx264",
                    "-pix_fmt",
                    "yuv420p",
                    path,
                ])
                .output();
            match out_cmd {
                Ok(res) if res.status.success() => Ok(json!({
                    "ok": true,
                    "format": "mp4",
                    "path": path,
                    "frames": imgs.len(),
                    "fps": fps,
                })),
                Ok(res) => Err(anyhow!("ffmpeg falhou: {}", String::from_utf8_lossy(&res.stderr))),
                Err(e) => Err(anyhow!("ffmpeg não encontrado no PATH: {e}")),
            }
        }
        other => Err(anyhow!("Formato VFX não suportado: {other}")),
    }
}

fn capture_vfx_frames(
    app: &mut ScultaApp,
    width: u32,
    height: u32,
    fps: u32,
    frames: u32,
    transparent: bool,
) -> Result<Vec<image::RgbaImage>> {
    let n = frames.clamp(2, 240);
    let dt = 1.0 / (fps.clamp(12, 60) as f32);
    let was_playing = app.vfx.playing;
    let saved_time = app.vfx.time;
    app.vfx.playing = false;

    let mut params = app.render_params.clone();
    params.transparent_bg = transparent;
    let mut out = Vec::with_capacity(n as usize);
    for i in 0..n {
        let t = i as f32 * dt;
        app.vfx.seek(t, &app.scene);
        if !app.scene.animations.is_empty() {
            app.scene.evaluate_animation(app.active_clip, t);
        }
        let bytes = app
            .renderer
            .lock()
            .map_err(|_| anyhow!("Renderer lock"))?
            .render_to_png_bytes(&mut app.scene, &app.camera, &app.settings, &params, Some(&mut app.vfx), width, height)?;
        let img = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)?.to_rgba8();
        out.push(img);
    }

    app.vfx.seek(saved_time, &app.scene);
    app.vfx.playing = was_playing;
    Ok(out)
}
