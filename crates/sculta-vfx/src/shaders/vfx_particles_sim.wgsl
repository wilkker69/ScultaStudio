struct Particle {
    pos_age: vec4<f32>,
    vel_life: vec4<f32>,
    color: vec4<f32>,
    size_rot_seed: vec4<f32>,
    aux: vec4<f32>,
};

struct IndirectArgs {
    vertex_count: u32,
    instance_count: atomic<u32>,
    first_vertex: u32,
    first_instance: u32,
};

struct SimUniform {
    emitter_model: mat4x4<f32>,
    params0: vec4<f32>,     // x=dt, y=time, z=spawn_count, w=max_particles
    params1: vec4<f32>,     // x=shape_id, y=shape_r1, z=shape_r2, w=seed
    box_extents: vec4<f32>, // xyz=extents, w=cone_rad
    vel_params: vec4<f32>,  // xyz=vel_dir, w=speed_min
    vel_range: vec4<f32>,   // x=speed_max, y=life_min, z=life_max, w=drag
    gravity_acc: vec4<f32>, // xyz=gravity+accel, w=turb_strength
    noise_vort: vec4<f32>,  // x=turb_freq, y=curl_strength, z=curl_scale, w=vortex_strength
    vortex_axis: vec4<f32>, // xyz=axis, w=vortex_pull
    attractor: vec4<f32>,   // xyz=pos, w=strength
    collision: vec4<f32>,   // x=enabled, y=floor_y, z=bounce, w=size_min
    size_rot: vec4<f32>,    // x=size_max, y=rot_min, z=rot_max, w=rot_vel
    flip_info: vec4<f32>,   // x=flip_total, y=flip_fps, z=vec_field_strength, w=stretch
    vec_field: vec4<f32>,   // xyz=dir, w=reset_flag
    size_lut: array<vec4<f32>, 2>,
    opacity_lut: array<vec4<f32>, 2>,
    vel_lut: array<vec4<f32>, 2>,
    color_lut: array<vec4<f32>, 8>,
};

@group(0) @binding(0) var<uniform> sim: SimUniform;
@group(0) @binding(1) var<storage, read_write> pool: array<Particle>;
@group(0) @binding(2) var<storage, read_write> live_out: array<Particle>;
@group(0) @binding(3) var<storage, read_write> indirect: IndirectArgs;

fn hash_u32(v_in: u32) -> u32 {
    var x = v_in;
    x = x ^ (x >> 16u);
    x = x * 0x85ebca6bu;
    x = x ^ (x >> 13u);
    x = x * 0xc2b2ae35u;
    x = x ^ (x >> 16u);
    return x;
}

fn rand01(seed: u32) -> f32 {
    return f32(hash_u32(seed) & 0x00ffffffu) / 16777215.0;
}

fn eval_lut8(lut: array<vec4<f32>, 2>, t: f32) -> f32 {
    let f = clamp(t, 0.0, 1.0) * 7.0;
    let i0 = min(u32(floor(f)), 7u);
    let i1 = min(i0 + 1u, 7u);
    let frac = f - f32(i0);
    let a = lut[i0 >> 2u][i0 & 3u];
    let b = lut[i1 >> 2u][i1 & 3u];
    return mix(a, b, frac);
}

fn eval_color_lut(t: f32) -> vec4<f32> {
    let f = clamp(t, 0.0, 1.0) * 7.0;
    let i0 = min(u32(floor(f)), 7u);
    let i1 = min(i0 + 1u, 7u);
    return mix(sim.color_lut[i0], sim.color_lut[i1], f - f32(i0));
}

fn sample_curl(p: vec3<f32>, t: f32) -> vec3<f32> {
    let px = p.x + t * 0.65;
    let py = p.y - t * 0.45;
    let pz = p.z + t * 0.55;
    let v = vec3<f32>(
        sin(py * 1.7 + pz * 1.3) - cos(pz * 2.1 - py),
        sin(pz * 1.5 - px * 1.4) + cos(px * 1.9 + pz) * 0.4,
        cos(px * 1.6 + py * 1.8) - sin(py * 2.2 - px),
    );
    let l = length(v);
    return select(vec3<f32>(0.0), v / max(l, 1e-4), l > 1e-4);
}

fn rand_dir(s0: u32) -> vec3<f32> {
    let u = rand01(s0) * 2.0 - 1.0;
    let a = rand01(s0 + 11u) * 6.2831853;
    let s = sqrt(max(1.0 - u * u, 0.0));
    return vec3<f32>(s * cos(a), u, s * sin(a));
}

@compute @workgroup_size(64)
fn cs_reset(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x == 0u) {
        atomicStore(&indirect.instance_count, 0u);
    }
    let idx = gid.x;
    if (idx < u32(sim.params0.w)) {
        pool[idx].aux.w = 0.0;
    }
}

@compute @workgroup_size(64)
fn cs_step(@builtin(global_invocation_id) gid: vec3<u32>) {
    let idx = gid.x;
    let max_p = u32(sim.params0.w);
    if (idx >= max_p) {
        return;
    }

    var p = pool[idx];
    let dt = sim.params0.x;
    let time = sim.params0.y;
    let alive = p.aux.w > 0.5;

    if (alive && dt > 0.0) {
        p.pos_age.w += dt;
        if (p.pos_age.w >= p.vel_life.w) {
            p.aux.w = 0.0;
        }
    } else if (!alive && sim.params0.z > 0.5) {
        // Probabilistic deterministic respawn inside pool when dead
        let tick = u32(time * 600.0);
        let h = rand01(idx * 977u + tick * 131u + u32(sim.params1.w));
        let prob = clamp(sim.params0.z / max(f32(max_p), 1.0), 0.0, 0.45);
        if (h < prob) {
            let rs = idx * 1973u + tick * 7919u + u32(sim.params1.w);
            let shape = u32(sim.params1.x + 0.5);
            let r1 = sim.params1.y;
            let r2 = sim.params1.z;
            var lp = vec3<f32>(0.0);
            var ln = rand_dir(rs);

            if (shape == 1u) {
                let d = rand_dir(rs + 1u);
                lp = d * r1 * pow(rand01(rs + 2u), 0.3333);
                ln = d;
            } else if (shape == 2u) {
                var d = rand_dir(rs + 1u);
                d.y = abs(d.y);
                lp = d * r1 * pow(rand01(rs + 2u), 0.3333);
                ln = d;
            } else if (shape == 3u) {
                let a = rand01(rs + 1u) * 6.2831853;
                let rr = r1 * sqrt(rand01(rs + 2u));
                lp = vec3<f32>(cos(a) * rr, 0.0, sin(a) * rr);
                let sp = sin(sim.box_extents.w) * sqrt(rand01(rs + 3u));
                ln = normalize(vec3<f32>(cos(a) * sp, 1.0, sin(a) * sp));
            } else if (shape == 4u) {
                lp = vec3<f32>(
                    (rand01(rs + 1u) * 2.0 - 1.0) * sim.box_extents.x,
                    (rand01(rs + 2u) * 2.0 - 1.0) * sim.box_extents.y,
                    (rand01(rs + 3u) * 2.0 - 1.0) * sim.box_extents.z,
                );
                ln = normalize(lp + vec3<f32>(0.0, 0.001, 0.0));
            } else if (shape == 5u || shape == 6u) {
                let a = rand01(rs + 1u) * 6.2831853;
                let rr = select(r1 * sqrt(rand01(rs + 2u)), mix(r1, r2, rand01(rs + 2u)), shape == 6u);
                ln = vec3<f32>(cos(a), 0.0, sin(a));
                lp = ln * rr;
            } else if (shape == 7u) {
                let a = rand01(rs + 1u) * 6.2831853;
                let rr = r1 * sqrt(rand01(rs + 2u));
                ln = vec3<f32>(cos(a), 0.0, sin(a));
                lp = vec3<f32>(ln.x * rr, (rand01(rs + 3u) - 0.5) * r2, ln.z * rr);
            }

            let wp = (sim.emitter_model * vec4<f32>(lp, 1.0)).xyz;
            let wd = normalize((sim.emitter_model * vec4<f32>(sim.vel_params.xyz, 0.0)).xyz + vec3<f32>(0.0, 1e-5, 0.0));
            let wn = normalize((sim.emitter_model * vec4<f32>(ln, 0.0)).xyz + vec3<f32>(0.0, 1e-5, 0.0));
            let spd = mix(sim.vel_params.w, sim.vel_range.x, rand01(rs + 4u));
            let vel = wd * spd + wn * sim.flip_info.w;

            p.pos_age = vec4<f32>(wp, 0.0);
            p.vel_life = vec4<f32>(vel, mix(sim.vel_range.y, sim.vel_range.z, rand01(rs + 5u)));
            let sb = mix(sim.collision.w, sim.size_rot.x, rand01(rs + 6u));
            p.size_rot_seed = vec4<f32>(sb, mix(sim.size_rot.y, sim.size_rot.z, rand01(rs + 7u)), sim.size_rot.w, rand01(rs + 8u));
            p.aux = vec4<f32>(0.0, sb, 0.0, 1.0);
            p.color = eval_color_lut(0.0);
        }
    }

    if (p.aux.w > 0.5 && dt > 0.0) {
        let u = clamp(p.pos_age.w / max(p.vel_life.w, 1e-4), 0.0, 1.0);
        var vel = p.vel_life.xyz + sim.gravity_acc.xyz * dt;
        let pos = p.pos_age.xyz;

        if (abs(sim.noise_vort.y) > 1e-4) {
            vel += sample_curl(pos * sim.noise_vort.z, time) * (sim.noise_vort.y * dt);
        }
        if (abs(sim.attractor.w) > 1e-4) {
            let tgt = (sim.emitter_model * vec4<f32>(sim.attractor.xyz, 1.0)).xyz;
            let d = tgt - pos;
            let dist = max(length(d), 0.15);
            vel += (d / dist) * (sim.attractor.w * dt / (1.0 + dist * 0.35));
        }
        if (abs(sim.noise_vort.w) > 1e-4) {
            let org = (sim.emitter_model * vec4<f32>(0.0, 0.0, 0.0, 1.0)).xyz;
            let axis = normalize((sim.emitter_model * vec4<f32>(sim.vortex_axis.xyz, 0.0)).xyz + vec3<f32>(0.0, 1e-5, 0.0));
            let rel = pos - org;
            let tang = cross(axis, rel);
            let radial = rel - axis * dot(rel, axis);
            vel += (tang * sim.noise_vort.w - radial * sim.vortex_axis.w) * dt;
        }
        if (abs(sim.flip_info.z) > 1e-4) {
            vel += sim.vec_field.xyz * (sim.flip_info.z * dt);
        }

        vel *= clamp(1.0 - sim.vel_range.w * dt, 0.0, 1.0);
        let vm = max(eval_lut8(sim.vel_lut, u), 0.05);
        var next_p = pos + vel * (dt * vm);

        if (sim.collision.x > 0.5 && next_p.y < sim.collision.y) {
            next_p.y = sim.collision.y;
            if (vel.y < 0.0) {
                vel.y = -vel.y * sim.collision.z;
            }
            vel.x *= 0.85;
            vel.z *= 0.85;
        }

        p.pos_age = vec4<f32>(next_p, p.pos_age.w);
        p.vel_life = vec4<f32>(vel, p.vel_life.w);
        p.size_rot_seed.y += p.size_rot_seed.z * dt;
        p.size_rot_seed.x = max(p.aux.y * eval_lut8(sim.size_lut, u), 0.002);
        var c = eval_color_lut(u);
        c.a *= eval_lut8(sim.opacity_lut, u);
        p.color = c;
    }

    pool[idx] = p;
    if (p.aux.w > 0.5) {
        let out_i = atomicAdd(&indirect.instance_count, 1u);
        live_out[out_i] = p;
    }
}
