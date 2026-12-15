struct BloomUniforms {
    texel_size: vec2<f32>,
    uv_max: vec2<f32>,
    params: vec4<f32>, // x=threshold, y=soft_knee, z=intensity, w=mode (0=prefilter, 1=down, 2=up)
};

@group(0) @binding(0) var<uniform> bu: BloomUniforms;
@group(0) @binding(1) var src_tex: texture_2d<f32>;
@group(0) @binding(2) var src_samp: sampler;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_bloom(@builtin(vertex_index) vid: u32) -> VsOut {
    let x = f32((vid << 1u) & 2u);
    let y = f32(vid & 2u);
    var out: VsOut;
    out.pos = vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
    out.uv = vec2<f32>(x, y) * bu.uv_max;
    return out;
}

fn clamp_uv(uv: vec2<f32>) -> vec2<f32> {
    return clamp(uv, vec2<f32>(0.0), bu.uv_max - bu.texel_size * 0.5);
}

fn sample_safe(uv: vec2<f32>) -> vec3<f32> {
    return textureSampleLevel(src_tex, src_samp, clamp_uv(uv), 0.0).rgb;
}

fn prefilter_karis(c: vec3<f32>, threshold: f32, knee: f32) -> vec3<f32> {
    let br = max(c.r, max(c.g, c.b));
    let rq = clamp(br - threshold + knee, 0.0, knee * 2.0 + 1e-4);
    let soft = (rq * rq) / max(4.0 * knee + 1e-4, 1e-4);
    let contrib = max(soft, br - threshold) / max(br, 1e-4);
    // Clamp ultra-bright HDR fireflies gently so bloom stays smooth on UHD 730
    return min(c * max(contrib, 0.0), vec3<f32>(12.0));
}

@fragment
fn fs_bloom(in: VsOut) -> @location(0) vec4<f32> {
    let d = bu.texel_size;
    let mode = i32(bu.params.w + 0.5);

    if (mode == 0) {
        // Bright prefilter + 4-tap box downsample
        let c0 = sample_safe(in.uv + vec2<f32>(-d.x, -d.y) * 0.5);
        let c1 = sample_safe(in.uv + vec2<f32>( d.x, -d.y) * 0.5);
        let c2 = sample_safe(in.uv + vec2<f32>(-d.x,  d.y) * 0.5);
        let c3 = sample_safe(in.uv + vec2<f32>( d.x,  d.y) * 0.5);
        let p0 = prefilter_karis(c0, bu.params.x, bu.params.y);
        let p1 = prefilter_karis(c1, bu.params.x, bu.params.y);
        let p2 = prefilter_karis(c2, bu.params.x, bu.params.y);
        let p3 = prefilter_karis(c3, bu.params.x, bu.params.y);
        return vec4<f32>((p0 + p1 + p2 + p3) * 0.25, 1.0);
    }

    if (mode == 1) {
        // 13-tap energy-preserving downsample
        let a = sample_safe(in.uv + vec2<f32>(-2.0 * d.x,  2.0 * d.y));
        let b = sample_safe(in.uv + vec2<f32>( 0.0,        2.0 * d.y));
        let c = sample_safe(in.uv + vec2<f32>( 2.0 * d.x,  2.0 * d.y));
        let dd = sample_safe(in.uv + vec2<f32>(-2.0 * d.x, 0.0));
        let e = sample_safe(in.uv);
        let f = sample_safe(in.uv + vec2<f32>( 2.0 * d.x,  0.0));
        let g = sample_safe(in.uv + vec2<f32>(-2.0 * d.x, -2.0 * d.y));
        let h = sample_safe(in.uv + vec2<f32>( 0.0,       -2.0 * d.y));
        let i = sample_safe(in.uv + vec2<f32>( 2.0 * d.x, -2.0 * d.y));
        let j = sample_safe(in.uv + vec2<f32>(-d.x,  d.y));
        let k = sample_safe(in.uv + vec2<f32>( d.x,  d.y));
        let l = sample_safe(in.uv + vec2<f32>(-d.x, -d.y));
        let m = sample_safe(in.uv + vec2<f32>( d.x, -d.y));

        var out_c = e * 0.125;
        out_c += (a + c + g + i) * 0.03125;
        out_c += (b + dd + f + h) * 0.0625;
        out_c += (j + k + l + m) * 0.125;
        return vec4<f32>(out_c, 1.0);
    }

    // 9-tap tent filter upsample (blended additively onto next larger mip)
    let x = d.x * 1.35;
    let y = d.y * 1.35;
    var up = sample_safe(in.uv) * 4.0;
    up += (sample_safe(in.uv + vec2<f32>(x, 0.0)) + sample_safe(in.uv + vec2<f32>(-x, 0.0))
         + sample_safe(in.uv + vec2<f32>(0.0, y)) + sample_safe(in.uv + vec2<f32>(0.0, -y))) * 2.0;
    up += sample_safe(in.uv + vec2<f32>(x, y)) + sample_safe(in.uv + vec2<f32>(-x, y))
        + sample_safe(in.uv + vec2<f32>(x, -y)) + sample_safe(in.uv + vec2<f32>(-x, -y));
    return vec4<f32>(up * (1.0 / 16.0) * bu.params.z, 1.0);
}
