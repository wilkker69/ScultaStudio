struct FxaaUniforms {
    uv_scale: vec2<f32>,
    texel_size: vec2<f32>,
};

@group(0) @binding(0) var<uniform> fxaa: FxaaUniforms;
@group(0) @binding(1) var src_tex: texture_2d<f32>;
@group(0) @binding(2) var src_sampler: sampler;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_fxaa(@builtin(vertex_index) vid: u32) -> VsOut {
    // Full-screen triangle
    let x = f32((vid << 1u) & 2u);
    let y = f32(vid & 2u);
    var out: VsOut;
    out.pos = vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
    out.uv = vec2<f32>(x, y) * fxaa.uv_scale;
    return out;
}

fn luma(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.299, 0.587, 0.114));
}

@fragment
fn fs_fxaa(in: VsOut) -> @location(0) vec4<f32> {
    let uv = clamp(in.uv, vec2<f32>(0.0), fxaa.uv_scale - fxaa.texel_size * 0.5);
    let d = fxaa.texel_size;

    let c_m = textureSampleLevel(src_tex, src_sampler, uv, 0.0);
    let c_nw = textureSampleLevel(src_tex, src_sampler, uv + vec2<f32>(-d.x, -d.y), 0.0).rgb;
    let c_ne = textureSampleLevel(src_tex, src_sampler, uv + vec2<f32>(d.x, -d.y), 0.0).rgb;
    let c_sw = textureSampleLevel(src_tex, src_sampler, uv + vec2<f32>(-d.x, d.y), 0.0).rgb;
    let c_se = textureSampleLevel(src_tex, src_sampler, uv + vec2<f32>(d.x, d.y), 0.0).rgb;

    let lm = luma(c_m.rgb);
    let lnw = luma(c_nw);
    let lne = luma(c_ne);
    let lsw = luma(c_sw);
    let lse = luma(c_se);

    let lmin = min(lm, min(min(lnw, lne), min(lsw, lse)));
    let lmax = max(lm, max(max(lnw, lne), max(lsw, lse)));
    let lrange = lmax - lmin;

    if (lrange < max(0.0312, lmax * 0.125)) {
        return c_m;
    }

    var dir = vec2<f32>(
        -((lnw + lne) - (lsw + lse)),
        (lnw + lsw) - (lne + lse),
    );
    let dir_reduce = max((lnw + lne + lsw + lse) * (0.25 * 0.125), 1.0 / 128.0);
    let rcp_dir = 1.0 / (min(abs(dir.x), abs(dir.y)) + dir_reduce);
    dir = clamp(dir * rcp_dir, vec2<f32>(-8.0), vec2<f32>(8.0)) * d;

    let a1 = textureSampleLevel(src_tex, src_sampler, uv + dir * (1.0 / 3.0 - 0.5), 0.0).rgb;
    let a2 = textureSampleLevel(src_tex, src_sampler, uv + dir * (2.0 / 3.0 - 0.5), 0.0).rgb;
    let rgb_a = 0.5 * (a1 + a2);

    let b1 = textureSampleLevel(src_tex, src_sampler, uv + dir * (-0.5), 0.0).rgb;
    let b2 = textureSampleLevel(src_tex, src_sampler, uv + dir * 0.5, 0.0).rgb;
    let rgb_b = rgb_a * 0.5 + 0.25 * (b1 + b2);

    let lb = luma(rgb_b);
    let out_rgb = select(rgb_b, rgb_a, lb < lmin || lb > lmax);
    return vec4<f32>(out_rgb, c_m.a);
}
