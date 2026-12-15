use crate::scene::*;
use anyhow::{anyhow, Context, Result};
use glam::{Mat4, Quat, Vec2, Vec3};
use gltf::animation::util::ReadOutputs;
use rayon::prelude::*;
use std::collections::HashSet;
use std::fs;
use std::path::Path;

pub fn load_scene_from_path(path: impl AsRef<Path>, max_tex_dim: u32) -> Result<Scene> {
    let p = path.as_ref();
    let ext = p
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();
    let name = p
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Cena")
        .to_string();

    if ext == "obj" {
        let mut s = load_obj_from_path(p, &name)?;
        s.source_path = Some(p.to_string_lossy().to_string());
        return Ok(s);
    }

    let bytes = fs::read(p).with_context(|| format!("Falha ao ler arquivo {}", p.display()))?;
    let base_dir = p.parent();
    let mut scene = load_glb_or_gltf_bytes(&bytes, base_dir, &name, max_tex_dim)?;
    scene.source_path = Some(p.to_string_lossy().to_string());
    Ok(scene)
}

pub fn load_scene_from_bytes(bytes: &[u8], name: &str, max_tex_dim: u32) -> Result<Scene> {
    load_glb_or_gltf_bytes(bytes, None, name, max_tex_dim)
}

fn load_glb_or_gltf_bytes(
    bytes: &[u8],
    base_dir: Option<&Path>,
    name: &str,
    max_tex_dim: u32,
) -> Result<Scene> {
    let gltf_doc = gltf::Gltf::from_slice(bytes).context("Falha ao interpretar arquivo GLB/glTF")?;
    let buffers = gltf::import_buffers(&gltf_doc.document, base_dir, gltf_doc.blob.clone())
        .context("Falha ao importar buffers do GLB/glTF")?;

    // Collect raw image payloads first so we can decode & resize in parallel via Rayon.
    let raw_images: Vec<(String, Vec<u8>)> = gltf_doc
        .document
        .images()
        .enumerate()
        .map(|(idx, img)| {
            let img_name = img
                .name()
                .map(str::to_string)
                .unwrap_or_else(|| format!("tex_{idx}"));
            let data = match img.source() {
                gltf::image::Source::View { view, .. } => {
                    let buf = &buffers[view.buffer().index()];
                    let off = view.offset();
                    buf[off..off + view.length()].to_vec()
                }
                gltf::image::Source::Uri { uri, .. } => {
                    if let Some(rest) = uri.strip_prefix("data:") {
                        decode_data_uri(rest).unwrap_or_default()
                    } else if let Some(dir) = base_dir {
                        fs::read(dir.join(uri)).unwrap_or_default()
                    } else {
                        Vec::new()
                    }
                }
            };
            (img_name, data)
        })
        .collect();

    // Mark which textures are used as sRGB (albedo / emissive) vs linear (normal / ORM)
    let mut srgb_flags = vec![false; raw_images.len()];
    for mat in gltf_doc.document.materials() {
        if let Some(info) = mat.pbr_metallic_roughness().base_color_texture() {
            let img_idx = info.texture().source().index();
            if img_idx < srgb_flags.len() {
                srgb_flags[img_idx] = true;
            }
        }
        if let Some(info) = mat.emissive_texture() {
            let img_idx = info.texture().source().index();
            if img_idx < srgb_flags.len() {
                srgb_flags[img_idx] = true;
            }
        }
    }

    let textures: Vec<TextureData> = raw_images
        .into_par_iter()
        .enumerate()
        .map(|(idx, (tex_name, raw))| {
            let srgb = *srgb_flags.get(idx).unwrap_or(&false);
            if raw.is_empty() {
                return TextureData {
                    name: tex_name,
                    width: 1,
                    height: 1,
                    rgba: vec![255, 255, 255, 255],
                    srgb,
                };
            }
            match image::load_from_memory(&raw) {
                Ok(mut dyn_img) => {
                    let (w, h) = (dyn_img.width(), dyn_img.height());
                    if max_tex_dim > 0 && (w > max_tex_dim || h > max_tex_dim) {
                        dyn_img = dyn_img.resize(
                            max_tex_dim,
                            max_tex_dim,
                            image::imageops::FilterType::Triangle,
                        );
                    }
                    let rgba = dyn_img.to_rgba8();
                    TextureData {
                        name: tex_name,
                        width: rgba.width(),
                        height: rgba.height(),
                        rgba: rgba.into_raw(),
                        srgb,
                    }
                }
                Err(_) => TextureData {
                    name: tex_name,
                    width: 1,
                    height: 1,
                    rgba: vec![255, 255, 255, 255],
                    srgb,
                },
            }
        })
        .collect();

    // Materials
    let mut materials: Vec<MaterialData> = gltf_doc
        .document
        .materials()
        .enumerate()
        .map(|(idx, mat)| {
            let pbr = mat.pbr_metallic_roughness();
            let alpha_mode = match mat.alpha_mode() {
                gltf::material::AlphaMode::Opaque => AlphaMode::Opaque,
                gltf::material::AlphaMode::Mask => AlphaMode::Mask,
                gltf::material::AlphaMode::Blend => AlphaMode::Blend,
            };
            MaterialData {
                name: mat
                    .name()
                    .map(str::to_string)
                    .unwrap_or_else(|| format!("Material_{idx}")),
                base_color: pbr.base_color_factor(),
                metallic: pbr.metallic_factor(),
                roughness: pbr.roughness_factor(),
                emissive: mat.emissive_factor(),
                alpha_mode,
                alpha_cutoff: mat.alpha_cutoff().unwrap_or(0.5),
                double_sided: mat.double_sided(),
                albedo_tex: pbr.base_color_texture().map(|t| t.texture().source().index()),
                normal_tex: mat.normal_texture().map(|t| t.texture().source().index()),
                orm_tex: pbr
                    .metallic_roughness_texture()
                    .map(|t| t.texture().source().index())
                    .or_else(|| mat.occlusion_texture().map(|t| t.texture().source().index())),
                emissive_tex: mat.emissive_texture().map(|t| t.texture().source().index()),
                normal_scale: mat.normal_texture().map(|t| t.scale()).unwrap_or(1.0),
                ao_strength: mat.occlusion_texture().map(|t| t.strength()).unwrap_or(1.0),
            }
        })
        .collect();

    if materials.is_empty() {
        materials.push(MaterialData::default());
    }

    // Flatten glTF mesh primitives into MeshData entries and remember mesh -> Vec<primitive_idx>
    let mut raw_prims: Vec<(String, gltf::Primitive)> = Vec::new();
    let mut gltf_mesh_to_prims: Vec<Vec<usize>> = Vec::new();
    for (m_idx, mesh) in gltf_doc.document.meshes().enumerate() {
        let base_name = mesh
            .name()
            .map(str::to_string)
            .unwrap_or_else(|| format!("Mesh_{m_idx}"));
        let mut prim_indices = Vec::new();
        for (p_i, prim) in mesh.primitives().enumerate() {
            let pname = if mesh.primitives().len() > 1 {
                format!("{base_name}_p{p_i}")
            } else {
                base_name.clone()
            };
            let idx = raw_prims.len();
            raw_prims.push((pname, prim));
            prim_indices.push(idx);
        }
        gltf_mesh_to_prims.push(prim_indices);
    }

    // Extract primitive geometry sequentially (borrows glTF document), then compute normals/tangents/LODs in parallel.
    let extracted: Vec<MeshData> = raw_prims
        .into_iter()
        .map(|(pname, prim)| extract_primitive(&pname, &prim, &buffers))
        .collect();

    let meshes: Vec<MeshData> = extracted
        .into_par_iter()
        .map(|mut mesh| {
            finalize_mesh_geometry(&mut mesh);
            mesh
        })
        .collect();

    // Nodes
    let total_nodes = gltf_doc.document.nodes().len();
    let mut nodes: Vec<SceneNode> = vec![SceneNode::default(); total_nodes];
    let mut has_parent = vec![false; total_nodes];

    for n in gltf_doc.document.nodes() {
        let idx = n.index();
        let (tr, rot, sc) = n.transform().decomposed();
        let children: Vec<usize> = n.children().map(|c| c.index()).collect();
        for &ch in &children {
            if ch < total_nodes {
                has_parent[ch] = true;
            }
        }
        let primitives = n
            .mesh()
            .and_then(|m| gltf_mesh_to_prims.get(m.index()).cloned())
            .unwrap_or_default();
        nodes[idx] = SceneNode {
            id: idx,
            name: n
                .name()
                .map(str::to_string)
                .unwrap_or_else(|| format!("Node_{idx}")),
            parent: None,
            children,
            translation: Vec3::from_array(tr),
            rotation: Quat::from_xyzw(rot[0], rot[1], rot[2], rot[3]).normalize(),
            scale: Vec3::from_array(sc),
            primitives,
            skin_idx: n.skin().map(|s| s.index()),
            visible: true,
            world_matrix: Mat4::IDENTITY,
            aabb_world: Aabb::empty(),
        };
    }

    for i in 0..total_nodes {
        let chs = nodes[i].children.clone();
        for ch in chs {
            if ch < total_nodes {
                nodes[ch].parent = Some(i);
            }
        }
    }

    let root_nodes: Vec<usize> = if let Some(sc) = gltf_doc.document.default_scene().or_else(|| gltf_doc.document.scenes().next()) {
        sc.nodes().map(|n| n.index()).collect()
    } else {
        (0..total_nodes).filter(|&i| !has_parent[i]).collect()
    };

    // Skins
    let skins: Vec<SkeletonData> = gltf_doc
        .document
        .skins()
        .enumerate()
        .map(|(s_idx, sk)| {
            let reader = sk.reader(|b| Some(&buffers[b.index()]));
            let joints: Vec<usize> = sk.joints().map(|j| j.index()).collect();
            let ibms: Vec<Mat4> = reader
                .read_inverse_bind_matrices()
                .map(|it| it.map(|cols| Mat4::from_cols_array_2d(&cols)).collect())
                .unwrap_or_else(|| vec![Mat4::IDENTITY; joints.len()]);
            SkeletonData {
                name: sk
                    .name()
                    .map(str::to_string)
                    .unwrap_or_else(|| format!("Skeleton_{s_idx}")),
                joints,
                inverse_bind_matrices: ibms,
            }
        })
        .collect();

    // Animations
    let animations: Vec<AnimationClip> = gltf_doc
        .document
        .animations()
        .enumerate()
        .map(|(a_idx, anim)| {
            let mut duration = 0.0f32;
            let mut channels = Vec::new();
            for ch in anim.channels() {
                let target_node = ch.target().node().index();
                let reader = ch.reader(|b| Some(&buffers[b.index()]));
                let times: Vec<f32> = match reader.read_inputs() {
                    Some(it) => it.collect(),
                    None => continue,
                };
                if let Some(&last_t) = times.last() {
                    duration = duration.max(last_t);
                }
                let interp = match ch.sampler().interpolation() {
                    gltf::animation::Interpolation::Linear => AnimInterp::Linear,
                    gltf::animation::Interpolation::Step => AnimInterp::Step,
                    gltf::animation::Interpolation::CubicSpline => AnimInterp::CubicSpline,
                };

                let Some(outputs) = reader.read_outputs() else {
                    continue;
                };
                match outputs {
                    ReadOutputs::Translations(it) => {
                        let raw: Vec<[f32; 3]> = it.collect();
                        let values = if interp == AnimInterp::CubicSpline {
                            raw.chunks(3).filter_map(|c| c.get(1).copied()).collect()
                        } else {
                            raw
                        };
                        channels.push(AnimChannel {
                            target_node,
                            path: AnimPath::Translation,
                            interpolation: interp,
                            times,
                            values: AnimValues::Vec3(values),
                            in_tangents: Vec::new(),
                            out_tangents: Vec::new(),
                        });
                    }
                    ReadOutputs::Rotations(it) => {
                        let raw: Vec<[f32; 4]> = it.into_f32().collect();
                        let values = if interp == AnimInterp::CubicSpline {
                            raw.chunks(3).filter_map(|c| c.get(1).copied()).collect()
                        } else {
                            raw
                        };
                        channels.push(AnimChannel {
                            target_node,
                            path: AnimPath::Rotation,
                            interpolation: interp,
                            times,
                            values: AnimValues::Quat(values),
                            in_tangents: Vec::new(),
                            out_tangents: Vec::new(),
                        });
                    }
                    ReadOutputs::Scales(it) => {
                        let raw: Vec<[f32; 3]> = it.collect();
                        let values = if interp == AnimInterp::CubicSpline {
                            raw.chunks(3).filter_map(|c| c.get(1).copied()).collect()
                        } else {
                            raw
                        };
                        channels.push(AnimChannel {
                            target_node,
                            path: AnimPath::Scale,
                            interpolation: interp,
                            times,
                            values: AnimValues::Vec3(values),
                            in_tangents: Vec::new(),
                            out_tangents: Vec::new(),
                        });
                    }
                    ReadOutputs::MorphTargetWeights(it) => {
                        let flat: Vec<f32> = it.into_f32().collect();
                        let k = times.len().max(1);
                        let stride = flat.len() / k;
                        if stride > 0 {
                            let mut frames = Vec::with_capacity(k);
                            for chunk in flat.chunks(stride) {
                                frames.push(chunk.to_vec());
                            }
                            channels.push(AnimChannel {
                                target_node,
                                path: AnimPath::MorphWeights,
                                interpolation: interp,
                                times,
                                values: AnimValues::Weights(frames),
                                in_tangents: Vec::new(),
                                out_tangents: Vec::new(),
                            });
                        }
                    }
                }
            }
            AnimationClip {
                name: anim
                    .name()
                    .map(str::to_string)
                    .unwrap_or_else(|| format!("Clip_{}", a_idx + 1)),
                duration,
                fps: 30.0,
                channels,
            }
        })
        .collect();

    let mut scene = Scene {
        name: name.to_string(),
        source_path: None,
        nodes,
        root_nodes,
        meshes,
        materials,
        textures,
        skins,
        animations,
        rest_transforms: Vec::new(),
        world_aabb: Aabb::empty(),
        scene_version: 1,
        topology_version: 1,
        transform_version: 1,
        material_version: 1,
    };
    scene.snapshot_rest_transforms();
    scene.update_world_transforms();
    Ok(scene)
}

fn extract_primitive(name: &str, prim: &gltf::Primitive, buffers: &[gltf::buffer::Data]) -> MeshData {
    let reader = prim.reader(|b| Some(&buffers[b.index()]));
    let positions: Vec<[f32; 3]> = reader
        .read_positions()
        .map(|it| it.collect())
        .unwrap_or_default();
    let vcount = positions.len();

    let normals: Vec<[f32; 3]> = reader
        .read_normals()
        .map(|it| it.collect())
        .unwrap_or_else(|| vec![[0.0, 0.0, 0.0]; vcount]);
    let has_normals = normals.iter().any(|n| n[0] != 0.0 || n[1] != 0.0 || n[2] != 0.0);

    let tangents: Vec<[f32; 4]> = reader
        .read_tangents()
        .map(|it| it.collect())
        .unwrap_or_else(|| vec![[0.0, 0.0, 0.0, 0.0]; vcount]);
    let has_tangents = tangents.iter().any(|t| t[0] != 0.0 || t[1] != 0.0 || t[2] != 0.0);

    let uvs: Vec<[f32; 2]> = reader
        .read_tex_coords(0)
        .map(|c| c.into_f32().collect())
        .unwrap_or_else(|| vec![[0.0, 0.0]; vcount]);

    let joints: Vec<[u32; 4]> = reader
        .read_joints(0)
        .map(|j| j.into_u16().map(|[a, b, c, d]| [a as u32, b as u32, c as u32, d as u32]).collect())
        .unwrap_or_else(|| vec![[0; 4]; vcount]);

    let weights: Vec<[f32; 4]> = reader
        .read_weights(0)
        .map(|w| w.into_f32().collect())
        .unwrap_or_else(|| vec![[0.0; 4]; vcount]);

    let indices: Vec<u32> = reader
        .read_indices()
        .map(|it| it.into_u32().collect())
        .unwrap_or_else(|| (0..vcount as u32).collect());

    let mut vertices = Vec::with_capacity(vcount);
    for i in 0..vcount {
        let mut w = *weights.get(i).unwrap_or(&[0.0; 4]);
        let sum = w[0] + w[1] + w[2] + w[3];
        if sum > 1e-6 {
            w = [w[0] / sum, w[1] / sum, w[2] / sum, w[3] / sum];
        }
        vertices.push(Vertex {
            pos: positions[i],
            normal: if has_normals {
                *normals.get(i).unwrap_or(&[0.0, 1.0, 0.0])
            } else {
                [0.0; 3]
            },
            tangent: if has_tangents {
                *tangents.get(i).unwrap_or(&[1.0, 0.0, 0.0, 1.0])
            } else {
                [0.0; 4]
            },
            uv: *uvs.get(i).unwrap_or(&[0.0, 0.0]),
            joints: *joints.get(i).unwrap_or(&[0; 4]),
            weights: w,
        });
    }

    let morph_targets: Vec<MorphTarget> = reader
        .read_morph_targets()
        .enumerate()
        .map(|(idx, (pos_opt, norm_opt, _tan_opt))| {
            let pos_deltas = pos_opt
                .map(|it| it.collect())
                .unwrap_or_else(|| vec![[0.0; 3]; vcount]);
            let normal_deltas = norm_opt
                .map(|it| it.collect())
                .unwrap_or_else(|| vec![[0.0; 3]; vcount]);
            MorphTarget {
                name: format!("Morph_{idx}"),
                pos_deltas,
                normal_deltas,
            }
        })
        .collect();
    let morph_count = morph_targets.len();

    MeshData {
        name: name.to_string(),
        vertices,
        indices,
        edge_indices: Vec::new(),
        lod_indices: Vec::new(),
        material_idx: prim.material().index(),
        morph_targets,
        morph_weights: vec![0.0; morph_count],
        aabb: Aabb::empty(),
        smooth_shaded: has_normals,
        dirty: false,
        geometry_version: 1,
        geometry_hash: 0,
    }
}

pub fn compute_mesh_hash(mesh: &MeshData) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    let mix = |h: &mut u64, v: u64| {
        *h ^= v;
        *h = h.wrapping_mul(0x100000001b3);
    };
    mix(&mut h, mesh.vertices.len() as u64);
    mix(&mut h, mesh.indices.len() as u64);
    mix(&mut h, mesh.material_idx.unwrap_or(usize::MAX) as u64);
    for v in mesh.vertices.iter().step_by((mesh.vertices.len() / 32).max(1)) {
        for f in v.pos {
            mix(&mut h, f.to_bits() as u64);
        }
        for f in v.uv {
            mix(&mut h, f.to_bits() as u64);
        }
    }
    for &idx in mesh.indices.iter().step_by((mesh.indices.len() / 32).max(1)) {
        mix(&mut h, idx as u64);
    }
    h
}

pub fn finalize_mesh_geometry(mesh: &mut MeshData) {
    mesh.recompute_aabb();
    if mesh.vertices.is_empty() || mesh.indices.len() < 3 {
        mesh.geometry_hash = compute_mesh_hash(mesh);
        return;
    }

    let needs_normals = mesh
        .vertices
        .iter()
        .all(|v| v.normal[0] == 0.0 && v.normal[1] == 0.0 && v.normal[2] == 0.0);
    if needs_normals {
        recompute_normals_smooth_internal(&mut mesh.vertices, &mesh.indices);
    }

    let needs_tangents = mesh
        .vertices
        .iter()
        .all(|v| v.tangent[0] == 0.0 && v.tangent[1] == 0.0 && v.tangent[2] == 0.0);
    if needs_tangents {
        compute_tangents(&mut mesh.vertices, &mesh.indices);
    }

    mesh.edge_indices = build_unique_edge_indices(&mesh.indices);
    mesh.geometry_hash = compute_mesh_hash(mesh);

    // Build topology-preserving QEM LOD1 & LOD2 for larger static meshes without morph targets
    let tris = mesh.tri_count();
    if tris > 2_500 && mesh.morph_targets.is_empty() {
        let lod1 = crate::lod::build_qem_lod(&mesh.vertices, &mesh.indices, &mesh.aabb, 0.55);
        let lod2 = if tris > 6_000 {
            crate::lod::build_qem_lod(&mesh.vertices, &lod1, &mesh.aabb, 0.50)
        } else {
            lod1.clone()
        };
        mesh.lod_indices = vec![lod1, lod2];
    } else {
        mesh.lod_indices.clear();
    }
}

pub fn recompute_normals_smooth_internal(vertices: &mut [Vertex], indices: &[u32]) {
    let mut acc = vec![Vec3::ZERO; vertices.len()];
    for tri in indices.chunks_exact(3) {
        let (a, b, c) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if a >= vertices.len() || b >= vertices.len() || c >= vertices.len() {
            continue;
        }
        let p0 = Vec3::from_array(vertices[a].pos);
        let p1 = Vec3::from_array(vertices[b].pos);
        let p2 = Vec3::from_array(vertices[c].pos);
        let n = (p1 - p0).cross(p2 - p0);
        acc[a] += n;
        acc[b] += n;
        acc[c] += n;
    }
    for (v, n) in vertices.iter_mut().zip(acc.into_iter()) {
        let len = n.length();
        v.normal = if len > 1e-8 {
            (n / len).to_array()
        } else {
            [0.0, 1.0, 0.0]
        };
    }
}

pub fn compute_tangents(vertices: &mut [Vertex], indices: &[u32]) {
    let mut tan1 = vec![Vec3::ZERO; vertices.len()];
    let mut tan2 = vec![Vec3::ZERO; vertices.len()];

    for tri in indices.chunks_exact(3) {
        let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if i0 >= vertices.len() || i1 >= vertices.len() || i2 >= vertices.len() {
            continue;
        }
        let p0 = Vec3::from_array(vertices[i0].pos);
        let p1 = Vec3::from_array(vertices[i1].pos);
        let p2 = Vec3::from_array(vertices[i2].pos);
        let uv0 = Vec2::from_array(vertices[i0].uv);
        let uv1 = Vec2::from_array(vertices[i1].uv);
        let uv2 = Vec2::from_array(vertices[i2].uv);

        let e1 = p1 - p0;
        let e2 = p2 - p0;
        let duv1 = uv1 - uv0;
        let duv2 = uv2 - uv0;
        let det = duv1.x * duv2.y - duv1.y * duv2.x;
        if det.abs() < 1e-10 {
            continue;
        }
        let r = 1.0 / det;
        let t = (e1 * duv2.y - e2 * duv1.y) * r;
        let b = (e2 * duv1.x - e1 * duv2.x) * r;

        tan1[i0] += t;
        tan1[i1] += t;
        tan1[i2] += t;
        tan2[i0] += b;
        tan2[i1] += b;
        tan2[i2] += b;
    }

    for i in 0..vertices.len() {
        let n = Vec3::from_array(vertices[i].normal).normalize_or_zero();
        let t = tan1[i];
        let ortho = (t - n * n.dot(t)).normalize_or_zero();
        if ortho.length_squared() < 1e-6 {
            let fallback = if n.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
            let f_t = n.cross(fallback).normalize_or_zero();
            vertices[i].tangent = [f_t.x, f_t.y, f_t.z, 1.0];
        } else {
            let w = if n.cross(t).dot(tan2[i]) < 0.0 { -1.0 } else { 1.0 };
            vertices[i].tangent = [ortho.x, ortho.y, ortho.z, w];
        }
    }
}

pub fn build_unique_edge_indices(indices: &[u32]) -> Vec<u32> {
    let mut seen: HashSet<u64> = HashSet::with_capacity(indices.len());
    let mut edges = Vec::with_capacity(indices.len() * 2);
    for tri in indices.chunks_exact(3) {
        let pairs = [(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])];
        for (a, b) in pairs {
            let (lo, hi) = if a < b { (a, b) } else { (b, a) };
            let key = ((lo as u64) << 32) | (hi as u64);
            if seen.insert(key) {
                edges.push(lo);
                edges.push(hi);
            }
        }
    }
    edges
}

fn decode_data_uri(rest: &str) -> Option<Vec<u8>> {
    let (_meta, payload) = rest.split_once(",")?;
    // Simple standard base64 decoder without extra crate dependency
    let clean: Vec<u8> = payload
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    decode_base64(&clean)
}

fn decode_base64(input: &[u8]) -> Option<Vec<u8>> {
    fn val(b: u8) -> Option<u32> {
        match b {
            b'A'..=b'Z' => Some((b - b'A') as u32),
            b'a'..=b'z' => Some((b - b'a' + 26) as u32),
            b'0'..=b'9' => Some((b - b'0' + 52) as u32),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut i = 0;
    while i + 3 < input.len() {
        let a = val(input[i])?;
        let b = val(input[i + 1])?;
        let c_eq = input[i + 2] == b'=';
        let d_eq = input[i + 3] == b'=';
        let c = if c_eq { 0 } else { val(input[i + 2])? };
        let d = if d_eq { 0 } else { val(input[i + 3])? };
        let triple = (a << 18) | (b << 12) | (c << 6) | d;
        out.push(((triple >> 16) & 0xFF) as u8);
        if !c_eq {
            out.push(((triple >> 8) & 0xFF) as u8);
        }
        if !d_eq {
            out.push((triple & 0xFF) as u8);
        }
        i += 4;
    }
    Some(out)
}

fn load_obj_from_path(path: &Path, name: &str) -> Result<Scene> {
    let text = fs::read_to_string(path)?;
    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut uvs: Vec<[f32; 2]> = Vec::new();
    let mut normals: Vec<[f32; 3]> = Vec::new();
    let mut vertices: Vec<Vertex> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();

    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split_whitespace();
        match parts.next() {
            Some("v") => {
                let x = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                let y = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                let z = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                positions.push([x, y, z]);
            }
            Some("vt") => {
                let u = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                let v: f32 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                uvs.push([u, 1.0 - v]);
            }
            Some("vn") => {
                let x = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                let y = parts.next().and_then(|s| s.parse().ok()).unwrap_or(1.0);
                let z = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                normals.push([x, y, z]);
            }
            Some("f") => {
                let mut face_verts = Vec::new();
                for tok in parts {
                    let segs: Vec<&str> = tok.split('/').collect();
                    let vi = segs.first().and_then(|s| s.parse::<isize>().ok()).unwrap_or(1);
                    let ti = segs.get(1).and_then(|s| s.parse::<isize>().ok());
                    let ni = segs.get(2).and_then(|s| s.parse::<isize>().ok());
                    let pi = resolve_obj_idx(vi, positions.len());
                    let pos = *positions.get(pi).unwrap_or(&[0.0; 3]);
                    let uv = ti
                        .map(|t| resolve_obj_idx(t, uvs.len()))
                        .and_then(|i| uvs.get(i).copied())
                        .unwrap_or([0.0, 0.0]);
                    let normal = ni
                        .map(|n| resolve_obj_idx(n, normals.len()))
                        .and_then(|i| normals.get(i).copied())
                        .unwrap_or([0.0; 3]);
                    let idx = vertices.len() as u32;
                    vertices.push(Vertex {
                        pos,
                        normal,
                        uv,
                        ..Default::default()
                    });
                    face_verts.push(idx);
                }
                for k in 1..face_verts.len().saturating_sub(1) {
                    indices.push(face_verts[0]);
                    indices.push(face_verts[k]);
                    indices.push(face_verts[k + 1]);
                }
            }
            _ => {}
        }
    }

    let mut mesh = MeshData {
        name: name.to_string(),
        vertices,
        indices,
        edge_indices: Vec::new(),
        lod_indices: Vec::new(),
        material_idx: Some(0),
        morph_targets: Vec::new(),
        morph_weights: Vec::new(),
        aabb: Aabb::empty(),
        smooth_shaded: !normals.is_empty(),
        dirty: false,
        geometry_version: 1,
        geometry_hash: 0,
    };
    finalize_mesh_geometry(&mut mesh);

    let mut scene = Scene {
        name: name.to_string(),
        source_path: None,
        nodes: vec![SceneNode {
            id: 0,
            name: name.to_string(),
            primitives: vec![0],
            ..Default::default()
        }],
        root_nodes: vec![0],
        meshes: vec![mesh],
        materials: vec![MaterialData::default()],
        textures: Vec::new(),
        skins: Vec::new(),
        animations: Vec::new(),
        rest_transforms: Vec::new(),
        world_aabb: Aabb::empty(),
        scene_version: 1,
        topology_version: 1,
        transform_version: 1,
        material_version: 1,
    };
    scene.snapshot_rest_transforms();
    scene.update_world_transforms();
    Ok(scene)
}

fn resolve_obj_idx(i: isize, len: usize) -> usize {
    if i > 0 {
        (i as usize).saturating_sub(1)
    } else {
        (len as isize + i).max(0) as usize
    }
}

pub fn export_obj(scene: &Scene, path: impl AsRef<Path>) -> Result<()> {
    let mut out = String::from("# Exportado pelo Sculta Studio\n");
    let mut v_offset = 1usize;
    for node in &scene.nodes {
        if !node.visible || node.primitives.is_empty() {
            continue;
        }
        out.push_str(&format!("o {}\n", node.name.replace(' ', "_")));
        for &p_idx in &node.primitives {
            let Some(mesh) = scene.meshes.get(p_idx) else {
                continue;
            };
            for v in &mesh.vertices {
                let wp = node.world_matrix.transform_point3(Vec3::from_array(v.pos));
                out.push_str(&format!("v {} {} {}\n", wp.x, wp.y, wp.z));
            }
            for v in &mesh.vertices {
                out.push_str(&format!("vt {} {}\n", v.uv[0], 1.0 - v.uv[1]));
            }
            for v in &mesh.vertices {
                let wn = node
                    .world_matrix
                    .transform_vector3(Vec3::from_array(v.normal))
                    .normalize_or_zero();
                out.push_str(&format!("vn {} {} {}\n", wn.x, wn.y, wn.z));
            }
            for tri in mesh.indices.chunks_exact(3) {
                let a = tri[0] as usize + v_offset;
                let b = tri[1] as usize + v_offset;
                let c = tri[2] as usize + v_offset;
                out.push_str(&format!("f {a}/{a}/{a} {b}/{b}/{b} {c}/{c}/{c}\n"));
            }
            v_offset += mesh.vertices.len();
        }
    }
    fs::write(path, out)?;
    Ok(())
}

pub fn export_glb(scene: &Scene, path: impl AsRef<Path>) -> Result<()> {
    let mut bin: Vec<u8> = Vec::new();
    let mut buffer_views = Vec::new();
    let mut accessors = Vec::new();
    let mut gltf_meshes = Vec::new();
    let mut gltf_nodes = Vec::new();

    let mut push_bin = |bytes: &[u8]| -> (usize, usize) {
        while bin.len() % 4 != 0 {
            bin.push(0);
        }
        let off = bin.len();
        bin.extend_from_slice(bytes);
        (off, bytes.len())
    };

    for m in &scene.meshes {
        if m.vertices.is_empty() || m.indices.is_empty() {
            gltf_meshes.push(serde_json::json!({ "name": m.name, "primitives": [] }));
            continue;
        }
        let pos: Vec<[f32; 3]> = m.vertices.iter().map(|v| v.pos).collect();
        let norm: Vec<[f32; 3]> = m.vertices.iter().map(|v| v.normal).collect();
        let uv: Vec<[f32; 2]> = m.vertices.iter().map(|v| v.uv).collect();

        let (p_off, p_len) = push_bin(bytemuck::cast_slice(&pos));
        let p_bv = buffer_views.len();
        buffer_views.push(serde_json::json!({ "buffer": 0, "byteOffset": p_off, "byteLength": p_len, "target": 34962 }));
        let p_acc = accessors.len();
        accessors.push(serde_json::json!({
            "bufferView": p_bv, "componentType": 5126, "count": pos.len(), "type": "VEC3",
            "min": m.aabb.min.to_array(), "max": m.aabb.max.to_array()
        }));

        let (n_off, n_len) = push_bin(bytemuck::cast_slice(&norm));
        let n_bv = buffer_views.len();
        buffer_views.push(serde_json::json!({ "buffer": 0, "byteOffset": n_off, "byteLength": n_len, "target": 34962 }));
        let n_acc = accessors.len();
        accessors.push(serde_json::json!({ "bufferView": n_bv, "componentType": 5126, "count": norm.len(), "type": "VEC3" }));

        let (u_off, u_len) = push_bin(bytemuck::cast_slice(&uv));
        let u_bv = buffer_views.len();
        buffer_views.push(serde_json::json!({ "buffer": 0, "byteOffset": u_off, "byteLength": u_len, "target": 34962 }));
        let u_acc = accessors.len();
        accessors.push(serde_json::json!({ "bufferView": u_bv, "componentType": 5126, "count": uv.len(), "type": "VEC2" }));

        let (i_off, i_len) = push_bin(bytemuck::cast_slice(&m.indices));
        let i_bv = buffer_views.len();
        buffer_views.push(serde_json::json!({ "buffer": 0, "byteOffset": i_off, "byteLength": i_len, "target": 34963 }));
        let i_acc = accessors.len();
        accessors.push(serde_json::json!({ "bufferView": i_bv, "componentType": 5125, "count": m.indices.len(), "type": "SCALAR" }));

        gltf_meshes.push(serde_json::json!({
            "name": m.name,
            "primitives": [{
                "attributes": { "POSITION": p_acc, "NORMAL": n_acc, "TEXCOORD_0": u_acc },
                "indices": i_acc,
                "material": m.material_idx.unwrap_or(0)
            }]
        }));
    }

    let gltf_mats: Vec<serde_json::Value> = scene
        .materials
        .iter()
        .map(|mat| {
            serde_json::json!({
                "name": mat.name,
                "doubleSided": mat.double_sided,
                "pbrMetallicRoughness": {
                    "baseColorFactor": mat.base_color,
                    "metallicFactor": mat.metallic,
                    "roughnessFactor": mat.roughness
                },
                "emissiveFactor": mat.emissive
            })
        })
        .collect();

    for n in &scene.nodes {
        let mut obj = serde_json::json!({
            "name": n.name,
            "translation": n.translation.to_array(),
            "rotation": [n.rotation.x, n.rotation.y, n.rotation.z, n.rotation.w],
            "scale": n.scale.to_array(),
        });
        if !n.children.is_empty() {
            obj["children"] = serde_json::json!(n.children);
        }
        if let Some(&first_prim) = n.primitives.first() {
            obj["mesh"] = serde_json::json!(first_prim);
        }
        gltf_nodes.push(obj);
    }

    while bin.len() % 4 != 0 {
        bin.push(0);
    }

    let json_doc = serde_json::json!({
        "asset": { "version": "2.0", "generator": "Sculta Studio" },
        "scene": 0,
        "scenes": [{ "nodes": scene.root_nodes }],
        "nodes": gltf_nodes,
        "meshes": gltf_meshes,
        "materials": gltf_mats,
        "buffers": [{ "byteLength": bin.len() }],
        "bufferViews": buffer_views,
        "accessors": accessors
    });

    let mut json_bytes = serde_json::to_vec(&json_doc)?;
    while json_bytes.len() % 4 != 0 {
        json_bytes.push(0x20);
    }

    let total_len = 12 + 8 + json_bytes.len() + 8 + bin.len();
    let mut out = Vec::with_capacity(total_len);
    out.extend_from_slice(&0x46546C67u32.to_le_bytes());
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total_len as u32).to_le_bytes());
    out.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x4E4F534Au32.to_le_bytes());
    out.extend_from_slice(&json_bytes);
    out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x004E4942u32.to_le_bytes());
    out.extend_from_slice(&bin);
    fs::write(path, out).map_err(|e| anyhow!("Falha ao salvar GLB: {e}"))?;
    Ok(())
}
