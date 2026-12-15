use crate::scene::MeshData;
use anyhow::Result;
use glam::{Vec2, Vec3};
use image::{Rgba, RgbaImage};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::path::Path;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UvOverlap {
    pub tri_a: usize,
    pub tri_b: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UvAnalysis {
    pub triangles: usize,
    pub islands: usize,
    pub overlap_pairs: usize,
    pub coverage: f32,
    pub avg_distortion: f32,
    pub texel_density_1024: f32,
}

pub fn uv_islands(mesh: &MeshData) -> Vec<Vec<usize>> {
    let tris = mesh.tri_count();
    if tris == 0 {
        return Vec::new();
    }
    // Group triangles that share quantized UV vertex coordinates
    let mut uv_vert_to_tris: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
    for (t_idx, tri) in mesh.indices.chunks_exact(3).enumerate() {
        for &vi in tri {
            if let Some(v) = mesh.vertices.get(vi as usize) {
                let q = ((v.uv[0] * 10000.0).round() as i32, (v.uv[1] * 10000.0).round() as i32);
                uv_vert_to_tris.entry(q).or_default().push(t_idx);
            }
        }
    }

    let mut adj = vec![Vec::<usize>::new(); tris];
    for group in uv_vert_to_tris.values() {
        if group.len() > 1 && group.len() < 64 {
            for i in 0..group.len() {
                for j in (i + 1)..group.len() {
                    adj[group[i]].push(group[j]);
                    adj[group[j]].push(group[i]);
                }
            }
        }
    }

    let mut visited = vec![false; tris];
    let mut islands = Vec::new();
    let mut queue = VecDeque::new();
    for start in 0..tris {
        if visited[start] {
            continue;
        }
        visited[start] = true;
        queue.push_back(start);
        let mut comp = Vec::new();
        while let Some(u) = queue.pop_front() {
            comp.push(u);
            for &w in &adj[u] {
                if !visited[w] {
                    visited[w] = true;
                    queue.push_back(w);
                }
            }
        }
        islands.push(comp);
    }
    islands
}

pub fn analyze_uvs(mesh: &MeshData) -> (UvAnalysis, Vec<UvOverlap>) {
    let tris = mesh.tri_count();
    if tris == 0 {
        return (
            UvAnalysis {
                triangles: 0,
                islands: 0,
                overlap_pairs: 0,
                coverage: 0.0,
                avg_distortion: 0.0,
                texel_density_1024: 0.0,
            },
            Vec::new(),
        );
    }

    let islands = uv_islands(mesh);
    let mut uv_area_sum = 0.0f32;
    let mut world_area_sum = 0.0f32;
    let mut tri_uvs: Vec<[Vec2; 3]> = Vec::with_capacity(tris);
    let mut tri_boxes: Vec<(Vec2, Vec2)> = Vec::with_capacity(tris);

    for tri in mesh.indices.chunks_exact(3) {
        let p0 = Vec3::from_array(mesh.vertices[tri[0] as usize].pos);
        let p1 = Vec3::from_array(mesh.vertices[tri[1] as usize].pos);
        let p2 = Vec3::from_array(mesh.vertices[tri[2] as usize].pos);
        world_area_sum += 0.5 * (p1 - p0).cross(p2 - p0).length();

        let u0 = Vec2::from_array(mesh.vertices[tri[0] as usize].uv);
        let u1 = Vec2::from_array(mesh.vertices[tri[1] as usize].uv);
        let u2 = Vec2::from_array(mesh.vertices[tri[2] as usize].uv);
        let ua = 0.5 * ((u1.x - u0.x) * (u2.y - u0.y) - (u2.x - u0.x) * (u1.y - u0.y)).abs();
        uv_area_sum += ua;

        let bmin = u0.min(u1).min(u2);
        let bmax = u0.max(u1).max(u2);
        tri_uvs.push([u0, u1, u2]);
        tri_boxes.push((bmin, bmax));
    }

    // Spatial hash grid for fast overlap checks on large meshes
    let grid_n = 16;
    let mut cells: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
    for (ti, (bmin, bmax)) in tri_boxes.iter().enumerate() {
        let x0 = (bmin.x * grid_n as f32).floor() as i32;
        let x1 = (bmax.x * grid_n as f32).floor() as i32;
        let y0 = (bmin.y * grid_n as f32).floor() as i32;
        let y1 = (bmax.y * grid_n as f32).floor() as i32;
        for cx in x0..=x1.min(x0 + 4) {
            for cy in y0..=y1.min(y0 + 4) {
                cells.entry((cx, cy)).or_default().push(ti);
            }
        }
    }

    let mut checked: HashSet<u64> = HashSet::new();
    let mut overlaps = Vec::new();
    for bucket in cells.values() {
        for i in 0..bucket.len() {
            let a = bucket[i];
            for j in (i + 1)..bucket.len() {
                let b = bucket[j];
                let (lo, hi) = if a < b { (a, b) } else { (b, a) };
                let key = ((lo as u64) << 32) | (hi as u64);
                if !checked.insert(key) {
                    continue;
                }
                let (min_a, max_a) = tri_boxes[lo];
                let (min_b, max_b) = tri_boxes[hi];
                if max_a.x <= min_b.x || max_b.x <= min_a.x || max_a.y <= min_b.y || max_b.y <= min_a.y {
                    continue;
                }
                if triangles_overlap_2d(tri_uvs[lo], tri_uvs[hi]) {
                    overlaps.push(UvOverlap { tri_a: lo, tri_b: hi });
                    if overlaps.len() >= 2000 {
                        break;
                    }
                }
            }
            if overlaps.len() >= 2000 {
                break;
            }
        }
        if overlaps.len() >= 2000 {
            break;
        }
    }

    let texel_density = if world_area_sum > 1e-6 {
        (uv_area_sum.sqrt() * 1024.0) / world_area_sum.sqrt()
    } else {
        0.0
    };
    let ratio = if world_area_sum > 1e-6 {
        (uv_area_sum / world_area_sum - 1.0).abs().min(10.0)
    } else {
        0.0
    };

    (
        UvAnalysis {
            triangles: tris,
            islands: islands.len(),
            overlap_pairs: overlaps.len(),
            coverage: (uv_area_sum * 100.0).min(100.0),
            avg_distortion: ratio,
            texel_density_1024: texel_density,
        },
        overlaps,
    )
}

fn triangles_overlap_2d(a: [Vec2; 3], b: [Vec2; 3]) -> bool {
    // Reject near-zero area or vertex-sharing triangles with zero interior intersection via SAT shrink
    let ca = (a[0] + a[1] + a[2]) / 3.0;
    let cb = (b[0] + b[1] + b[2]) / 3.0;
    let sa = a.map(|p| p.lerp(ca, 0.02));
    let sb = b.map(|p| p.lerp(cb, 0.02));

    let check_axes = |t1: [Vec2; 3], t2: [Vec2; 3]| -> bool {
        for i in 0..3 {
            let e = t1[(i + 1) % 3] - t1[i];
            let axis = Vec2::new(-e.y, e.x);
            if axis.length_squared() < 1e-12 {
                continue;
            }
            let (mut min1, mut max1) = (f32::INFINITY, f32::NEG_INFINITY);
            for p in t1 {
                let d = p.dot(axis);
                min1 = min1.min(d);
                max1 = max1.max(d);
            }
            let (mut min2, mut max2) = (f32::INFINITY, f32::NEG_INFINITY);
            for p in t2 {
                let d = p.dot(axis);
                min2 = min2.min(d);
                max2 = max2.max(d);
            }
            if max1 <= min2 || max2 <= min1 {
                return false;
            }
        }
        true
    };

    check_axes(sa, sb) && check_axes(sb, sa)
}

pub fn unwrap_box(mesh: &mut MeshData) {
    let mut new_verts = Vec::with_capacity(mesh.indices.len());
    let mut new_indices = Vec::with_capacity(mesh.indices.len());

    for tri in mesh.indices.chunks_exact(3) {
        let p0 = Vec3::from_array(mesh.vertices[tri[0] as usize].pos);
        let p1 = Vec3::from_array(mesh.vertices[tri[1] as usize].pos);
        let p2 = Vec3::from_array(mesh.vertices[tri[2] as usize].pos);
        let n = (p1 - p0).cross(p2 - p0).abs();

        let base = new_verts.len() as u32;
        for &vi in tri {
            let mut v = mesh.vertices[vi as usize];
            let p = Vec3::from_array(v.pos);
            v.uv = if n.y >= n.x && n.y >= n.z {
                [p.x, p.z]
            } else if n.x >= n.y && n.x >= n.z {
                [p.z, p.y]
            } else {
                [p.x, p.y]
            };
            new_verts.push(v);
        }
        new_indices.extend_from_slice(&[base, base + 1, base + 2]);
    }
    mesh.vertices = new_verts;
    mesh.indices = new_indices;
    pack_uvs(mesh, 0.01);
}

pub fn pack_uvs(mesh: &mut MeshData, margin: f32) {
    let islands = uv_islands(mesh);
    if islands.is_empty() {
        return;
    }

    // Collect unique vertex indices per island (duplicate shared vertices across island boundaries cleanly)
    struct IslandBox {
        verts: Vec<usize>,
        min: Vec2,
        size: Vec2,
    }

    let mut items: Vec<IslandBox> = Vec::with_capacity(islands.len());
    for isl in &islands {
        let mut vset = HashSet::new();
        for &t in isl {
            if let Some(tri) = mesh.indices.chunks_exact(3).nth(t) {
                vset.insert(tri[0] as usize);
                vset.insert(tri[1] as usize);
                vset.insert(tri[2] as usize);
            }
        }
        let mut bmin = Vec2::splat(f32::INFINITY);
        let mut bmax = Vec2::splat(f32::NEG_INFINITY);
        for &vi in &vset {
            let uv = Vec2::from_array(mesh.vertices[vi].uv);
            bmin = bmin.min(uv);
            bmax = bmax.max(uv);
        }
        let sz = (bmax - bmin).max(Vec2::splat(1e-4));
        items.push(IslandBox {
            verts: vset.into_iter().collect(),
            min: bmin,
            size: sz,
        });
    }

    items.sort_by(|a, b| b.size.y.total_cmp(&a.size.y));

    let total_area: f32 = items.iter().map(|i| i.size.x * i.size.y).sum();
    let target_width = (total_area.sqrt() * 1.2).max(1.0);
    let pad = margin * target_width;

    let mut placements: Vec<(Vec2, &IslandBox)> = Vec::with_capacity(items.len());
    let (mut cur_x, mut cur_y, mut row_h) = (pad, pad, 0.0f32);
    let mut used_w = target_width;

    for it in &items {
        if cur_x + it.size.x + pad > target_width && cur_x > pad {
            cur_x = pad;
            cur_y += row_h + pad;
            row_h = 0.0;
        }
        placements.push((Vec2::new(cur_x, cur_y), it));
        cur_x += it.size.x + pad;
        used_w = used_w.max(cur_x);
        row_h = row_h.max(it.size.y);
    }
    let total_h = (cur_y + row_h + pad).max(1e-4);
    let scale = 1.0 / used_w.max(total_h);

    for (pos, it) in placements {
        for &vi in &it.verts {
            let uv = Vec2::from_array(mesh.vertices[vi].uv);
            let mapped = ((uv - it.min) + pos) * scale;
            mesh.vertices[vi].uv = mapped.to_array();
        }
    }
    mesh.dirty = true;
    mesh.geometry_version = mesh.geometry_version.wrapping_add(1);
}

pub fn export_uv_guides(mesh: &MeshData, size: u32, out_dir: impl AsRef<Path>) -> Result<(String, String)> {
    let dir = out_dir.as_ref();
    fs::create_dir_all(dir)?;

    let mut layout = RgbaImage::from_pixel(size, size, Rgba([16, 18, 24, 255]));
    let mut wire = RgbaImage::from_pixel(size, size, Rgba([10, 12, 16, 255]));

    for tri in mesh.indices.chunks_exact(3) {
        let u0 = Vec2::from_array(mesh.vertices[tri[0] as usize].uv) * (size as f32);
        let u1 = Vec2::from_array(mesh.vertices[tri[1] as usize].uv) * (size as f32);
        let u2 = Vec2::from_array(mesh.vertices[tri[2] as usize].uv) * (size as f32);
        raster_tri_rgba(&mut layout, u0, u1, u2, Rgba([82, 130, 190, 255]));
        draw_line(&mut wire, u0, u1, Rgba([245, 158, 11, 255]));
        draw_line(&mut wire, u1, u2, Rgba([245, 158, 11, 255]));
        draw_line(&mut wire, u2, u0, Rgba([245, 158, 11, 255]));
    }

    let layout_path = dir.join("uv-layout.png");
    let wire_path = dir.join("uv-wire.png");
    layout.save(&layout_path)?;
    wire.save(&wire_path)?;
    Ok((
        layout_path.to_string_lossy().to_string(),
        wire_path.to_string_lossy().to_string(),
    ))
}

fn draw_line(img: &mut RgbaImage, a: Vec2, b: Vec2, col: Rgba<u8>) {
    let (w, h) = (img.width() as i32, img.height() as i32);
    let steps = (b - a).length().ceil().max(1.0) as i32;
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let p = a.lerp(b, t);
        let x = p.x.round() as i32;
        let y = p.y.round() as i32;
        if x >= 0 && x < w && y >= 0 && y < h {
            img.put_pixel(x as u32, y as u32, col);
        }
    }
}

fn raster_tri_rgba(img: &mut RgbaImage, a: Vec2, b: Vec2, c: Vec2, col: Rgba<u8>) {
    let (w, h) = (img.width() as i32, img.height() as i32);
    let min_x = a.x.min(b.x).min(c.x).floor().max(0.0) as i32;
    let max_x = a.x.max(b.x).max(c.x).ceil().min((w - 1) as f32) as i32;
    let min_y = a.y.min(b.y).min(c.y).floor().max(0.0) as i32;
    let max_y = a.y.max(b.y).max(c.y).ceil().min((h - 1) as f32) as i32;

    let edge = |p: Vec2, q: Vec2, r: Vec2| (r.x - p.x) * (q.y - p.y) - (r.y - p.y) * (q.x - p.x);
    let area = edge(a, b, c);
    if area.abs() < 1e-4 {
        return;
    }

    for y in min_y..=max_y {
        for x in min_x..=max_x {
            let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
            let w0 = edge(b, c, p) / area;
            let w1 = edge(c, a, p) / area;
            let w2 = edge(a, b, p) / area;
            if w0 >= 0.0 && w1 >= 0.0 && w2 >= 0.0 {
                img.put_pixel(x as u32, y as u32, col);
            }
        }
    }
}
