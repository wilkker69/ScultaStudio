use sculta_core::{CameraState, Scene, ViewPreset};
use sculta_vfx::{
    ColorGradient, EmissionShape, VfxAttachTarget, VfxBlendMode, VfxEffectInstance, VfxEmitter,
    VfxMaterial, VfxPreset, VfxRenderMode, VfxRenderer, VfxSystem, VfxTextureKind,
};
use std::future::Future;
use std::task::{Context, Poll, RawWaker, RawWakerVTable, Waker};

fn block_on<F: Future>(mut fut: F) -> F::Output {
    fn no_op(_: *const ()) {}
    fn clone(p: *const ()) -> RawWaker { RawWaker::new(p, &VTABLE) }
    static VTABLE: RawWakerVTable = RawWakerVTable::new(clone, no_op, no_op, no_op);
    let waker = unsafe { Waker::from_raw(RawWaker::new(std::ptr::null(), &VTABLE)) };
    let mut cx = Context::from_waker(&waker);
    let mut fut = unsafe { std::pin::Pin::new_unchecked(&mut fut) };
    loop {
        match fut.as_mut().poll(&mut cx) {
            Poll::Ready(v) => return v,
            Poll::Pending => std::thread::yield_now(),
        }
    }
}

fn render_and_count(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    vfx_renderer: &mut VfxRenderer,
    sys: &mut VfxSystem,
    scene: &Scene,
    cam: &CameraState,
) -> usize {
    let w = 256u32;
    let h = 256u32;
    let hdr_format = wgpu::TextureFormat::Rgba16Float;
    let hdr_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("t_hdr"),
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2,
        format: hdr_format, usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC, view_formats: &[],
    });
    let hdr_view = hdr_tex.create_view(&Default::default());
    let depth_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("t_depth"),
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Depth32Float, usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING, view_formats: &[],
    });
    let depth_view = depth_tex.create_view(&Default::default());

    let mut enc = device.create_command_encoder(&Default::default());
    {
        let _cp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("clr"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &hdr_view, resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &depth_view,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
    }
    let _ = vfx_renderer.prepare_and_record(
        device, queue, &mut enc, sys, scene, cam,
        &hdr_view, Some(&depth_view), None, w, h, [1.0, 1.0], false, 1.0 / 30.0, None,
    );
    let bpr = ((w * 8 + 255) / 256) * 256;
    let stg = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("stg"), size: (bpr * h) as u64,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false,
    });
    enc.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo { texture: &hdr_tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        wgpu::TexelCopyBufferInfo { buffer: &stg, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(bpr), rows_per_image: Some(h) } },
        wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
    );
    queue.submit(Some(enc.finish()));
    let sl = stg.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    sl.map_async(wgpu::MapMode::Read, move |r| { let _ = tx.send(r); });
    device.poll(wgpu::Maintain::Wait);
    rx.recv().unwrap().unwrap();
    let data = sl.get_mapped_range();
    let mut nonzero = 0usize;
    let mut center = [0.0f32; 4];
    for y in 0..h as usize {
        for x in 0..w as usize {
            let off = y * bpr as usize + x * 8;
            if x == (w / 2) as usize && y == (h / 2) as usize {
                let to_f = |lo: u8, hi: u8| -> f32 {
                    let bits = u16::from_le_bytes([lo, hi]);
                    let s = ((bits >> 15) & 1) as i32;
                    let e = ((bits >> 10) & 0x1f) as i32;
                    let m = (bits & 0x3ff) as i32;
                    if e == 0 { 0.0 } else {
                        let val = (1.0 + (m as f32) / 1024.0) * 2.0f32.powi(e - 15);
                        if s == 1 { -val } else { val }
                    }
                };
                center = [to_f(data[off], data[off+1]), to_f(data[off+2], data[off+3]), to_f(data[off+4], data[off+5]), to_f(data[off+6], data[off+7])];
            }
            if data[off] != 0 || data[off + 1] != 0 || data[off + 2] != 0 || data[off + 3] != 0 {
                nonzero += 1;
            }
        }
    }
    println!("  center_px={:?}", center);
    drop(data);
    stg.unmap();
    nonzero
}

#[test]
fn gpu_particle_draw_sanity() {
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
        backends: wgpu::Backends::DX12 | wgpu::Backends::VULKAN,
        ..Default::default()
    });
    let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).unwrap();
    let (device, queue) = block_on(adapter.request_device(&wgpu::DeviceDescriptor::default(), None)).unwrap();
    let mut vfx_renderer = VfxRenderer::new(&device, &queue, wgpu::TextureFormat::Rgba16Float);

    let mut sys = VfxSystem::default();
    let scene = Scene::default();
    let mut fx = VfxEffectInstance::from_preset(1, Some("Test".into()), VfxPreset::CosmicEnergy, VfxAttachTarget::Global, 42);
    fx.trails.clear();
    fx.emitters = vec![VfxEmitter {
        name: "Center".into(),
        shape: EmissionShape::Point,
        local_offset: [0.0, 0.0, 0.0],
        spawn_rate: 120.0,
        max_particles: 64,
        size_range: [2.2, 2.2],
        speed: [0.0, 0.0],
        radial_speed: 0.0,
        vortex_strength: 0.0,
        curl_noise_strength: 0.0,
        turbulence_strength: 0.0,
        acceleration: [0.0, 0.0, 0.0],
        color_over_life: ColorGradient::from_two([1.0, 0.2, 0.1, 1.0], [1.0, 0.2, 0.1, 1.0]),
        material: VfxMaterial {
            blend: VfxBlendMode::Additive,
            render_mode: VfxRenderMode::Billboard,
            texture: VfxTextureKind::SoftGlow,
            emissive_hdr: 3.0,
            ..Default::default()
        },
        ..Default::default()
    }];
    fx.sync_runtimes();
    sys.effects.push(fx);
    for _ in 0..10 { sys.step(1.0 / 30.0, &scene, None); }

    let mut cam0 = CameraState::default();
    cam0.target = glam::Vec3::ZERO;
    cam0.distance = 4.0;
    cam0.yaw = 0.0;
    cam0.pitch = 0.0;
    let cnt_a = render_and_count(&device, &queue, &mut vfx_renderer, &mut sys, &scene, &cam0);
    println!("A (BigCenterDot cam0): nonzero={cnt_a}");
    assert!(cnt_a > 5000);

    let mut cam_iso = CameraState::default();
    cam_iso.apply_preset(ViewPreset::Iso);
    cam_iso.distance = 9.8;
    let cnt_b = render_and_count(&device, &queue, &mut vfx_renderer, &mut sys, &scene, &cam_iso);
    println!("B (BigCenterDot cam_iso): nonzero={cnt_b}");
    assert!(cnt_b > 500);

    // Switch texture to CosmicStar
    sys.effects[0].emitters[0].material.texture = VfxTextureKind::CosmicStar;
    let cnt_c = render_and_count(&device, &queue, &mut vfx_renderer, &mut sys, &scene, &cam_iso);
    println!("C (CosmicStar cam_iso): nonzero={cnt_c}");
    assert!(cnt_c > 500);

    // Switch texture to AnimeSpark
    sys.effects[0].emitters[0].material.texture = VfxTextureKind::AnimeSpark;
    let cnt_d = render_and_count(&device, &queue, &mut vfx_renderer, &mut sys, &scene, &cam_iso);
    println!("D (AnimeSpark cam_iso): nonzero={cnt_d}");
    assert!(cnt_d > 500);
}
