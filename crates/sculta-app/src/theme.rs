use egui::{
    Color32, CornerRadius, FontData, FontDefinitions, FontFamily, Margin, Stroke, Style, Visuals,
};
use std::fs;
use std::path::Path;

// Graphite + discrete Sculta Orange tokens (inspired by storytold/craft-theme + Blender dark)
pub const BG_DEEP: Color32 = Color32::from_rgb(13, 15, 19);
pub const BG_PANEL: Color32 = Color32::from_rgb(26, 29, 35);
pub const BG_SURFACE: Color32 = Color32::from_rgb(38, 43, 52);
pub const BG_HOVER: Color32 = Color32::from_rgb(45, 50, 59);
pub const BG_INPUT: Color32 = Color32::from_rgb(14, 16, 20);
pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(52, 58, 69);
pub const BORDER_STRONG: Color32 = Color32::from_rgb(68, 75, 89);

pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(234, 237, 242);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(186, 192, 203);
pub const TEXT_DIM: Color32 = Color32::from_rgb(166, 177, 194);

pub const ACCENT_ORANGE: Color32 = Color32::from_rgb(255, 155, 71);
pub const ACCENT_ORANGE_SOFT: Color32 = Color32::from_rgb(76, 51, 34);
pub const ACCENT_ORANGE_DIM: Color32 = Color32::from_rgb(69, 47, 32);
pub const ACCENT_CYAN: Color32 = Color32::from_rgb(56, 189, 248);
pub const ACCENT_GREEN: Color32 = Color32::from_rgb(74, 210, 150);
pub const ACCENT_RED: Color32 = Color32::from_rgb(255, 113, 112);
pub const ACCENT_BLUE: Color32 = Color32::from_rgb(111, 171, 255);

pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let ui_font_path = Path::new(r"C:\Windows\Fonts\segoeui.ttf");
    if ui_font_path.is_file() {
        if let Ok(bytes) = fs::read(ui_font_path) {
            fonts
                .font_data
                .insert("segoe_ui".to_owned(), FontData::from_owned(bytes).into());
            if let Some(fam) = fonts.families.get_mut(&FontFamily::Proportional) {
                fam.insert(0, "segoe_ui".to_owned());
            }
        }
    }
    let mono_font_path = Path::new(r"C:\Windows\Fonts\consola.ttf");
    if mono_font_path.is_file() {
        if let Ok(bytes) = fs::read(mono_font_path) {
            fonts
                .font_data
                .insert("consolas".to_owned(), FontData::from_owned(bytes).into());
            if let Some(fam) = fonts.families.get_mut(&FontFamily::Monospace) {
                fam.insert(0, "consolas".to_owned());
            }
        }
    }
    ctx.set_fonts(fonts);
}

pub fn apply_sculta_theme(ctx: &egui::Context) {
    install_fonts(ctx);

    let mut style = Style::default();
    let mut v = Visuals::dark();

    v.dark_mode = true;
    v.window_fill = BG_PANEL;
    v.panel_fill = BG_PANEL;
    v.faint_bg_color = BG_DEEP;
    v.extreme_bg_color = BG_INPUT;
    v.code_bg_color = BG_INPUT;
    v.override_text_color = Some(TEXT_PRIMARY);

    v.window_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    v.window_corner_radius = CornerRadius::same(4);
    v.menu_corner_radius = CornerRadius::same(4);

    v.selection.bg_fill = ACCENT_ORANGE_DIM;
    v.selection.stroke = Stroke::new(1.0_f32, ACCENT_ORANGE);

    v.widgets.noninteractive.bg_fill = BG_PANEL;
    v.widgets.noninteractive.weak_bg_fill = BG_PANEL;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_DIM);
    v.widgets.noninteractive.corner_radius = CornerRadius::same(5);

    v.widgets.inactive.bg_fill = BG_SURFACE;
    v.widgets.inactive.weak_bg_fill = BG_SURFACE;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_SECONDARY);
    v.widgets.inactive.corner_radius = CornerRadius::same(5);

    v.widgets.hovered.bg_fill = BG_HOVER;
    v.widgets.hovered.weak_bg_fill = BG_HOVER;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, BORDER_STRONG);
    v.widgets.hovered.fg_stroke = Stroke::new(1.2_f32, Color32::WHITE);
    v.widgets.hovered.corner_radius = CornerRadius::same(5);

    v.widgets.active.bg_fill = ACCENT_ORANGE_DIM;
    v.widgets.active.weak_bg_fill = ACCENT_ORANGE_DIM;
    v.widgets.active.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(255, 188, 92));
    v.widgets.active.fg_stroke = Stroke::new(1.5_f32, Color32::WHITE);
    v.widgets.active.corner_radius = CornerRadius::same(5);

    style.visuals = v;
    use egui::{FontId, TextStyle::*};
    for (key, px) in [(Body, 14.), (Button, 14.), (Small, 12.), (Heading, 19.)] {
        style.text_styles.insert(key, FontId::proportional(px));
    }
    style.text_styles.insert(Monospace, FontId::monospace(13.));
    style.animation_time = 0.11;
    style.spacing.item_spacing = egui::vec2(5.0, 4.0);
    style.spacing.button_padding = egui::vec2(7.0, 3.0);
    style.spacing.window_margin = Margin::same(8);
    style.spacing.indent = 12.0;
    style.spacing.scroll.bar_width = 6.0;
    style.spacing.interact_size = egui::vec2(32.0, 25.0);
    style.spacing.slider_width = 96.0;
    style.spacing.combo_height = 320.0;
    style.visuals.slider_trailing_fill = true;

    ctx.set_style(style);
}

pub fn dock_style(style: &Style) -> egui_dock::Style {
    let mut ds = egui_dock::Style::from_egui(style);
    ds.dock_area_padding = Some(Margin::same(2));
    ds.main_surface_border_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    ds.separator.color_idle = BG_DEEP;
    ds.separator.color_hovered = ACCENT_ORANGE;
    ds.separator.color_dragged = ACCENT_ORANGE;
    ds.separator.width = 4.0;

    ds.tab_bar.bg_fill = BG_DEEP;
    ds.tab_bar.height = 32.0;
    ds.tab_bar.hline_color = BORDER_SUBTLE;

    ds.tab.active.bg_fill = BG_PANEL;
    ds.tab.active.text_color = TEXT_PRIMARY;
    ds.tab.tab_body.inner_margin = Margin::same(9);
    ds.tab.active.outline_color = BORDER_SUBTLE;

    ds.tab.focused.bg_fill = BG_SURFACE;
    ds.tab.focused.text_color = ACCENT_ORANGE;
    ds.tab.focused.outline_color = BORDER_STRONG;

    ds.tab.inactive.bg_fill = BG_DEEP;
    ds.tab.inactive.text_color = TEXT_DIM;

    ds.tab.hovered.bg_fill = BG_SURFACE;
    ds.tab.hovered.text_color = TEXT_PRIMARY;
    ds.tab.tab_body.bg_fill = BG_PANEL;
    ds.tab.tab_body.stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    ds
}
