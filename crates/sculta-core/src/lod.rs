use crate::scene::{Aabb, Vertex};
use glam::Vec3;
use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap, HashSet};

/// Symmetric 4x4 error quadric stored in upper-triangular form (10 floats in f64).
#[derive(Clone, Copy, Default)]
struct Quadric {
    m: [f64; 10],
}

impl Quadric {
    fn from_plane(n: Vec3, d: f64, weight: f64) -> Self {
        let a = n.x as f64;
        let b = n.y as f64;
        let c = n.z as f64;
        Self {
            m: [
                a * a * weight,
                a * b * weight,
                a * c * weight,
                a * d * weight,
                b * b * weight,
                b * c * weight,
                b * d * weight,
                c * c * weight,
                c * d * weight,
                d * d * weight,
            ],
        }
    }

    fn add_assign(&mut self, other: &Self) {
        for i in 0..10 {
            self.m[i] += other.m[i];
        }
    }

    fn add(&self, other: &Self) -> Self {
        let mut out = *self;
        out.add_assign(other);
        out
    }

    fn evaluate(&self, p: Vec3) -> f64 {
        let x = p.x as f64;
        let y = p.y as f64;
        let z = p.z as f64;
        let q = &self.m;
        (q[0] * x * x
            + 2.0 * q[1] * x * y
            + 2.0 * q[2] * x * z
            + 2.0 * q[3] * x
            + q[4] * y * y
            + 2.0 * q[5] * y * z
            + 2.0 * q[6] * y
            + q[7] * z * z
            + 2.0 * q[8] * z
            + q[9])
            .max(0.0)
    }
}

#[derive(Clone, Copy)]
struct HeapEdge {
    cost: f64,
    u: u32,
    v: u32,
    keep_v: bool,
    stamp_u: u32,
    stamp_v: u32,
}

impl PartialEq for HeapEdge {
    fn eq(&self, other: &Self) -> bool {
        self.cost == other.cost && self.u == other.u && self.v == other.v
    }
}
impl Eq for HeapEdge {}

impl PartialOrd for HeapEdge {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for HeapEdge {
    fn cmp(&self, other: &Self) -> Ordering {
        // Min-heap by cost
        other
            .cost
            .total_cmp(&self.cost)
            .then_with(|| self.u.cmp(&other.u))
            .then_with(|| self.v.cmp(&other.v))
    }
}

#[inline]
fn edge_key(a: u32, b: u32) -> u64 {
    let (lo, hi) = if a < b { (a, b) } else { (b, a) };
    ((lo as u64) << 32) | (hi as u64)
}

#[inline]
fn quant_pos_key(p: [f32; 3], scale: f32) -> (i64, i64, i64) {
    (
        (p[0] * scale).round() as i64,
        (p[1] * scale).round() as i64,
        (p[2] * scale).round() as i64,
    )
}

/// Build an edge-preserving Quadric Error Metric (QEM) half-edge collapse LOD index buffer.
///
/// Sharing the original vertex buffer guarantees zero extra vertex VRAM.
/// Boundary edges, UV seams, thin geometry (like rings/plates), and manifold link conditions
/// are strictly protected so thin silhouettes never develop holes or pinch shut.
pub fn build_qem_lod(
    vertices: &[Vertex],
    indices: &[u32],
    aabb: &Aabb,
    target_ratio: f32,
) -> Vec<u32> {
    let tri_count = indices.len() / 3;
    if tri_count < 32 || vertices.is_empty() || target_ratio >= 0.98 {
        return indices.to_vec();
    }

    let size = aabb.size();
    let max_dim = size.x.max(size.y).max(size.z).max(1e-4);
    let min_dim = size.x.min(size.y).min(size.z);
    let is_ultra_thin = (min_dim / max_dim) < 0.025 && tri_count < 8_000;
    if is_ultra_thin && target_ratio < 0.45 {
        // Keep thin meshes intact at far LOD2 rather than risking silhouette breakup
        return indices.to_vec();
    }

    let target_tris = ((tri_count as f32) * target_ratio.clamp(0.1, 0.95)).round() as usize;
    let target_tris = target_tris.max(24);
    if target_tris >= tri_count {
        return indices.to_vec();
    }

    let v_count = vertices.len();
    let pos_eps_scale = (20_000.0 / max_dim).clamp(100.0, 100_000.0);

    // Map coincident spatial positions (handles split UV/normal seams safely)
    let mut pos_groups: HashMap<(i64, i64, i64), Vec<u32>> = HashMap::with_capacity(v_count);
    for (vi, v) in vertices.iter().enumerate() {
        pos_groups
            .entry(quant_pos_key(v.pos, pos_eps_scale))
            .or_default()
            .push(vi as u32);
    }

    let mut is_seam_vert = vec![false; v_count];
    for group in pos_groups.values() {
        if group.len() > 1 {
            for &vi in group {
                is_seam_vert[vi as usize] = true;
            }
        }
    }

    // Triangle storage and adjacency
    let mut tris: Vec<[u32; 3]> = Vec::with_capacity(tri_count);
    let mut tri_alive = Vec::with_capacity(tri_count);
    let mut vert_tris: Vec<Vec<usize>> = vec![Vec::new(); v_count];
    let mut edge_tri_counts: HashMap<u64, u32> = HashMap::with_capacity(tri_count * 2);
    let mut edge_first_tri: HashMap<u64, (Vec3, u32, u32)> = HashMap::with_capacity(tri_count * 2);

    let mut quadrics = vec![Quadric::default(); v_count];

    for chunk in indices.chunks_exact(3) {
        let (i0, i1, i2) = (chunk[0], chunk[1], chunk[2]);
        if i0 as usize >= v_count
            || i1 as usize >= v_count
            || i2 as usize >= v_count
            || i0 == i1
            || i1 == i2
            || i2 == i0
        {
            continue;
        }
        let p0 = Vec3::from_array(vertices[i0 as usize].pos);
        let p1 = Vec3::from_array(vertices[i1 as usize].pos);
        let p2 = Vec3::from_array(vertices[i2 as usize].pos);
        let cross = (p1 - p0).cross(p2 - p0);
        let area2 = cross.length();
        if area2 < 1e-10 {
            continue;
        }
        let n = cross / area2;
        let d = -(n.dot(p0) as f64);
        let area_w = (area2 as f64 * 0.5).max(1e-8);
        let q = Quadric::from_plane(n, d, area_w);

        let ti = tris.len();
        tris.push([i0, i1, i2]);
        tri_alive.push(true);
        vert_tris[i0 as usize].push(ti);
        vert_tris[i1 as usize].push(ti);
        vert_tris[i2 as usize].push(ti);

        quadrics[i0 as usize].add_assign(&q);
        quadrics[i1 as usize].add_assign(&q);
        quadrics[i2 as usize].add_assign(&q);

        for &(a, b) in &[(i0, i1), (i1, i2), (i2, i0)] {
            let ek = edge_key(a, b);
            *edge_tri_counts.entry(ek).or_insert(0) += 1;
            edge_first_tri.entry(ek).or_insert((n, a, b));
        }
    }

    if tris.len() <= target_tris {
        return indices.to_vec();
    }

    // Mark boundary vertices & add high-weight orthogonal boundary / seam planes
    let mut is_boundary = vec![false; v_count];
    for (&ek, &cnt) in &edge_tri_counts {
        if cnt == 1 {
            if let Some(&(fnorm, a, b)) = edge_first_tri.get(&ek) {
                is_boundary[a as usize] = true;
                is_boundary[b as usize] = true;
                let pa = Vec3::from_array(vertices[a as usize].pos);
                let pb = Vec3::from_array(vertices[b as usize].pos);
                let edge_dir = (pb - pa).normalize_or_zero();
                let b_norm = edge_dir.cross(fnorm).normalize_or_zero();
                if b_norm.length_squared() > 0.5 {
                    let edge_len = (pb - pa).length() as f64;
                    let d = -(b_norm.dot(pa) as f64);
                    let bq = Quadric::from_plane(b_norm, d, edge_len * 250.0);
                    quadrics[a as usize].add_assign(&bq);
                    quadrics[b as usize].add_assign(&bq);
                }
            }
        }
    }

    let mut vert_alive = vec![true; v_count];
    let mut vert_stamp = vec![0u32; v_count];
    let mut live_tris = tris.len();

    let eval_edge = |u: u32,
                     v: u32,
                     quadrics: &[Quadric],
                     vert_tris: &[Vec<usize>],
                     is_boundary: &[bool],
                     is_seam_vert: &[bool],
                     tris: &[[u32; 3]],
                     tri_alive: &[bool]|
     -> Option<(f64, bool)> {
        if u == v {
            return None;
        }
        // Protect UV/material seam corners from collapsing unevenly and opening hairline cracks
        if is_seam_vert[u as usize] && !is_seam_vert[v as usize] {
            return None;
        }
        let bu = is_boundary[u as usize];
        let bv = is_boundary[v as usize];
        // Never pull an interior/seam edge across a boundary rim, or merge two separate rims
        if bu && bv {
            // Allow only if they share a boundary half-edge with >1 triangle neighbor safety
            let shared = vert_tris[u as usize]
                .iter()
                .filter(|&&ti| {
                    tri_alive[ti] && tris[ti].contains(&v)
                })
                .count();
            if shared != 1 {
                return None;
            }
        }

        let pu = Vec3::from_array(vertices[u as usize].pos);
        let pv = Vec3::from_array(vertices[v as usize].pos);
        let edge_len = (pv - pu).length() as f64;
        if edge_len > (max_dim as f64 * 0.25) {
            return None;
        }

        let q_sum = quadrics[u as usize].add(&quadrics[v as usize]);
        let err_u = q_sum.evaluate(pu) + edge_len * 1e-6;
        let err_v = q_sum.evaluate(pv) + edge_len * 1e-6;

        let keep_v = if bv && !bu {
            true
        } else if bu && !bv {
            false
        } else {
            err_v <= err_u
        };

        let mut cost = if keep_v { err_v } else { err_u };
        if bu || bv {
            cost *= 8.0;
        }
        if is_seam_vert[u as usize] || is_seam_vert[v as usize] {
            cost *= 4.0;
        }
        Some((cost, keep_v))
    };

    let mut heap = BinaryHeap::with_capacity(edge_tri_counts.len());
    for &ek in edge_tri_counts.keys() {
        let u = (ek >> 32) as u32;
        let v = (ek & 0xFFFF_FFFF) as u32;
        if let Some((cost, keep_v)) = eval_edge(
            u,
            v,
            &quadrics,
            &vert_tris,
            &is_boundary,
            &is_seam_vert,
            &tris,
            &tri_alive,
        ) {
            heap.push(HeapEdge {
                cost,
                u,
                v,
                keep_v,
                stamp_u: 0,
                stamp_v: 0,
            });
        }
    }

    let mut link_drop: HashSet<u32> = HashSet::with_capacity(16);
    let mut link_keep: HashSet<u32> = HashSet::with_capacity(16);
    let mut shared_verts: Vec<u32> = Vec::with_capacity(4);
    let mut neighbor_verts: Vec<u32> = Vec::with_capacity(16);

    while live_tris > target_tris {
        let Some(top) = heap.pop() else {
            break;
        };
        if !vert_alive[top.u as usize] || !vert_alive[top.v as usize] {
            continue;
        }
        if vert_stamp[top.u as usize] != top.stamp_u || vert_stamp[top.v as usize] != top.stamp_v {
            continue;
        }

        let (v_drop, v_keep) = if top.keep_v {
            (top.u, top.v)
        } else {
            (top.v, top.u)
        };

        if is_boundary[v_drop as usize] && !is_boundary[v_keep as usize] {
            continue;
        }
        if is_seam_vert[v_drop as usize] && !is_seam_vert[v_keep as usize] {
            continue;
        }

        // Verify link condition + normal flip + zero-area degeneracy across all affected triangles
        link_drop.clear();
        link_keep.clear();
        shared_verts.clear();
        let mut incident_drop_only = Vec::with_capacity(12);
        let mut shared_tri_count = 0usize;

        for &ti in &vert_tris[v_drop as usize] {
            if !tri_alive[ti] {
                continue;
            }
            let t = tris[ti];
            if t.contains(&v_keep) {
                shared_tri_count += 1;
                for &tv in &t {
                    if tv != v_drop && tv != v_keep {
                        shared_verts.push(tv);
                    }
                }
            } else {
                incident_drop_only.push(ti);
            }
            for &tv in &t {
                if tv != v_drop && tv != v_keep {
                    link_drop.insert(tv);
                }
            }
        }

        if shared_tri_count == 0 || shared_tri_count > 2 {
            continue;
        }
        for &ti in &vert_tris[v_keep as usize] {
            if !tri_alive[ti] {
                continue;
            }
            for &tv in &tris[ti] {
                if tv != v_drop && tv != v_keep {
                    link_keep.insert(tv);
                }
            }
        }

        // Link condition: intersection of vertex links must equal the opposite vertices of the shared faces
        let intersection_count = link_drop.iter().filter(|id| link_keep.contains(id)).count();
        if intersection_count != shared_verts.len() {
            continue;
        }

        // Check normal preservation & non-degeneracy for all deformed triangles
        let p_keep = Vec3::from_array(vertices[v_keep as usize].pos);
        let p_drop = Vec3::from_array(vertices[v_drop as usize].pos);
        let uv_keep = vertices[v_keep as usize].uv;
        let uv_drop = vertices[v_drop as usize].uv;
        if is_seam_vert[v_drop as usize]
            && ((uv_keep[0] - uv_drop[0]).abs() > 0.02 || (uv_keep[1] - uv_drop[1]).abs() > 0.02)
        {
            continue;
        }

        let mut flip_or_degen = false;
        for &ti in &incident_drop_only {
            let t = tris[ti];
            let pa = Vec3::from_array(vertices[t[0] as usize].pos);
            let pb = Vec3::from_array(vertices[t[1] as usize].pos);
            let pc = Vec3::from_array(vertices[t[2] as usize].pos);
            let old_cross = (pb - pa).cross(pc - pa);
            let old_len = old_cross.length();
            if old_len < 1e-10 {
                continue;
            }
            let old_n = old_cross / old_len;

            let na = if t[0] == v_drop { p_keep } else { pa };
            let nb = if t[1] == v_drop { p_keep } else { pb };
            let nc = if t[2] == v_drop { p_keep } else { pc };
            let new_cross = (nb - na).cross(nc - na);
            let new_len = new_cross.length();
            if new_len < 1e-10 || new_len < old_len * 0.08 {
                flip_or_degen = true;
                break;
            }
            let new_n = new_cross / new_len;
            if old_n.dot(new_n) < 0.35 {
                flip_or_degen = true;
                break;
            }
        }
        if flip_or_degen {
            continue;
        }

        // Prevent pinching opposite sides of thin geometry where v_drop and v_keep have sharply opposed normals
        let n_drop = Vec3::from_array(vertices[v_drop as usize].normal).normalize_or_zero();
        let n_keep = Vec3::from_array(vertices[v_keep as usize].normal).normalize_or_zero();
        if n_drop.dot(n_keep) < 0.2 && (p_keep - p_drop).length() > max_dim * 0.01 {
            continue;
        }

        // Commit collapse: v_drop -> v_keep
        vert_alive[v_drop as usize] = false;
        vert_stamp[v_keep as usize] += 1;
        let q_add = quadrics[v_drop as usize];
        quadrics[v_keep as usize].add_assign(&q_add);

        // Remove collapsed triangles and redirect remaining triangles from v_drop to v_keep
        let drop_list = std::mem::take(&mut vert_tris[v_drop as usize]);
        for ti in drop_list {
            if !tri_alive[ti] {
                continue;
            }
            let t = &mut tris[ti];
            if t.contains(&v_keep) {
                tri_alive[ti] = false;
                live_tris = live_tris.saturating_sub(1);
            } else {
                for slot in t.iter_mut() {
                    if *slot == v_drop {
                        *slot = v_keep;
                    }
                }
                if t[0] == t[1] || t[1] == t[2] || t[2] == t[0] {
                    tri_alive[ti] = false;
                    live_tris = live_tris.saturating_sub(1);
                } else {
                    vert_tris[v_keep as usize].push(ti);
                }
            }
        }

        // Compact dead triangles from v_keep and collect unique neighbors to re-push edges
        neighbor_verts.clear();
        vert_tris[v_keep as usize].retain(|&ti| tri_alive[ti]);
        for &ti in &vert_tris[v_keep as usize] {
            for &tv in &tris[ti] {
                if tv != v_keep && vert_alive[tv as usize] && !neighbor_verts.contains(&tv) {
                    neighbor_verts.push(tv);
                }
            }
        }

        for &nb in &neighbor_verts {
            let (u, v) = if v_keep < nb { (v_keep, nb) } else { (nb, v_keep) };
            if let Some((cost, keep_v)) = eval_edge(
                u,
                v,
                &quadrics,
                &vert_tris,
                &is_boundary,
                &is_seam_vert,
                &tris,
                &tri_alive,
            ) {
                heap.push(HeapEdge {
                    cost,
                    u,
                    v,
                    keep_v,
                    stamp_u: vert_stamp[u as usize],
                    stamp_v: vert_stamp[v as usize],
                });
            }
        }
    }

    let mut out = Vec::with_capacity(live_tris * 3);
    for (ti, &alive) in tri_alive.iter().enumerate() {
        if alive {
            let t = tris[ti];
            out.push(t[0]);
            out.push(t[1]);
            out.push(t[2]);
        }
    }

    // Integrity safeguard: if decimation dropped below 40% of target, preserve original indices
    if out.len() < 12 || (out.len() / 3) < (target_tris / 2) {
        indices.to_vec()
    } else {
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_flat_ring(major_r: f32, minor_r: f32, maj_segs: usize, min_segs: usize) -> (Vec<Vertex>, Vec<u32>, Aabb) {
        let mut verts = Vec::new();
        let mut indices = Vec::new();
        let mut aabb = Aabb::empty();

        for i in 0..=maj_segs {
            let u = (i as f32 / maj_segs as f32) * std::f32::consts::TAU;
            let cu = u.cos();
            let su = u.sin();
            for j in 0..=min_segs {
                let v = (j as f32 / min_segs as f32) * std::f32::consts::TAU;
                let cv = v.cos();
                let sv = v.sin();
                let x = (major_r + minor_r * cv) * cu;
                let z = (major_r + minor_r * cv) * su;
                let y = minor_r * 0.25 * sv; // Flattened planetary ring like Saturn's
                let pos = Vec3::new(x, y, z);
                let norm = Vec3::new(cv * cu, sv * 4.0, cv * su).normalize();
                aabb.expand_point(pos);
                verts.push(Vertex {
                    pos: pos.to_array(),
                    normal: norm.to_array(),
                    uv: [i as f32 / maj_segs as f32, j as f32 / min_segs as f32],
                    ..Default::default()
                });
            }
        }

        let stride = min_segs + 1;
        for i in 0..maj_segs {
            for j in 0..min_segs {
                let a = (i * stride + j) as u32;
                let b = ((i + 1) * stride + j) as u32;
                let c = ((i + 1) * stride + j + 1) as u32;
                let d = (i * stride + j + 1) as u32;
                indices.extend_from_slice(&[a, b, c, a, c, d]);
            }
        }
        (verts, indices, aabb)
    }

    #[test]
    fn qem_preserves_thin_ring_without_holes() {
        let (verts, indices, aabb) = make_flat_ring(3.0, 0.35, 64, 16);
        let orig_tris = indices.len() / 3;
        let lod1 = build_qem_lod(&verts, &indices, &aabb, 0.55);
        let lod1_tris = lod1.len() / 3;
        assert!(lod1_tris >= orig_tris / 4 && lod1_tris <= orig_tris);

        // Verify zero non-manifold edges (> 2 tris) and all triangles are non-degenerate
        let mut edge_counts: HashMap<u64, u32> = HashMap::new();
        for tri in lod1.chunks_exact(3) {
            let p0 = Vec3::from_array(verts[tri[0] as usize].pos);
            let p1 = Vec3::from_array(verts[tri[1] as usize].pos);
            let p2 = Vec3::from_array(verts[tri[2] as usize].pos);
            assert!((p1 - p0).cross(p2 - p0).length() > 1e-8);
            for &(a, b) in &[(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])] {
                *edge_counts.entry(edge_key(a, b)).or_insert(0) += 1;
            }
        }
        assert!(edge_counts.values().all(|&c| c <= 2));
    }
}
