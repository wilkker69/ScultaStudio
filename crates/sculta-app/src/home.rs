use crate::asset_cache::AsyncImageCache;
use crate::icons::{self, Icon};
use crate::theme::{
    self, ACCENT_ORANGE, BG_DEEP, BG_PANEL, BG_SURFACE, BORDER_SUBTLE, TEXT_DIM, TEXT_PRIMARY,
};
use crate::widgets;
use egui::{vec2, Color32, CornerRadius, Sense, Stroke};
use sculta_core::StudioAssetEntry;
use std::path::Path;

pub enum HomeAction {
    None,
    Close,
    OpenFileDialog,
    NewFormaScene,
    LoadPath(String),
    LoadAsset(StudioAssetEntry),
}

pub fn draw_home_overlay(
    ctx: &egui::Context,
    assets: &[StudioAssetEntry],
    recents: &[String],
    search: &mut String,
    category_filter: &mut String,
    show_on_startup: &mut bool,
    cache: &mut AsyncImageCache,
) -> HomeAction {
    let mut action = HomeAction::None;

    egui::Area::new(egui::Id::new("sculta_home_backdrop"))
        .fixed_pos(ctx.screen_rect().min)
        .show(ctx, |ui| {
            let sr = ctx.screen_rect();
            ui.painter()
                .rect_filled(sr, 0.0, Color32::from_rgba_unmultiplied(10, 12, 16, 232));
        });

    egui::Window::new("Sculta Studio — Início")
        .id(egui::Id::new("sculta_home_window"))
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .fixed_size(
            (ctx.screen_rect().size() - vec2(82., 92.))
                .min(vec2(1090., 665.))
                .max(vec2(320., 320.)),
        )
        .frame(
            egui::Frame::NONE
                .fill(BG_PANEL)
                .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(egui::Margin::same(16)),
        )
        .show(ctx, |ui| {
            ui.set_min_size(ui.available_size());
            ui.horizontal_wrapped(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(30., 30.), Sense::hover());
                icons::paint(ui.painter(), r, Icon::Mesh, ACCENT_ORANGE);
                ui.label(egui::RichText::new("Sculta Studio").strong().size(23.));
                ui.colored_label(TEXT_DIM, "V5");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Voltar ao editor   Esc").clicked() {
                        action = HomeAction::Close;
                    }
                    if ui.available_width() > 150. {
                        ui.checkbox(show_on_startup, "Mostrar ao iniciar");
                    }
                });
            });
            ui.add_space(8.);
            ui.separator();
            ui.add_space(6.);
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add(
                        egui::Button::new(
                            egui::RichText::new("Abrir arquivo…")
                                .color(BG_DEEP)
                                .strong(),
                        )
                        .fill(ACCENT_ORANGE),
                    )
                    .clicked()
                {
                    action = HomeAction::OpenFileDialog;
                }
                if ui.button("+  Nova cena Forma").clicked() {
                    action = HomeAction::NewFormaScene;
                }
                ui.add_space(8.);
                widgets::search_field(
                    ui,
                    search,
                    "Pesquisar projetos",
                    ui.available_width().clamp(155., 380.),
                );
            });
            ui.add_space(6.);
            ui.horizontal_wrapped(|ui| {
                for cat in [
                    "Todos",
                    "Personagens",
                    "Anime",
                    "Animação",
                    "Cenários",
                    "Mecânica",
                    "Props",
                ] {
                    let key = if cat == "Todos" { "" } else { cat };
                    if ui.selectable_label(category_filter == key, cat).clicked() {
                        *category_filter = key.to_owned();
                    }
                }
            });
            ui.add_space(6.);
            let q = search.trim().to_lowercase();
            let filtered: Vec<_> = assets
                .iter()
                .filter(|a| {
                    (category_filter.is_empty()
                        || a.category == *category_filter
                        || (category_filter == "Animação" && a.has_animation)
                        || (category_filter == "Anime" && a.label.to_lowercase().contains("anime")))
                        && (q.is_empty()
                            || a.label.to_lowercase().contains(&q)
                            || a.category.to_lowercase().contains(&q))
                })
                .collect();
            let sidebar = ui.available_width() > 715.;
            let mut recent_list = |ui: &mut egui::Ui| {
                if recents.is_empty() {
                    ui.colored_label(TEXT_DIM, "Nenhum arquivo recente.");
                }
                let mut seen = std::collections::HashSet::new();
                for path in recents {
                    if !seen.insert(path.replace(char::from(92), "/").to_lowercase()) {
                        continue;
                    }
                    let name = Path::new(path)
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or(path);
                    let (r, resp) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 38.), Sense::click());
                    let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
                    if resp.hovered() {
                        p.rect_filled(r, 5., BG_SURFACE);
                    }
                    icons::paint(
                        &p,
                        egui::Rect::from_center_size(
                            r.left_center() + vec2(15., 0.),
                            vec2(17., 17.),
                        ),
                        Icon::Folder,
                        ACCENT_ORANGE,
                    );
                    p.text(
                        r.left_center() + vec2(31., 0.),
                        egui::Align2::LEFT_CENTER,
                        name,
                        egui::FontId::proportional(14.),
                        TEXT_PRIMARY,
                    );
                    if resp.on_hover_text(path).clicked() {
                        action = HomeAction::LoadPath(path.clone());
                    }
                }
            };
            if !sidebar {
                ui.collapsing("Recentes", |ui| {
                    egui::ScrollArea::vertical()
                        .max_height(115.)
                        .show(ui, &mut recent_list);
                });
            }
            let mut chosen = None;
            ui.horizontal_top(|ui| {
                if sidebar {
                    ui.allocate_ui_with_layout(
                        vec2(230., ui.available_height()),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.set_width(230.);
                            widgets::section_header(ui, "Recentes");
                            egui::ScrollArea::vertical()
                                .id_salt("recent")
                                .show(ui, &mut recent_list);
                        },
                    );
                    ui.add_space(14.);
                }
                ui.vertical(|ui| {
                    widgets::section_header(ui, &format!("Projetos   ·   {}", filtered.len()));
                    if filtered.is_empty() {
                        ui.colored_label(TEXT_DIM, "Nenhum projeto encontrado.");
                    }
                    egui::ScrollArea::vertical()
                        .id_salt("library")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            let n = (ui.available_width() / 177.).floor().clamp(1., 4.) as usize;
                            let w = (ui.available_width() - 10. * (n - 1) as f32) / n as f32;
                            ui.spacing_mut().item_spacing = vec2(10., 10.);
                            for row in filtered.chunks(n) {
                                ui.horizontal(|ui| {
                                    for &asset in row {
                                        let (r, resp) =
                                            ui.allocate_exact_size(vec2(w, 167.), Sense::click());
                                        if !ui.is_rect_visible(r) {
                                            continue;
                                        }
                                        let p = ui
                                            .painter()
                                            .with_clip_rect(r.intersect(ui.clip_rect()));
                                        p.rect_filled(
                                            r,
                                            7.,
                                            if resp.hovered() {
                                                theme::BG_HOVER
                                            } else {
                                                BG_SURFACE
                                            },
                                        );
                                        let top = egui::Rect::from_min_size(r.min, vec2(w, 110.));
                                        p.rect_filled(top, 6., BG_DEEP);
                                        if let Some(tex) = asset
                                            .thumbnail_path
                                            .as_ref()
                                            .and_then(|t| cache.get_thumb(t))
                                        {
                                            let size = tex.size_vec2();
                                            let scale = (w / size.x).min(110. / size.y);
                                            p.image(
                                                tex.id(),
                                                egui::Rect::from_center_size(
                                                    top.center(),
                                                    size * scale,
                                                ),
                                                egui::Rect::from_min_max(
                                                    egui::Pos2::ZERO,
                                                    egui::pos2(1., 1.),
                                                ),
                                                Color32::WHITE,
                                            );
                                        } else {
                                            icons::paint(
                                                &p,
                                                egui::Rect::from_center_size(
                                                    top.center(),
                                                    vec2(44., 44.),
                                                ),
                                                Icon::Mesh,
                                                TEXT_DIM,
                                            );
                                        }
                                        if asset.has_animation {
                                            let c = top.right_top() + vec2(-17., 17.);
                                            p.circle_filled(c, 11., BG_PANEL);
                                            icons::paint(
                                                &p,
                                                egui::Rect::from_center_size(c, vec2(14., 14.)),
                                                Icon::Play,
                                                ACCENT_ORANGE,
                                            );
                                        }
                                        let full =
                                            asset.label.split(" (").next().unwrap_or(&asset.label);
                                        let name =
                                            full.strip_prefix("Estilos Anime · ").unwrap_or(full);
                                        p.text(
                                            r.min + vec2(11., 117.),
                                            egui::Align2::LEFT_TOP,
                                            name,
                                            egui::FontId::proportional(14.),
                                            TEXT_PRIMARY,
                                        );
                                        p.text(
                                            r.min + vec2(11., 140.),
                                            egui::Align2::LEFT_TOP,
                                            &asset.category,
                                            egui::FontId::proportional(12.),
                                            TEXT_DIM,
                                        );
                                        if resp.hovered() {
                                            p.rect_stroke(
                                                r,
                                                7.,
                                                Stroke::new(1_f32, ACCENT_ORANGE),
                                                egui::StrokeKind::Inside,
                                            );
                                        }
                                        if resp.on_hover_text(&asset.label).clicked() {
                                            chosen = Some(asset.clone());
                                        }
                                    }
                                });
                            }
                        });
                });
            });
            if let Some(asset) = chosen {
                action = HomeAction::LoadAsset(asset);
            }
        });

    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        return HomeAction::Close;
    }

    action
}
