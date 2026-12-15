use crate::emitter::{EmissionShape, VfxEmitter};
use crate::particle::{VfxParticle, VfxParticleGpu};
use glam::{Mat4, Vec3};
use serde::{Deserialize, Serialize};
use std::f32::consts::TAU;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VfxEmitterState {
    pub spawn_accum: f32,
    pub last_burst_time: f32,
    pub rng_state: u64,
    pub particles: Vec<VfxParticle>,
    pub next_slot: usize,
}

impl Default for VfxEmitterState {
    fn default() -> Self {
        Self {
            spawn_accum: 0.0,
            last_burst_time: -1.0,
            rng_state: 1,
            particles: Vec::new(),
            next_slot: 0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct VfxCheckpoint {
    pub time: f32,
    pub states: Vec<VfxEmitterState>,
}

/// Deterministic CPU simulation + checkpoint system for exact seeking and CPU fallback
#[derive(Clone, Debug, Default)]
pub struct VfxSimulation {
    pub seed: u64,
    pub time: f32,
    pub emitters: Vec<VfxEmitterState>,
    pub checkpoints: Vec<VfxCheckpoint>,
    pub last_checkpoint_time: f32,
}

impl VfxSimulation {
    pub fn reset(&mut self, seed: u64, emitter_configs: &[VfxEmitter]) {
        self.seed = seed.max(1);
        self.time = 0.0;
        self.last_checkpoint_time = -1.0;
        self.checkpoints.clear();
        self.emitters.clear();
        for (i, e) in emitter_configs.iter().enumerate() {
            let cap = e.max_particles.clamp(16, 20_000) as usize;
            self.emitters.push(VfxEmitterState {
                spawn_accum: 0.0,
                last_burst_time: -1.0,
                rng_state: self.seed ^ e.random_seed_offset.wrapping_add((i as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15)),
                particles: vec![VfxParticle::default(); cap],
                next_slot: 0,
            });
        }
    }

    pub fn ensure_emitter_count(&mut self, seed: u64, emitter_configs: &[VfxEmitter]) {
        if self.emitters.len() != emitter_configs.len() {
            self.reset(seed, emitter_configs);
            return;
        }
        for (i, e) in emitter_configs.iter().enumerate() {
            let cap = e.max_particles.clamp(16, 20_000) as usize;
            if self.emitters[i].particles.len() != cap {
                self.emitters[i].particles.resize(cap, VfxParticle::default());
                self.emitters[i].next_slot %= cap.max(1);
            }
        }
    }

    /// Deterministic step with fixed substeps so `seek()` + replay matches identically.
    pub fn step(
        &mut self,
        dt: f32,
        emitter_configs: &[VfxEmitter],
        emitter_transforms: &[Mat4],
        rate_scale: f32,
        budget_scale: f32,
    ) {
        self.ensure_emitter_count(self.seed, emitter_configs);
        let any_solo = emitter_configs.iter().any(|e| e.solo);
        let prev_time = self.time;
        self.time += dt.max(0.0);

        for (ei, cfg) in emitter_configs.iter().enumerate() {
            let active = cfg.enabled && !cfg.muted && (!any_solo || cfg.solo);
            let state = &mut self.emitters[ei];
            let world_mat = emitter_transforms.get(ei).copied().unwrap_or(Mat4::IDENTITY);
            let scale_mag = world_mat.x_axis.length().max(0.1);
            let effective_cap = ((cfg.max_particles as f32 * budget_scale).round() as usize)
                .clamp(8, state.particles.len().max(8));

            // 1) Integrate living particles
            for p in state.particles.iter_mut().take(effective_cap) {
                if !p.alive {
                    continue;
                }
                p.age += dt;
                if p.age >= p.lifetime {
                    p.alive = false;
                    continue;
                }
                let u = (p.age / p.lifetime.max(1e-4)).clamp(0.0, 1.0);
                let acc = (Vec3::from_array(cfg.gravity) + Vec3::from_array(cfg.acceleration)) * scale_mag;
                let mut vel = Vec3::from_array(p.vel);
                vel += acc * dt;

                // Curl noise / turbulence perturbation
                let pos = Vec3::from_array(p.pos);
                if cfg.curl_noise_strength.abs() > 1e-4 {
                    vel += sample_curl_noise(pos * (cfg.curl_noise_scale / scale_mag), self.time) * (cfg.curl_noise_strength * scale_mag * dt);
                }
                if cfg.turbulence_strength.abs() > 1e-4 {
                    vel += sample_turbulence(pos * (cfg.turbulence_freq / scale_mag), self.time + p.seed * 7.0) * (cfg.turbulence_strength * scale_mag * dt);
                }
                if cfg.vector_field_strength.abs() > 1e-4 {
                    vel += Vec3::from_array(cfg.vector_field_dir).normalize_or(Vec3::Y) * (cfg.vector_field_strength * scale_mag * dt);
                }
                if cfg.attractor_strength.abs() > 1e-4 {
                    let target = world_mat.transform_point3(Vec3::from_array(cfg.attractor_pos));
                    let d = target - pos;
                    let dist = d.length().max(0.15);
                    vel += (d / dist) * (cfg.attractor_strength * scale_mag * dt / (1.0 + dist * 0.35));
                }
                if cfg.vortex_strength.abs() > 1e-4 {
                    let origin = world_mat.transform_point3(Vec3::ZERO);
                    let axis = (world_mat.transform_vector3(Vec3::from_array(cfg.vortex_axis))).normalize_or(Vec3::Y);
                    let rel = pos - origin;
                    let tang = axis.cross(rel);
                    let radial = rel - axis * rel.dot(axis);
                    vel += (tang * cfg.vortex_strength - radial * cfg.vortex_pull) * dt;
                }

                // Drag & velocity curve
                let damp = (1.0 - cfg.drag * dt).clamp(0.0, 1.0);
                vel *= damp;
                let v_mul = cfg.velocity_over_life.sample(u).max(0.05);
                let mut next_pos = pos + vel * (dt * v_mul);

                let scaled_coll_y = cfg.collision_y * scale_mag;
                if cfg.collision_enabled && next_pos.y < scaled_coll_y {
                    next_pos.y = scaled_coll_y;
                    if vel.y < 0.0 {
                        vel.y = -vel.y * cfg.collision_bounce;
                    }
                    vel.x *= 0.85;
                    vel.z *= 0.85;
                }

                p.pos = next_pos.to_array();
                p.vel = vel.to_array();
                p.rot += p.rot_vel * dt;
                p.size = (p.size_base * cfg.size_over_life.sample(u)).max(0.002);

                let mut c = cfg.color_over_life.sample(u);
                c[3] *= cfg.opacity_over_life.sample(u);
                p.color = c;

                let total_frames = (cfg.material.flipbook_cols * cfg.material.flipbook_rows).max(1) as f32;
                if total_frames > 1.5 {
                    p.flipbook_frame = if cfg.material.flipbook_fps > 0.1 {
                        (p.age * cfg.material.flipbook_fps) % total_frames
                    } else {
                        u * (total_frames - 0.01)
                    };
                }
            }

            if !active || dt <= 0.0 {
                continue;
            }

            // 2) Continuous + Burst spawning
            state.spawn_accum += cfg.spawn_rate * rate_scale * budget_scale * dt;
            let mut to_spawn = state.spawn_accum.floor() as u32;
            state.spawn_accum -= to_spawn as f32;

            for b in &cfg.bursts {
                if b.repeat_interval <= 0.0 {
                    if prev_time <= b.time && self.time > b.time && (state.last_burst_time - b.time).abs() > 1e-4 {
                        to_spawn += ((b.count as f32 * budget_scale).round() as u32).max(1);
                        state.last_burst_time = b.time;
                    }
                } else {
                    let prev_n = ((prev_time - b.time) / b.repeat_interval).floor();
                    let cur_n = ((self.time - b.time) / b.repeat_interval).floor();
                    if self.time >= b.time && cur_n > prev_n {
                        to_spawn += ((b.count as f32 * budget_scale).round() as u32).max(1);
                    }
                }
            }

            let offset_mat = world_mat * Mat4::from_translation(Vec3::from_array(cfg.local_offset));
            for _ in 0..to_spawn.min(effective_cap as u32) {
                let slot = find_dead_or_oldest(&state.particles[..effective_cap], &mut state.next_slot);
                let p = spawn_particle_cpu(cfg, &offset_mat, &mut state.rng_state);
                state.particles[slot] = p;
            }
        }

        // Save lightweight deterministic checkpoints every 1.0s (capped to 16)
        if self.time - self.last_checkpoint_time >= 1.0 {
            self.last_checkpoint_time = self.time;
            if self.checkpoints.len() >= 16 {
                self.checkpoints.remove(0);
            }
            self.checkpoints.push(VfxCheckpoint {
                time: self.time,
                states: self.emitters.clone(),
            });
        }
    }

    /// Instant rewind/seek using closest checkpoint before `target_time` + deterministic fixed-step catchup
    pub fn seek(
        &mut self,
        target_time: f32,
        emitter_configs: &[VfxEmitter],
        emitter_transforms: &[Mat4],
        rate_scale: f32,
        budget_scale: f32,
    ) {
        let target = target_time.max(0.0);
        if let Some(cp_pos) = self.checkpoints.iter().rposition(|c| c.time <= target) {
            let cp = self.checkpoints[cp_pos].clone();
            self.time = cp.time;
            self.emitters = cp.states;
        } else {
            self.reset(self.seed, emitter_configs);
        }
        let step_dt = 1.0 / 60.0;
        let mut rem = target - self.time;
        let max_steps = 600;
        let mut steps = 0;
        while rem > 1e-4 && steps < max_steps {
            let dt = rem.min(step_dt);
            self.step(dt, emitter_configs, emitter_transforms, rate_scale, budget_scale);
            rem -= dt;
            steps += 1;
        }
    }

    pub fn live_count(&self) -> usize {
        self.emitters
            .iter()
            .map(|e| e.particles.iter().filter(|p| p.alive).count())
            .sum()
    }

    pub fn fill_gpu_particles(&self, emitter_idx: usize, out: &mut Vec<VfxParticleGpu>) {
        out.clear();
        if let Some(st) = self.emitters.get(emitter_idx) {
            for p in &st.particles {
                if !p.alive {
                    continue;
                }
                out.push(VfxParticleGpu {
                    pos_age: [p.pos[0], p.pos[1], p.pos[2], p.age],
                    vel_life: [p.vel[0], p.vel[1], p.vel[2], p.lifetime],
                    color: p.color,
                    size_rot_seed: [p.size, p.rot, p.rot_vel, p.seed],
                    aux: [p.flipbook_frame, p.size_base, emitter_idx as f32, 1.0],
                });
            }
        }
    }
}

fn find_dead_or_oldest(slice: &[VfxParticle], cursor: &mut usize) -> usize {
    let n = slice.len().max(1);
    for _ in 0..n {
        let i = *cursor % n;
        *cursor = (*cursor + 1) % n;
        if !slice[i].alive {
            return i;
        }
    }
    let i = *cursor % n;
    *cursor = (*cursor + 1) % n;
    i
}

#[inline]
pub fn next_rand(state: &mut u64) -> f32 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    ((z >> 40) as f32) / ((1u32 << 24) as f32)
}

fn rand_range(state: &mut u64, min: f32, max: f32) -> f32 {
    min + (max - min) * next_rand(state)
}

fn rand_unit_vec(state: &mut u64) -> Vec3 {
    let u = next_rand(state) * 2.0 - 1.0;
    let theta = next_rand(state) * TAU;
    let s = (1.0 - u * u).max(0.0).sqrt();
    Vec3::new(s * theta.cos(), u, s * theta.sin())
}

fn spawn_particle_cpu(cfg: &VfxEmitter, world_mat: &Mat4, rng: &mut u64) -> VfxParticle {
    let (local_pos, local_normal) = match &cfg.shape {
        EmissionShape::Point | EmissionShape::BoneAttachment { .. } => (Vec3::ZERO, rand_unit_vec(rng)),
        EmissionShape::Sphere { radius, shell_only } => {
            let dir = rand_unit_vec(rng);
            let r = if *shell_only { *radius } else { *radius * next_rand(rng).cbrt() };
            (dir * r, dir)
        }
        EmissionShape::Hemisphere { radius } => {
            let mut dir = rand_unit_vec(rng);
            dir.y = dir.y.abs();
            let r = *radius * next_rand(rng).cbrt();
            (dir * r, dir)
        }
        EmissionShape::Cone { angle_deg, radius } => {
            let ang = next_rand(rng) * TAU;
            let rad = *radius * next_rand(rng).sqrt();
            let pos = Vec3::new(ang.cos() * rad, 0.0, ang.sin() * rad);
            let spread = angle_deg.to_radians().sin() * next_rand(rng).sqrt();
            let dir = Vec3::new(ang.cos() * spread, 1.0, ang.sin() * spread).normalize();
            (pos, dir)
        }
        EmissionShape::Box { extents } => {
            let p = Vec3::new(
                (next_rand(rng) * 2.0 - 1.0) * extents[0],
                (next_rand(rng) * 2.0 - 1.0) * extents[1],
                (next_rand(rng) * 2.0 - 1.0) * extents[2],
            );
            (p, p.normalize_or(Vec3::Y))
        }
        EmissionShape::Circle { radius } => {
            let ang = next_rand(rng) * TAU;
            let r = *radius * next_rand(rng).sqrt();
            let dir = Vec3::new(ang.cos(), 0.0, ang.sin());
            (dir * r, dir)
        }
        EmissionShape::Ring { inner_radius, outer_radius } => {
            let ang = next_rand(rng) * TAU;
            let r = rand_range(rng, *inner_radius, *outer_radius);
            let dir = Vec3::new(ang.cos(), 0.0, ang.sin());
            (dir * r, dir)
        }
        EmissionShape::Cylinder { radius, height } => {
            let ang = next_rand(rng) * TAU;
            let r = *radius * next_rand(rng).sqrt();
            let y = (next_rand(rng) - 0.5) * height;
            let dir = Vec3::new(ang.cos(), 0.0, ang.sin());
            (Vec3::new(dir.x * r, y, dir.z * r), dir)
        }
        EmissionShape::MeshSurface { .. } => {
            if cfg.surface_samples.is_empty() {
                let d = rand_unit_vec(rng);
                (d * 0.5, d)
            } else {
                let idx = (next_rand(rng) * cfg.surface_samples.len() as f32) as usize % cfg.surface_samples.len();
                let (p, n) = cfg.surface_samples[idx];
                (Vec3::from_array(p), Vec3::from_array(n).normalize_or(Vec3::Y))
            }
        }
        EmissionShape::Spline { points } => {
            if points.len() < 2 {
                (points.first().copied().map(Vec3::from_array).unwrap_or(Vec3::ZERO), Vec3::Y)
            } else {
                let t = next_rand(rng) * (points.len() - 1) as f32;
                let idx = (t.floor() as usize).min(points.len() - 2);
                let f = t - idx as f32;
                let a = Vec3::from_array(points[idx]);
                let b = Vec3::from_array(points[idx + 1]);
                (a.lerp(b, f), (b - a).normalize_or(Vec3::Y))
            }
        }
    };

    let wp = world_mat.transform_point3(local_pos);
    let scale_mag = world_mat.x_axis.length().max(0.1);
    let base_dir = world_mat.transform_vector3(Vec3::from_array(cfg.velocity_dir)).normalize_or(Vec3::Y);
    let wn = world_mat.transform_vector3(local_normal).normalize_or(Vec3::Y);
    let spd = rand_range(rng, cfg.speed[0], cfg.speed[1]) * scale_mag;
    let vel = base_dir * spd + wn * (cfg.radial_speed * scale_mag);

    let life = rand_range(rng, cfg.lifetime[0].max(0.05), cfg.lifetime[1].max(0.1));
    let size_base = rand_range(rng, cfg.size_range[0], cfg.size_range[1]).max(0.005) * scale_mag;
    let mut color = cfg.color_over_life.sample(0.0);
    color[3] *= cfg.opacity_over_life.sample(0.0);

    VfxParticle {
        pos: wp.to_array(),
        vel: vel.to_array(),
        age: 0.0,
        lifetime: life,
        size: size_base * cfg.size_over_life.sample(0.0),
        size_base,
        rot: rand_range(rng, cfg.rotation_init_deg[0], cfg.rotation_init_deg[1]).to_radians(),
        rot_vel: rand_range(rng, cfg.rotation_speed_deg[0], cfg.rotation_speed_deg[1]).to_radians(),
        seed: next_rand(rng),
        color,
        flipbook_frame: 0.0,
        stretch: cfg.material.stretch_factor,
        alive: true,
    }
}

fn sample_curl_noise(p: Vec3, t: f32) -> Vec3 {
    let px = p.x + t * 0.65;
    let py = p.y - t * 0.45;
    let pz = p.z + t * 0.55;
    Vec3::new(
        (py * 1.7 + pz * 1.3).sin() - (pz * 2.1 - py).cos(),
        (pz * 1.5 - px * 1.4).sin() + (px * 1.9 + pz).cos() * 0.4,
        (px * 1.6 + py * 1.8).cos() - (py * 2.2 - px).sin(),
    )
    .normalize_or(Vec3::ZERO)
}

fn sample_turbulence(p: Vec3, t: f32) -> Vec3 {
    Vec3::new(
        (p.y * 2.3 + t * 2.1).sin() * (p.z * 1.9 - t).cos(),
        (p.z * 2.1 - t * 1.8).sin() * (p.x * 2.4 + t).cos(),
        (p.x * 2.7 + t * 1.5).sin() * (p.y * 1.6 - t).cos(),
    )
}
