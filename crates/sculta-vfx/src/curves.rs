use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GradientStop {
    pub t: f32,
    pub color: [f32; 4], // linear RGBA
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ColorGradient {
    pub stops: Vec<GradientStop>,
}

impl Default for ColorGradient {
    fn default() -> Self {
        Self {
            stops: vec![
                GradientStop { t: 0.0, color: [1.0, 1.0, 1.0, 1.0] },
                GradientStop { t: 1.0, color: [1.0, 1.0, 1.0, 0.0] },
            ],
        }
    }
}

impl ColorGradient {
    pub fn from_two(c0: [f32; 4], c1: [f32; 4]) -> Self {
        Self {
            stops: vec![
                GradientStop { t: 0.0, color: c0 },
                GradientStop { t: 0.55, color: c0 },
                GradientStop { t: 1.0, color: c1 },
            ],
        }
    }

    pub fn from_stops(mut stops: Vec<(f32, [f32; 4])>) -> Self {
        stops.sort_by(|a, b| a.0.total_cmp(&b.0));
        Self {
            stops: stops
                .into_iter()
                .map(|(t, color)| GradientStop { t: t.clamp(0.0, 1.0), color })
                .collect(),
        }
    }

    pub fn sort(&mut self) {
        self.stops.sort_by(|a, b| a.t.total_cmp(&b.t));
    }

    pub fn sample(&self, t: f32) -> [f32; 4] {
        let t = t.clamp(0.0, 1.0);
        if self.stops.is_empty() {
            return [1.0; 4];
        }
        if t <= self.stops[0].t {
            return self.stops[0].color;
        }
        for w in self.stops.windows(2) {
            if t <= w[1].t {
                let span = (w[1].t - w[0].t).max(1e-5);
                let f = ((t - w[0].t) / span).clamp(0.0, 1.0);
                return [
                    w[0].color[0] + (w[1].color[0] - w[0].color[0]) * f,
                    w[0].color[1] + (w[1].color[1] - w[0].color[1]) * f,
                    w[0].color[2] + (w[1].color[2] - w[0].color[2]) * f,
                    w[0].color[3] + (w[1].color[3] - w[0].color[3]) * f,
                ];
            }
        }
        self.stops.last().map(|s| s.color).unwrap_or([1.0; 4])
    }

    pub fn bake_lut8(&self) -> [[f32; 4]; 8] {
        let mut out = [[1.0; 4]; 8];
        for (i, slot) in out.iter_mut().enumerate() {
            *slot = self.sample(i as f32 / 7.0);
        }
        out
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CurveKey {
    pub t: f32,
    pub value: f32,
    pub in_tangent: f32,
    pub out_tangent: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FloatCurve {
    pub keys: Vec<CurveKey>,
}

impl Default for FloatCurve {
    fn default() -> Self {
        Self::constant(1.0)
    }
}

impl FloatCurve {
    pub fn constant(v: f32) -> Self {
        Self {
            keys: vec![
                CurveKey { t: 0.0, value: v, in_tangent: 0.0, out_tangent: 0.0 },
                CurveKey { t: 1.0, value: v, in_tangent: 0.0, out_tangent: 0.0 },
            ],
        }
    }

    pub fn from_points(pts: Vec<(f32, f32)>) -> Self {
        let mut out = Self {
            keys: pts
                .into_iter()
                .map(|(t, value)| CurveKey {
                    t: t.clamp(0.0, 1.0),
                    value,
                    in_tangent: 0.0,
                    out_tangent: 0.0,
                })
                .collect(),
        };
        out.sort();
        out.auto_tangents();
        out
    }

    pub fn sort(&mut self) {
        self.keys.sort_by(|a, b| a.t.total_cmp(&b.t));
    }

    pub fn auto_tangents(&mut self) {
        let n = self.keys.len();
        if n < 2 {
            return;
        }
        for i in 0..n {
            let slope = if i == 0 {
                let dt = (self.keys[1].t - self.keys[0].t).max(1e-4);
                (self.keys[1].value - self.keys[0].value) / dt
            } else if i + 1 == n {
                let dt = (self.keys[i].t - self.keys[i - 1].t).max(1e-4);
                (self.keys[i].value - self.keys[i - 1].value) / dt
            } else {
                let dt = (self.keys[i + 1].t - self.keys[i - 1].t).max(1e-4);
                (self.keys[i + 1].value - self.keys[i - 1].value) / dt
            };
            self.keys[i].in_tangent = slope;
            self.keys[i].out_tangent = slope;
        }
    }

    pub fn sample(&self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        if self.keys.is_empty() {
            return 1.0;
        }
        if t <= self.keys[0].t {
            return self.keys[0].value;
        }
        for w in self.keys.windows(2) {
            if t <= w[1].t {
                let dt = (w[1].t - w[0].t).max(1e-5);
                let u = ((t - w[0].t) / dt).clamp(0.0, 1.0);
                let u2 = u * u;
                let u3 = u2 * u;
                let h00 = 2.0 * u3 - 3.0 * u2 + 1.0;
                let h10 = u3 - 2.0 * u2 + u;
                let h01 = -2.0 * u3 + 3.0 * u2;
                let h11 = u3 - u2;
                let v = h00 * w[0].value
                    + h10 * (w[0].out_tangent * dt)
                    + h01 * w[1].value
                    + h11 * (w[1].in_tangent * dt);
                return v.max(0.0);
            }
        }
        self.keys.last().map(|k| k.value).unwrap_or(1.0)
    }

    pub fn bake_lut8(&self) -> [f32; 8] {
        let mut out = [1.0; 8];
        for (i, slot) in out.iter_mut().enumerate() {
            *slot = self.sample(i as f32 / 7.0);
        }
        out
    }
}

pub fn parse_hex_color(hex: &str) -> Option<[f32; 4]> {
    let s = hex.trim().trim_start_matches('#');
    if s.len() == 6 || s.len() == 8 {
        let r = u8::from_str_radix(&s[0..2], 16).ok()? as f32 / 255.0;
        let g = u8::from_str_radix(&s[2..4], 16).ok()? as f32 / 255.0;
        let b = u8::from_str_radix(&s[4..6], 16).ok()? as f32 / 255.0;
        let a = if s.len() == 8 {
            u8::from_str_radix(&s[6..8], 16).ok()? as f32 / 255.0
        } else {
            1.0
        };
        // Convert sRGB hex into linear color for HDR pipeline
        Some([r.powf(2.2), g.powf(2.2), b.powf(2.2), a])
    } else {
        None
    }
}

pub fn linear_to_hex(c: [f32; 4]) -> String {
    let to_u8 = |v: f32| -> u8 { (v.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0).round() as u8 };
    format!("#{:02X}{:02X}{:02X}", to_u8(c[0]), to_u8(c[1]), to_u8(c[2]))
}
