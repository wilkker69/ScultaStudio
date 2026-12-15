use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum GraphicsPreset {
    IntelUhd730,
    Economico,
    Equilibrado,
    Alto,
    Ultra,
    Personalizado,
}

impl GraphicsPreset {
    pub fn auto_for_adapter(adapter_name: &str) -> Self {
        let lower = adapter_name.to_lowercase();
        if lower.contains("intel")
            && (lower.contains("uhd") || lower.contains("iris") || lower.contains("hd graphics"))
        {
            Self::IntelUhd730
        } else {
            Self::Equilibrado
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::IntelUhd730 => "Intel UHD 730 (Auto)",
            Self::Economico => "Econômico",
            Self::Equilibrado => "Equilibrado",
            Self::Alto => "Alto",
            Self::Ultra => "Ultra",
            Self::Personalizado => "Personalizado",
        }
    }

    pub fn settings(&self) -> GraphicsSettings {
        match self {
            Self::IntelUhd730 => GraphicsSettings {
                preset: *self,
                msaa_samples: 1,
                fxaa_enabled: true,
                shadow_map_size: 1024,
                shadow_pcf_quality: 2,
                shadow_anim_interval: 2,
                max_texture_dim: 1024,
                render_scale: 1.0,
                adaptive_orbit_scale: 1.0,
                fast_nav_shading: false,
                lod_bias: LodBias::Auto,
                ao_strength: 0.85,
                bloom_enabled: true,
                render_on_demand: true,
                pause_when_minimized: true,
                batch_static_meshes: true,
                use_instancing: true,
                frustum_culling: true,
                target_fps: 60,
            },
            Self::Economico => GraphicsSettings {
                preset: *self,
                msaa_samples: 1,
                fxaa_enabled: false,
                shadow_map_size: 0,
                shadow_pcf_quality: 0,
                shadow_anim_interval: 4,
                max_texture_dim: 512,
                render_scale: 0.75,
                adaptive_orbit_scale: 0.75,
                fast_nav_shading: false,
                lod_bias: LodBias::Lod1,
                ao_strength: 0.6,
                bloom_enabled: false,
                render_on_demand: true,
                pause_when_minimized: true,
                batch_static_meshes: true,
                use_instancing: true,
                frustum_culling: true,
                target_fps: 60,
            },
            Self::Equilibrado => GraphicsSettings {
                preset: *self,
                msaa_samples: 1,
                fxaa_enabled: true,
                shadow_map_size: 1024,
                shadow_pcf_quality: 2,
                shadow_anim_interval: 1,
                max_texture_dim: 1024,
                render_scale: 1.0,
                adaptive_orbit_scale: 1.0,
                fast_nav_shading: false,
                lod_bias: LodBias::Auto,
                ao_strength: 1.0,
                bloom_enabled: false,
                render_on_demand: true,
                pause_when_minimized: true,
                batch_static_meshes: true,
                use_instancing: true,
                frustum_culling: true,
                target_fps: 60,
            },
            Self::Alto => GraphicsSettings {
                preset: *self,
                msaa_samples: 4,
                fxaa_enabled: false,
                shadow_map_size: 2048,
                shadow_pcf_quality: 3,
                shadow_anim_interval: 1,
                max_texture_dim: 2048,
                render_scale: 1.0,
                adaptive_orbit_scale: 1.0,
                fast_nav_shading: false,
                lod_bias: LodBias::Lod0,
                ao_strength: 1.0,
                bloom_enabled: true,
                render_on_demand: true,
                pause_when_minimized: true,
                batch_static_meshes: true,
                use_instancing: true,
                frustum_culling: true,
                target_fps: 60,
            },
            Self::Ultra => GraphicsSettings {
                preset: *self,
                msaa_samples: 4,
                fxaa_enabled: false,
                shadow_map_size: 2048,
                shadow_pcf_quality: 3,
                shadow_anim_interval: 1,
                max_texture_dim: 4096,
                render_scale: 1.0,
                adaptive_orbit_scale: 1.0,
                fast_nav_shading: false,
                lod_bias: LodBias::Lod0,
                ao_strength: 1.0,
                bloom_enabled: true,
                render_on_demand: true,
                pause_when_minimized: true,
                batch_static_meshes: true,
                use_instancing: true,
                frustum_culling: true,
                target_fps: 60,
            },
            Self::Personalizado => Self::IntelUhd730.settings(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LodBias {
    Auto,
    Lod0,
    Lod1,
    Lod2,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GraphicsSettings {
    pub preset: GraphicsPreset,
    pub msaa_samples: u32,
    pub fxaa_enabled: bool,
    pub shadow_map_size: u32,
    /// 0=off, 1=1-tap, 2=4-tap Poisson, 3=9-tap 3x3 PCF
    pub shadow_pcf_quality: u8,
    pub shadow_anim_interval: u32,
    pub max_texture_dim: u32,
    pub render_scale: f32,
    pub adaptive_orbit_scale: f32,
    pub fast_nav_shading: bool,
    pub lod_bias: LodBias,
    pub ao_strength: f32,
    pub bloom_enabled: bool,
    pub render_on_demand: bool,
    pub pause_when_minimized: bool,
    pub batch_static_meshes: bool,
    pub use_instancing: bool,
    pub frustum_culling: bool,
    pub target_fps: u32,
}

impl Default for GraphicsSettings {
    fn default() -> Self {
        GraphicsPreset::IntelUhd730.settings()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShadingMode {
    Solid = 0,
    MaterialPreview = 1,
    Rendered = 2,
    Wireframe = 3,
    XRay = 4,
    Clay = 5,
    MatCap = 6,
    UvChecker = 7,
    Normals = 8,
    FaceOrientation = 9,
    TextureMaps = 10,
}

impl ShadingMode {
    pub fn all() -> &'static [ShadingMode] {
        &[
            Self::Solid,
            Self::MaterialPreview,
            Self::Rendered,
            Self::Wireframe,
            Self::XRay,
            Self::Clay,
            Self::MatCap,
            Self::UvChecker,
            Self::Normals,
            Self::FaceOrientation,
            Self::TextureMaps,
        ]
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Solid => "Solid",
            Self::MaterialPreview => "Material Preview",
            Self::Rendered => "Rendered",
            Self::Wireframe => "Wireframe",
            Self::XRay => "X-Ray",
            Self::Clay => "Clay",
            Self::MatCap => "MatCap",
            Self::UvChecker => "UV Checker",
            Self::Normals => "Normais",
            Self::FaceOrientation => "Orientação",
            Self::TextureMaps => "Mapas",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TextureChannelView {
    All = 0,
    Albedo = 1,
    Normal = 2,
    Roughness = 3,
    Metallic = 4,
    Ao = 5,
}
