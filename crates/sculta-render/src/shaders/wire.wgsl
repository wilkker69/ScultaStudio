struct WireFrame {
    mvp: mat4x4<f32>,
    color: vec4<f32>,
};

@group(0) @binding(0) var<uniform> wire_u: WireFrame;

struct WireIn {
    @location(0) pos: vec3<f32>,
};

@vertex
fn vs_wire(in: WireIn) -> @builtin(position) vec4<f32> {
    var p = wire_u.mvp * vec4<f32>(in.pos, 1.0);
    p.z = p.z - 0.00015 * p.w;
    return p;
}

@fragment
fn fs_wire() -> @location(0) vec4<f32> {
    return wire_u.color;
}
