use glam::Mat4;
use sculta_core::Scene;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum VfxAttachTarget {
    Global,
    Node(String),
    Bone(String),
    HandLeft,
    HandRight,
    Head,
    Feet,
    Vertex { node: String, vertex_index: usize },
    Surface { node: String },
}

impl Default for VfxAttachTarget {
    fn default() -> Self {
        Self::Global
    }
}

impl VfxAttachTarget {
    pub fn label(&self) -> String {
        match self {
            Self::Global => "Posição Global".to_string(),
            Self::Node(n) => format!("Objeto: {n}"),
            Self::Bone(b) => format!("Osso: {b}"),
            Self::HandLeft => "Mão Esquerda".to_string(),
            Self::HandRight => "Mão Direita".to_string(),
            Self::Head => "Cabeça".to_string(),
            Self::Feet => "Pés".to_string(),
            Self::Vertex { node, vertex_index } => format!("Vértice {node}[{vertex_index}]"),
            Self::Surface { node } => format!("Superfície: {node}"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum VfxEventKind {
    FootstepDust,
    MotionTrail,
    TransformBurst,
    ShockwaveTrigger,
    CustomBurst,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VfxEvent {
    pub time: f32,
    pub kind: VfxEventKind,
    pub label: String,
    pub emitter_index: Option<usize>,
    pub burst_count: u32,
    pub trigger_shockwave: bool,
    pub duration: f32,
    pub target_override: Option<VfxAttachTarget>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VfxIntensityKey {
    pub time: f32,
    pub intensity: f32,
    pub rate_multiplier: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VfxTimeline {
    pub duration: f32,
    pub looping: bool,
    pub sync_with_scene_anim: bool,
    pub start_delay: f32,
    pub events: Vec<VfxEvent>,
    pub intensity_keys: Vec<VfxIntensityKey>,
}

impl Default for VfxTimeline {
    fn default() -> Self {
        Self {
            duration: 4.0,
            looping: true,
            sync_with_scene_anim: true,
            start_delay: 0.0,
            events: Vec::new(),
            intensity_keys: vec![
                VfxIntensityKey { time: 0.0, intensity: 1.0, rate_multiplier: 1.0 },
                VfxIntensityKey { time: 4.0, intensity: 1.0, rate_multiplier: 1.0 },
            ],
        }
    }
}

impl VfxTimeline {
    pub fn sample_intensity(&self, t: f32) -> (f32, f32) {
        if self.intensity_keys.is_empty() {
            return (1.0, 1.0);
        }
        let mut keys = self.intensity_keys.clone();
        keys.sort_by(|a, b| a.time.total_cmp(&b.time));
        if t <= keys[0].time {
            return (keys[0].intensity, keys[0].rate_multiplier);
        }
        for w in keys.windows(2) {
            if t <= w[1].time {
                let span = (w[1].time - w[0].time).max(1e-5);
                let f = ((t - w[0].time) / span).clamp(0.0, 1.0);
                return (
                    w[0].intensity + (w[1].intensity - w[0].intensity) * f,
                    w[0].rate_multiplier + (w[1].rate_multiplier - w[0].rate_multiplier) * f,
                );
            }
        }
        let last = &keys[keys.len() - 1];
        (last.intensity, last.rate_multiplier)
    }
}

/// Resolves world-space transform for an attachment target in `Scene` (including animated skeletons)
pub fn resolve_attachment_transform(scene: &Scene, target: &VfxAttachTarget, local_offset: [f32; 3]) -> Mat4 {
    let offset_m = Mat4::from_translation(glam::Vec3::from_array(local_offset));
    let base = match target {
        VfxAttachTarget::Global => {
            if scene.world_aabb.is_valid() {
                let c = scene.world_aabb.center();
                Mat4::from_translation(glam::Vec3::new(c.x, scene.world_aabb.min.y, c.z))
            } else {
                Mat4::IDENTITY
            }
        }
        VfxAttachTarget::Node(name) | VfxAttachTarget::Surface { node: name } => {
            find_node_transform_fuzzy(scene, &[name.as_str()]).unwrap_or_else(|| scene_base_anchor(scene))
        }
        VfxAttachTarget::Bone(bone) => {
            find_node_transform_fuzzy(scene, &[bone.as_str()]).unwrap_or_else(|| scene_base_anchor(scene))
        }
        VfxAttachTarget::HandLeft => find_node_transform_fuzzy(
            scene,
            &["maoe", "hand_l", "lefthand", "l_hand", "bracoe", "esquerd", "cotoveloe"],
        )
        .unwrap_or_else(|| {
            let b = scene.world_aabb;
            let p = if b.is_valid() {
                glam::Vec3::new(b.min.x + b.size().x * 0.25, b.min.y + b.size().y * 0.55, b.center().z)
            } else {
                glam::Vec3::new(-0.35, 1.0, 0.0)
            };
            Mat4::from_translation(p)
        }),
        VfxAttachTarget::HandRight => find_node_transform_fuzzy(
            scene,
            &["maod", "hand_r", "righthand", "r_hand", "bracod", "direit", "cotovelod"],
        )
        .unwrap_or_else(|| {
            let b = scene.world_aabb;
            let p = if b.is_valid() {
                glam::Vec3::new(b.max.x - b.size().x * 0.25, b.min.y + b.size().y * 0.55, b.center().z)
            } else {
                glam::Vec3::new(0.35, 1.0, 0.0)
            };
            Mat4::from_translation(p)
        }),
        VfxAttachTarget::Head => find_node_transform_fuzzy(scene, &["cabeca", "head", "rosto", "cabelo"])
            .unwrap_or_else(|| {
                let b = scene.world_aabb;
                let p = if b.is_valid() {
                    glam::Vec3::new(b.center().x, b.min.y + b.size().y * 0.85, b.center().z)
                } else {
                    glam::Vec3::new(0.0, 1.65, 0.0)
                };
                Mat4::from_translation(p)
            }),
        VfxAttachTarget::Feet => find_node_transform_fuzzy(scene, &["ped", "pee", "foot", "tornozel", "quadril"])
            .map(|m| {
                let (_, r, t) = m.to_scale_rotation_translation();
                let y = if scene.world_aabb.is_valid() { scene.world_aabb.min.y + 0.02 } else { t.y };
                Mat4::from_rotation_translation(r, glam::Vec3::new(t.x, y, t.z))
            })
            .unwrap_or_else(|| scene_base_anchor(scene)),
        VfxAttachTarget::Vertex { node, vertex_index } => {
            if let Some(n) = scene.nodes.iter().find(|n| n.name.eq_ignore_ascii_case(node)) {
                if let Some(&pi) = n.primitives.first() {
                    if let Some(mesh) = scene.meshes.get(pi) {
                        if let Some(v) = mesh.vertices.get(*vertex_index) {
                            let wp = n.world_matrix.transform_point3(glam::Vec3::from_array(v.pos));
                            return Mat4::from_translation(wp) * offset_m;
                        }
                    }
                }
                n.world_matrix
            } else {
                scene_base_anchor(scene)
            }
        }
    };
    base * offset_m
}

fn scene_base_anchor(scene: &Scene) -> Mat4 {
    if scene.world_aabb.is_valid() {
        let c = scene.world_aabb.center();
        Mat4::from_translation(glam::Vec3::new(c.x, scene.world_aabb.min.y, c.z))
    } else {
        Mat4::IDENTITY
    }
}

fn find_node_transform_fuzzy(scene: &Scene, patterns: &[&str]) -> Option<Mat4> {
    // 1) Exact case-insensitive match
    for pat in patterns {
        let lp = pat.to_lowercase();
        if let Some(n) = scene.nodes.iter().find(|n| n.name.eq_ignore_ascii_case(&lp)) {
            return Some(n.world_matrix);
        }
    }
    // 2) Substring match preferring non-zero mesh nodes/bones
    for pat in patterns {
        let lp = pat.to_lowercase();
        if let Some(n) = scene.nodes.iter().find(|n| n.name.to_lowercase().contains(&lp)) {
            if !n.primitives.is_empty() && n.world_matrix == Mat4::IDENTITY && n.aabb_world.is_valid() {
                return Some(Mat4::from_translation(n.aabb_world.center()));
            }
            return Some(n.world_matrix);
        }
    }
    None
}
