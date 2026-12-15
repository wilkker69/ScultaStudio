use crate::curves::{ColorGradient, FloatCurve};
use crate::material::VfxMaterial;
use crate::timeline::VfxAttachTarget;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum EmissionShape {
    Point,
    Sphere { radius: f32, shell_only: bool },
    Hemisphere { radius: f32 },
    Cone { angle_deg: f32, radius: f32 },
    Box { extents: [f32; 3] },
    Circle { radius: f32 },
    Ring { inner_radius: f32, outer_radius: f32 },
    Cylinder { radius: f32, height: f32 },
    MeshSurface { node_name: String },
    Spline { points: Vec<[f32; 3]> },
    BoneAttachment { bone_name: String },
}

impl Default for EmissionShape {
    fn default() -> Self {
        Self::Sphere { radius: 0.65, shell_only: false }
    }
}

impl EmissionShape {
    pub fn shape_id(&self) -> u32 {
        match self {
            Self::Point => 0,
            Self::Sphere { .. } => 1,
            Self::Hemisphere { .. } => 2,
            Self::Cone { .. } => 3,
            Self::Box { .. } => 4,
            Self::Circle { .. } => 5,
            Self::Ring { .. } => 6,
            Self::Cylinder { .. } => 7,
            Self::MeshSurface { .. } => 8,
            Self::Spline { .. } => 9,
            Self::BoneAttachment { .. } => 10,
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Point => "Point",
            Self::Sphere { .. } => "Sphere",
            Self::Hemisphere { .. } => "Hemisphere",
            Self::Cone { .. } => "Cone",
            Self::Box { .. } => "Box",
            Self::Circle { .. } => "Circle",
            Self::Ring { .. } => "Ring",
            Self::Cylinder { .. } => "Cylinder",
            Self::MeshSurface { .. } => "Mesh Surface",
            Self::Spline { .. } => "Spline",
            Self::BoneAttachment { .. } => "Bone Attachment",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VfxBurst {
    pub time: f32,
    pub count: u32,
    pub repeat_interval: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VfxEmitter {
    pub name: String,
    pub enabled: bool,
    pub solo: bool,
    pub muted: bool,
    pub shape: EmissionShape,
    pub attach_target: VfxAttachTarget,
    pub local_offset: [f32; 3],
    pub spawn_rate: f32,
    pub bursts: Vec<VfxBurst>,
    pub max_particles: u32,
    pub lifetime: [f32; 2],
    pub velocity_dir: [f32; 3],
    pub speed: [f32; 2],
    pub radial_speed: f32,
    pub gravity: [f32; 3],
    pub acceleration: [f32; 3],
    pub drag: f32,
    pub turbulence_strength: f32,
    pub turbulence_freq: f32,
    pub curl_noise_strength: f32,
    pub curl_noise_scale: f32,
    pub vector_field_dir: [f32; 3],
    pub vector_field_strength: f32,
    pub attractor_pos: [f32; 3],
    pub attractor_strength: f32,
    pub vortex_axis: [f32; 3],
    pub vortex_strength: f32,
    pub vortex_pull: f32,
    pub collision_enabled: bool,
    pub collision_y: f32,
    pub collision_bounce: f32,
    pub size_range: [f32; 2],
    pub rotation_init_deg: [f32; 2],
    pub rotation_speed_deg: [f32; 2],
    pub size_over_life: FloatCurve,
    pub color_over_life: ColorGradient,
    pub opacity_over_life: FloatCurve,
    pub velocity_over_life: FloatCurve,
    pub random_seed_offset: u64,
    pub material: VfxMaterial,
    #[serde(skip)]
    pub surface_samples: Vec<([f32; 3], [f32; 3])>,
}

impl Default for VfxEmitter {
    fn default() -> Self {
        Self {
            name: "Emitter Principal".to_string(),
            enabled: true,
            solo: false,
            muted: false,
            shape: EmissionShape::Sphere { radius: 0.75, shell_only: false },
            attach_target: VfxAttachTarget::Global,
            local_offset: [0.0, 0.0, 0.0],
            spawn_rate: 80.0,
            bursts: Vec::new(),
            max_particles: 800,
            lifetime: [0.8, 1.8],
            velocity_dir: [0.0, 1.0, 0.0],
            speed: [0.4, 1.4],
            radial_speed: 0.15,
            gravity: [0.0, 0.0, 0.0],
            acceleration: [0.0, 0.25, 0.0],
            drag: 0.35,
            turbulence_strength: 0.45,
            turbulence_freq: 1.6,
            curl_noise_strength: 0.6,
            curl_noise_scale: 1.4,
            vector_field_dir: [0.0, 1.0, 0.0],
            vector_field_strength: 0.0,
            attractor_pos: [0.0, 1.0, 0.0],
            attractor_strength: 0.0,
            vortex_axis: [0.0, 1.0, 0.0],
            vortex_strength: 0.8,
            vortex_pull: 0.15,
            collision_enabled: false,
            collision_y: 0.0,
            collision_bounce: 0.45,
            size_range: [0.12, 0.28],
            rotation_init_deg: [0.0, 360.0],
            rotation_speed_deg: [-60.0, 60.0],
            size_over_life: FloatCurve::from_points(vec![(0.0, 0.2), (0.25, 1.0), (1.0, 0.0)]),
            color_over_life: ColorGradient::from_two([0.25, 0.72, 1.0, 1.0], [0.08, 0.28, 0.95, 0.0]),
            opacity_over_life: FloatCurve::from_points(vec![(0.0, 0.0), (0.18, 1.0), (0.85, 0.7), (1.0, 0.0)]),
            velocity_over_life: FloatCurve::constant(1.0),
            random_seed_offset: 17,
            material: VfxMaterial::default(),
            surface_samples: Vec::new(),
        }
    }
}
