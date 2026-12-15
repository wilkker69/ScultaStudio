/// Generates a crisp 1024x1024 procedural 4x4 RGBA sprite atlas covering all 16 `VfxTextureKind` tiles.
pub struct VfxCache {
    pub atlas_width: u32,
    pub atlas_height: u32,
    pub atlas_rgba: Vec<u8>,
    pub gpu_budget_ms: f32,
}

impl Default for VfxCache {
    fn default() -> Self {
        Self::new()
    }
}

impl VfxCache {
    pub fn new() -> Self {
        let tile = 256u32; // 4x4 => 1024x1024 crisp mip-mapped atlas (4 MB RGBA, ultra-fast on UHD 730)
        let w = tile * 4;
        let h = tile * 4;
        let mut rgba = vec![0u8; (w * h * 4) as usize];

        for ty in 0..4u32 {
            for tx in 0..4u32 {
                let kind = ty * 4 + tx;
                for py in 0..tile {
                    for px in 0..tile {
                        let u = (px as f32 + 0.5) / tile as f32;
                        let v = (py as f32 + 0.5) / tile as f32;
                        let (r, g, b, a) = eval_tile_pixel(kind, u, v);
                        let gx = tx * tile + px;
                        let gy = ty * tile + py;
                        let idx = ((gy * w + gx) * 4) as usize;
                        rgba[idx] = (r.clamp(0.0, 1.0) * 255.0) as u8;
                        rgba[idx + 1] = (g.clamp(0.0, 1.0) * 255.0) as u8;
                        rgba[idx + 2] = (b.clamp(0.0, 1.0) * 255.0) as u8;
                        rgba[idx + 3] = (a.clamp(0.0, 1.0) * 255.0) as u8;
                    }
                }
            }
        }

        Self {
            atlas_width: w,
            atlas_height: h,
            atlas_rgba: rgba,
            gpu_budget_ms: 4.5,
        }
    }
}

fn hash2(x: i32, y: i32) -> f32 {
    let mut n = x.wrapping_mul(374761393).wrapping_add(y.wrapping_mul(668265263));
    n = (n ^ (n >> 13)).wrapping_mul(1274126177);
    ((n ^ (n >> 16)) as u32 & 0xFFFF) as f32 / 65535.0
}

fn value_noise(x: f32, y: f32) -> f32 {
    let xi = x.floor() as i32;
    let yi = y.floor() as i32;
    let xf = x - x.floor();
    let yf = y - y.floor();
    let u = xf * xf * (3.0 - 2.0 * xf);
    let v = yf * yf * (3.0 - 2.0 * yf);
    let a = hash2(xi, yi);
    let b = hash2(xi + 1, yi);
    let c = hash2(xi, yi + 1);
    let d = hash2(xi + 1, yi + 1);
    a + (b - a) * u + (c - a) * v + (a - b - c + d) * u * v
}

fn fbm(mut x: f32, mut y: f32) -> f32 {
    let mut sum = 0.0;
    let mut amp = 0.5;
    for _ in 0..4 {
        sum += value_noise(x, y) * amp;
        x *= 2.03;
        y *= 2.03;
        amp *= 0.5;
    }
    sum
}

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn eval_tile_pixel(kind: u32, u: f32, v: f32) -> (f32, f32, f32, f32) {
    let cx = u * 2.0 - 1.0;
    let cy = v * 2.0 - 1.0;
    let r = (cx * cx + cy * cy).sqrt();
    let ang = cy.atan2(cx);

    match kind {
        // 0: SoftGlow (pure linear alpha mask so Rgba8UnormSrgb + SrcAlpha doesn't crush brightness)
        0 => {
            let a = (1.0 - smoothstep(0.06, 0.96, r)).powf(1.35);
            let core = (1.0 - smoothstep(0.0, 0.42, r)).powf(1.2);
            let alpha = (a * 0.72 + core * 0.45).clamp(0.0, 1.0);
            (1.0, 1.0, 1.0, alpha)
        }
        // 1: AnimeSpark (crisp 4-point anime glint + bright core)
        1 => {
            let core = 1.0 - smoothstep(0.0, 0.34, r);
            let rays_x = (1.0 - smoothstep(0.0, 0.22, cy.abs() * (1.0 + cx.abs() * 1.8))) * (1.0 - smoothstep(0.45, 0.98, cx.abs()));
            let rays_y = (1.0 - smoothstep(0.0, 0.22, cx.abs() * (1.0 + cy.abs() * 1.8))) * (1.0 - smoothstep(0.45, 0.98, cy.abs()));
            let a = (core * 0.95 + rays_x.max(rays_y) * 0.9).clamp(0.0, 1.0);
            (1.0, 1.0, 1.0, a)
        }
        // 2: StylizedFlame (teardrop flame silhouette with FBM edge)
        2 => {
            let w = (1.0 - (v - 0.1).clamp(0.0, 0.9) * 0.85) * 0.65;
            let n = (fbm(u * 5.0, v * 5.0 + 3.1) - 0.5) * 0.28;
            let dist = (cx / w.max(0.12)).powi(2) + ((cy - 0.1) / 0.85).powi(2) + n;
            let outer = 1.0 - smoothstep(0.55, 0.92, dist);
            let inner = 1.0 - smoothstep(0.18, 0.42, dist);
            let val = (outer * 0.75 + inner * 0.45).min(1.0);
            (val, val * (0.7 + 0.3 * inner), val * (0.4 + 0.6 * inner), outer)
        }
        // 3: SmokePuff (cel-shaded billowing cloud)
        3 => {
            let n = fbm(u * 4.5 + 1.2, v * 4.5 + 2.4);
            let d = r - 0.28 * (n - 0.5);
            let a = 1.0 - smoothstep(0.48, 0.78, d);
            let shade = 0.68 + 0.32 * smoothstep(0.35, 0.7, n - cy * 0.25);
            (shade, shade, shade, a)
        }
        // 4: MagicRune (concentric anime magic circle with geometric glyphs)
        4 => {
            let ring_outer = 1.0 - smoothstep(0.015, 0.045, (r - 0.86).abs());
            let ring_mid = 1.0 - smoothstep(0.012, 0.038, (r - 0.64).abs());
            let ring_in = 1.0 - smoothstep(0.012, 0.032, (r - 0.34).abs());
            // Hexagram + rune ticks
            let a1 = (ang * 3.0).cos().abs();
            let a2 = ((ang + std::f32::consts::FRAC_PI_3) * 3.0).cos().abs();
            let tri1 = 1.0 - smoothstep(0.015, 0.045, (r * a1.max(0.25) - 0.38).abs());
            let tri2 = 1.0 - smoothstep(0.015, 0.045, (r * a2.max(0.25) - 0.38).abs());
            let glyphs = if r > 0.68 && r < 0.82 && ((ang * 12.0).sin() > 0.35) { 0.85 } else { 0.0 };
            let a = (ring_outer + ring_mid + ring_in + (tri1 + tri2) * (1.0 - smoothstep(0.75, 0.9, r)) + glyphs).clamp(0.0, 1.0);
            (a, a, a, a)
        }
        // 5: SlashArc (crescent energy blade)
        5 => {
            let c1 = ((cx).powi(2) + (cy - 0.1).powi(2)).sqrt();
            let c2 = ((cx).powi(2) + (cy - 0.38).powi(2)).sqrt();
            let crescent = (1.0 - smoothstep(0.78, 0.86, c1)) * smoothstep(0.56, 0.72, c2);
            let streak = 0.75 + 0.25 * fbm(u * 10.0, v * 4.0);
            let a = (crescent * streak).clamp(0.0, 1.0);
            (a, a, a, a)
        }
        // 6: LightningBolt (sharp horizontal jagged glow for ribbon UVs)
        6 => {
            let core = 1.0 - smoothstep(0.04, 0.22, cy.abs());
            let halo = (1.0 - smoothstep(0.05, 0.9, cy.abs())).powf(1.8);
            let n = 0.7 + 0.3 * fbm(u * 12.0, v * 4.0);
            let lum = (core * 1.0 + halo * 0.55) * n;
            (lum.min(1.0), lum.min(1.0), lum.min(1.0), (core + halo * 0.7).clamp(0.0, 1.0))
        }
        // 7: IceCrystal (sharp hexagonal diamond shard)
        7 => {
            let hex = (cx.abs() * 0.866 + cy.abs() * 0.5).max(cy.abs());
            let shard = (cx.abs() * 1.6).max(cy.abs() * 0.85);
            let d = hex * 0.45 + shard * 0.55;
            let body = 1.0 - smoothstep(0.52, 0.62, d);
            let facet = 0.65 + 0.35 * ((cx * 3.0 - cy * 2.0).sin().abs());
            (facet, facet, 1.0, body)
        }
        // 8: CosmicStar (nebula glow + diffraction spikes)
        8 => {
            let core = 1.0 - smoothstep(0.0, 0.40, r);
            let halo = (1.0 - smoothstep(0.1, 0.96, r)).powf(1.45);
            let diag = 1.0 - smoothstep(0.04, 0.22, (cx - cy).abs().min((cx + cy).abs()));
            let cross = 1.0 - smoothstep(0.03, 0.18, cx.abs().min(cy.abs()));
            let a = (core + halo * 0.6 + diag.max(cross) * 0.65 * (1.0 - r * 0.85)).clamp(0.0, 1.0);
            (1.0, 1.0, 1.0, a)
        }
        // 9: Leaf (organic sakura / wind leaf silhouette)
        9 => {
            let lx = cx * 0.85 + cy * 0.52;
            let ly = -cx * 0.52 + cy * 0.85;
            let env = (lx * 1.1).powi(2) + (ly * (1.7 + lx * 0.35)).powi(2);
            let notch = 1.0 - smoothstep(0.0, 0.08, (lx - 0.75).max(0.0) + (0.08 - ly.abs()).max(0.0));
            let a = ((1.0 - smoothstep(0.56, 0.66, env)) * notch).clamp(0.0, 1.0);
            let vein = 0.82 + 0.18 * (1.0 - smoothstep(0.0, 0.07, ly.abs()));
            (vein, vein, vein, a)
        }
        // 10: ShockwaveRing (annulus pulse)
        10 => {
            let band = 1.0 - smoothstep(0.04, 0.22, (r - 0.68).abs());
            let inner_tail = (1.0 - smoothstep(0.0, 0.30, (0.68 - r).max(0.0))) * step_range(r, 0.36, 0.68);
            let a = (band + inner_tail * 0.5).clamp(0.0, 1.0);
            (1.0, 1.0, 1.0, a)
        }
        // 11: EnergyNoise (seamless tileable turbulence noise for ribbons/dissolve)
        11 => {
            let n = fbm(u * 6.0, v * 6.0);
            let streak = 1.0 - smoothstep(0.38, 0.98, cy.abs());
            let val = (0.55 + 0.45 * n).clamp(0.0, 1.0);
            (val, val, val, (streak * (0.45 + 0.55 * n)).clamp(0.0, 1.0))
        }
        // 12: RainStreak
        12 => {
            let line = 1.0 - smoothstep(0.04, 0.15, cx.abs());
            let vfade = 1.0 - smoothstep(0.4, 0.99, cy.abs());
            let a = (line * vfade).clamp(0.0, 1.0);
            (1.0, 1.0, 1.0, a)
        }
        // 13: SpeedLine (tapered anime motion dash)
        13 => {
            let taper = smoothstep(-0.95, 0.0, cx) * (1.0 - smoothstep(0.2, 0.98, cx));
            let core = 1.0 - smoothstep(0.03, 0.22 * taper.max(0.08), cy.abs());
            let a = (core * taper).clamp(0.0, 1.0);
            (1.0, 1.0, 1.0, a)
        }
        // 14: PortalSwirl (vortex spiral galaxy disc)
        14 => {
            let spiral = (ang * 3.0 + r * 14.0).sin() * 0.5 + 0.5;
            let ring = (1.0 - smoothstep(0.15, 0.96, r)) * (0.5 + 0.5 * spiral);
            let rim = 1.0 - smoothstep(0.03, 0.2, (r - 0.72).abs());
            let a = (ring + rim * 0.75).clamp(0.0, 1.0);
            (1.0, 1.0, 1.0, a)
        }
        // 15: HealCross (anime sparkle + soft cross)
        _ => {
            let cross = ((1.0 - smoothstep(0.16, 0.26, cx.abs())) * (1.0 - smoothstep(0.55, 0.65, cy.abs())))
                .max((1.0 - smoothstep(0.16, 0.26, cy.abs())) * (1.0 - smoothstep(0.55, 0.65, cx.abs())));
            let glow = (1.0 - smoothstep(0.1, 0.92, r)).powf(1.45) * 0.65;
            let a = (cross + glow).clamp(0.0, 1.0);
            (1.0, 1.0, 1.0, a)
        }
    }
}

fn step_range(x: f32, a: f32, b: f32) -> f32 {
    if x >= a && x <= b { 1.0 } else { 0.0 }
}
