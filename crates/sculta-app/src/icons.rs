//! Crisp procedural 16x16 vector icons drawn via egui Painter (inspired by storytold/effectcraft icons).

use egui::epaint::{PathShape, PathStroke};
use egui::{pos2, vec2, Color32, Painter, Pos2, Rect, Stroke};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Icon {
    Select,
    Move,
    Rotate,
    Scale,
    Grid,
    Wireframe,
    Ortho,
    Persp,
    Eye,
    EyeOff,
    Solo,
    Play,
    Pause,
    Stop,
    Loop,
    Keyframe,
    Curve,
    DopeSheet,
    Mesh,
    Material,
    Uv,
    Reference,
    Camera,
    Sun,
    Refresh,
    Folder,
    Save,
    Export,
    Undo,
    Redo,
    Home,
    Search,
    Snap,
    EditMode,
    ObjectMode,
    AiSpark,
    Gauge,
    ChevronRight,
    ChevronDown,
    Plus,
    Trash,
    FocusFrame,
    Maximize,
}

pub fn paint(painter: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let sz = rect.width().min(rect.height());
    let c = rect.center();
    let s = sz / 16.0;
    let pt = |x: f32, y: f32| -> Pos2 { pos2(c.x + (x - 8.0) * s, c.y + (y - 8.0) * s) };
    let st = Stroke::new((1.4 * s).max(1.0), color);
    let st_thin = Stroke::new((1.1 * s).max(1.0), color);

    match icon {
        Icon::Select => {
            let poly = vec![pt(4.0, 2.5), pt(4.0, 12.5), pt(6.8, 9.8), pt(9.0, 13.8), pt(10.6, 13.0), pt(8.4, 9.2), pt(12.2, 9.2)];
            painter.add(PathShape::closed_line(poly, st));
        }
        Icon::Move => {
            painter.line_segment([pt(8.0, 2.0), pt(8.0, 14.0)], st);
            painter.line_segment([pt(2.0, 8.0), pt(14.0, 8.0)], st);
            painter.line_segment([pt(6.0, 4.0), pt(8.0, 2.0)], st);
            painter.line_segment([pt(10.0, 4.0), pt(8.0, 2.0)], st);
            painter.line_segment([pt(6.0, 12.0), pt(8.0, 14.0)], st);
            painter.line_segment([pt(10.0, 12.0), pt(8.0, 14.0)], st);
            painter.line_segment([pt(4.0, 6.0), pt(2.0, 8.0)], st);
            painter.line_segment([pt(4.0, 10.0), pt(2.0, 8.0)], st);
            painter.line_segment([pt(12.0, 6.0), pt(14.0, 8.0)], st);
            painter.line_segment([pt(12.0, 10.0), pt(14.0, 8.0)], st);
        }
        Icon::Rotate => {
            let mut pts = Vec::with_capacity(14);
            for i in 0..14 {
                let a = -0.3 + (i as f32 / 13.0) * 4.8;
                pts.push(pt(8.0 + a.cos() * 4.8, 8.0 + a.sin() * 4.8));
            }
            painter.add(PathShape::line(pts, st));
            painter.line_segment([pt(10.8, 4.0), pt(13.2, 6.5)], st);
            painter.line_segment([pt(13.2, 6.5), pt(10.2, 7.2)], st);
        }
        Icon::Scale => {
            painter.rect_stroke(Rect::from_min_max(pt(3.0, 7.5), pt(8.5, 13.0)), 1.0, st_thin, egui::StrokeKind::Inside);
            painter.line_segment([pt(7.5, 8.5), pt(13.0, 3.0)], st);
            painter.rect_filled(Rect::from_center_size(pt(13.0, 3.0), vec2(3.2 * s, 3.2 * s)), 0.5, color);
        }
        Icon::Grid => {
            for v in [3.5, 8.0, 12.5] {
                painter.line_segment([pt(v, 2.5), pt(v, 13.5)], st_thin);
                painter.line_segment([pt(2.5, v), pt(13.5, v)], st_thin);
            }
        }
        Icon::Wireframe => {
            let top = [pt(8.0, 2.5), pt(13.0, 5.5), pt(8.0, 8.5), pt(3.0, 5.5)];
            painter.add(PathShape::closed_line(top.to_vec(), st_thin));
            painter.line_segment([pt(3.0, 5.5), pt(3.0, 10.8)], st_thin);
            painter.line_segment([pt(8.0, 8.5), pt(8.0, 13.5)], st_thin);
            painter.line_segment([pt(13.0, 5.5), pt(13.0, 10.8)], st_thin);
            painter.line_segment([pt(3.0, 10.8), pt(8.0, 13.5)], st_thin);
            painter.line_segment([pt(8.0, 13.5), pt(13.0, 10.8)], st_thin);
        }
        Icon::Ortho => {
            painter.rect_stroke(Rect::from_min_max(pt(3.2, 3.2), pt(12.8, 12.8)), 1.0, st, egui::StrokeKind::Inside);
            painter.line_segment([pt(5.5, 3.2), pt(5.5, 12.8)], st_thin);
            painter.line_segment([pt(10.5, 3.2), pt(10.5, 12.8)], st_thin);
        }
        Icon::Persp => {
            painter.add(PathShape::closed_line(
                vec![pt(5.0, 3.2), pt(11.0, 3.2), pt(13.5, 12.8), pt(2.5, 12.8)],
                st,
            ));
        }
        Icon::Eye => {
            painter.add(PathShape::line(vec![pt(2.0, 8.0), pt(5.0, 4.5), pt(11.0, 4.5), pt(14.0, 8.0)], st_thin));
            painter.add(PathShape::line(vec![pt(2.0, 8.0), pt(5.0, 11.5), pt(11.0, 11.5), pt(14.0, 8.0)], st_thin));
            painter.circle_filled(pt(8.0, 8.0), 2.1 * s, color);
        }
        Icon::EyeOff => {
            painter.add(PathShape::line(vec![pt(2.2, 8.0), pt(5.5, 10.8), pt(10.5, 10.8), pt(13.8, 8.0)], st_thin));
            painter.line_segment([pt(3.0, 3.0), pt(13.0, 13.0)], st);
        }
        Icon::Solo => {
            painter.circle_stroke(pt(8.0, 8.0), 5.0 * s, st_thin);
            painter.circle_filled(pt(8.0, 8.0), 2.2 * s, color);
        }
        Icon::Play => {
            painter.add(PathShape::convex_polygon(vec![pt(4.5, 3.0), pt(13.0, 8.0), pt(4.5, 13.0)], color, Stroke::NONE));
        }
        Icon::Pause => {
            painter.rect_filled(Rect::from_min_max(pt(4.0, 3.2), pt(6.6, 12.8)), 0.8, color);
            painter.rect_filled(Rect::from_min_max(pt(9.4, 3.2), pt(12.0, 12.8)), 0.8, color);
        }
        Icon::Stop => {
            painter.rect_filled(Rect::from_min_max(pt(3.8, 3.8), pt(12.2, 12.2)), 1.0, color);
        }
        Icon::Loop => {
            painter.add(PathShape::line(vec![pt(4.0, 5.5), pt(12.0, 5.5), pt(12.0, 8.0)], st));
            painter.add(PathShape::line(vec![pt(12.0, 10.5), pt(4.0, 10.5), pt(4.0, 8.0)], st));
            painter.line_segment([pt(10.2, 3.6), pt(12.3, 5.5)], st);
            painter.line_segment([pt(5.8, 12.4), pt(3.7, 10.5)], st);
        }
        Icon::Keyframe => {
            painter.add(PathShape::convex_polygon(
                vec![pt(8.0, 2.8), pt(13.2, 8.0), pt(8.0, 13.2), pt(2.8, 8.0)],
                color,
                Stroke::NONE,
            ));
        }
        Icon::Curve => {
            painter.add(PathShape::line(
                vec![pt(2.2, 12.2), pt(5.5, 11.8), pt(8.0, 5.0), pt(11.0, 3.6), pt(13.8, 4.0)],
                st,
            ));
            painter.circle_filled(pt(8.0, 5.0), 1.8 * s, color);
        }
        Icon::DopeSheet => {
            for y in [4.5, 8.0, 11.5] {
                painter.line_segment([pt(2.5, y), pt(13.5, y)], st_thin);
            }
            painter.circle_filled(pt(5.5, 4.5), 1.6 * s, color);
            painter.circle_filled(pt(10.5, 8.0), 1.6 * s, color);
            painter.circle_filled(pt(7.5, 11.5), 1.6 * s, color);
        }
        Icon::Mesh => {
            painter.add(PathShape::closed_line(vec![pt(8.0, 2.2), pt(13.5, 12.5), pt(2.5, 12.5)], st));
            painter.line_segment([pt(5.2, 7.5), pt(10.8, 7.5)], st_thin);
        }
        Icon::Material => {
            painter.circle_stroke(pt(8.0, 8.0), 5.2 * s, st);
            painter.circle_filled(pt(6.2, 6.2), 1.6 * s, color);
        }
        Icon::Uv => {
            painter.rect_stroke(Rect::from_min_max(pt(2.8, 2.8), pt(13.2, 13.2)), 1.0, st_thin, egui::StrokeKind::Inside);
            painter.line_segment([pt(2.8, 8.0), pt(13.2, 8.0)], st_thin);
            painter.line_segment([pt(8.0, 2.8), pt(8.0, 13.2)], st_thin);
        }
        Icon::Reference => {
            painter.rect_stroke(Rect::from_min_max(pt(2.5, 3.2), pt(13.5, 12.8)), 1.0, st_thin, egui::StrokeKind::Inside);
            painter.add(PathShape::line(vec![pt(3.5, 11.2), pt(6.8, 7.6), pt(9.2, 9.8), pt(11.4, 7.0), pt(12.8, 11.2)], st_thin));
            painter.circle_filled(pt(5.5, 5.6), 1.1 * s, color);
        }
        Icon::Camera => {
            painter.rect_stroke(Rect::from_min_max(pt(2.5, 5.0), pt(10.5, 11.5)), 1.0, st, egui::StrokeKind::Inside);
            painter.add(PathShape::line(vec![pt(10.5, 7.0), pt(13.8, 5.0), pt(13.8, 11.5), pt(10.5, 9.5)], st));
        }
        Icon::Sun => {
            painter.circle_stroke(pt(8.0, 8.0), 2.8 * s, st);
            for i in 0..8 {
                let a = (i as f32) * std::f32::consts::FRAC_PI_4;
                painter.line_segment([pt(8.0 + a.cos() * 4.2, 8.0 + a.sin() * 4.2), pt(8.0 + a.cos() * 6.0, 8.0 + a.sin() * 6.0)], st_thin);
            }
        }
        Icon::Refresh => {
            let mut pts = Vec::with_capacity(12);
            for i in 0..12 {
                let a = 0.3 + (i as f32 / 11.0) * 4.8;
                pts.push(pt(8.0 + a.cos() * 4.6, 8.0 + a.sin() * 4.6));
            }
            painter.add(PathShape::line(pts, st));
            painter.line_segment([pt(11.0, 3.5), pt(12.8, 5.8)], st);
            painter.line_segment([pt(12.8, 5.8), pt(9.8, 6.2)], st);
        }
        Icon::Folder => {
            painter.add(PathShape::closed_line(
                vec![pt(2.2, 4.0), pt(6.5, 4.0), pt(7.8, 5.5), pt(13.8, 5.5), pt(13.8, 12.5), pt(2.2, 12.5)],
                st_thin,
            ));
        }
        Icon::Save => {
            painter.rect_stroke(Rect::from_min_max(pt(2.8, 2.8), pt(13.2, 13.2)), 1.0, st, egui::StrokeKind::Inside);
            painter.rect_stroke(Rect::from_min_max(pt(5.0, 2.8), pt(10.5, 6.5)), 0.0, st_thin, egui::StrokeKind::Inside);
            painter.rect_stroke(Rect::from_min_max(pt(4.8, 9.0), pt(11.2, 13.2)), 0.0, st_thin, egui::StrokeKind::Inside);
        }
        Icon::Export => {
            painter.line_segment([pt(8.0, 10.5), pt(8.0, 2.8)], st);
            painter.line_segment([pt(5.2, 5.5), pt(8.0, 2.8)], st);
            painter.line_segment([pt(10.8, 5.5), pt(8.0, 2.8)], st);
            painter.add(PathShape::line(vec![pt(3.0, 10.2), pt(3.0, 13.2), pt(13.0, 13.2), pt(13.0, 10.2)], st));
        }
        Icon::Undo => {
            painter.add(PathShape::line(vec![pt(4.0, 6.5), pt(10.5, 6.5), pt(12.5, 8.5), pt(12.5, 11.5), pt(7.0, 11.5)], st));
            painter.line_segment([pt(6.2, 4.2), pt(3.8, 6.5)], st);
            painter.line_segment([pt(6.2, 8.8), pt(3.8, 6.5)], st);
        }
        Icon::Redo => {
            painter.add(PathShape::line(vec![pt(12.0, 6.5), pt(5.5, 6.5), pt(3.5, 8.5), pt(3.5, 11.5), pt(9.0, 11.5)], st));
            painter.line_segment([pt(9.8, 4.2), pt(12.2, 6.5)], st);
            painter.line_segment([pt(9.8, 8.8), pt(12.2, 6.5)], st);
        }
        Icon::Home => {
            painter.add(PathShape::line(vec![pt(2.4, 8.2), pt(8.0, 3.0), pt(13.6, 8.2)], st));
            painter.add(PathShape::line(vec![pt(4.2, 7.0), pt(4.2, 13.0), pt(11.8, 13.0), pt(11.8, 7.0)], st));
        }
        Icon::Search => {
            painter.circle_stroke(pt(7.0, 7.0), 3.8 * s, st);
            painter.line_segment([pt(9.8, 9.8), pt(13.5, 13.5)], st);
        }
        Icon::Snap => {
            painter.add(PathShape::line(vec![pt(4.5, 3.5), pt(4.5, 9.0), pt(6.5, 12.5), pt(9.5, 12.5), pt(11.5, 9.0), pt(11.5, 3.5)], PathStroke::new((1.8 * s).max(1.2), color)));
        }
        Icon::EditMode => {
            painter.rect_stroke(Rect::from_min_max(pt(3.5, 3.5), pt(12.5, 12.5)), 0.5, st_thin, egui::StrokeKind::Inside);
            for (x, y) in [(3.5, 3.5), (12.5, 3.5), (12.5, 12.5), (3.5, 12.5)] {
                painter.circle_filled(pt(x, y), 1.8 * s, color);
            }
        }
        Icon::ObjectMode => {
            painter.rect_filled(Rect::from_min_max(pt(4.0, 4.0), pt(12.0, 12.0)), 1.5, color);
        }
        Icon::AiSpark => {
            painter.line_segment([pt(8.0, 2.0), pt(8.0, 14.0)], st);
            painter.line_segment([pt(2.0, 8.0), pt(14.0, 8.0)], st);
            painter.line_segment([pt(4.5, 4.5), pt(11.5, 11.5)], st_thin);
            painter.line_segment([pt(11.5, 4.5), pt(4.5, 11.5)], st_thin);
        }
        Icon::Gauge => {
            let mut pts = Vec::with_capacity(11);
            for i in 0..11 {
                let a = std::f32::consts::PI + (i as f32 / 10.0) * std::f32::consts::PI;
                pts.push(pt(8.0 + a.cos() * 5.2, 10.5 + a.sin() * 5.2));
            }
            painter.add(PathShape::line(pts, st));
            painter.line_segment([pt(8.0, 10.5), pt(11.4, 6.2)], st);
        }
        Icon::ChevronRight => {
            painter.add(PathShape::line(vec![pt(6.0, 4.0), pt(10.5, 8.0), pt(6.0, 12.0)], st));
        }
        Icon::ChevronDown => {
            painter.add(PathShape::line(vec![pt(4.0, 6.0), pt(8.0, 10.5), pt(12.0, 6.0)], st));
        }
        Icon::Plus => {
            painter.line_segment([pt(8.0, 3.2), pt(8.0, 12.8)], st);
            painter.line_segment([pt(3.2, 8.0), pt(12.8, 8.0)], st);
        }
        Icon::Trash => {
            painter.line_segment([pt(3.5, 4.5), pt(12.5, 4.5)], st);
            painter.rect_stroke(Rect::from_min_max(pt(4.8, 4.5), pt(11.2, 13.0)), 0.8, st_thin, egui::StrokeKind::Inside);
            painter.line_segment([pt(6.5, 2.8), pt(9.5, 2.8)], st);
        }
        Icon::FocusFrame => {
            for (dx, dy) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                let cx = 8.0 + dx * 5.0;
                let cy = 8.0 + dy * 5.0;
                painter.line_segment([pt(cx, cy), pt(cx - dx * 2.5, cy)], st);
                painter.line_segment([pt(cx, cy), pt(cx, cy - dy * 2.5)], st);
            }
            painter.circle_filled(pt(8.0, 8.0), 1.6 * s, color);
        }
        Icon::Maximize => {
            painter.rect_stroke(Rect::from_min_max(pt(3.0, 3.0), pt(13.0, 13.0)), 1.0, st, egui::StrokeKind::Inside);
        }
    }
}
