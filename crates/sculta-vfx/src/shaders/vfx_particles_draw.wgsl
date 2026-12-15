struct Particle {
    pos_age: vec4<f32>,
    vel_life: vec4<f32>,
    color: vec4<f32>,
    size_rot_seed: vec4<f32>,
    aux: vec4<f32>,
};

struct DrawFrameUniform {
    view_proj: mat4x4<f32>,
    cam_right: vec4<f32>,
    cam_up: vec4<f32>,
    cam_pos: vec4<f32>,      // xyz=cam_pos, w=time
    vp_params: vec4<f32>,    // x=near, y=far, z=active_w, w=active_h
    uv_max: vec4<f32>,       // xy=uv_max_active_subrect, z=distortion_enabled, w=unused
};

struct DrawMatUniform {
    mat0: vec4<f32>, // x=tile_idx, y=emissive_hdr, z=soft_fade, w=stretch_factor
    mat1: vec4<f32>, // x=render_mode (0=bb, 1=stretch, 2..5=mesh), y=dissolve, z=fresnel_pow, w=cel_steps
    mat2: vec4<f32>, // x=distortion_strength, y=uv_scroll_x, z=uv_scroll_y, w=gradient_map
    mat3: vec4<f32>, // x=flip_cols, y=flip_rows, z=flip_fps, w=rim_strength
    color_primary: vec4<f32>,
    color_secondary: vec4<f32>,
};

@group(0) @binding(0) var<uniform> frame: DrawFrameUniform;
@group(0) @binding(1) var atlas_tex: texture_2d<f32>;
@group(0) @binding(2) var atlas_samp: sampler;
@group(0) @binding(3) var depth_tex: texture_depth_2d;
@group(0) @binding(4) var scene_copy_tex: texture_2d<f32>;

@group(1) @binding(0) var<uniform> mat: DrawMatUniform;
@group(1) @binding(1) var<storage, read> particles: array<Particle>;

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) local_uv: vec2<f32>,
    @location(1) flip_frame: f32,
    @location(2) color: vec4<f32>,
    @location(3) life_seed: vec2<f32>,
    @location(4) view_normal: vec3<f32>,
};

fn tile_uv(uv: vec2<f32>, tile: u32, flip_frame: f32) -> vec2<f32> {
    let tx = f32(tile & 3u);
    let ty = f32((tile >> 2u) & 3u);
    let cols = max(mat.mat3.x, 1.0);
    let rows = max(mat.mat3.y, 1.0);
    let fi = floor(flip_frame);
    let sub_x = fi % cols;
    let sub_y = floor(fi / cols) % rows;
    let scrolled = fract(uv + vec2<f32>(mat.mat2.y, mat.mat2.z) * frame.cam_pos.w);
    let sub_uv = (clamp(scrolled, vec2<f32>(0.008), vec2<f32>(0.992)) + vec2<f32>(sub_x, sub_y)) / vec2<f32>(cols, rows);
    return (vec2<f32>(tx, ty) + sub_uv) * 0.25;
}

@vertex
fn vs_main(@builtin(vertex_index) vid: u32, @builtin(instance_index) iid: u32) -> VsOut {
    let p = particles[iid];
    // Quad corners across 6 vertices (2 triangles)
    var qpos: vec2<f32>;
    var quv: vec2<f32>;
    switch (vid % 6u) {
        case 0u: { qpos = vec2<f32>(-0.5, -0.5); quv = vec2<f32>(0.0, 1.0); }
        case 1u: { qpos = vec2<f32>( 0.5, -0.5); quv = vec2<f32>(1.0, 1.0); }
        case 2u: { qpos = vec2<f32>( 0.5,  0.5); quv = vec2<f32>(1.0, 0.0); }
        case 3u: { qpos = vec2<f32>(-0.5, -0.5); quv = vec2<f32>(0.0, 1.0); }
        case 4u: { qpos = vec2<f32>( 0.5,  0.5); quv = vec2<f32>(1.0, 0.0); }
        default: { qpos = vec2<f32>(-0.5,  0.5); quv = vec2<f32>(0.0, 0.0); }
    }

    let size = p.size_rot_seed.x;
    let rot = p.size_rot_seed.y;
    let rmode = u32(mat.mat1.x + 0.5);
    var world_pos = p.pos_age.xyz;

    if (rmode == 1u) {
        // Velocity-aligned stretched billboard
        let vel = p.vel_life.xyz;
        let spd = length(vel);
        let dir = select(frame.cam_up.xyz, vel / max(spd, 1e-4), spd > 0.05);
        let to_cam = normalize(frame.cam_pos.xyz - p.pos_age.xyz);
        let side = normalize(cross(dir, to_cam) + vec3<f32>(1e-4, 0.0, 0.0));
        let stretch = size * (1.0 + spd * mat.mat0.w);
        world_pos += side * (qpos.x * size) + dir * (qpos.y * stretch);
    } else if (rmode == 4u) {
        // Horizontal world ring/rune plane
        let c = cos(rot);
        let s = sin(rot);
        let rx = qpos.x * c - qpos.y * s;
        let rz = qpos.x * s + qpos.y * c;
        world_pos += vec3<f32>(rx * size * 2.0, 0.0, rz * size * 2.0);
    } else {
        let c = cos(rot);
        let s = sin(rot);
        let rx = qpos.x * c - qpos.y * s;
        let ry = qpos.x * s + qpos.y * c;
        world_pos += frame.cam_right.xyz * (rx * size) + frame.cam_up.xyz * (ry * size);
    }

    var out: VsOut;
    out.clip_pos = frame.view_proj * vec4<f32>(world_pos, 1.0);
    out.local_uv = quv;
    out.flip_frame = p.aux.x;
    out.color = p.color;
    out.life_seed = vec2<f32>(clamp(p.pos_age.w / max(p.vel_life.w, 1e-4), 0.0, 1.0), p.size_rot_seed.w);
    out.view_normal = vec3<f32>(qpos.x * 2.0, qpos.y * 2.0, 1.0);
    return out;
}

fn hash21(p: vec2<f32>) -> f32 {
    let h = dot(p, vec2<f32>(127.1, 311.7));
    return fract(sin(h) * 43758.5453123);
}

fn linearize_depth(d: f32, n: f32, f: f32) -> f32 {
    return (n * f) / max(f - d * (f - n), 1e-4);
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let a_uv = tile_uv(in.local_uv, u32(mat.mat0.x + 0.5), in.flip_frame);
    let tex_s = textureSample(atlas_tex, atlas_samp, a_uv);
    var alpha = tex_s.a * in.color.a;
    if (alpha < 0.005) {
        discard;
    }

    // Soft particle depth fade against opaque scene depth (skip sky pixels & MSAA4 1x1 fallback)
    let depth_dim = vec2<i32>(textureDimensions(depth_tex));
    if (depth_dim.x > 1 && depth_dim.y > 1) {
        let px = clamp(vec2<i32>(in.clip_pos.xy), vec2<i32>(0), depth_dim - vec2<i32>(1));
        let scene_d = textureLoad(depth_tex, px, 0);
        if (scene_d < 0.9995) {
            let lin_scene = linearize_depth(scene_d, frame.vp_params.x, frame.vp_params.y);
            let lin_part = linearize_depth(in.clip_pos.z, frame.vp_params.x, frame.vp_params.y);
            let soft = clamp((lin_scene - lin_part) / max(mat.mat0.z, 0.04), 0.15, 1.0);
            alpha *= soft;
        }
    }

    // Optional procedural dissolve + glowing edge
    var col_rgb = tex_s.rgb * in.color.rgb;
    if (mat.mat1.y > 0.01) {
        let n = hash21(floor(in.local_uv * 24.0) + vec2<f32>(in.life_seed.y * 13.0));
        let cut = mat.mat1.y + in.life_seed.x * 0.45;
        if (n < cut) {
            discard;
        }
        if (n < cut + 0.14) {
            col_rgb = mix(col_rgb, mat.color_primary.rgb * 2.5, 0.85);
        }
    }

    // Cel quantization if enabled for stylized smoke/flames
    if (mat.mat1.w > 0.5) {
        let steps = mat.mat1.w;
        let lum = max(max(col_rgb.r, col_rgb.g), col_rgb.b);
        let q = ceil(lum * steps) / steps;
        col_rgb = col_rgb * (q / max(lum, 1e-4));
    }

    // Fresnel rim boost on sphere/shard modes
    if (mat.mat1.x >= 1.5) {
        let r2 = dot(in.local_uv - vec2<f32>(0.5), in.local_uv - vec2<f32>(0.5)) * 4.0;
        let fresnel = pow(clamp(r2, 0.0, 1.0), max(mat.mat1.z, 1.0));
        col_rgb += mat.color_primary.rgb * fresnel * mat.mat3.w;
    }

    // Optional background distortion refraction
    if (frame.uv_max.z > 0.5 && mat.mat2.x > 0.001) {
        let scr_uv = (in.clip_pos.xy / vec2<f32>(max(frame.vp_params.z, 1.0), max(frame.vp_params.w, 1.0))) * frame.uv_max.xy;
        let off = (in.local_uv - vec2<f32>(0.5)) * mat.mat2.x * alpha;
        let bg = textureSampleLevel(scene_copy_tex, atlas_samp, clamp(scr_uv + off, vec2<f32>(0.0), frame.uv_max.xy), 0.0).rgb;
        col_rgb = mix(bg, col_rgb, clamp(alpha * 0.85, 0.0, 1.0));
    }

    let hdr_rgb = col_rgb * mat.mat0.y;
    return vec4<f32>(hdr_rgb, alpha);
}
