use crate::emitter::{EmissionShape, VfxEmitter};
use crate::graph::VfxGraph;
use crate::material::{VfxBlendMode, VfxMaterial, VfxTextureKind};
use crate::presets::VfxPreset;
use crate::simulation::VfxSimulation;
use crate::timeline::{resolve_attachment_transform, VfxAttachTarget, VfxEventKind, VfxTimeline};
use crate::trails::{VfxRibbonKind, VfxTrailConfig, VfxTrailRuntime};
use sculta_core::{Aabb, Scene};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum VfxQualityTier {
    Economico,
    Equilibrado,
    Alto,
    Ultra,
}

impl Default for VfxQualityTier {
    fn default() -> Self {
        Self::Equilibrado
    }
}

impl VfxQualityTier {
    pub fn all() -> &'static [Self] {
        &[Self::Economico, Self::Equilibrado, Self::Alto, Self::Ultra]
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Economico => "Econômico (2k)",
            Self::Equilibrado => "Equilibrado (10k)",
            Self::Alto => "Alto (30k)",
            Self::Ultra => "Ultra (100k)",
        }
    }

    pub fn max_total_particles(&self) -> usize {
        match self {
            Self::Economico => 2_000,
            Self::Equilibrado => 10_000,
            Self::Alto => 30_000,
            Self::Ultra => 100_000,
        }
    }

    pub fn budget_scale(&self) -> f32 {
        match self {
            Self::Economico => 0.35,
            Self::Equilibrado => 0.75,
            Self::Alto => 1.0,
            Self::Ultra => 1.5,
        }
    }

    pub fn screen_overdraw_cap(&self) -> f32 {
        match self {
            Self::Economico => 0.35,
            Self::Equilibrado => 0.55,
            Self::Alto => 0.85,
            Self::Ultra => 1.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VfxPostSettings {
    pub bloom_enabled: bool,
    pub bloom_intensity: f32,
    pub bloom_threshold: f32,
    pub bloom_soft_knee: f32,
    pub bloom_half_res: bool,
    pub exposure: f32,
    pub contrast: f32,
    pub saturation: f32,
    pub temperature: f32,
    pub vignette_intensity: f32,
    pub chromatic_aberration: f32,
    pub motion_blur_strength: f32,
    pub distortion_enabled: bool,
    pub tonemap_enabled: bool,
}

impl Default for VfxPostSettings {
    fn default() -> Self {
        Self {
            bloom_enabled: true,
            bloom_intensity: 0.42,
            bloom_threshold: 0.92,
            bloom_soft_knee: 0.35,
            bloom_half_res: true,
            exposure: 1.0,
            contrast: 1.04,
            saturation: 1.08,
            temperature: 0.0,
            vignette_intensity: 0.14,
            chromatic_aberration: 0.0012,
            motion_blur_strength: 0.0,
            distortion_enabled: true,
            tonemap_enabled: true,
        }
    }
}

#[derive(Clone, Debug)]
pub struct VfxAfterimageGhost {
    pub pos: [f32; 3],
    pub scale: [f32; 3],
    pub color: [f32; 4],
    pub age: f32,
    pub lifetime: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VfxEffectInstance {
    pub id: u64,
    pub name: String,
    pub preset_id: Option<String>,
    pub enabled: bool,
    pub solo: bool,
    pub muted: bool,
    pub loop_playback: bool,
    pub seed: u64,
    pub intensity: f32,
    pub global_scale: f32,
    pub attach_target: VfxAttachTarget,
    pub emitters: Vec<VfxEmitter>,
    pub trails: Vec<VfxTrailConfig>,
    pub timeline: VfxTimeline,
    pub graph: VfxGraph,
    pub material_override: Option<VfxMaterial>,
    pub afterimage_enabled: bool,
    pub afterimage_color: [f32; 4],
    pub dissolve_target_mesh: f32,
    pub use_gpu_compute: bool,
    #[serde(skip)]
    pub sim: VfxSimulation,
    #[serde(skip)]
    pub trail_runtimes: Vec<VfxTrailRuntime>,
    #[serde(skip)]
    pub afterimages: Vec<VfxAfterimageGhost>,
    #[serde(skip)]
    pub afterimage_accum: f32,
    #[serde(skip)]
    pub last_event_time: f32,
    #[serde(skip)]
    pub bounds_world: Aabb,
    #[serde(skip)]
    pub suspended_hidden: bool,
    #[serde(skip)]
    pub suspended_elapsed: f32,
    #[serde(skip)]
    pub version: u64,
}

impl VfxEffectInstance {
    pub fn from_preset(id: u64, name: Option<String>, preset: VfxPreset, target: VfxAttachTarget, seed: u64) -> Self {
        let mut bp = preset.build();
        for e in &mut bp.emitters {
            if matches!(e.attach_target, VfxAttachTarget::Global) {
                e.attach_target = target.clone();
            }
        }
        for t in &mut bp.trails {
            if matches!(t.attach_target, VfxAttachTarget::Global) {
                t.attach_target = target.clone();
            }
        }
        let trail_count = bp.trails.len();
        let mut sim = VfxSimulation::default();
        sim.reset(seed, &bp.emitters);
        Self {
            id,
            name: name.unwrap_or(bp.name),
            preset_id: Some(preset.id().to_string()),
            enabled: true,
            solo: false,
            muted: false,
            loop_playback: bp.timeline.looping,
            seed: seed.max(1),
            intensity: 1.0,
            global_scale: 1.0,
            attach_target: target,
            emitters: bp.emitters,
            trails: bp.trails,
            timeline: bp.timeline,
            graph: bp.graph,
            material_override: None,
            afterimage_enabled: bp.afterimage_enabled,
            afterimage_color: bp.afterimage_color,
            dissolve_target_mesh: bp.dissolve_target_mesh,
            use_gpu_compute: true,
            sim,
            trail_runtimes: vec![VfxTrailRuntime::default(); trail_count],
            afterimages: Vec::new(),
            afterimage_accum: 0.0,
            last_event_time: -0.01,
            bounds_world: Aabb::empty(),
            suspended_hidden: false,
            suspended_elapsed: 0.0,
            version: 1,
        }
    }

    pub fn sync_runtimes(&mut self) {
        self.trail_runtimes.resize_with(self.trails.len(), VfxTrailRuntime::default);
        self.sim.ensure_emitter_count(self.seed, &self.emitters);
        self.version = self.version.wrapping_add(1);
    }

    pub fn sample_mesh_surfaces(&mut self, scene: &Scene) {
        for e in &mut self.emitters {
            if let EmissionShape::MeshSurface { node_name } = &e.shape {
                e.surface_samples.clear();
                let target_node = if node_name.is_empty() {
                    match &e.attach_target {
                        VfxAttachTarget::Node(n) | VfxAttachTarget::Surface { node: n } => Some(n.as_str()),
                        _ => None,
                    }
                } else {
                    Some(node_name.as_str())
                };
                for n in &scene.nodes {
                    if let Some(tn) = target_node {
                        if !n.name.eq_ignore_ascii_case(tn) {
                            continue;
                        }
                    }
                    for &pi in &n.primitives {
                        if let Some(m) = scene.meshes.get(pi) {
                            let step = (m.vertices.len() / 256).max(1);
                            for v in m.vertices.iter().step_by(step) {
                                e.surface_samples.push((v.pos, v.normal));
                            }
                        }
                    }
                    if e.surface_samples.len() >= 512 {
                        break;
                    }
                }
            }
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VfxSystem {
    pub enabled: bool,
    pub playing: bool,
    pub looping: bool,
    pub time: f32,
    pub speed: f32,
    pub quality: VfxQualityTier,
    pub post: VfxPostSettings,
    pub effects: Vec<VfxEffectInstance>,
    pub selected_effect: Option<usize>,
    pub next_id: u64,
    pub isolated_preview: bool,
    #[serde(skip)]
    pub gpu_compute_active: bool,
    #[serde(skip)]
    pub live_particles_total: usize,
    #[serde(skip)]
    pub gpu_vfx_budget_cap: usize,
}

impl Default for VfxSystem {
    fn default() -> Self {
        Self {
            enabled: true,
            playing: true,
            looping: true,
            time: 0.0,
            speed: 1.0,
            quality: VfxQualityTier::Equilibrado,
            post: VfxPostSettings::default(),
            effects: Vec::new(),
            selected_effect: None,
            next_id: 1,
            isolated_preview: false,
            gpu_compute_active: false,
            live_particles_total: 0,
            gpu_vfx_budget_cap: 10_000,
        }
    }
}

impl VfxSystem {
    pub fn add_preset(&mut self, name: Option<String>, preset: VfxPreset, target: VfxAttachTarget, seed: u64, scene: &Scene) -> usize {
        let id = self.next_id;
        self.next_id += 1;
        let mut fx = VfxEffectInstance::from_preset(id, name, preset, target, seed);
        if scene.world_aabb.is_valid() {
            let sz = scene.world_aabb.size();
            let auto_s = (sz.y.max(sz.x * 0.55) / 1.9).clamp(0.75, 4.5);
            fx.global_scale = auto_s;
        }
        fx.sample_mesh_surfaces(scene);
        self.effects.push(fx);
        let idx = self.effects.len() - 1;
        self.selected_effect = Some(idx);
        idx
    }

    pub fn duplicate_effect(&mut self, idx: usize) -> Option<usize> {
        let mut copy = self.effects.get(idx)?.clone();
        copy.id = self.next_id;
        self.next_id += 1;
        copy.name = format!("{} (Cópia)", copy.name);
        copy.seed = copy.seed.wrapping_add(7);
        copy.sim.reset(copy.seed, &copy.emitters);
        self.effects.push(copy);
        let ni = self.effects.len() - 1;
        self.selected_effect = Some(ni);
        Some(ni)
    }

    pub fn reset_all(&mut self) {
        self.time = 0.0;
        for fx in &mut self.effects {
            fx.sim.reset(fx.seed, &fx.emitters);
            fx.afterimages.clear();
            fx.last_event_time = -0.01;
            fx.suspended_elapsed = 0.0;
            for tr in &mut fx.trail_runtimes {
                tr.clear();
            }
        }
        self.live_particles_total = 0;
    }

    pub fn seek(&mut self, target_time: f32, scene: &Scene) {
        self.time = target_time.max(0.0);
        let budget_scale = self.quality.budget_scale();
        let mut live = 0usize;
        for fx in &mut self.effects {
            let s_mat = glam::Mat4::from_scale(glam::Vec3::splat(fx.global_scale.max(0.1)));
            let mut mats = Vec::with_capacity(fx.emitters.len());
            for e in &fx.emitters {
                mats.push(resolve_attachment_transform(scene, &e.attach_target, [0.0; 3]) * s_mat);
            }
            let (int_mul, rate_mul) = fx.timeline.sample_intensity(self.time);
            let _ = int_mul;
            fx.sim.seek(self.time, &fx.emitters, &mats, rate_mul * fx.intensity, budget_scale);
            live += fx.sim.live_count();
        }
        self.live_particles_total = live;
    }

    /// Advances deterministic VFX simulation (with frustum culling suspension + animation event triggers).
    pub fn step(&mut self, raw_dt: f32, scene: &Scene, frustum: Option<&[glam::Vec4; 6]>) {
        if !self.enabled {
            self.live_particles_total = 0;
            return;
        }
        let dt = (raw_dt * self.speed).clamp(0.0, 0.05);
        if self.playing && dt > 0.0 {
            self.time += dt;
        }

        let any_solo = self.effects.iter().any(|e| e.solo);
        let cap_total = self.quality.max_total_particles();
        let mut live_sum = 0usize;
        let current_live: usize = self.effects.iter().map(|fx| fx.sim.live_count()).sum();
        let global_throttle = if current_live > cap_total {
            (cap_total as f32 / current_live.max(1) as f32).clamp(0.1, 1.0)
        } else {
            1.0
        };
        let budget_scale = self.quality.budget_scale() * global_throttle;

        for fx in &mut self.effects {
            let active = fx.enabled && !fx.muted && (!any_solo || fx.solo);
            if !active {
                continue;
            }
            fx.sync_runtimes();

            let base_anchor = resolve_attachment_transform(scene, &fx.attach_target, [0.0; 3]);
            let (_, _, center) = base_anchor.to_scale_rotation_translation();
            let rad = 3.2 * fx.global_scale.max(0.5);
            fx.bounds_world = Aabb {
                min: center - glam::Vec3::splat(rad),
                max: center + glam::Vec3::splat(rad),
            };

            let visible_in_frustum = frustum.map_or(true, |f| fx.bounds_world.intersects_frustum(f));
            if !visible_in_frustum {
                fx.suspended_hidden = true;
                if self.playing {
                    fx.suspended_elapsed += dt;
                }
                continue;
            }

            let s_mat = glam::Mat4::from_scale(glam::Vec3::splat(fx.global_scale.max(0.1)));
            let mut mats = Vec::with_capacity(fx.emitters.len());
            for e in &fx.emitters {
                mats.push(resolve_attachment_transform(scene, &e.attach_target, [0.0; 3]) * s_mat);
            }

            // Catch up deterministically if effect just re-entered the camera frustum
            if fx.suspended_hidden {
                fx.suspended_hidden = false;
                if fx.suspended_elapsed > 0.01 {
                    let catchup = fx.suspended_elapsed.min(2.0);
                    fx.suspended_elapsed = 0.0;
                    let mut rem = catchup;
                    while rem > 1e-4 {
                        let s = rem.min(1.0 / 30.0);
                        fx.sim.step(s, &fx.emitters, &mats, fx.intensity, budget_scale);
                        rem -= s;
                    }
                }
            }

            let local_t = if fx.timeline.looping && fx.timeline.duration > 0.05 {
                self.time % fx.timeline.duration
            } else {
                self.time
            };
            let (_int_mul, rate_mul) = fx.timeline.sample_intensity(local_t);

            // Process timeline/animation triggers (FootstepDust, MotionTrail, TransformBurst, Shockwave)
            if self.playing && dt > 0.0 {
                for ev in &fx.timeline.events {
                    let crossed = if local_t >= fx.last_event_time {
                        ev.time > fx.last_event_time && ev.time <= local_t
                    } else {
                        ev.time <= local_t
                    };
                    if crossed {
                        if let Some(ei) = ev.emitter_index.or(Some(0)) {
                            if let (Some(st), Some(cfg)) = (fx.sim.emitters.get_mut(ei), fx.emitters.get(ei)) {
                                st.spawn_accum += ev.burst_count.max(16) as f32;
                                let _ = cfg;
                            }
                        }
                        if ev.kind == VfxEventKind::ShockwaveTrigger {
                            // Reset shockwave ring phase cleanly on burst
                            for tr in &mut fx.trails {
                                if tr.kind == VfxRibbonKind::ShockwaveRing {
                                    tr.duration = ev.duration.max(0.4);
                                }
                            }
                        }
                    }
                }
                fx.last_event_time = local_t;
            }

            if self.playing {
                fx.sim.step(dt, &fx.emitters, &mats, rate_mul * fx.intensity, budget_scale);

                // Afterimage ghosts
                if fx.afterimage_enabled {
                    fx.afterimage_accum += dt;
                    if fx.afterimage_accum >= 0.09 {
                        fx.afterimage_accum = 0.0;
                        fx.afterimages.push(VfxAfterimageGhost {
                            pos: [center.x, center.y + 0.9, center.z],
                            scale: [0.55, 1.45, 0.45],
                            color: fx.afterimage_color,
                            age: 0.0,
                            lifetime: 0.45,
                        });
                    }
                }
                for g in &mut fx.afterimages {
                    g.age += dt;
                }
                fx.afterimages.retain(|g| g.age < g.lifetime);
            }

            live_sum += fx.sim.live_count();
        }
        self.live_particles_total = live_sum;
    }

    pub fn add_lightning_or_trail(&mut self, fx_idx: usize, kind: VfxRibbonKind, target: VfxAttachTarget) {
        if let Some(fx) = self.effects.get_mut(fx_idx) {
            fx.trails.push(VfxTrailConfig {
                kind,
                attach_target: target,
                texture: match kind {
                    VfxRibbonKind::ElectricBeam => VfxTextureKind::LightningBolt,
                    VfxRibbonKind::MagicCircleMesh => VfxTextureKind::MagicRune,
                    VfxRibbonKind::PortalDisc => VfxTextureKind::PortalSwirl,
                    VfxRibbonKind::SpeedLinesShell | VfxRibbonKind::ImpactFrameBurst => VfxTextureKind::SpeedLine,
                    _ => VfxTextureKind::EnergyNoise,
                },
                blend: VfxBlendMode::Additive,
                ..Default::default()
            });
            fx.sync_runtimes();
        }
    }
}
