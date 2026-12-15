use crate::curves::ColorGradient;
use crate::material::{VfxBlendMode, VfxMaterial, VfxTextureKind};
use crate::particle::VfxRibbonVertex;
use crate::timeline::VfxAttachTarget;
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum VfxRibbonKind {
    MotionTrail,
    EnergyRibbon,
    ElectricBeam,
    ShockwaveRing,
    EnergySpiral,
    EnergyTentacle,
    MagicArc,
    MagicCircleMesh,
    PortalDisc,
    SpeedLinesShell,
    ImpactFrameBurst,
}

impl Default for VfxRibbonKind {
    fn default() -> Self {
        Self::EnergyRibbon
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VfxTrailConfig {
    pub name: String,
    pub enabled: bool,
    pub kind: VfxRibbonKind,
    pub attach_target: VfxAttachTarget,
    pub end_target: Option<VfxAttachTarget>,
    pub local_offset: [f32; 3],
    pub end_offset: [f32; 3],
    pub width: f32,
    pub length: f32,
    pub radius: f32,
    pub duration: f32,
    pub subdivisions: u32,
    pub branches: u32,
    pub smoothing: f32,
    pub curvature: f32,
    pub noise_amp: f32,
    pub noise_freq: f32,
    pub flicker_hz: f32,
    pub spiral_turns: f32,
    pub arc_degrees: f32,
    pub emissive_hdr: f32,
    pub uv_scroll_speed: [f32; 2],
    pub uv_repeat: f32,
    pub color_gradient: ColorGradient,
    pub blend: VfxBlendMode,
    pub texture: VfxTextureKind,
    pub distortion_strength: f32,
    pub dissolve_amount: f32,
    pub tilt_deg: [f32; 3],
}

impl Default for VfxTrailConfig {
    fn default() -> Self {
        Self {
            name: "Energy Ribbon".to_string(),
            enabled: true,
            kind: VfxRibbonKind::EnergyRibbon,
            attach_target: VfxAttachTarget::Global,
            end_target: None,
            local_offset: [0.0, 0.8, 0.0],
            end_offset: [0.0, 2.0, 0.0],
            width: 0.16,
            length: 1.6,
            radius: 1.1,
            duration: 0.65,
            subdivisions: 28,
            branches: 2,
            smoothing: 0.6,
            curvature: 0.4,
            noise_amp: 0.18,
            noise_freq: 3.2,
            flicker_hz: 18.0,
            spiral_turns: 2.5,
            arc_degrees: 165.0,
            emissive_hdr: 2.8,
            uv_scroll_speed: [1.8, 0.0],
            uv_repeat: 2.0,
            color_gradient: ColorGradient::from_two([0.35, 0.85, 1.0, 1.0], [0.1, 0.35, 1.0, 0.0]),
            blend: VfxBlendMode::Additive,
            texture: VfxTextureKind::EnergyNoise,
            distortion_strength: 0.0,
            dissolve_amount: 0.0,
            tilt_deg: [0.0, 0.0, 0.0],
        }
    }
}

impl VfxTrailConfig {
    pub fn to_material(&self) -> VfxMaterial {
        VfxMaterial {
            blend: self.blend,
            texture: self.texture,
            emissive_hdr: self.emissive_hdr,
            uv_scroll: self.uv_scroll_speed,
            distortion_strength: self.distortion_strength,
            dissolve_amount: self.dissolve_amount,
            noise_scale: self.noise_freq,
            ..Default::default()
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct VfxTrailSample {
    pub pos: Vec3,
    pub up: Vec3,
    pub time: f32,
}

#[derive(Clone, Debug, Default)]
pub struct VfxTrailRuntime {
    pub history: VecDeque<VfxTrailSample>,
}

impl VfxTrailRuntime {
    pub fn push_point(&mut self, pos: Vec3, up: Vec3, time: f32, duration: f32) {
        if let Some(back) = self.history.back() {
            if back.pos.distance(pos) < 0.015 && (time - back.time).abs() < 0.02 {
                return;
            }
        }
        self.history.push_back(VfxTrailSample { pos, up, time });
        let cutoff = time - duration.max(0.05);
        while self.history.len() > 2 && self.history.front().map_or(false, |s| s.time < cutoff) {
            self.history.pop_front();
        }
        while self.history.len() > 96 {
            self.history.pop_front();
        }
    }

    pub fn clear(&mut self) {
        self.history.clear();
    }
}

fn hash_f32(seed: u32) -> f32 {
    let mut x = seed.wrapping_mul(0x9E37_79B9);
    x ^= x >> 16;
    x = x.wrapping_mul(0x85EB_CA6B);
    x ^= x >> 13;
    (x & 0xFFFF) as f32 / 65535.0
}

fn smooth_noise(x: f32, seed: u32) -> f32 {
    let i = x.floor() as i32;
    let f = x - x.floor();
    let u = f * f * (3.0 - 2.0 * f);
    let a = hash_f32((i as u32).wrapping_add(seed)) * 2.0 - 1.0;
    let b = hash_f32(((i + 1) as u32).wrapping_add(seed)) * 2.0 - 1.0;
    a + (b - a) * u
}

/// Builds indexed triangle geometry for any procedural ribbon/beam/lightning/ring/portal/speedline layer.
pub fn build_ribbon_mesh(
    cfg: &VfxTrailConfig,
    runtime: &mut VfxTrailRuntime,
    anchor_world: Vec3,
    end_world: Option<Vec3>,
    cam_eye: Vec3,
    sim_time: f32,
    seed: u64,
    out_verts: &mut Vec<VfxRibbonVertex>,
    out_indices: &mut Vec<u32>,
) {
    if !cfg.enabled {
        return;
    }
    let rot = glam::Quat::from_euler(
        glam::EulerRot::XYZ,
        cfg.tilt_deg[0].to_radians(),
        cfg.tilt_deg[1].to_radians(),
        cfg.tilt_deg[2].to_radians(),
    );
    let center = anchor_world + rot * Vec3::from_array(cfg.local_offset);
    let segs = cfg.subdivisions.clamp(4, 96) as usize;
    let seed32 = (seed as u32).wrapping_add(1337);

    match cfg.kind {
        VfxRibbonKind::MotionTrail => {
            runtime.push_point(center, Vec3::Y, sim_time, cfg.duration);
            if runtime.history.len() < 2 {
                return;
            }
            let pts: Vec<Vec3> = runtime.history.iter().map(|s| s.pos).collect();
            emit_polyline_ribbon(cfg, &pts, cam_eye, sim_time, out_verts, out_indices, 1.0);
        }
        VfxRibbonKind::ElectricBeam => {
            let p1 = end_world.unwrap_or_else(|| center + rot * Vec3::from_array(cfg.end_offset));
            let tick = (sim_time * cfg.flicker_hz.max(1.0)).floor() as u32;
            let main_pts = build_lightning_chain(center, p1, segs, cfg.noise_amp, seed32 ^ tick, 0);
            let flicker = 0.72 + 0.28 * hash_f32(tick ^ seed32);
            emit_polyline_ribbon(cfg, &main_pts, cam_eye, sim_time, out_verts, out_indices, flicker);

            // Recursive procedural branches
            for br in 0..cfg.branches.min(6) {
                let pick = ((br as usize + 1) * main_pts.len()) / (cfg.branches as usize + 1).max(2);
                if let Some(&branch_origin) = main_pts.get(pick.min(main_pts.len() - 1)) {
                    let bseed = seed32 ^ tick.wrapping_mul(31) ^ (br * 97);
                    let dir = Vec3::new(
                        hash_f32(bseed + 1) * 2.0 - 1.0,
                        hash_f32(bseed + 2) * 2.0 - 0.6,
                        hash_f32(bseed + 3) * 2.0 - 1.0,
                    )
                    .normalize_or(Vec3::X);
                    let branch_len = center.distance(p1).max(0.4) * (0.28 + 0.22 * hash_f32(bseed + 4));
                    let b_pts = build_lightning_chain(
                        branch_origin,
                        branch_origin + dir * branch_len,
                        (segs / 2).max(5),
                        cfg.noise_amp * 0.75,
                        bseed,
                        1,
                    );
                    let mut sub_cfg = cfg.clone();
                    sub_cfg.width *= 0.48;
                    emit_polyline_ribbon(&sub_cfg, &b_pts, cam_eye, sim_time, out_verts, out_indices, flicker * 0.85);
                }
            }
        }
        VfxRibbonKind::EnergyRibbon | VfxRibbonKind::EnergySpiral | VfxRibbonKind::EnergyTentacle => {
            let mut pts = Vec::with_capacity(segs + 1);
            for i in 0..=segs {
                let u = i as f32 / segs as f32;
                let phase = u * cfg.spiral_turns * std::f32::consts::TAU + sim_time * (2.5 + cfg.curvature * 2.0);
                let taper = match cfg.kind {
                    VfxRibbonKind::EnergyTentacle => 1.0 - u * 0.7,
                    VfxRibbonKind::EnergySpiral => 0.35 + 0.65 * (u * std::f32::consts::PI).sin(),
                    _ => 1.0,
                };
                let r = cfg.radius * taper
                    + smooth_noise(u * cfg.noise_freq + sim_time * 2.0, seed32) * cfg.noise_amp;
                let y = match cfg.kind {
                    VfxRibbonKind::EnergyTentacle => {
                        u * cfg.length + smooth_noise(u * 4.0 + sim_time * 3.0, seed32 + 19) * cfg.noise_amp * 0.6
                    }
                    VfxRibbonKind::EnergySpiral => (u - 0.2) * cfg.length,
                    _ => (u * cfg.length) * 0.45 + (phase * 0.5).sin() * cfg.curvature * 0.25,
                };
                let local = Vec3::new(phase.cos() * r, y, phase.sin() * r);
                pts.push(center + rot * local);
            }
            emit_polyline_ribbon(cfg, &pts, cam_eye, sim_time, out_verts, out_indices, 1.0);
        }
        VfxRibbonKind::MagicArc => {
            let mut pts = Vec::with_capacity(segs + 1);
            let arc_rad = cfg.arc_degrees.to_radians();
            let start_ang = sim_time * 2.6 - arc_rad * 0.5;
            for i in 0..=segs {
                let u = i as f32 / segs as f32;
                let ang = start_ang + u * arc_rad;
                let r = cfg.radius + smooth_noise(u * cfg.noise_freq + sim_time * 4.0, seed32) * cfg.noise_amp;
                let lift = (u * std::f32::consts::PI).sin() * cfg.curvature * 0.45;
                pts.push(center + rot * Vec3::new(ang.cos() * r, lift, ang.sin() * r));
            }
            emit_polyline_ribbon(cfg, &pts, cam_eye, sim_time, out_verts, out_indices, 1.0);
        }
        VfxRibbonKind::ShockwaveRing => {
            let cycle = (sim_time / cfg.duration.max(0.25)).fract();
            let ease_out = 1.0 - (1.0 - cycle).powi(3);
            let r = (0.12 + ease_out * cfg.radius).max(0.05);
            let fade = (1.0 - cycle).powf(0.8);
            emit_ring_annulus(cfg, center, rot, r, cfg.width * (0.6 + 0.8 * fade), segs, fade, sim_time, out_verts, out_indices);
        }
        VfxRibbonKind::MagicCircleMesh | VfxRibbonKind::PortalDisc => {
            let pulse = 1.0 + 0.04 * (sim_time * 3.5).sin();
            let r = cfg.radius * pulse;
            let spin = glam::Quat::from_rotation_y(sim_time * 0.85) * rot;
            emit_flat_disc(cfg, center, spin, r, 1.0, sim_time, out_verts, out_indices);
        }
        VfxRibbonKind::SpeedLinesShell | VfxRibbonKind::ImpactFrameBurst => {
            let count = cfg.subdivisions.clamp(8, 36);
            let tick = (sim_time * cfg.flicker_hz.max(8.0)).floor() as u32;
            for i in 0..count {
                let ang = (i as f32 / count as f32) * std::f32::consts::TAU + hash_f32(seed32 ^ tick ^ i) * 0.14;
                let inner = cfg.radius * (0.45 + 0.25 * hash_f32(seed32 + i * 7 + tick));
                let outer = inner + cfg.length * (0.7 + 0.5 * hash_f32(seed32 + i * 13 + tick));
                let dir = rot * Vec3::new(ang.cos(), (hash_f32(i + tick) - 0.5) * 0.35, ang.sin()).normalize();
                let p0 = center + dir * inner;
                let p1 = center + dir * outer;
                emit_polyline_ribbon(cfg, &[p0, p1], cam_eye, sim_time, out_verts, out_indices, 1.0);
            }
        }
    }
}

fn build_lightning_chain(
    start: Vec3,
    end: Vec3,
    segs: usize,
    amp: f32,
    seed: u32,
    depth: u32,
) -> Vec<Vec3> {
    let mut pts = Vec::with_capacity(segs + 1);
    let dir = (end - start).normalize_or(Vec3::Y);
    let side_a = dir.cross(Vec3::Y).normalize_or(Vec3::X);
    let side_b = dir.cross(side_a).normalize_or(Vec3::Z);
    for i in 0..=segs {
        let u = i as f32 / segs as f32;
        let base = start.lerp(end, u);
        let env = (u * std::f32::consts::PI).sin();
        let j1 = (hash_f32(seed.wrapping_add((i as u32) * 19 + depth * 101)) * 2.0 - 1.0) * amp * env;
        let j2 = (hash_f32(seed.wrapping_add((i as u32) * 37 + depth * 211)) * 2.0 - 1.0) * amp * env;
        pts.push(base + side_a * j1 + side_b * j2);
    }
    pts
}

fn emit_polyline_ribbon(
    cfg: &VfxTrailConfig,
    pts: &[Vec3],
    cam_eye: Vec3,
    sim_time: f32,
    out_verts: &mut Vec<VfxRibbonVertex>,
    out_indices: &mut Vec<u32>,
    alpha_scale: f32,
) {
    if pts.len() < 2 {
        return;
    }
    let base_v = out_verts.len() as u32;
    let n = pts.len();
    for (i, &p) in pts.iter().enumerate() {
        let u = i as f32 / (n - 1) as f32;
        let tangent = if i == 0 {
            (pts[1] - pts[0]).normalize_or(Vec3::Y)
        } else if i + 1 == n {
            (pts[n - 1] - pts[n - 2]).normalize_or(Vec3::Y)
        } else {
            (pts[i + 1] - pts[i - 1]).normalize_or(Vec3::Y)
        };
        let to_cam = (cam_eye - p).normalize_or(Vec3::Z);
        let side = tangent.cross(to_cam).normalize_or(Vec3::X);
        let taper = (u * std::f32::consts::PI).sin().max(0.08);
        let half_w = cfg.width * 0.5 * taper;
        let mut col = cfg.color_gradient.sample(u);
        col[3] *= alpha_scale;

        let scroll_u = u * cfg.uv_repeat - sim_time * cfg.uv_scroll_speed[0];
        let v_shift = sim_time * cfg.uv_scroll_speed[1];
        let p_l = p - side * half_w;
        let p_r = p + side * half_w;
        out_verts.push(VfxRibbonVertex {
            pos: p_l.to_array(),
            normal: to_cam.to_array(),
            uv: [scroll_u, 0.0 + v_shift],
            color: col,
            aux: [u, u, cfg.distortion_strength, cfg.emissive_hdr],
        });
        out_verts.push(VfxRibbonVertex {
            pos: p_r.to_array(),
            normal: to_cam.to_array(),
            uv: [scroll_u, 1.0 + v_shift],
            color: col,
            aux: [u, u, cfg.distortion_strength, cfg.emissive_hdr],
        });
    }
    for i in 0..(n as u32 - 1) {
        let a = base_v + i * 2;
        let b = a + 1;
        let c = a + 2;
        let d = a + 3;
        out_indices.extend_from_slice(&[a, b, c, b, d, c]);
    }
}

fn emit_ring_annulus(
    cfg: &VfxTrailConfig,
    center: Vec3,
    rot: glam::Quat,
    radius: f32,
    band_width: f32,
    segs: usize,
    alpha_scale: f32,
    sim_time: f32,
    out_verts: &mut Vec<VfxRibbonVertex>,
    out_indices: &mut Vec<u32>,
) {
    let base_v = out_verts.len() as u32;
    let r_in = (radius - band_width * 0.5).max(0.01);
    let r_out = radius + band_width * 0.5;
    let n_vec = (rot * Vec3::Y).to_array();
    let col_base = cfg.color_gradient.sample(0.25);
    let col = [col_base[0], col_base[1], col_base[2], col_base[3] * alpha_scale];
    for i in 0..=segs {
        let u = i as f32 / segs as f32;
        let ang = u * std::f32::consts::TAU;
        let dir = Vec3::new(ang.cos(), 0.0, ang.sin());
        let pi = center + rot * (dir * r_in);
        let po = center + rot * (dir * r_out);
        let scroll = u * cfg.uv_repeat - sim_time * cfg.uv_scroll_speed[0];
        out_verts.push(VfxRibbonVertex {
            pos: pi.to_array(),
            normal: n_vec,
            uv: [scroll, 0.0],
            color: col,
            aux: [0.2, u, cfg.distortion_strength, cfg.emissive_hdr],
        });
        out_verts.push(VfxRibbonVertex {
            pos: po.to_array(),
            normal: n_vec,
            uv: [scroll, 1.0],
            color: col,
            aux: [0.8, u, cfg.distortion_strength, cfg.emissive_hdr],
        });
    }
    for i in 0..segs as u32 {
        let a = base_v + i * 2;
        let b = a + 1;
        let c = a + 2;
        let d = a + 3;
        out_indices.extend_from_slice(&[a, b, c, b, d, c]);
    }
}

fn emit_flat_disc(
    cfg: &VfxTrailConfig,
    center: Vec3,
    rot: glam::Quat,
    radius: f32,
    alpha_scale: f32,
    _sim_time: f32,
    out_verts: &mut Vec<VfxRibbonVertex>,
    out_indices: &mut Vec<u32>,
) {
    let base_v = out_verts.len() as u32;
    let n_vec = (rot * Vec3::Y).to_array();
    let col_base = cfg.color_gradient.sample(0.15);
    let col = [col_base[0], col_base[1], col_base[2], col_base[3] * alpha_scale];
    let corners = [
        (Vec3::new(-radius, 0.0, -radius), [0.0, 0.0]),
        (Vec3::new(radius, 0.0, -radius), [1.0, 0.0]),
        (Vec3::new(radius, 0.0, radius), [1.0, 1.0]),
        (Vec3::new(-radius, 0.0, radius), [0.0, 1.0]),
    ];
    for (p, uv) in corners {
        out_verts.push(VfxRibbonVertex {
            pos: (center + rot * p).to_array(),
            normal: n_vec,
            uv,
            color: col,
            aux: [0.5, 0.5, cfg.distortion_strength, cfg.emissive_hdr],
        });
    }
    out_indices.extend_from_slice(&[base_v, base_v + 1, base_v + 2, base_v, base_v + 2, base_v + 3]);
}
