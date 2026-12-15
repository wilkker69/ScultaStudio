struct PostUniforms {
    uv_max: vec2<f32>,
    texel_size: vec2<f32>,
    color_grade: vec4<f32>, // x=exposure, y=contrast, z=saturation, w=temperature
    fx_params: vec4<f32>,   // x=bloom_intensity, y=vignette, z=chromatic_aberration, w=motion_blur
    flags: vec4<f32>,       // x=tonemap_enabled, y=bypass_hdr (debug shading modes), z=cam_vel_x, w=cam_vel_y
};

@group(0) @binding(0) var<uniform> pu: PostUniforms;
@group(0) @binding(1) var hdr_tex: texture_2d<f32>;
@group(0) @binding(2) var bloom_tex: texture_2d<f32>;
@group(0) @binding(3) var post_samp: sampler;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_post(@builtin(vertex_index) vid: u32) -> VsOut {
    let x = f32((vid << 1u) & 2u);
    let y = f32(vid & 2u);
    var out: VsOut;
    out.pos = vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
    out.uv = vec2<f32>(x, y) * pu.uv_max;
    return out;
}

fn aces_tonemap(x: vec3<f32>) -> vec3<f32> {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    return clamp((x * (a * x + b)) / (x * (c * x + d) + e), vec3<f32>(0.0), vec3<f32>(1.0));
}

@fragment
fn fs_post(in: VsOut) -> @location(0) vec4<f32> {
    let max_uv = max(pu.uv_max - pu.texel_size * 0.5, vec2<f32>(0.001));
    let uv = clamp(in.uv, vec2<f32>(0.0), max_uv);
    let center = pu.uv_max * 0.5;
    let delta = uv - center;

    var hdr_s = textureSampleLevel(hdr_tex, post_samp, uv, 0.0);

    // Bypass HDR/Bloom/Tonemap for pure diagnostic modes (Wireframe, UV Checker, Normals, TextureMaps)
    if (pu.flags.y > 0.5) {
        return hdr_s;
    }

    var hdr_rgb = hdr_s.rgb;

    // Optional Chromatic Aberration (radial RGB dispersion)
    if (pu.fx_params.z > 0.0001) {
        let dir = delta * pu.fx_params.z;
        let r = textureSampleLevel(hdr_tex, post_samp, clamp(uv + dir, vec2<f32>(0.0), max_uv), 0.0).r;
        let b = textureSampleLevel(hdr_tex, post_samp, clamp(uv - dir, vec2<f32>(0.0), max_uv), 0.0).b;
        hdr_rgb = vec3<f32>(r, hdr_rgb.g, b);
    }

    // Optional Directional Camera Motion Blur
    if (pu.fx_params.w > 0.001 && (abs(pu.flags.z) + abs(pu.flags.w)) > 0.0001) {
        let mvec = vec2<f32>(pu.flags.z, pu.flags.w) * pu.fx_params.w * 0.015;
        var acc = hdr_rgb;
        acc += textureSampleLevel(hdr_tex, post_samp, clamp(uv + mvec, vec2<f32>(0.0), max_uv), 0.0).rgb;
        acc += textureSampleLevel(hdr_tex, post_samp, clamp(uv - mvec, vec2<f32>(0.0), max_uv), 0.0).rgb;
        hdr_rgb = acc / 3.0;
    }

    // Add Multi-Mip HDR Bloom
    if (pu.fx_params.x > 0.001) {
        let bloom_rgb = textureSampleLevel(bloom_tex, post_samp, uv, 0.0).rgb;
        hdr_rgb += bloom_rgb * pu.fx_params.x;
    }

    // Exposure & ACES Filmic Tone Mapping
    var col = hdr_rgb * pu.color_grade.x;
    if (pu.flags.x > 0.5) {
        col = aces_tonemap(col);
    } else {
        col = clamp(col, vec3<f32>(0.0), vec3<f32>(1.0));
    }

    // Color Grading: Temperature, Contrast, Saturation
    let temp = pu.color_grade.w;
    col = vec3<f32>(col.r * (1.0 + temp * 0.14), col.g, col.b * (1.0 - temp * 0.14));
    col = clamp((col - vec3<f32>(0.5)) * pu.color_grade.y + vec3<f32>(0.5), vec3<f32>(0.0), vec3<f32>(1.0));
    let luma = dot(col, vec3<f32>(0.2126, 0.7152, 0.0722));
    col = clamp(mix(vec3<f32>(luma), col, pu.color_grade.z), vec3<f32>(0.0), vec3<f32>(1.0));

    // Optional Vignette
    if (pu.fx_params.y > 0.001) {
        let norm_d = length(delta / max(center, vec2<f32>(0.001)));
        let vig = 1.0 - smoothstep(0.55, 1.45, norm_d) * pu.fx_params.y;
        col *= vig;
    }

    return vec4<f32>(col, hdr_s.a);
}
