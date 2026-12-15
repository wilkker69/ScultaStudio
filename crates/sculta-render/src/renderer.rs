use crate::metrics::{query_process_memory_mb, FrameTimer, RenderDiagnostics};
use crate::profiles::{GraphicsSettings, LodBias, ShadingMode, TextureChannelView};
use anyhow::{anyhow, Result};
use bytemuck::{Pod, Zeroable};
use glam::{Mat3, Mat4, Vec3};
use sculta_core::{
    Aabb, AlphaMode, CameraState, MaterialData, MeshData, MeshSelection, Scene, TextureData, Vertex,
};
use sculta_vfx::{VfxRenderer, VfxSystem};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use wgpu::util::DeviceExt;

const QUERY_SLOTS: usize = 3;
const QUERIES_PER_SLOT: u32 = 12; // [0,1]=shadow, [2,3]=main, [4,5]=vfx, [6,7]=bloom, [8,9]=post, [10,11]=fxaa
const RESOLVE_SLOT_STRIDE: u64 = 256; // wgpu::QUERY_RESOLVE_BUFFER_ALIGNMENT
const HDR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const BLOOM_MIPS: usize = 4;

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
struct FrameUniforms {
    view_proj: [[f32; 4]; 4],
    shadow_vp: [[f32; 4]; 4],
    camera_pos: [f32; 4],
    key_dir_int: [f32; 4],
    key_color: [f32; 4],
    fill_dir_int: [f32; 4],
    fill_color: [f32; 4],
    bg_color: [f32; 4],
    flags: [f32; 4],
    fx: [f32; 4],
}

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
struct ObjectUniforms {
    model: [[f32; 4]; 4],
    normal_mat: [[f32; 4]; 4],
    base_color: [f32; 4],
    emissive_rough: [f32; 4],
    metal_alpha: [f32; 4],
    flags: [u32; 4],
}

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
struct InstanceRaw {
    model: [[f32; 4]; 4],
    meta: [f32; 4], // x: selected (1.0 / 0.0)
}

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
struct ShadowFrame {
    shadow_vp: [[f32; 4]; 4],
}

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
struct ShadowObj {
    model: [[f32; 4]; 4],
    has_skin: u32,
    _pad: [u32; 3],
}

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
struct LineVertex {
    pos: [f32; 3],
    color: [f32; 4],
}

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
struct LineFrame {
    contact: [f32; 4],
    view_proj: [[f32; 4]; 4],
}

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
struct WireUniforms {
    mvp: [[f32; 4]; 4],
    color: [f32; 4],
}

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
struct FxaaUniforms {
    uv_scale: [f32; 2],
    texel_size: [f32; 2],
}

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
struct BloomUniforms {
    texel_size: [f32; 2],
    uv_max: [f32; 2],
    params: [f32; 4], // x=threshold, y=soft_knee, z=intensity, w=mode
}

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
struct PostUniforms {
    uv_max: [f32; 2],
    texel_size: [f32; 2],
    color_grade: [f32; 4],
    fx_params: [f32; 4],
    flags: [f32; 4],
}

#[derive(Clone, Debug)]
pub struct RenderParams {
    pub shading: ShadingMode,
    pub tex_channel: TextureChannelView,
    pub show_grid: bool,
    pub show_axes: bool,
    pub show_wire_overlay: bool,
    pub studio_backdrop: bool,
    pub transparent_bg: bool,
    pub bg_color: [f32; 3],
    pub exposure: f32,
    pub key_azimuth_deg: f32,
    pub key_elevation_deg: f32,
    pub key_intensity: f32,
    pub studio_hdri_intensity: f32,
    pub camera_moving: bool,
    pub animating: bool,
    pub selected_node: Option<usize>,
    pub edit_selection: Option<MeshSelection>,
}

impl Default for RenderParams {
    fn default() -> Self {
        Self {
            shading: ShadingMode::Rendered,
            tex_channel: TextureChannelView::All,
            show_grid: true,
            show_axes: true,
            show_wire_overlay: false,
            studio_backdrop: true,
            transparent_bg: false,
            bg_color: [0.095, 0.105, 0.128],
            exposure: 1.05,
            key_azimuth_deg: 38.0,
            key_elevation_deg: 52.0,
            key_intensity: 2.3,
            studio_hdri_intensity: 0.75,
            camera_moving: false,
            animating: false,
            selected_node: None,
            edit_selection: None,
        }
    }
}

struct GpuTexture {
    _tex: wgpu::Texture,
    view: wgpu::TextureView,
    bytes_vram: usize,
}

#[allow(dead_code)]
struct GpuMesh {
    vb: wgpu::Buffer,
    ib_lods: Vec<wgpu::Buffer>,
    lod_counts: Vec<u32>,
    edge_ib: Option<wgpu::Buffer>,
    edge_count: u32,
    material_idx: usize,
    aabb_local: Aabb,
    is_dynamic_morph: bool,
    last_morph_weights: Vec<f32>,
    morph_scratch: Vec<Vertex>,
    last_geometry_version: u64,
    bytes_vram: usize,
}

struct GpuDrawItem {
    node_idx: usize,
    mesh_idx: usize,
    material_idx: usize,
    is_batched: bool,
    skin_idx: Option<usize>,
    model: Mat4,
    aabb_world: Aabb,
    obj_uniform_buf: wgpu::Buffer,
    shadow_obj_buf: wgpu::Buffer,
    joints_buf: wgpu::Buffer,
    wire_uniform_buf: wgpu::Buffer,
    pbr_bg: wgpu::BindGroup,
    shadow_bg: wgpu::BindGroup,
    wire_bg: wgpu::BindGroup,
    bytes_vram: usize,
}

#[allow(dead_code)]
struct InstancedGroup {
    mesh_idx: usize,
    material_idx: usize,
    node_indices: Vec<usize>,
    instance_buf: wgpu::Buffer,
    instance_scratch: Vec<InstanceRaw>,
    // Uses first node's pbr_bg / shadow_bg for shared material & dummy identity uniform
    shared_obj_buf: wgpu::Buffer,
    shared_shadow_buf: wgpu::Buffer,
    shared_joints_buf: wgpu::Buffer,
    pbr_bg: wgpu::BindGroup,
    shadow_bg: wgpu::BindGroup,
    aabb_world: Aabb,
    bytes_vram: usize,
}

struct GpuScene {
    meshes: Vec<GpuMesh>,
    batches: Vec<GpuMesh>,
    batch_draws: Vec<GpuDrawItem>,
    node_draws: Vec<GpuDrawItem>,
    node_draw_map: HashMap<usize, usize>,
    static_batched_nodes: HashSet<usize>,
    demoted_static_nodes: HashSet<usize>,
    instanced_groups: Vec<InstancedGroup>,
    instanced_nodes: HashSet<usize>,
    _textures: Vec<GpuTexture>,
    vram_bytes: usize,
    unbatched_primitives: usize,
    last_topology_version: u64,
    last_transform_version: u64,
    last_material_version: u64,
    last_selected_node: Option<usize>,
}

struct QuerySlot {
    readback_buf: wgpu::Buffer,
    in_flight: bool,
    mapped_ready: Arc<AtomicBool>,
    has_shadow: bool,
    has_vfx: bool,
    has_bloom: bool,
    has_post: bool,
    has_fxaa: bool,
}

struct GpuProfiler {
    query_set: wgpu::QuerySet,
    resolve_buf: wgpu::Buffer,
    slots: [QuerySlot; QUERY_SLOTS],
    next_slot: usize,
    timestamp_period_ns: f32,
    pub last_shadow_ms: f32,
    pub last_main_ms: f32,
    pub last_vfx_ms: f32,
    pub last_bloom_ms: f32,
    pub last_post_ms: f32,
    pub last_fxaa_ms: f32,
}

impl GpuProfiler {
    fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let query_set = device.create_query_set(&wgpu::QuerySetDescriptor {
            label: Some("sculta_ts_queries"),
            ty: wgpu::QueryType::Timestamp,
            count: (QUERY_SLOTS as u32) * QUERIES_PER_SLOT,
        });
        let total_bytes = (QUERY_SLOTS as u64) * RESOLVE_SLOT_STRIDE;
        let resolve_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ts_resolve_buf"),
            size: total_bytes,
            usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let slot_bytes = (QUERIES_PER_SLOT as u64) * 8;
        let make_slot = |i: usize| QuerySlot {
            readback_buf: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(&format!("ts_readback_{i}")),
                size: slot_bytes,
                usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            in_flight: false,
            mapped_ready: Arc::new(AtomicBool::new(false)),
            has_shadow: false,
            has_vfx: false,
            has_bloom: false,
            has_post: false,
            has_fxaa: false,
        };
        Self {
            query_set,
            resolve_buf,
            slots: [make_slot(0), make_slot(1), make_slot(2)],
            next_slot: 0,
            timestamp_period_ns: queue.get_timestamp_period(),
            last_shadow_ms: 0.0,
            last_main_ms: 0.0,
            last_vfx_ms: 0.0,
            last_bloom_ms: 0.0,
            last_post_ms: 0.0,
            last_fxaa_ms: 0.0,
        }
    }

    fn harvest(&mut self, device: &wgpu::Device) {
        device.poll(wgpu::Maintain::Poll);
        let period_ms = self.timestamp_period_ns * 1e-6;
        for slot in &mut self.slots {
            if slot.in_flight && slot.mapped_ready.load(Ordering::Acquire) {
                {
                    let slice = slot.readback_buf.slice(..);
                    let data = slice.get_mapped_range();
                    let ts: &[u64] = bytemuck::cast_slice(&data);
                    if ts.len() >= 12 {
                        self.last_shadow_ms = if slot.has_shadow && ts[1] > ts[0] { ((ts[1] - ts[0]) as f32) * period_ms } else { 0.0 };
                        if ts[3] > ts[2] {
                            self.last_main_ms = ((ts[3] - ts[2]) as f32) * period_ms;
                        }
                        self.last_vfx_ms = if slot.has_vfx && ts[5] > ts[4] { ((ts[5] - ts[4]) as f32) * period_ms } else { 0.0 };
                        self.last_bloom_ms = if slot.has_bloom && ts[7] > ts[6] { ((ts[7] - ts[6]) as f32) * period_ms } else { 0.0 };
                        self.last_post_ms = if slot.has_post && ts[9] > ts[8] { ((ts[9] - ts[8]) as f32) * period_ms } else { 0.0 };
                        self.last_fxaa_ms = if slot.has_fxaa && ts[11] > ts[10] { ((ts[11] - ts[10]) as f32) * period_ms } else { 0.0 };
                    }
                }
                slot.readback_buf.unmap();
                slot.in_flight = false;
                slot.mapped_ready.store(false, Ordering::Release);
            }
        }
    }

    fn try_acquire_slot(&mut self) -> Option<usize> {
        let s = self.next_slot;
        if !self.slots[s].in_flight {
            self.next_slot = (self.next_slot + 1) % QUERY_SLOTS;
            return Some(s);
        }
        None
    }

    fn resolve_into_slot(&mut self, enc: &mut wgpu::CommandEncoder, slot_idx: usize) {
        let q_start = (slot_idx as u32) * QUERIES_PER_SLOT;
        let q_end = q_start + QUERIES_PER_SLOT;
        let byte_off = (slot_idx as u64) * RESOLVE_SLOT_STRIDE;
        let slot_bytes = (QUERIES_PER_SLOT as u64) * 8;
        enc.resolve_query_set(&self.query_set, q_start..q_end, &self.resolve_buf, byte_off);
        enc.copy_buffer_to_buffer(
            &self.resolve_buf,
            byte_off,
            &self.slots[slot_idx].readback_buf,
            0,
            slot_bytes,
        );
    }

    fn mark_submitted(&mut self, slot_idx: usize, has_shadow: bool, has_vfx: bool, has_bloom: bool, has_post: bool, has_fxaa: bool) {
        let slot = &mut self.slots[slot_idx];
        slot.has_shadow = has_shadow;
        slot.has_vfx = has_vfx;
        slot.has_bloom = has_bloom;
        slot.has_post = has_post;
        slot.has_fxaa = has_fxaa;
        slot.mapped_ready.store(false, Ordering::Release);
        slot.in_flight = true;
        let flag = slot.mapped_ready.clone();
        slot.readback_buf
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |res| {
                if res.is_ok() {
                    flag.store(true, Ordering::Release);
                }
            });
    }
}

struct AdaptiveScaleController {
    current_scale: f32,
    slow_streak: u32,
    fast_streak: u32,
    last_motion_time: std::time::Instant,
    fast_nav_active: bool,
}

impl Default for AdaptiveScaleController {
    fn default() -> Self {
        Self {
            current_scale: 1.0,
            slow_streak: 0,
            fast_streak: 0,
            last_motion_time: std::time::Instant::now(),
            fast_nav_active: false,
        }
    }
}

impl AdaptiveScaleController {
    fn update(&mut self, camera_moving: bool, animating: bool, last_gpu_or_frame_ms: f32, settings: &GraphicsSettings) -> (f32, bool) {
        let base_scale = settings.render_scale.clamp(0.5, 1.0);
        if camera_moving {
            self.last_motion_time = std::time::Instant::now();
            self.fast_nav_active = settings.fast_nav_shading;
            let orbit_cap = base_scale.min(settings.adaptive_orbit_scale.clamp(0.5, 1.0));
            let budget_ms = 1000.0 / (settings.target_fps.max(24) as f32);

            if last_gpu_or_frame_ms > budget_ms * 1.08 {
                self.slow_streak += 1;
                self.fast_streak = 0;
                if self.slow_streak >= 3 {
                    self.current_scale = (self.current_scale - 0.08).max(0.60);
                    self.slow_streak = 0;
                }
            } else if last_gpu_or_frame_ms < budget_ms * 0.72 {
                self.fast_streak += 1;
                self.slow_streak = 0;
                if self.fast_streak >= 6 {
                    self.current_scale = (self.current_scale + 0.05).min(orbit_cap);
                    self.fast_streak = 0;
                }
            } else {
                self.slow_streak = 0;
                self.fast_streak = 0;
            }
            self.current_scale = self.current_scale.min(orbit_cap);
            return (self.current_scale, self.fast_nav_active);
        }

        // Camera stopped: hold recovery hysteresis for 110ms so quality restores cleanly once orbit ends
        let idle_ms = self.last_motion_time.elapsed().as_millis();
        if idle_ms >= 110 || !animating {
            self.fast_nav_active = false;
            self.current_scale = base_scale;
            self.slow_streak = 0;
            self.fast_streak = 0;
        }
        (self.current_scale, self.fast_nav_active)
    }
}

struct RenderTargetBundle {
    alloc_w: u32,
    alloc_h: u32,
    msaa: u32,
    hdr_tex: wgpu::Texture,
    hdr_view: wgpu::TextureView,
    scene_copy_tex: wgpu::Texture,
    scene_copy_view: wgpu::TextureView,
    _hdr_msaa_tex: Option<wgpu::Texture>,
    hdr_msaa_view: Option<wgpu::TextureView>,
    _depth_tex: wgpu::Texture,
    depth_view: wgpu::TextureView,
    bloom_mips: Vec<(wgpu::Texture, wgpu::TextureView)>,
    bloom_sizes: [(u32, u32); BLOOM_MIPS],
    color_tex: wgpu::Texture,
    color_view: wgpu::TextureView,
    present_tex: wgpu::Texture,
    present_view: wgpu::TextureView,
    bloom_prefilter_bg: wgpu::BindGroup,
    bloom_down_bgs: Vec<wgpu::BindGroup>,
    bloom_up_bgs: Vec<wgpu::BindGroup>,
    post_bg: wgpu::BindGroup,
    fxaa_bg: wgpu::BindGroup,
}

pub struct ScultaRenderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    adapter_name: String,
    backend_name: String,

    frame_bgl: wgpu::BindGroupLayout,
    obj_bgl: wgpu::BindGroupLayout,
    #[allow(dead_code)]
    shadow_frame_bgl: wgpu::BindGroupLayout,
    shadow_obj_bgl: wgpu::BindGroupLayout,
    #[allow(dead_code)]
    line_bgl: wgpu::BindGroupLayout,
    wire_bgl: wgpu::BindGroupLayout,
    bloom_bgl: wgpu::BindGroupLayout,
    post_bgl: wgpu::BindGroupLayout,
    fxaa_bgl: wgpu::BindGroupLayout,

    pbr_pipeline_msaa1: wgpu::RenderPipeline,
    pbr_pipeline_msaa4: wgpu::RenderPipeline,
    pbr_instanced_msaa1: wgpu::RenderPipeline,
    pbr_instanced_msaa4: wgpu::RenderPipeline,
    pbr_sel_overlay_msaa1: wgpu::RenderPipeline,
    pbr_sel_overlay_msaa4: wgpu::RenderPipeline,
    xray_pipeline_msaa1: wgpu::RenderPipeline,
    xray_pipeline_msaa4: wgpu::RenderPipeline,
    shadow_pipeline: wgpu::RenderPipeline,
    shadow_instanced_pipeline: wgpu::RenderPipeline,
    studio_pipes: [wgpu::RenderPipeline; 2],
    grid_pipeline_msaa1: wgpu::RenderPipeline,
    grid_pipeline_msaa4: wgpu::RenderPipeline,
    wire_pipeline_msaa1: wgpu::RenderPipeline,
    wire_pipeline_msaa4: wgpu::RenderPipeline,
    bloom_replace_pipe: wgpu::RenderPipeline,
    bloom_add_pipe: wgpu::RenderPipeline,
    post_pipeline: wgpu::RenderPipeline,
    fxaa_pipeline: wgpu::RenderPipeline,

    vfx_renderer: VfxRenderer,

    frame_buf: wgpu::Buffer,
    shadow_frame_buf: wgpu::Buffer,
    line_buf: wgpu::Buffer,
    bloom_bufs: Vec<wgpu::Buffer>,
    post_buf: wgpu::Buffer,
    fxaa_buf: wgpu::Buffer,
    frame_bg: wgpu::BindGroup,
    shadow_frame_bg: wgpu::BindGroup,
    line_bg: wgpu::BindGroup,

    shadow_tex: wgpu::Texture,
    shadow_view: wgpu::TextureView,
    shadow_sampler: wgpu::Sampler,
    shadow_size: u32,
    shadows_dirty: bool,
    shadow_anim_counter: u32,

    live_targets: RenderTargetBundle,
    capture_targets: Option<RenderTargetBundle>,
    active_w: u32,
    active_h: u32,
    panel_w: u32,
    panel_h: u32,
    target_msaa: u32,
    fxaa_active: bool,
    shrink_timer: Option<std::time::Instant>,

    default_white: GpuTexture,
    default_normal: GpuTexture,
    default_orm: GpuTexture,
    tex_sampler: wgpu::Sampler,
    fxaa_sampler: wgpu::Sampler,

    grid_vb: wgpu::Buffer,
    grid_vert_count: u32,

    gpu_scene: Option<GpuScene>,
    gpu_profiler: Option<GpuProfiler>,
    adaptive: AdaptiveScaleController,
    joints_scratch: Vec<[[f32; 4]; 4]>,
    upload_bytes_frame: u64,
    upload_ops_frame: u32,

    prev_cam_yaw: f32,
    prev_cam_pitch: f32,

    timer: FrameTimer,
    pub diagnostics: RenderDiagnostics,
    pub viewport_dirty: bool,
    last_max_tex_dim: u32,
    last_batch_flag: bool,
    last_instancing_flag: bool,
}

impl ScultaRenderer {
    pub fn new(
        device: wgpu::Device,
        queue: wgpu::Queue,
        adapter_info: &wgpu::AdapterInfo,
        settings: &GraphicsSettings,
    ) -> Result<Self> {
        let pbr_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("pbr.wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/pbr.wgsl").into()),
        });
        let shadow_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("shadow.wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/shadow.wgsl").into()),
        });
        let grid_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("grid.wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/grid.wgsl").into()),
        });
        let wire_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("wire.wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/wire.wgsl").into()),
        });
        let fxaa_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("fxaa.wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/fxaa.wgsl").into()),
        });
        let bloom_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("bloom.wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/bloom.wgsl").into()),
        });
        let post_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("post_hdr.wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/post_hdr.wgsl").into()),
        });

        let frame_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("frame_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                    count: None,
                },
            ],
        });

        let obj_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("obj_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let shadow_frame_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("shadow_frame_bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

        let shadow_obj_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("shadow_obj_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });

        let line_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("line_bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

        let wire_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("wire_bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

        let fxaa_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("fxaa_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let bloom_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("bloom_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let post_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("post_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let vertex_layout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Vertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 0, shader_location: 0 },
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 12, shader_location: 1 },
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 24, shader_location: 2 },
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x2, offset: 40, shader_location: 3 },
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Uint32x4, offset: 48, shader_location: 4 },
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 64, shader_location: 5 },
            ],
        };

        let instance_layout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<InstanceRaw>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &[
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 0, shader_location: 6 },
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 16, shader_location: 7 },
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 32, shader_location: 8 },
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 48, shader_location: 9 },
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 64, shader_location: 10 },
            ],
        };

        let pbr_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("pbr_layout"),
            bind_group_layouts: &[&frame_bgl, &obj_bgl],
            push_constant_ranges: &[],
        });

        let make_pbr_pipe = |samples: u32,
                             blend: wgpu::BlendState,
                             depth_write: bool,
                             depth_compare: wgpu::CompareFunction,
                             depth_bias: wgpu::DepthBiasState,
                             instanced: bool| {
            let vbufs: Vec<wgpu::VertexBufferLayout> = if instanced {
                vec![vertex_layout.clone(), instance_layout.clone()]
            } else {
                vec![vertex_layout.clone()]
            };
            let vs_entry = if instanced { "vs_main_instanced" } else { "vs_main" };
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("pbr_pipe"),
                layout: Some(&pbr_layout),
                vertex: wgpu::VertexState {
                    module: &pbr_shader,
                    entry_point: Some(vs_entry),
                    buffers: &vbufs,
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &pbr_shader,
                    entry_point: Some("fs_main"),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: HDR_FORMAT,
                        blend: Some(blend),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                    compilation_options: Default::default(),
                }),
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    cull_mode: None,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled: depth_write,
                    depth_compare,
                    stencil: Default::default(),
                    bias: depth_bias,
                }),
                multisample: wgpu::MultisampleState {
                    count: samples,
                    mask: !0,
                    alpha_to_coverage_enabled: false,
                },
                multiview: None,
                cache: None,
            })
        };

        let pbr_pipeline_msaa1 = make_pbr_pipe(1, wgpu::BlendState::ALPHA_BLENDING, true, wgpu::CompareFunction::LessEqual, Default::default(), false);
        let pbr_pipeline_msaa4 = make_pbr_pipe(4, wgpu::BlendState::ALPHA_BLENDING, true, wgpu::CompareFunction::LessEqual, Default::default(), false);
        let pbr_instanced_msaa1 = make_pbr_pipe(1, wgpu::BlendState::ALPHA_BLENDING, true, wgpu::CompareFunction::LessEqual, Default::default(), true);
        let pbr_instanced_msaa4 = make_pbr_pipe(4, wgpu::BlendState::ALPHA_BLENDING, true, wgpu::CompareFunction::LessEqual, Default::default(), true);
        let sel_bias = wgpu::DepthBiasState { constant: -2, slope_scale: -1.0, clamp: 0.0 };
        let pbr_sel_overlay_msaa1 = make_pbr_pipe(1, wgpu::BlendState::ALPHA_BLENDING, false, wgpu::CompareFunction::LessEqual, sel_bias, false);
        let pbr_sel_overlay_msaa4 = make_pbr_pipe(4, wgpu::BlendState::ALPHA_BLENDING, false, wgpu::CompareFunction::LessEqual, sel_bias, false);
        let xray_pipeline_msaa1 = make_pbr_pipe(1, wgpu::BlendState::ALPHA_BLENDING, false, wgpu::CompareFunction::LessEqual, Default::default(), false);
        let xray_pipeline_msaa4 = make_pbr_pipe(4, wgpu::BlendState::ALPHA_BLENDING, false, wgpu::CompareFunction::LessEqual, Default::default(), false);

        let shadow_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("shadow_layout"),
            bind_group_layouts: &[&shadow_frame_bgl, &shadow_obj_bgl],
            push_constant_ranges: &[],
        });
        let make_shadow_pipe = |instanced: bool| {
            let vbufs: Vec<wgpu::VertexBufferLayout> = if instanced {
                vec![vertex_layout.clone(), instance_layout.clone()]
            } else {
                vec![vertex_layout.clone()]
            };
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("shadow_pipe"),
                layout: Some(&shadow_layout),
                vertex: wgpu::VertexState {
                    module: &shadow_shader,
                    entry_point: Some(if instanced { "vs_shadow_instanced" } else { "vs_shadow" }),
                    buffers: &vbufs,
                    compilation_options: Default::default(),
                },
                fragment: None,
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    cull_mode: None,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled: true,
                    depth_compare: wgpu::CompareFunction::LessEqual,
                    stencil: Default::default(),
                    bias: wgpu::DepthBiasState { constant: 2, slope_scale: 2.0, clamp: 0.0 },
                }),
                multisample: Default::default(),
                multiview: None,
                cache: None,
            })
        };
        let shadow_pipeline = make_shadow_pipe(false);
        let shadow_instanced_pipeline = make_shadow_pipe(true);

        let line_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("line_layout"),
            bind_group_layouts: &[&line_bgl],
            push_constant_ranges: &[],
        });
        let line_vbl = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<LineVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 0, shader_location: 0 },
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 12, shader_location: 1 },
            ],
        };
        let make_grid_pipe = |samples: u32, studio: bool| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(if studio { "studio_backdrop" } else { "grid_pipe" }),
                layout: Some(&line_layout),
                vertex: wgpu::VertexState {
                    module: &grid_shader,
                    entry_point: Some(if studio { "vs_studio" } else { "vs_line" }),
                    buffers: if studio { &[] } else { std::slice::from_ref(&line_vbl) },
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &grid_shader,
                    entry_point: Some(if studio { "fs_studio" } else { "fs_line" }),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: HDR_FORMAT,
                        blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                    compilation_options: Default::default(),
                }),
                primitive: wgpu::PrimitiveState { topology: if studio { wgpu::PrimitiveTopology::TriangleList } else { wgpu::PrimitiveTopology::LineList }, ..Default::default() },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled: false,
                    depth_compare: wgpu::CompareFunction::LessEqual,
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState { count: samples, mask: !0, alpha_to_coverage_enabled: false },
                multiview: None,
                cache: None,
            })
        };
        let grid_pipeline_msaa1 = make_grid_pipe(1, false);
        let grid_pipeline_msaa4 = make_grid_pipe(4, false);
        let studio_pipes = [make_grid_pipe(1, true), make_grid_pipe(4, true)];

        let wire_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("wire_layout"),
            bind_group_layouts: &[&wire_bgl],
            push_constant_ranges: &[],
        });
        let make_wire_pipe = |samples: u32| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("wire_pipe"),
                layout: Some(&wire_layout),
                vertex: wgpu::VertexState {
                    module: &wire_shader,
                    entry_point: Some("vs_wire"),
                    buffers: std::slice::from_ref(&vertex_layout),
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &wire_shader,
                    entry_point: Some("fs_wire"),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: HDR_FORMAT,
                        blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                    compilation_options: Default::default(),
                }),
                primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::LineList, ..Default::default() },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled: false,
                    depth_compare: wgpu::CompareFunction::LessEqual,
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState { count: samples, mask: !0, alpha_to_coverage_enabled: false },
                multiview: None,
                cache: None,
            })
        };
        let wire_pipeline_msaa1 = make_wire_pipe(1);
        let wire_pipeline_msaa4 = make_wire_pipe(4);

        let fxaa_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("fxaa_layout"),
            bind_group_layouts: &[&fxaa_bgl],
            push_constant_ranges: &[],
        });
        let fxaa_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("fxaa_pipe"),
            layout: Some(&fxaa_layout),
            vertex: wgpu::VertexState {
                module: &fxaa_shader,
                entry_point: Some("vs_fxaa"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &fxaa_shader,
                entry_point: Some("fs_fxaa"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba8UnormSrgb,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleList, ..Default::default() },
            depth_stencil: None,
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });

        let bloom_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("bloom_layout"),
            bind_group_layouts: &[&bloom_bgl],
            push_constant_ranges: &[],
        });
        let make_bloom_pipe = |blend: Option<wgpu::BlendState>, lbl: &str| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(lbl),
                layout: Some(&bloom_layout),
                vertex: wgpu::VertexState {
                    module: &bloom_shader,
                    entry_point: Some("vs_bloom"),
                    buffers: &[],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &bloom_shader,
                    entry_point: Some("fs_bloom"),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: HDR_FORMAT,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                    compilation_options: Default::default(),
                }),
                primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleList, ..Default::default() },
                depth_stencil: None,
                multisample: Default::default(),
                multiview: None,
                cache: None,
            })
        };
        let bloom_replace_pipe = make_bloom_pipe(None, "bloom_replace_pipe");
        let bloom_add_pipe = make_bloom_pipe(
            Some(wgpu::BlendState {
                color: wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::One,
                    dst_factor: wgpu::BlendFactor::One,
                    operation: wgpu::BlendOperation::Add,
                },
                alpha: wgpu::BlendComponent::OVER,
            }),
            "bloom_add_pipe",
        );

        let post_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("post_layout"),
            bind_group_layouts: &[&post_bgl],
            push_constant_ranges: &[],
        });
        let post_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("post_hdr_pipe"),
            layout: Some(&post_layout),
            vertex: wgpu::VertexState {
                module: &post_shader,
                entry_point: Some("vs_post"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &post_shader,
                entry_point: Some("fs_post"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba8UnormSrgb,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleList, ..Default::default() },
            depth_stencil: None,
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });

        let vfx_renderer = VfxRenderer::new(&device, &queue, HDR_FORMAT);

        let frame_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("frame_buf"),
            size: std::mem::size_of::<FrameUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let shadow_frame_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("shadow_frame_buf"),
            size: std::mem::size_of::<ShadowFrame>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let line_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("line_buf"),
            size: std::mem::size_of::<LineFrame>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bloom_bufs: Vec<wgpu::Buffer> = (0..7)
            .map(|i| {
                device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some(&format!("bloom_u_{i}")),
                    size: std::mem::size_of::<BloomUniforms>() as u64,
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                })
            })
            .collect();
        let post_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("post_buf"),
            size: std::mem::size_of::<PostUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let fxaa_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("fxaa_buf"),
            size: std::mem::size_of::<FxaaUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let shadow_size = settings.shadow_map_size.max(64);
        let (shadow_tex, shadow_view) = create_shadow_target(&device, shadow_size);
        let shadow_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("shadow_sampler"),
            compare: Some(wgpu::CompareFunction::LessEqual),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let frame_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("frame_bg"),
            layout: &frame_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: frame_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&shadow_view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&shadow_sampler) },
            ],
        });
        let shadow_frame_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("shadow_frame_bg"),
            layout: &shadow_frame_bgl,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: shadow_frame_buf.as_entire_binding() }],
        });
        let line_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("line_bg"),
            layout: &line_bgl,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: line_buf.as_entire_binding() }],
        });

        let tex_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("pbr_sampler"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Linear,
            anisotropy_clamp: 4,
            ..Default::default()
        });
        let fxaa_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("fxaa_sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let target_msaa = if settings.msaa_samples >= 4 { 4 } else { 1 };
        let alloc_w = 1280u32;
        let alloc_h = 768u32;
        let live_targets = create_render_bundle(
            &device,
            alloc_w,
            alloc_h,
            target_msaa,
            &bloom_bgl,
            &post_bgl,
            &fxaa_bgl,
            &bloom_bufs,
            &post_buf,
            &fxaa_buf,
            &fxaa_sampler,
        );

        let default_white = upload_rgba_tex(&device, &queue, "default_white", 1, 1, &[255, 255, 255, 255], true);
        let default_normal = upload_rgba_tex(&device, &queue, "default_normal", 1, 1, &[128, 128, 255, 255], false);
        let default_orm = upload_rgba_tex(&device, &queue, "default_orm", 1, 1, &[255, 255, 255, 255], false);

        let (grid_vb, grid_vert_count) = build_grid_buffer(&device);

        let gpu_profiler = if device.features().contains(wgpu::Features::TIMESTAMP_QUERY) {
            Some(GpuProfiler::new(&device, &queue))
        } else {
            None
        };
        let ts_supported = gpu_profiler.is_some();

        let backend_name = format!("{:?}", adapter_info.backend);
        let adapter_name = adapter_info.name.clone();

        Ok(Self {
            device,
            queue,
            adapter_name: adapter_name.clone(),
            backend_name: backend_name.clone(),
            frame_bgl,
            obj_bgl,
            shadow_frame_bgl,
            shadow_obj_bgl,
            line_bgl,
            wire_bgl,
            bloom_bgl,
            post_bgl,
            fxaa_bgl,
            pbr_pipeline_msaa1,
            pbr_pipeline_msaa4,
            pbr_instanced_msaa1,
            pbr_instanced_msaa4,
            pbr_sel_overlay_msaa1,
            pbr_sel_overlay_msaa4,
            xray_pipeline_msaa1,
            xray_pipeline_msaa4,
            shadow_pipeline,
            shadow_instanced_pipeline,
            studio_pipes,
            grid_pipeline_msaa1,
            grid_pipeline_msaa4,
            wire_pipeline_msaa1,
            wire_pipeline_msaa4,
            bloom_replace_pipe,
            bloom_add_pipe,
            post_pipeline,
            fxaa_pipeline,
            vfx_renderer,
            frame_buf,
            shadow_frame_buf,
            line_buf,
            bloom_bufs,
            post_buf,
            fxaa_buf,
            frame_bg,
            shadow_frame_bg,
            line_bg,
            shadow_tex,
            shadow_view,
            shadow_sampler,
            shadow_size,
            shadows_dirty: true,
            shadow_anim_counter: 0,
            live_targets,
            capture_targets: None,
            active_w: 1280,
            active_h: 720,
            panel_w: 1280,
            panel_h: 720,
            target_msaa,
            fxaa_active: settings.fxaa_enabled && target_msaa == 1,
            shrink_timer: None,
            default_white,
            default_normal,
            default_orm,
            tex_sampler,
            fxaa_sampler,
            grid_vb,
            grid_vert_count,
            gpu_scene: None,
            gpu_profiler,
            adaptive: AdaptiveScaleController::default(),
            joints_scratch: Vec::with_capacity(128),
            upload_bytes_frame: 0,
            upload_ops_frame: 0,

            prev_cam_yaw: 0.0,
            prev_cam_pitch: 0.0,
            timer: FrameTimer::default(),
            diagnostics: RenderDiagnostics {
                adapter_name,
                backend: backend_name,
                profile_name: settings.preset.label().to_string(),
                gpu_timestamps_supported: ts_supported,
                viewport_width: 1280,
                viewport_height: 720,
                active_render_width: 1280,
                active_render_height: 720,
                alloc_render_width: alloc_w,
                alloc_render_height: alloc_h,
                effective_render_scale: 1.0,
                ..Default::default()
            },
            viewport_dirty: true,
            last_max_tex_dim: settings.max_texture_dim,
            last_batch_flag: settings.batch_static_meshes,
            last_instancing_flag: settings.use_instancing,
        })
    }

    /// Texture view bound into egui viewport (points to `present_view` when FXAA is active, else `color_view`).
    pub fn color_view(&self) -> &wgpu::TextureView {
        if self.fxaa_active {
            &self.live_targets.present_view
        } else {
            &self.live_targets.color_view
        }
    }

    pub fn viewport_size(&self) -> (u32, u32) {
        (self.active_w, self.active_h)
    }

    pub fn active_uv_max(&self) -> [f32; 2] {
        [
            (self.active_w as f32 / self.live_targets.alloc_w.max(1) as f32).clamp(0.01, 1.0),
            (self.active_h as f32 / self.live_targets.alloc_h.max(1) as f32).clamp(0.01, 1.0),
        ]
    }

    pub fn gpu_timestamps_supported(&self) -> bool {
        self.gpu_profiler.is_some()
    }

    /// Prepare live viewport render targets with zero reallocation during adaptive scaling!
    /// Returns true ONLY when the backing texture (`color_view()`) changed and must be re-registered in egui.
    pub fn resize_targets_if_needed(&mut self, panel_w: u32, panel_h: u32, settings: &GraphicsSettings, camera_moving: bool, animating: bool) -> bool {
        let pw = panel_w.clamp(64, 4096);
        let ph = panel_h.clamp(64, 4096);
        let panel_changed = (self.panel_w, self.panel_h) != (pw, ph);
        let old_extent = (self.active_w, self.active_h);
        let old_fast_nav = self.adaptive.fast_nav_active;
        self.panel_w = pw;
        self.panel_h = ph;

        let msaa = if settings.msaa_samples >= 4 { 4 } else { 1 };
        let use_fxaa = settings.fxaa_enabled && msaa == 1;
        let fxaa_toggled = self.fxaa_active != use_fxaa;
        self.fxaa_active = use_fxaa;

        let (eff_scale, fast_nav) = self.adaptive.update(
            camera_moving,
            animating,
            // VSync and idle time are not GPU work. Lower resolution only
            // after sustained pressure, using frame time on untimed adapters.
            if self.diagnostics.gpu_total_ms > 0.0 {
                self.diagnostics.gpu_total_ms
            } else {
                self.diagnostics.frame_ms
            },
            settings,
        );
        self.active_w = ((pw as f32 * eff_scale).round() as u32).clamp(64, 4096);
        self.active_h = ((ph as f32 * eff_scale).round() as u32).clamp(64, 4096);

        // egui samples active_uv_max() immediately after render_scene(). When
        // the backing allocation is reused, changing the sampled rectangle
        // still requires a fresh frame, even after the camera stops moving.
        // Re-register the egui texture only if the output view actually changes.
        if panel_changed || old_extent != (self.active_w, self.active_h)
            || old_fast_nav != fast_nav || fxaa_toggled
        {
            self.viewport_dirty = true;
        }
        let mut target_recreated = fxaa_toggled;
        let alloc_w = self.live_targets.alloc_w;
        let alloc_h = self.live_targets.alloc_h;
        let need_grow = self.active_w > alloc_w || self.active_h > alloc_h || pw > alloc_w || ph > alloc_h;
        let significant_shrink = (alloc_w.saturating_sub(pw) > 320 || alloc_h.saturating_sub(ph) > 320) && self.active_w <= pw && self.active_h <= ph;

        let mut should_realloc = need_grow || self.target_msaa != msaa;
        if !should_realloc && significant_shrink {
            let now = std::time::Instant::now();
            match self.shrink_timer {
                None => self.shrink_timer = Some(now),
                Some(t0) if now.duration_since(t0).as_millis() > 350 => {
                    should_realloc = true;
                    self.shrink_timer = None;
                }
                _ => {}
            }
        } else {
            self.shrink_timer = None;
        }

        if should_realloc {
            let new_aw = align_to(pw.max(self.active_w), 64).min(4096);
            let new_ah = align_to(ph.max(self.active_h), 64).min(4096);
            self.live_targets = create_render_bundle(
                &self.device,
                new_aw,
                new_ah,
                msaa,
                &self.bloom_bgl,
                &self.post_bgl,
                &self.fxaa_bgl,
                &self.bloom_bufs,
                &self.post_buf,
                &self.fxaa_buf,
                &self.fxaa_sampler,
            );
            self.target_msaa = msaa;
            self.viewport_dirty = true;
            target_recreated = true;
        }

        let req_shadow = settings.shadow_map_size.max(64);
        if self.shadow_size != req_shadow {
            let (st, sv) = create_shadow_target(&self.device, req_shadow);
            self.shadow_tex = st;
            self.shadow_view = sv;
            self.shadow_size = req_shadow;
            self.frame_bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("frame_bg"),
                layout: &self.frame_bgl,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: self.frame_buf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&self.shadow_view) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.shadow_sampler) },
                ],
            });
            self.shadows_dirty = true;
            self.viewport_dirty = true;
        }

        target_recreated
    }

    pub fn invalidate(&mut self, dirty_shadows: bool) {
        self.viewport_dirty = true;
        if dirty_shadows {
            self.shadows_dirty = true;
        }
    }

    pub fn wait_gpu_idle(&self) {
        self.device.poll(wgpu::Maintain::Wait);
    }

    pub fn reset_frame_timer(&mut self) {
        self.timer.reset_clock();
    }

    pub fn clear_frame_history(&mut self) {
        self.timer.clear();
    }

    pub fn frame_history(&self) -> Vec<f32> {
        self.timer.history_slice().collect()
    }

    pub fn upload_scene(&mut self, scene: &Scene, settings: &GraphicsSettings) {
        self.gpu_scene = None;
        let mut total_vram = 0usize;

        let gpu_textures: Vec<GpuTexture> = scene
            .textures
            .iter()
            .map(|t| {
                let (w, h, rgba) = resize_rgba_if_needed(t, settings.max_texture_dim);
                let gt = upload_rgba_tex(&self.device, &self.queue, &t.name, w, h, &rgba, t.srgb);
                total_vram += gt.bytes_vram;
                gt
            })
            .collect();

        let mut gpu_meshes = Vec::with_capacity(scene.meshes.len());
        let mut unbatched_prims = 0usize;
        for mesh in &scene.meshes {
            unbatched_prims += 1;
            let gm = upload_mesh(&self.device, mesh);
            total_vram += gm.bytes_vram;
            gpu_meshes.push(gm);
        }

        let mut animated_nodes: HashSet<usize> = HashSet::new();
        for clip in &scene.animations {
            for ch in &clip.channels {
                animated_nodes.insert(ch.target_node);
            }
        }

        // 1) Identify static nodes for Material-Bucket Batching
        let mut batches = Vec::new();
        let mut batch_draws = Vec::new();
        let mut static_batched_nodes = HashSet::new();

        if settings.batch_static_meshes {
            let mut buckets: HashMap<usize, Vec<(usize, usize)>> = HashMap::new();
            for (n_idx, node) in scene.nodes.iter().enumerate() {
                if !node.visible || node.primitives.is_empty() {
                    continue;
                }
                let is_static = node.skin_idx.is_none()
                    && !animated_nodes.contains(&n_idx)
                    && node
                        .primitives
                        .iter()
                        .all(|&pi| scene.meshes[pi].morph_targets.is_empty());
                if is_static {
                    static_batched_nodes.insert(n_idx);
                    for &p_idx in &node.primitives {
                        let mat_idx = scene.meshes[p_idx].material_idx.unwrap_or(0);
                        buckets.entry(mat_idx).or_default().push((n_idx, p_idx));
                    }
                }
            }

            for (mat_idx, items) in buckets {
                let mut merged_verts: Vec<Vertex> = Vec::new();
                let mut merged_indices: Vec<u32> = Vec::new();
                let mut merged_edges: Vec<u32> = Vec::new();
                let mut aabb = Aabb::empty();

                for (n_idx, p_idx) in items {
                    let wm = scene.nodes[n_idx].world_matrix;
                    let nm = Mat3::from_mat4(wm).inverse().transpose();
                    let mesh = &scene.meshes[p_idx];
                    let v_off = merged_verts.len() as u32;
                    for &v in &mesh.vertices {
                        let wp = wm.transform_point3(Vec3::from_array(v.pos));
                        let wn = (nm * Vec3::from_array(v.normal)).normalize_or(Vec3::Y);
                        let wt = (nm * Vec3::from_slice(&v.tangent[0..3])).normalize_or(Vec3::X);
                        aabb.expand_point(wp);
                        merged_verts.push(Vertex {
                            pos: wp.to_array(),
                            normal: wn.to_array(),
                            tangent: [wt.x, wt.y, wt.z, v.tangent[3]],
                            uv: v.uv,
                            joints: [0; 4],
                            weights: [0.0; 4],
                        });
                    }
                    for &idx in &mesh.indices {
                        merged_indices.push(idx + v_off);
                    }
                    for &ei in &mesh.edge_indices {
                        merged_edges.push(ei + v_off);
                    }
                }

                if merged_verts.is_empty() || merged_indices.is_empty() {
                    continue;
                }

                let mut batch_mesh = MeshData {
                    name: format!("Batch_Mat_{mat_idx}"),
                    vertices: merged_verts,
                    indices: merged_indices,
                    edge_indices: merged_edges,
                    lod_indices: Vec::new(),
                    material_idx: Some(mat_idx),
                    morph_targets: Vec::new(),
                    morph_weights: Vec::new(),
                    aabb,
                    smooth_shaded: true,
                    dirty: false,
                    geometry_version: 1,
                    geometry_hash: 0,
                };
                if batch_mesh.tri_count() > 6_000 {
                    sculta_core::loader::finalize_mesh_geometry(&mut batch_mesh);
                }

                let batch_idx = batches.len();
                let gm = upload_mesh(&self.device, &batch_mesh);
                total_vram += gm.bytes_vram;
                batches.push(gm);

                let draw = self.create_draw_item(
                    usize::MAX,
                    batch_idx,
                    mat_idx,
                    true,
                    None,
                    Mat4::IDENTITY,
                    aabb,
                    &gpu_textures,
                    scene,
                );
                total_vram += draw.bytes_vram;
                batch_draws.push(draw);
            }
        }

        // 2) Hardware Instancing for unbatched/animated/duplicate meshes sharing (mesh_idx, material_idx)
        let mut instanced_groups = Vec::new();
        let mut instanced_nodes = HashSet::new();
        if settings.use_instancing {
            let mut groups: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
            for (n_idx, node) in scene.nodes.iter().enumerate() {
                if !node.visible
                    || static_batched_nodes.contains(&n_idx)
                    || node.skin_idx.is_some()
                    || node.primitives.len() != 1
                {
                    continue;
                }
                let p_idx = node.primitives[0];
                if !scene.meshes[p_idx].morph_targets.is_empty() {
                    continue;
                }
                let m_idx = scene.meshes[p_idx].material_idx.unwrap_or(0);
                groups.entry((p_idx, m_idx)).or_default().push(n_idx);
            }
            for ((p_idx, m_idx), nodes_vec) in groups {
                if nodes_vec.len() >= 2 {
                    for &ni in &nodes_vec {
                        instanced_nodes.insert(ni);
                    }
                    let mut raw = Vec::with_capacity(nodes_vec.len());
                    let mut aabb = Aabb::empty();
                    for &ni in &nodes_vec {
                        let n = &scene.nodes[ni];
                        aabb.merge(&n.aabb_world);
                        raw.push(InstanceRaw {
                            model: n.world_matrix.to_cols_array_2d(),
                            meta: [0.0, 0.0, 0.0, 0.0],
                        });
                    }
                    let ibuf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("instanced_buf"),
                        contents: bytemuck::cast_slice(&raw),
                        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    });
                    let dummy = self.create_draw_item(
                        usize::MAX,
                        p_idx,
                        m_idx,
                        false,
                        None,
                        Mat4::IDENTITY,
                        aabb,
                        &gpu_textures,
                        scene,
                    );
                    let bv = raw.len() * std::mem::size_of::<InstanceRaw>() + dummy.bytes_vram;
                    total_vram += bv;
                    instanced_groups.push(InstancedGroup {
                        mesh_idx: p_idx,
                        material_idx: m_idx,
                        node_indices: nodes_vec,
                        instance_buf: ibuf,
                        instance_scratch: raw,
                        shared_obj_buf: dummy.obj_uniform_buf,
                        shared_shadow_buf: dummy.shadow_obj_buf,
                        shared_joints_buf: dummy.joints_buf,
                        pbr_bg: dummy.pbr_bg,
                        shadow_bg: dummy.shadow_bg,
                        aabb_world: aabb,
                        bytes_vram: bv,
                    });
                }
            }
        }

        // 3) Individual node draws (for dynamic/selected-overlay/demoted nodes)
        let mut node_draws = Vec::new();
        let mut node_draw_map = HashMap::new();
        for (n_idx, node) in scene.nodes.iter().enumerate() {
            for (slot_i, &p_idx) in node.primitives.iter().enumerate() {
                let mesh = &scene.meshes[p_idx];
                let mat_idx = mesh.material_idx.unwrap_or(0);
                let draw = self.create_draw_item(
                    n_idx,
                    p_idx,
                    mat_idx,
                    false,
                    node.skin_idx,
                    node.world_matrix,
                    node.aabb_world,
                    &gpu_textures,
                    scene,
                );
                total_vram += draw.bytes_vram;
                let draw_idx = node_draws.len();
                node_draws.push(draw);
                if slot_i == 0 {
                    node_draw_map.insert(n_idx, draw_idx);
                }
            }
        }

        self.gpu_scene = Some(GpuScene {
            meshes: gpu_meshes,
            batches,
            batch_draws,
            node_draws,
            node_draw_map,
            static_batched_nodes,
            demoted_static_nodes: HashSet::new(),
            instanced_groups,
            instanced_nodes,
            _textures: gpu_textures,
            vram_bytes: total_vram,
            unbatched_primitives: unbatched_prims,
            last_topology_version: scene.topology_version,
            last_transform_version: u64::MAX,
            last_material_version: u64::MAX,
            last_selected_node: None,
        });
        self.last_max_tex_dim = settings.max_texture_dim;
        self.last_batch_flag = settings.batch_static_meshes;
        self.last_instancing_flag = settings.use_instancing;
        self.shadows_dirty = true;
        self.viewport_dirty = true;
    }

    #[allow(clippy::too_many_arguments)]
    fn create_draw_item(
        &self,
        node_idx: usize,
        mesh_idx: usize,
        material_idx: usize,
        is_batched: bool,
        skin_idx: Option<usize>,
        model: Mat4,
        aabb_world: Aabb,
        gpu_textures: &[GpuTexture],
        scene: &Scene,
    ) -> GpuDrawItem {
        let obj_uniform_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("obj_uniform"),
            size: std::mem::size_of::<ObjectUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let shadow_obj_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("shadow_obj"),
            size: std::mem::size_of::<ShadowObj>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let wire_uniform_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("wire_uniform"),
            size: std::mem::size_of::<WireUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let joint_count = skin_idx
            .and_then(|si| scene.skins.get(si))
            .map(|s| s.joints.len().max(1))
            .unwrap_or(1);
        let init_joints = vec![Mat4::IDENTITY.to_cols_array_2d(); joint_count];
        let joints_buf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("joints_buf"),
            contents: bytemuck::cast_slice(&init_joints),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        });

        let default_mat = MaterialData::default();
        let mat = scene.materials.get(material_idx).unwrap_or(&default_mat);
        let albedo_view = mat
            .albedo_tex
            .and_then(|i| gpu_textures.get(i))
            .map(|t| &t.view)
            .unwrap_or(&self.default_white.view);
        let normal_view = mat
            .normal_tex
            .and_then(|i| gpu_textures.get(i))
            .map(|t| &t.view)
            .unwrap_or(&self.default_normal.view);
        let orm_view = mat
            .orm_tex
            .and_then(|i| gpu_textures.get(i))
            .map(|t| &t.view)
            .unwrap_or(&self.default_orm.view);

        let pbr_bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("pbr_obj_bg"),
            layout: &self.obj_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: obj_uniform_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: joints_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(albedo_view) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(normal_view) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(orm_view) },
                wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::Sampler(&self.tex_sampler) },
            ],
        });
        let shadow_bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("shadow_obj_bg"),
            layout: &self.shadow_obj_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: shadow_obj_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: joints_buf.as_entire_binding() },
            ],
        });
        let wire_bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("wire_obj_bg"),
            layout: &self.wire_bgl,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: wire_uniform_buf.as_entire_binding() }],
        });

        let bytes_vram = 256 + joint_count * 64;
        GpuDrawItem {
            node_idx,
            mesh_idx,
            material_idx,
            is_batched,
            skin_idx,
            model,
            aabb_world,
            obj_uniform_buf,
            shadow_obj_buf,
            joints_buf,
            wire_uniform_buf,
            pbr_bg,
            shadow_bg,
            wire_bg,
            bytes_vram,
        }
    }

    pub fn notify_static_node_modified(&mut self, node_idx: usize) {
        if let Some(gs) = &mut self.gpu_scene {
            if gs.static_batched_nodes.contains(&node_idx) {
                // Keep batch for all other nodes or force clean re-bucket only when visibility/transform actually broke batch
                gs.demoted_static_nodes.insert(node_idx);
            }
        }
        self.invalidate(true);
    }

    pub fn render_scene(
        &mut self,
        scene: &mut Scene,
        camera: &CameraState,
        settings: &GraphicsSettings,
        params: &RenderParams,
        vfx: Option<&mut VfxSystem>,
        force_render: bool,
    ) {
        self.render_into_bundle(scene, camera, settings, params, vfx, force_render, None);
    }

    #[allow(clippy::too_many_arguments)]
    fn render_into_bundle(
        &mut self,
        scene: &mut Scene,
        camera: &CameraState,
        settings: &GraphicsSettings,
        params: &RenderParams,
        mut vfx: Option<&mut VfxSystem>,
        force_render: bool,
        capture_dims: Option<(u32, u32)>,
    ) {
        self.upload_bytes_frame = 0;
        self.upload_ops_frame = 0;

        if let Some(prof) = &mut self.gpu_profiler {
            prof.harvest(&self.device);
        }

        // Only re-upload scene when TOPOLOGY or texture/batch settings changed (never on mere transform/selection edits!)
        let needs_upload = match &self.gpu_scene {
            None => true,
            Some(gs) => {
                gs.last_topology_version != scene.topology_version
                    || self.last_max_tex_dim != settings.max_texture_dim
                    || self.last_batch_flag != settings.batch_static_meshes
                    || self.last_instancing_flag != settings.use_instancing
            }
        };
        if needs_upload {
            self.upload_scene(scene, settings);
        }

        if settings.render_on_demand && !self.viewport_dirty && !force_render {
            let (avg_ms, avg_fps, p50, p95, p99, low1) = self.timer.stats();
            let (ws_mb, priv_mb) = query_process_memory_mb();
            let vram_mb = self.gpu_scene.as_ref().map_or(0.0, |g| (g.vram_bytes as f32) / (1024.0 * 1024.0));
            self.diagnostics.idle_skipped = true;
            self.diagnostics.frame_ms = avg_ms;
            self.diagnostics.fps = avg_fps;
            self.diagnostics.p50_ms = p50;
            self.diagnostics.p95_ms = p95;
            self.diagnostics.p99_ms = p99;
            self.diagnostics.fps_1pct_low = low1;
            self.diagnostics.ram_mb = ws_mb;
            self.diagnostics.private_ram_mb = priv_mb;
            self.diagnostics.shared_mem_mb = (ws_mb - priv_mb).max(0.0) + vram_mb;
            self.diagnostics.cpu_submit_ms = 0.0;
            self.diagnostics.cpu_to_gpu_bytes_frame = 0;
            self.diagnostics.cpu_to_gpu_uploads_frame = 0;
            self.timer.reset_clock();
            return;
        }

        let cpu_t0 = std::time::Instant::now();
        let frame_dt_ms = self.timer.tick_active();
        let (avg_ms, avg_fps, p50, p95, p99, low1) = self.timer.stats();

        let (target_w, target_h, target_alloc_w, target_alloc_h, target_msaa_cur, use_fxaa_cur) =
            if let Some((cw, ch)) = capture_dims {
                let b = self.capture_targets.as_ref().expect("capture bundle initialized");
                (cw, ch, b.alloc_w, b.alloc_h, b.msaa, settings.fxaa_enabled && b.msaa == 1)
            } else {
                (self.active_w, self.active_h, self.live_targets.alloc_w, self.live_targets.alloc_h, self.target_msaa, self.fxaa_active)
            };

        // Update viewport aspect for capture or live
        let _ = (target_w, target_h, target_alloc_w, target_alloc_h, target_msaa_cur, use_fxaa_cur);
        let Some(mut gs) = self.gpu_scene.take() else {
            return;
        };

        // Incremental geometry & morph weight updates (skip if weights unchanged!)
        for (m_idx, mesh) in scene.meshes.iter_mut().enumerate() {
            let needs_geom = mesh.dirty
                || gs
                    .meshes
                    .get(m_idx)
                    .map_or(false, |gm| gm.last_geometry_version != mesh.geometry_version);
            if needs_geom {
                if let Some(gm) = gs.meshes.get_mut(m_idx) {
                    let old_vram = gm.bytes_vram;
                    *gm = upload_mesh(&self.device, mesh);
                    gs.vram_bytes = gs.vram_bytes.saturating_sub(old_vram) + gm.bytes_vram;
                    self.upload_bytes_frame += gm.bytes_vram as u64;
                    self.upload_ops_frame += 1;
                }
                mesh.dirty = false;
                self.shadows_dirty = true;
            } else if !mesh.morph_targets.is_empty() {
                if let Some(gm) = gs.meshes.get_mut(m_idx) {
                    if gm.is_dynamic_morph && morph_weights_changed(&gm.last_morph_weights, &mesh.morph_weights) {
                        eval_morphed_vertices_into(mesh, &mut gm.morph_scratch);
                        let bytes = bytemuck::cast_slice(&gm.morph_scratch);
                        self.upload_bytes_frame += bytes.len() as u64;
                        self.upload_ops_frame += 1;
                        self.queue.write_buffer(&gm.vb, 0, bytes);
                        gm.last_morph_weights.clear();
                        gm.last_morph_weights.extend_from_slice(&mesh.morph_weights);
                    }
                }
            }
        }

        let az = params.key_azimuth_deg.to_radians();
        let el = params.key_elevation_deg.to_radians();
        let key_dir = Vec3::new(el.cos() * az.sin(), el.sin(), el.cos() * az.cos()).normalize();
        let fill_dir = Vec3::new(-key_dir.x, 0.35, -key_dir.z).normalize();

        let scene_center = if scene.world_aabb.is_valid() { scene.world_aabb.center() } else { Vec3::ZERO };
        let scene_radius = if scene.world_aabb.is_valid() { scene.world_aabb.radius().max(1.0) } else { 4.0 };
        let shadow_r = scene_radius * 1.45;
        let light_pos = scene_center + key_dir * (scene_radius * 3.0);
        let light_view = Mat4::look_at_rh(light_pos, scene_center, Vec3::Y);
        let light_proj = Mat4::orthographic_rh(-shadow_r, shadow_r, -shadow_r, shadow_r, 0.1, scene_radius * 8.0);
        let shadow_vp = light_proj * light_view;

        let aspect = (target_w as f32) / (target_h as f32).max(1.0);
        let view_proj = camera.view_proj(aspect);
        let frustum = camera.frustum_planes(aspect);
        let eye = camera.eye();

        let shadow_enabled = settings.shadow_map_size > 0
            && settings.shadow_pcf_quality > 0
            && params.shading == ShadingMode::Rendered;
        let run_shadow_pass = if shadow_enabled && self.shadows_dirty {
            if params.animating && settings.shadow_anim_interval > 1 {
                self.shadow_anim_counter = self.shadow_anim_counter.wrapping_add(1);
                self.shadow_anim_counter % settings.shadow_anim_interval == 0
            } else {
                true
            }
        } else {
            false
        };

        let bg = if params.transparent_bg {
            [0.0, 0.0, 0.0, 0.0]
        } else {
            [params.bg_color[0], params.bg_color[1], params.bg_color[2], 1.0]
        };

        let fast_nav = capture_dims.is_none() && self.adaptive.fast_nav_active;
        let effective_pcf = if !shadow_enabled {
            0
        } else if fast_nav {
            1
        } else {
            settings.shadow_pcf_quality
        };
        let packed_fx = (effective_pcf as u32 & 15)
            | (u32::from(fast_nav) << 4)
            | (u32::from(settings.bloom_enabled) << 5);

        // Mip selection should follow the displayed footprint, even if a
        // temporary reduction in raster size increases screen-space derivatives.
        let mip_bias = if capture_dims.is_none() {
            (self.adaptive.current_scale / settings.render_scale.clamp(0.5, 1.0)).min(1.0).log2()
        } else {
            0.0
        };
        let frame_u = FrameUniforms {
            view_proj: view_proj.to_cols_array_2d(),
            shadow_vp: shadow_vp.to_cols_array_2d(),
            camera_pos: [eye.x, eye.y, eye.z, mip_bias],
            key_dir_int: [key_dir.x, key_dir.y, key_dir.z, params.key_intensity],
            key_color: [1.0, 0.96, 0.90, 1.0],
            fill_dir_int: [fill_dir.x, fill_dir.y, fill_dir.z, params.key_intensity * 0.32],
            fill_color: [0.72, 0.84, 1.0, 1.0],
            bg_color: bg,
            flags: [
                (params.shading as i32) as f32,
                (params.tex_channel as i32) as f32,
                params.exposure,
                if shadow_enabled { 0.72 } else { 0.0 },
            ],
            fx: [
                settings.ao_strength,
                packed_fx as f32,
                1.0 / (self.shadow_size as f32),
                params.studio_hdri_intensity,
            ],
        };
        let mut track = |buf: &wgpu::Buffer, data: &[u8]| {
            self.upload_bytes_frame += data.len() as u64;
            self.upload_ops_frame += 1;
            self.queue.write_buffer(buf, 0, data);
        };
        track(&self.frame_buf, bytemuck::bytes_of(&frame_u));
        if run_shadow_pass {
            let sf = ShadowFrame { shadow_vp: shadow_vp.to_cols_array_2d() };
            track(&self.shadow_frame_buf, bytemuck::bytes_of(&sf));
        }
        // The studio floor is a viewport aid. Keep exports, transparent targets and
        // isolated particle previews independent from the editor background.
        let studio = params.studio_backdrop && capture_dims.is_none() && !params.transparent_bg
            && !vfx.as_ref().is_some_and(|v| v.isolated_preview);
        if params.show_grid || params.show_axes || studio {
            let mut contact = [0., 0., 0., 0.];
            let bounds = &scene.world_aabb;
            if studio && bounds.is_valid() && eye.y > bounds.min.y && params.shading != ShadingMode::Wireframe {
                let base = Vec3::new(scene_center.x, bounds.min.y, scene_center.z);
                let clip = view_proj * base.extend(1.);
                if clip.w > 0.001 && clip.z > 0. {
                    let size = bounds.max - bounds.min;
                    let radius = size.x.max(size.z) * 0.56 * camera.proj_matrix(aspect).x_axis.x.abs() / clip.w;
                    let tilt = (eye-base).normalize_or_zero().y.clamp(0.085, 1.);
                    contact = [clip.x/clip.w, clip.y/clip.w, radius, radius * aspect * tilt];
                }
            }
            let lf = LineFrame { contact, view_proj: view_proj.to_cols_array_2d() };
            track(&self.line_buf, bytemuck::bytes_of(&lf));
        }

        // If any static batched node became hidden, mark it demoted only (all remaining batches stay alive!)
        for &n_idx in &gs.static_batched_nodes {
            if scene.nodes.get(n_idx).map_or(false, |n| !n.visible) {
                gs.demoted_static_nodes.insert(n_idx);
            }
        }
        // Only fall back from batching if an entire batch bucket was demoted; normal selection preserves ALL batches!
        let use_batches = settings.batch_static_meshes && gs.demoted_static_nodes.is_empty();

        let transforms_changed = gs.last_transform_version != scene.transform_version;
        let materials_changed = gs.last_material_version != scene.material_version;
        let selection_changed = gs.last_selected_node != params.selected_node;
        let wire_active = params.shading == ShadingMode::Wireframe || params.show_wire_overlay;

        let default_mat = MaterialData::default();
        let queue = &self.queue;
        let joints_scratch = &mut self.joints_scratch;
        let mut up_bytes = 0u64;
        let mut up_ops = 0u32;

        // Helper closure: upload ONLY dirty uniforms
        let update_item = |item: &mut GpuDrawItem,
                           force_obj: bool,
                           force_wire: bool,
                           j_scratch: &mut Vec<[[f32; 4]; 4]>,
                           bytes_acc: &mut u64,
                           ops_acc: &mut u32| {
            let (model, aabb_w, is_sel) = if item.is_batched {
                (Mat4::IDENTITY, item.aabb_world, false)
            } else {
                let n = &scene.nodes[item.node_idx];
                (n.world_matrix, n.aabb_world, params.selected_node == Some(item.node_idx))
            };
            item.model = model;
            item.aabb_world = aabb_w;

            let mat = scene.materials.get(item.material_idx).unwrap_or(&default_mat);
            let mut flag_bits = 0u32;
            if let Some(si) = item.skin_idx {
                flag_bits |= 1;
                if force_obj {
                    if let Some(skin) = scene.skins.get(si) {
                        let inv_owner = model.inverse();
                        j_scratch.clear();
                        for (ji, &j_node) in skin.joints.iter().enumerate() {
                            let j_world = scene.nodes.get(j_node).map(|n| n.world_matrix).unwrap_or(Mat4::IDENTITY);
                            let ibm = skin.inverse_bind_matrices.get(ji).copied().unwrap_or(Mat4::IDENTITY);
                            j_scratch.push((inv_owner * j_world * ibm).to_cols_array_2d());
                        }
                        if !j_scratch.is_empty() {
                            let b = bytemuck::cast_slice(j_scratch);
                            *bytes_acc += b.len() as u64;
                            *ops_acc += 1;
                            queue.write_buffer(&item.joints_buf, 0, b);
                        }
                    }
                }
            }
            if is_sel {
                flag_bits |= 2;
            }
            if mat.alpha_mode == AlphaMode::Mask {
                flag_bits |= 4;
            }

            if force_obj {
                let mat3 = Mat3::from_mat4(model);
                let n_mat = if mat3.determinant().abs() > 1e-8 {
                    Mat4::from_mat3(mat3.inverse().transpose())
                } else {
                    Mat4::IDENTITY
                };
                let obj_u = ObjectUniforms {
                    model: model.to_cols_array_2d(),
                    normal_mat: n_mat.to_cols_array_2d(),
                    base_color: mat.base_color,
                    emissive_rough: [mat.emissive[0], mat.emissive[1], mat.emissive[2], mat.roughness],
                    metal_alpha: [mat.metallic, mat.alpha_cutoff, mat.normal_scale, mat.ao_strength],
                    flags: [
                        u32::from(mat.albedo_tex.is_some()),
                        u32::from(mat.normal_tex.is_some()),
                        u32::from(mat.orm_tex.is_some()),
                        flag_bits,
                    ],
                };
                let ob = bytemuck::bytes_of(&obj_u);
                *bytes_acc += ob.len() as u64;
                *ops_acc += 1;
                queue.write_buffer(&item.obj_uniform_buf, 0, ob);
            }

            if run_shadow_pass {
                let s_obj = ShadowObj {
                    model: model.to_cols_array_2d(),
                    has_skin: flag_bits & 1,
                    _pad: [0; 3],
                };
                let sb = bytemuck::bytes_of(&s_obj);
                *bytes_acc += sb.len() as u64;
                *ops_acc += 1;
                queue.write_buffer(&item.shadow_obj_buf, 0, sb);
            }

            if force_wire {
                let wire_col = if is_sel {
                    [0.98, 0.58, 0.12, 0.92]
                } else if params.shading == ShadingMode::Wireframe {
                    [0.88, 0.91, 0.96, 0.85]
                } else {
                    [0.05, 0.06, 0.08, 0.45]
                };
                let wire_u = WireUniforms {
                    mvp: (view_proj * model).to_cols_array_2d(),
                    color: wire_col,
                };
                let wb = bytemuck::bytes_of(&wire_u);
                *bytes_acc += wb.len() as u64;
                *ops_acc += 1;
                queue.write_buffer(&item.wire_uniform_buf, 0, wb);
            }
        };

        let force_obj_updates = transforms_changed || materials_changed || selection_changed;

        if use_batches {
            for b in &mut gs.batch_draws {
                update_item(b, force_obj_updates, wire_active, joints_scratch, &mut up_bytes, &mut up_ops);
            }
            for ig in &mut gs.instanced_groups {
                if force_obj_updates {
                    let mat = scene.materials.get(ig.material_idx).unwrap_or(&default_mat);
                    let obj_u = ObjectUniforms {
                        model: Mat4::IDENTITY.to_cols_array_2d(),
                        normal_mat: Mat4::IDENTITY.to_cols_array_2d(),
                        base_color: mat.base_color,
                        emissive_rough: [mat.emissive[0], mat.emissive[1], mat.emissive[2], mat.roughness],
                        metal_alpha: [mat.metallic, mat.alpha_cutoff, mat.normal_scale, mat.ao_strength],
                        flags: [
                            u32::from(mat.albedo_tex.is_some()),
                            u32::from(mat.normal_tex.is_some()),
                            u32::from(mat.orm_tex.is_some()),
                            u32::from(mat.alpha_mode == AlphaMode::Mask) << 2,
                        ],
                    };
                    let ob = bytemuck::bytes_of(&obj_u);
                    up_bytes += ob.len() as u64;
                    up_ops += 1;
                    queue.write_buffer(&ig.shared_obj_buf, 0, ob);

                    let mut gaabb = Aabb::empty();
                    ig.instance_scratch.clear();
                    for &ni in &ig.node_indices {
                        let n = &scene.nodes[ni];
                        gaabb.merge(&n.aabb_world);
                        let is_s = if params.selected_node == Some(ni) { 1.0 } else { 0.0 };
                        ig.instance_scratch.push(InstanceRaw {
                            model: n.world_matrix.to_cols_array_2d(),
                            meta: [is_s, 0.0, 0.0, 0.0],
                        });
                    }
                    ig.aabb_world = gaabb;
                    let ib = bytemuck::cast_slice(&ig.instance_scratch);
                    up_bytes += ib.len() as u64;
                    up_ops += 1;
                    queue.write_buffer(&ig.instance_buf, 0, ib);
                }
            }
            for d in &mut gs.node_draws {
                let is_selected = params.selected_node == Some(d.node_idx);
                if (!gs.static_batched_nodes.contains(&d.node_idx) && !gs.instanced_nodes.contains(&d.node_idx)) || is_selected {
                    update_item(d, force_obj_updates, wire_active, joints_scratch, &mut up_bytes, &mut up_ops);
                }
            }
        } else {
            for d in &mut gs.node_draws {
                update_item(d, force_obj_updates, wire_active, joints_scratch, &mut up_bytes, &mut up_ops);
            }
        }
        self.upload_bytes_frame += up_bytes;
        self.upload_ops_frame += up_ops;
        gs.last_transform_version = scene.transform_version;
        gs.last_material_version = scene.material_version;
        gs.last_selected_node = params.selected_node;

        let lod_idx = match settings.lod_bias {
            LodBias::Lod0 => 0,
            LodBias::Lod1 => 1,
            LodBias::Lod2 => 2,
            LodBias::Auto => {
                let ratio = camera.distance / scene_radius.max(0.5);
                if ratio > 6.5 {
                    2
                } else if ratio > 4.2 {
                    1
                } else {
                    0
                }
            }
        };

        let ts_slot = self.gpu_profiler.as_mut().and_then(|p| p.try_acquire_slot());
        let ts_base = ts_slot.map(|s| (s as u32) * QUERIES_PER_SLOT);

        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("sculta_frame_enc"),
        });

        // 1) Shadow Pass
        if run_shadow_pass {
            let ts_writes = ts_base.zip(self.gpu_profiler.as_ref()).map(|(b, p)| wgpu::RenderPassTimestampWrites {
                query_set: &p.query_set,
                beginning_of_pass_write_index: Some(b),
                end_of_pass_write_index: Some(b + 1),
            });
            let mut sp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("shadow_pass"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.shadow_view,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: ts_writes,
                occlusion_query_set: None,
            });
            sp.set_pipeline(&self.shadow_pipeline);
            sp.set_bind_group(0, &self.shadow_frame_bg, &[]);

            let draw_shadow_list = |sp: &mut wgpu::RenderPass<'_>, items: &[GpuDrawItem], meshes: &[GpuMesh], skip_batched: bool, skip_inst: bool| {
                for item in items {
                    if skip_batched && gs.static_batched_nodes.contains(&item.node_idx) {
                        continue;
                    }
                    if skip_inst && gs.instanced_nodes.contains(&item.node_idx) {
                        continue;
                    }
                    if !item.is_batched && !scene.nodes[item.node_idx].visible {
                        continue;
                    }
                    let gm = &meshes[item.mesh_idx];
                    let ib_i = lod_idx.min(gm.ib_lods.len().saturating_sub(1));
                    let count = gm.lod_counts[ib_i];
                    if count == 0 {
                        continue;
                    }
                    sp.set_bind_group(1, &item.shadow_bg, &[]);
                    sp.set_vertex_buffer(0, gm.vb.slice(..));
                    sp.set_index_buffer(gm.ib_lods[ib_i].slice(..), wgpu::IndexFormat::Uint32);
                    sp.draw_indexed(0..count, 0, 0..1);
                }
            };

            if use_batches {
                draw_shadow_list(&mut sp, &gs.batch_draws, &gs.batches, false, false);
                draw_shadow_list(&mut sp, &gs.node_draws, &gs.meshes, true, true);
                if !gs.instanced_groups.is_empty() {
                    sp.set_pipeline(&self.shadow_instanced_pipeline);
                    for ig in &gs.instanced_groups {
                        let gm = &gs.meshes[ig.mesh_idx];
                        let ib_i = lod_idx.min(gm.ib_lods.len().saturating_sub(1));
                        let count = gm.lod_counts[ib_i];
                        if count == 0 || ig.node_indices.is_empty() {
                            continue;
                        }
                        sp.set_bind_group(1, &ig.shadow_bg, &[]);
                        sp.set_vertex_buffer(0, gm.vb.slice(..));
                        sp.set_vertex_buffer(1, ig.instance_buf.slice(..));
                        sp.set_index_buffer(gm.ib_lods[ib_i].slice(..), wgpu::IndexFormat::Uint32);
                        sp.draw_indexed(0..count, 0, 0..ig.node_indices.len() as u32);
                    }
                }
            } else {
                draw_shadow_list(&mut sp, &gs.node_draws, &gs.meshes, false, false);
            }
            if !params.animating {
                self.shadows_dirty = false;
            }
        }

        // 2) Main HDR Color Pass (rendering inside active sub-viewport 0..target_w, 0..target_h into Rgba16Float)
        let mut draw_calls = 0usize;
        let mut batched_draws = 0usize;
        let mut instanced_draws = 0usize;
        let mut individual_draws = 0usize;
        let mut culled_count = 0usize;
        let mut drawn_tris = 0usize;
        let mut drawn_verts = 0usize;

        let targets = if capture_dims.is_some() {
            self.capture_targets.as_ref().expect("capture bundle initialized")
        } else {
            &self.live_targets
        };
        let uv_s = [
            (target_w as f32 / target_alloc_w.max(1) as f32).clamp(0.01, 1.0),
            (target_h as f32 / target_alloc_h.max(1) as f32).clamp(0.01, 1.0),
        ];

        {
            let clear_col = wgpu::Color { r: bg[0] as f64, g: bg[1] as f64, b: bg[2] as f64, a: bg[3] as f64 };
            let color_att = match &targets.hdr_msaa_view {
                Some(mv) => wgpu::RenderPassColorAttachment {
                    view: mv,
                    resolve_target: Some(&targets.hdr_view),
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(clear_col), store: wgpu::StoreOp::Store },
                },
                None => wgpu::RenderPassColorAttachment {
                    view: &targets.hdr_view,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(clear_col), store: wgpu::StoreOp::Store },
                },
            };

            let ts_writes = ts_base.zip(self.gpu_profiler.as_ref()).map(|(b, p)| wgpu::RenderPassTimestampWrites {
                query_set: &p.query_set,
                beginning_of_pass_write_index: Some(b + 2),
                end_of_pass_write_index: Some(b + 3),
            });
            let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("main_hdr_pass"),
                color_attachments: &[Some(color_att)],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &targets.depth_view,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: ts_writes,
                occlusion_query_set: None,
            });
            rp.set_viewport(0.0, 0.0, target_w as f32, target_h as f32, 0.0, 1.0);
            rp.set_scissor_rect(0, 0, target_w, target_h);

            let isolated_vfx = vfx.as_ref().map_or(false, |v| v.isolated_preview);
            if studio {
                rp.set_pipeline(&self.studio_pipes[usize::from(target_msaa_cur >= 4)]);
                rp.set_bind_group(0, &self.line_bg, &[]);
                rp.draw(0..3, 0..1);
                draw_calls += 1;
            }
            if params.show_grid || params.show_axes {
                let grid_pipe = if target_msaa_cur >= 4 { &self.grid_pipeline_msaa4 } else { &self.grid_pipeline_msaa1 };
                rp.set_pipeline(grid_pipe);
                rp.set_bind_group(0, &self.line_bg, &[]);
                rp.set_vertex_buffer(0, self.grid_vb.slice(..));
                let start = if params.show_grid { 0 } else { self.grid_vert_count.saturating_sub(6) };
                let end = if params.show_axes { self.grid_vert_count } else { self.grid_vert_count.saturating_sub(6) };
                if end > start {
                    rp.draw(start..end, 0..1);
                    draw_calls += 1;
                }
            }

            let is_wire_only = params.shading == ShadingMode::Wireframe;
            if !is_wire_only && !isolated_vfx {
                let pipe = if params.shading == ShadingMode::XRay {
                    if target_msaa_cur >= 4 { &self.xray_pipeline_msaa4 } else { &self.xray_pipeline_msaa1 }
                } else if target_msaa_cur >= 4 {
                    &self.pbr_pipeline_msaa4
                } else {
                    &self.pbr_pipeline_msaa1
                };
                rp.set_pipeline(pipe);
                rp.set_bind_group(0, &self.frame_bg, &[]);

                let mut emit_list = |items: &[GpuDrawItem], meshes: &[GpuMesh], skip_batched: bool, skip_inst: bool, is_batch_pass: bool| {
                    for item in items {
                        if skip_batched && gs.static_batched_nodes.contains(&item.node_idx) {
                            continue;
                        }
                        if skip_inst && gs.instanced_nodes.contains(&item.node_idx) {
                            continue;
                        }
                        if !item.is_batched && !scene.nodes[item.node_idx].visible {
                            continue;
                        }
                        if settings.frustum_culling && !item.aabb_world.intersects_frustum(&frustum) {
                            culled_count += 1;
                            continue;
                        }
                        let gm = &meshes[item.mesh_idx];
                        let ib_i = lod_idx.min(gm.ib_lods.len().saturating_sub(1));
                        let count = gm.lod_counts[ib_i];
                        if count == 0 {
                            continue;
                        }
                        rp.set_bind_group(1, &item.pbr_bg, &[]);
                        rp.set_vertex_buffer(0, gm.vb.slice(..));
                        rp.set_index_buffer(gm.ib_lods[ib_i].slice(..), wgpu::IndexFormat::Uint32);
                        rp.draw_indexed(0..count, 0, 0..1);
                        draw_calls += 1;
                        if is_batch_pass {
                            batched_draws += 1;
                        } else {
                            individual_draws += 1;
                            drawn_tris += (count / 3) as usize;
                            drawn_verts += scene.meshes.get(item.mesh_idx).map_or(0, |m| m.vertices.len());
                        }
                    }
                };

                if use_batches {
                    // Batches stay ACTIVE even when an object is selected!
                    emit_list(&gs.batch_draws, &gs.batches, false, false, true);
                    emit_list(&gs.node_draws, &gs.meshes, true, true, false);

                    if !gs.instanced_groups.is_empty() {
                        let inst_pipe = if target_msaa_cur >= 4 { &self.pbr_instanced_msaa4 } else { &self.pbr_instanced_msaa1 };
                        rp.set_pipeline(inst_pipe);
                        rp.set_bind_group(0, &self.frame_bg, &[]);
                        for ig in &gs.instanced_groups {
                            if settings.frustum_culling && !ig.aabb_world.intersects_frustum(&frustum) {
                                culled_count += ig.node_indices.len();
                                continue;
                            }
                            let gm = &gs.meshes[ig.mesh_idx];
                            let ib_i = lod_idx.min(gm.ib_lods.len().saturating_sub(1));
                            let count = gm.lod_counts[ib_i];
                            if count == 0 || ig.node_indices.is_empty() {
                                continue;
                            }
                            rp.set_bind_group(1, &ig.pbr_bg, &[]);
                            rp.set_vertex_buffer(0, gm.vb.slice(..));
                            rp.set_vertex_buffer(1, ig.instance_buf.slice(..));
                            rp.set_index_buffer(gm.ib_lods[ib_i].slice(..), wgpu::IndexFormat::Uint32);
                            rp.draw_indexed(0..count, 0, 0..ig.node_indices.len() as u32);
                            draw_calls += 1;
                            instanced_draws += 1;
                        }
                    }

                    // Selection highlight overlay on a batched static node costs ONLY +1 draw call instead of breaking all batches!
                    if let Some(sel_idx) = params.selected_node {
                        if gs.static_batched_nodes.contains(&sel_idx) {
                            if let Some(&draw_i) = gs.node_draw_map.get(&sel_idx) {
                                if let Some(item) = gs.node_draws.get(draw_i) {
                                    let sel_pipe = if target_msaa_cur >= 4 { &self.pbr_sel_overlay_msaa4 } else { &self.pbr_sel_overlay_msaa1 };
                                    rp.set_pipeline(sel_pipe);
                                    rp.set_bind_group(0, &self.frame_bg, &[]);
                                    let gm = &gs.meshes[item.mesh_idx];
                                    let ib_i = lod_idx.min(gm.ib_lods.len().saturating_sub(1));
                                    let count = gm.lod_counts[ib_i];
                                    if count > 0 {
                                        rp.set_bind_group(1, &item.pbr_bg, &[]);
                                        rp.set_vertex_buffer(0, gm.vb.slice(..));
                                        rp.set_index_buffer(gm.ib_lods[ib_i].slice(..), wgpu::IndexFormat::Uint32);
                                        rp.draw_indexed(0..count, 0, 0..1);
                                        draw_calls += 1;
                                        individual_draws += 1;
                                    }
                                }
                            }
                        }
                    }

                    let (_, _, st, sv) = scene.stats();
                    drawn_tris = st;
                    drawn_verts = sv;
                } else {
                    emit_list(&gs.node_draws, &gs.meshes, false, false, false);
                }
            }

            if wire_active && !isolated_vfx {
                let wp = if target_msaa_cur >= 4 { &self.wire_pipeline_msaa4 } else { &self.wire_pipeline_msaa1 };
                rp.set_pipeline(wp);
                let mut emit_wire = |items: &[GpuDrawItem], meshes: &[GpuMesh], skip_batched: bool| {
                    for item in items {
                        if skip_batched && gs.static_batched_nodes.contains(&item.node_idx) {
                            continue;
                        }
                        if !item.is_batched && !scene.nodes[item.node_idx].visible {
                            continue;
                        }
                        let gm = &meshes[item.mesh_idx];
                        let Some(eib) = &gm.edge_ib else { continue; };
                        if gm.edge_count == 0 { continue; }
                        rp.set_bind_group(0, &item.wire_bg, &[]);
                        rp.set_vertex_buffer(0, gm.vb.slice(..));
                        rp.set_index_buffer(eib.slice(..), wgpu::IndexFormat::Uint32);
                        rp.draw_indexed(0..gm.edge_count, 0, 0..1);
                        draw_calls += 1;
                    }
                };
                if use_batches {
                    emit_wire(&gs.batch_draws, &gs.batches, false);
                    emit_wire(&gs.node_draws, &gs.meshes, true);
                } else {
                    emit_wire(&gs.node_draws, &gs.meshes, false);
                }
            }
        }

        // 2.5) Real-Time VFX Pass directly into HDR buffer (Particles + Ribbons + Lightning + Distortion)
        let mut vfx_info = sculta_vfx::VfxFrameRenderInfo::default();
        let mut ran_vfx = false;
        let vfx_active_effects = vfx.as_ref().map_or(0, |v| {
            if v.enabled { v.effects.iter().filter(|f| f.enabled && !f.muted).count() } else { 0 }
        });
        if let Some(vfx_sys) = vfx.as_deref_mut() {
            if vfx_sys.enabled && !vfx_sys.effects.is_empty() {
                if VfxRenderer::system_uses_distortion(vfx_sys) {
                    encoder.copy_texture_to_texture(
                        wgpu::TexelCopyTextureInfo {
                            texture: &targets.hdr_tex,
                            mip_level: 0,
                            origin: wgpu::Origin3d::ZERO,
                            aspect: wgpu::TextureAspect::All,
                        },
                        wgpu::TexelCopyTextureInfo {
                            texture: &targets.scene_copy_tex,
                            mip_level: 0,
                            origin: wgpu::Origin3d::ZERO,
                            aspect: wgpu::TextureAspect::All,
                        },
                        wgpu::Extent3d { width: target_w, height: target_h, depth_or_array_layers: 1 },
                    );
                }
                let dv = if target_msaa_cur == 1 { Some(&targets.depth_view) } else { None };
                let scv = Some(&targets.scene_copy_view);
                let ts_vfx = ts_base.zip(self.gpu_profiler.as_ref()).map(|(b, p)| wgpu::RenderPassTimestampWrites {
                    query_set: &p.query_set,
                    beginning_of_pass_write_index: Some(b + 4),
                    end_of_pass_write_index: Some(b + 5),
                });
                vfx_info = self.vfx_renderer.prepare_and_record(
                    &self.device,
                    &self.queue,
                    &mut encoder,
                    vfx_sys,
                    scene,
                    camera,
                    &targets.hdr_view,
                    dv,
                    scv,
                    target_w,
                    target_h,
                    uv_s,
                    true,
                    frame_dt_ms * 0.001,
                    ts_vfx,
                );
                ran_vfx = vfx_info.draw_calls > 0;
                draw_calls += vfx_info.draw_calls;
            }
        }

        // 3) HDR Multi-Mip Bloom Pass (when enabled & in shading mode)
        let debug_bypass = !matches!(params.shading, ShadingMode::Rendered | ShadingMode::MaterialPreview | ShadingMode::XRay);
        let post_cfg = vfx.as_ref().map(|v| v.post.clone()).unwrap_or_default();
        let run_bloom = !debug_bypass && settings.bloom_enabled && post_cfg.bloom_enabled && post_cfg.bloom_intensity > 0.001;

        if run_bloom {
            // Prefilter HDR -> bloom_mips[0]
            let pre_u = BloomUniforms {
                texel_size: [1.0 / target_alloc_w.max(1) as f32, 1.0 / target_alloc_h.max(1) as f32],
                uv_max: uv_s,
                params: [post_cfg.bloom_threshold, post_cfg.bloom_soft_knee, 1.0, 0.0],
            };
            self.queue.write_buffer(&self.bloom_bufs[0], 0, bytemuck::bytes_of(&pre_u));
            {
                let (mw, mh) = targets.bloom_sizes[0];
                let aw = ((mw as f32 * (target_w as f32 / target_alloc_w.max(1) as f32)).round() as u32).clamp(1, mw);
                let ah = ((mh as f32 * (target_h as f32 / target_alloc_h.max(1) as f32)).round() as u32).clamp(1, mh);
                let ts_bloom = ts_base.zip(self.gpu_profiler.as_ref()).map(|(b, p)| wgpu::RenderPassTimestampWrites {
                    query_set: &p.query_set,
                    beginning_of_pass_write_index: Some(b + 6),
                    end_of_pass_write_index: Some(b + 7),
                });
                let mut bp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("bloom_prefilter"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &targets.bloom_mips[0].1,
                        resolve_target: None,
                        ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: ts_bloom,
                    occlusion_query_set: None,
                });
                bp.set_viewport(0.0, 0.0, aw as f32, ah as f32, 0.0, 1.0);
                bp.set_scissor_rect(0, 0, aw, ah);
                bp.set_pipeline(&self.bloom_replace_pipe);
                bp.set_bind_group(0, &targets.bloom_prefilter_bg, &[]);
                bp.draw(0..3, 0..1);
                draw_calls += 1;
            }
            // Downsample 0->1, 1->2, 2->3
            for m in 0..(BLOOM_MIPS - 1) {
                let (sw, sh) = targets.bloom_sizes[m];
                let (dw, dh) = targets.bloom_sizes[m + 1];
                let down_u = BloomUniforms {
                    texel_size: [1.0 / sw.max(1) as f32, 1.0 / sh.max(1) as f32],
                    uv_max: uv_s,
                    params: [0.0, 0.0, 1.0, 1.0],
                };
                self.queue.write_buffer(&self.bloom_bufs[1 + m], 0, bytemuck::bytes_of(&down_u));
                let aw = ((dw as f32 * (target_w as f32 / target_alloc_w.max(1) as f32)).round() as u32).clamp(1, dw);
                let ah = ((dh as f32 * (target_h as f32 / target_alloc_h.max(1) as f32)).round() as u32).clamp(1, dh);
                let mut bp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("bloom_down"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &targets.bloom_mips[m + 1].1,
                        resolve_target: None,
                        ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
                bp.set_viewport(0.0, 0.0, aw as f32, ah as f32, 0.0, 1.0);
                bp.set_scissor_rect(0, 0, aw, ah);
                bp.set_pipeline(&self.bloom_replace_pipe);
                bp.set_bind_group(0, &targets.bloom_down_bgs[m], &[]);
                bp.draw(0..3, 0..1);
                draw_calls += 1;
            }
            // Additive Upsample 3->2, 2->1, 1->0
            for m in (0..(BLOOM_MIPS - 1)).rev() {
                let (sw, sh) = targets.bloom_sizes[m + 1];
                let (dw, dh) = targets.bloom_sizes[m];
                let up_u = BloomUniforms {
                    texel_size: [1.0 / sw.max(1) as f32, 1.0 / sh.max(1) as f32],
                    uv_max: uv_s,
                    params: [0.0, 0.0, 0.72, 2.0],
                };
                self.queue.write_buffer(&self.bloom_bufs[4 + m], 0, bytemuck::bytes_of(&up_u));
                let aw = ((dw as f32 * (target_w as f32 / target_alloc_w.max(1) as f32)).round() as u32).clamp(1, dw);
                let ah = ((dh as f32 * (target_h as f32 / target_alloc_h.max(1) as f32)).round() as u32).clamp(1, dh);
                let mut bp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("bloom_up"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &targets.bloom_mips[m].1,
                        resolve_target: None,
                        ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
                bp.set_viewport(0.0, 0.0, aw as f32, ah as f32, 0.0, 1.0);
                bp.set_scissor_rect(0, 0, aw, ah);
                bp.set_pipeline(&self.bloom_add_pipe);
                bp.set_bind_group(0, &targets.bloom_up_bgs[m], &[]);
                bp.draw(0..3, 0..1);
                draw_calls += 1;
            }
        }

        // 4) HDR -> sRGB Post-Processing & Tone Mapping Pass (color_view)
        let cam_dx = camera.yaw - self.prev_cam_yaw;
        let cam_dy = camera.pitch - self.prev_cam_pitch;
        self.prev_cam_yaw = camera.yaw;
        self.prev_cam_pitch = camera.pitch;
        {
            let post_u = PostUniforms {
                uv_max: uv_s,
                texel_size: [1.0 / target_alloc_w.max(1) as f32, 1.0 / target_alloc_h.max(1) as f32],
                color_grade: [
                    post_cfg.exposure,
                    post_cfg.contrast,
                    post_cfg.saturation,
                    post_cfg.temperature,
                ],
                fx_params: [
                    if run_bloom { post_cfg.bloom_intensity } else { 0.0 },
                    post_cfg.vignette_intensity,
                    post_cfg.chromatic_aberration,
                    post_cfg.motion_blur_strength,
                ],
                flags: [
                    if post_cfg.tonemap_enabled { 1.0 } else { 0.0 },
                    if debug_bypass { 1.0 } else { 0.0 },
                    cam_dx,
                    cam_dy,
                ],
            };
            self.queue.write_buffer(&self.post_buf, 0, bytemuck::bytes_of(&post_u));
            let ts_post = ts_base.zip(self.gpu_profiler.as_ref()).map(|(b, p)| wgpu::RenderPassTimestampWrites {
                query_set: &p.query_set,
                beginning_of_pass_write_index: Some(b + 8),
                end_of_pass_write_index: Some(b + 9),
            });
            let mut pp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("post_hdr_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &targets.color_view,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: ts_post,
                occlusion_query_set: None,
            });
            pp.set_viewport(0.0, 0.0, target_w as f32, target_h as f32, 0.0, 1.0);
            pp.set_scissor_rect(0, 0, target_w, target_h);
            pp.set_pipeline(&self.post_pipeline);
            pp.set_bind_group(0, &targets.post_bg, &[]);
            pp.draw(0..3, 0..1);
            draw_calls += 1;
        }

        // 5) Optional FXAA post-pass (resolves color_tex[0..active] -> present_tex[0..active])
        if use_fxaa_cur {
            let fxaa_u = FxaaUniforms {
                uv_scale: uv_s,
                texel_size: [1.0 / target_alloc_w.max(1) as f32, 1.0 / target_alloc_h.max(1) as f32],
            };
            let fb = bytemuck::bytes_of(&fxaa_u);
            self.upload_bytes_frame += fb.len() as u64;
            self.upload_ops_frame += 1;
            self.queue.write_buffer(&self.fxaa_buf, 0, fb);
            let ts_writes = ts_base.zip(self.gpu_profiler.as_ref()).map(|(b, p)| wgpu::RenderPassTimestampWrites {
                query_set: &p.query_set,
                beginning_of_pass_write_index: Some(b + 10),
                end_of_pass_write_index: Some(b + 11),
            });
            let mut fp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("fxaa_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &targets.present_view,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: ts_writes,
                occlusion_query_set: None,
            });
            fp.set_viewport(0.0, 0.0, target_w as f32, target_h as f32, 0.0, 1.0);
            fp.set_scissor_rect(0, 0, target_w, target_h);
            fp.set_pipeline(&self.fxaa_pipeline);
            fp.set_bind_group(0, &targets.fxaa_bg, &[]);
            fp.draw(0..3, 0..1);
            draw_calls += 1;
        }

        if let (Some(slot), Some(prof)) = (ts_slot, self.gpu_profiler.as_mut()) {
            prof.resolve_into_slot(&mut encoder, slot);
        }

        self.queue.submit(Some(encoder.finish()));
        if let (Some(slot), Some(prof)) = (ts_slot, self.gpu_profiler.as_mut()) {
            prof.mark_submitted(slot, run_shadow_pass, ran_vfx, run_bloom, true, use_fxaa_cur);
        }

        let cpu_submit_ms = cpu_t0.elapsed().as_secs_f32() * 1000.0;
        let (ws_mb, priv_mb) = query_process_memory_mb();
        let vram_mb = (gs.vram_bytes as f32) / (1024.0 * 1024.0);
        let (_, _, scene_tris, scene_verts) = scene.stats();
        let objects = scene.nodes.iter().filter(|n| !n.primitives.is_empty()).count();

        let (g_sh, g_mn, g_vfx, g_blm, g_pst, g_fx, ts_ok) = if let Some(prof) = &self.gpu_profiler {
            (
                prof.last_shadow_ms,
                prof.last_main_ms,
                prof.last_vfx_ms,
                prof.last_bloom_ms,
                prof.last_post_ms,
                prof.last_fxaa_ms,
                true,
            )
        } else {
            (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, false)
        };
        let g_tot = g_sh + g_mn + g_vfx + g_blm + g_pst + g_fx;

        if capture_dims.is_none() {
            self.diagnostics = RenderDiagnostics {
                adapter_name: self.adapter_name.clone(),
                backend: self.backend_name.clone(),
                profile_name: settings.preset.label().to_string(),
                fps: if avg_fps > 0.1 { avg_fps } else { 1000.0 / frame_dt_ms.max(0.5) },
                fps_1pct_low: low1,
                frame_ms: avg_ms.max(frame_dt_ms),
                p50_ms: p50,
                p95_ms: p95,
                p99_ms: p99,
                egui_ms: self.diagnostics.egui_ms,
                cpu_submit_ms,
                gpu_pass_ms: if g_tot > 0.001 { g_tot } else { cpu_submit_ms },
                gpu_shadow_ms: g_sh,
                gpu_main_ms: g_mn,
                gpu_vfx_ms: g_vfx,
                gpu_bloom_ms: g_blm,
                gpu_post_ms: g_pst,
                gpu_fxaa_ms: g_fx,
                gpu_total_ms: g_tot,
                gpu_timestamps_supported: ts_ok,
                vfx_live_particles: vfx_info.live_particles,
                vfx_draw_calls: vfx_info.draw_calls,
                vfx_active_effects,
                vfx_gpu_compute_active: vfx_info.gpu_compute_used,
                input_latency_ms: self.diagnostics.input_latency_ms,
                allocs_per_frame: self.diagnostics.allocs_per_frame,
                alloc_bytes_per_frame: self.diagnostics.alloc_bytes_per_frame,
                cpu_to_gpu_bytes_frame: self.upload_bytes_frame,
                cpu_to_gpu_uploads_frame: self.upload_ops_frame,
                idle_skipped: false,
                ram_mb: ws_mb,
                private_ram_mb: priv_mb,
                shared_mem_mb: (ws_mb - priv_mb).max(0.0) + vram_mb,
                vram_estimated_mb: vram_mb,
                draw_calls,
                batched_draws,
                instanced_draws,
                individual_draws,
                unbatched_primitives: gs.unbatched_primitives,
                culled_objects: culled_count,
                triangles: if drawn_tris > 0 { drawn_tris } else { scene_tris },
                vertices: if drawn_verts > 0 { drawn_verts } else { scene_verts },
                objects,
                viewport_width: self.panel_w,
                viewport_height: self.panel_h,
                active_render_width: self.active_w,
                active_render_height: self.active_h,
                alloc_render_width: self.live_targets.alloc_w,
                alloc_render_height: self.live_targets.alloc_h,
                effective_render_scale: self.adaptive.current_scale,
                lod_level_used: format!("LOD{lod_idx}"),
                shadow_pass_ran: run_shadow_pass,
                fast_nav_active: fast_nav,
                selection_ms: self.diagnostics.selection_ms,
                project_switch_ms: self.diagnostics.project_switch_ms,
            };
            self.viewport_dirty = false;
        }

        self.gpu_scene = Some(gs);
    }

    /// Renders an isolated offscreen PNG capture WITHOUT touching live viewport targets or dimensions!
    pub fn render_to_png_bytes(
        &mut self,
        scene: &mut Scene,
        camera: &CameraState,
        settings: &GraphicsSettings,
        params: &RenderParams,
        vfx: Option<&mut VfxSystem>,
        width: u32,
        height: u32,
    ) -> Result<Vec<u8>> {
        let w = width.clamp(64, 4096);
        let h = height.clamp(64, 4096);
        let mut snap_settings = settings.clone();
        snap_settings.render_scale = 1.0;
        snap_settings.adaptive_orbit_scale = 1.0;
        let msaa = if snap_settings.msaa_samples >= 4 { 4 } else { 1 };
        let use_fxaa = snap_settings.fxaa_enabled && msaa == 1;

        let need_new = self
            .capture_targets
            .as_ref()
            .map_or(true, |b| b.alloc_w < w || b.alloc_h < h || b.msaa != msaa);
        if need_new {
            let aw = align_to(w, 64).min(4096);
            let ah = align_to(h, 64).min(4096);
            self.capture_targets = Some(create_render_bundle(
                &self.device,
                aw,
                ah,
                msaa,
                &self.bloom_bgl,
                &self.post_bgl,
                &self.fxaa_bgl,
                &self.bloom_bufs,
                &self.post_buf,
                &self.fxaa_buf,
                &self.fxaa_sampler,
            ));
        }

        self.shadows_dirty = true;
        let mut p = params.clone();
        p.camera_moving = false;
        self.render_into_bundle(scene, camera, &snap_settings, &p, vfx, true, Some((w, h)));

        let cap = self.capture_targets.as_ref().expect("capture bundle");
        let src_tex = if use_fxaa { &cap.present_tex } else { &cap.color_tex };
        self.read_png(src_tex, w, h)
    }

    /// Read the last live frame as displayed, without re-rendering at export quality.
    pub fn read_viewport_png(&self) -> Result<Vec<u8>> {
        let src = if self.fxaa_active { &self.live_targets.present_tex } else { &self.live_targets.color_tex };
        self.read_png(src, self.active_w, self.active_h)
    }

    fn read_png(&self, src_tex: &wgpu::Texture, w: u32, h: u32) -> Result<Vec<u8>> {
        let bytes_per_row = align_to(w * 4, 256);
        let staging = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("capture_staging"),
            size: (bytes_per_row * h) as u64,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let mut enc = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("capture_copy_enc"),
        });
        enc.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: src_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &staging,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(bytes_per_row),
                    rows_per_image: Some(h),
                },
            },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        self.queue.submit(Some(enc.finish()));

        let slice = staging.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        self.device.poll(wgpu::Maintain::Wait);
        rx.recv()?.map_err(|e| anyhow!("Falha no readback da GPU: {e:?}"))?;

        let view = slice.get_mapped_range();
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        for row in 0..h as usize {
            let off = row * bytes_per_row as usize;
            rgba.extend_from_slice(&view[off..off + (w * 4) as usize]);
        }
        drop(view);
        staging.unmap();

        let img = image::RgbaImage::from_raw(w, h, rgba)
            .ok_or_else(|| anyhow!("Falha ao construir imagem RGBA"))?;
        let mut png_bytes = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(img).write_to(&mut png_bytes, image::ImageFormat::Png)?;
        Ok(png_bytes.into_inner())
    }
}

fn align_to(v: u32, align: u32) -> u32 {
    ((v + align - 1) / align) * align
}

fn morph_weights_changed(a: &[f32], b: &[f32]) -> bool {
    if a.len() != b.len() {
        return true;
    }
    a.iter().zip(b.iter()).any(|(&x, &y)| (x - y).abs() > 1e-5)
}

fn create_shadow_target(device: &wgpu::Device, size: u32) -> (wgpu::Texture, wgpu::TextureView) {
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("shadow_map"),
        size: wgpu::Extent3d { width: size, height: size, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Depth32Float,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let view = tex.create_view(&Default::default());
    (tex, view)
}

#[allow(clippy::too_many_arguments)]
fn create_render_bundle(
    device: &wgpu::Device,
    w: u32,
    h: u32,
    msaa: u32,
    bloom_bgl: &wgpu::BindGroupLayout,
    post_bgl: &wgpu::BindGroupLayout,
    fxaa_bgl: &wgpu::BindGroupLayout,
    bloom_bufs: &[wgpu::Buffer],
    post_buf: &wgpu::Buffer,
    fxaa_buf: &wgpu::Buffer,
    sampler: &wgpu::Sampler,
) -> RenderTargetBundle {
    let hdr_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("hdr_color"),
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: HDR_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let hdr_view = hdr_tex.create_view(&Default::default());

    let scene_copy_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("hdr_scene_copy"),
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: HDR_FORMAT,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let scene_copy_view = scene_copy_tex.create_view(&Default::default());

    let (hdr_msaa_tex, hdr_msaa_view) = if msaa > 1 {
        let mt = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("hdr_msaa"),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: msaa,
            dimension: wgpu::TextureDimension::D2,
            format: HDR_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let mv = mt.create_view(&Default::default());
        (Some(mt), Some(mv))
    } else {
        (None, None)
    };

    let depth_usage = if msaa == 1 {
        wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING
    } else {
        wgpu::TextureUsages::RENDER_ATTACHMENT
    };
    let depth_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("viewport_depth"),
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: msaa,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Depth32Float,
        usage: depth_usage,
        view_formats: &[],
    });
    let depth_view = depth_tex.create_view(&Default::default());

    let mut bloom_mips = Vec::with_capacity(BLOOM_MIPS);
    let mut bloom_sizes = [(1u32, 1u32); BLOOM_MIPS];
    let mut bw = (w / 2).max(1);
    let mut bh = (h / 2).max(1);
    for i in 0..BLOOM_MIPS {
        let t = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(&format!("bloom_mip_{i}")),
            size: wgpu::Extent3d { width: bw, height: bh, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: HDR_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let v = t.create_view(&Default::default());
        bloom_mips.push((t, v));
        bloom_sizes[i] = (bw, bh);
        bw = (bw / 2).max(1);
        bh = (bh / 2).max(1);
    }

    let color_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("viewport_color"),
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let color_view = color_tex.create_view(&Default::default());

    let present_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("viewport_present"),
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let present_view = present_tex.create_view(&Default::default());

    let bloom_prefilter_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("bloom_prefilter_bg"),
        layout: bloom_bgl,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: bloom_bufs[0].as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&hdr_view) },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(sampler) },
        ],
    });
    let mut bloom_down_bgs = Vec::with_capacity(BLOOM_MIPS - 1);
    let mut bloom_up_bgs = Vec::with_capacity(BLOOM_MIPS - 1);
    for m in 0..(BLOOM_MIPS - 1) {
        bloom_down_bgs.push(device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("bloom_down_bg"),
            layout: bloom_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: bloom_bufs[1 + m].as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&bloom_mips[m].1) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(sampler) },
            ],
        }));
        bloom_up_bgs.push(device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("bloom_up_bg"),
            layout: bloom_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: bloom_bufs[4 + m].as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&bloom_mips[m + 1].1) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(sampler) },
            ],
        }));
    }

    let post_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("post_bg"),
        layout: post_bgl,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: post_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&hdr_view) },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&bloom_mips[0].1) },
            wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(sampler) },
        ],
    });

    let fxaa_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("fxaa_bg"),
        layout: fxaa_bgl,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: fxaa_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&color_view) },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(sampler) },
        ],
    });

    RenderTargetBundle {
        alloc_w: w,
        alloc_h: h,
        msaa,
        hdr_tex,
        hdr_view,
        scene_copy_tex,
        scene_copy_view,
        _hdr_msaa_tex: hdr_msaa_tex,
        hdr_msaa_view,
        _depth_tex: depth_tex,
        depth_view,
        bloom_mips,
        bloom_sizes,
        color_tex,
        color_view,
        present_tex,
        present_view,
        bloom_prefilter_bg,
        bloom_down_bgs,
        bloom_up_bgs,
        post_bg,
        fxaa_bg,
    }
}

fn resize_rgba_if_needed(tex: &TextureData, max_dim: u32) -> (u32, u32, Vec<u8>) {
    if max_dim == 0 || (tex.width <= max_dim && tex.height <= max_dim) {
        return (tex.width, tex.height, tex.rgba.clone());
    }
    if let Some(img) = image::RgbaImage::from_raw(tex.width, tex.height, tex.rgba.clone()) {
        let dyn_img = image::DynamicImage::ImageRgba8(img).resize(
            max_dim,
            max_dim,
            image::imageops::FilterType::Triangle,
        );
        let out = dyn_img.to_rgba8();
        return (out.width(), out.height(), out.into_raw());
    }
    (tex.width, tex.height, tex.rgba.clone())
}

fn upload_rgba_tex(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    label: &str,
    width: u32,
    height: u32,
    rgba: &[u8],
    srgb: bool,
) -> GpuTexture {
    let w = width.max(1);
    let h = height.max(1);
    let mip_count = if w > 1 || h > 1 {
        ((w.max(h) as f32).log2().floor() as u32) + 1
    } else {
        1
    };

    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: mip_count,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: if srgb { wgpu::TextureFormat::Rgba8UnormSrgb } else { wgpu::TextureFormat::Rgba8Unorm },
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });

    let mut cur_w = w;
    let mut cur_h = h;
    let mut cur_data = rgba.to_vec();
    let mut total_bytes = 0usize;

    for mip in 0..mip_count {
        total_bytes += (cur_w * cur_h * 4) as usize;
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &tex,
                mip_level: mip,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &cur_data,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(cur_w * 4),
                rows_per_image: Some(cur_h),
            },
            wgpu::Extent3d { width: cur_w, height: cur_h, depth_or_array_layers: 1 },
        );

        if mip + 1 < mip_count {
            let next_w = (cur_w / 2).max(1);
            let next_h = (cur_h / 2).max(1);
            let mut next = vec![0u8; (next_w * next_h * 4) as usize];
            for y in 0..next_h {
                for x in 0..next_w {
                    let sx = (x * 2).min(cur_w - 1);
                    let sy = (y * 2).min(cur_h - 1);
                    let sx1 = (sx + 1).min(cur_w - 1);
                    let sy1 = (sy + 1).min(cur_h - 1);
                    let i00 = ((sy * cur_w + sx) * 4) as usize;
                    let i10 = ((sy * cur_w + sx1) * 4) as usize;
                    let i01 = ((sy1 * cur_w + sx) * 4) as usize;
                    let i11 = ((sy1 * cur_w + sx1) * 4) as usize;
                    let di = ((y * next_w + x) * 4) as usize;
                    for c in 0..4 {
                        let sum = cur_data[i00 + c] as u16
                            + cur_data[i10 + c] as u16
                            + cur_data[i01 + c] as u16
                            + cur_data[i11 + c] as u16;
                        next[di + c] = (sum / 4) as u8;
                    }
                }
            }
            cur_w = next_w;
            cur_h = next_h;
            cur_data = next;
        }
    }

    let view = tex.create_view(&Default::default());
    GpuTexture { _tex: tex, view, bytes_vram: total_bytes }
}

fn upload_mesh(device: &wgpu::Device, mesh: &MeshData) -> GpuMesh {
    let mut bytes_vram = 0usize;
    let is_dynamic_morph = !mesh.morph_targets.is_empty();
    let vb_usage = if is_dynamic_morph {
        wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST
    } else {
        wgpu::BufferUsages::VERTEX
    };

    let vb_bytes: &[u8] = if mesh.vertices.is_empty() {
        &[0u8; std::mem::size_of::<Vertex>()]
    } else {
        bytemuck::cast_slice(&mesh.vertices)
    };
    bytes_vram += vb_bytes.len();
    let vb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(&mesh.name),
        contents: vb_bytes,
        usage: vb_usage,
    });

    let mut ib_lods = Vec::new();
    let mut lod_counts = Vec::new();
    for lod_idx in 0..=mesh.lod_indices.len() {
        let slice = mesh.indices_for_lod(lod_idx);
        let ib_bytes: &[u8] = if slice.is_empty() { &[0u8; 4] } else { bytemuck::cast_slice(slice) };
        bytes_vram += ib_bytes.len();
        let ib = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("mesh_ib"),
            contents: ib_bytes,
            usage: wgpu::BufferUsages::INDEX,
        });
        ib_lods.push(ib);
        lod_counts.push(slice.len() as u32);
    }

    let (edge_ib, edge_count) = if !mesh.edge_indices.is_empty() {
        let eb: &[u8] = bytemuck::cast_slice(&mesh.edge_indices);
        bytes_vram += eb.len();
        (
            Some(device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("mesh_edges"),
                contents: eb,
                usage: wgpu::BufferUsages::INDEX,
            })),
            mesh.edge_indices.len() as u32,
        )
    } else {
        (None, 0)
    };

    GpuMesh {
        vb,
        ib_lods,
        lod_counts,
        edge_ib,
        edge_count,
        material_idx: mesh.material_idx.unwrap_or(0),
        aabb_local: mesh.aabb,
        is_dynamic_morph,
        last_morph_weights: vec![f32::NAN; mesh.morph_targets.len()],
        morph_scratch: if is_dynamic_morph { mesh.vertices.clone() } else { Vec::new() },
        last_geometry_version: mesh.geometry_version,
        bytes_vram,
    }
}

fn eval_morphed_vertices_into(mesh: &MeshData, out: &mut Vec<Vertex>) {
    out.clear();
    out.extend_from_slice(&mesh.vertices);
    for (t_idx, target) in mesh.morph_targets.iter().enumerate() {
        let w = *mesh.morph_weights.get(t_idx).unwrap_or(&0.0);
        if w.abs() < 1e-5 {
            continue;
        }
        for (vi, v) in out.iter_mut().enumerate() {
            if let Some(dp) = target.pos_deltas.get(vi) {
                v.pos[0] += dp[0] * w;
                v.pos[1] += dp[1] * w;
                v.pos[2] += dp[2] * w;
            }
            if let Some(dn) = target.normal_deltas.get(vi) {
                v.normal[0] += dn[0] * w;
                v.normal[1] += dn[1] * w;
                v.normal[2] += dn[2] * w;
            }
        }
    }
    for v in out.iter_mut() {
        let n = Vec3::from_array(v.normal);
        if n.length_squared() > 1e-8 {
            v.normal = n.normalize().to_array();
        }
    }
}

fn build_grid_buffer(device: &wgpu::Device) -> (wgpu::Buffer, u32) {
    let mut verts = Vec::new();
    let half = 12;
    let minor = [0.22, 0.24, 0.28, 0.55];
    let major = [0.32, 0.35, 0.40, 0.75];

    for i in -half..=half {
        if i == 0 {
            continue;
        }
        let f = i as f32;
        let col = if i % 4 == 0 { major } else { minor };
        verts.push(LineVertex { pos: [f, 0.0, -(half as f32)], color: col });
        verts.push(LineVertex { pos: [f, 0.0, half as f32], color: col });
        verts.push(LineVertex { pos: [-(half as f32), 0.0, f], color: col });
        verts.push(LineVertex { pos: [half as f32, 0.0, f], color: col });
    }

    verts.push(LineVertex { pos: [-(half as f32), 0.001, 0.0], color: [0.85, 0.24, 0.24, 0.9] });
    verts.push(LineVertex { pos: [half as f32, 0.001, 0.0], color: [0.85, 0.24, 0.24, 0.9] });
    verts.push(LineVertex { pos: [0.0, 0.0, 0.0], color: [0.28, 0.80, 0.36, 0.9] });
    verts.push(LineVertex { pos: [0.0, 3.0, 0.0], color: [0.28, 0.80, 0.36, 0.9] });
    verts.push(LineVertex { pos: [0.0, 0.001, -(half as f32)], color: [0.26, 0.54, 0.92, 0.9] });
    verts.push(LineVertex { pos: [0.0, 0.001, half as f32], color: [0.26, 0.54, 0.92, 0.9] });

    let vb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("grid_vb"),
        contents: bytemuck::cast_slice(&verts),
        usage: wgpu::BufferUsages::VERTEX,
    });
    (vb, verts.len() as u32)
}
