struct LineFrame {
    contact: vec4<f32>,
    view_proj: mat4x4<f32>,
};

@group(0) @binding(0) var<uniform> line_frame: LineFrame;

struct LineIn {
    @location(0) pos: vec3<f32>,
    @location(1) color: vec4<f32>,
};

struct LineOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) color: vec4<f32>,
};

@vertex
fn vs_line(in: LineIn) -> LineOut {
    var out: LineOut;
    out.clip_pos = line_frame.view_proj * vec4<f32>(in.pos, 1.0);
    out.color = in.color;
    return out;
}

@fragment
fn fs_line(in: LineOut) -> @location(0) vec4<f32> {
    return in.color;
}

struct StudioOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) ndc: vec2<f32>,
    @location(1) @interpolate(flat) contact: vec4<f32>,
};

@vertex
fn vs_studio(@builtin(vertex_index) idx: u32) -> StudioOut {
    let xy = vec2<f32>(f32((idx << 1u) & 2u), f32(idx & 2u)) * 2.0 - 1.0;
    return StudioOut(vec4<f32>(xy, 1.0, 1.0), xy, line_frame.contact);
}

@fragment
fn fs_studio(in: StudioOut) -> @location(0) vec4<f32> {
    let pos = in.ndc;
    let q = (pos - vec2<f32>(-0.08, 0.14)) * vec2<f32>(0.84, 1.0);
    let pool = exp2(-1.65 * dot(q,q));
    let ambient = mix(vec3<f32>(0.018, 0.022, 0.032), vec3<f32>(0.115, 0.134, 0.168), pool);
    let d = (pos - in.contact.xy) / max(in.contact.zw, vec2<f32>(0.0001));
    let rr = dot(d,d);
    let shadow = select(0.0, 0.42 * exp2(-2.5*rr) + 0.37 * exp2(-10.0*rr), in.contact.z > 0.0);
    return vec4<f32>(ambient * (1.0-shadow), 1.0);
}
