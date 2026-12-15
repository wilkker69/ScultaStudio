use crate::emitter::{EmissionShape, VfxBurst, VfxEmitter};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum VfxStage {
    Spawn,
    Initialize,
    Update,
    Render,
}

impl VfxStage {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Spawn => "Spawn",
            Self::Initialize => "Initialize",
            Self::Update => "Update",
            Self::Render => "Render",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum VfxPortType {
    Float,
    Vec3,
    Color,
    Flow,
    Texture,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum VfxNodeKind {
    // Utility / Math / Context
    Time,
    Random,
    Noise,
    CurlNoise,
    Gradient,
    FloatCurve,
    Vector,
    Add,
    Multiply,
    Lerp,
    Normalize,
    TextureSample,
    // Spawn
    SpawnRate,
    Burst,
    // Initialize
    SetPosition,
    SetVelocity,
    SetColor,
    SetLifetime,
    SetSize,
    // Update
    Gravity,
    Drag,
    Vortex,
    Attractor,
    Collision,
    // Render / Material
    Fresnel,
    Dissolve,
    Distortion,
    ParticleOutput,
    TrailOutput,
    MeshOutput,
}

impl VfxNodeKind {
    pub fn all() -> &'static [Self] {
        &[
            Self::Time,
            Self::Random,
            Self::Noise,
            Self::CurlNoise,
            Self::Gradient,
            Self::FloatCurve,
            Self::Vector,
            Self::Add,
            Self::Multiply,
            Self::Lerp,
            Self::Normalize,
            Self::Gravity,
            Self::Drag,
            Self::Vortex,
            Self::Attractor,
            Self::Collision,
            Self::SpawnRate,
            Self::Burst,
            Self::SetPosition,
            Self::SetVelocity,
            Self::SetColor,
            Self::SetLifetime,
            Self::SetSize,
            Self::TextureSample,
            Self::Fresnel,
            Self::Dissolve,
            Self::Distortion,
            Self::ParticleOutput,
            Self::TrailOutput,
            Self::MeshOutput,
        ]
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Time => "Time",
            Self::Random => "Random",
            Self::Noise => "Noise",
            Self::CurlNoise => "Curl Noise",
            Self::Gradient => "Gradient",
            Self::FloatCurve => "Float Curve",
            Self::Vector => "Vector",
            Self::Add => "Add",
            Self::Multiply => "Multiply",
            Self::Lerp => "Lerp",
            Self::Normalize => "Normalize",
            Self::Gravity => "Gravity",
            Self::Drag => "Drag",
            Self::Vortex => "Vortex",
            Self::Attractor => "Attractor",
            Self::Collision => "Collision",
            Self::SpawnRate => "Spawn Rate",
            Self::Burst => "Burst",
            Self::SetPosition => "Set Position",
            Self::SetVelocity => "Set Velocity",
            Self::SetColor => "Set Color",
            Self::SetLifetime => "Set Lifetime",
            Self::SetSize => "Set Size",
            Self::TextureSample => "Texture Sample",
            Self::Fresnel => "Fresnel",
            Self::Dissolve => "Dissolve",
            Self::Distortion => "Distortion",
            Self::ParticleOutput => "Particle Output",
            Self::TrailOutput => "Trail Output",
            Self::MeshOutput => "Mesh Output",
        }
    }

    pub fn stage(&self) -> VfxStage {
        match self {
            Self::SpawnRate | Self::Burst => VfxStage::Spawn,
            Self::SetPosition | Self::SetVelocity | Self::SetColor | Self::SetLifetime | Self::SetSize => VfxStage::Initialize,
            Self::Gravity | Self::Drag | Self::Vortex | Self::Attractor | Self::Collision
            | Self::Time | Self::Random | Self::Noise | Self::CurlNoise | Self::Gradient
            | Self::FloatCurve | Self::Vector | Self::Add | Self::Multiply | Self::Lerp | Self::Normalize => VfxStage::Update,
            Self::TextureSample | Self::Fresnel | Self::Dissolve | Self::Distortion
            | Self::ParticleOutput | Self::TrailOutput | Self::MeshOutput => VfxStage::Render,
        }
    }

    pub fn inputs(&self) -> &'static [(&'static str, VfxPortType)] {
        match self {
            Self::Time | Self::Random | Self::Vector | Self::TextureSample => &[],
            Self::Noise | Self::CurlNoise => &[("Scale", VfxPortType::Float)],
            Self::Gradient => &[("T", VfxPortType::Float)],
            Self::FloatCurve => &[("T", VfxPortType::Float)],
            Self::Add | Self::Multiply => &[("A", VfxPortType::Float), ("B", VfxPortType::Float)],
            Self::Lerp => &[("A", VfxPortType::Float), ("B", VfxPortType::Float), ("T", VfxPortType::Float)],
            Self::Normalize => &[("V", VfxPortType::Vec3)],
            Self::SpawnRate => &[("Rate", VfxPortType::Float)],
            Self::Burst => &[("Count", VfxPortType::Float)],
            Self::SetPosition => &[("Flow", VfxPortType::Flow), ("Pos", VfxPortType::Vec3)],
            Self::SetVelocity => &[("Flow", VfxPortType::Flow), ("Vel", VfxPortType::Vec3)],
            Self::SetColor => &[("Flow", VfxPortType::Flow), ("Color", VfxPortType::Color)],
            Self::SetLifetime => &[("Flow", VfxPortType::Flow), ("Life", VfxPortType::Float)],
            Self::SetSize => &[("Flow", VfxPortType::Flow), ("Size", VfxPortType::Float)],
            Self::Gravity => &[("Flow", VfxPortType::Flow), ("G", VfxPortType::Vec3)],
            Self::Drag => &[("Flow", VfxPortType::Flow), ("K", VfxPortType::Float)],
            Self::Vortex => &[("Flow", VfxPortType::Flow), ("Strength", VfxPortType::Float)],
            Self::Attractor => &[("Flow", VfxPortType::Flow), ("Target", VfxPortType::Vec3), ("Force", VfxPortType::Float)],
            Self::Collision => &[("Flow", VfxPortType::Flow), ("FloorY", VfxPortType::Float)],
            Self::Fresnel => &[("Power", VfxPortType::Float)],
            Self::Dissolve => &[("Amount", VfxPortType::Float)],
            Self::Distortion => &[("Strength", VfxPortType::Float)],
            Self::ParticleOutput | Self::TrailOutput | Self::MeshOutput => &[
                ("Flow", VfxPortType::Flow),
                ("Color", VfxPortType::Color),
                ("Size", VfxPortType::Float),
                ("Emissive", VfxPortType::Float),
            ],
        }
    }

    pub fn outputs(&self) -> &'static [(&'static str, VfxPortType)] {
        match self {
            Self::Time | Self::Random | Self::Noise | Self::Add | Self::Multiply | Self::Lerp
            | Self::Fresnel | Self::Dissolve | Self::Distortion => &[("Out", VfxPortType::Float)],
            Self::CurlNoise | Self::Vector | Self::Normalize => &[("Vec", VfxPortType::Vec3)],
            Self::Gradient => &[("Color", VfxPortType::Color)],
            Self::FloatCurve => &[("Val", VfxPortType::Float)],
            Self::TextureSample => &[("Tex", VfxPortType::Texture)],
            Self::SpawnRate | Self::Burst | Self::SetPosition | Self::SetVelocity | Self::SetColor
            | Self::SetLifetime | Self::SetSize | Self::Gravity | Self::Drag | Self::Vortex
            | Self::Attractor | Self::Collision => &[("Flow", VfxPortType::Flow)],
            Self::ParticleOutput | Self::TrailOutput | Self::MeshOutput => &[],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VfxNode {
    pub id: u32,
    pub kind: VfxNodeKind,
    pub pos: [f32; 2],
    pub float_param: f32,
    pub vec_param: [f32; 3],
    pub color_param: [f32; 4],
    pub collapsed: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VfxLink {
    pub id: u32,
    pub from_node: u32,
    pub from_port: usize,
    pub to_node: u32,
    pub to_port: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VfxGroup {
    pub id: u32,
    pub title: String,
    pub min: [f32; 2],
    pub size: [f32; 2],
    pub color: [u8; 4],
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VfxGraph {
    pub nodes: Vec<VfxNode>,
    pub links: Vec<VfxLink>,
    pub groups: Vec<VfxGroup>,
    pub next_id: u32,
}

impl Default for VfxGraph {
    fn default() -> Self {
        Self::default_pipeline_from_emitter(&VfxEmitter::default())
    }
}

impl VfxGraph {
    pub fn default_pipeline_from_emitter(e: &VfxEmitter) -> Self {
        let mut g = Self { nodes: Vec::new(), links: Vec::new(), groups: Vec::new(), next_id: 1 };
        let n_spawn = g.add_node(VfxNodeKind::SpawnRate, [40.0, 120.0], e.spawn_rate, [0.0; 3]);
        let n_pos = g.add_node(VfxNodeKind::SetPosition, [240.0, 100.0], 0.65, e.local_offset);
        let n_vel = g.add_node(VfxNodeKind::SetVelocity, [430.0, 100.0], e.speed[1], e.velocity_dir);
        let n_life = g.add_node(VfxNodeKind::SetLifetime, [620.0, 100.0], e.lifetime[1], [0.0; 3]);
        let n_curl = g.add_node(VfxNodeKind::CurlNoise, [430.0, 240.0], e.curl_noise_scale, [e.curl_noise_strength, 0.0, 0.0]);
        let n_vort = g.add_node(VfxNodeKind::Vortex, [810.0, 100.0], e.vortex_strength, e.vortex_axis);
        let n_grav = g.add_node(VfxNodeKind::Gravity, [1000.0, 100.0], 1.0, e.gravity);
        let n_col = g.add_node(VfxNodeKind::Gradient, [810.0, 240.0], 1.0, [0.0; 3]);
        if let Some(node) = g.nodes.iter_mut().find(|n| n.id == n_col) {
            node.color_param = e.color_over_life.sample(0.15);
        }
        let n_size = g.add_node(VfxNodeKind::FloatCurve, [1000.0, 240.0], e.size_range[1], [0.0; 3]);
        let n_out = g.add_node(VfxNodeKind::ParticleOutput, [1210.0, 130.0], e.material.emissive_hdr, [0.0; 3]);

        let _ = g.connect(n_spawn, 0, n_pos, 0);
        let _ = g.connect(n_pos, 0, n_vel, 0);
        let _ = g.connect(n_vel, 0, n_life, 0);
        let _ = g.connect(n_life, 0, n_vort, 0);
        let _ = g.connect(n_vort, 0, n_grav, 0);
        let _ = g.connect(n_grav, 0, n_out, 0);
        let _ = g.connect(n_curl, 0, n_vel, 1);
        let _ = g.connect(n_col, 0, n_out, 1);
        let _ = g.connect(n_size, 0, n_out, 2);

        g.groups = vec![
            VfxGroup { id: 900, title: "Spawn".to_string(), min: [20.0, 65.0], size: [190.0, 140.0], color: [240, 142, 36, 26] },
            VfxGroup { id: 901, title: "Initialize".to_string(), min: [220.0, 65.0], size: [570.0, 250.0], color: [56, 189, 248, 22] },
            VfxGroup { id: 902, title: "Update".to_string(), min: [795.0, 65.0], size: [390.0, 250.0], color: [34, 197, 94, 22] },
            VfxGroup { id: 903, title: "Render".to_string(), min: [1195.0, 65.0], size: [210.0, 200.0], color: [168, 85, 247, 26] },
        ];
        g
    }

    pub fn add_node(&mut self, kind: VfxNodeKind, pos: [f32; 2], float_param: f32, vec_param: [f32; 3]) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        self.nodes.push(VfxNode {
            id,
            kind,
            pos,
            float_param,
            vec_param,
            color_param: [1.0, 0.7, 0.25, 1.0],
            collapsed: false,
        });
        id
    }

    pub fn connect(&mut self, from_node: u32, from_port: usize, to_node: u32, to_port: usize) -> Result<(), String> {
        if from_node == to_node {
            return Err("Auto-conexão proibida".to_string());
        }
        let src = self.nodes.iter().find(|n| n.id == from_node).ok_or("Nó origem inexistente")?;
        let dst = self.nodes.iter().find(|n| n.id == to_node).ok_or("Nó destino inexistente")?;
        let out_t = src.kind.outputs().get(from_port).ok_or("Porta saída inválida")?.1;
        let in_t = dst.kind.inputs().get(to_port).ok_or("Porta entrada inválida")?.1;
        if !ports_compatible(out_t, in_t) {
            return Err(format!("Tipos incompatíveis: {out_t:?} -> {in_t:?}"));
        }
        self.links.retain(|l| !(l.to_node == to_node && l.to_port == to_port));
        let id = self.next_id;
        self.next_id += 1;
        self.links.push(VfxLink { id, from_node, from_port, to_node, to_port });
        if self.has_cycle() {
            self.links.pop();
            return Err("Ciclo detectado no grafo".to_string());
        }
        Ok(())
    }

    pub fn has_cycle(&self) -> bool {
        let mut adj: HashMap<u32, Vec<u32>> = HashMap::new();
        for l in &self.links {
            adj.entry(l.from_node).or_default().push(l.to_node);
        }
        let mut state: HashMap<u32, u8> = HashMap::new();
        fn dfs(u: u32, adj: &HashMap<u32, Vec<u32>>, state: &mut HashMap<u32, u8>) -> bool {
            state.insert(u, 1);
            if let Some(nbs) = adj.get(&u) {
                for &v in nbs {
                    let s = state.get(&v).copied().unwrap_or(0);
                    if s == 1 || (s == 0 && dfs(v, adj, state)) {
                        return true;
                    }
                }
            }
            state.insert(u, 2);
            false
        }
        for n in &self.nodes {
            if state.get(&n.id).copied().unwrap_or(0) == 0 && dfs(n.id, &adj, &mut state) {
                return true;
            }
        }
        false
    }

    pub fn validate(&self) -> Vec<String> {
        let mut errs = Vec::new();
        if self.has_cycle() {
            errs.push("Grafo contém ciclo".to_string());
        }
        let has_output = self.nodes.iter().any(|n| {
            matches!(n.kind, VfxNodeKind::ParticleOutput | VfxNodeKind::TrailOutput | VfxNodeKind::MeshOutput)
        });
        if !has_output {
            errs.push("Adicione um nó Output (Particle/Trail/Mesh Output)".to_string());
        }
        let ids: HashSet<u32> = self.nodes.iter().map(|n| n.id).collect();
        for l in &self.links {
            if !ids.contains(&l.from_node) || !ids.contains(&l.to_node) {
                errs.push(format!("Link {} aponta para nó removido", l.id));
            }
        }
        errs
    }

    /// Compiles node graph parameters back onto the live emitter & material.
    pub fn compile_into_emitter(&self, emitter: &mut VfxEmitter) {
        let mut map: HashMap<u32, &VfxNode> = HashMap::new();
        for n in &self.nodes {
            map.insert(n.id, n);
        }

        // Resolve scalar/vector chain helpers for connected math nodes
        let eval_float = |node_id: u32| -> f32 {
            let Some(n) = map.get(&node_id) else { return 1.0 };
            let read_in = |port: usize, def: f32| -> f32 {
                self.links
                    .iter()
                    .find(|l| l.to_node == node_id && l.to_port == port)
                    .and_then(|l| map.get(&l.from_node))
                    .map(|src| src.float_param)
                    .unwrap_or(def)
            };
            match n.kind {
                VfxNodeKind::Add => read_in(0, n.float_param) + read_in(1, 0.0),
                VfxNodeKind::Multiply => read_in(0, n.float_param) * read_in(1, 1.0),
                VfxNodeKind::Lerp => {
                    let a = read_in(0, 0.0);
                    let b = read_in(1, n.float_param);
                    let t = read_in(2, 0.5).clamp(0.0, 1.0);
                    a + (b - a) * t
                }
                _ => n.float_param,
            }
        };

        for n in &self.nodes {
            match n.kind {
                VfxNodeKind::SpawnRate => {
                    let rate = self.links.iter().find(|l| l.to_node == n.id && l.to_port == 0).map_or(n.float_param, |l| eval_float(l.from_node));
                    emitter.spawn_rate = rate.max(0.0);
                }
                VfxNodeKind::Burst => {
                    let count = n.float_param.max(1.0) as u32;
                    if let Some(first) = emitter.bursts.first_mut() {
                        first.count = count;
                    } else {
                        emitter.bursts.push(VfxBurst { time: 0.0, count, repeat_interval: 0.0 });
                    }
                }
                VfxNodeKind::SetPosition => {
                    emitter.local_offset = n.vec_param;
                    if let EmissionShape::Sphere { radius, .. } = &mut emitter.shape {
                        *radius = n.float_param.max(0.05);
                    }
                }
                VfxNodeKind::SetVelocity => {
                    let spd = n.float_param.max(0.0);
                    emitter.speed = [spd * 0.45, spd];
                    if glam::Vec3::from_array(n.vec_param).length_squared() > 1e-5 {
                        emitter.velocity_dir = n.vec_param;
                    }
                }
                VfxNodeKind::SetLifetime => {
                    let l = n.float_param.max(0.08);
                    emitter.lifetime = [l * 0.55, l];
                }
                VfxNodeKind::SetSize | VfxNodeKind::FloatCurve => {
                    let s = eval_float(n.id).max(0.01);
                    emitter.size_range = [s * 0.45, s];
                }
                VfxNodeKind::Gravity => {
                    emitter.gravity = [n.vec_param[0] * n.float_param, n.vec_param[1] * n.float_param, n.vec_param[2] * n.float_param];
                }
                VfxNodeKind::Drag => emitter.drag = n.float_param.max(0.0),
                VfxNodeKind::Vortex => {
                    emitter.vortex_strength = n.float_param;
                    if glam::Vec3::from_array(n.vec_param).length_squared() > 1e-5 {
                        emitter.vortex_axis = n.vec_param;
                    }
                }
                VfxNodeKind::Attractor => {
                    emitter.attractor_pos = n.vec_param;
                    emitter.attractor_strength = n.float_param;
                }
                VfxNodeKind::Collision => {
                    emitter.collision_enabled = n.float_param >= 0.5;
                    emitter.collision_y = n.vec_param[1];
                }
                VfxNodeKind::CurlNoise => {
                    emitter.curl_noise_scale = n.float_param.max(0.1);
                    emitter.curl_noise_strength = n.vec_param[0].max(0.0);
                }
                VfxNodeKind::Noise => {
                    emitter.turbulence_freq = n.float_param.max(0.1);
                    emitter.turbulence_strength = n.vec_param[0].max(0.0);
                }
                VfxNodeKind::Fresnel => emitter.material.fresnel_power = n.float_param.max(0.5),
                VfxNodeKind::Dissolve => emitter.material.dissolve_amount = n.float_param.clamp(0.0, 1.0),
                VfxNodeKind::Distortion => emitter.material.distortion_strength = n.float_param.clamp(0.0, 0.2),
                VfxNodeKind::Gradient => {
                    if let Some(first) = emitter.color_over_life.stops.first_mut() {
                        first.color = n.color_param;
                    }
                }
                VfxNodeKind::ParticleOutput | VfxNodeKind::TrailOutput | VfxNodeKind::MeshOutput => {
                    emitter.material.emissive_hdr = n.float_param.max(0.2);
                }
                _ => {}
            }
        }
    }
}

pub fn ports_compatible(out_t: VfxPortType, in_t: VfxPortType) -> bool {
    out_t == in_t || (out_t == VfxPortType::Vec3 && in_t == VfxPortType::Float)
}
