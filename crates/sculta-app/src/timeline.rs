use crate::icons::Icon;
use crate::theme::{self, ACCENT_BLUE, ACCENT_CYAN, ACCENT_ORANGE, ACCENT_RED, BG_INPUT, BORDER_SUBTLE, TEXT_DIM, TEXT_PRIMARY};
use crate::widgets;
use egui::{pos2, vec2, Color32, Rect, Sense, Stroke, Ui};
use sculta_core::{AnimChannel, AnimInterp, AnimPath, AnimValues, AnimationClip, Scene};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimelineViewMode {
    DopeSheet,
    GraphEditor,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DragTarget {
    DopeKey { ch_idx: usize, key_idx: usize },
    GraphKey { ch_idx: usize, axis: usize, key_idx: usize },
    GraphHandleIn { ch_idx: usize, axis: usize, key_idx: usize },
    GraphHandleOut { ch_idx: usize, axis: usize, key_idx: usize },
}

pub struct TimelineState {
    pub mode: TimelineViewMode,
    pub selected_channel: usize,
    pub selected_key: Option<(usize, usize)>, // (ch_idx, key_idx)
    pub graph_zoom_y: f32,
    pub graph_pan_y: f32,
    drag_target: Option<DragTarget>,
}

impl Default for TimelineState {
    fn default() -> Self {
        Self {
            mode: TimelineViewMode::DopeSheet,
            selected_channel: 0,
            selected_key: None,
            graph_zoom_y: 2.5,
            graph_pan_y: 0.0,
            drag_target: None,
        }
    }
}

pub struct TimelineEvents {
    pub modified_pose: bool,
    pub request_export_mp4: bool,
    pub request_export_png_seq: bool,
    pub log_msg: Option<String>,
}

impl TimelineState {
    pub fn draw(
        &mut self,
        ui: &mut Ui,
        scene: &mut Scene,
        active_clip: &mut usize,
        active_node: Option<usize>,
        anim_playing: &mut bool,
        anim_loop: &mut bool,
        anim_speed: &mut f32,
        anim_time: &mut f32,
        video_status: &str,
    ) -> TimelineEvents {
        let mut ev = TimelineEvents {
            modified_pose: false,
            request_export_mp4: false,
            request_export_png_seq: false,
            log_msg: None,
        };

        let clip_count = scene.animations.len();
        if *active_clip >= clip_count && clip_count > 0 {
            *active_clip = 0;
        }

        // Compact header bar with vector icon controls
        ui.horizontal_wrapped(|ui| {
            let sel_name = scene
                .animations
                .get(*active_clip)
                .map(|c| format!("{} ({:.2}s)", c.name, c.duration))
                .unwrap_or_else(|| "Sem clips".to_string());
            egui::ComboBox::from_id_salt("clip_cb_v2")
                .selected_text(sel_name)
                .width(175.0)
                .show_ui(ui, |ui| {
                    let labels: Vec<String> = scene
                        .animations
                        .iter()
                        .map(|c| format!("{} ({:.2}s)", c.name, c.duration))
                        .collect();
                    for (i, label) in labels.into_iter().enumerate() {
                        if ui.selectable_value(active_clip, i, label).changed() {
                            *anim_time = 0.0;
                            self.selected_key = None;
                            scene.evaluate_animation(*active_clip, 0.0);
                            ev.modified_pose = true;
                        }
                    }
                });

            // Leave equal space around the transport when the panel is wide.
            let pad=((ui.available_width()-615.)*0.5).max(0.);
            ui.add_space(pad);
            let play_ic = if *anim_playing { Icon::Pause } else { Icon::Play };
            if widgets::icon_button(ui, play_ic, *anim_playing, "Reproduzir / Pausar (Espaço)").clicked() && clip_count > 0 {
                *anim_playing = !*anim_playing;
            }
            if widgets::icon_button(ui, Icon::Stop, false, "Parar e Voltar à Pose Inicial").clicked() {
                *anim_playing = false;
                *anim_time = 0.0;
                scene.restore_rest_transforms();
                ev.modified_pose = true;
            }
            if widgets::icon_button(ui, Icon::Loop, *anim_loop, "Loop Contínuo").clicked() {
                *anim_loop = !*anim_loop;
            }
            ui.add(egui::DragValue::new(anim_speed).speed(0.05).range(0.1..=4.0).suffix("x"));

            ui.separator();
            if widgets::icon_button(ui, Icon::DopeSheet, self.mode == TimelineViewMode::DopeSheet, "Dope Sheet (arrastar keyframes)").clicked() {
                self.mode = TimelineViewMode::DopeSheet;
            }
            if widgets::icon_button(ui, Icon::Curve, self.mode == TimelineViewMode::GraphEditor, "Graph Editor (editar curvas e tangentes Bézier)").clicked() {
                self.mode = TimelineViewMode::GraphEditor;
            }

            if widgets::icon_button(ui, Icon::Keyframe, false, "Inserir Keyframe de Posição/Rotação no frame atual").clicked() {
                if let Some(n_idx) = active_node {
                    insert_keyframe(scene, active_clip, n_idx, *anim_time);
                    ev.log_msg = Some(format!("Keyframe inserido em {:.2}s", *anim_time));
                    ev.modified_pose = true;
                }
            }
            if let Some((ci, ki)) = self.selected_key {
                if widgets::icon_button(ui, Icon::Trash, false, "Remover Keyframe Selecionado (Delete)").clicked()
                    || (!ui.ctx().wants_keyboard_input() && ui.input(|i| i.key_pressed(egui::Key::Delete)))
                {
                    if remove_keyframe(scene, *active_clip, ci, ki) {
                        self.selected_key = None;
                        scene.evaluate_animation(*active_clip, *anim_time);
                        ev.modified_pose = true;
                    }
                }
            }

            ui.separator();
            ui.add_space(pad);
            let (ir,_)=ui.allocate_exact_size(vec2(17.,17.),Sense::hover());
            crate::icons::paint(ui.painter(),ir,Icon::Export,TEXT_DIM);
            ui.menu_button("Exportar…",|ui|{
                if ui.button("Vídeo MP4").clicked() {ev.request_export_mp4=true;ui.close_menu();}
                if ui.button("Sequência PNG").clicked() {ev.request_export_png_seq=true;ui.close_menu();}
            });
        });

        if !video_status.is_empty() {
            ui.colored_label(ACCENT_CYAN, video_status);
        }

        let dur = scene
            .animations
            .get(*active_clip)
            .map(|c| c.duration)
            .unwrap_or(2.0)
            .max(0.05);
        let mut t_edit = *anim_time;
        ui.spacing_mut().slider_width=(ui.available_width()-202.).max(55.);
        if ui
            .add(egui::Slider::new(&mut t_edit, 0.0..=dur).text(format!("Frame {} / {dur:.2}s", (*anim_time * 30.0).round())))
            .changed()
        {
            *anim_playing = false;
            *anim_time = t_edit;
            scene.evaluate_animation(*active_clip, *anim_time);
            ev.modified_pose = true;
        }

        ui.spacing_mut().slider_width=96.;
        // Morph Target Sliders if selected mesh has shape keys
        if let Some(n_idx) = active_node {
            if let Some(&p_idx) = scene.nodes.get(n_idx).and_then(|n| n.primitives.first()) {
                if let Some(mesh) = scene.meshes.get_mut(p_idx) {
                    if !mesh.morph_targets.is_empty() {
                        ui.horizontal_wrapped(|ui| {
                            ui.strong("Morphs:");
                            for (mi, tgt) in mesh.morph_targets.iter().enumerate() {
                                if let Some(w) = mesh.morph_weights.get_mut(mi) {
                                    if ui.add(egui::Slider::new(w, 0.0..=1.0).text(&tgt.name)).changed() {
                                        ev.modified_pose = true;
                                    }
                                }
                            }
                        });
                    }
                }
            }
        }

        let rect = ui.available_rect_before_wrap();
        if rect.height() < 28.0 || clip_count == 0 {
            if clip_count == 0 {
                ui.colored_label(TEXT_DIM, "Nenhum clip ativo — clique no ícone Losango (+Keyframe) para criar um clip manual.");
            }
            return ev;
        }

        match self.mode {
            TimelineViewMode::DopeSheet => {
                let Some(clip) = scene.animations.get_mut(*active_clip) else { return ev; };
                let ch_count = clip.channels.len();
                let node_names: Vec<String> = clip
                    .channels
                    .iter()
                    .map(|c| scene.nodes.get(c.target_node).map_or("Node".to_string(), |n| n.name.clone()))
                    .collect();

                if rect.width()>300. && rect.height()>78. {
                    let (r,resp)=ui.allocate_exact_size(vec2(rect.width(),23.),Sense::click_and_drag());
                    let start=r.left()+180.;
                    let width=r.width()-186.;
                    let ticks=(width/62.).floor().clamp(2.,20.) as usize;
                    let p=ui.painter();
                    p.rect_filled(r,3.,theme::BG_DEEP);
                    p.text(r.left_center()+vec2(7.,0.),egui::Align2::LEFT_CENTER,format!("Canais   ·   {ch_count}"),egui::FontId::proportional(13.),theme::TEXT_SECONDARY);
                    for i in 0..ticks {
                        let t=i as f32/ticks as f32;
                        let x=start+t*width;
                        p.vline(x,r.y_range(),Stroke::new(1_f32,theme::BORDER_SUBTLE));
                        p.text(pos2(x+5.,r.center().y),egui::Align2::LEFT_CENTER,format!("{:.2}",t*dur),egui::FontId::monospace(12.),TEXT_DIM);
                    }
                    if let Some(pos)=resp.interact_pointer_pos().filter(|p|p.x>=start){
                        *anim_playing=false;
                        *anim_time=((pos.x-start)/width).clamp(0.,1.)*dur;
                        scene.evaluate_animation(*active_clip,*anim_time);
                        ev.modified_pose=true;
                    }
                    let x=start+(*anim_time/dur).clamp(0.,1.)*width;
                    p.rect_filled(Rect::from_center_size(pos2(x,r.center().y),vec2(4.,r.height())),2.,ACCENT_CYAN);
                }
                let clip=&mut scene.animations[*active_clip];
                egui::ScrollArea::vertical().id_salt("ds_v2_scroll").show_rows(ui, 22.0, ch_count, |ui, range| {
                    for ci in range {
                        let ch = &mut clip.channels[ci];
                        let is_ch_sel = self.selected_channel == ci;
                        let row_rect = ui.allocate_space(vec2(ui.available_width(), 22.0)).1;
                        let name_rect = Rect::from_min_max(row_rect.min, pos2((row_rect.min.x + 175.0).min(row_rect.max.x), row_rect.max.y));
                        let name_resp = ui.interact(name_rect, ui.id().with(("ds_ch", ci)), Sense::click());
                        if name_resp.clicked() {
                            self.selected_channel = ci;
                        }
                        if is_ch_sel {
                            ui.painter().rect_filled(name_rect, 2.0, theme::ACCENT_ORANGE_SOFT);
                        }
                        ui.painter().with_clip_rect(name_rect.intersect(ui.clip_rect())).text(
                            pos2(name_rect.min.x + 6.0, name_rect.center().y),
                            egui::Align2::LEFT_CENTER,
                            format!("{} · {:?}", node_names[ci], ch.path),
                            egui::FontId::monospace(12.),
                            if is_ch_sel { Color32::WHITE } else { TEXT_PRIMARY },
                        );

                        let track_rect = Rect::from_min_max(
                            pos2(row_rect.min.x + 180.0, row_rect.min.y + 2.0),
                            pos2(row_rect.max.x - 6.0, row_rect.max.y - 2.0),
                        );
                        if track_rect.width() < 20.0 {
                            continue;
                        }
                        let track_resp = ui.interact(track_rect, ui.id().with(("ds_trk", ci)), Sense::click_and_drag());
                        ui.painter().rect_filled(track_rect, 2.0, if is_ch_sel {theme::BG_SURFACE} else if ci%2==0 {BG_INPUT} else {theme::BG_DEEP});

                        // Hit test / draw keyframes
                        if track_resp.drag_started() || track_resp.clicked() {
                            if let Some(ptr) = track_resp.interact_pointer_pos() {
                                let mut best: Option<(usize, f32)> = None;
                                for (ki, &kt) in ch.times.iter().enumerate() {
                                    let x = track_rect.min.x + (kt / dur).clamp(0.0, 1.0) * track_rect.width();
                                    let d = (ptr.x - x).abs();
                                    if d <= 8.0 && best.map_or(true, |(_, bd)| d < bd) {
                                        best = Some((ki, d));
                                    }
                                }
                                if let Some((ki, _)) = best {
                                    self.selected_channel = ci;
                                    self.selected_key = Some((ci, ki));
                                    if track_resp.drag_started() {
                                        self.drag_target = Some(DragTarget::DopeKey { ch_idx: ci, key_idx: ki });
                                    }
                                }
                            }
                        }

                        if track_resp.dragged() {
                            if let Some(DragTarget::DopeKey { ch_idx, key_idx }) = self.drag_target {
                                if ch_idx == ci {
                                    if let Some(ptr) = track_resp.interact_pointer_pos() {
                                        let new_t = (((ptr.x - track_rect.min.x) / track_rect.width()).clamp(0.0, 1.0)) * dur;
                                        if let Some(new_ki) = move_keyframe_time(ch, key_idx, new_t) {
                                            self.drag_target = Some(DragTarget::DopeKey { ch_idx, key_idx: new_ki });
                                            self.selected_key = Some((ch_idx, new_ki));
                                            ev.modified_pose = true;
                                        }
                                    }
                                }
                            }
                        }
                        if track_resp.drag_stopped() {
                            self.drag_target = None;
                        }

                        for (ki, &kt) in ch.times.iter().enumerate() {
                            let x = track_rect.min.x + (kt / dur).clamp(0.0, 1.0) * track_rect.width();
                            let c = pos2(x, track_rect.center().y);
                            let d = if self.selected_key == Some((ci, ki)) { 6.0 } else { 4.3 };
                            let col = if self.selected_key == Some((ci, ki)) { Color32::WHITE } else if is_ch_sel { ACCENT_ORANGE } else { theme::TEXT_SECONDARY };
                            ui.painter().add(egui::Shape::convex_polygon(
                                vec![pos2(c.x, c.y - d), pos2(c.x + d, c.y), pos2(c.x, c.y + d), pos2(c.x - d, c.y)],
                                col,
                                Stroke::NONE,
                            ));
                        }
                        let px = track_rect.min.x + (*anim_time / dur).clamp(0.0, 1.0) * track_rect.width();
                        ui.painter().line_segment([pos2(px, track_rect.min.y), pos2(px, track_rect.max.y)], Stroke::new(1.5_f32, ACCENT_CYAN));
                    }
                });
            }
            TimelineViewMode::GraphEditor => {
                // Editable F-Curves + Bezier handles for selected channel
                let ch_idx = self.selected_channel.min(scene.animations[*active_clip].channels.len().saturating_sub(1));
                ui.horizontal(|ui| {
                    let clip = &mut scene.animations[*active_clip];
                    let labels: Vec<String> = clip
                        .channels
                        .iter()
                        .map(|c| {
                            let nn = scene.nodes.get(c.target_node).map_or("Node", |n| n.name.as_str());
                            format!("{nn} [{:?}]", c.path)
                        })
                        .collect();
                    egui::ComboBox::from_id_salt("ge_chan_cb")
                        .selected_text(labels.get(ch_idx).cloned().unwrap_or_default())
                        .width(200.0)
                        .show_ui(ui, |ui| {
                            for (i, l) in labels.iter().enumerate() {
                                ui.selectable_value(&mut self.selected_channel, i, l);
                            }
                        });
                    if let Some(ch) = clip.channels.get_mut(ch_idx) {
                        ui.selectable_value(&mut ch.interpolation, AnimInterp::Linear, "Linear");
                        ui.selectable_value(&mut ch.interpolation, AnimInterp::Step, "Step");
                        ui.selectable_value(&mut ch.interpolation, AnimInterp::CubicSpline, "Bézier/Cubic");
                    }
                    ui.add(egui::DragValue::new(&mut self.graph_zoom_y).speed(0.1).range(0.2..=20.0).prefix("±Y "));
                });

                let g_rect = ui.available_rect_before_wrap();
                let g_rect = Rect::from_min_size(g_rect.min, vec2(g_rect.width(), g_rect.height().max(110.0)));
                let resp = ui.interact(g_rect, ui.id().with("graph_editor_canvas"), Sense::click_and_drag());

                let p = ui.painter_at(g_rect);
                p.rect_filled(g_rect, 3.0, BG_INPUT);
                p.rect_stroke(g_rect, 3.0, Stroke::new(1.0_f32, BORDER_SUBTLE), egui::StrokeKind::Inside);

                // Pan vertically via middle/right drag, zoom via scroll
                if resp.hovered() {
                    let sc = ui.input(|i| i.raw_scroll_delta.y);
                    if sc.abs() > 0.1 {
                        self.graph_zoom_y = (self.graph_zoom_y * (-sc * 0.002).exp()).clamp(0.2, 30.0);
                    }
                }
                if resp.dragged_by(egui::PointerButton::Middle) || resp.dragged_by(egui::PointerButton::Secondary) {
                    self.graph_pan_y += resp.drag_delta().y / (g_rect.height().max(1.0) * 0.5) * self.graph_zoom_y;
                }

                // Grid horizontal baseline
                let val_to_y = |v: f32| -> f32 {
                    let norm = (v - self.graph_pan_y) / self.graph_zoom_y.max(0.05);
                    g_rect.center().y - norm * (g_rect.height() * 0.42)
                };
                let y_to_val = |py: f32| -> f32 {
                    let norm = (g_rect.center().y - py) / (g_rect.height().max(1.0) * 0.42);
                    norm * self.graph_zoom_y + self.graph_pan_y
                };
                let time_to_x = |t: f32| g_rect.min.x + (t / dur).clamp(0.0, 1.0) * g_rect.width();
                let x_to_time = |px: f32| (((px - g_rect.min.x) / g_rect.width().max(1.0)).clamp(0.0, 1.0)) * dur;

                let y0 = val_to_y(0.0);
                p.line_segment([pos2(g_rect.min.x, y0), pos2(g_rect.max.x, y0)], Stroke::new(1.0_f32, Color32::from_rgb(52, 58, 70)));

                let clip = &mut scene.animations[*active_clip];
                if let Some(ch) = clip.channels.get_mut(ch_idx) {
                    ch.ensure_tangents();
                    let axis_cols = [ACCENT_RED, theme::ACCENT_GREEN, ACCENT_BLUE];
                    let axes = match &ch.values {
                        AnimValues::Vec3(_) => 3,
                        AnimValues::Quat(_) => 3,
                        AnimValues::Weights(ws) => ws.first().map(|v| v.len().min(3)).unwrap_or(0),
                    };

                    // Hit test handles + points on pointer press
                    if resp.drag_started_by(egui::PointerButton::Primary) {
                        if let Some(ptr) = resp.interact_pointer_pos() {
                            'hit: for ax in 0..axes {
                                for ki in 0..ch.times.len() {
                                    let val = get_axis_val(&ch.values, ki, ax);
                                    let pt = pos2(time_to_x(ch.times[ki]), val_to_y(val));
                                    let h_scale = (dur * 0.12).max(0.05);
                                    let hin = pos2(time_to_x(ch.times[ki] - h_scale), val_to_y(val - ch.in_tangents[ki][ax] * h_scale));
                                    let hout = pos2(time_to_x(ch.times[ki] + h_scale), val_to_y(val + ch.out_tangents[ki][ax] * h_scale));

                                    if ptr.distance(pt) <= 8.0 {
                                        self.drag_target = Some(DragTarget::GraphKey { ch_idx, axis: ax, key_idx: ki });
                                        self.selected_key = Some((ch_idx, ki));
                                        break 'hit;
                                    } else if ptr.distance(hin) <= 7.0 {
                                        self.drag_target = Some(DragTarget::GraphHandleIn { ch_idx, axis: ax, key_idx: ki });
                                        ch.interpolation = AnimInterp::CubicSpline;
                                        break 'hit;
                                    } else if ptr.distance(hout) <= 7.0 {
                                        self.drag_target = Some(DragTarget::GraphHandleOut { ch_idx, axis: ax, key_idx: ki });
                                        ch.interpolation = AnimInterp::CubicSpline;
                                        break 'hit;
                                    }
                                }
                            }
                        }
                    }

                    if resp.dragged_by(egui::PointerButton::Primary) {
                        if let Some(ptr) = resp.interact_pointer_pos() {
                            match self.drag_target {
                                Some(DragTarget::GraphKey { ch_idx: c, axis, key_idx }) if c == ch_idx => {
                                    let new_v = y_to_val(ptr.y);
                                    set_axis_val(&mut ch.values, key_idx, axis, new_v);
                                    let new_t = x_to_time(ptr.x);
                                    if let Some(nki) = move_keyframe_time(ch, key_idx, new_t) {
                                        self.drag_target = Some(DragTarget::GraphKey { ch_idx: c, axis, key_idx: nki });
                                        self.selected_key = Some((c, nki));
                                    }
                                    ev.modified_pose = true;
                                }
                                Some(DragTarget::GraphHandleIn { ch_idx: c, axis, key_idx }) if c == ch_idx => {
                                    let val = get_axis_val(&ch.values, key_idx, axis);
                                    let h_scale = (dur * 0.12).max(0.05);
                                    let dv = (val - y_to_val(ptr.y)) / h_scale;
                                    ch.in_tangents[key_idx][axis] = dv.clamp(-50.0, 50.0);
                                    ev.modified_pose = true;
                                }
                                Some(DragTarget::GraphHandleOut { ch_idx: c, axis, key_idx }) if c == ch_idx => {
                                    let val = get_axis_val(&ch.values, key_idx, axis);
                                    let h_scale = (dur * 0.12).max(0.05);
                                    let dv = (y_to_val(ptr.y) - val) / h_scale;
                                    ch.out_tangents[key_idx][axis] = dv.clamp(-50.0, 50.0);
                                    ev.modified_pose = true;
                                }
                                _ => {}
                            }
                        }
                    }
                    if resp.drag_stopped() {
                        self.drag_target = None;
                    }

                    // Render sampled curves + control points + tangent handles
                    for ax in 0..axes {
                        let col = axis_cols[ax % axis_cols.len()];
                        if ch.times.len() >= 2 {
                            let mut pts = Vec::with_capacity(ch.times.len() * 8);
                            for k in 0..ch.times.len() - 1 {
                                let t0 = ch.times[k];
                                let t1 = ch.times[k + 1];
                                let v0 = get_axis_val(&ch.values, k, ax);
                                let v1 = get_axis_val(&ch.values, k + 1, ax);
                                let dt = (t1 - t0).max(1e-5);
                                let m0 = ch.out_tangents[k][ax];
                                let m1 = ch.in_tangents[k + 1][ax];
                                let steps = if ch.interpolation == AnimInterp::CubicSpline { 8 } else { 1 };
                                for s in 0..=steps {
                                    let u = s as f32 / steps as f32;
                                    let val = match ch.interpolation {
                                        AnimInterp::Step => if u < 1.0 { v0 } else { v1 },
                                        AnimInterp::Linear => v0 + (v1 - v0) * u,
                                        AnimInterp::CubicSpline => {
                                            let u2 = u * u;
                                            let u3 = u2 * u;
                                            v0 * (2.0 * u3 - 3.0 * u2 + 1.0)
                                                + m0 * dt * (u3 - 2.0 * u2 + u)
                                                + v1 * (-2.0 * u3 + 3.0 * u2)
                                                + m1 * dt * (u3 - u2)
                                        }
                                    };
                                    pts.push(pos2(time_to_x(t0 + dt * u), val_to_y(val)));
                                }
                            }
                            p.add(egui::Shape::line(pts, Stroke::new(1.6_f32, col)));
                        }

                        for ki in 0..ch.times.len() {
                            let val = get_axis_val(&ch.values, ki, ax);
                            let pt = pos2(time_to_x(ch.times[ki]), val_to_y(val));
                            let h_scale = (dur * 0.12).max(0.05);
                            let hin = pos2(time_to_x(ch.times[ki] - h_scale), val_to_y(val - ch.in_tangents[ki][ax] * h_scale));
                            let hout = pos2(time_to_x(ch.times[ki] + h_scale), val_to_y(val + ch.out_tangents[ki][ax] * h_scale));

                            let h_col = Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 150);
                            p.line_segment([hin, pt], Stroke::new(1.0_f32, h_col));
                            p.line_segment([pt, hout], Stroke::new(1.0_f32, h_col));
                            p.circle_filled(hin, 3.0, Color32::from_rgb(200, 210, 225));
                            p.circle_filled(hout, 3.0, Color32::from_rgb(200, 210, 225));

                            let is_sel = self.selected_key == Some((ch_idx, ki));
                            p.circle_filled(pt, if is_sel { 5.0 } else { 3.8 }, if is_sel { Color32::WHITE } else { col });
                        }
                    }
                }

                let px = time_to_x(*anim_time);
                p.line_segment([pos2(px, g_rect.min.y), pos2(px, g_rect.max.y)], Stroke::new(1.5_f32, ACCENT_CYAN));
            }
        }

        if ev.modified_pose {
            scene.evaluate_animation(*active_clip, *anim_time);
        }
        ev
    }
}

fn get_axis_val(vals: &AnimValues, ki: usize, ax: usize) -> f32 {
    match vals {
        AnimValues::Vec3(v) => v.get(ki).and_then(|a| a.get(ax)).copied().unwrap_or(0.0),
        AnimValues::Quat(q) => q.get(ki).and_then(|a| a.get(ax)).copied().unwrap_or(0.0),
        AnimValues::Weights(w) => w.get(ki).and_then(|a| a.get(ax)).copied().unwrap_or(0.0),
    }
}

fn set_axis_val(vals: &mut AnimValues, ki: usize, ax: usize, val: f32) {
    match vals {
        AnimValues::Vec3(v) => {
            if let Some(a) = v.get_mut(ki) {
                a[ax] = val;
            }
        }
        AnimValues::Quat(q) => {
            if let Some(a) = q.get_mut(ki) {
                a[ax] = val;
            }
        }
        AnimValues::Weights(w) => {
            if let Some(a) = w.get_mut(ki) {
                if let Some(slot) = a.get_mut(ax) {
                    *slot = val;
                }
            }
        }
    }
}

fn move_keyframe_time(ch: &mut AnimChannel, mut ki: usize, new_t: f32) -> Option<usize> {
    if ki >= ch.times.len() {
        return None;
    }
    ch.ensure_tangents();
    ch.times[ki] = new_t.max(0.0);
    while ki > 0 && ch.times[ki] < ch.times[ki - 1] {
        swap_keys(ch, ki, ki - 1);
        ki -= 1;
    }
    while ki + 1 < ch.times.len() && ch.times[ki] > ch.times[ki + 1] {
        swap_keys(ch, ki, ki + 1);
        ki += 1;
    }
    Some(ki)
}

fn swap_keys(ch: &mut AnimChannel, a: usize, b: usize) {
    ch.times.swap(a, b);
    ch.in_tangents.swap(a, b);
    ch.out_tangents.swap(a, b);
    match &mut ch.values {
        AnimValues::Vec3(v) => v.swap(a, b),
        AnimValues::Quat(q) => q.swap(a, b),
        AnimValues::Weights(w) => w.swap(a, b),
    }
}

fn insert_keyframe(scene: &mut Scene, active_clip: &mut usize, node_idx: usize, time_s: f32) {
    let t_pos = scene.nodes[node_idx].translation.to_array();
    if scene.animations.is_empty() {
        scene.animations.push(AnimationClip {
            name: "Clip_Manual".to_string(),
            duration: 2.0,
            fps: 30.0,
            channels: Vec::new(),
        });
        *active_clip = 0;
    }
    let clip = &mut scene.animations[*active_clip];
    clip.duration = clip.duration.max(time_s + 0.1);
    if let Some(ch) = clip.channels.iter_mut().find(|c| c.target_node == node_idx && c.path == AnimPath::Translation) {
        ch.ensure_tangents();
        let pos = ch.times.partition_point(|&kt| kt <= time_s);
        ch.times.insert(pos, time_s);
        ch.in_tangents.insert(pos, [0.0; 3]);
        ch.out_tangents.insert(pos, [0.0; 3]);
        if let AnimValues::Vec3(vs) = &mut ch.values {
            vs.insert(pos, t_pos);
        }
    } else {
        clip.channels.push(AnimChannel {
            target_node: node_idx,
            path: AnimPath::Translation,
            interpolation: AnimInterp::Linear,
            times: vec![0.0, time_s.max(0.05)],
            values: AnimValues::Vec3(vec![t_pos, t_pos]),
            in_tangents: vec![[0.0; 3]; 2],
            out_tangents: vec![[0.0; 3]; 2],
        });
    }
}

fn remove_keyframe(scene: &mut Scene, clip_idx: usize, ch_idx: usize, ki: usize) -> bool {
    let Some(clip) = scene.animations.get_mut(clip_idx) else { return false; };
    let Some(ch) = clip.channels.get_mut(ch_idx) else { return false; };
    if ch.times.len() <= 1 || ki >= ch.times.len() {
        return false;
    }
    ch.times.remove(ki);
    if ki < ch.in_tangents.len() { ch.in_tangents.remove(ki); }
    if ki < ch.out_tangents.len() { ch.out_tangents.remove(ki); }
    match &mut ch.values {
        AnimValues::Vec3(v) => { if ki < v.len() { v.remove(ki); } }
        AnimValues::Quat(q) => { if ki < q.len() { q.remove(ki); } }
        AnimValues::Weights(w) => { if ki < w.len() { w.remove(ki); } }
    }
    true
}
