//! Reusable compact UI components (inspired by storytold/craft-ui & effectcraft/widgets).

use crate::icons::{self, Icon};
use crate::theme::{
    self, ACCENT_BLUE, ACCENT_GREEN, ACCENT_ORANGE, ACCENT_RED, BG_INPUT, BORDER_SUBTLE, TEXT_DIM,
    TEXT_PRIMARY, TEXT_SECONDARY,
};
use egui::{vec2, Color32, CornerRadius, Pos2, Rect, Response, Sense, Stroke, Ui};
use glam::Vec3;

pub fn tool_rail_button(ui: &mut Ui, icon: Icon, active: bool, tooltip: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        if active || resp.hovered() || resp.has_focus() {
            p.rect_filled(
                rect,
                5.0,
                if active {
                    theme::ACCENT_ORANGE_DIM
                } else {
                    theme::BG_HOVER
                },
            );
        }
        if active {
            p.rect_filled(
                Rect::from_center_size(rect.left_center(), vec2(2., 16.)),
                1.0,
                ACCENT_ORANGE,
            );
        }
        icons::paint(
            p,
            rect.shrink(5.0),
            icon,
            if active {
                ACCENT_ORANGE
            } else if resp.hovered() {
                Color32::WHITE
            } else {
                TEXT_SECONDARY
            },
        );
    }
    resp.on_hover_text(tooltip)
}

pub fn icon_button(ui: &mut Ui, icon: Icon, active: bool, tooltip: &str) -> Response {
    let size = vec2(25.0, 25.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    if ui.is_rect_visible(rect) {
        let hovered = resp.hovered();
        let bg = if active {
            theme::ACCENT_ORANGE_DIM
        } else if hovered {
            theme::BG_HOVER
        } else {
            Color32::TRANSPARENT
        };
        if bg != Color32::TRANSPARENT {
            ui.painter().rect_filled(rect, CornerRadius::same(3), bg);
        }
        let fg = if active {
            ACCENT_ORANGE
        } else if hovered {
            Color32::WHITE
        } else {
            TEXT_SECONDARY
        };
        icons::paint(ui.painter(), rect.shrink(3.5), icon, fg);
    }
    resp.on_hover_text(tooltip)
}

pub fn section_header(ui: &mut Ui, title: &str) {
    ui.add_space(5.);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 25.), Sense::hover());
    let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
    p.rect_filled(
        Rect::from_center_size(r.left_center() + vec2(1.5, 0.), vec2(3., 13.)),
        1.5,
        ACCENT_ORANGE,
    );
    let label = p.text(
        r.left_center() + vec2(10., 0.),
        egui::Align2::LEFT_CENTER,
        title,
        egui::FontId::proportional(14.),
        TEXT_PRIMARY,
    );
    if label.right() + 10. < r.right() {
        p.hline(
            label.right() + 10. ..=r.right(),
            r.center().y,
            Stroke::new(1.0_f32, BORDER_SUBTLE),
        );
    }
}

pub fn workspace_tab(ui: &mut Ui, label: &str, active: bool) -> Response {
    let icon = match label {
        "Modelagem" => Icon::Mesh,
        "Materiais" => Icon::Material,
        "UV Editing" => Icon::Uv,
        "Animação" => Icon::Play,
        "Renderização" => Icon::Camera,
        "IA" => Icon::AiSpark,
        _ => Icon::Sun,
    };
    let font = egui::FontId::proportional(14.0);
    let size = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), TEXT_PRIMARY)
        .size();
    let (rect, resp) = ui.allocate_exact_size(vec2(size.x + 40., 33.), Sense::click());
    let p = ui.painter();
    if active || resp.hovered() || resp.has_focus() {
        p.rect_filled(
            rect,
            4.,
            if active {
                theme::ACCENT_ORANGE_DIM
            } else {
                theme::BG_HOVER
            },
        );
    }
    if active {
        p.hline(
            rect.left() + 7. ..=rect.right() - 7.,
            rect.bottom() - 1.,
            Stroke::new(2.0_f32, ACCENT_ORANGE),
        );
    }
    icons::paint(
        p,
        Rect::from_center_size(rect.left_center() + vec2(16., 0.), vec2(16., 16.)),
        icon,
        if active { ACCENT_ORANGE } else { TEXT_DIM },
    );
    p.text(
        rect.left_center() + vec2(30., 0.),
        egui::Align2::LEFT_CENTER,
        label,
        font,
        if active {
            ACCENT_ORANGE
        } else if resp.hovered() {
            TEXT_PRIMARY
        } else {
            TEXT_SECONDARY
        },
    );
    resp.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, active, label)
    });
    resp
}

pub fn parameter<T: egui::emath::Numeric>(
    ui: &mut Ui,
    label: &str,
    value: &mut T,
    range: std::ops::RangeInclusive<T>,
) -> bool {
    ui.horizontal(|ui| {
        let w = (ui.available_width() * 0.34).clamp(59., 102.);
        let (r, _) = ui.allocate_exact_size(vec2(w, 22.), Sense::hover());
        ui.painter()
            .with_clip_rect(r.intersect(ui.clip_rect()))
            .text(
                r.left_center(),
                egui::Align2::LEFT_CENTER,
                label,
                egui::FontId::proportional(13.),
                TEXT_SECONDARY,
            );
        ui.spacing_mut().slider_width = (ui.available_width() - 62.).max(34.);
        ui.add(egui::Slider::new(value, range).clamping(egui::SliderClamping::Edits))
            .changed()
    })
    .inner
}

pub fn vec3_scrub_row(ui: &mut Ui, label: &str, v: &mut Vec3, speed: f32, reset_val: f32) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            vec2(58.0, 24.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.colored_label(TEXT_DIM, label);
            },
        );
        let avail = ((ui.available_width() - 12.0) / 3.0).max(46.0);
        for (idx, (prefix_col, pfx, slot)) in [
            (ACCENT_RED, "X ", &mut v.x),
            (ACCENT_GREEN, "Y ", &mut v.y),
            (ACCENT_BLUE, "Z ", &mut v.z),
        ]
        .into_iter()
        .enumerate()
        {
            ui.scope(|ui| {
                ui.visuals_mut().override_text_color = Some(prefix_col);
                let dv = ui.add_sized(
                    [avail, 24.0],
                    egui::DragValue::new(slot)
                        .speed(speed)
                        .max_decimals(3)
                        .prefix(pfx),
                );
                if dv.changed() {
                    changed = true;
                }
                if dv.secondary_clicked() {
                    *slot = reset_val;
                    changed = true;
                }
                let _ = idx;
            });
        }
    });
    changed
}

pub fn search_field(ui: &mut Ui, query: &mut String, hint: &str, width: f32) -> bool {
    let mut changed = false;
    egui::Frame::NONE
        .fill(BG_INPUT)
        .stroke(Stroke::new(1.0f32, BORDER_SUBTLE))
        .corner_radius(3.0)
        .inner_margin(egui::Margin::symmetric(5, 2))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let (ir, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                icons::paint(ui.painter(), ir, Icon::Search, TEXT_DIM);
                let clear_space = if query.is_empty() { 35.0 } else { 60.0 };
                let te = ui.add(
                    egui::TextEdit::singleline(query)
                        .hint_text(hint)
                        .frame(false)
                        .desired_width((width - clear_space).max(40.0)),
                );
                if te.changed() {
                    changed = true;
                }
                if !query.is_empty() && ui.small_button("x").clicked() {
                    query.clear();
                    changed = true;
                }
            });
        });
    changed
}

pub fn perf_graph(ui: &mut Ui, history_ms: &[f32], height: f32) {
    let w = ui.available_width().max(100.0);
    let (rect, _) = ui.allocate_exact_size(vec2(w, height), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 3.0, BG_INPUT);
    p.rect_stroke(
        rect,
        3.0,
        Stroke::new(1.0f32, BORDER_SUBTLE),
        egui::StrokeKind::Inside,
    );

    let max_ms = 40.0f32;
    for (target_ms, col, lbl) in [
        (
            16.67f32,
            Color32::from_rgba_unmultiplied(34, 197, 94, 110),
            "16.6ms (60)",
        ),
        (
            33.33f32,
            Color32::from_rgba_unmultiplied(245, 158, 11, 110),
            "33.3ms (30)",
        ),
    ] {
        let y = rect.max.y - (target_ms / max_ms).clamp(0.0, 1.0) * rect.height();
        p.line_segment(
            [Pos2::new(rect.min.x, y), Pos2::new(rect.max.x, y)],
            Stroke::new(1.0f32, col),
        );
        p.text(
            Pos2::new(rect.min.x + 4.0, y - 2.0),
            egui::Align2::LEFT_BOTTOM,
            lbl,
            egui::FontId::monospace(11.),
            TEXT_DIM,
        );
    }

    if history_ms.len() >= 2 {
        let n = history_ms.len();
        let mut pts = Vec::with_capacity(n);
        for (i, &ms) in history_ms.iter().enumerate() {
            let x = rect.min.x + (i as f32 / (n - 1) as f32) * rect.width();
            let y = rect.max.y - (ms / max_ms).clamp(0.02, 1.0) * rect.height();
            pts.push(Pos2::new(x, y));
        }
        p.add(egui::Shape::line(pts, Stroke::new(1.4f32, ACCENT_ORANGE)));
    }
}

/// A single cached swatch for the inspector. Rebuild only on material or selection changes.
#[derive(Default)]
pub struct MaterialPreview {
    key: Option<(usize, u64, u64)>,
    sphere: Option<egui::TextureHandle>,
    maps: Vec<(egui::TextureHandle, &'static str, String)>,
}

fn texel(t: &sculta_core::TextureData, u: f32, v: f32) -> Vec3 {
    let x = ((u * t.width as f32) as u32).min(t.width.saturating_sub(1));
    let y = ((v * t.height as f32) as u32).min(t.height.saturating_sub(1));
    let offset = 4 * (y as usize * t.width as usize + x as usize);
    t.rgba.get(offset..offset + 3).map_or(Vec3::ONE, |c| {
        Vec3::new(c[0] as f32, c[1] as f32, c[2] as f32) / 255.
    })
}

fn preview_sphere(
    mat: &sculta_core::MaterialData,
    textures: &[sculta_core::TextureData],
) -> egui::ColorImage {
    const N: usize = 112;
    let mut img = egui::ColorImage::new([N, N], Color32::TRANSPARENT);
    let light = Vec3::new(-0.56, 0.68, 0.48).normalize();
    let half = (light + Vec3::Z).normalize();
    let tint = Vec3::from_slice(&mat.base_color);
    for (i, px) in img.pixels.iter_mut().enumerate() {
        let x = ((i % N) as f32 + 0.5) / 55. - 1.01818;
        let y = 1.01818 - ((i / N) as f32 + 0.5) / 55.;
        let r = x * x + y * y;
        if r >= 1. {
            continue;
        }
        let mut n = Vec3::new(x, y, (1. - r).sqrt());
        let u = 0.5 + x.atan2(n.z) / std::f32::consts::TAU;
        let v = 0.5 - y.asin() / std::f32::consts::PI;
        let sample = |idx: Option<usize>| idx.and_then(|k| textures.get(k)).map(|t| texel(t, u, v));
        let base = tint * sample(mat.albedo_tex).unwrap_or(Vec3::ONE).powf(2.2);
        let orm = sample(mat.orm_tex).unwrap_or(Vec3::ONE);
        let metal = mat.metallic * orm.z;
        let rough = (mat.roughness * orm.y).clamp(0.08, 1.);
        if let Some(t) = sample(mat.normal_tex) {
            let tangent = Vec3::Y.cross(n).normalize_or_zero();
            let d = t * 2. - Vec3::ONE;
            n = (n * d.z + (tangent * d.x + n.cross(tangent) * d.y) * mat.normal_scale)
                .normalize_or_zero();
        }
        let spec = n.dot(half).max(0.).powf(3. + 5. / (rough * rough));
        let rim = (1. - n.z.clamp(0., 1.)).powi(3);
        let ao = (1. + (orm.x - 1.) * mat.ao_strength).max(0.);
        let lit = base * (0.14 + 0.83 * n.dot(light).max(0.)) * (1. - 0.57 * metal) * ao
            + Vec3::splat(0.055).lerp(base, metal) * spec * (3.4 - rough * 2.8)
            + Vec3::new(0.22, 0.32, 0.46) * rim
            + Vec3::from_array(mat.emissive) * sample(mat.emissive_tex).unwrap_or(Vec3::ONE);
        let rgb = lit.clamp(Vec3::ZERO, Vec3::ONE).powf(1. / 2.2) * 255.;
        *px = Color32::from_rgba_unmultiplied(
            rgb.x as u8,
            rgb.y as u8,
            rgb.z as u8,
            ((1. - r) * 7000.) as u8,
        );
    }
    img
}

impl MaterialPreview {
    pub fn draw(&mut self, ui: &mut Ui, scene: &sculta_core::Scene, idx: usize) {
        let Some(mat) = scene.materials.get(idx) else {
            return;
        };
        let key = (
            idx,
            scene.topology_version as u64,
            scene.material_version as u64,
        );
        if self.key != Some(key) {
            self.key = Some(key);
            self.sphere = Some(ui.ctx().load_texture(
                "material_sphere",
                preview_sphere(mat, &scene.textures),
                Default::default(),
            ));
            self.maps.clear();
            for (name, id) in [
                ("Albedo", mat.albedo_tex),
                ("Normal", mat.normal_tex),
                ("ORM", mat.orm_tex),
                ("Emissão", mat.emissive_tex),
            ] {
                if let Some(t) = id.and_then(|k| scene.textures.get(k)) {
                    let mut im = egui::ColorImage::new([64, 64], Color32::TRANSPARENT);
                    for (i, c) in im.pixels.iter_mut().enumerate() {
                        let rgb = texel(t, (i % 64) as f32 / 64., (i / 64) as f32 / 64.) * 255.;
                        *c = Color32::from_rgb(rgb.x as u8, rgb.y as u8, rgb.z as u8);
                    }
                    self.maps.push((
                        ui.ctx().load_texture(name, im, Default::default()),
                        name,
                        format!("{}  ·  {} × {}", t.name, t.width, t.height),
                    ));
                }
            }
        }
        egui::Frame::NONE
            .fill(theme::BG_DEEP)
            .corner_radius(7.)
            .inner_margin(9.)
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    if let Some(t) = &self.sphere {
                        ui.image((t.id(), vec2(90., 90.)))
                            .on_hover_text("Prévia aproximada com iluminação fixa");
                    }
                    ui.add_space(5.);
                    ui.vertical(|ui| {
                        ui.add_space(8.);
                        ui.colored_label(ACCENT_ORANGE, egui::RichText::new("PBR").strong());
                        ui.add(egui::Label::new(&mat.name).truncate())
                            .on_hover_text(&mat.name);
                        ui.colored_label(
                            TEXT_DIM,
                            if self.maps.is_empty() {
                                "Cor uniforme".into()
                            } else {
                                format!("Mapas vinculados  ·  {}", self.maps.len())
                            },
                        );
                    });
                });
                if !self.maps.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        for (t, name, details) in &self.maps {
                            ui.vertical(|ui| {
                                ui.image((t.id(), vec2(55., 55.))).on_hover_text(details);
                                ui.small(*name);
                            });
                        }
                    });
                }
            });
    }
}

#[cfg(test)]
mod preview_tests {
    use super::*;
    #[test]
    fn sphere_samples_base_texture_and_preserves_corners() {
        let mat = sculta_core::MaterialData {
            albedo_tex: Some(0),
            ..Default::default()
        };
        let t = sculta_core::TextureData {
            name: String::new(),
            width: 1,
            height: 1,
            rgba: vec![255, 0, 0, 255],
            srgb: true,
        };
        let preview = preview_sphere(&mat, &[t]);
        assert_eq!(preview[(0, 0)], Color32::TRANSPARENT);
        let mid = preview[(56, 56)];
        assert!(mid.r() > mid.b() && mid.a() == 255);
    }
}
