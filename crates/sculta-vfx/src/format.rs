use crate::curves::ColorGradient;
use crate::presets::VfxPreset;
use crate::system::{VfxEffectInstance, VfxPostSettings, VfxQualityTier, VfxSystem};
use crate::trails::{build_ribbon_mesh, VfxTrailRuntime};
use anyhow::{anyhow, Result};
use glam::Vec3;
use sculta_core::{MeshData, Scene, SceneNode, Vertex};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

pub const SCULTAFX_FORMAT_VERSION: u32 = 1;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ScultaFxFile {
    pub format_version: u32,
    pub studio_version: String,
    pub name: String,
    pub target_model_hint: Option<String>,
    pub quality: VfxQualityTier,
    pub post: VfxPostSettings,
    pub effects: Vec<VfxEffectInstance>,
}

impl ScultaFxFile {
    pub fn from_system(name: impl Into<String>, model_hint: Option<String>, sys: &VfxSystem) -> Self {
        Self {
            format_version: SCULTAFX_FORMAT_VERSION,
            studio_version: "3.0.0".to_string(),
            name: name.into(),
            target_model_hint: model_hint,
            quality: sys.quality,
            post: sys.post.clone(),
            effects: sys.effects.clone(),
        }
    }
}

pub fn save_scultafx(path: &Path, file: &ScultaFxFile) -> Result<()> {
    if let Some(p) = path.parent() {
        fs::create_dir_all(p)?;
    }
    let json = serde_json::to_string_pretty(file)?;
    fs::write(path, json)?;
    Ok(())
}

pub fn load_scultafx(path: &Path) -> Result<ScultaFxFile> {
    let raw = fs::read_to_string(path)?;
    let mut parsed: ScultaFxFile = serde_json::from_str(&raw)?;
    if parsed.format_version > SCULTAFX_FORMAT_VERSION {
        return Err(anyhow!(
            "Versão .scultafx não suportada: {} (máx {})",
            parsed.format_version,
            SCULTAFX_FORMAT_VERSION
        ));
    }
    for fx in &mut parsed.effects {
        fx.sync_runtimes();
        fx.sim.reset(fx.seed, &fx.emitters);
    }
    Ok(parsed)
}

pub fn apply_scultafx_to_system(file: ScultaFxFile, sys: &mut VfxSystem, scene: &Scene) {
    sys.quality = file.quality;
    sys.post = file.post;
    sys.effects = file.effects;
    sys.live_particles_total = 0;
    for fx in &mut sys.effects {
        // Undo and rollback deserialize snapshots directly. A render may occur
        // before the next simulation tick, or while playback is paused.
        fx.sync_runtimes();
        sys.next_id = sys.next_id.max(fx.id.saturating_add(1));
        fx.sample_mesh_surfaces(scene);
        fx.sim.reset(fx.seed, &fx.emitters);
    }
    sys.selected_effect = if sys.effects.is_empty() { None } else { Some(0) };
}

pub fn export_vfx_json(path: &Path, sys: &VfxSystem) -> Result<()> {
    if let Some(p) = path.parent() {
        fs::create_dir_all(p)?;
    }
    let payload = serde_json::json!({
        "format": "sculta-vfx-data-v1",
        "time": sys.time,
        "quality": sys.quality,
        "post": sys.post,
        "live_particles": sys.live_particles_total,
        "effects": sys.effects,
    });
    fs::write(path, serde_json::to_string_pretty(&payload)?)?;
    Ok(())
}

/// Packs a sequence of RGBA images into an evenly spaced sprite sheet / flipbook PNG grid.
pub fn pack_sprite_sheet_png(frames: &[image::RgbaImage], cols: u32, out_path: &Path) -> Result<()> {
    if frames.is_empty() {
        return Err(anyhow!("Nenhum quadro para gerar sprite sheet"));
    }
    let fw = frames[0].width();
    let fh = frames[0].height();
    let cols = cols.clamp(1, frames.len() as u32);
    let rows = ((frames.len() as u32) + cols - 1) / cols;
    let mut sheet = image::RgbaImage::new(fw * cols, fh * rows);
    for (idx, frame) in frames.iter().enumerate() {
        let cx = (idx as u32) % cols;
        let cy = (idx as u32) / cols;
        image::imageops::overlay(&mut sheet, frame, (cx * fw) as i64, (cy * fh) as i64);
    }
    if let Some(p) = out_path.parent() {
        fs::create_dir_all(p)?;
    }
    sheet.save(out_path)?;
    Ok(())
}

/// Bakes VFX trails, ribbons, and particle proxy quads into a standalone standard GLB scene.
/// Honest note: glTF/GLB does not natively support WGSL compute shaders or custom HDR bloom materials,
/// so geometry & emissive proxy materials are baked deterministically at current simulation state.
pub fn export_vfx_baked_glb(path: &Path, scene: &Scene, sys: &VfxSystem) -> Result<()> {
    let mut baked = Scene::default();
    baked.name = format!("{}_VFX_Baked", scene.name);

    for fx in &sys.effects {
        if !fx.enabled || fx.muted {
            continue;
        }
        // Bake ribbons/trails into static mesh primitives
        for (ti, tr) in fx.trails.iter().enumerate() {
            let mut rverts = Vec::new();
            let mut rinds = Vec::new();
            let mut rt = fx.trail_runtimes.get(ti).cloned().unwrap_or_else(VfxTrailRuntime::default);
            build_ribbon_mesh(
                tr,
                &mut rt,
                Vec3::ZERO,
                None,
                Vec3::new(0.0, 2.0, 4.0),
                sys.time,
                fx.seed,
                &mut rverts,
                &mut rinds,
            );
            if rverts.is_empty() || rinds.is_empty() {
                continue;
            }
            let mat_idx = baked.materials.len();
            let c = tr.color_gradient.sample(0.2);
            baked.materials.push(sculta_core::MaterialData {
                name: format!("VFX_{}_{}", fx.name, tr.name),
                base_color: c,
                emissive: [c[0] * tr.emissive_hdr, c[1] * tr.emissive_hdr, c[2] * tr.emissive_hdr],
                roughness: 0.25,
                metallic: 0.0,
                alpha_mode: sculta_core::AlphaMode::Blend,
                double_sided: true,
                ..Default::default()
            });

            let mesh_idx = baked.meshes.len();
            let verts: Vec<Vertex> = rverts
                .iter()
                .map(|rv| Vertex {
                    pos: rv.pos,
                    normal: rv.normal,
                    uv: rv.uv,
                    tangent: [1.0, 0.0, 0.0, 1.0],
                    joints: [0; 4],
                    weights: [1.0, 0.0, 0.0, 0.0],
                })
                .collect();
            let mut mesh = MeshData {
                name: tr.name.clone(),
                vertices: verts,
                indices: rinds,
                edge_indices: Vec::new(),
                lod_indices: Vec::new(),
                material_idx: Some(mat_idx),
                aabb: sculta_core::Aabb::empty(),
                morph_targets: Vec::new(),
                morph_weights: Vec::new(),
                smooth_shaded: true,
                dirty: true,
                geometry_version: 1,
                geometry_hash: 1,
            };
            mesh.recompute_aabb();
            baked.meshes.push(mesh);

            let nid = baked.nodes.len();
            baked.nodes.push(SceneNode {
                id: nid,
                name: format!("VFX_{}_{}", fx.name, tr.name),
                parent: None,
                children: Vec::new(),
                primitives: vec![mesh_idx],
                translation: Vec3::ZERO,
                rotation: glam::Quat::IDENTITY,
                scale: Vec3::ONE,
                world_matrix: glam::Mat4::IDENTITY,
                skin_idx: None,
                visible: true,
                aabb_world: baked.meshes[mesh_idx].aabb,
            });
            baked.root_nodes.push(nid);
        }

        // Bake living particles as oriented proxy quads
        for (ei, st) in fx.sim.emitters.iter().enumerate() {
            let mut pverts = Vec::new();
            let mut pinds = Vec::new();
            let cfg = &fx.emitters[ei];
            let c = cfg.color_over_life.sample(0.25);
            for p in &st.particles {
                if !p.alive {
                    continue;
                }
                let half = (p.size * 0.5).max(0.01);
                let cx = p.pos[0];
                let cy = p.pos[1];
                let cz = p.pos[2];
                let b = pverts.len() as u32;
                let pts = [
                    [cx - half, cy - half, cz],
                    [cx + half, cy - half, cz],
                    [cx + half, cy + half, cz],
                    [cx - half, cy + half, cz],
                ];
                let uvs = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
                for k in 0..4 {
                    pverts.push(Vertex {
                        pos: pts[k],
                        normal: [0.0, 0.0, 1.0],
                        uv: uvs[k],
                        tangent: [1.0, 0.0, 0.0, 1.0],
                        joints: [0; 4],
                        weights: [1.0, 0.0, 0.0, 0.0],
                    });
                }
                pinds.extend_from_slice(&[b, b + 1, b + 2, b, b + 2, b + 3]);
            }
            if pverts.is_empty() {
                continue;
            }
            let mat_idx = baked.materials.len();
            baked.materials.push(sculta_core::MaterialData {
                name: format!("VFX_Particles_{ei}"),
                base_color: c,
                emissive: [c[0] * cfg.material.emissive_hdr, c[1] * cfg.material.emissive_hdr, c[2] * cfg.material.emissive_hdr],
                roughness: 0.4,
                alpha_mode: sculta_core::AlphaMode::Blend,
                double_sided: true,
                ..Default::default()
            });
            let mesh_idx = baked.meshes.len();
            let mut mesh = MeshData {
                name: cfg.name.clone(),
                vertices: pverts,
                indices: pinds,
                edge_indices: Vec::new(),
                lod_indices: Vec::new(),
                material_idx: Some(mat_idx),
                aabb: sculta_core::Aabb::empty(),
                morph_targets: Vec::new(),
                morph_weights: Vec::new(),
                smooth_shaded: true,
                dirty: true,
                geometry_version: 1,
                geometry_hash: 1,
            };
            mesh.recompute_aabb();
            baked.meshes.push(mesh);
            let nid = baked.nodes.len();
            baked.nodes.push(SceneNode {
                id: nid,
                name: format!("VFX_{}_{}", fx.name, cfg.name),
                parent: None,
                children: Vec::new(),
                primitives: vec![mesh_idx],
                translation: Vec3::ZERO,
                rotation: glam::Quat::IDENTITY,
                scale: Vec3::ONE,
                world_matrix: glam::Mat4::IDENTITY,
                skin_idx: None,
                visible: true,
                aabb_world: baked.meshes[mesh_idx].aabb,
            });
            baked.root_nodes.push(nid);
        }
    }
    baked.update_world_transforms();
    if let Some(p) = path.parent() {
        fs::create_dir_all(p)?;
    }
    let _ = ColorGradient::default();
    let _ = VfxPreset::BlueEnergyAura;
    sculta_core::export_glb(&baked, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::VfxAttachTarget;

    #[test]
    fn paused_history_restore_is_renderable_before_first_tick() {
        let scene = Scene::default();
        let mut sys = VfxSystem::default();
        sys.playing = false;
        let empty = ScultaFxFile::from_system("empty", None, &sys);
        sys.add_preset(None, VfxPreset::CosmicEnergy, VfxAttachTarget::Global, 42, &scene);
        let saved = serde_json::to_string(&ScultaFxFile::from_system("test", None, &sys)).unwrap();
        sys.live_particles_total = 100;
        apply_scultafx_to_system(empty, &mut sys, &scene);
        assert_eq!(sys.selected_effect, None);
        assert_eq!(sys.live_particles_total, 0);
        let restored = serde_json::from_str(&saved).unwrap();
        apply_scultafx_to_system(restored, &mut sys, &scene);
        let fx = &sys.effects[sys.selected_effect.unwrap()];
        assert!(!sys.playing);
        assert!(!fx.trails.is_empty());
        assert_eq!(fx.trail_runtimes.len(), fx.trails.len());
        assert_eq!(fx.sim.emitters.len(), fx.emitters.len());
        assert!(sys.next_id > fx.id);
    }
}
