use crate::theme::{ACCENT_BLUE, ACCENT_GREEN, ACCENT_ORANGE, ACCENT_RED, TEXT_PRIMARY};
use egui::{pos2, Color32, Painter, Pos2, Rect, Stroke, Vec2};
use glam::{Mat4, Quat, Vec3, Vec4};
use sculta_core::{CameraState, ViewPreset};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransformTool {
    Select,
    Move,
    Rotate,
    Scale,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GizmoHandle {
    AxisX,
    AxisY,
    AxisZ,
    PlaneXY,
    PlaneXZ,
    PlaneYZ,
    Free,
}

#[derive(Clone, Debug)]
pub struct GizmoDragState {
    pub node_idx: usize,
    pub tool: TransformTool,
    pub handle: GizmoHandle,
    pub start_translation: Vec3,
    pub start_rotation: Quat,
    pub start_scale: Vec3,
    pub start_mouse: Pos2,
    pub current_mouse: Pos2,
    pub is_modal: bool,
    pub delta_label: String,
}

impl GizmoDragState {
    pub fn set_axis_constraint(&mut self, axis: GizmoHandle) {
        self.handle = axis;
    }
}

pub fn world_to_screen(vp: Mat4, rect: Rect, world: Vec3) -> Option<(Pos2, f32)> {
    let clip: Vec4 = vp * Vec4::new(world.x, world.y, world.z, 1.0);
    if clip.w <= 1e-4 {
        return None;
    }
    let ndc = clip.truncate() / clip.w;
    if ndc.z < -0.5 || ndc.z > 1.5 {
        return None;
    }
    let sx = rect.min.x + (ndc.x * 0.5 + 0.5) * rect.width();
    let sy = rect.min.y + (0.5 - ndc.y * 0.5) * rect.height();
    Some((pos2(sx, sy), clip.w))
}

fn dist_point_seg(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let len2 = ab.length_sq();
    if len2 < 1e-4 {
        return p.distance(a);
    }
    let t = ((p - a).dot(ab) / len2).clamp(0.0, 1.0);
    p.distance(a + ab * t)
}

fn axis_color(h: GizmoHandle, active: bool) -> Color32 {
    let c = match h {
        GizmoHandle::AxisX | GizmoHandle::PlaneYZ => ACCENT_RED,
        GizmoHandle::AxisY | GizmoHandle::PlaneXZ => ACCENT_GREEN,
        GizmoHandle::AxisZ | GizmoHandle::PlaneXY => ACCENT_BLUE,
        GizmoHandle::Free => ACCENT_ORANGE,
    };
    if active {
        Color32::from_rgb(255, 224, 130)
    } else {
        c
    }
}

fn handle_axis_vec(h: GizmoHandle) -> Vec3 {
    match h {
        GizmoHandle::AxisX => Vec3::X,
        GizmoHandle::AxisY => Vec3::Y,
        GizmoHandle::AxisZ => Vec3::Z,
        _ => Vec3::ZERO,
    }
}

pub fn hit_test_gizmo(
    cam: &CameraState,
    rect: Rect,
    pivot: Vec3,
    tool: TransformTool,
    pointer: Pos2,
) -> Option<GizmoHandle> {
    if tool == TransformTool::Select || !rect.contains(pointer) {
        return None;
    }
    let aspect = rect.width() / rect.height().max(1.0);
    let vp = cam.view_proj(aspect);
    let (center_s, w_depth) = world_to_screen(vp, rect, pivot)?;
    let gizmo_len = (w_depth * 0.16).clamp(0.25, 20.0);

    if center_s.distance(pointer) <= 13.0 {
        return Some(GizmoHandle::Free);
    }

    match tool {
        TransformTool::Move | TransformTool::Scale => {
            // Check plane squares first for Move
            if tool == TransformTool::Move {
                let p_off = gizmo_len * 0.38;
                for (h, a, b) in [
                    (GizmoHandle::PlaneXY, Vec3::X, Vec3::Y),
                    (GizmoHandle::PlaneXZ, Vec3::X, Vec3::Z),
                    (GizmoHandle::PlaneYZ, Vec3::Y, Vec3::Z),
                ] {
                    if let Some((ps, _)) = world_to_screen(vp, rect, pivot + (a + b) * p_off) {
                        if ps.distance(pointer) < 11.0 {
                            return Some(h);
                        }
                    }
                }
            }

            let mut best: Option<(GizmoHandle, f32)> = None;
            for (h, dir) in [
                (GizmoHandle::AxisX, Vec3::X),
                (GizmoHandle::AxisY, Vec3::Y),
                (GizmoHandle::AxisZ, Vec3::Z),
            ] {
                if let Some((end_s, _)) = world_to_screen(vp, rect, pivot + dir * gizmo_len) {
                    let d = dist_point_seg(pointer, center_s, end_s);
                    if d < 12.0 && best.map_or(true, |(_, bd)| d < bd) {
                        best = Some((h, d));
                    }
                }
            }
            best.map(|(h, _)| h)
        }
        TransformTool::Rotate => {
            let mut best: Option<(GizmoHandle, f32)> = None;
            let ring_r = gizmo_len * 0.92;
            for (h, u_ax, v_ax) in [
                (GizmoHandle::AxisX, Vec3::Y, Vec3::Z),
                (GizmoHandle::AxisY, Vec3::X, Vec3::Z),
                (GizmoHandle::AxisZ, Vec3::X, Vec3::Y),
            ] {
                let mut min_d = f32::INFINITY;
                for s in 0..36 {
                    let a0 = (s as f32 / 36.0) * std::f32::consts::TAU;
                    let a1 = ((s + 1) as f32 / 36.0) * std::f32::consts::TAU;
                    let p0 = pivot + (u_ax * a0.cos() + v_ax * a0.sin()) * ring_r;
                    let p1 = pivot + (u_ax * a1.cos() + v_ax * a1.sin()) * ring_r;
                    if let (Some((s0, _)), Some((s1, _))) = (world_to_screen(vp, rect, p0), world_to_screen(vp, rect, p1)) {
                        min_d = min_d.min(dist_point_seg(pointer, s0, s1));
                    }
                }
                if min_d < 11.0 && best.map_or(true, |(_, bd)| min_d < bd) {
                    best = Some((h, min_d));
                }
            }
            best.map(|(h, _)| h)
        }
        TransformTool::Select => None,
    }
}

pub fn apply_gizmo_drag(
    cam: &CameraState,
    rect: Rect,
    drag: &mut GizmoDragState,
    snap_enabled: bool,
    snap_step: f32,
) -> (Vec3, Quat, Vec3) {
    let delta_px = drag.current_mouse - drag.start_mouse;
    let aspect = rect.width() / rect.height().max(1.0);
    let vp = cam.view_proj(aspect);
    let pivot = drag.start_translation;
    let world_per_px = (cam.distance * 0.0016).max(0.0005);

    match drag.tool {
        TransformTool::Move => {
            let mut tr = drag.start_translation;
            let (origin_s, _) = world_to_screen(vp, rect, pivot).unwrap_or((drag.start_mouse, 1.0));
            match drag.handle {
                GizmoHandle::AxisX | GizmoHandle::AxisY | GizmoHandle::AxisZ => {
                    let axis = handle_axis_vec(drag.handle);
                    let (end_s, _) = world_to_screen(vp, rect, pivot + axis).unwrap_or((origin_s + Vec2::X * 50.0, 1.0));
                    let screen_dir = (end_s - origin_s).normalized();
                    let px_proj = delta_px.dot(screen_dir);
                    let px_per_unit = (end_s - origin_s).length().max(4.0);
                    let mut amt = px_proj / px_per_unit;
                    if snap_enabled {
                        let step = snap_step.max(0.01);
                        amt = (amt / step).round() * step;
                    }
                    tr += axis * amt;
                    drag.delta_label = format!("Mover {:?}: {amt:+.3}m", drag.handle);
                }
                GizmoHandle::PlaneXY | GizmoHandle::PlaneXZ | GizmoHandle::PlaneYZ | GizmoHandle::Free => {
                    let view_dir = (cam.target - cam.eye()).normalize_or_zero();
                    let right = view_dir.cross(Vec3::Y).normalize_or(Vec3::X);
                    let up = right.cross(view_dir).normalize_or(Vec3::Y);
                    let mut move_v = right * (delta_px.x * world_per_px) - up * (delta_px.y * world_per_px);
                    match drag.handle {
                        GizmoHandle::PlaneXY => move_v.z = 0.0,
                        GizmoHandle::PlaneXZ => move_v.y = 0.0,
                        GizmoHandle::PlaneYZ => move_v.x = 0.0,
                        _ => {}
                    }
                    tr += move_v;
                    if snap_enabled {
                        let step = snap_step.max(0.01);
                        tr = (tr / step).round() * step;
                    }
                    let d = tr - drag.start_translation;
                    drag.delta_label = format!("Δ ({:+.2}, {:+.2}, {:+.2})m", d.x, d.y, d.z);
                }
            }
            (tr, drag.start_rotation, drag.start_scale)
        }
        TransformTool::Rotate => {
            let view_dir = (cam.target - cam.eye()).normalize_or_zero();
            let axis = match drag.handle {
                GizmoHandle::AxisX => Vec3::X,
                GizmoHandle::AxisY => Vec3::Y,
                GizmoHandle::AxisZ => Vec3::Z,
                _ => -view_dir,
            };
            let (origin_s, _) = world_to_screen(vp, rect, pivot).unwrap_or((drag.start_mouse, 1.0));
            let v0 = drag.start_mouse - origin_s;
            let v1 = drag.current_mouse - origin_s;
            let mut angle = if v0.length_sq() > 25.0 && v1.length_sq() > 25.0 {
                let a0 = v0.y.atan2(v0.x);
                let a1 = v1.y.atan2(v1.x);
                let mut da = a1 - a0;
                if da > std::f32::consts::PI { da -= std::f32::consts::TAU; }
                if da < -std::f32::consts::PI { da += std::f32::consts::TAU; }
                // Flip sign if viewing axis from opposite side
                if axis.dot(-view_dir) < 0.0 { -da } else { da }
            } else {
                delta_px.x * 0.01
            };
            if snap_enabled {
                let step = 5.0f32.to_radians();
                angle = (angle / step).round() * step;
            }
            let rot = Quat::from_axis_angle(axis.normalize_or(Vec3::Y), angle) * drag.start_rotation;
            drag.delta_label = format!("Girar: {:+.1}°", angle.to_degrees());
            (drag.start_translation, rot.normalize(), drag.start_scale)
        }
        TransformTool::Scale => {
            let mut sc = drag.start_scale;
            let (origin_s, _) = world_to_screen(vp, rect, pivot).unwrap_or((drag.start_mouse, 1.0));
            match drag.handle {
                GizmoHandle::AxisX | GizmoHandle::AxisY | GizmoHandle::AxisZ => {
                    let axis = handle_axis_vec(drag.handle);
                    let (end_s, _) = world_to_screen(vp, rect, pivot + axis).unwrap_or((origin_s + Vec2::X * 50.0, 1.0));
                    let screen_dir = (end_s - origin_s).normalized();
                    let factor = (1.0 + delta_px.dot(screen_dir) * 0.008).clamp(0.05, 10.0);
                    let mut mul = Vec3::ONE;
                    if drag.handle == GizmoHandle::AxisX { mul.x = factor; }
                    if drag.handle == GizmoHandle::AxisY { mul.y = factor; }
                    if drag.handle == GizmoHandle::AxisZ { mul.z = factor; }
                    sc *= mul;
                    drag.delta_label = format!("Escala {:?}: {:.2}x", drag.handle, factor);
                }
                _ => {
                    let factor = (1.0 + (delta_px.x - delta_px.y) * 0.006).clamp(0.05, 10.0);
                    sc *= Vec3::splat(factor);
                    drag.delta_label = format!("Escala: {:.2}x", factor);
                }
            }
            (drag.start_translation, drag.start_rotation, sc)
        }
        TransformTool::Select => (drag.start_translation, drag.start_rotation, drag.start_scale),
    }
}

pub fn draw_3d_gizmo(
    painter: &Painter,
    cam: &CameraState,
    rect: Rect,
    pivot: Vec3,
    tool: TransformTool,
    hovered_or_active: Option<GizmoHandle>,
    drag: Option<&GizmoDragState>,
) {
    if tool == TransformTool::Select {
        return;
    }
    let aspect = rect.width() / rect.height().max(1.0);
    let vp = cam.view_proj(aspect);
    let Some((center_s, w_depth)) = world_to_screen(vp, rect, pivot) else {
        return;
    };
    if !rect.expand(40.0).contains(center_s) {
        return;
    }
    let gizmo_len = (w_depth * 0.16).clamp(0.25, 20.0);

    match tool {
        TransformTool::Move | TransformTool::Scale => {
            if tool == TransformTool::Move {
                let off = gizmo_len * 0.36;
                for (h, a, b) in [
                    (GizmoHandle::PlaneXY, Vec3::X, Vec3::Y),
                    (GizmoHandle::PlaneXZ, Vec3::X, Vec3::Z),
                    (GizmoHandle::PlaneYZ, Vec3::Y, Vec3::Z),
                ] {
                    if let Some((ps, _)) = world_to_screen(vp, rect, pivot + (a + b) * off) {
                        let col = axis_color(h, hovered_or_active == Some(h));
                        let fill = Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 70);
                        let r = Rect::from_center_size(ps, Vec2::splat(10.0));
                        painter.rect_filled(r, 1.0, fill);
                        painter.rect_stroke(r, 1.0, Stroke::new(1.2_f32, col), egui::StrokeKind::Inside);
                    }
                }
            }

            for (h, dir, lbl) in [
                (GizmoHandle::AxisX, Vec3::X, "X"),
                (GizmoHandle::AxisY, Vec3::Y, "Y"),
                (GizmoHandle::AxisZ, Vec3::Z, "Z"),
            ] {
                if let Some((end_s, _)) = world_to_screen(vp, rect, pivot + dir * gizmo_len) {
                    let act = hovered_or_active == Some(h);
                    let col = axis_color(h, act);
                    let width: f32 = if act { 3.2 } else { 2.2 };
                    painter.line_segment([center_s, end_s], Stroke::new(width, col));
                    if tool == TransformTool::Move {
                        let d = (end_s - center_s).normalized();
                        let perp = Vec2::new(-d.y, d.x);
                        let tip = end_s + d * 8.0;
                        painter.add(egui::Shape::convex_polygon(
                            vec![tip, end_s + perp * 4.5, end_s - perp * 4.5],
                            col,
                            Stroke::NONE,
                        ));
                        painter.text(tip + d * 8.0, egui::Align2::CENTER_CENTER, lbl, egui::FontId::proportional(10.5), col);
                    } else {
                        painter.rect_filled(Rect::from_center_size(end_s, Vec2::splat(8.0)), 1.0, col);
                    }
                }
            }
        }
        TransformTool::Rotate => {
            let ring_r = gizmo_len * 0.92;
            let eye = cam.eye();
            for (h, u_ax, v_ax) in [
                (GizmoHandle::AxisX, Vec3::Y, Vec3::Z),
                (GizmoHandle::AxisY, Vec3::X, Vec3::Z),
                (GizmoHandle::AxisZ, Vec3::X, Vec3::Y),
            ] {
                let act = hovered_or_active == Some(h);
                let base_col = axis_color(h, act);
                let width: f32 = if act { 2.8 } else { 1.8 };
                let center_dist = pivot.distance(eye);
                for s in 0..48 {
                    let a0 = (s as f32 / 48.0) * std::f32::consts::TAU;
                    let a1 = ((s + 1) as f32 / 48.0) * std::f32::consts::TAU;
                    let p0 = pivot + (u_ax * a0.cos() + v_ax * a0.sin()) * ring_r;
                    let p1 = pivot + (u_ax * a1.cos() + v_ax * a1.sin()) * ring_r;
                    let front = ((p0 + p1) * 0.5).distance(eye) <= center_dist + ring_r * 0.2;
                    let col = if front || act {
                        base_col
                    } else {
                        Color32::from_rgba_unmultiplied(base_col.r(), base_col.g(), base_col.b(), 60)
                    };
                    if let (Some((s0, _)), Some((s1, _))) = (world_to_screen(vp, rect, p0), world_to_screen(vp, rect, p1)) {
                        painter.line_segment([s0, s1], Stroke::new(width, col));
                    }
                }
            }
        }
        TransformTool::Select => {}
    }

    let c_act = hovered_or_active == Some(GizmoHandle::Free);
    let c_col = if c_act { Color32::WHITE } else { ACCENT_ORANGE };
    painter.circle_stroke(center_s, 7.0, Stroke::new(1.8_f32, c_col));

    if let Some(d) = drag {
        if !d.delta_label.is_empty() {
            let hud_pos = Pos2::new(rect.center().x, rect.min.y + 18.0);
            let galley = painter.layout_no_wrap(d.delta_label.clone(), egui::FontId::monospace(11.5), TEXT_PRIMARY);
            let box_r = Rect::from_center_size(hud_pos, galley.size() + Vec2::new(16.0, 8.0));
            painter.rect_filled(box_r, 4.0, Color32::from_rgba_unmultiplied(16, 18, 22, 220));
            painter.rect_stroke(box_r, 4.0, Stroke::new(1.0_f32, ACCENT_ORANGE), egui::StrokeKind::Inside);
            painter.galley(box_r.min + Vec2::new(8.0, 4.0), galley, TEXT_PRIMARY);
        }
    }
}

/// Interactive top-right XYZ orientation widget: click axis bubbles to snap camera view, drag to orbit.
pub fn interact_and_draw_orientation_gizmo(
    ui: &mut egui::Ui,
    rect: Rect,
    cam: &mut CameraState,
) -> bool {
    let center = Pos2::new(rect.max.x - 42.0, rect.min.y + 42.0);
    let hit_rect = Rect::from_center_size(center, Vec2::splat(66.0));
    let id = ui.id().with("orient_gizmo");
    let resp = ui.interact(hit_rect, id, egui::Sense::click_and_drag());

    let view = glam::Mat3::from_mat4(cam.view_matrix());
    let mut handles = [
        (Vec3::X, ACCENT_RED, "+X", ViewPreset::Right, 0.0f32),
        (-Vec3::X, Color32::from_rgb(135, 45, 45), "-X", ViewPreset::Left, 0.0),
        (Vec3::Y, ACCENT_GREEN, "+Y", ViewPreset::Top, 0.0),
        (-Vec3::Y, Color32::from_rgb(45, 125, 65), "-Y", ViewPreset::Bottom, 0.0),
        (Vec3::Z, ACCENT_BLUE, "+Z", ViewPreset::Front, 0.0),
        (-Vec3::Z, Color32::from_rgb(45, 85, 145), "-Z", ViewPreset::Back, 0.0),
    ];
    for item in &mut handles {
        let p = view * item.0;
        item.4 = p.z;
    }
    handles.sort_by(|a, b| a.4.total_cmp(&b.4));

    let mut changed = false;
    if resp.dragged() {
        let d = resp.drag_delta();
        if d.length_sq() > 0.0 {
            cam.yaw -= d.x * 0.008;
            cam.pitch = (cam.pitch + d.y * 0.008).clamp(-1.55, 1.55);
            changed = true;
        }
    }

    if resp.clicked() {
        if let Some(ptr) = resp.interact_pointer_pos() {
            for (ax, _, _, preset, _) in &handles {
                let p = view * *ax;
                let end = Pos2::new(center.x + p.x * 22.0, center.y - p.y * 22.0);
                if end.distance(ptr) <= 10.0 {
                    cam.apply_preset(*preset);
                    changed = true;
                    break;
                }
            }
        }
    }

    let painter = ui.painter();
    let bg_alpha = if resp.hovered() { 215 } else { 155 };
    painter.circle_filled(center, 30.0, Color32::from_rgba_unmultiplied(18, 20, 26, bg_alpha));
    if resp.hovered() {
        painter.circle_stroke(center, 30.0, Stroke::new(1.0_f32, Color32::from_rgb(65, 72, 86)));
    }

    for (ax, col, lbl, _, depth) in handles {
        let p = view * ax;
        let end = Pos2::new(center.x + p.x * 22.0, center.y - p.y * 22.0);
        if depth >= -0.05 {
            painter.line_segment([center, end], Stroke::new(2.0_f32, col));
            painter.circle_filled(end, 6.5, col);
            painter.text(end, egui::Align2::CENTER_CENTER, lbl, egui::FontId::proportional(8.5), Color32::from_rgb(16, 18, 22));
        } else {
            painter.circle_filled(end, 4.0, col);
        }
    }
    changed
}
