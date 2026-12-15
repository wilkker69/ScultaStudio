use sculta_vfx::{
    load_scultafx, save_scultafx, ColorGradient, EmissionShape, ScultaFxFile, VfxAttachTarget,
    VfxBlendMode, VfxEffectInstance, VfxEmitter, VfxEvent, VfxEventKind, VfxMaterial, VfxPostSettings,
    VfxPreset, VfxQualityTier, VfxRenderMode, VfxRibbonKind, VfxSystem, VfxTextureKind,
    VfxTrailConfig,
};
use std::path::Path;

fn build_demo01_vacasaturno() -> ScultaFxFile {
    let mut sys = VfxSystem::default();
    sys.quality = VfxQualityTier::Equilibrado;
    sys.post = VfxPostSettings {
        bloom_enabled: true,
        bloom_intensity: 0.36,
        bloom_threshold: 0.95,
        bloom_soft_knee: 0.4,
        bloom_half_res: true,
        exposure: 1.02,
        contrast: 1.05,
        saturation: 1.12,
        temperature: -0.04,
        vignette_intensity: 0.14,
        chromatic_aberration: 0.0012,
        motion_blur_strength: 0.0,
        distortion_enabled: true,
        tonemap_enabled: true,
    };

    // 1. Energia cosmica nos aneis + brilho atmosferico + particulas estelares orbitando
    let mut fx_rings = VfxEffectInstance::from_preset(
        1,
        Some("Energia Cosmica dos Aneis".to_string()),
        VfxPreset::CosmicEnergy,
        VfxAttachTarget::Global,
        101,
    );
    fx_rings.intensity = 1.15;
    fx_rings.global_scale = 1.65;
    if let Some(e0) = fx_rings.emitters.get_mut(0) {
        e0.name = "Particulas Estelares em Orbita".to_string();
        e0.shape = EmissionShape::Ring { inner_radius: 1.25, outer_radius: 1.85 };
        e0.local_offset = [0.0, 1.55, 0.0];
        e0.spawn_rate = 68.0;
        e0.max_particles = 500;
        e0.size_range = [0.07, 0.14];
        e0.vortex_strength = 2.4;
        e0.vortex_pull = 0.22;
        e0.material.emissive_hdr = 1.85;
        e0.material.texture = VfxTextureKind::CosmicStar;
        e0.color_over_life = ColorGradient::from_stops(vec![
            (0.0, [0.45, 0.90, 1.0, 0.0]),
            (0.22, [0.55, 0.82, 1.0, 1.0]),
            (0.68, [0.86, 0.42, 1.0, 0.95]),
            (1.0, [0.25, 0.12, 0.72, 0.0]),
        ]);
    }
    if let Some(e1) = fx_rings.emitters.get_mut(1) {
        e1.local_offset = [0.0, 1.55, 0.0];
        e1.shape = EmissionShape::Ring { inner_radius: 1.05, outer_radius: 1.65 };
        e1.spawn_rate = 20.0;
        e1.size_range = [0.14, 0.24];
        e1.material.emissive_hdr = 1.35;
    }
    // Atmospheric glow emitter layer
    let mut glow_em = VfxEmitter::default();
    glow_em.name = "Brilho Atmosferico Planetario".to_string();
    glow_em.shape = EmissionShape::Sphere { radius: 0.92, shell_only: true };
    glow_em.local_offset = [0.0, 1.55, 0.0];
    glow_em.spawn_rate = 12.0;
    glow_em.max_particles = 60;
    glow_em.lifetime = [1.4, 2.5];
    glow_em.size_range = [0.35, 0.58];
    glow_em.vortex_strength = 0.4;
    glow_em.color_over_life = ColorGradient::from_two([0.28, 0.70, 1.0, 0.18], [0.55, 0.25, 0.98, 0.0]);
    glow_em.material = VfxMaterial {
        blend: VfxBlendMode::Additive,
        render_mode: VfxRenderMode::Billboard,
        texture: VfxTextureKind::SoftGlow,
        emissive_hdr: 1.15,
        soft_particle_fade: 0.4,
        ..Default::default()
    };
    fx_rings.emitters.push(glow_em);
    for tr in &mut fx_rings.trails {
        tr.local_offset = [0.0, 1.55, 0.0];
        tr.radius = 1.22;
        tr.width = 0.05;
        tr.emissive_hdr = 1.65;
    }
    fx_rings.sync_runtimes();
    sys.effects.push(fx_rings);

    // 2. Fragmentos flutuando no anel
    let mut fx_frags = VfxEffectInstance::from_preset(
        2,
        Some("Fragmentos Orbitais Flutuantes".to_string()),
        VfxPreset::FloatingFragments,
        VfxAttachTarget::Global,
        202,
    );
    fx_frags.intensity = 1.15;
    fx_frags.global_scale = 1.65;
    for e in &mut fx_frags.emitters {
        e.shape = EmissionShape::Ring { inner_radius: 1.12, outer_radius: 1.72 };
        e.local_offset = [0.0, 1.55, 0.0];
        e.vortex_strength = 1.35;
        e.size_range = [0.08, 0.14];
        e.max_particles = 140;
        e.spawn_rate = 22.0;
        e.material.emissive_hdr = 1.55;
    }
    sys.effects.push(fx_frags);

    // 3. Portal espacial ao fundo (posicionado atras sem estourar o rosto)
    let mut fx_portal = VfxEffectInstance::from_preset(
        3,
        Some("Portal Espacial ao Fundo".to_string()),
        VfxPreset::DimensionalPortal,
        VfxAttachTarget::Global,
        303,
    );
    fx_portal.intensity = 1.05;
    fx_portal.global_scale = 1.15;
    for e in &mut fx_portal.emitters {
        e.local_offset = [0.0, 1.85, -3.4];
        e.size_range = [0.08, 0.16];
        e.spawn_rate = 65.0;
        e.max_particles = 320;
        e.material.emissive_hdr = 1.55;
    }
    for tr in &mut fx_portal.trails {
        tr.local_offset = [0.0, 1.85, -3.4];
        tr.radius = 1.25;
        tr.width = 0.14;
        tr.emissive_hdr = 1.45;
    }
    sys.effects.push(fx_portal);
    sys.next_id = 4;

    ScultaFxFile::from_system(
        "Demo 01 - VacaSaturno Cosmica",
        Some("VacaSaturno/VacaSaturno.glb".to_string()),
        &sys,
    )
}

fn build_demo02_brasa() -> ScultaFxFile {
    let mut sys = VfxSystem::default();
    sys.quality = VfxQualityTier::Equilibrado;
    sys.post.bloom_enabled = true;
    sys.post.bloom_intensity = 0.54;

    // 1. Aura energetica + particulas ascendentes sincronizada ao personagem
    let mut fx_aura = VfxEffectInstance::from_preset(
        1,
        Some("Aura Energetica Brasa".to_string()),
        VfxPreset::GoldenAscendingAura,
        VfxAttachTarget::Global,
        404,
    );
    fx_aura.intensity = 1.8;
    fx_aura.global_scale = 2.1;
    fx_aura.timeline.sync_with_scene_anim = true;
    for (ei, e) in fx_aura.emitters.iter_mut().enumerate() {
        e.local_offset = [0.0, 0.85, 0.0];
        e.shape = EmissionShape::Cylinder { radius: 0.72, height: 1.5 };
        e.size_range = if ei == 0 { [0.16, 0.34] } else { [0.10, 0.22] };
        e.material.emissive_hdr = 3.2;
        e.material.texture = if ei == 0 { VfxTextureKind::StylizedFlame } else { VfxTextureKind::AnimeSpark };
        e.color_over_life = ColorGradient::from_stops(vec![
            (0.0, [1.0, 0.88, 0.28, 0.98]),
            (0.45, [1.0, 0.42, 0.08, 0.95]),
            (1.0, [0.85, 0.10, 0.02, 0.0]),
        ]);
        e.max_particles = 750;
        e.spawn_rate = 145.0;
    }
    fx_aura.timeline.events.push(VfxEvent {
        time: 0.45,
        kind: VfxEventKind::FootstepDust,
        label: "Passo Poeira".to_string(),
        emitter_index: Some(0),
        burst_count: 55,
        trigger_shockwave: false,
        duration: 0.45,
        target_override: Some(VfxAttachTarget::Feet),
    });
    sys.effects.push(fx_aura);

    // 2. Eletricidade procedural + Rastros sincronizados nas maos
    let mut fx_elec = VfxEffectInstance::from_preset(
        2,
        Some("Raios & Rastros das Maos".to_string()),
        VfxPreset::ProceduralElectricity,
        VfxAttachTarget::Global,
        505,
    );
    fx_elec.intensity = 1.75;
    fx_elec.global_scale = 1.65;
    fx_elec.timeline.sync_with_scene_anim = true;
    for e in &mut fx_elec.emitters {
        e.local_offset = [0.0, 1.15, 0.0];
        e.size_range = [0.12, 0.24];
        e.material.emissive_hdr = 3.2;
    }
    for tr in &mut fx_elec.trails {
        tr.local_offset = [0.0, 1.15, 0.0];
        tr.radius = 1.0;
        tr.width = 0.08;
        tr.emissive_hdr = 3.0;
    }
    fx_elec.trails.push(VfxTrailConfig {
        name: "Rastro Mao Direita".to_string(),
        enabled: true,
        kind: VfxRibbonKind::MotionTrail,
        attach_target: VfxAttachTarget::HandRight,
        width: 0.14,
        length: 1.3,
        duration: 0.5,
        emissive_hdr: 3.0,
        color_gradient: ColorGradient::from_two([1.0, 0.65, 0.2, 1.0], [1.0, 0.2, 0.05, 0.0]),
        blend: VfxBlendMode::Additive,
        texture: VfxTextureKind::SlashArc,
        ..Default::default()
    });
    fx_elec.trails.push(VfxTrailConfig {
        name: "Rastro Mao Esquerda".to_string(),
        enabled: true,
        kind: VfxRibbonKind::MotionTrail,
        attach_target: VfxAttachTarget::HandLeft,
        width: 0.14,
        length: 1.3,
        duration: 0.5,
        emissive_hdr: 3.0,
        color_gradient: ColorGradient::from_two([0.45, 0.85, 1.0, 1.0], [0.15, 0.35, 1.0, 0.0]),
        blend: VfxBlendMode::Additive,
        texture: VfxTextureKind::SlashArc,
        ..Default::default()
    });
    fx_elec.sync_runtimes();
    sys.effects.push(fx_elec);

    // 3. Onda de choque sincronizada com timeline
    let mut fx_shock = VfxEffectInstance::from_preset(
        3,
        Some("Onda de Choque Impacto".to_string()),
        VfxPreset::Shockwave,
        VfxAttachTarget::Feet,
        606,
    );
    fx_shock.intensity = 1.6;
    fx_shock.global_scale = 1.75;
    fx_shock.timeline.sync_with_scene_anim = true;
    for e in &mut fx_shock.emitters {
        e.size_range = [0.14, 0.28];
        e.material.emissive_hdr = 3.0;
    }
    for tr in &mut fx_shock.trails {
        tr.color_gradient = ColorGradient::from_two([1.0, 0.72, 0.22, 1.0], [1.0, 0.35, 0.05, 0.0]);
        tr.emissive_hdr = 2.6;
    }
    fx_shock.timeline.events.push(VfxEvent {
        time: 1.1,
        kind: VfxEventKind::ShockwaveTrigger,
        label: "Impacto Choque".to_string(),
        emitter_index: Some(0),
        burst_count: 110,
        trigger_shockwave: true,
        duration: 0.9,
        target_override: Some(VfxAttachTarget::Feet),
    });
    sys.effects.push(fx_shock);
    sys.next_id = 4;

    ScultaFxFile::from_system(
        "Demo 02 - BrasaMovimento Anime VFX",
        Some("Roblox/EstilosAnime/Atelie/GLB/BrasaMovimento.glb".to_string()),
        &sys,
    )
}

fn build_demo03_chale() -> ScultaFxFile {
    let mut sys = VfxSystem::default();
    sys.quality = VfxQualityTier::Equilibrado;
    sys.post.bloom_enabled = true;
    sys.post.bloom_intensity = 0.42;

    // 1. Fumaca animada na chamine (offset em escala mundial exata da chamine)
    let mut fx_smoke = VfxEffectInstance::from_preset(
        1,
        Some("Fumaca da Chamine".to_string()),
        VfxPreset::AnimatedSmoke,
        VfxAttachTarget::Global,
        707,
    );
    fx_smoke.global_scale = 1.0;
    for e in &mut fx_smoke.emitters {
        e.local_offset = [1.35, 3.65, -0.45];
        e.max_particles = 280;
        e.spawn_rate = 24.0;
        e.size_range = [0.32, 0.68];
        e.velocity_dir = [0.22, 1.0, 0.1];
    }
    sys.effects.push(fx_smoke);

    // 2. Folhas ao vento em escala do chale
    let mut fx_leaves = VfxEffectInstance::from_preset(
        2,
        Some("Folhas ao Vento".to_string()),
        VfxPreset::WindLeaves,
        VfxAttachTarget::Global,
        808,
    );
    fx_leaves.global_scale = 2.2;
    for e in &mut fx_leaves.emitters {
        e.local_offset = [0.0, 1.6, 0.0];
        e.shape = EmissionShape::Box { extents: [2.6, 1.2, 2.6] };
        e.max_particles = 240;
        e.spawn_rate = 34.0;
        e.size_range = [0.14, 0.24];
    }
    sys.effects.push(fx_leaves);

    // 3. Poeira iluminada & Vagalumes ao redor do chale
    let mut fx_dust = VfxEffectInstance::from_preset(
        3,
        Some("Poeira Iluminada & Vagalumes".to_string()),
        VfxPreset::HealingEffect,
        VfxAttachTarget::Global,
        909,
    );
    fx_dust.intensity = 1.45;
    fx_dust.global_scale = 2.2;
    if let Some(e0) = fx_dust.emitters.get_mut(0) {
        e0.name = "Poeira Dourada Sol".to_string();
        e0.shape = EmissionShape::Box { extents: [2.2, 1.1, 2.2] };
        e0.local_offset = [0.0, 1.0, 0.0];
        e0.spawn_rate = 52.0;
        e0.max_particles = 320;
        e0.size_range = [0.09, 0.18];
        e0.velocity_dir = [0.1, 0.15, 0.05];
        e0.speed = [0.08, 0.25];
        e0.color_over_life = ColorGradient::from_two([1.0, 0.90, 0.55, 0.78], [1.0, 0.78, 0.35, 0.0]);
        e0.material.texture = VfxTextureKind::SoftGlow;
        e0.material.emissive_hdr = 2.4;
    }
    let mut fireflies = VfxEmitter::default();
    fireflies.name = "Vagalumes".to_string();
    fireflies.shape = EmissionShape::Box { extents: [2.4, 0.85, 2.4] };
    fireflies.local_offset = [0.0, 0.65, 0.2];
    fireflies.spawn_rate = 36.0;
    fireflies.max_particles = 200;
    fireflies.lifetime = [2.2, 4.2];
    fireflies.size_range = [0.12, 0.22];
    fireflies.curl_noise_strength = 0.85;
    fireflies.color_over_life = ColorGradient::from_two([0.82, 1.0, 0.32, 1.0], [0.45, 0.95, 0.18, 0.0]);
    fireflies.material = VfxMaterial {
        blend: VfxBlendMode::Additive,
        render_mode: VfxRenderMode::Billboard,
        texture: VfxTextureKind::AnimeSpark,
        emissive_hdr: 3.4,
        ..Default::default()
    };
    fx_dust.emitters.push(fireflies);
    fx_dust.trails.clear();
    fx_dust.sync_runtimes();
    sys.effects.push(fx_dust);

    // 4. Chuva configuravel visivel cobrindo todo o diorama
    let mut fx_rain = VfxEffectInstance::from_preset(
        4,
        Some("Chuva Configuravel".to_string()),
        VfxPreset::RainParticles,
        VfxAttachTarget::Global,
        1010,
    );
    fx_rain.global_scale = 2.2;
    for e in &mut fx_rain.emitters {
        e.shape = EmissionShape::Box { extents: [2.6, 0.25, 2.6] };
        e.local_offset = [0.0, 3.2, 0.0];
        e.max_particles = 900;
        e.spawn_rate = 300.0;
        e.size_range = [0.08, 0.15];
        e.material.stretch_factor = 0.65;
        e.material.emissive_hdr = 2.0;
    }
    sys.effects.push(fx_rain);
    sys.next_id = 5;

    ScultaFxFile::from_system(
        "Demo 03 - Chale Atmosferico",
        Some("lowpoly_cottage_v2/cottage_v2_animated.glb".to_string()),
        &sys,
    )
}

fn main() {
    let dir = Path::new("demos");
    let entries = [
        ("demo01_vacasaturno_cosmic.scultafx", build_demo01_vacasaturno()),
        ("demo02_brasa_anime_vfx.scultafx", build_demo02_brasa()),
        ("demo03_chale_atmosphere.scultafx", build_demo03_chale()),
    ];
    for (fname, fx_file) in entries {
        let p = dir.join(fname);
        save_scultafx(&p, &fx_file).expect("save demo scultafx");
        let loaded = load_scultafx(&p).expect("round-trip load demo scultafx");
        for fx in &loaded.effects {
            let errs = fx.graph.validate();
            assert!(errs.is_empty(), "Demo {} effect '{}' invalid graph: {:?}", fname, fx.name, errs);
        }
        println!("Generated & verified {} ({} effects)", p.display(), loaded.effects.len());
    }
}
