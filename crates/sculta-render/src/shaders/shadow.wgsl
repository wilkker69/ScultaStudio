struct ShadowFrame {
    shadow_vp: mat4x4<f32>,
};

struct ShadowObj {
    model: mat4x4<f32>,
    has_skin: u32,
    _pad0: u32,
    _pad1: u32,
    _pad2: u32,
};

@group(0) @binding(0) var<uniform> s_frame: ShadowFrame;
@group(1) @binding(0) var<uniform> s_obj: ShadowObj;
@group(1) @binding(1) var<storage, read> s_joints: array<mat4x4<f32>>;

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
    @location(10) inst_meta: vec4<f32>,
};

@vertex
fn vs_shadow(in: VertexIn) -> @builtin(position) vec4<f32> {
    var local_pos = vec4<f32>(in.pos, 1.0);
    if (s_obj.has_skin != 0u) {
        let wsum = in.weights.x + in.weights.y + in.weights.z + in.weights.w;
        if (wsum > 1e-5) {
            let max_j = arrayLength(&s_joints) - 1u;
            let m =
                s_joints[min(in.joints.x, max_j)] * in.weights.x +
                s_joints[min(in.joints.y, max_j)] * in.weights.y +
                s_joints[min(in.joints.z, max_j)] * in.weights.z +
                s_joints[min(in.joints.w, max_j)] * in.weights.w;
            local_pos = m * local_pos;
        }
    }
    return s_frame.shadow_vp * s_obj.model * local_pos;
}

@vertex
fn vs_shadow_instanced(in: VertexIn, inst: InstanceIn) -> @builtin(position) vec4<f32> {
    let model = mat4x4<f32>(inst.m0, inst.m1, inst.m2, inst.m3);
    return s_frame.shadow_vp * model * vec4<f32>(in.pos, 1.0);
}
