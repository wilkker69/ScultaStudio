use crate::theme::{
    self, ACCENT_BLUE, ACCENT_CYAN, ACCENT_GREEN, ACCENT_ORANGE, ACCENT_RED, BG_INPUT,
    BG_SURFACE, BORDER_SUBTLE, TEXT_DIM, TEXT_PRIMARY, TEXT_SECONDARY,
};
use egui::{vec2, Color32, Pos2, Rect, Sense, Stroke};
use sculta_vfx::{VfxGraph, VfxNode, VfxNodeKind, VfxPortType, VfxStage, VfxSystem};
use std::collections::HashSet;

pub struct VfxGraphUiState {
    fitted: Option<(u64,egui::Vec2)>,
    pub pan: egui::Vec2,
    pub zoom: f32,
    pub selected_nodes: HashSet<u32>,
    pub dragging_node: Option<u32>,
    pub connecting_from: Option<(u32, usize)>, // (node_id, output_port)
    pub clipboard: Vec<VfxNode>,
    pub last_status: String,
    pub add_menu_filter: String,
}

impl Default for VfxGraphUiState {
    fn default() -> Self {
        Self {
            fitted: None,
            pan: vec2(20.0, 20.0),
            zoom: 0.92,
            selected_nodes: HashSet::new(),
            dragging_node: None,
            connecting_from: None,
            clipboard: Vec::new(),
            last_status: String::new(),
            add_menu_filter: String::new(),
        }
    }
}

fn port_color(t: VfxPortType) -> Color32 {
    match t {
        VfxPortType::Flow => ACCENT_ORANGE,
        VfxPortType::Float => ACCENT_GREEN,
        VfxPortType::Vec3 => ACCENT_BLUE,
        VfxPortType::Color => Color32::from_rgb(232, 121, 249),
        VfxPortType::Texture => ACCENT_CYAN,
    }
}

fn stage_accent(st: VfxStage) -> Color32 {
    match st {
        VfxStage::Spawn => ACCENT_ORANGE,
        VfxStage::Initialize => ACCENT_CYAN,
        VfxStage::Update => ACCENT_GREEN,
        VfxStage::Render => Color32::from_rgb(192, 132, 252),
    }
}

fn fit_graph(graph:&VfxGraph,size:egui::Vec2)->Option<(f32,egui::Vec2)> {
    let mut bounds=Rect::NOTHING;
    for n in &graph.nodes {
        let rows=n.kind.inputs().len().max(n.kind.outputs().len()).max(1);
        bounds=bounds.union(Rect::from_min_size(Pos2::from(n.pos),vec2(152.,44.+18.*rows as f32)));
    }
    for g in &graph.groups {
        bounds=bounds.union(Rect::from_min_size(Pos2::from(g.min),egui::Vec2::from(g.size)));
    }
    if !bounds.is_positive(){return None;}
    let zoom=((size.x-16.)/bounds.width()).min((size.y-12.)/bounds.height()).clamp(0.1,1.22);
    Some((zoom,size*0.5-bounds.center().to_vec2()*zoom))
}

pub fn draw_vfx_graph_panel(
    ui: &mut egui::Ui,
    vfx: &mut VfxSystem,
    st: &mut VfxGraphUiState,
) -> bool {
    let mut compiled_changed = false;

    let Some(fx_idx) = vfx.selected_effect else {
        ui.colored_label(TEXT_SECONDARY, "Selecione ou crie um efeito VFX para editar seu grafo de nós.");
        return false;
    };
    let Some(fx) = vfx.effects.get_mut(fx_idx) else {
        return false;
    };

    // Toolbar: stage palette, validation badge, zoom, compile, copy/paste
    let errs = fx.graph.validate();
    ui.horizontal_wrapped(|ui| {
        ui.menu_button("+ Adicionar Nó", |ui| {
            ui.set_min_width(220.0);
            ui.text_edit_singleline(&mut st.add_menu_filter);
            let q = st.add_menu_filter.to_lowercase();
            egui::ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
                for &kind in VfxNodeKind::all() {
                    if !q.is_empty() && !kind.label().to_lowercase().contains(&q) {
                        continue;
                    }
                    let txt = format!("[{}] {}", kind.stage().label(), kind.label());
                    if ui.button(txt).clicked() {
                        let cx = (240.0 - st.pan.x) / st.zoom;
                        let cy = (140.0 - st.pan.y) / st.zoom;
                        let nid = fx.graph.add_node(kind, [cx, cy], 1.0, [0.0, 1.0, 0.0]);
                        st.selected_nodes.clear();
                        st.selected_nodes.insert(nid);
                        compiled_changed = true;
                        ui.close_menu();
                    }
                }
            });
        });

        if ui.small_button("Compilar para Emissor").clicked() {
            if let Some(em) = fx.emitters.first_mut() {
                fx.graph.compile_into_emitter(em);
                compiled_changed = true;
                st.last_status = "Grafo compilado no emissor ao vivo.".to_string();
            }
        }
        if ui.button("Enquadrar").clicked() {
            st.fitted=None;
        }
        ui.separator();
        if errs.is_empty() {
            ui.colored_label(ACCENT_GREEN, format!("✓ Grafo Válido ({} nós · {} links)", fx.graph.nodes.len(), fx.graph.links.len()));
        } else {
            ui.colored_label(ACCENT_RED, format!("⚠ {}", errs[0]));
        }
        if !st.last_status.is_empty() {
            ui.colored_label(ACCENT_CYAN, &st.last_status);
        }
    });

    // Keyboard actions: Delete, Ctrl+C, Ctrl+V
    if !ui.ctx().wants_keyboard_input() {
        ui.input(|i| {
            if i.key_pressed(egui::Key::Delete) && !st.selected_nodes.is_empty() {
                let del = st.selected_nodes.clone();
                fx.graph.nodes.retain(|n| !del.contains(&n.id));
                fx.graph.links.retain(|l| !del.contains(&l.from_node) && !del.contains(&l.to_node));
                st.selected_nodes.clear();
                compiled_changed = true;
            }
            if i.modifiers.ctrl && i.key_pressed(egui::Key::C) {
                st.clipboard = fx.graph.nodes.iter().filter(|n| st.selected_nodes.contains(&n.id)).cloned().collect();
            }
            if i.modifiers.ctrl && i.key_pressed(egui::Key::V) && !st.clipboard.is_empty() {
                st.selected_nodes.clear();
                for n in st.clipboard.clone() {
                    let nid = fx.graph.add_node(n.kind, [n.pos[0] + 30.0, n.pos[1] + 30.0], n.float_param, n.vec_param);
                    st.selected_nodes.insert(nid);
                }
                compiled_changed = true;
            }
        });
    }

    let canvas = ui.available_rect_before_wrap();
    if canvas.height() < 40.0 {
        return compiled_changed;
    }
    let resp = ui.allocate_rect(canvas, Sense::click_and_drag());
    let p = ui.painter_at(canvas);
    p.rect_filled(canvas, 4.0, BG_INPUT);

    if st.fitted.is_none_or(|(id,size)| id!=fx.id || (size-canvas.size()).length()>12.) {
        if let Some((zoom,pan))=fit_graph(&fx.graph,canvas.size()) {
            st.zoom=zoom;
            st.pan=pan;
        }
        st.fitted=Some((fx.id,canvas.size()));
    }
    // Pan & Zoom
    if resp.hovered() {
        let sc = ui.input(|i| i.raw_scroll_delta.y);
        if sc.abs() > 0.01 {
            let old=st.zoom;
            st.zoom = (st.zoom * (1.0 + sc * 0.001)).clamp(0.1, 1.8);
            let cursor=resp.hover_pos().unwrap_or(canvas.center())-canvas.min;
            st.pan=cursor-(cursor-st.pan)*(st.zoom/old);
        }
    }
    if resp.dragged_by(egui::PointerButton::Middle) || resp.dragged_by(egui::PointerButton::Secondary) {
        st.pan += resp.drag_delta();
    }

    // Background Grid
    let step = (28.0 * st.zoom).max(10.0);
    let ox = st.pan.x.rem_euclid(step);
    let oy = st.pan.y.rem_euclid(step);
    let g_col = Color32::from_rgb(24, 27, 34);
    let mut x = canvas.min.x + ox;
    while x < canvas.max.x {
        p.line_segment([Pos2::new(x, canvas.min.y), Pos2::new(x, canvas.max.y)], Stroke::new(1.0_f32, g_col));
        x += step;
    }
    let mut y = canvas.min.y + oy;
    while y < canvas.max.y {
        p.line_segment([Pos2::new(canvas.min.x, y), Pos2::new(canvas.max.x, y)], Stroke::new(1.0_f32, g_col));
        y += step;
    }

    let to_scr = |gx: f32, gy: f32| -> Pos2 {
        Pos2::new(canvas.min.x + st.pan.x + gx * st.zoom, canvas.min.y + st.pan.y + gy * st.zoom)
    };

    // Draw Stage Groups
    for grp in &fx.graph.groups {
        let g_min = to_scr(grp.min[0], grp.min[1]);
        let g_max = to_scr(grp.min[0] + grp.size[0], grp.min[1] + grp.size[1]);
        let r = Rect::from_min_max(g_min, g_max);
        p.rect_filled(r, 6.0, Color32::from_rgba_unmultiplied(grp.color[0], grp.color[1], grp.color[2], grp.color[3]));
        p.rect_stroke(r, 6.0, Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(grp.color[0], grp.color[1], grp.color[2], 95)), egui::StrokeKind::Inside);
        p.text(Pos2::new(r.min.x + 8.0, r.min.y + 8.0), egui::Align2::LEFT_TOP, &grp.title, egui::FontId::proportional(11.5 * st.zoom), TEXT_SECONDARY);
    }

    // Node Rects helper
    let node_w = 152.0 * st.zoom;
    let node_rect = |n: &VfxNode| -> Rect {
        let rows = n.kind.inputs().len().max(n.kind.outputs().len()).max(1) as f32;
        let h = (44.0 + rows * 18.0) * st.zoom;
        Rect::from_min_size(to_scr(n.pos[0], n.pos[1]), vec2(node_w, h))
    };

    let pin_pos_out = |n: &VfxNode, port: usize| -> Pos2 {
        let r = node_rect(n);
        Pos2::new(r.max.x, r.min.y + (34.0 + port as f32 * 18.0) * st.zoom)
    };
    let pin_pos_in = |n: &VfxNode, port: usize| -> Pos2 {
        let r = node_rect(n);
        Pos2::new(r.min.x, r.min.y + (34.0 + port as f32 * 18.0) * st.zoom)
    };

    // Draw Links (Cubic Bezier)
    for link in &fx.graph.links {
        let (Some(src), Some(dst)) = (
            fx.graph.nodes.iter().find(|n| n.id == link.from_node),
            fx.graph.nodes.iter().find(|n| n.id == link.to_node),
        ) else {
            continue;
        };
        let p0 = pin_pos_out(src, link.from_port);
        let p3 = pin_pos_in(dst, link.to_port);
        let dx = ((p3.x - p0.x).abs() * 0.45).max(32.0 * st.zoom);
        let p1 = Pos2::new(p0.x + dx, p0.y);
        let p2 = Pos2::new(p3.x - dx, p3.y);
        let col = src.kind.outputs().get(link.from_port).map_or(ACCENT_ORANGE, |(_, t)| port_color(*t));
        p.add(egui::Shape::CubicBezier(egui::epaint::CubicBezierShape::from_points_stroke(
            [p0, p1, p2, p3],
            false,
            Color32::TRANSPARENT,
            Stroke::new(2.0 * st.zoom.clamp(0.7, 1.5), col),
        )));
    }

    // Active drag wire
    if let Some((from_id, from_port)) = st.connecting_from {
        if let (Some(src), Some(ptr)) = (fx.graph.nodes.iter().find(|n| n.id == from_id), ui.input(|i| i.pointer.hover_pos())) {
            let p0 = pin_pos_out(src, from_port);
            p.line_segment([p0, ptr], Stroke::new(2.0_f32, ACCENT_ORANGE));
        }
    }

    // Draw Nodes & handle interactions
    let mut click_consumed = false;
    let ptr_pos = ui.input(|i| i.pointer.hover_pos());
    let primary_down = ui.input(|i| i.pointer.primary_pressed());
    let primary_released = ui.input(|i| i.pointer.primary_released());
    let shift_held = ui.input(|i| i.modifiers.shift);

    for idx in 0..fx.graph.nodes.len() {
        let n = fx.graph.nodes[idx].clone();
        let r = node_rect(&n);
        let is_sel = st.selected_nodes.contains(&n.id);
        let hdr_col = stage_accent(n.kind.stage());

        p.rect_filled(r.translate(vec2(0.,4.)),6.*st.zoom,Color32::from_black_alpha(105));
        p.rect_filled(r, 5.0 * st.zoom, BG_SURFACE);
        let hdr = Rect::from_min_max(r.min, Pos2::new(r.max.x, r.min.y + 22.0 * st.zoom));
        p.rect_filled(hdr, 4.0 * st.zoom, Color32::from_rgba_unmultiplied(hdr_col.r(), hdr_col.g(), hdr_col.b(), 85));
        p.rect_stroke(r, 5.0 * st.zoom, Stroke::new(if is_sel { 1.6_f32 } else { 1.0 }, if is_sel { ACCENT_ORANGE } else { BORDER_SUBTLE }), egui::StrokeKind::Inside);
        p.text(Pos2::new(r.min.x + 8.0 * st.zoom, hdr.center().y), egui::Align2::LEFT_CENTER, n.kind.label(), egui::FontId::proportional(12.5 * st.zoom), TEXT_PRIMARY);

        // Input sockets
        for (pi, (pname, ptype)) in n.kind.inputs().iter().enumerate() {
            let sp = pin_pos_in(&n, pi);
            p.circle_filled(sp, 4.5 * st.zoom, port_color(*ptype));
            p.text(Pos2::new(sp.x + 8.0 * st.zoom, sp.y), egui::Align2::LEFT_CENTER, *pname, egui::FontId::proportional(10.8 * st.zoom), TEXT_SECONDARY);
            if primary_released {
                if let (Some((fid, fp)), Some(ptr)) = (st.connecting_from, ptr_pos) {
                    if ptr.distance(sp) < 14.0 * st.zoom {
                        match fx.graph.connect(fid, fp, n.id, pi) {
                            Ok(_) => {
                                compiled_changed = true;
                                st.last_status = "Conexão criada".to_string();
                            }
                            Err(e) => st.last_status = e,
                        }
                        st.connecting_from = None;
                        click_consumed = true;
                    }
                }
            }
        }
        // Output sockets
        for (po, (pname, ptype)) in n.kind.outputs().iter().enumerate() {
            let sp = pin_pos_out(&n, po);
            p.circle_filled(sp, 4.5 * st.zoom, port_color(*ptype));
            p.text(Pos2::new(sp.x - 8.0 * st.zoom, sp.y), egui::Align2::RIGHT_CENTER, *pname, egui::FontId::proportional(10.8 * st.zoom), TEXT_SECONDARY);
            if primary_down {
                if let Some(ptr) = ptr_pos {
                    if ptr.distance(sp) < 12.0 * st.zoom {
                        st.connecting_from = Some((n.id, po));
                        click_consumed = true;
                    }
                }
            }
        }

        // Value preview + inline DragValue on selected node
        p.text(
            Pos2::new(r.center().x, r.max.y - 9.0 * st.zoom),
            egui::Align2::CENTER_CENTER,
            format!("v={:.2}", n.float_param),
            egui::FontId::monospace(9.5 * st.zoom),
            TEXT_DIM,
        );

        if primary_down && !click_consumed {
            if let Some(ptr) = ptr_pos {
                if r.contains(ptr) {
                    if !shift_held && !st.selected_nodes.contains(&n.id) {
                        st.selected_nodes.clear();
                    }
                    st.selected_nodes.insert(n.id);
                    st.dragging_node = Some(n.id);
                    click_consumed = true;
                }
            }
        }
    }

    if primary_released {
        st.dragging_node = None;
        st.connecting_from = None;
    }

    if let Some(drag_id) = st.dragging_node {
        if resp.dragged_by(egui::PointerButton::Primary) {
            let delta = resp.drag_delta() / st.zoom.max(0.1);
            let move_ids: Vec<u32> = if st.selected_nodes.contains(&drag_id) {
                st.selected_nodes.iter().copied().collect()
            } else {
                vec![drag_id]
            };
            for node in &mut fx.graph.nodes {
                if move_ids.contains(&node.id) {
                    node.pos[0] += delta.x;
                    node.pos[1] += delta.y;
                }
            }
        }
    }

    // Selected node quick parameter editor strip at bottom
    if let Some(&sel_id) = st.selected_nodes.iter().next() {
        if let Some(node) = fx.graph.nodes.iter_mut().find(|n| n.id == sel_id) {
            ui.horizontal(|ui| {
                ui.colored_label(ACCENT_ORANGE, node.kind.label());
                ui.label("Valor:");
                if ui.add(egui::DragValue::new(&mut node.float_param).speed(0.05)).changed() {
                    compiled_changed = true;
                }
                ui.label("Vec3:");
                let mut ch = false;
                ch |= ui.add(egui::DragValue::new(&mut node.vec_param[0]).speed(0.05).prefix("x ")).changed();
                ch |= ui.add(egui::DragValue::new(&mut node.vec_param[1]).speed(0.05).prefix("y ")).changed();
                ch |= ui.add(egui::DragValue::new(&mut node.vec_param[2]).speed(0.05).prefix("z ")).changed();
                if ch {
                    compiled_changed = true;
                }
            });
        }
    }

    if compiled_changed {
        if let Some(em) = fx.emitters.first_mut() {
            fx.graph.compile_into_emitter(em);
        }
        let _ = theme::BG_PANEL;
    }
    compiled_changed
}
