use crate::icons::{self, Icon};
use crate::theme::{ACCENT_CYAN, ACCENT_ORANGE, TEXT_DIM, TEXT_PRIMARY, TEXT_SECONDARY};
use crate::widgets;
use egui::{vec2, Color32, Sense, Ui};
use sculta_core::Scene;
use std::collections::HashSet;

#[derive(Clone, Debug)]
pub struct OutlinerRow {
    pub node_idx: usize,
    pub depth: usize,
    pub has_children: bool,
    pub collapsed: bool,
    pub name: String,
    pub tri_count: usize,
    pub visible: bool,
}

#[derive(Default)]
pub struct OutlinerCache {
    rows: Vec<OutlinerRow>,
    collapsed: HashSet<usize>,
    last_topology_version: u64,
    last_transform_version: u64,
    last_filter: String,
    dirty: bool,
}

impl OutlinerCache {
    pub fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    pub fn toggle_collapse(&mut self, node_idx: usize) {
        if !self.collapsed.insert(node_idx) {
            self.collapsed.remove(&node_idx);
        }
        self.dirty = true;
    }

    fn rebuild_if_needed(&mut self, scene: &Scene, filter: &str) {
        let filter_low = filter.to_lowercase();
        if !self.dirty
            && self.last_topology_version == scene.topology_version
            && self.last_transform_version == scene.transform_version
            && self.last_filter == filter_low
        {
            return;
        }
        self.rows.clear();
        self.last_topology_version = scene.topology_version;
        self.last_transform_version = scene.transform_version;
        self.last_filter = filter_low.clone();
        self.dirty = false;

        fn push_subtree(
            out: &mut Vec<OutlinerRow>,
            scene: &Scene,
            collapsed: &HashSet<usize>,
            filter_low: &str,
            idx: usize,
            depth: usize,
        ) {
            let Some(n) = scene.nodes.get(idx) else {
                return;
            };
            let matches = filter_low.is_empty() || n.name.to_lowercase().contains(filter_low);
            let is_col = collapsed.contains(&idx);
            let tri_count: usize = n
                .primitives
                .iter()
                .filter_map(|&pi| scene.meshes.get(pi))
                .map(|m| m.tri_count())
                .sum();

            if matches {
                out.push(OutlinerRow {
                    node_idx: idx,
                    depth,
                    has_children: !n.children.is_empty(),
                    collapsed: is_col,
                    name: n.name.clone(),
                    tri_count,
                    visible: n.visible,
                });
            }
            if !is_col || !filter_low.is_empty() {
                for &ch in &n.children {
                    push_subtree(out, scene, collapsed, filter_low, ch, depth + 1);
                }
            }
        }

        for &r in &scene.root_nodes {
            push_subtree(&mut self.rows, scene, &self.collapsed, &filter_low, r, 0);
        }
    }

    pub fn draw(
        &mut self,
        ui: &mut Ui,
        scene: &mut Scene,
        filter: &mut String,
        selected_nodes: &[usize],
        active_node: Option<usize>,
    ) -> OutlinerAction {
        let mut act = OutlinerAction::default();
        ui.horizontal(|ui| {
            if widgets::search_field(ui, filter, "Filtrar nós...", ui.available_width() - 32.0) {
                self.dirty = true;
            }
            if widgets::icon_button(ui, Icon::Eye, false, "Mostrar Todos").clicked() {
                for n in &mut scene.nodes {
                    n.visible = true;
                }
                self.dirty = true;
                act.visibility_changed = true;
            }
        });
        ui.separator();

        self.rebuild_if_needed(scene, filter);
        ui.colored_label(
            TEXT_DIM,
            egui::RichText::new(format!("{} itens listados", self.rows.len())).size(10.5),
        );

        let total = self.rows.len();
        let row_h = 22.0;
        let rows_snapshot = &self.rows;
        let mut toggle_collapse_id = None;
        let mut toggle_vis_id = None;
        let mut solo_id = None;
        let mut select_req: Option<(usize, bool)> = None;
        let mut frame_req: Option<usize> = None;

        egui::ScrollArea::vertical()
            .id_salt("outliner_virt_scroll")
            .show_rows(ui, row_h, total, |ui, range| {
                for ri in range {
                    let row = &rows_snapshot[ri];
                    let is_active = active_node == Some(row.node_idx);
                    let is_sel = selected_nodes.contains(&row.node_idx);

                    ui.horizontal(|ui| {
                        ui.add_space((row.depth as f32) * 11.0);
                        if row.has_children {
                            let ic = if row.collapsed { Icon::ChevronRight } else { Icon::ChevronDown };
                            if widgets::icon_button(ui, ic, false, "Expandir/Recolher").clicked() {
                                toggle_collapse_id = Some(row.node_idx);
                            }
                        } else {
                            ui.add_space(22.0);
                        }

                        let vis_icon = if row.visible { Icon::Eye } else { Icon::EyeOff };
                        if widgets::icon_button(ui, vis_icon, !row.visible, "Alternar Visibilidade").clicked() {
                            toggle_vis_id = Some(row.node_idx);
                        }
                        if widgets::icon_button(ui, Icon::Solo, false, "Isolar Objeto").clicked() {
                            solo_id = Some(row.node_idx);
                        }

                        let (ir, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                        let type_col = if row.tri_count > 0 { ACCENT_CYAN } else { TEXT_DIM };
                        icons::paint(ui.painter(), ir, Icon::Mesh, type_col);

                        let label = if row.tri_count > 0 {
                            format!("{} ({}t)", row.name, row.tri_count)
                        } else {
                            row.name.clone()
                        };
                        let rich = egui::RichText::new(label).color(if is_active {
                            ACCENT_ORANGE
                        } else if row.visible {
                            TEXT_PRIMARY
                        } else {
                            TEXT_DIM
                        });
                        let resp = ui.selectable_label(is_sel, rich);
                        if resp.clicked() {
                            let multi = ui.input(|i| i.modifiers.ctrl || i.modifiers.shift);
                            select_req = Some((row.node_idx, multi));
                        }
                        if resp.double_clicked() {
                            frame_req = Some(row.node_idx);
                        }
                        resp.context_menu(|ui| {
                            if ui.button("Enquadrar (F)").clicked() {
                                ui.close_menu();
                                frame_req = Some(row.node_idx);
                            }
                            if ui.button("Isolar").clicked() {
                                ui.close_menu();
                                solo_id = Some(row.node_idx);
                            }
                            if ui.button("Mostrar/Ocultar (H)").clicked() {
                                ui.close_menu();
                                toggle_vis_id = Some(row.node_idx);
                            }
                        });
                    });
                }
            });

        if let Some(id) = toggle_collapse_id {
            self.toggle_collapse(id);
        }
        if let Some(id) = toggle_vis_id {
            if let Some(n) = scene.nodes.get_mut(id) {
                n.visible = !n.visible;
                self.dirty = true;
                act.visibility_changed = true;
            }
        }
        if let Some(id) = solo_id {
            for (i, n) in scene.nodes.iter_mut().enumerate() {
                n.visible = i == id || n.primitives.is_empty();
            }
            self.dirty = true;
            act.visibility_changed = true;
        }
        act.select = frame_req.map(|id| (id, false)).or(select_req);
        act.frame_node = frame_req;
        let _ = (TEXT_SECONDARY, Color32::TRANSPARENT);
        act
    }
}

#[derive(Default)]
pub struct OutlinerAction {
    pub select: Option<(usize, bool)>,
    pub visibility_changed: bool,
    pub frame_node: Option<usize>,
}
