use crate::cache::VfxCache;
use crate::material::{VfxBlendMode, VfxRenderMode, VfxTextureKind};
use crate::particle::{VfxDrawIndirectArgs, VfxParticleGpu, VfxRibbonVertex, VfxSimUniformGpu};
use crate::system::VfxSystem;
use crate::timeline::resolve_attachment_transform;
use crate::trails::{build_ribbon_mesh, VfxRibbonKind};
use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use sculta_core::{CameraState, Scene};

const MAX_GPU_PARTICLES_PER_EMITTER: usize = 16_384;

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
struct DrawFrameUniform {
    view_proj: [[f32; 4]; 4],
    cam_right: [f32; 4],
    cam_up: [f32; 4],
    cam_pos: [f32; 4],
    vp_params: [f32; 4],
    uv_max: [f32; 4],
}

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
struct DrawMatUniform {
    mat0: [f32; 4],
    mat1: [f32; 4],
    mat2: [f32; 4],
    mat3: [f32; 4],
    color_primary: [f32; 4],
    color_secondary: [f32; 4],
}

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
struct RibbonFrameUniform {
    view_proj: [[f32; 4]; 4],
    cam_pos: [f32; 4],
    vp_params: [f32; 4],
    uv_max: [f32; 4],
}

#[derive(Clone, Debug, Default)]
pub struct VfxFrameRenderInfo {
    pub draw_calls: usize,
    pub live_particles: usize,
    pub gpu_compute_used: bool,
    pub uses_distortion: bool,
}

struct EmitterGpuSlot {
    sim_uniform_buf: wgpu::Buffer,
    _pool_buf: wgpu::Buffer,
    live_buf: wgpu::Buffer,
    indirect_buf: wgpu::Buffer,
    mat_buf: wgpu::Buffer,
    sim_bg: wgpu::BindGroup,
    draw_bg: wgpu::BindGroup,
    capacity: usize,
    gpu_seeded: bool,
}

pub struct VfxRenderer {
    _atlas_tex: wgpu::Texture,
    atlas_view: wgpu::TextureView,
    atlas_samp: wgpu::Sampler,

    sim_bgl: wgpu::BindGroupLayout,
    draw_frame_bgl: wgpu::BindGroupLayout,
    draw_mat_bgl: wgpu::BindGroupLayout,
    ribbon_bgl: wgpu::BindGroupLayout,

    sim_step_pipe: wgpu::ComputePipeline,
    _sim_reset_pipe: wgpu::ComputePipeline,

    draw_pipe_add: wgpu::RenderPipeline,
    draw_pipe_alpha: wgpu::RenderPipeline,
    draw_pipe_premult: wgpu::RenderPipeline,
    draw_pipe_mul: wgpu::RenderPipeline,

    ribbon_pipe_add: wgpu::RenderPipeline,
    ribbon_pipe_alpha: wgpu::RenderPipeline,

    draw_frame_buf: wgpu::Buffer,
    ribbon_frame_buf: wgpu::Buffer,
    ribbon_vb: wgpu::Buffer,
    ribbon_ib: wgpu::Buffer,
    ribbon_vb_cap: usize,
    ribbon_ib_cap: usize,

    emitter_slots: Vec<EmitterGpuSlot>,
    cpu_scratch: Vec<VfxParticleGpu>,
    ribbon_verts: Vec<VfxRibbonVertex>,
    ribbon_inds: Vec<u32>,
    ribbon_batches: Vec<(u32, u32, u32, VfxBlendMode)>, // (first_idx, idx_count, tile, blend)

    fallback_depth_view: wgpu::TextureView,
    fallback_scene_view: wgpu::TextureView,
    cached_draw_frame_bg: Option<(usize, usize, wgpu::BindGroup)>,
    cached_ribbon_bg: Option<(usize, usize, wgpu::BindGroup)>,
}

impl VfxRenderer {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, hdr_format: wgpu::TextureFormat) -> Self {
        let cache = VfxCache::new();
        let atlas_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("vfx_atlas_tex"),
            size: wgpu::Extent3d {
                width: cache.atlas_width,
                height: cache.atlas_height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &atlas_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &cache.atlas_rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(cache.atlas_width * 4),
                rows_per_image: Some(cache.atlas_height),
            },
            wgpu::Extent3d {
                width: cache.atlas_width,
                height: cache.atlas_height,
                depth_or_array_layers: 1,
            },
        );
        let atlas_view = atlas_tex.create_view(&Default::default());
        let atlas_samp = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("vfx_atlas_samp"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let fallback_depth_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("vfx_fallback_depth"),
            size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let fallback_depth_view = fallback_depth_tex.create_view(&Default::default());

        let fallback_scene_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("vfx_fallback_scene"),
            size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: hdr_format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let fallback_scene_view = fallback_scene_tex.create_view(&Default::default());

        // Compute pipeline layout
        let sim_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("vfx_sim_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: false },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: false },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: false },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let sim_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("vfx_sim_shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/vfx_particles_sim.wgsl").into()),
        });
        let sim_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("vfx_sim_layout"),
            bind_group_layouts: &[&sim_bgl],
            push_constant_ranges: &[],
        });
        let sim_step_pipe = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("vfx_sim_step"),
            layout: Some(&sim_layout),
            module: &sim_shader,
            entry_point: Some("cs_step"),
            compilation_options: Default::default(),
            cache: None,
        });
        let sim_reset_pipe = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("vfx_sim_reset"),
            layout: Some(&sim_layout),
            module: &sim_shader,
            entry_point: Some("cs_reset"),
            compilation_options: Default::default(),
            cache: None,
        });

        // Particle render layouts & pipelines
        let draw_frame_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("vfx_draw_frame_bgl"),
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
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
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
            ],
        });
        let draw_mat_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("vfx_draw_mat_bgl"),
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
            ],
        });
        let draw_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("vfx_draw_shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/vfx_particles_draw.wgsl").into()),
        });
        let draw_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("vfx_draw_layout"),
            bind_group_layouts: &[&draw_frame_bgl, &draw_mat_bgl],
            push_constant_ranges: &[],
        });

        let make_draw_pipe = |blend: wgpu::BlendState| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("vfx_draw_pipe"),
                layout: Some(&draw_layout),
                vertex: wgpu::VertexState {
                    module: &draw_shader,
                    entry_point: Some("vs_main"),
                    buffers: &[],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &draw_shader,
                    entry_point: Some("fs_main"),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: hdr_format,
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
                    depth_write_enabled: false,
                    depth_compare: wgpu::CompareFunction::LessEqual,
                    stencil: wgpu::StencilState::default(),
                    bias: wgpu::DepthBiasState::default(),
                }),
                multisample: wgpu::MultisampleState::default(),
                multiview: None,
                cache: None,
            })
        };

        let blend_add = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::SrcAlpha,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Max,
            },
        };
        let blend_premult = wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING;
        let blend_mul = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::Dst,
                dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent::OVER,
        };

        // Ribbon pipeline
        let ribbon_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("vfx_ribbon_bgl"),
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
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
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
            ],
        });
        let ribbon_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("vfx_ribbon_shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/vfx_ribbon.wgsl").into()),
        });
        let ribbon_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("vfx_ribbon_layout"),
            bind_group_layouts: &[&ribbon_bgl],
            push_constant_ranges: &[],
        });
        let ribbon_v_layout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<VfxRibbonVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 0, shader_location: 0 },
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 12, shader_location: 1 },
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x2, offset: 24, shader_location: 2 },
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 32, shader_location: 3 },
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 48, shader_location: 4 },
            ],
        };
        let make_ribbon_pipe = |blend: wgpu::BlendState| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("vfx_ribbon_pipe"),
                layout: Some(&ribbon_layout),
                vertex: wgpu::VertexState {
                    module: &ribbon_shader,
                    entry_point: Some("vs_ribbon"),
                    buffers: &[ribbon_v_layout.clone()],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &ribbon_shader,
                    entry_point: Some("fs_ribbon"),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: hdr_format,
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
                    depth_write_enabled: false,
                    depth_compare: wgpu::CompareFunction::LessEqual,
                    stencil: wgpu::StencilState::default(),
                    bias: wgpu::DepthBiasState::default(),
                }),
                multisample: wgpu::MultisampleState::default(),
                multiview: None,
                cache: None,
            })
        };

        let draw_frame_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("vfx_draw_frame_buf"),
            size: std::mem::size_of::<DrawFrameUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let ribbon_frame_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("vfx_ribbon_frame_buf"),
            size: std::mem::size_of::<RibbonFrameUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let ribbon_vb_cap = 16_384;
        let ribbon_ib_cap = 32_768;
        let ribbon_vb = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("vfx_ribbon_vb"),
            size: (ribbon_vb_cap * std::mem::size_of::<VfxRibbonVertex>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let ribbon_ib = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("vfx_ribbon_ib"),
            size: (ribbon_ib_cap * 4) as u64,
            usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        Self {
            _atlas_tex: atlas_tex,
            atlas_view,
            atlas_samp,
            sim_bgl,
            draw_frame_bgl,
            draw_mat_bgl,
            ribbon_bgl,
            sim_step_pipe,
            _sim_reset_pipe: sim_reset_pipe,
            draw_pipe_add: make_draw_pipe(blend_add),
            draw_pipe_alpha: make_draw_pipe(wgpu::BlendState::ALPHA_BLENDING),
            draw_pipe_premult: make_draw_pipe(blend_premult),
            draw_pipe_mul: make_draw_pipe(blend_mul),
            ribbon_pipe_add: make_ribbon_pipe(blend_add),
            ribbon_pipe_alpha: make_ribbon_pipe(wgpu::BlendState::ALPHA_BLENDING),
            draw_frame_buf,
            ribbon_frame_buf,
            ribbon_vb,
            ribbon_ib,
            ribbon_vb_cap,
            ribbon_ib_cap,
            emitter_slots: Vec::new(),
            cpu_scratch: Vec::with_capacity(2048),
            ribbon_verts: Vec::with_capacity(4096),
            ribbon_inds: Vec::with_capacity(8192),
            ribbon_batches: Vec::new(),
            fallback_depth_view,
            fallback_scene_view,
            cached_draw_frame_bg: None,
            cached_ribbon_bg: None,
        }
    }

    fn ensure_emitter_slots(&mut self, device: &wgpu::Device, needed: usize) {
        while self.emitter_slots.len() < needed {
            let cap = MAX_GPU_PARTICLES_PER_EMITTER;
            let p_bytes = (cap * std::mem::size_of::<VfxParticleGpu>()) as u64;
            let sim_uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("vfx_sim_u"),
                size: std::mem::size_of::<VfxSimUniformGpu>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let pool_buf = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("vfx_pool"),
                size: p_bytes,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let live_buf = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("vfx_live"),
                size: p_bytes,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let indirect_buf = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("vfx_indirect"),
                size: std::mem::size_of::<VfxDrawIndirectArgs>() as u64,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::INDIRECT | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let mat_buf = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("vfx_mat"),
                size: std::mem::size_of::<DrawMatUniform>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });

            let sim_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("vfx_sim_bg"),
                layout: &self.sim_bgl,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: sim_uniform_buf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: pool_buf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 2, resource: live_buf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 3, resource: indirect_buf.as_entire_binding() },
                ],
            });
            let draw_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("vfx_draw_bg"),
                layout: &self.draw_mat_bgl,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: mat_buf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: live_buf.as_entire_binding() },
                ],
            });

            self.emitter_slots.push(EmitterGpuSlot {
                sim_uniform_buf,
                _pool_buf: pool_buf,
                live_buf,
                indirect_buf,
                mat_buf,
                sim_bg,
                draw_bg,
                capacity: cap,
                gpu_seeded: false,
            });
        }
    }

    pub fn system_uses_distortion(sys: &VfxSystem) -> bool {
        if !sys.enabled || !sys.post.distortion_enabled {
            return false;
        }
        sys.effects.iter().filter(|f| f.enabled && !f.muted).any(|fx| {
            fx.emitters.iter().any(|e| e.enabled && !e.muted && (e.material.distortion_strength > 0.001 || e.material.heat_distortion > 0.001))
                || fx.trails.iter().any(|t| t.enabled && t.distortion_strength > 0.001)
        })
    }

    /// Uploads simulation particles & executes GPU compute if requested, builds ribbon geometry,
    /// then renders all transparent VFX layers directly into `hdr_view` with `depth_view` depth fade.
    pub fn prepare_and_record(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        sys: &mut VfxSystem,
        scene: &Scene,
        camera: &CameraState,
        hdr_view: &wgpu::TextureView,
        depth_view: Option<&wgpu::TextureView>,
        scene_copy_view: Option<&wgpu::TextureView>,
        active_w: u32,
        active_h: u32,
        uv_max: [f32; 2],
        use_indirect_compute: bool,
        dt_sim: f32,
        timestamp_writes: Option<wgpu::RenderPassTimestampWrites<'_>>,
    ) -> VfxFrameRenderInfo {
        let mut info = VfxFrameRenderInfo::default();
        if !sys.enabled || sys.effects.is_empty() {
            return info;
        }

        let total_emitters: usize = sys.effects.iter().map(|fx| fx.emitters.len()).sum();
        self.ensure_emitter_slots(device, total_emitters.max(1));

        let aspect = (active_w as f32) / (active_h as f32).max(1.0);
        let view_proj = camera.view_proj(aspect);
        let eye = camera.eye();
        let view_dir = (camera.target - eye).normalize_or(Vec3::NEG_Z);
        let cam_right = view_dir.cross(Vec3::Y).normalize_or(Vec3::X);
        let cam_up = cam_right.cross(view_dir).normalize_or(Vec3::Y);
        let dist_on = Self::system_uses_distortion(sys);
        info.uses_distortion = dist_on;

        let df = DrawFrameUniform {
            view_proj: view_proj.to_cols_array_2d(),
            cam_right: [cam_right.x, cam_right.y, cam_right.z, 0.0],
            cam_up: [cam_up.x, cam_up.y, cam_up.z, 0.0],
            cam_pos: [eye.x, eye.y, eye.z, sys.time],
            vp_params: [0.05, 250.0, active_w as f32, active_h as f32],
            uv_max: [uv_max[0], uv_max[1], if dist_on { 1.0 } else { 0.0 }, 0.0],
        };
        queue.write_buffer(&self.draw_frame_buf, 0, bytemuck::bytes_of(&df));

        let depth_ptr = depth_view.map_or(0, |v| v as *const _ as usize);
        let sc_ptr = scene_copy_view.map_or(0, |v| v as *const _ as usize);
        let dv = depth_view.unwrap_or(&self.fallback_depth_view);
        let sv = scene_copy_view.unwrap_or(&self.fallback_scene_view);

        if self.cached_draw_frame_bg.as_ref().map_or(true, |c| c.0 != depth_ptr || c.1 != sc_ptr) {
            let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("vfx_draw_frame_bg"),
                layout: &self.draw_frame_bgl,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: self.draw_frame_buf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&self.atlas_view) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.atlas_samp) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(dv) },
                    wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(sv) },
                ],
            });
            self.cached_draw_frame_bg = Some((depth_ptr, sc_ptr, bg));
        }
        if self.cached_ribbon_bg.as_ref().map_or(true, |c| c.0 != depth_ptr || c.1 != sc_ptr) {
            let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("vfx_ribbon_bg"),
                layout: &self.ribbon_bgl,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: self.ribbon_frame_buf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&self.atlas_view) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.atlas_samp) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(dv) },
                    wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(sv) },
                ],
            });
            self.cached_ribbon_bg = Some((depth_ptr, sc_ptr, bg));
        }

        // Upload active emitters + run GPU compute indirect compaction OR deterministic CPU fallback buffer upload
        let any_solo = sys.effects.iter().any(|e| e.solo);
        let mut draw_items: Vec<(usize, VfxBlendMode, u32)> = Vec::new();
        let mut compute_slots: Vec<(usize, u32)> = Vec::new();
        let mut slot_cursor = 0usize;
        let gpu_compute_runs = use_indirect_compute && sys.effects.iter().any(|f| f.enabled && !f.muted && f.use_gpu_compute);
        let mut used_compute = false;
        info.uses_distortion = dist_on;

        for fx in &mut sys.effects {
            let active = fx.enabled && !fx.muted && (!any_solo || fx.solo) && !fx.suspended_hidden;
            if !active {
                continue;
            }
            let e_solo = fx.emitters.iter().any(|e| e.solo);
            for (ei, e) in fx.emitters.iter().enumerate() {
                if !e.enabled || e.muted || (e_solo && !e.solo) {
                    continue;
                }
                let s_idx = slot_cursor;
                slot_cursor += 1;
                let slot = &mut self.emitter_slots[s_idx];

                let mat = fx.material_override.as_ref().unwrap_or(&e.material);
                let dm = DrawMatUniform {
                    mat0: [
                        mat.texture.tile_index() as f32,
                        mat.emissive_hdr * fx.intensity,
                        mat.soft_particle_fade.max(0.05),
                        mat.stretch_factor,
                    ],
                    mat1: [
                        match mat.render_mode {
                            VfxRenderMode::Billboard => 0.0,
                            VfxRenderMode::StretchedBillboard => 1.0,
                            VfxRenderMode::MeshSphere => 2.0,
                            VfxRenderMode::MeshShard => 3.0,
                            VfxRenderMode::MeshRing => 4.0,
                            _ => 0.0,
                        },
                        mat.dissolve_amount,
                        mat.fresnel_power,
                        mat.unlit_cel_steps as f32,
                    ],
                    mat2: [
                        mat.distortion_strength.max(mat.heat_distortion),
                        mat.uv_scroll[0],
                        mat.uv_scroll[1],
                        if mat.gradient_map_enabled { 1.0 } else { 0.0 },
                    ],
                    mat3: [
                        mat.flipbook_cols.max(1) as f32,
                        mat.flipbook_rows.max(1) as f32,
                        mat.flipbook_fps,
                        mat.rim_strength,
                    ],
                    color_primary: mat.color_primary,
                    color_secondary: mat.color_secondary,
                };
                queue.write_buffer(&slot.mat_buf, 0, bytemuck::bytes_of(&dm));

                let shape_id = e.shape.shape_id();
                let run_gpu_sim_only = gpu_compute_runs && fx.use_gpu_compute && sys.playing && e.max_particles >= 2000 && shape_id <= 7;
                if run_gpu_sim_only {
                    let cap = (e.max_particles as usize).min(slot.capacity).min(sys.quality.max_total_particles());
                    let wmat = resolve_attachment_transform(scene, &e.attach_target, e.local_offset);
                    let (r1, r2, box_e, cone_r) = match &e.shape {
                        crate::emitter::EmissionShape::Sphere { radius, .. }
                        | crate::emitter::EmissionShape::Hemisphere { radius }
                        | crate::emitter::EmissionShape::Circle { radius } => (*radius, 0.0, [0.5, 0.5, 0.5], 0.4),
                        crate::emitter::EmissionShape::Cone { angle_deg, radius } => (*radius, 0.0, [0.5, 0.5, 0.5], angle_deg.to_radians()),
                        crate::emitter::EmissionShape::Box { extents } => (0.5, 0.0, *extents, 0.4),
                        crate::emitter::EmissionShape::Ring { inner_radius, outer_radius } => (*inner_radius, *outer_radius, [0.5, 0.5, 0.5], 0.4),
                        crate::emitter::EmissionShape::Cylinder { radius, height } => (*radius, *height, [0.5, 0.5, 0.5], 0.4),
                        _ => (0.5, 0.5, [0.5, 0.5, 0.5], 0.4),
                    };
                    let s_lut = e.size_over_life.bake_lut8();
                    let o_lut = e.opacity_over_life.bake_lut8();
                    let v_lut = e.velocity_over_life.bake_lut8();
                    let su = VfxSimUniformGpu {
                        emitter_model: wmat.to_cols_array_2d(),
                        params0: [dt_sim.clamp(0.0, 0.05), sys.time, e.spawn_rate * fx.intensity, cap as f32],
                        params1: [shape_id as f32, r1, r2, fx.seed as f32],
                        box_extents: [box_e[0], box_e[1], box_e[2], cone_r],
                        vel_params: [e.velocity_dir[0], e.velocity_dir[1], e.velocity_dir[2], e.speed[0]],
                        vel_range: [e.speed[1], e.lifetime[0], e.lifetime[1], e.drag],
                        gravity_acc: [e.gravity[0] + e.acceleration[0], e.gravity[1] + e.acceleration[1], e.gravity[2] + e.acceleration[2], e.turbulence_strength],
                        noise_vort: [e.turbulence_freq, e.curl_noise_strength, e.curl_noise_scale, e.vortex_strength],
                        vortex_axis: [e.vortex_axis[0], e.vortex_axis[1], e.vortex_axis[2], e.vortex_pull],
                        attractor: [e.attractor_pos[0], e.attractor_pos[1], e.attractor_pos[2], e.attractor_strength],
                        collision: [f32::from(e.collision_enabled), e.collision_y, e.collision_bounce, e.size_range[0]],
                        size_rot: [e.size_range[1], e.rotation_init_deg[0].to_radians(), e.rotation_init_deg[1].to_radians(), e.rotation_speed_deg[0].to_radians()],
                        flip_info: [1.0, mat.flipbook_fps, e.vector_field_strength, e.radial_speed],
                        vec_field: [e.vector_field_dir[0], e.vector_field_dir[1], e.vector_field_dir[2], if slot.gpu_seeded { 0.0 } else { 1.0 }],
                        size_lut: [[s_lut[0], s_lut[1], s_lut[2], s_lut[3]], [s_lut[4], s_lut[5], s_lut[6], s_lut[7]]],
                        opacity_lut: [[o_lut[0], o_lut[1], o_lut[2], o_lut[3]], [o_lut[4], o_lut[5], o_lut[6], o_lut[7]]],
                        vel_lut: [[v_lut[0], v_lut[1], v_lut[2], v_lut[3]], [v_lut[4], v_lut[5], v_lut[6], v_lut[7]]],
                        color_lut: e.color_over_life.bake_lut8(),
                    };
                    queue.write_buffer(&slot.sim_uniform_buf, 0, bytemuck::bytes_of(&su));
                    let zero_ind = VfxDrawIndirectArgs { vertex_count: 6, instance_count: 0, first_vertex: 0, first_instance: 0 };
                    queue.write_buffer(&slot.indirect_buf, 0, bytemuck::bytes_of(&zero_ind));
                    slot.gpu_seeded = true;
                    used_compute = true;
                    info.live_particles += (cap / 2).max(1);
                    compute_slots.push((s_idx, ((cap as u32) + 63) / 64));
                    draw_items.push((s_idx, mat.blend, cap as u32));
                } else {
                    fx.sim.fill_gpu_particles(ei, &mut self.cpu_scratch);
                    let count = self.cpu_scratch.len().min(slot.capacity);
                    if count > 0 {
                        queue.write_buffer(&slot.live_buf, 0, bytemuck::cast_slice(&self.cpu_scratch[..count]));
                        info.live_particles += count;
                        let ind = VfxDrawIndirectArgs {
                            vertex_count: 6,
                            instance_count: count as u32,
                            first_vertex: 0,
                            first_instance: 0,
                        };
                        queue.write_buffer(&slot.indirect_buf, 0, bytemuck::bytes_of(&ind));
                        draw_items.push((s_idx, mat.blend, count as u32));
                    }
                }
            }
        }
        info.gpu_compute_used = used_compute;
        sys.gpu_compute_active = used_compute;

        if !compute_slots.is_empty() {
            let mut cp = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("vfx_compute_sim"),
                timestamp_writes: None,
            });
            cp.set_pipeline(&self.sim_step_pipe);
            for &(s_idx, wg) in &compute_slots {
                cp.set_bind_group(0, &self.emitter_slots[s_idx].sim_bg, &[]);
                cp.dispatch_workgroups(wg.max(1), 1, 1);
            }
        }

        // Build all procedural ribbons, lightning bolts, portals, magic circles, shockwaves & afterimages
        self.ribbon_verts.clear();
        self.ribbon_inds.clear();
        self.ribbon_batches.clear();
        for fx in &mut sys.effects {
            let active = fx.enabled && !fx.muted && (!any_solo || fx.solo) && !fx.suspended_hidden;
            if !active {
                continue;
            }
            if fx.trail_runtimes.len() != fx.trails.len() {
                fx.sync_runtimes();
            }
            for (tr, rt) in fx.trails.iter().zip(&mut fx.trail_runtimes) {
                if !tr.enabled {
                    continue;
                }
                let anchor_m = resolve_attachment_transform(scene, &tr.attach_target, [0.0; 3]);
                let anchor_w = anchor_m.transform_point3(Vec3::ZERO);
                let end_w = tr.end_target.as_ref().map(|et| {
                    resolve_attachment_transform(scene, et, tr.end_offset).transform_point3(Vec3::ZERO)
                });
                let start_v = self.ribbon_verts.len();
                let start_i = self.ribbon_inds.len() as u32;
                let gs = fx.global_scale.max(0.1);
                let mut tr_scaled = tr.clone();
                tr_scaled.width *= gs;
                tr_scaled.radius *= gs;
                tr_scaled.length *= gs;
                tr_scaled.noise_amp *= gs;
                tr_scaled.local_offset = [
                    tr.local_offset[0] * gs,
                    tr.local_offset[1] * gs,
                    tr.local_offset[2] * gs,
                ];
                tr_scaled.end_offset = [
                    tr.end_offset[0] * gs,
                    tr.end_offset[1] * gs,
                    tr.end_offset[2] * gs,
                ];
                tr_scaled.emissive_hdr *= fx.intensity;
                build_ribbon_mesh(
                    &tr_scaled,
                    rt,
                    anchor_w,
                    end_w,
                    eye,
                    sys.time,
                    fx.seed,
                    &mut self.ribbon_verts,
                    &mut self.ribbon_inds,
                );
                let tile_f = tr.texture.tile_index() as f32;
                for v in &mut self.ribbon_verts[start_v..] {
                    v.aux[1] = tile_f;
                }
                let idx_cnt = (self.ribbon_inds.len() as u32) - start_i;
                if idx_cnt > 0 {
                    self.ribbon_batches.push((start_i, idx_cnt, tr.texture.tile_index(), tr.blend));
                }
            }

            // Render Afterimage clone silhouette quads cleanly into HDR
            for ghost in &fx.afterimages {
                let f = (1.0 - ghost.age / ghost.lifetime.max(0.05)).clamp(0.0, 1.0);
                let p = Vec3::from_array(ghost.pos);
                let hw = ghost.scale[0] * 0.5;
                let hh = ghost.scale[1] * 0.5;
                let start_v = self.ribbon_verts.len() as u32;
                let start_i = self.ribbon_inds.len() as u32;
                let col = [ghost.color[0], ghost.color[1], ghost.color[2], ghost.color[3] * f];
                let tile_f = VfxTextureKind::SoftGlow.tile_index() as f32;
                for (dx, dy, u, v) in [(-hw, -hh, 0.0, 1.0), (hw, -hh, 1.0, 1.0), (hw, hh, 1.0, 0.0), (-hw, hh, 0.0, 0.0)] {
                    let wp = p + cam_right * dx + cam_up * dy;
                    self.ribbon_verts.push(VfxRibbonVertex {
                        pos: wp.to_array(),
                        normal: view_dir.to_array(),
                        uv: [u, v],
                        color: col,
                        aux: [1.0 - f, tile_f, 0.0, 1.8 * fx.intensity],
                    });
                }
                self.ribbon_inds.extend_from_slice(&[start_v, start_v + 1, start_v + 2, start_v, start_v + 2, start_v + 3]);
                self.ribbon_batches.push((start_i, 6, VfxTextureKind::SoftGlow.tile_index(), VfxBlendMode::Additive));
            }
        }

        if !self.ribbon_verts.is_empty() && !self.ribbon_inds.is_empty() {
            if self.ribbon_verts.len() > self.ribbon_vb_cap {
                self.ribbon_vb_cap = self.ribbon_verts.len().next_power_of_two();
                self.ribbon_vb = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("vfx_ribbon_vb"),
                    size: (self.ribbon_vb_cap * std::mem::size_of::<VfxRibbonVertex>()) as u64,
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
            }
            if self.ribbon_inds.len() > self.ribbon_ib_cap {
                self.ribbon_ib_cap = self.ribbon_inds.len().next_power_of_two();
                self.ribbon_ib = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("vfx_ribbon_ib"),
                    size: (self.ribbon_ib_cap * 4) as u64,
                    usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
            }
            queue.write_buffer(&self.ribbon_vb, 0, bytemuck::cast_slice(&self.ribbon_verts));
            queue.write_buffer(&self.ribbon_ib, 0, bytemuck::cast_slice(&self.ribbon_inds));
        }

        if draw_items.is_empty() && self.ribbon_batches.is_empty() {
            return info;
        }

        if !self.ribbon_batches.is_empty() {
            let rf = RibbonFrameUniform {
                view_proj: view_proj.to_cols_array_2d(),
                cam_pos: [eye.x, eye.y, eye.z, sys.time],
                vp_params: [0.05, 250.0, active_w as f32, active_h as f32],
                uv_max: [uv_max[0], uv_max[1], if dist_on { 1.0 } else { 0.0 }, 0.0],
            };
            queue.write_buffer(&self.ribbon_frame_buf, 0, bytemuck::bytes_of(&rf));
        }

        // Single HDR VFX RenderPass (sorted: Alpha ribbons -> Alpha particles -> Additive ribbons -> Additive particles)
        let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("vfx_hdr_pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: hdr_view,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: depth_view.map(|dv| wgpu::RenderPassDepthStencilAttachment {
                view: dv,
                depth_ops: None,
                stencil_ops: None,
            }),
            timestamp_writes,
            occlusion_query_set: None,
        });
        rp.set_viewport(0.0, 0.0, active_w as f32, active_h as f32, 0.0, 1.0);
        rp.set_scissor_rect(0, 0, active_w, active_h);

        // Draw ribbons first (grouped by blend: Alpha before Additive)
        if !self.ribbon_batches.is_empty() {
            if let Some((_, _, rbg)) = &self.cached_ribbon_bg {
                for &pass_add in &[false, true] {
                    rp.set_pipeline(if pass_add { &self.ribbon_pipe_add } else { &self.ribbon_pipe_alpha });
                    rp.set_bind_group(0, rbg, &[]);
                    rp.set_vertex_buffer(0, self.ribbon_vb.slice(..));
                    rp.set_index_buffer(self.ribbon_ib.slice(..), wgpu::IndexFormat::Uint32);
                    for &(first_i, cnt_i, _tile, blend) in &self.ribbon_batches {
                        let is_add = matches!(blend, VfxBlendMode::Additive | VfxBlendMode::Premultiplied);
                        if is_add != pass_add {
                            continue;
                        }
                        rp.draw_indexed(first_i..(first_i + cnt_i), 0, 0..1);
                        info.draw_calls += 1;
                    }
                }
            }
        }

        // Draw particles sorted by blend mode (Alpha -> Multiplicative -> Premultiplied -> Additive)
        if let Some((_, _, fbg)) = &self.cached_draw_frame_bg {
            for &blend_pass in &[
                VfxBlendMode::Alpha,
                VfxBlendMode::Multiplicative,
                VfxBlendMode::Premultiplied,
                VfxBlendMode::Additive,
            ] {
                let pipe = match blend_pass {
                    VfxBlendMode::Alpha => &self.draw_pipe_alpha,
                    VfxBlendMode::Additive => &self.draw_pipe_add,
                    VfxBlendMode::Premultiplied => &self.draw_pipe_premult,
                    VfxBlendMode::Multiplicative => &self.draw_pipe_mul,
                };
                rp.set_pipeline(pipe);
                rp.set_bind_group(0, fbg, &[]);
                for &(s_idx, b, _cnt) in &draw_items {
                    if b != blend_pass {
                        continue;
                    }
                    let slot = &self.emitter_slots[s_idx];
                    rp.set_bind_group(1, &slot.draw_bg, &[]);
                    if use_indirect_compute {
                        rp.draw_indirect(&slot.indirect_buf, 0);
                    } else {
                        rp.draw(0..6, 0.._cnt);
                    }
                    info.draw_calls += 1;
                }
            }
        }

        let _ = VfxRibbonKind::EnergyRibbon;
        info
    }
}
