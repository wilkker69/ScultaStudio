use crate::curves::{ColorGradient, FloatCurve};
use crate::emitter::{EmissionShape, VfxBurst, VfxEmitter};
use crate::graph::VfxGraph;
use crate::material::{VfxBlendMode, VfxMaterial, VfxRenderMode, VfxTextureKind};
use crate::timeline::{VfxAttachTarget, VfxEvent, VfxEventKind, VfxTimeline};
use crate::trails::{VfxRibbonKind, VfxTrailConfig};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum VfxPreset {
    BlueEnergyAura,
    ShadowAura,
    GoldenAscendingAura,
    ProceduralElectricity,
    DimensionalPortal,
    MagicCircle,
    Shockwave,
    EnergySphere,
    HandChargeEnergy,
    StylizedFlames,
    AnimatedSmoke,
    ShadowParticles,
    IceCrystals,
    CharacterDissolve,
    Teleport,
    AfterimageClones,
    SpeedLines,
    ImpactFrames,
    WindWhirlwind,
    FloatingFragments,
    HealingEffect,
    CosmicEnergy,
    RainParticles,
    WindLeaves,
    PowerTransformation,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VfxCategory {
    Auras,
    Combat,
    Elemental,
    Magic,
    Cosmic,
    Environment,
}

impl VfxCategory {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Auras => "Auras",
            Self::Combat => "Combate",
            Self::Elemental => "Elemental",
            Self::Magic => "Magia",
            Self::Cosmic => "Cósmico",
            Self::Environment => "Ambiente",
        }
    }

    pub fn all() -> &'static [Self] {
        &[Self::Auras, Self::Combat, Self::Elemental, Self::Magic, Self::Cosmic, Self::Environment]
    }
}

pub struct PresetBlueprint {
    pub name: String,
    pub emitters: Vec<VfxEmitter>,
    pub trails: Vec<VfxTrailConfig>,
    pub timeline: VfxTimeline,
    pub graph: VfxGraph,
    pub afterimage_enabled: bool,
    pub afterimage_color: [f32; 4],
    pub dissolve_target_mesh: f32,
}

impl VfxPreset {
    pub fn all() -> &'static [Self] {
        &[
            Self::BlueEnergyAura,
            Self::ShadowAura,
            Self::GoldenAscendingAura,
            Self::ProceduralElectricity,
            Self::DimensionalPortal,
            Self::MagicCircle,
            Self::Shockwave,
            Self::EnergySphere,
            Self::HandChargeEnergy,
            Self::StylizedFlames,
            Self::AnimatedSmoke,
            Self::ShadowParticles,
            Self::IceCrystals,
            Self::CharacterDissolve,
            Self::Teleport,
            Self::AfterimageClones,
            Self::SpeedLines,
            Self::ImpactFrames,
            Self::WindWhirlwind,
            Self::FloatingFragments,
            Self::HealingEffect,
            Self::CosmicEnergy,
            Self::RainParticles,
            Self::WindLeaves,
            Self::PowerTransformation,
        ]
    }

    pub fn id(&self) -> &'static str {
        match self {
            Self::BlueEnergyAura => "blue_aura",
            Self::ShadowAura => "shadow_aura",
            Self::GoldenAscendingAura => "golden_aura",
            Self::ProceduralElectricity => "procedural_electricity",
            Self::DimensionalPortal => "dimensional_portal",
            Self::MagicCircle => "magic_circle",
            Self::Shockwave => "shockwave",
            Self::EnergySphere => "energy_sphere",
            Self::HandChargeEnergy => "hand_energy",
            Self::StylizedFlames => "stylized_flames",
            Self::AnimatedSmoke => "animated_smoke",
            Self::ShadowParticles => "shadow_particles",
            Self::IceCrystals => "ice_crystals",
            Self::CharacterDissolve => "character_dissolve",
            Self::Teleport => "teleport",
            Self::AfterimageClones => "afterimage",
            Self::SpeedLines => "speed_lines",
            Self::ImpactFrames => "impact_frames",
            Self::WindWhirlwind => "wind_whirlwind",
            Self::FloatingFragments => "floating_fragments",
            Self::HealingEffect => "healing",
            Self::CosmicEnergy => "cosmic_energy",
            Self::RainParticles => "rain",
            Self::WindLeaves => "wind_leaves",
            Self::PowerTransformation => "transformation",
        }
    }

    pub fn title(&self) -> &'static str {
        match self {
            Self::BlueEnergyAura => "01. Aura de Energia Azul",
            Self::ShadowAura => "02. Aura Sombria Roxa",
            Self::GoldenAscendingAura => "03. Aura Dourada Ascendente",
            Self::ProceduralElectricity => "04. Eletricidade Procedural",
            Self::DimensionalPortal => "05. Portal Dimensional",
            Self::MagicCircle => "06. Círculo Mágico",
            Self::Shockwave => "07. Onda de Choque",
            Self::EnergySphere => "08. Esfera de Energia",
            Self::HandChargeEnergy => "09. Energia Concentrada nas Mãos",
            Self::StylizedFlames => "10. Chamas Estilizadas",
            Self::AnimatedSmoke => "11. Fumaça Animada",
            Self::ShadowParticles => "12. Partículas de Sombra",
            Self::IceCrystals => "13. Cristais de Gelo",
            Self::CharacterDissolve => "14. Dissolução de Personagem",
            Self::Teleport => "15. Teletransporte",
            Self::AfterimageClones => "16. Afterimage e Clones",
            Self::SpeedLines => "17. Speed Lines",
            Self::ImpactFrames => "18. Impact Frames",
            Self::WindWhirlwind => "19. Redemoinho de Vento",
            Self::FloatingFragments => "20. Fragmentos Flutuantes",
            Self::HealingEffect => "21. Efeito de Cura",
            Self::CosmicEnergy => "22. Energia Cósmica",
            Self::RainParticles => "23. Partículas de Chuva",
            Self::WindLeaves => "24. Folhas ao Vento",
            Self::PowerTransformation => "25. Transformação Energética",
        }
    }

    pub fn category(&self) -> VfxCategory {
        match self {
            Self::BlueEnergyAura | Self::ShadowAura | Self::GoldenAscendingAura | Self::PowerTransformation => VfxCategory::Auras,
            Self::ProceduralElectricity | Self::Shockwave | Self::EnergySphere | Self::HandChargeEnergy
            | Self::AfterimageClones | Self::SpeedLines | Self::ImpactFrames => VfxCategory::Combat,
            Self::StylizedFlames | Self::AnimatedSmoke | Self::ShadowParticles | Self::IceCrystals | Self::WindWhirlwind => VfxCategory::Elemental,
            Self::DimensionalPortal | Self::MagicCircle | Self::CharacterDissolve | Self::Teleport | Self::HealingEffect => VfxCategory::Magic,
            Self::FloatingFragments | Self::CosmicEnergy => VfxCategory::Cosmic,
            Self::RainParticles | Self::WindLeaves => VfxCategory::Environment,
        }
    }

    pub fn from_name(s: &str) -> Option<Self> {
        let q = s.trim().to_lowercase();
        for &p in Self::all() {
            if p.id() == q || p.title().to_lowercase().contains(&q) {
                return Some(p);
            }
        }
        None
    }

    pub fn accent_color(&self) -> [f32; 4] {
        match self {
            Self::BlueEnergyAura => [0.20, 0.72, 1.0, 1.0],
            Self::ShadowAura => [0.58, 0.22, 1.0, 1.0],
            Self::GoldenAscendingAura => [1.0, 0.78, 0.22, 1.0],
            Self::ProceduralElectricity => [0.35, 0.88, 1.0, 1.0],
            Self::DimensionalPortal => [0.68, 0.25, 1.0, 1.0],
            Self::MagicCircle => [0.25, 0.92, 0.85, 1.0],
            Self::Shockwave => [1.0, 0.62, 0.22, 1.0],
            Self::EnergySphere => [0.22, 0.75, 1.0, 1.0],
            Self::HandChargeEnergy => [0.35, 0.85, 1.0, 1.0],
            Self::StylizedFlames => [1.0, 0.45, 0.12, 1.0],
            Self::AnimatedSmoke => [0.72, 0.75, 0.80, 0.8],
            Self::ShadowParticles => [0.25, 0.08, 0.42, 0.95],
            Self::IceCrystals => [0.52, 0.92, 1.0, 1.0],
            Self::CharacterDissolve => [1.0, 0.38, 0.15, 1.0],
            Self::Teleport => [0.38, 0.72, 1.0, 1.0],
            Self::AfterimageClones => [0.32, 0.85, 1.0, 0.85],
            Self::SpeedLines => [0.95, 0.96, 1.0, 0.95],
            Self::ImpactFrames => [1.0, 0.90, 0.45, 1.0],
            Self::WindWhirlwind => [0.62, 0.95, 0.82, 0.85],
            Self::FloatingFragments => [0.75, 0.68, 0.58, 1.0],
            Self::HealingEffect => [0.28, 1.0, 0.58, 1.0],
            Self::CosmicEnergy => [0.55, 0.42, 1.0, 1.0],
            Self::RainParticles => [0.68, 0.86, 1.0, 0.8],
            Self::WindLeaves => [0.85, 0.48, 0.22, 1.0],
            Self::PowerTransformation => [1.0, 0.82, 0.28, 1.0],
        }
    }

    pub fn build(&self) -> PresetBlueprint {
        match self {
            Self::BlueEnergyAura => build_aura(
                "Aura Azul",
                [0.24, 0.78, 1.0, 1.0],
                [0.04, 0.18, 0.82, 0.0],
                2.8,
                true,
                true,
            ),
            Self::ShadowAura => build_aura(
                "Aura Sombria",
                [0.56, 0.18, 1.0, 1.0],
                [0.09, 0.0, 0.14, 0.0],
                2.6,
                true,
                true,
            ),
            Self::GoldenAscendingAura => {
                let mut bp = build_aura(
                    "Aura Dourada",
                    [1.0, 0.84, 0.26, 1.0],
                    [1.0, 0.42, 0.05, 0.0],
                    3.2,
                    true,
                    false,
                );
                bp.emitters[0].acceleration = [0.0, 2.2, 0.0];
                bp.emitters[0].vortex_strength = 2.4;
                bp.trails.push(VfxTrailConfig {
                    name: "Espiral Dourada".to_string(),
                    kind: VfxRibbonKind::EnergySpiral,
                    radius: 0.95,
                    length: 2.2,
                    width: 0.14,
                    spiral_turns: 2.8,
                    emissive_hdr: 3.4,
                    color_gradient: ColorGradient::from_two([1.0, 0.9, 0.35, 1.0], [1.0, 0.45, 0.05, 0.0]),
                    ..Default::default()
                });
                bp
            }
            Self::ProceduralElectricity => PresetBlueprint {
                name: "Eletricidade Procedural".to_string(),
                emitters: vec![VfxEmitter {
                    name: "Faíscas Elétricas".to_string(),
                    shape: EmissionShape::Sphere { radius: 0.8, shell_only: true },
                    spawn_rate: 95.0,
                    max_particles: 600,
                    lifetime: [0.18, 0.45],
                    speed: [2.2, 5.0],
                    drag: 2.4,
                    curl_noise_strength: 3.2,
                    curl_noise_scale: 2.5,
                    size_range: [0.08, 0.22],
                    color_over_life: ColorGradient::from_two([0.75, 0.96, 1.0, 1.0], [0.15, 0.55, 1.0, 0.0]),
                    material: VfxMaterial {
                        blend: VfxBlendMode::Additive,
                        render_mode: VfxRenderMode::StretchedBillboard,
                        texture: VfxTextureKind::AnimeSpark,
                        emissive_hdr: 4.0,
                        stretch_factor: 0.35,
                        ..Default::default()
                    },
                    ..Default::default()
                }],
                trails: vec![
                    VfxTrailConfig {
                        name: "Arco Voltaico Principal".to_string(),
                        kind: VfxRibbonKind::ElectricBeam,
                        local_offset: [-0.9, 1.1, 0.0],
                        end_offset: [1.8, -0.3, 0.4],
                        width: 0.11,
                        noise_amp: 0.28,
                        subdivisions: 28,
                        branches: 4,
                        flicker_hz: 24.0,
                        emissive_hdr: 4.5,
                        texture: VfxTextureKind::LightningBolt,
                        color_gradient: ColorGradient::from_two([0.85, 0.98, 1.0, 1.0], [0.22, 0.65, 1.0, 0.3]),
                        ..Default::default()
                    },
                    VfxTrailConfig {
                        name: "Arco Secundário".to_string(),
                        kind: VfxRibbonKind::ElectricBeam,
                        local_offset: [0.85, 1.4, -0.3],
                        end_offset: [-1.5, -0.9, 0.6],
                        width: 0.08,
                        noise_amp: 0.24,
                        subdivisions: 22,
                        branches: 3,
                        flicker_hz: 20.0,
                        emissive_hdr: 3.8,
                        texture: VfxTextureKind::LightningBolt,
                        color_gradient: ColorGradient::from_two([0.65, 0.92, 1.0, 1.0], [0.15, 0.45, 1.0, 0.2]),
                        ..Default::default()
                    },
                ],
                timeline: VfxTimeline::default(),
                graph: VfxGraph::default(),
                afterimage_enabled: false,
                afterimage_color: [0.3, 0.8, 1.0, 0.5],
                dissolve_target_mesh: 0.0,
            },
            Self::DimensionalPortal => PresetBlueprint {
                name: "Portal Dimensional".to_string(),
                emitters: vec![
                    VfxEmitter {
                        name: "Espiral do Portal".to_string(),
                        shape: EmissionShape::Ring { inner_radius: 1.05, outer_radius: 1.45 },
                        local_offset: [0.0, 1.35, -1.2],
                        spawn_rate: 160.0,
                        max_particles: 900,
                        lifetime: [0.7, 1.4],
                        velocity_dir: [0.0, 0.0, 0.4],
                        speed: [0.1, 0.5],
                        vortex_axis: [0.0, 0.0, 1.0],
                        vortex_strength: 3.6,
                        vortex_pull: 1.3,
                        size_range: [0.18, 0.42],
                        color_over_life: ColorGradient::from_stops(vec![
                            (0.0, [0.95, 0.72, 1.0, 0.0]),
                            (0.25, [0.72, 0.28, 1.0, 1.0]),
                            (0.75, [0.22, 0.68, 1.0, 0.9]),
                            (1.0, [0.08, 0.02, 0.25, 0.0]),
                        ]),
                        material: VfxMaterial {
                            texture: VfxTextureKind::EnergyNoise,
                            emissive_hdr: 3.2,
                            distortion_strength: 0.025,
                            ..Default::default()
                        },
                        ..Default::default()
                    },
                    VfxEmitter {
                        name: "Estrelas Sugadas".to_string(),
                        shape: EmissionShape::Sphere { radius: 2.2, shell_only: true },
                        local_offset: [0.0, 1.35, -1.2],
                        spawn_rate: 70.0,
                        max_particles: 450,
                        lifetime: [0.6, 1.1],
                        attractor_pos: [0.0, 1.35, -1.2],
                        attractor_strength: 6.5,
                        size_range: [0.06, 0.14],
                        color_over_life: ColorGradient::from_two([0.45, 0.92, 1.0, 1.0], [0.8, 0.3, 1.0, 0.0]),
                        material: VfxMaterial {
                            render_mode: VfxRenderMode::StretchedBillboard,
                            texture: VfxTextureKind::AnimeSpark,
                            emissive_hdr: 3.6,
                            stretch_factor: 0.28,
                            ..Default::default()
                        },
                        ..Default::default()
                    },
                ],
                trails: vec![VfxTrailConfig {
                    name: "Disco do Portal".to_string(),
                    kind: VfxRibbonKind::PortalDisc,
                    local_offset: [0.0, 1.35, -1.2],
                    radius: 1.45,
                    tilt_deg: [90.0, 0.0, 0.0],
                    emissive_hdr: 3.0,
                    texture: VfxTextureKind::PortalSwirl,
                    distortion_strength: 0.03,
                    color_gradient: ColorGradient::from_two([0.75, 0.35, 1.0, 0.95], [0.18, 0.72, 1.0, 0.0]),
                    ..Default::default()
                }],
                timeline: VfxTimeline::default(),
                graph: VfxGraph::default(),
                afterimage_enabled: false,
                afterimage_color: [0.7, 0.3, 1.0, 0.5],
                dissolve_target_mesh: 0.0,
            },
            Self::MagicCircle => PresetBlueprint {
                name: "Círculo Mágico".to_string(),
                emitters: vec![VfxEmitter {
                    name: "Runas Ascendentes".to_string(),
                    shape: EmissionShape::Ring { inner_radius: 1.0, outer_radius: 1.4 },
                    local_offset: [0.0, 0.08, 0.0],
                    spawn_rate: 90.0,
                    max_particles: 600,
                    lifetime: [0.8, 1.6],
                    velocity_dir: [0.0, 1.0, 0.0],
                    speed: [0.4, 1.1],
                    vortex_strength: 1.2,
                    size_range: [0.09, 0.20],
                    color_over_life: ColorGradient::from_two([0.28, 0.96, 0.88, 1.0], [0.12, 0.48, 1.0, 0.0]),
                    material: VfxMaterial {
                        texture: VfxTextureKind::AnimeSpark,
                        emissive_hdr: 3.1,
                        ..Default::default()
                    },
                    ..Default::default()
                }],
                trails: vec![
                    VfxTrailConfig {
                        name: "Selo Rúnico Base".to_string(),
                        kind: VfxRibbonKind::MagicCircleMesh,
                        local_offset: [0.0, 0.04, 0.0],
                        radius: 1.45,
                        emissive_hdr: 3.4,
                        texture: VfxTextureKind::MagicRune,
                        color_gradient: ColorGradient::from_two([0.32, 0.96, 0.90, 0.95], [0.18, 0.55, 1.0, 0.0]),
                        ..Default::default()
                    },
                    VfxTrailConfig {
                        name: "Arco Orbitante".to_string(),
                        kind: VfxRibbonKind::MagicArc,
                        local_offset: [0.0, 0.75, 0.0],
                        radius: 1.2,
                        width: 0.11,
                        emissive_hdr: 3.0,
                        texture: VfxTextureKind::SlashArc,
                        color_gradient: ColorGradient::from_two([0.38, 1.0, 0.92, 1.0], [0.1, 0.4, 0.95, 0.0]),
                        ..Default::default()
                    },
                ],
                timeline: VfxTimeline::default(),
                graph: VfxGraph::default(),
                afterimage_enabled: false,
                afterimage_color: [0.3, 0.95, 0.88, 0.5],
                dissolve_target_mesh: 0.0,
            },
            Self::Shockwave => PresetBlueprint {
                name: "Onda de Choque".to_string(),
                emitters: vec![VfxEmitter {
                    name: "Estilhaços de Impacto".to_string(),
                    shape: EmissionShape::Circle { radius: 0.35 },
                    local_offset: [0.0, 0.25, 0.0],
                    spawn_rate: 15.0,
                    bursts: vec![VfxBurst { time: 0.05, count: 140, repeat_interval: 1.4 }],
                    max_particles: 500,
                    lifetime: [0.35, 0.75],
                    speed: [0.2, 0.8],
                    radial_speed: 5.5,
                    drag: 3.2,
                    gravity: [0.0, -3.5, 0.0],
                    collision_enabled: true,
                    collision_y: 0.02,
                    size_range: [0.08, 0.20],
                    color_over_life: ColorGradient::from_two([1.0, 0.85, 0.42, 1.0], [1.0, 0.32, 0.06, 0.0]),
                    material: VfxMaterial {
                        render_mode: VfxRenderMode::StretchedBillboard,
                        texture: VfxTextureKind::AnimeSpark,
                        emissive_hdr: 3.8,
                        stretch_factor: 0.32,
                        distortion_strength: 0.02,
                        ..Default::default()
                    },
                    ..Default::default()
                }],
                trails: vec![
                    VfxTrailConfig {
                        name: "Anel de Choque Primário".to_string(),
                        kind: VfxRibbonKind::ShockwaveRing,
                        local_offset: [0.0, 0.18, 0.0],
                        radius: 2.8,
                        width: 0.42,
                        duration: 1.4,
                        subdivisions: 48,
                        emissive_hdr: 3.6,
                        distortion_strength: 0.035,
                        texture: VfxTextureKind::EnergyNoise,
                        color_gradient: ColorGradient::from_two([1.0, 0.78, 0.32, 1.0], [1.0, 0.35, 0.08, 0.0]),
                        ..Default::default()
                    },
                    VfxTrailConfig {
                        name: "Anel de Poeira/Pressão".to_string(),
                        kind: VfxRibbonKind::ShockwaveRing,
                        local_offset: [0.0, 0.08, 0.0],
                        radius: 2.3,
                        width: 0.55,
                        duration: 1.4,
                        subdivisions: 40,
                        emissive_hdr: 1.4,
                        blend: VfxBlendMode::Alpha,
                        texture: VfxTextureKind::SmokePuff,
                        color_gradient: ColorGradient::from_two([0.85, 0.82, 0.78, 0.65], [0.45, 0.45, 0.48, 0.0]),
                        ..Default::default()
                    },
                ],
                timeline: VfxTimeline {
                    duration: 2.8,
                    events: vec![VfxEvent {
                        time: 0.05,
                        kind: VfxEventKind::ShockwaveTrigger,
                        label: "Impacto".to_string(),
                        emitter_index: Some(0),
                        burst_count: 140,
                        trigger_shockwave: true,
                        duration: 1.4,
                        target_override: None,
                    }],
                    ..Default::default()
                },
                graph: VfxGraph::default(),
                afterimage_enabled: false,
                afterimage_color: [1.0, 0.7, 0.25, 0.5],
                dissolve_target_mesh: 0.0,
            },
            Self::EnergySphere => PresetBlueprint {
                name: "Esfera de Energia".to_string(),
                emitters: vec![
                    VfxEmitter {
                        name: "Núcleo Pulsante".to_string(),
                        shape: EmissionShape::Point,
                        local_offset: [0.0, 1.15, 0.0],
                        spawn_rate: 18.0,
                        max_particles: 90,
                        lifetime: [0.35, 0.55],
                        speed: [0.0, 0.05],
                        size_range: [0.62, 0.88],
                        size_over_life: FloatCurve::from_points(vec![(0.0, 0.6), (0.35, 1.05), (1.0, 0.7)]),
                        color_over_life: ColorGradient::from_two([0.75, 0.96, 1.0, 0.95], [0.12, 0.55, 1.0, 0.0]),
                        material: VfxMaterial {
                            render_mode: VfxRenderMode::MeshSphere,
                            texture: VfxTextureKind::EnergyNoise,
                            emissive_hdr: 3.6,
                            fresnel_power: 2.4,
                            distortion_strength: 0.025,
                            ..Default::default()
                        },
                        ..Default::default()
                    },
                    VfxEmitter {
                        name: "Energia Atraída".to_string(),
                        shape: EmissionShape::Sphere { radius: 1.45, shell_only: true },
                        local_offset: [0.0, 1.15, 0.0],
                        spawn_rate: 120.0,
                        max_particles: 700,
                        lifetime: [0.45, 0.8],
                        attractor_pos: [0.0, 1.15, 0.0],
                        attractor_strength: 7.5,
                        vortex_strength: 2.2,
                        size_range: [0.06, 0.14],
                        color_over_life: ColorGradient::from_two([0.42, 0.90, 1.0, 1.0], [0.9, 0.98, 1.0, 0.0]),
                        material: VfxMaterial {
                            render_mode: VfxRenderMode::StretchedBillboard,
                            texture: VfxTextureKind::AnimeSpark,
                            emissive_hdr: 3.4,
                            ..Default::default()
                        },
                        ..Default::default()
                    },
                ],
                trails: vec![VfxTrailConfig {
                    name: "Órbita da Esfera".to_string(),
                    kind: VfxRibbonKind::EnergySpiral,
                    local_offset: [0.0, 1.15, 0.0],
                    radius: 0.68,
                    length: 0.1,
                    width: 0.12,
                    spiral_turns: 3.0,
                    emissive_hdr: 3.5,
                    color_gradient: ColorGradient::from_two([0.55, 0.95, 1.0, 1.0], [0.12, 0.45, 1.0, 0.0]),
                    ..Default::default()
                }],
                timeline: VfxTimeline::default(),
                graph: VfxGraph::default(),
                afterimage_enabled: false,
                afterimage_color: [0.25, 0.85, 1.0, 0.5],
                dissolve_target_mesh: 0.0,
            },
            Self::HandChargeEnergy => {
                let mut bp = Self::EnergySphere.build();
                bp.name = "Energia nas Mãos".to_string();
                bp.emitters[0].attach_target = VfxAttachTarget::HandRight;
                bp.emitters[0].local_offset = [0.0, 0.0, 0.0];
                bp.emitters[0].size_range = [0.28, 0.42];
                bp.emitters[1].attach_target = VfxAttachTarget::HandRight;
                bp.emitters[1].local_offset = [0.0, 0.0, 0.0];
                bp.emitters[1].attractor_pos = [0.0, 0.0, 0.0];
                bp.emitters[1].shape = EmissionShape::Sphere { radius: 0.65, shell_only: true };
                bp.trails[0].attach_target = VfxAttachTarget::HandRight;
                bp.trails[0].local_offset = [0.0, 0.0, 0.0];
                bp.trails[0].radius = 0.28;
                bp.trails.push(VfxTrailConfig {
                    name: "Faísca entre Mãos".to_string(),
                    kind: VfxRibbonKind::ElectricBeam,
                    attach_target: VfxAttachTarget::HandRight,
                    end_target: Some(VfxAttachTarget::HandLeft),
                    local_offset: [0.0; 3],
                    end_offset: [0.0; 3],
                    width: 0.06,
                    noise_amp: 0.12,
                    branches: 2,
                    emissive_hdr: 4.0,
                    texture: VfxTextureKind::LightningBolt,
                    ..Default::default()
                });
                bp
            }
            Self::StylizedFlames => PresetBlueprint {
                name: "Chamas Estilizadas".to_string(),
                emitters: vec![
                    VfxEmitter {
                        name: "Línguas de Fogo Cel".to_string(),
                        shape: EmissionShape::Cone { angle_deg: 22.0, radius: 0.42 },
                        spawn_rate: 110.0,
                        max_particles: 700,
                        lifetime: [0.45, 1.05],
                        velocity_dir: [0.0, 1.0, 0.0],
                        speed: [1.4, 2.8],
                        acceleration: [0.0, 1.6, 0.0],
                        curl_noise_strength: 1.5,
                        curl_noise_scale: 2.2,
                        size_range: [0.28, 0.56],
                        size_over_life: FloatCurve::from_points(vec![(0.0, 0.55), (0.25, 1.1), (0.8, 0.45), (1.0, 0.0)]),
                        color_over_life: ColorGradient::from_stops(vec![
                            (0.0, [1.0, 0.95, 0.55, 1.0]),
                            (0.35, [1.0, 0.48, 0.08, 0.95]),
                            (0.78, [0.85, 0.12, 0.02, 0.75]),
                            (1.0, [0.18, 0.04, 0.04, 0.0]),
                        ]),
                        material: VfxMaterial {
                            blend: VfxBlendMode::Additive,
                            texture: VfxTextureKind::StylizedFlame,
                            emissive_hdr: 3.1,
                            heat_distortion: 0.02,
                            unlit_cel_steps: 3,
                            ..Default::default()
                        },
                        ..Default::default()
                    },
                    VfxEmitter {
                        name: "Brasas Flutuantes".to_string(),
                        shape: EmissionShape::Circle { radius: 0.5 },
                        spawn_rate: 45.0,
                        max_particles: 300,
                        lifetime: [0.9, 1.9],
                        speed: [1.2, 2.6],
                        curl_noise_strength: 2.4,
                        size_range: [0.04, 0.09],
                        color_over_life: ColorGradient::from_two([1.0, 0.72, 0.18, 1.0], [1.0, 0.22, 0.02, 0.0]),
                        material: VfxMaterial {
                            texture: VfxTextureKind::AnimeSpark,
                            emissive_hdr: 3.8,
                            ..Default::default()
                        },
                        ..Default::default()
                    },
                ],
                trails: Vec::new(),
                timeline: VfxTimeline::default(),
                graph: VfxGraph::default(),
                afterimage_enabled: false,
                afterimage_color: [1.0, 0.45, 0.1, 0.5],
                dissolve_target_mesh: 0.0,
            },
            Self::AnimatedSmoke => PresetBlueprint {
                name: "Fumaça Animada".to_string(),
                emitters: vec![VfxEmitter {
                    name: "Nuvens de Fumaça".to_string(),
                    shape: EmissionShape::Circle { radius: 0.24 },
                    spawn_rate: 22.0,
                    max_particles: 260,
                    lifetime: [1.6, 3.0],
                    velocity_dir: [0.18, 1.0, 0.06],
                    speed: [0.65, 1.15],
                    drag: 0.45,
                    curl_noise_strength: 0.75,
                    curl_noise_scale: 1.1,
                    size_range: [0.24, 0.42],
                    size_over_life: FloatCurve::from_points(vec![(0.0, 0.4), (0.4, 1.0), (1.0, 1.85)]),
                    color_over_life: ColorGradient::from_stops(vec![
                        (0.0, [0.78, 0.80, 0.84, 0.0]),
                        (0.18, [0.75, 0.78, 0.82, 0.62]),
                        (0.75, [0.55, 0.58, 0.63, 0.36]),
                        (1.0, [0.40, 0.42, 0.46, 0.0]),
                    ]),
                    material: VfxMaterial {
                        blend: VfxBlendMode::Alpha,
                        texture: VfxTextureKind::SmokePuff,
                        emissive_hdr: 0.95,
                        soft_particle_fade: 0.5,
                        unlit_cel_steps: 3,
                        ..Default::default()
                    },
                    ..Default::default()
                }],
                trails: Vec::new(),
                timeline: VfxTimeline::default(),
                graph: VfxGraph::default(),
                afterimage_enabled: false,
                afterimage_color: [0.7, 0.7, 0.7, 0.4],
                dissolve_target_mesh: 0.0,
            },
            Self::ShadowParticles => PresetBlueprint {
                name: "Partículas de Sombra".to_string(),
                emitters: vec![
                    VfxEmitter {
                        name: "Névoa Sombria".to_string(),
                        shape: EmissionShape::Cylinder { radius: 0.75, height: 1.5 },
                        spawn_rate: 75.0,
                        max_particles: 500,
                        lifetime: [0.8, 1.6],
                        speed: [0.3, 0.9],
                        curl_noise_strength: 1.6,
                        vortex_strength: 1.4,
                        size_range: [0.32, 0.64],
                        color_over_life: ColorGradient::from_two([0.12, 0.02, 0.22, 0.85], [0.02, 0.0, 0.04, 0.0]),
                        material: VfxMaterial {
                            blend: VfxBlendMode::Alpha,
                            texture: VfxTextureKind::SmokePuff,
                            emissive_hdr: 0.8,
                            ..Default::default()
                        },
                        ..Default::default()
                    },
                    VfxEmitter {
                        name: "Chispas Abissais".to_string(),
                        shape: EmissionShape::Sphere { radius: 0.9, shell_only: false },
                        spawn_rate: 60.0,
                        max_particles: 400,
                        lifetime: [0.6, 1.3],
                        speed: [0.6, 1.8],
                        size_range: [0.06, 0.14],
                        color_over_life: ColorGradient::from_two([0.72, 0.24, 1.0, 1.0], [0.22, 0.0, 0.45, 0.0]),
                        material: VfxMaterial {
                            blend: VfxBlendMode::Additive,
                            texture: VfxTextureKind::AnimeSpark,
                            emissive_hdr: 3.4,
                            ..Default::default()
                        },
                        ..Default::default()
                    },
                ],
                trails: vec![VfxTrailConfig {
                    name: "Tentáculos Sombrios".to_string(),
                    kind: VfxRibbonKind::EnergyTentacle,
                    radius: 0.75,
                    length: 1.8,
                    width: 0.22,
                    noise_amp: 0.28,
                    emissive_hdr: 2.2,
                    color_gradient: ColorGradient::from_two([0.45, 0.12, 0.85, 0.95], [0.05, 0.0, 0.12, 0.0]),
                    ..Default::default()
                }],
                timeline: VfxTimeline::default(),
                graph: VfxGraph::default(),
                afterimage_enabled: false,
                afterimage_color: [0.35, 0.08, 0.65, 0.5],
                dissolve_target_mesh: 0.0,
            },
            Self::IceCrystals => PresetBlueprint {
                name: "Cristais de Gelo".to_string(),
                emitters: vec![
                    VfxEmitter {
                        name: "Fragmentos Cristalinos".to_string(),
                        shape: EmissionShape::Cylinder { radius: 1.0, height: 1.4 },
                        spawn_rate: 55.0,
                        max_particles: 400,
                        lifetime: [1.0, 2.1],
                        speed: [0.3, 1.1],
                        vortex_strength: 1.8,
                        rotation_speed_deg: [-90.0, 90.0],
                        size_range: [0.12, 0.28],
                        color_over_life: ColorGradient::from_two([0.68, 0.96, 1.0, 1.0], [0.22, 0.68, 1.0, 0.0]),
                        material: VfxMaterial {
                            blend: VfxBlendMode::Additive,
                            render_mode: VfxRenderMode::MeshShard,
                            texture: VfxTextureKind::IceCrystal,
                            emissive_hdr: 2.6,
                            fresnel_power: 2.6,
                            ..Default::default()
                        },
                        ..Default::default()
                    },
                    VfxEmitter {
                        name: "Brilho Glacial".to_string(),
                        shape: EmissionShape::Sphere { radius: 1.1, shell_only: false },
                        spawn_rate: 70.0,
                        max_particles: 400,
                        lifetime: [0.5, 1.1],
                        speed: [0.2, 0.7],
                        size_range: [0.06, 0.15],
                        color_over_life: ColorGradient::from_two([0.85, 1.0, 1.0, 1.0], [0.35, 0.85, 1.0, 0.0]),
                        material: VfxMaterial {
                            texture: VfxTextureKind::AnimeSpark,
                            emissive_hdr: 3.4,
                            ..Default::default()
                        },
                        ..Default::default()
                    },
                ],
                trails: Vec::new(),
                timeline: VfxTimeline::default(),
                graph: VfxGraph::default(),
                afterimage_enabled: false,
                afterimage_color: [0.5, 0.9, 1.0, 0.5],
                dissolve_target_mesh: 0.0,
            },
            Self::CharacterDissolve => {
                let mut bp = build_aura("Dissolução", [1.0, 0.42, 0.12, 1.0], [0.95, 0.15, 0.04, 0.0], 3.4, false, false);
                bp.emitters[0].shape = EmissionShape::MeshSurface { node_name: String::new() };
                bp.emitters[0].spawn_rate = 180.0;
                bp.emitters[0].acceleration = [0.3, 1.4, 0.0];
                bp.emitters[0].material.dissolve_amount = 0.35;
                bp.emitters[0].material.texture = VfxTextureKind::AnimeSpark;
                bp.dissolve_target_mesh = 0.45;
                bp
            }
            Self::Teleport => PresetBlueprint {
                name: "Teletransporte".to_string(),
                emitters: vec![VfxEmitter {
                    name: "Coluna de Teleporte".to_string(),
                    shape: EmissionShape::Cylinder { radius: 0.75, height: 2.0 },
                    spawn_rate: 160.0,
                    bursts: vec![VfxBurst { time: 0.05, count: 180, repeat_interval: 2.0 }],
                    max_particles: 900,
                    lifetime: [0.35, 0.75],
                    velocity_dir: [0.0, 1.0, 0.0],
                    speed: [3.2, 6.2],
                    vortex_strength: 3.0,
                    size_range: [0.08, 0.22],
                    color_over_life: ColorGradient::from_two([0.55, 0.95, 1.0, 1.0], [0.22, 0.48, 1.0, 0.0]),
                    material: VfxMaterial {
                        render_mode: VfxRenderMode::StretchedBillboard,
                        texture: VfxTextureKind::SpeedLine,
                        emissive_hdr: 3.8,
                        stretch_factor: 0.45,
                        ..Default::default()
                    },
                    ..Default::default()
                }],
                trails: vec![
                    VfxTrailConfig {
                        name: "Selo de Partida".to_string(),
                        kind: VfxRibbonKind::MagicCircleMesh,
                        local_offset: [0.0, 0.05, 0.0],
                        radius: 1.15,
                        emissive_hdr: 3.6,
                        texture: VfxTextureKind::MagicRune,
                        color_gradient: ColorGradient::from_two([0.45, 0.92, 1.0, 1.0], [0.15, 0.45, 1.0, 0.0]),
                        ..Default::default()
                    },
                    VfxTrailConfig {
                        name: "Anel Ascendente".to_string(),
                        kind: VfxRibbonKind::ShockwaveRing,
                        local_offset: [0.0, 0.3, 0.0],
                        radius: 1.4,
                        width: 0.28,
                        duration: 1.2,
                        emissive_hdr: 3.5,
                        ..Default::default()
                    },
                ],
                timeline: VfxTimeline::default(),
                graph: VfxGraph::default(),
                afterimage_enabled: true,
                afterimage_color: [0.38, 0.85, 1.0, 0.7],
                dissolve_target_mesh: 0.0,
            },
            Self::AfterimageClones => PresetBlueprint {
                name: "Afterimage e Clones".to_string(),
                emitters: vec![VfxEmitter {
                    name: "Rastro de Velocidade".to_string(),
                    shape: EmissionShape::Cylinder { radius: 0.55, height: 1.4 },
                    spawn_rate: 70.0,
                    max_particles: 450,
                    lifetime: [0.35, 0.7],
                    velocity_dir: [0.0, 0.2, -1.0],
                    speed: [1.5, 3.0],
                    size_range: [0.07, 0.16],
                    color_over_life: ColorGradient::from_two([0.35, 0.90, 1.0, 0.95], [0.15, 0.35, 1.0, 0.0]),
                    material: VfxMaterial {
                        render_mode: VfxRenderMode::StretchedBillboard,
                        texture: VfxTextureKind::SpeedLine,
                        emissive_hdr: 3.0,
                        ..Default::default()
                    },
                    ..Default::default()
                }],
                trails: vec![VfxTrailConfig {
                    name: "Rastro Mão Direita".to_string(),
                    kind: VfxRibbonKind::MotionTrail,
                    attach_target: VfxAttachTarget::HandRight,
                    local_offset: [0.0; 3],
                    width: 0.18,
                    duration: 0.55,
                    emissive_hdr: 2.8,
                    texture: VfxTextureKind::EnergyNoise,
                    color_gradient: ColorGradient::from_two([0.38, 0.92, 1.0, 0.95], [0.12, 0.35, 0.95, 0.0]),
                    ..Default::default()
                }],
                timeline: VfxTimeline::default(),
                graph: VfxGraph::default(),
                afterimage_enabled: true,
                afterimage_color: [0.32, 0.88, 1.0, 0.72],
                dissolve_target_mesh: 0.0,
            },
            Self::SpeedLines => PresetBlueprint {
                name: "Speed Lines".to_string(),
                emitters: vec![VfxEmitter {
                    name: "Traços Cinéticos".to_string(),
                    shape: EmissionShape::Cylinder { radius: 2.2, height: 2.6 },
                    spawn_rate: 140.0,
                    max_particles: 700,
                    lifetime: [0.18, 0.38],
                    velocity_dir: [0.0, 0.0, -1.0],
                    speed: [5.5, 9.5],
                    size_range: [0.14, 0.30],
                    color_over_life: ColorGradient::from_two([0.95, 0.98, 1.0, 1.0], [0.35, 0.85, 1.0, 0.0]),
                    material: VfxMaterial {
                        render_mode: VfxRenderMode::StretchedBillboard,
                        texture: VfxTextureKind::SpeedLine,
                        emissive_hdr: 3.2,
                        stretch_factor: 0.65,
                        ..Default::default()
                    },
                    ..Default::default()
                }],
                trails: vec![VfxTrailConfig {
                    name: "Linhas Radiais Anime".to_string(),
                    kind: VfxRibbonKind::SpeedLinesShell,
                    local_offset: [0.0, 1.1, 0.0],
                    radius: 1.5,
                    length: 1.6,
                    width: 0.07,
                    subdivisions: 24,
                    flicker_hz: 18.0,
                    emissive_hdr: 3.4,
                    texture: VfxTextureKind::SpeedLine,
                    color_gradient: ColorGradient::from_two([1.0, 1.0, 1.0, 0.95], [0.45, 0.88, 1.0, 0.0]),
                    ..Default::default()
                }],
                timeline: VfxTimeline::default(),
                graph: VfxGraph::default(),
                afterimage_enabled: false,
                afterimage_color: [1.0; 4],
                dissolve_target_mesh: 0.0,
            },
            Self::ImpactFrames => PresetBlueprint {
                name: "Impact Frames".to_string(),
                emitters: vec![VfxEmitter {
                    name: "Flash & Estilhaços".to_string(),
                    shape: EmissionShape::Point,
                    local_offset: [0.0, 1.1, 0.0],
                    spawn_rate: 8.0,
                    bursts: vec![VfxBurst { time: 0.02, count: 160, repeat_interval: 1.2 }],
                    max_particles: 450,
                    lifetime: [0.16, 0.42],
                    radial_speed: 6.5,
                    size_range: [0.14, 0.36],
                    color_over_life: ColorGradient::from_two([1.0, 0.96, 0.72, 1.0], [1.0, 0.35, 0.08, 0.0]),
                    material: VfxMaterial {
                        render_mode: VfxRenderMode::StretchedBillboard,
                        texture: VfxTextureKind::AnimeSpark,
                        emissive_hdr: 4.8,
                        stretch_factor: 0.45,
                        ..Default::default()
                    },
                    ..Default::default()
                }],
                trails: vec![
                    VfxTrailConfig {
                        name: "Raios de Impacto".to_string(),
                        kind: VfxRibbonKind::ImpactFrameBurst,
                        local_offset: [0.0, 1.1, 0.0],
                        radius: 0.3,
                        length: 2.2,
                        width: 0.14,
                        subdivisions: 20,
                        flicker_hz: 16.0,
                        emissive_hdr: 4.5,
                        texture: VfxTextureKind::SpeedLine,
                        color_gradient: ColorGradient::from_two([1.0, 0.98, 0.85, 1.0], [1.0, 0.45, 0.1, 0.0]),
                        ..Default::default()
                    },
                    VfxTrailConfig {
                        name: "Onda Sonora".to_string(),
                        kind: VfxRibbonKind::ShockwaveRing,
                        local_offset: [0.0, 1.1, 0.0],
                        radius: 2.5,
                        width: 0.35,
                        duration: 1.2,
                        emissive_hdr: 3.8,
                        distortion_strength: 0.035,
                        ..Default::default()
                    },
                ],
                timeline: VfxTimeline::default(),
                graph: VfxGraph::default(),
                afterimage_enabled: false,
                afterimage_color: [1.0, 0.9, 0.4, 0.8],
                dissolve_target_mesh: 0.0,
            },
            Self::WindWhirlwind => PresetBlueprint {
                name: "Redemoinho de Vento".to_string(),
                emitters: vec![VfxEmitter {
                    name: "Corrente de Ar".to_string(),
                    shape: EmissionShape::Ring { inner_radius: 0.65, outer_radius: 1.35 },
                    spawn_rate: 110.0,
                    max_particles: 750,
                    lifetime: [0.9, 1.8],
                    velocity_dir: [0.0, 1.0, 0.0],
                    speed: [0.8, 1.8],
                    vortex_strength: 5.5,
                    vortex_pull: 0.65,
                    size_range: [0.16, 0.36],
                    color_over_life: ColorGradient::from_two([0.75, 1.0, 0.88, 0.85], [0.35, 0.85, 0.72, 0.0]),
                    material: VfxMaterial {
                        blend: VfxBlendMode::Additive,
                        render_mode: VfxRenderMode::StretchedBillboard,
                        texture: VfxTextureKind::SpeedLine,
                        emissive_hdr: 2.0,
                        stretch_factor: 0.35,
                        ..Default::default()
                    },
                    ..Default::default()
                }],
                trails: vec![
                    VfxTrailConfig {
                        name: "Espiral Eólica Externa".to_string(),
                        kind: VfxRibbonKind::EnergySpiral,
                        radius: 1.15,
                        length: 2.4,
                        width: 0.19,
                        spiral_turns: 3.2,
                        emissive_hdr: 2.2,
                        texture: VfxTextureKind::EnergyNoise,
                        color_gradient: ColorGradient::from_two([0.78, 1.0, 0.90, 0.85], [0.4, 0.85, 0.75, 0.0]),
                        ..Default::default()
                    },
                    VfxTrailConfig {
                        name: "Fita Interna".to_string(),
                        kind: VfxRibbonKind::EnergySpiral,
                        radius: 0.72,
                        length: 2.0,
                        width: 0.13,
                        spiral_turns: 4.0,
                        emissive_hdr: 2.4,
                        tilt_deg: [0.0, 120.0, 0.0],
                        color_gradient: ColorGradient::from_two([0.92, 1.0, 0.95, 0.85], [0.55, 0.95, 0.82, 0.0]),
                        ..Default::default()
                    },
                ],
                timeline: VfxTimeline::default(),
                graph: VfxGraph::default(),
                afterimage_enabled: false,
                afterimage_color: [0.7, 1.0, 0.88, 0.5],
                dissolve_target_mesh: 0.0,
            },
            Self::FloatingFragments => PresetBlueprint {
                name: "Fragmentos Flutuantes".to_string(),
                emitters: vec![VfxEmitter {
                    name: "Rochas Orbitantes".to_string(),
                    shape: EmissionShape::Ring { inner_radius: 1.25, outer_radius: 2.15 },
                    local_offset: [0.0, 0.75, 0.0],
                    spawn_rate: 28.0,
                    max_particles: 160,
                    lifetime: [2.2, 4.0],
                    speed: [0.05, 0.25],
                    vortex_strength: 1.4,
                    vortex_pull: 0.08,
                    curl_noise_strength: 0.35,
                    rotation_speed_deg: [-45.0, 45.0],
                    size_range: [0.08, 0.20],
                    color_over_life: ColorGradient::from_stops(vec![
                        (0.0, [0.85, 0.78, 0.68, 0.0]),
                        (0.18, [0.85, 0.78, 0.68, 1.0]),
                        (0.85, [0.65, 0.62, 0.72, 1.0]),
                        (1.0, [0.45, 0.42, 0.55, 0.0]),
                    ]),
                    material: VfxMaterial {
                        blend: VfxBlendMode::Alpha,
                        render_mode: VfxRenderMode::MeshShard,
                        texture: VfxTextureKind::IceCrystal,
                        emissive_hdr: 1.25,
                        ..Default::default()
                    },
                    ..Default::default()
                }],
                trails: Vec::new(),
                timeline: VfxTimeline::default(),
                graph: VfxGraph::default(),
                afterimage_enabled: false,
                afterimage_color: [0.8, 0.75, 0.7, 0.4],
                dissolve_target_mesh: 0.0,
            },
            Self::HealingEffect => PresetBlueprint {
                name: "Efeito de Cura".to_string(),
                emitters: vec![
                    VfxEmitter {
                        name: "Partículas Vitais".to_string(),
                        shape: EmissionShape::Cylinder { radius: 0.95, height: 1.6 },
                        spawn_rate: 75.0,
                        max_particles: 500,
                        lifetime: [1.0, 2.0],
                        velocity_dir: [0.0, 1.0, 0.0],
                        speed: [0.6, 1.4],
                        vortex_strength: 1.5,
                        size_range: [0.10, 0.22],
                        color_over_life: ColorGradient::from_two([0.38, 1.0, 0.65, 1.0], [0.85, 1.0, 0.45, 0.0]),
                        material: VfxMaterial {
                            texture: VfxTextureKind::HealCross,
                            emissive_hdr: 3.0,
                            ..Default::default()
                        },
                        ..Default::default()
                    },
                    VfxEmitter {
                        name: "Brilhos Suaves".to_string(),
                        shape: EmissionShape::Sphere { radius: 1.0, shell_only: false },
                        spawn_rate: 60.0,
                        max_particles: 400,
                        lifetime: [0.8, 1.6],
                        acceleration: [0.0, 0.8, 0.0],
                        size_range: [0.08, 0.18],
                        color_over_life: ColorGradient::from_two([0.55, 1.0, 0.72, 1.0], [0.22, 0.95, 0.55, 0.0]),
                        material: VfxMaterial {
                            texture: VfxTextureKind::SoftGlow,
                            emissive_hdr: 2.6,
                            ..Default::default()
                        },
                        ..Default::default()
                    },
                ],
                trails: vec![VfxTrailConfig {
                    name: "Espiral Restauradora".to_string(),
                    kind: VfxRibbonKind::EnergySpiral,
                    radius: 0.92,
                    length: 2.0,
                    width: 0.12,
                    emissive_hdr: 2.8,
                    color_gradient: ColorGradient::from_two([0.35, 1.0, 0.62, 0.95], [0.2, 0.85, 0.95, 0.0]),
                    ..Default::default()
                }],
                timeline: VfxTimeline::default(),
                graph: VfxGraph::default(),
                afterimage_enabled: false,
                afterimage_color: [0.35, 1.0, 0.65, 0.5],
                dissolve_target_mesh: 0.0,
            },
            Self::CosmicEnergy => PresetBlueprint {
                name: "Energia Cósmica".to_string(),
                emitters: vec![
                    VfxEmitter {
                        name: "Estrelas Orbitantes".to_string(),
                        shape: EmissionShape::Ring { inner_radius: 1.05, outer_radius: 1.75 },
                        local_offset: [0.0, 0.95, 0.0],
                        spawn_rate: 120.0,
                        max_particles: 900,
                        lifetime: [1.5, 3.0],
                        speed: [0.1, 0.45],
                        vortex_strength: 2.2,
                        vortex_pull: 0.15,
                        curl_noise_strength: 0.55,
                        size_range: [0.08, 0.24],
                        color_over_life: ColorGradient::from_stops(vec![
                            (0.0, [0.45, 0.90, 1.0, 0.0]),
                            (0.2, [0.55, 0.65, 1.0, 1.0]),
                            (0.65, [0.85, 0.42, 1.0, 0.9]),
                            (1.0, [0.20, 0.10, 0.55, 0.0]),
                        ]),
                        material: VfxMaterial {
                            texture: VfxTextureKind::CosmicStar,
                            emissive_hdr: 3.4,
                            ..Default::default()
                        },
                        ..Default::default()
                    },
                    VfxEmitter {
                        name: "Nebulosa Atmosférica".to_string(),
                        shape: EmissionShape::Sphere { radius: 1.35, shell_only: true },
                        local_offset: [0.0, 0.95, 0.0],
                        spawn_rate: 45.0,
                        max_particles: 320,
                        lifetime: [1.4, 2.5],
                        speed: [0.05, 0.2],
                        vortex_strength: 0.85,
                        size_range: [0.45, 0.90],
                        color_over_life: ColorGradient::from_two([0.38, 0.52, 1.0, 0.35], [0.65, 0.25, 0.95, 0.0]),
                        material: VfxMaterial {
                            blend: VfxBlendMode::Additive,
                            texture: VfxTextureKind::SoftGlow,
                            emissive_hdr: 1.85,
                            ..Default::default()
                        },
                        ..Default::default()
                    },
                ],
                trails: vec![VfxTrailConfig {
                    name: "Anel de Energia Cósmica".to_string(),
                    kind: VfxRibbonKind::EnergyRibbon,
                    local_offset: [0.0, 0.95, 0.0],
                    radius: 1.35,
                    length: 0.35,
                    width: 0.16,
                    spiral_turns: 1.2,
                    emissive_hdr: 3.2,
                    tilt_deg: [18.0, 0.0, -12.0],
                    color_gradient: ColorGradient::from_two([0.42, 0.88, 1.0, 1.0], [0.78, 0.32, 1.0, 0.0]),
                    ..Default::default()
                }],
                timeline: VfxTimeline::default(),
                graph: VfxGraph::default(),
                afterimage_enabled: false,
                afterimage_color: [0.55, 0.45, 1.0, 0.5],
                dissolve_target_mesh: 0.0,
            },
            Self::RainParticles => PresetBlueprint {
                name: "Partículas de Chuva".to_string(),
                emitters: vec![VfxEmitter {
                    name: "Gotas de Chuva".to_string(),
                    shape: EmissionShape::Box { extents: [4.2, 0.2, 4.2] },
                    local_offset: [0.0, 4.2, 0.0],
                    spawn_rate: 380.0,
                    max_particles: 1600,
                    lifetime: [0.6, 1.0],
                    velocity_dir: [0.12, -1.0, 0.05],
                    speed: [6.8, 8.8],
                    gravity: [0.0, -4.0, 0.0],
                    vortex_strength: 0.0,
                    curl_noise_strength: 0.05,
                    collision_enabled: true,
                    collision_y: 0.02,
                    collision_bounce: 0.18,
                    size_range: [0.07, 0.13],
                    color_over_life: ColorGradient::from_two([0.78, 0.90, 1.0, 0.72], [0.55, 0.75, 0.95, 0.0]),
                    material: VfxMaterial {
                        blend: VfxBlendMode::Alpha,
                        render_mode: VfxRenderMode::StretchedBillboard,
                        texture: VfxTextureKind::RainStreak,
                        emissive_hdr: 1.15,
                        stretch_factor: 0.38,
                        ..Default::default()
                    },
                    ..Default::default()
                }],
                trails: Vec::new(),
                timeline: VfxTimeline::default(),
                graph: VfxGraph::default(),
                afterimage_enabled: false,
                afterimage_color: [0.7, 0.85, 1.0, 0.4],
                dissolve_target_mesh: 0.0,
            },
            Self::WindLeaves => PresetBlueprint {
                name: "Folhas ao Vento".to_string(),
                emitters: vec![VfxEmitter {
                    name: "Folhas & Pétalas".to_string(),
                    shape: EmissionShape::Box { extents: [3.2, 1.8, 3.2] },
                    local_offset: [-2.0, 2.0, 0.0],
                    spawn_rate: 32.0,
                    max_particles: 240,
                    lifetime: [2.4, 4.2],
                    velocity_dir: [1.0, -0.22, 0.35],
                    speed: [1.1, 2.2],
                    gravity: [0.0, -0.35, 0.0],
                    curl_noise_strength: 1.25,
                    curl_noise_scale: 1.1,
                    vortex_strength: 0.35,
                    rotation_speed_deg: [-160.0, 160.0],
                    size_range: [0.10, 0.20],
                    color_over_life: ColorGradient::from_stops(vec![
                        (0.0, [0.95, 0.62, 0.24, 0.0]),
                        (0.15, [0.95, 0.62, 0.24, 1.0]),
                        (0.8, [0.78, 0.35, 0.16, 1.0]),
                        (1.0, [0.55, 0.24, 0.12, 0.0]),
                    ]),
                    material: VfxMaterial {
                        blend: VfxBlendMode::Alpha,
                        texture: VfxTextureKind::Leaf,
                        emissive_hdr: 1.05,
                        ..Default::default()
                    },
                    ..Default::default()
                }],
                trails: Vec::new(),
                timeline: VfxTimeline::default(),
                graph: VfxGraph::default(),
                afterimage_enabled: false,
                afterimage_color: [0.9, 0.5, 0.2, 0.4],
                dissolve_target_mesh: 0.0,
            },
            Self::PowerTransformation => {
                let mut bp = Self::GoldenAscendingAura.build();
                bp.name = "Transformação Energética".to_string();
                bp.emitters[0].bursts.push(VfxBurst { time: 0.15, count: 220, repeat_interval: 3.5 });
                bp.trails.push(VfxTrailConfig {
                    name: "Onda de Transformação".to_string(),
                    kind: VfxRibbonKind::ShockwaveRing,
                    radius: 3.0,
                    width: 0.45,
                    duration: 1.75,
                    emissive_hdr: 4.0,
                    distortion_strength: 0.03,
                    color_gradient: ColorGradient::from_two([1.0, 0.90, 0.35, 1.0], [1.0, 0.45, 0.05, 0.0]),
                    ..Default::default()
                });
                bp.trails.push(VfxTrailConfig {
                    name: "Descarga Elétrica".to_string(),
                    kind: VfxRibbonKind::ElectricBeam,
                    local_offset: [-0.8, 1.5, 0.2],
                    end_offset: [1.6, -1.0, -0.3],
                    width: 0.09,
                    noise_amp: 0.24,
                    branches: 3,
                    emissive_hdr: 4.2,
                    texture: VfxTextureKind::LightningBolt,
                    color_gradient: ColorGradient::from_two([1.0, 0.95, 0.55, 1.0], [1.0, 0.65, 0.12, 0.2]),
                    ..Default::default()
                });
                bp
            }
        }
    }
}

fn build_aura(
    label: &str,
    primary: [f32; 4],
    secondary: [f32; 4],
    emissive: f32,
    with_lightning: bool,
    with_ribbon: bool,
) -> PresetBlueprint {
    let emitters = vec![
        VfxEmitter {
            name: format!("{label} · Chamas Ascendentes"),
            shape: EmissionShape::Cylinder { radius: 0.68, height: 1.55 },
            local_offset: [0.0, 0.8, 0.0],
            spawn_rate: 120.0,
            max_particles: 900,
            lifetime: [0.55, 1.15],
            velocity_dir: [0.0, 1.0, 0.0],
            speed: [1.2, 2.6],
            acceleration: [0.0, 1.8, 0.0],
            curl_noise_strength: 1.45,
            curl_noise_scale: 1.8,
            vortex_strength: 1.8,
            vortex_pull: 0.25,
            size_range: [0.22, 0.46],
            size_over_life: FloatCurve::from_points(vec![(0.0, 0.35), (0.3, 1.0), (1.0, 0.0)]),
            color_over_life: ColorGradient::from_stops(vec![
                (0.0, [1.0, 1.0, 1.0, 0.0]),
                (0.15, primary),
                (0.7, primary),
                (1.0, secondary),
            ]),
            material: VfxMaterial {
                blend: VfxBlendMode::Additive,
                render_mode: VfxRenderMode::Billboard,
                texture: VfxTextureKind::StylizedFlame,
                emissive_hdr: emissive,
                fresnel_power: 2.2,
                heat_distortion: 0.012,
                ..Default::default()
            },
            ..Default::default()
        },
        VfxEmitter {
            name: format!("{label} · Faíscas"),
            shape: EmissionShape::Cylinder { radius: 0.85, height: 1.65 },
            local_offset: [0.0, 0.8, 0.0],
            spawn_rate: 65.0,
            max_particles: 500,
            lifetime: [0.5, 1.2],
            velocity_dir: [0.0, 1.0, 0.0],
            speed: [1.8, 3.8],
            curl_noise_strength: 2.2,
            size_range: [0.06, 0.14],
            color_over_life: ColorGradient::from_two(primary, secondary),
            material: VfxMaterial {
                blend: VfxBlendMode::Additive,
                render_mode: VfxRenderMode::StretchedBillboard,
                texture: VfxTextureKind::AnimeSpark,
                emissive_hdr: emissive * 1.35,
                stretch_factor: 0.28,
                ..Default::default()
            },
            ..Default::default()
        },
    ];
    let mut trails = Vec::new();
    if with_ribbon {
        trails.push(VfxTrailConfig {
            name: format!("{label} · Anel Orbitante"),
            kind: VfxRibbonKind::EnergySpiral,
            local_offset: [0.0, 0.15, 0.0],
            radius: 0.88,
            length: 1.8,
            width: 0.15,
            spiral_turns: 2.4,
            emissive_hdr: emissive * 1.15,
            color_gradient: ColorGradient::from_two(primary, secondary),
            ..Default::default()
        });
    }
    if with_lightning {
        trails.push(VfxTrailConfig {
            name: format!("{label} · Raios"),
            kind: VfxRibbonKind::ElectricBeam,
            local_offset: [-0.65, 1.35, 0.1],
            end_offset: [1.3, -0.7, -0.2],
            width: 0.075,
            noise_amp: 0.18,
            branches: 2,
            flicker_hz: 20.0,
            emissive_hdr: emissive * 1.45,
            texture: VfxTextureKind::LightningBolt,
            color_gradient: ColorGradient::from_two([0.92, 0.96, 1.0, 1.0], primary),
            ..Default::default()
        });
    }
    let graph = VfxGraph::default_pipeline_from_emitter(&emitters[0]);
    PresetBlueprint {
        name: label.to_string(),
        emitters,
        trails,
        timeline: VfxTimeline::default(),
        graph,
        afterimage_enabled: false,
        afterimage_color: primary,
        dissolve_target_mesh: 0.0,
    }
}
