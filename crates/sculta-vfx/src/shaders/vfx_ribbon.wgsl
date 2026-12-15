struct RibbonFrameUniform {
    view_proj: mat4x4<f32>,
    cam_pos: vec4<f32>,   // xyz, w=time
    vp_params: vec4<f32>, // x=near, y=far, z=active_w, w=active_h
    uv_max: vec4<f32>,    // xy=uv_max, z=distortion_enabled, w=tile_idx
};

@group(0) @binding(0) var<uniform> frame: RibbonFrameUniform;
@group(0) @binding(1) var atlas_tex: texture_2d<f32>;
@group(0) @binding(2) var atlas_samp: sampler;
@group(0) @binding(3) var depth_tex: texture_depth_2d;
@group(0) @binding(4) var scene_copy_tex: texture_2d<f32>;

struct VsIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec4<f32>,
    @location(4) aux: vec4<f32>, // x=life_t, y=ribbon_u, z=distort, w=emissive_hdr
};

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) aux: vec4<f32>,
    @location(3) world_pos: vec3<f32>,
    @location(4) world_normal: vec3<f32>,
};

@vertex
fn vs_ribbon(in: VsIn) -> VsOut {
    var out: VsOut;
    out.clip_pos = frame.view_proj * vec4<f32>(in.pos, 1.0);
    out.uv = in.uv;
    out.color = in.color;
    out.aux = in.aux;
    out.world_pos = in.pos;
    out.world_normal = in.normal;
    return out;
}

fn tile_sample_uv(uv: vec2<f32>, tile: u32) -> vec2<f32> {
    let tx = f32(tile & 3u);
    let ty = f32((tile >> 2u) & 3u);
    let wrapped = fract(uv);
    return (vec2<f32>(tx, ty) + clamp(wrapped, vec2<f32>(0.015), vec2<f32>(0.985))) * 0.25;
}

@fragment
fn fs_ribbon(in: VsOut) -> @location(0) vec4<f32> {
    let tile = u32(in.aux.y + 0.5);
    let tex_s = textureSample(atlas_tex, atlas_samp, tile_sample_uv(in.uv, tile));
    let n = normalize(in.world_normal + vec3<f32>(0.0, 1e-4, 0.0));
    let v = normalize(frame.cam_pos.xyz - in.world_pos);
    let fresnel = pow(1.0 - abs(dot(n, v)), 1.6);

    var alpha = tex_s.a * in.color.a;
    if (alpha < 0.005) {
        discard;
    }

    var col = tex_s.rgb * in.color.rgb * (1.0 + fresnel * 0.65);

    if (frame.uv_max.z > 0.5 && in.aux.z > 0.001) {
        let scr_uv = (in.clip_pos.xy / vec2<f32>(max(frame.vp_params.z, 1.0), max(frame.vp_params.w, 1.0))) * frame.uv_max.xy;
        let off = vec2<f32>(tex_s.r - 0.5, tex_s.g - 0.5) * in.aux.z;
        let bg = textureSampleLevel(scene_copy_tex, atlas_samp, clamp(scr_uv + off, vec2<f32>(0.0), frame.uv_max.xy), 0.0).rgb;
        col = mix(bg, col, clamp(alpha * 0.75, 0.0, 1.0));
    }

    return vec4<f32>(col * in.aux.w, alpha);
}
