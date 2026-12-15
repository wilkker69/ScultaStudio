use bytemuck::{Pod, Zeroable};
use serde::{Deserialize, Serialize};

/// CPU simulation state for deterministic checkpoints and fallback
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VfxParticle {
    pub pos: [f32; 3],
    pub vel: [f32; 3],
    pub age: f32,
    pub lifetime: f32,
    pub size: f32,
    pub size_base: f32,
    pub rot: f32,
    pub rot_vel: f32,
    pub seed: f32,
    pub color: [f32; 4],
    pub flipbook_frame: f32,
    pub stretch: f32,
    pub alive: bool,
}

impl Default for VfxParticle {
    fn default() -> Self {
        Self {
            pos: [0.0; 3],
            vel: [0.0; 3],
            age: 0.0,
            lifetime: 1.0,
            size: 0.2,
            size_base: 0.2,
            rot: 0.0,
            rot_vel: 0.0,
            seed: 0.5,
            color: [1.0; 4],
            flipbook_frame: 0.0,
            stretch: 0.0,
            alive: false,
        }
    }
}

/// GPU storage particle layout (80 bytes, 16-byte aligned)
#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct VfxParticleGpu {
    pub pos_age: [f32; 4],       // xyz, age
    pub vel_life: [f32; 4],      // xyz, lifetime
    pub color: [f32; 4],         // rgba HDR
    pub size_rot_seed: [f32; 4], // x=size, y=rot, z=rot_vel, w=seed
    pub aux: [f32; 4],           // x=frame, y=base_size, z=emitter_id, w=alive(>0.5)
}

impl Default for VfxParticleGpu {
    fn default() -> Self {
        Self::zeroed()
    }
}

/// Indirect draw arguments written by GPU compute shader (`wgpu::draw_indirect`)
#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct VfxDrawIndirectArgs {
    pub vertex_count: u32,
    pub instance_count: u32,
    pub first_vertex: u32,
    pub first_instance: u32,
}

/// Dynamic vertex for procedural ribbons, trails, beams, lightning, rings and portals
#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct VfxRibbonVertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    pub color: [f32; 4],
    pub aux: [f32; 4], // x=life_t, y=ribbon_u, z=distort, w=emissive_boost
}

/// GPU compute simulation uniform block (must stay 16-byte aligned with WGSL)
#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct VfxSimUniformGpu {
    pub emitter_model: [[f32; 4]; 4],
    pub params0: [f32; 4],     // x=dt, y=time, z=spawn_count_f32, w=max_particles_f32
    pub params1: [f32; 4],     // x=shape_id, y=shape_radius, z=shape_arg2, w=seed_f32
    pub box_extents: [f32; 4], // xyz=box/cone/vel_dir, w=cone_angle_rad
    pub vel_params: [f32; 4],  // xyz=base_dir, w=speed_min
    pub vel_range: [f32; 4],   // x=speed_max, y=life_min, z=life_max, w=drag
    pub gravity_acc: [f32; 4], // xyz=gravity+accel, w=turbulence_strength
    pub noise_vort: [f32; 4],  // x=turb_freq, y=curl_strength, z=curl_scale, w=vortex_strength
    pub vortex_axis: [f32; 4], // xyz=axis, w=vortex_pull
    pub attractor: [f32; 4],   // xyz=attractor_pos, w=attractor_strength
    pub collision: [f32; 4],   // x=coll_enabled, y=coll_y, z=coll_bounce, w=base_size_min
    pub size_rot: [f32; 4],    // x=size_max, y=rot_min, z=rot_max, w=rot_vel
    pub flip_info: [f32; 4],   // x=flip_total, y=flip_fps, z=vec_field_strength, w=stretch_factor
    pub vec_field: [f32; 4],   // xyz=vec_field_dir, w=reset_flag
    pub size_lut: [[f32; 4]; 2],    // 8 floats
    pub opacity_lut: [[f32; 4]; 2], // 8 floats
    pub vel_lut: [[f32; 4]; 2],     // 8 floats
    pub color_lut: [[f32; 4]; 8],   // 8 RGBA stops
}
