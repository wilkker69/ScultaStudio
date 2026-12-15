struct FrameUniforms {
    view_proj: mat4x4<f32>,
    shadow_vp: mat4x4<f32>,
    camera_pos: vec4<f32>, // xyz eye position, w relative mip bias
    key_dir_int: vec4<f32>,
    key_color: vec4<f32>,
    fill_dir_int: vec4<f32>,
    fill_color: vec4<f32>,
    bg_color: vec4<f32>,
    flags: vec4<f32>, // x: shading_mode, y: tex_channel, z: exposure, w: shadow_strength
    fx: vec4<f32>,    // x: ao_strength, y: packed (pcf_quality | (fast_nav << 4) | (bloom << 5)), z: shadow_texel, w: studio_hdri_int
};

struct ObjectUniforms {
    model: mat4x4<f32>,
    normal_mat: mat4x4<f32>,
    base_color: vec4<f32>,
    emissive_rough: vec4<f32>, // xyz emissive, w roughness
    metal_alpha: vec4<f32>,    // x metallic, y alpha_cutoff, z normal_scale, w ao_strength
    flags: vec4<u32>,          // x has_albedo, y has_normal, z has_orm, w bit0=has_skin bit1=selected bit2=alpha_mask bit3=xray
};

@group(0) @binding(0) var<uniform> frame: FrameUniforms;
@group(0) @binding(1) var shadow_tex: texture_depth_2d;
@group(0) @binding(2) var shadow_sampler: sampler_comparison;

@group(1) @binding(0) var<uniform> obj: ObjectUniforms;
@group(1) @binding(1) var<storage, read> joints: array<mat4x4<f32>>;
@group(1) @binding(2) var tex_albedo: texture_2d<f32>;
@group(1) @binding(3) var tex_normal: texture_2d<f32>;
@group(1) @binding(4) var tex_orm: texture_2d<f32>;
@group(1) @binding(5) var tex_sampler: sampler;

struct VertexIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) tangent: vec4<f32>,
    @location(3) uv: vec2<f32>,
    @location(4) joints: vec4<u32>,
    @location(5) weights: vec4<f32>,
};

struct InstanceIn {
    @location(6) m0: vec4<f32>,
    @location(7) m1: vec4<f32>,
    @location(8) m2: vec4<f32>,
    @location(9) m3: vec4<f32>,
    @location(10) inst_meta: vec4<f32>, // x: selected (0 or 1)
};

struct VertexOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) world_tangent: vec4<f32>,
    @location(3) uv: vec2<f32>,
    @location(4) shadow_pos: vec4<f32>,
    @location(5) inst_selected: f32,
};

fn inverse_transpose_3x3(m: mat3x3<f32>) -> mat3x3<f32> {
    let c0 = cross(m[1], m[2]);
    let c1 = cross(m[2], m[0]);
    let c2 = cross(m[0], m[1]);
    let det = dot(m[0], c0);
    if (abs(det) < 1e-8) {
        return mat3x3<f32>(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(0.0, 0.0, 1.0));
    }
    let inv_det = 1.0 / det;
    // Rows of adjugate divided by det = columns of inverse transpose!
    return mat3x3<f32>(c0 * inv_det, c1 * inv_det, c2 * inv_det);
}

@vertex
fn vs_main(in: VertexIn) -> VertexOut {
    var local_pos = vec4<f32>(in.pos, 1.0);
    var local_norm = in.normal;
    var local_tan = in.tangent.xyz;

    if ((obj.flags.w & 1u) != 0u) {
        let wsum = in.weights.x + in.weights.y + in.weights.z + in.weights.w;
        if (wsum > 1e-5) {
            let max_j = arrayLength(&joints) - 1u;
            let j0 = min(in.joints.x, max_j);
            let j1 = min(in.joints.y, max_j);
            let j2 = min(in.joints.z, max_j);
            let j3 = min(in.joints.w, max_j);
            let skin_mat =
                joints[j0] * in.weights.x +
                joints[j1] * in.weights.y +
                joints[j2] * in.weights.z +
                joints[j3] * in.weights.w;
            local_pos = skin_mat * local_pos;
            let sm3 = mat3x3<f32>(skin_mat[0].xyz, skin_mat[1].xyz, skin_mat[2].xyz);
            local_norm = normalize(sm3 * local_norm);
            local_tan = normalize(sm3 * local_tan);
        }
    }

    let world_p = obj.model * local_pos;
    let n3 = mat3x3<f32>(obj.normal_mat[0].xyz, obj.normal_mat[1].xyz, obj.normal_mat[2].xyz);
    let m3 = mat3x3<f32>(obj.model[0].xyz, obj.model[1].xyz, obj.model[2].xyz);

    var out: VertexOut;
    out.clip_pos = frame.view_proj * world_p;
    out.world_pos = world_p.xyz;
    out.world_normal = normalize(n3 * local_norm);
    out.world_tangent = vec4<f32>(normalize(m3 * local_tan), in.tangent.w);
    out.uv = in.uv;
    out.shadow_pos = frame.shadow_vp * world_p;
    out.inst_selected = 0.0;
    return out;
}

@vertex
fn vs_main_instanced(in: VertexIn, inst: InstanceIn) -> VertexOut {
    let model = mat4x4<f32>(inst.m0, inst.m1, inst.m2, inst.m3);
    let world_p = model * vec4<f32>(in.pos, 1.0);
    let m3 = mat3x3<f32>(inst.m0.xyz, inst.m1.xyz, inst.m2.xyz);
    let n3 = inverse_transpose_3x3(m3);

    var out: VertexOut;
    out.clip_pos = frame.view_proj * world_p;
    out.world_pos = world_p.xyz;
    out.world_normal = normalize(n3 * in.normal);
    out.world_tangent = vec4<f32>(normalize(m3 * in.tangent.xyz), in.tangent.w);
    out.uv = in.uv;
    out.shadow_pos = frame.shadow_vp * world_p;
    out.inst_selected = inst.inst_meta.x;
    return out;
}

const PI: f32 = 3.14159265359;

fn distribution_ggx(n_dot_h: f32, roughness: f32) -> f32 {
    let a = max(roughness * roughness, 0.002);
    let a2 = a * a;
    let denom = n_dot_h * n_dot_h * (a2 - 1.0) + 1.0;
    return a2 / max(PI * denom * denom, 1e-6);
}

fn geometry_schlick_ggx(n_dot_v: f32, roughness: f32) -> f32 {
    let r = roughness + 1.0;
    let k = (r * r) / 8.0;
    return n_dot_v / max(n_dot_v * (1.0 - k) + k, 1e-6);
}

fn geometry_smith(n_dot_v: f32, n_dot_l: f32, roughness: f32) -> f32 {
    return geometry_schlick_ggx(n_dot_v, roughness) * geometry_schlick_ggx(n_dot_l, roughness);
}

fn fresnel_schlick(cos_theta: f32, f0: vec3<f32>) -> vec3<f32> {
    return f0 + (vec3<f32>(1.0) - f0) * pow(clamp(1.0 - cos_theta, 0.0, 1.0), 5.0);
}

fn sample_studio_env(dir: vec3<f32>, roughness: f32) -> vec3<f32> {
    let d = normalize(dir);
    let up = clamp(d.y * 0.5 + 0.5, 0.0, 1.0);
    let sky = mix(vec3<f32>(0.18, 0.17, 0.16), vec3<f32>(0.88, 0.92, 0.98), smoothstep(0.15, 0.95, up));
    let horizon = exp(-abs(d.y) * 5.0) * vec3<f32>(0.42, 0.44, 0.48);
    let box1 = smoothstep(0.72, 0.96, dot(d, normalize(vec3<f32>(0.55, 0.72, 0.42))));
    let box2 = smoothstep(0.75, 0.96, dot(d, normalize(vec3<f32>(-0.65, 0.45, -0.55))));
    let softboxes = vec3<f32>(1.3, 1.25, 1.15) * box1 + vec3<f32>(0.65, 0.80, 1.05) * box2;
    let blur = mix(1.0, 0.35, clamp(roughness, 0.0, 1.0));
    return (sky + horizon + softboxes * blur) * frame.fx.w;
}

fn eval_light(
    n: vec3<f32>,
    v: vec3<f32>,
    l: vec3<f32>,
    radiance: vec3<f32>,
    albedo: vec3<f32>,
    metallic: f32,
    roughness: f32,
    f0: vec3<f32>,
) -> vec3<f32> {
    let h = normalize(v + l);
    let n_dot_l = max(dot(n, l), 0.0);
    let n_dot_v = max(dot(n, v), 0.001);
    let n_dot_h = max(dot(n, h), 0.0);
    let h_dot_v = max(dot(h, v), 0.0);

    let ndf = distribution_ggx(n_dot_h, roughness);
    let g = geometry_smith(n_dot_v, n_dot_l, roughness);
    let f = fresnel_schlick(h_dot_v, f0);

    let spec = (ndf * g * f) / max(4.0 * n_dot_v * n_dot_l, 1e-4);
    let kd = (vec3<f32>(1.0) - f) * (1.0 - metallic);
    return (kd * albedo / PI + spec) * radiance * n_dot_l;
}

fn sample_shadow_adaptive(shadow_pos: vec4<f32>, pcf_quality: i32) -> f32 {
    if (pcf_quality <= 0) {
        return 1.0;
    }
    let proj = shadow_pos.xyz / max(shadow_pos.w, 1e-5);
    let uv = vec2<f32>(proj.x * 0.5 + 0.5, 0.5 - proj.y * 0.5);
    let depth = proj.z - 0.0018;
    if (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0 || depth < 0.0 || depth > 1.0) {
        return 1.0;
    }

    let texel = frame.fx.z;
    if (pcf_quality == 1) {
        return textureSampleCompareLevel(shadow_tex, shadow_sampler, uv, depth);
    }
    if (pcf_quality == 2) {
        // 4-tap rotated grid (smooth & 2.25x cheaper than 9-tap on UHD 730)
        var s = 0.0;
        s += textureSampleCompareLevel(shadow_tex, shadow_sampler, clamp(uv + vec2<f32>(-0.37, 0.72) * texel, vec2<f32>(0.0), vec2<f32>(1.0)), depth);
        s += textureSampleCompareLevel(shadow_tex, shadow_sampler, clamp(uv + vec2<f32>(0.72, 0.37) * texel, vec2<f32>(0.0), vec2<f32>(1.0)), depth);
        s += textureSampleCompareLevel(shadow_tex, shadow_sampler, clamp(uv + vec2<f32>(0.37, -0.72) * texel, vec2<f32>(0.0), vec2<f32>(1.0)), depth);
        s += textureSampleCompareLevel(shadow_tex, shadow_sampler, clamp(uv + vec2<f32>(-0.72, -0.37) * texel, vec2<f32>(0.0), vec2<f32>(1.0)), depth);
        return s * 0.25;
    }

    var sum = 0.0;
    for (var dx: i32 = -1; dx <= 1; dx = dx + 1) {
        for (var dy: i32 = -1; dy <= 1; dy = dy + 1) {
            let off = vec2<f32>(f32(dx), f32(dy)) * texel;
            sum += textureSampleCompareLevel(shadow_tex, shadow_sampler, clamp(uv + off, vec2<f32>(0.0), vec2<f32>(1.0)), depth);
        }
    }
    return sum / 9.0;
}

fn aces_tonemap(x: vec3<f32>) -> vec3<f32> {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    return clamp((x * (a * x + b)) / (x * (c * x + d) + e), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn uv_checker_color(uv: vec2<f32>) -> vec3<f32> {
    let cell = floor(uv * 8.0);
    let checker = ((i32(cell.x) + i32(cell.y)) & 1) == 0;
    let gx = fract(uv.x * 8.0);
    let gy = fract(uv.y * 8.0);
    let border = gx < 0.04 || gy < 0.04;
    let base = select(vec3<f32>(0.18, 0.52, 0.68), vec3<f32>(0.12, 0.14, 0.18), checker);
    let tint = vec3<f32>(clamp(uv.x, 0.0, 1.0) * 0.45, clamp(uv.y, 0.0, 1.0) * 0.45, 0.25);
    return select(mix(base, tint, 0.35), vec3<f32>(0.92, 0.62, 0.15), border);
}

@fragment
fn fs_main(in: VertexOut, @builtin(front_facing) is_front: bool) -> @location(0) vec4<f32> {
    // Texture samples stay uniform at top of fs_main for hardware mip derivatives
    let albedo_s = textureSampleBias(tex_albedo, tex_sampler, in.uv, frame.camera_pos.w);
    let normal_s = textureSampleBias(tex_normal, tex_sampler, in.uv, frame.camera_pos.w);
    let orm_s = textureSampleBias(tex_orm, tex_sampler, in.uv, frame.camera_pos.w);

    var base_rgba = obj.base_color;
    if (obj.flags.x != 0u) {
        base_rgba = base_rgba * albedo_s;
    }

    if ((obj.flags.w & 4u) != 0u && base_rgba.a < obj.metal_alpha.y) {
        discard;
    }

    let packed_fx = i32(frame.fx.y + 0.5);
    let pcf_quality = packed_fx & 15;
    let fast_nav = (packed_fx & 16) != 0;

    let geom_n = normalize(in.world_normal) * select(-1.0, 1.0, is_front);
    var n = geom_n;
    if (obj.flags.y != 0u && !fast_nav) {
        let t = normalize(in.world_tangent.xyz - n * dot(n, in.world_tangent.xyz));
        let b = cross(n, t) * in.world_tangent.w;
        let tbn = mat3x3<f32>(t, b, n);
        let map_n = normal_s.xyz * 2.0 - vec3<f32>(1.0);
        let scaled_n = normalize(vec3<f32>(map_n.xy * obj.metal_alpha.z, max(map_n.z, 0.01)));
        n = normalize(tbn * scaled_n);
    }

    var ao = 1.0;
    var roughness = clamp(obj.emissive_rough.w, 0.04, 1.0);
    var metallic = clamp(obj.metal_alpha.x, 0.0, 1.0);
    if (obj.flags.z != 0u) {
        ao = mix(1.0, orm_s.r, obj.metal_alpha.w * frame.fx.x);
        roughness = clamp(roughness * orm_s.g, 0.04, 1.0);
        metallic = clamp(metallic * orm_s.b, 0.0, 1.0);
    }

    let v = normalize(frame.camera_pos.xyz - in.world_pos);
    let mode = i32(frame.flags.x + 0.5);
    let tex_chan = i32(frame.flags.y + 0.5);

    var out_color = vec3<f32>(0.0);
    var out_alpha = base_rgba.a;

    if (mode == 0) {
        let ndl = max(dot(geom_n, normalize(frame.key_dir_int.xyz)), 0.0);
        let hemi = geom_n.y * 0.25 + 0.75;
        out_color = base_rgba.rgb * (0.28 * hemi + 0.72 * ndl);
    } else if (mode == 5) {
        let ndl = max(dot(geom_n, normalize(frame.key_dir_int.xyz)), 0.0);
        let rim = pow(1.0 - max(dot(geom_n, v), 0.0), 3.0) * 0.22;
        out_color = vec3<f32>(0.76, 0.73, 0.69) * (0.26 + 0.74 * ndl) + vec3<f32>(rim);
    } else if (mode == 6) {
        let view_dir = normalize(frame.camera_pos.xyz - in.world_pos);
        let right = normalize(cross(vec3<f32>(0.0, 1.0, 0.0), view_dir));
        let up = cross(view_dir, right);
        let ny = dot(n, up);
        let nz = max(dot(n, view_dir), 0.0);
        let spec = pow(clamp(dot(reflect(-view_dir, n), normalize(vec3<f32>(0.45, 0.65, 0.6))), 0.0, 1.0), 28.0);
        out_color = vec3<f32>(0.22, 0.24, 0.28) + vec3<f32>(0.42, 0.36, 0.32) * max(ny * 0.5 + 0.5, 0.0) + vec3<f32>(0.25, 0.28, 0.33) * nz + vec3<f32>(0.9, 0.85, 0.8) * spec * 0.65;
    } else if (mode == 7) {
        let ndl = max(dot(geom_n, normalize(frame.key_dir_int.xyz)), 0.0);
        out_color = uv_checker_color(in.uv) * (0.35 + 0.65 * ndl);
    } else if (mode == 8) {
        out_color = n * 0.5 + vec3<f32>(0.5);
    } else if (mode == 9) {
        let ndl = max(dot(geom_n, normalize(frame.key_dir_int.xyz)), 0.0);
        let orient = select(vec3<f32>(0.88, 0.16, 0.14), vec3<f32>(0.16, 0.45, 0.92), is_front);
        out_color = orient * (0.45 + 0.55 * ndl);
    } else if (mode == 10) {
        if (tex_chan == 1) { out_color = base_rgba.rgb; }
        else if (tex_chan == 2) { out_color = normal_s.rgb; }
        else if (tex_chan == 3) { out_color = vec3<f32>(roughness); }
        else if (tex_chan == 4) { out_color = vec3<f32>(metallic); }
        else if (tex_chan == 5) { out_color = vec3<f32>(ao); }
        else { out_color = base_rgba.rgb; }
    } else if (fast_nav && (mode == 1 || mode == 2)) {
        // Simplified fast navigation shading during active camera motion (restores automatically on stop)
        let key_l = normalize(frame.key_dir_int.xyz);
        let ndl = max(dot(n, key_l), 0.0);
        let hemi = mix(0.24, 0.52, n.y * 0.5 + 0.5) * frame.fx.w;
        let h = normalize(v + key_l);
        let spec = pow(max(dot(n, h), 0.0), mix(64.0, 6.0, roughness)) * mix(0.04, 0.5, 1.0 - roughness);
        let lit = (base_rgba.rgb * (hemi + ndl * frame.key_dir_int.w * 0.42) + vec3<f32>(spec)) * ao + obj.emissive_rough.xyz * 2.0;
        out_color = lit * frame.flags.z;
    } else {
        // Full PBR (Material Preview = 1, Rendered + Adaptive Shadow = 2, X-Ray = 4) -> outputs linear HDR
        let albedo = base_rgba.rgb;
        let f0 = mix(vec3<f32>(0.04), albedo, metallic);
        let key_l = normalize(frame.key_dir_int.xyz);
        let fill_l = normalize(frame.fill_dir_int.xyz);

        var shadow_vis = 1.0;
        if (mode == 2 && frame.flags.w > 0.01 && pcf_quality > 0) {
            let shadow_pcf = sample_shadow_adaptive(in.shadow_pos, pcf_quality);
            shadow_vis = mix(1.0, shadow_pcf, frame.flags.w);
        }

        let direct_key = eval_light(n, v, key_l, frame.key_color.rgb * frame.key_dir_int.w, albedo, metallic, roughness, f0) * shadow_vis;
        let direct_fill = eval_light(n, v, fill_l, frame.fill_color.rgb * frame.fill_dir_int.w, albedo, metallic, roughness, f0);

        let r = reflect(-v, n);
        let env_spec = sample_studio_env(r, roughness);
        let env_diff = sample_studio_env(n, 1.0);
        let f_env = fresnel_schlick(max(dot(n, v), 0.0), f0);
        let kd_env = (vec3<f32>(1.0) - f_env) * (1.0 - metallic);
        let ambient = (kd_env * albedo * env_diff * 0.45 + f_env * env_spec * (1.0 - roughness * 0.65) * 0.65) * ao;

        let lit = (direct_key + direct_fill + ambient + obj.emissive_rough.xyz * 1.8) * frame.flags.z;
        out_color = lit;
        if (mode == 4) {
            out_alpha = 0.42;
        }
    }

    if ((obj.flags.w & 2u) != 0u || in.inst_selected > 0.5) {
        let rim = pow(1.0 - max(dot(geom_n, v), 0.0), 2.5);
        out_color = mix(out_color, vec3<f32>(0.98, 0.58, 0.12), 0.14 + 0.45 * rim);
    }

    return vec4<f32>(out_color, out_alpha);
}
