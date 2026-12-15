use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Quat, Vec3, Vec4};
use serde::{Deserialize, Serialize};

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable, Serialize, Deserialize)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub tangent: [f32; 4],
    pub uv: [f32; 2],
    pub joints: [u32; 4],
    pub weights: [f32; 4],
}

impl Default for Vertex {
    fn default() -> Self {
        Self {
            pos: [0.0; 3],
            normal: [0.0, 1.0, 0.0],
            tangent: [1.0, 0.0, 0.0, 1.0],
            uv: [0.0, 0.0],
            joints: [0; 4],
            weights: [0.0; 4],
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct Aabb {
    pub min: Vec3,
    pub max: Vec3,
}

impl Aabb {
    pub fn empty() -> Self {
        Self {
            min: Vec3::splat(f32::INFINITY),
            max: Vec3::splat(f32::NEG_INFINITY),
        }
    }

    pub fn is_valid(&self) -> bool {
        self.min.x.is_finite()
            && self.max.x.is_finite()
            && self.min.x <= self.max.x
            && self.min.y <= self.max.y
            && self.min.z <= self.max.z
    }

    pub fn expand_point(&mut self, p: Vec3) {
        self.min = self.min.min(p);
        self.max = self.max.max(p);
    }

    pub fn merge(&mut self, other: &Self) {
        if other.is_valid() {
            self.min = self.min.min(other.min);
            self.max = self.max.max(other.max);
        }
    }

    pub fn center(&self) -> Vec3 {
        if !self.is_valid() {
            Vec3::ZERO
        } else {
            (self.min + self.max) * 0.5
        }
    }

    pub fn size(&self) -> Vec3 {
        if !self.is_valid() {
            Vec3::ZERO
        } else {
            (self.max - self.min).max(Vec3::ZERO)
        }
    }

    pub fn radius(&self) -> f32 {
        if !self.is_valid() {
            1.0
        } else {
            (self.max - self.min).length() * 0.5
        }
    }

    pub fn transformed(&self, m: Mat4) -> Self {
        if !self.is_valid() {
            return *self;
        }
        let mut out = Self::empty();
        for ix in 0..2 {
            for iy in 0..2 {
                for iz in 0..2 {
                    let p = Vec3::new(
                        if ix == 0 { self.min.x } else { self.max.x },
                        if iy == 0 { self.min.y } else { self.max.y },
                        if iz == 0 { self.min.z } else { self.max.z },
                    );
                    out.expand_point(m.transform_point3(p));
                }
            }
        }
        out
    }

    /// Returns true if the AABB is visible inside (or intersects) all 6 frustum planes.
    pub fn intersects_frustum(&self, planes: &[Vec4; 6]) -> bool {
        if !self.is_valid() {
            return true;
        }
        for plane in planes {
            let n = plane.truncate();
            let p_vertex = Vec3::new(
                if n.x >= 0.0 { self.max.x } else { self.min.x },
                if n.y >= 0.0 { self.max.y } else { self.min.y },
                if n.z >= 0.0 { self.max.z } else { self.min.z },
            );
            if n.dot(p_vertex) + plane.w < 0.0 {
                return false;
            }
        }
        true
    }

    pub fn ray_intersect(&self, origin: Vec3, dir: Vec3) -> Option<f32> {
        if !self.is_valid() {
            return None;
        }
        let mut tmin = f32::NEG_INFINITY;
        let mut tmax = f32::INFINITY;
        for i in 0..3 {
            let d = dir[i];
            let o = origin[i];
            if d.abs() < 1e-8 {
                if o < self.min[i] || o > self.max[i] {
                    return None;
                }
            } else {
                let inv = 1.0 / d;
                let mut t1 = (self.min[i] - o) * inv;
                let mut t2 = (self.max[i] - o) * inv;
                if t1 > t2 {
                    std::mem::swap(&mut t1, &mut t2);
                }
                tmin = tmin.max(t1);
                tmax = tmax.min(t2);
                if tmin > tmax {
                    return None;
                }
            }
        }
        if tmax >= 0.0 {
            Some(tmin.max(0.0))
        } else {
            None
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MorphTarget {
    pub name: String,
    pub pos_deltas: Vec<[f32; 3]>,
    pub normal_deltas: Vec<[f32; 3]>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MeshData {
    pub name: String,
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub edge_indices: Vec<u32>,
    /// Index buffers for simplified LOD1 (~50%) and LOD2 (~25%). LOD0 uses `indices`.
    pub lod_indices: Vec<Vec<u32>>,
    pub material_idx: Option<usize>,
    pub morph_targets: Vec<MorphTarget>,
    pub morph_weights: Vec<f32>,
    pub aabb: Aabb,
    pub smooth_shaded: bool,
    pub dirty: bool,
    #[serde(default = "default_version_one")]
    pub geometry_version: u64,
    #[serde(default)]
    pub geometry_hash: u64,
}

fn default_version_one() -> u64 {
    1
}

impl MeshData {
    pub fn recompute_aabb(&mut self) {
        let mut b = Aabb::empty();
        for v in &self.vertices {
            b.expand_point(Vec3::from_array(v.pos));
        }
        self.aabb = b;
    }

    pub fn tri_count(&self) -> usize {
        self.indices.len() / 3
    }

    pub fn indices_for_lod(&self, lod: usize) -> &[u32] {
        if lod == 0 || self.lod_indices.is_empty() {
            &self.indices
        } else {
            let idx = (lod - 1).min(self.lod_indices.len() - 1);
            &self.lod_indices[idx]
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AlphaMode {
    Opaque,
    Mask,
    Blend,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MaterialData {
    pub name: String,
    pub base_color: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
    pub emissive: [f32; 3],
    pub alpha_mode: AlphaMode,
    pub alpha_cutoff: f32,
    pub double_sided: bool,
    pub albedo_tex: Option<usize>,
    pub normal_tex: Option<usize>,
    pub orm_tex: Option<usize>,
    pub emissive_tex: Option<usize>,
    pub normal_scale: f32,
    pub ao_strength: f32,
}

impl Default for MaterialData {
    fn default() -> Self {
        Self {
            name: "Material".to_string(),
            base_color: [0.8, 0.8, 0.8, 1.0],
            metallic: 0.0,
            roughness: 0.55,
            emissive: [0.0, 0.0, 0.0],
            alpha_mode: AlphaMode::Opaque,
            alpha_cutoff: 0.5,
            double_sided: false,
            albedo_tex: None,
            normal_tex: None,
            orm_tex: None,
            emissive_tex: None,
            normal_scale: 1.0,
            ao_strength: 1.0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct TextureData {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub srgb: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SceneNode {
    pub id: usize,
    pub name: String,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
    pub translation: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
    /// Multi-primitive support: all MeshData indices attached to this node.
    pub primitives: Vec<usize>,
    pub skin_idx: Option<usize>,
    pub visible: bool,
    pub world_matrix: Mat4,
    pub aabb_world: Aabb,
}

impl Default for SceneNode {
    fn default() -> Self {
        Self {
            id: 0,
            name: "Node".to_string(),
            parent: None,
            children: Vec::new(),
            translation: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            scale: Vec3::ONE,
            primitives: Vec::new(),
            skin_idx: None,
            visible: true,
            world_matrix: Mat4::IDENTITY,
            aabb_world: Aabb::empty(),
        }
    }
}

impl SceneNode {
    pub fn local_matrix(&self) -> Mat4 {
        Mat4::from_scale_rotation_translation(self.scale, self.rotation, self.translation)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SkeletonData {
    pub name: String,
    pub joints: Vec<usize>,
    pub inverse_bind_matrices: Vec<Mat4>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AnimPath {
    Translation,
    Rotation,
    Scale,
    MorphWeights,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AnimInterp {
    Linear,
    Step,
    CubicSpline,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum AnimValues {
    Vec3(Vec<[f32; 3]>),
    Quat(Vec<[f32; 4]>),
    Weights(Vec<Vec<f32>>),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AnimChannel {
    pub target_node: usize,
    pub path: AnimPath,
    pub interpolation: AnimInterp,
    pub times: Vec<f32>,
    pub values: AnimValues,
    #[serde(default)]
    pub in_tangents: Vec<[f32; 3]>,
    #[serde(default)]
    pub out_tangents: Vec<[f32; 3]>,
}

impl AnimChannel {
    pub fn ensure_tangents(&mut self) {
        let n = self.times.len();
        if self.in_tangents.len() != n {
            self.in_tangents.resize(n, [0.0; 3]);
        }
        if self.out_tangents.len() != n {
            self.out_tangents.resize(n, [0.0; 3]);
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AnimationClip {
    pub name: String,
    pub duration: f32,
    pub fps: f32,
    pub channels: Vec<AnimChannel>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReferenceMode {
    Overlay,
    SideBySide,
    Silhouette,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ReferenceImage {
    pub name: String,
    pub path: String,
    pub view_binding: String,
    pub offset: [f32; 2],
    pub scale: f32,
    pub rotation_deg: f32,
    pub opacity: f32,
    pub visible: bool,
    pub mode: ReferenceMode,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ViewPreset {
    Iso,
    Front,
    Back,
    Right,
    Left,
    Top,
    Bottom,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CameraState {
    pub name: String,
    pub target: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    pub fov_deg: f32,
    pub orthographic: bool,
    pub near: f32,
    pub far: f32,
}

impl Default for CameraState {
    fn default() -> Self {
        Self {
            name: "Principal".to_string(),
            target: Vec3::new(0.0, 0.8, 0.0),
            yaw: 0.72,
            pitch: 0.42,
            distance: 6.5,
            fov_deg: 42.0,
            orthographic: false,
            near: 0.02,
            far: 400.0,
        }
    }
}

impl CameraState {
    pub fn eye(&self) -> Vec3 {
        let cp = self.pitch.cos();
        let sp = self.pitch.sin();
        let sy = self.yaw.sin();
        let cy = self.yaw.cos();
        let offset = Vec3::new(sy * cp, sp, cy * cp) * self.distance.max(0.05);
        self.target + offset
    }

    pub fn view_matrix(&self) -> Mat4 {
        let eye = self.eye();
        let up = if self.pitch.abs() > 1.54 {
            Vec3::new(-self.yaw.sin(), 0.0, -self.yaw.cos())
        } else {
            Vec3::Y
        };
        Mat4::look_at_rh(eye, self.target, up)
    }

    pub fn proj_matrix(&self, aspect: f32) -> Mat4 {
        let asp = aspect.max(0.05);
        if self.orthographic {
            let half_h = (self.distance * (self.fov_deg.to_radians() * 0.5).tan()).max(0.05);
            let half_w = half_h * asp;
            Mat4::orthographic_rh(-half_w, half_w, -half_h, half_h, self.near, self.far)
        } else {
            Mat4::perspective_rh(self.fov_deg.to_radians(), asp, self.near, self.far)
        }
    }

    pub fn view_proj(&self, aspect: f32) -> Mat4 {
        self.proj_matrix(aspect) * self.view_matrix()
    }

    /// Extract 6 normalized Gribb-Hartmann frustum planes from view-projection matrix.
    pub fn frustum_planes(&self, aspect: f32) -> [Vec4; 6] {
        let m = self.view_proj(aspect).to_cols_array_2d();
        let row = |r: usize| Vec4::new(m[0][r], m[1][r], m[2][r], m[3][r]);
        let r0 = row(0);
        let r1 = row(1);
        let r2 = row(2);
        let r3 = row(3);
        let raw = [
            r3 + r0, // Left
            r3 - r0, // Right
            r3 + r1, // Bottom
            r3 - r1, // Top
            r2,      // Near (wgpu [0..1] depth)
            r3 - r2, // Far
        ];
        raw.map(|p| {
            let n = p.truncate().length().max(1e-8);
            p / n
        })
    }

    pub fn ray_from_ndc(&self, ndc_x: f32, ndc_y: f32, aspect: f32) -> (Vec3, Vec3) {
        let inv = self.view_proj(aspect).inverse();
        let near_p = inv.project_point3(Vec3::new(ndc_x, ndc_y, 0.0));
        let far_p = inv.project_point3(Vec3::new(ndc_x, ndc_y, 1.0));
        (near_p, (far_p - near_p).normalize_or_zero())
    }

    pub fn frame_aabb(&mut self, aabb: &Aabb) {
        if !aabb.is_valid() {
            return;
        }
        self.target = aabb.center();
        let r = aabb.radius().max(0.2);
        let half_fov = (self.fov_deg.to_radians() * 0.5).max(0.1);
        self.distance = (r / half_fov.sin()) * 1.15;
        self.near = (self.distance * 0.002).max(0.01);
        self.far = (self.distance * 40.0).max(200.0);
    }

    pub fn apply_preset(&mut self, preset: ViewPreset) {
        match preset {
            ViewPreset::Iso => {
                self.yaw = 0.72;
                self.pitch = 0.42;
            }
            ViewPreset::Front => {
                self.yaw = 0.0;
                self.pitch = 0.02;
            }
            ViewPreset::Back => {
                self.yaw = std::f32::consts::PI;
                self.pitch = 0.02;
            }
            ViewPreset::Right => {
                self.yaw = std::f32::consts::FRAC_PI_2;
                self.pitch = 0.02;
            }
            ViewPreset::Left => {
                self.yaw = -std::f32::consts::FRAC_PI_2;
                self.pitch = 0.02;
            }
            ViewPreset::Top => {
                self.yaw = 0.0;
                self.pitch = 1.55;
            }
            ViewPreset::Bottom => {
                self.yaw = 0.0;
                self.pitch = -1.55;
            }
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Scene {
    pub name: String,
    pub source_path: Option<String>,
    pub nodes: Vec<SceneNode>,
    pub root_nodes: Vec<usize>,
    pub meshes: Vec<MeshData>,
    pub materials: Vec<MaterialData>,
    pub textures: Vec<TextureData>,
    pub skins: Vec<SkeletonData>,
    pub animations: Vec<AnimationClip>,
    pub rest_transforms: Vec<(Vec3, Quat, Vec3)>,
    pub world_aabb: Aabb,
    pub scene_version: u64,
    pub topology_version: u64,
    pub transform_version: u64,
    pub material_version: u64,
}

impl Scene {
    pub fn update_world_transforms(&mut self) {
        // Iterative traversal using raw child-len loop avoids per-node Vec clones.
        fn recurse(
            nodes: &mut [SceneNode],
            meshes: &[MeshData],
            idx: usize,
            parent_mat: Mat4,
        ) {
            let world = parent_mat * nodes[idx].local_matrix();
            nodes[idx].world_matrix = world;

            let mut node_aabb = Aabb::empty();
            for pi in 0..nodes[idx].primitives.len() {
                let prim_idx = nodes[idx].primitives[pi];
                if let Some(mesh) = meshes.get(prim_idx) {
                    node_aabb.merge(&mesh.aabb.transformed(world));
                }
            }
            nodes[idx].aabb_world = node_aabb;

            let child_count = nodes[idx].children.len();
            for ci in 0..child_count {
                let child = nodes[idx].children[ci];
                if child < nodes.len() {
                    recurse(nodes, meshes, child, world);
                }
            }
        }

        let root_count = self.root_nodes.len();
        for ri in 0..root_count {
            let r = self.root_nodes[ri];
            if r < self.nodes.len() {
                recurse(&mut self.nodes, &self.meshes, r, Mat4::IDENTITY);
            }
        }

        let mut total = Aabb::empty();
        for n in &self.nodes {
            if n.visible && !n.primitives.is_empty() {
                total.merge(&n.aabb_world);
            }
        }
        self.world_aabb = total;
        self.transform_version = self.transform_version.wrapping_add(1);
    }

    pub fn snapshot_rest_transforms(&mut self) {
        self.rest_transforms = self
            .nodes
            .iter()
            .map(|n| (n.translation, n.rotation, n.scale))
            .collect();
    }

    pub fn restore_rest_transforms(&mut self) {
        for (i, n) in self.nodes.iter_mut().enumerate() {
            if let Some(&(t, r, s)) = self.rest_transforms.get(i) {
                n.translation = t;
                n.rotation = r;
                n.scale = s;
            }
        }
        for mesh in &mut self.meshes {
            mesh.morph_weights.fill(0.0);
        }
        self.update_world_transforms();
    }

    pub fn evaluate_animation(&mut self, clip_idx: usize, time_s: f32) {
        let Some(clip) = self.animations.get(clip_idx) else {
            return;
        };
        if self.rest_transforms.len() == self.nodes.len() {
            for (i, n) in self.nodes.iter_mut().enumerate() {
                let (t, r, s) = self.rest_transforms[i];
                n.translation = t;
                n.rotation = r;
                n.scale = s;
            }
        }

        let t = if clip.duration > 1e-6 {
            time_s.rem_euclid(clip.duration)
        } else {
            0.0
        };

        for ch in &clip.channels {
            if ch.times.is_empty() || ch.target_node >= self.nodes.len() {
                continue;
            }
            let (i0, i1, raw_alpha) = find_keyframe_span(&ch.times, t);
            let alpha = if ch.interpolation == AnimInterp::Step {
                0.0
            } else {
                raw_alpha
            };
            let dt = (ch.times[i1] - ch.times[i0]).max(1e-6);

            match (&ch.path, &ch.values) {
                (AnimPath::Translation, AnimValues::Vec3(vs)) if i1 < vs.len() => {
                    let a = Vec3::from_array(vs[i0]);
                    let b = Vec3::from_array(vs[i1]);
                    self.nodes[ch.target_node].translation =
                        eval_vec3_hermite(a, b, alpha, dt, ch, i0, i1);
                }
                (AnimPath::Scale, AnimValues::Vec3(vs)) if i1 < vs.len() => {
                    let a = Vec3::from_array(vs[i0]);
                    let b = Vec3::from_array(vs[i1]);
                    self.nodes[ch.target_node].scale =
                        eval_vec3_hermite(a, b, alpha, dt, ch, i0, i1);
                }
                (AnimPath::Rotation, AnimValues::Quat(qs)) if i1 < qs.len() => {
                    let qa = Quat::from_xyzw(qs[i0][0], qs[i0][1], qs[i0][2], qs[i0][3]).normalize();
                    let qb = Quat::from_xyzw(qs[i1][0], qs[i1][1], qs[i1][2], qs[i1][3]).normalize();
                    let ease_a = if ch.interpolation == AnimInterp::CubicSpline {
                        alpha * alpha * (3.0 - 2.0 * alpha)
                    } else {
                        alpha
                    };
                    self.nodes[ch.target_node].rotation = qa.slerp(qb, ease_a);
                }
                (AnimPath::MorphWeights, AnimValues::Weights(ws)) if i1 < ws.len() => {
                    let wa = &ws[i0];
                    let wb = &ws[i1];
                    let node_prims = &self.nodes[ch.target_node].primitives;
                    for &p_idx in node_prims {
                        if let Some(m) = self.meshes.get_mut(p_idx) {
                            m.morph_weights.resize(m.morph_targets.len(), 0.0);
                            for k in 0..m.morph_targets.len().min(wa.len()).min(wb.len()) {
                                m.morph_weights[k] = wa[k] + (wb[k] - wa[k]) * alpha;
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        self.update_world_transforms();
    }

    pub fn stats(&self) -> (usize, usize, usize, usize) {
        let mut tris = 0usize;
        let mut verts = 0usize;
        for n in &self.nodes {
            if !n.visible {
                continue;
            }
            for &p_idx in &n.primitives {
                if let Some(m) = self.meshes.get(p_idx) {
                    tris += m.tri_count();
                    verts += m.vertices.len();
                }
            }
        }
        let objects = self.nodes.iter().filter(|n| !n.primitives.is_empty()).count();
        (objects, self.meshes.len(), tris, verts)
    }

    pub fn pick_node(&self, ray_origin: Vec3, ray_dir: Vec3) -> Option<(usize, f32)> {
        let mut best: Option<(usize, f32)> = None;
        for (idx, n) in self.nodes.iter().enumerate() {
            if !n.visible || n.primitives.is_empty() {
                continue;
            }
            let Some(entry) = n.aabb_world.ray_intersect(ray_origin, ray_dir) else { continue };
            if best.is_some_and(|(_, d)| entry >= d) { continue; }
            // Rigid objects often occupy only part of their bounding box.
            // Keep world-ray distances comparable under nonuniform scale.
            let inverse = n.world_matrix.inverse();
            if !inverse.is_finite() { continue; }
            let origin = inverse.transform_point3(ray_origin);
            let dir = inverse.transform_vector3(ray_dir);
            for &prim in &n.primitives {
                let Some(mesh) = self.meshes.get(prim) else { continue };
                // Deformed vertices live on the GPU. Preserve the existing
                // bounds-based picking for these rather than test bind poses.
                if n.skin_idx.is_some() || mesh.morph_weights.iter().any(|w| w.abs() > 1e-6) {
                    best = Some((idx, entry));
                    break;
                }
                for tri in mesh.indices.chunks_exact(3) {
                    let p = |j: usize| Vec3::from_array(mesh.vertices[tri[j] as usize].pos);
                    if let Some(t) = ray_tri(origin, dir, p(0), p(1), p(2)) {
                        if best.is_none_or(|(_, d)| t < d) { best = Some((idx, t)); }
                    }
                }
            }
        }
        best
    }
}

pub fn ray_tri(ro: Vec3, rd: Vec3, v0: Vec3, v1: Vec3, v2: Vec3) -> Option<f32> {
    let e1 = v1 - v0;
    let e2 = v2 - v0;
    let h = rd.cross(e2);
    let a = e1.dot(h);
    if a.abs() < 1e-6 {
        return None;
    }
    let f = 1.0 / a;
    let s = ro - v0;
    let u = f * s.dot(h);
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = s.cross(e1);
    let v = f * rd.dot(q);
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = f * e2.dot(q);
    if t > 1e-4 { Some(t) } else { None }
}

fn find_keyframe_span(times: &[f32], t: f32) -> (usize, usize, f32) {
    if times.len() <= 1 || t <= times[0] {
        return (0, 0, 0.0);
    }
    let last = times.len() - 1;
    if t >= times[last] {
        return (last, last, 0.0);
    }
    let pos = times.partition_point(|&kt| kt <= t);
    let i1 = pos.min(last);
    let i0 = i1.saturating_sub(1);
    let dt = (times[i1] - times[i0]).max(1e-7);
    let alpha = ((t - times[i0]) / dt).clamp(0.0, 1.0);
    (i0, i1, alpha)
}

fn eval_vec3_hermite(
    a: Vec3,
    b: Vec3,
    u: f32,
    dt: f32,
    ch: &AnimChannel,
    i0: usize,
    i1: usize,
) -> Vec3 {
    if ch.interpolation != AnimInterp::CubicSpline || i0 == i1 {
        return a.lerp(b, u);
    }
    if ch.out_tangents.len() == ch.times.len() && ch.in_tangents.len() == ch.times.len() {
        let m0 = Vec3::from_array(ch.out_tangents[i0]);
        let m1 = Vec3::from_array(ch.in_tangents[i1]);
        let u2 = u * u;
        let u3 = u2 * u;
        let h00 = 2.0 * u3 - 3.0 * u2 + 1.0;
        let h10 = u3 - 2.0 * u2 + u;
        let h01 = -2.0 * u3 + 3.0 * u2;
        let h11 = u3 - u2;
        return a * h00 + m0 * (h10 * dt) + b * h01 + m1 * (h11 * dt);
    }
    let ease = u * u * (3.0 - 2.0 * u);
    a.lerp(b, ease)
}


#[test]
fn picking_empty_space_inside_bounds_returns_none() {
    let mut scene = Scene::default();
    let bounds = Aabb { min: Vec3::ZERO, max: Vec3::new(1., 1., 0.) };
    scene.nodes.push(SceneNode {
        primitives: vec![0], aabb_world: bounds, ..Default::default()
    });
    scene.meshes.push(MeshData {
        name: String::new(),
        vertices: [Vec3::ZERO, Vec3::X, Vec3::Y].map(|p| Vertex {
            pos: p.to_array(), ..Default::default()
        }).to_vec(),
        indices: vec![0, 1, 2], edge_indices: vec![], lod_indices: vec![],
        material_idx: None, morph_targets: vec![], morph_weights: vec![],
        aabb: bounds, smooth_shaded: false, dirty: false,
        geometry_version: 1, geometry_hash: 0,
    });
    assert_eq!(scene.pick_node(Vec3::new(0.8, 0.8, 1.), -Vec3::Z), None);
    assert_eq!(scene.pick_node(Vec3::new(0.2, 0.2, 1.), -Vec3::Z), Some((0, 1.)));
}
