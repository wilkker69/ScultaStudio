use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum VfxBlendMode {
    Alpha,
    Additive,
    Premultiplied,
    Multiplicative,
}

impl Default for VfxBlendMode {
    fn default() -> Self {
        Self::Additive
    }
}

impl VfxBlendMode {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Alpha => "Alpha",
            Self::Additive => "Additive (HDR)",
            Self::Premultiplied => "Premultiplied",
            Self::Multiplicative => "Multiplicative",
        }
    }

    pub fn all() -> &'static [VfxBlendMode] {
        &[Self::Alpha, Self::Additive, Self::Premultiplied, Self::Multiplicative]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum VfxRenderMode {
    Billboard,
    StretchedBillboard,
    MeshSphere,
    MeshShard,
    MeshRing,
    MeshQuad,
    TrailRibbon,
}

impl Default for VfxRenderMode {
    fn default() -> Self {
        Self::Billboard
    }
}

impl VfxRenderMode {
    pub fn all() -> &'static [Self] {
        &[
            Self::Billboard,
            Self::StretchedBillboard,
            Self::MeshSphere,
            Self::MeshShard,
            Self::MeshRing,
            Self::MeshQuad,
            Self::TrailRibbon,
        ]
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Billboard => "Billboard",
            Self::StretchedBillboard => "Stretch Billboard",
            Self::MeshSphere => "Mesh Esfera/Orbe",
            Self::MeshShard => "Mesh Fragmento/Cristal",
            Self::MeshRing => "Mesh Anel/Onda",
            Self::MeshQuad => "Mesh Plano/Runa",
            Self::TrailRibbon => "Ribbon / Trail",
        }
    }
}

/// 16 tiles organized in a 4x4 procedural anime sprite atlas (512px per tile = 2048x2048)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u32)]
pub enum VfxTextureKind {
    SoftGlow = 0,
    AnimeSpark = 1,
    StylizedFlame = 2,
    SmokePuff = 3,
    MagicRune = 4,
    SlashArc = 5,
    LightningBolt = 6,
    IceCrystal = 7,
    CosmicStar = 8,
    Leaf = 9,
    ShockwaveRing = 10,
    EnergyNoise = 11,
    RainStreak = 12,
    SpeedLine = 13,
    PortalSwirl = 14,
    HealCross = 15,
}

impl Default for VfxTextureKind {
    fn default() -> Self {
        Self::SoftGlow
    }
}

impl VfxTextureKind {
    pub fn tile_index(&self) -> u32 {
        *self as u32
    }

    pub fn all() -> &'static [Self] {
        &[
            Self::SoftGlow,
            Self::AnimeSpark,
            Self::StylizedFlame,
            Self::SmokePuff,
            Self::MagicRune,
            Self::SlashArc,
            Self::LightningBolt,
            Self::IceCrystal,
            Self::CosmicStar,
            Self::Leaf,
            Self::ShockwaveRing,
            Self::EnergyNoise,
            Self::RainStreak,
            Self::SpeedLine,
            Self::PortalSwirl,
            Self::HealCross,
        ]
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VfxMaterial {
    pub blend: VfxBlendMode,
    pub render_mode: VfxRenderMode,
    pub texture: VfxTextureKind,
    pub emissive_hdr: f32,
    pub soft_particle_fade: f32,
    pub depth_fade_distance: f32,
    pub flipbook_cols: u32,
    pub flipbook_rows: u32,
    pub flipbook_fps: f32,
    pub uv_scroll: [f32; 2],
    pub uv_scale: [f32; 2],
    pub fresnel_power: f32,
    pub fresnel_color: [f32; 4],
    pub rim_strength: f32,
    pub dissolve_amount: f32,
    pub dissolve_edge_width: f32,
    pub dissolve_edge_color: [f32; 4],
    pub distortion_strength: f32,
    pub heat_distortion: f32,
    pub noise_scale: f32,
    pub noise_speed: f32,
    pub gradient_map_enabled: bool,
    pub color_primary: [f32; 4],
    pub color_secondary: [f32; 4],
    pub stretch_factor: f32,
    pub billboard_align_velocity: bool,
    pub unlit_cel_steps: u32,
}

impl Default for VfxMaterial {
    fn default() -> Self {
        Self {
            blend: VfxBlendMode::Additive,
            render_mode: VfxRenderMode::Billboard,
            texture: VfxTextureKind::SoftGlow,
            emissive_hdr: 2.2,
            soft_particle_fade: 0.35,
            depth_fade_distance: 0.35,
            flipbook_cols: 1,
            flipbook_rows: 1,
            flipbook_fps: 0.0,
            uv_scroll: [0.0, 0.0],
            uv_scale: [1.0, 1.0],
            fresnel_power: 2.2,
            fresnel_color: [0.45, 0.82, 1.0, 1.0],
            rim_strength: 0.45,
            dissolve_amount: 0.0,
            dissolve_edge_width: 0.08,
            dissolve_edge_color: [1.0, 0.55, 0.15, 1.0],
            distortion_strength: 0.0,
            heat_distortion: 0.0,
            noise_scale: 3.5,
            noise_speed: 1.4,
            gradient_map_enabled: false,
            color_primary: [0.22, 0.68, 1.0, 1.0],
            color_secondary: [0.05, 0.12, 0.45, 1.0],
            stretch_factor: 0.18,
            billboard_align_velocity: false,
            unlit_cel_steps: 0,
        }
    }
}
