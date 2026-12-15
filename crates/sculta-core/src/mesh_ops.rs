use crate::loader::{compute_tangents, finalize_mesh_geometry, recompute_normals_smooth_internal};
use crate::scene::{MeshData, Vertex};
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum EditMode {
    Object,
    Vertex,
    Edge,
    Face,
}

#[derive(Clone, Debug, Default)]
pub struct MeshSelection {
    pub mode: EditMode,
    pub vertices: HashSet<u32>,
    pub edges: HashSet<(u32, u32)>,
    pub faces: HashSet<usize>,
}

impl Default for EditMode {
    fn default() -> Self {
        Self::Object
    }
}

impl MeshSelection {
    pub fn clear(&mut self) {
        self.vertices.clear();
        self.edges.clear();
        self.faces.clear();
    }

    pub fn select_all(&mut self, mesh: &MeshData) {
        self.clear();
        for i in 0..mesh.vertices.len() {
            self.vertices.insert(i as u32);
        }
        for f in 0..mesh.tri_count() {
            self.faces.insert(f);
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum EditOp {
    Extrude { distance: f32 },
    Inset { amount: f32, depth: f32 },
    Bevel { amount: f32 },
    Mirror { axis: u8 },
    Subdivide,
    SmoothNormals,
    FlatNormals,
    DeleteSelected,
    Translate { delta: [f32; 3] },
    Scale { factor: [f32; 3] },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MeshDiagnostics {
    pub vertices: usize,
    pub triangles: usize,
    pub edges: usize,
    pub boundary_edges: usize,
    pub non_manifold_edges: usize,
    pub degenerate_tris: usize,
    pub dimensions_m: [f32; 3],
    pub aabb_min: [f32; 3],
    pub aabb_max: [f32; 3],
}

pub fn diagnose_mesh(mesh: &MeshData) -> MeshDiagnostics {
    let mut edge_counts: HashMap<(u32, u32), usize> = HashMap::new();
    let mut degen = 0usize;

    for tri in mesh.indices.chunks_exact(3) {
        let (a, b, c) = (tri[0], tri[1], tri[2]);
        if a == b || b == c || a == c {
            degen += 1;
        } else if let (Some(va), Some(vb), Some(vc)) = (
            mesh.vertices.get(a as usize),
            mesh.vertices.get(b as usize),
            mesh.vertices.get(c as usize),
        ) {
            let p0 = Vec3::from_array(va.pos);
            let p1 = Vec3::from_array(vb.pos);
            let p2 = Vec3::from_array(vc.pos);
            if (p1 - p0).cross(p2 - p0).length_squared() < 1e-12 {
                degen += 1;
            }
        }
        for (u, v) in [(a, b), (b, c), (c, a)] {
            let key = if u < v { (u, v) } else { (v, u) };
            *edge_counts.entry(key).or_insert(0) += 1;
        }
    }

    let boundary = edge_counts.values().filter(|&&c| c == 1).count();
    let non_manifold = edge_counts.values().filter(|&&c| c > 2).count();
    let size = mesh.aabb.size();

    MeshDiagnostics {
        vertices: mesh.vertices.len(),
        triangles: mesh.tri_count(),
        edges: edge_counts.len(),
        boundary_edges: boundary,
        non_manifold_edges: non_manifold,
        degenerate_tris: degen,
        dimensions_m: size.to_array(),
        aabb_min: if mesh.aabb.is_valid() {
            mesh.aabb.min.to_array()
        } else {
            [0.0; 3]
        },
        aabb_max: if mesh.aabb.is_valid() {
            mesh.aabb.max.to_array()
        } else {
            [0.0; 3]
        },
    }
}

pub fn apply_edit_op(mesh: &mut MeshData, selection: &mut MeshSelection, op: &EditOp) -> String {
    let target_faces: Vec<usize> = if selection.faces.is_empty() {
        (0..mesh.tri_count()).collect()
    } else {
        let mut v: Vec<usize> = selection.faces.iter().copied().filter(|&f| f < mesh.tri_count()).collect();
        v.sort_unstable();
        v
    };

    let msg = match op {
        EditOp::Extrude { distance } => extrude_faces(mesh, &target_faces, *distance),
        EditOp::Inset { amount, depth } => inset_faces(mesh, &target_faces, *amount, *depth),
        EditOp::Bevel { amount } => bevel_faces(mesh, &target_faces, *amount),
        EditOp::Mirror { axis } => mirror_mesh(mesh, *axis),
        EditOp::Subdivide => subdivide_mesh(mesh),
        EditOp::SmoothNormals => {
            recompute_normals_smooth_internal(&mut mesh.vertices, &mesh.indices);
            compute_tangents(&mut mesh.vertices, &mesh.indices);
            mesh.smooth_shaded = true;
            "Smooth shading aplicado".to_string()
        }
        EditOp::FlatNormals => {
            recompute_normals_flat(mesh);
            mesh.smooth_shaded = false;
            "Flat shading aplicado".to_string()
        }
        EditOp::DeleteSelected => delete_faces(mesh, selection),
        EditOp::Translate { delta } => {
            let d = Vec3::from_array(*delta);
            let verts = affected_vertices(mesh, selection);
            for vi in verts {
                if let Some(v) = mesh.vertices.get_mut(vi as usize) {
                    let p = Vec3::from_array(v.pos) + d;
                    v.pos = p.to_array();
                }
            }
            "Vértices transladados".to_string()
        }
        EditOp::Scale { factor } => {
            let f = Vec3::from_array(*factor);
            let verts = affected_vertices(mesh, selection);
            if !verts.is_empty() {
                let mut pivot = Vec3::ZERO;
                for &vi in &verts {
                    pivot += Vec3::from_array(mesh.vertices[vi as usize].pos);
                }
                pivot /= verts.len() as f32;
                for vi in verts {
                    let p = (Vec3::from_array(mesh.vertices[vi as usize].pos) - pivot) * f + pivot;
                    mesh.vertices[vi as usize].pos = p.to_array();
                }
            }
            "Seleção escalonada".to_string()
        }
    };

    finalize_mesh_geometry(mesh);
    mesh.geometry_version = mesh.geometry_version.wrapping_add(1);
    mesh.dirty = true;
    msg
}

fn affected_vertices(mesh: &MeshData, sel: &MeshSelection) -> Vec<u32> {
    if !sel.vertices.is_empty() {
        return sel.vertices.iter().copied().filter(|&v| (v as usize) < mesh.vertices.len()).collect();
    }
    if !sel.faces.is_empty() {
        let mut s = HashSet::new();
        for &f in &sel.faces {
            if let Some(tri) = mesh.indices.chunks_exact(3).nth(f) {
                s.insert(tri[0]);
                s.insert(tri[1]);
                s.insert(tri[2]);
            }
        }
        return s.into_iter().collect();
    }
    (0..mesh.vertices.len() as u32).collect()
}

fn recompute_normals_flat(mesh: &mut MeshData) {
    let mut new_verts = Vec::with_capacity(mesh.indices.len());
    let mut new_indices = Vec::with_capacity(mesh.indices.len());
    for tri in mesh.indices.chunks_exact(3) {
        let Some(v0) = mesh.vertices.get(tri[0] as usize).copied() else { continue; };
        let Some(v1) = mesh.vertices.get(tri[1] as usize).copied() else { continue; };
        let Some(v2) = mesh.vertices.get(tri[2] as usize).copied() else { continue; };
        let p0 = Vec3::from_array(v0.pos);
        let p1 = Vec3::from_array(v1.pos);
        let p2 = Vec3::from_array(v2.pos);
        let n = (p1 - p0).cross(p2 - p0).normalize_or(Vec3::Y).to_array();
        let base = new_verts.len() as u32;
        for mut v in [v0, v1, v2] {
            v.normal = n;
            new_verts.push(v);
        }
        new_indices.extend_from_slice(&[base, base + 1, base + 2]);
    }
    mesh.vertices = new_verts;
    mesh.indices = new_indices;
    compute_tangents(&mut mesh.vertices, &mesh.indices);
}

fn extrude_faces(mesh: &mut MeshData, faces: &[usize], distance: f32) -> String {
    if faces.is_empty() {
        return "Nenhuma face selecionada para extrudar".to_string();
    }
    let mut new_indices = Vec::with_capacity(mesh.indices.len() + faces.len() * 18);
    let face_set: HashSet<usize> = faces.iter().copied().collect();

    for (f_idx, tri) in mesh.indices.chunks_exact(3).enumerate() {
        if !face_set.contains(&f_idx) {
            new_indices.extend_from_slice(tri);
            continue;
        }
        let (a, b, c) = (tri[0], tri[1], tri[2]);
        let va = mesh.vertices[a as usize];
        let vb = mesh.vertices[b as usize];
        let vc = mesh.vertices[c as usize];
        let p0 = Vec3::from_array(va.pos);
        let p1 = Vec3::from_array(vb.pos);
        let p2 = Vec3::from_array(vc.pos);
        let n = (p1 - p0).cross(p2 - p0).normalize_or(Vec3::Y);
        let offset = n * distance;

        let base = mesh.vertices.len() as u32;
        for mut v in [va, vb, vc] {
            v.pos = (Vec3::from_array(v.pos) + offset).to_array();
            mesh.vertices.push(v);
        }
        let (ea, eb, ec) = (base, base + 1, base + 2);
        // Top extruded cap
        new_indices.extend_from_slice(&[ea, eb, ec]);
        // 3 side quads (6 tris)
        for (o0, o1, e0, e1) in [(a, b, ea, eb), (b, c, eb, ec), (c, a, ec, ea)] {
            new_indices.extend_from_slice(&[o0, o1, e1, o0, e1, e0]);
        }
    }
    mesh.indices = new_indices;
    format!("Extrude aplicado em {} faces (d={distance:.3}m)", faces.len())
}

fn inset_faces(mesh: &mut MeshData, faces: &[usize], amount: f32, depth: f32) -> String {
    if faces.is_empty() {
        return "Nenhuma face selecionada para inset".to_string();
    }
    let amt = amount.clamp(0.02, 0.9);
    let face_set: HashSet<usize> = faces.iter().copied().collect();
    let mut new_indices = Vec::with_capacity(mesh.indices.len() + faces.len() * 18);

    for (f_idx, tri) in mesh.indices.chunks_exact(3).enumerate() {
        if !face_set.contains(&f_idx) {
            new_indices.extend_from_slice(tri);
            continue;
        }
        let (a, b, c) = (tri[0], tri[1], tri[2]);
        let va = mesh.vertices[a as usize];
        let vb = mesh.vertices[b as usize];
        let vc = mesh.vertices[c as usize];
        let p0 = Vec3::from_array(va.pos);
        let p1 = Vec3::from_array(vb.pos);
        let p2 = Vec3::from_array(vc.pos);
        let center = (p0 + p1 + p2) / 3.0;
        let n = (p1 - p0).cross(p2 - p0).normalize_or(Vec3::Y);
        let uv_c = [
            (va.uv[0] + vb.uv[0] + vc.uv[0]) / 3.0,
            (va.uv[1] + vb.uv[1] + vc.uv[1]) / 3.0,
        ];

        let base = mesh.vertices.len() as u32;
        for (v, p) in [(va, p0), (vb, p1), (vc, p2)] {
            let mut nv = v;
            nv.pos = (p.lerp(center, amt) + n * depth).to_array();
            nv.uv = [
                v.uv[0] + (uv_c[0] - v.uv[0]) * amt,
                v.uv[1] + (uv_c[1] - v.uv[1]) * amt,
            ];
            mesh.vertices.push(nv);
        }
        let (ia, ib, ic) = (base, base + 1, base + 2);
        new_indices.extend_from_slice(&[ia, ib, ic]);
        for (o0, o1, e0, e1) in [(a, b, ia, ib), (b, c, ib, ic), (c, a, ic, ia)] {
            new_indices.extend_from_slice(&[o0, o1, e1, o0, e1, e0]);
        }
    }
    mesh.indices = new_indices;
    format!("Inset aplicado em {} faces (amt={amt:.2}, depth={depth:.3}m)", faces.len())
}

fn bevel_faces(mesh: &mut MeshData, faces: &[usize], amount: f32) -> String {
    let amt = amount.clamp(0.02, 0.45);
    inset_faces(mesh, faces, amt, amt * 0.12)
}

fn mirror_mesh(mesh: &mut MeshData, axis: u8) -> String {
    let base_v = mesh.vertices.len() as u32;
    let mut mirrored = Vec::with_capacity(mesh.vertices.len());
    for mut v in mesh.vertices.iter().copied() {
        match axis {
            0 => {
                v.pos[0] = -v.pos[0];
                v.normal[0] = -v.normal[0];
            }
            1 => {
                v.pos[1] = -v.pos[1];
                v.normal[1] = -v.normal[1];
            }
            _ => {
                v.pos[2] = -v.pos[2];
                v.normal[2] = -v.normal[2];
            }
        }
        mirrored.push(v);
    }
    mesh.vertices.extend(mirrored);
    let orig_len = mesh.indices.len();
    for i in (0..orig_len).step_by(3) {
        let a = mesh.indices[i] + base_v;
        let b = mesh.indices[i + 1] + base_v;
        let c = mesh.indices[i + 2] + base_v;
        // Reverse winding after reflection
        mesh.indices.extend_from_slice(&[a, c, b]);
    }
    let ax_name = ["X", "Y", "Z"].get(axis as usize).copied().unwrap_or("X");
    format!("Mirror aplicado no eixo {ax_name}")
}

fn subdivide_mesh(mesh: &mut MeshData) -> String {
    let mut edge_mid: HashMap<(u32, u32), u32> = HashMap::new();
    let mut new_indices = Vec::with_capacity(mesh.indices.len() * 4);

    let mut get_mid = |verts: &mut Vec<Vertex>, a: u32, b: u32| -> u32 {
        let key = if a < b { (a, b) } else { (b, a) };
        if let Some(&idx) = edge_mid.get(&key) {
            return idx;
        }
        let va = verts[a as usize];
        let vb = verts[b as usize];
        let p = ((Vec3::from_array(va.pos) + Vec3::from_array(vb.pos)) * 0.5).to_array();
        let n = ((Vec3::from_array(va.normal) + Vec3::from_array(vb.normal)) * 0.5)
            .normalize_or(Vec3::Y)
            .to_array();
        let uv = [(va.uv[0] + vb.uv[0]) * 0.5, (va.uv[1] + vb.uv[1]) * 0.5];
        let idx = verts.len() as u32;
        verts.push(Vertex {
            pos: p,
            normal: n,
            tangent: va.tangent,
            uv,
            joints: va.joints,
            weights: va.weights,
        });
        edge_mid.insert(key, idx);
        idx
    };

    let orig_tris: Vec<[u32; 3]> = mesh
        .indices
        .chunks_exact(3)
        .map(|t| [t[0], t[1], t[2]])
        .collect();
    for [a, b, c] in orig_tris {
        let ab = get_mid(&mut mesh.vertices, a, b);
        let bc = get_mid(&mut mesh.vertices, b, c);
        let ca = get_mid(&mut mesh.vertices, c, a);
        new_indices.extend_from_slice(&[a, ab, ca, ab, b, bc, ca, bc, c, ab, bc, ca]);
    }
    mesh.indices = new_indices;
    format!("Subdivisão aplicada ({} triângulos)", mesh.tri_count())
}

fn delete_faces(mesh: &mut MeshData, sel: &mut MeshSelection) -> String {
    if sel.faces.is_empty() {
        return "Nenhuma face selecionada para remover".to_string();
    }
    let mut kept = Vec::with_capacity(mesh.indices.len());
    let mut removed = 0usize;
    for (idx, tri) in mesh.indices.chunks_exact(3).enumerate() {
        if sel.faces.contains(&idx) {
            removed += 1;
        } else {
            kept.extend_from_slice(tri);
        }
    }
    mesh.indices = kept;
    sel.faces.clear();
    format!("{removed} faces removidas")
}
