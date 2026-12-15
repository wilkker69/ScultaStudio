use crate::icons::Icon;
use crate::theme::{
    self, ACCENT_CYAN, ACCENT_ORANGE, ACCENT_RED, BG_DEEP, BG_INPUT, BG_SURFACE,
    BORDER_SUBTLE, TEXT_DIM, TEXT_PRIMARY, TEXT_SECONDARY,
};
use crate::widgets;
use egui::{vec2, Color32, Pos2, Rect, Sense, Stroke};
use sculta_core::Scene;
use sculta_render::RenderDiagnostics;
use sculta_vfx::{
    ColorGradient, EmissionShape, FloatCurve, GradientStop, VfxAttachTarget, VfxBlendMode,
    VfxCategory, VfxEvent, VfxEventKind, VfxPreset, VfxQualityTier, VfxRenderMode, VfxRibbonKind,
    VfxSystem, VfxTextureKind, VfxTrailConfig,
};

pub struct VfxUiState {
    preview: Option<(VfxPreset, VfxSystem)>,
    pub search: String,
    pub category: Option<VfxCategory>,
    pub selected_emitter: usize,
    pub selected_trail: usize,
    pub selected_stop: usize,
    pub dragging_curve_pt: Option<(u8, usize)>, // (curve_id: 0=size, 1=opacity, 2=vel, idx)
    pub custom_presets: Vec<(String, String)>,  // (label, json)
    pub preset_save_name: String,
}

impl Default for VfxUiState {
    fn default() -> Self {
        Self {
            preview: None,
            search: String::new(),
            category: None,
            selected_emitter: 0,
            selected_trail: 0,
            selected_stop: 0,
            dragging_curve_pt: None,
            custom_presets: Vec::new(),
            preset_save_name: "MeuPresetVFX".to_string(),
        }
    }
}

pub enum VfxUiAction {
    None,
    Edit(VfxEdit),
    SaveScultaFxDialog,
    LoadScultaFxDialog,
    ExportPngSeqDialog,
    ExportSpriteSheetDialog,
    ExportFlipbookDialog,
    ExportMp4Dialog,
    ExportGlbDialog,
    ExportJsonDialog,
}

// Defer library mutations until the app has captured the previous state.
pub enum VfxEdit {
    Remove(usize),
    Duplicate(usize),
    Add(VfxPreset),
    Custom(Box<sculta_vfx::VfxEffectInstance>),
}

impl VfxEdit {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Remove(_) => "Remover VFX",
            Self::Duplicate(_) => "Duplicar VFX",
            Self::Add(_) => "Adicionar Preset VFX",
            Self::Custom(_) => "Carregar Preset Custom",
        }
    }

    pub fn apply(self, vfx: &mut VfxSystem, scene: &Scene) {
        match self {
            Self::Remove(i) => {
                vfx.effects.remove(i);
                vfx.selected_effect = (!vfx.effects.is_empty()).then_some(0);
            }
            Self::Duplicate(i) => { let _ = vfx.duplicate_effect(i); }
            Self::Add(preset) => { vfx.add_preset(None, preset, VfxAttachTarget::Global, 42, scene); }
            Self::Custom(mut fx) => {
                fx.id = vfx.next_id;
                vfx.next_id += 1;
                fx.sync_runtimes();
                fx.sample_mesh_surfaces(scene);
                vfx.effects.push(*fx);
                vfx.selected_effect = Some(vfx.effects.len() - 1);
            }
        }
    }
}

pub fn draw_vfx_library_panel(
    ui: &mut egui::Ui,
    vfx: &mut VfxSystem,
    ui_state: &mut VfxUiState,
    diag: &RenderDiagnostics,
) -> VfxUiAction {
    let mut act = VfxUiAction::None;

    ui.horizontal_wrapped(|ui| {
        ui.colored_label(ACCENT_CYAN, format!("{} partículas", diag.vfx_live_particles.max(vfx.live_particles_total)));
        ui.separator();
        ui.colored_label(TEXT_SECONDARY, format!("GPU  {:.2} ms", diag.gpu_vfx_ms));
    });
    ui.horizontal_wrapped(|ui| {
        ui.checkbox(&mut vfx.isolated_preview, "Isolar").on_hover_text("Exibir só os efeitos, sem o modelo");
        if widgets::icon_button(ui, Icon::Folder, false, "Abrir .scultafx").clicked() {
            act = VfxUiAction::LoadScultaFxDialog;
        }
        if widgets::icon_button(ui, Icon::Save, false, "Salvar .scultafx").clicked() {
            act = VfxUiAction::SaveScultaFxDialog;
        }
    });

    widgets::section_header(ui, &format!("Na cena  ·  {}", vfx.effects.len()));
    if vfx.effects.is_empty() {
        ui.colored_label(TEXT_SECONDARY, "Adicione um efeito da biblioteca.");
    } else {
        let mut to_remove = None;
        let mut to_dup = None;
        let max_h = (ui.available_height() * 0.35).clamp(65., 210.);
        egui::ScrollArea::vertical().id_salt("active_vfx_scroll").max_height(max_h).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.;
            for (i, fx) in vfx.effects.iter_mut().enumerate() {
                ui.push_id(fx.id, |ui| {
                    let sel = vfx.selected_effect == Some(i);
                    egui::Frame::NONE.fill(if sel { theme::ACCENT_ORANGE_DIM } else { BG_SURFACE })
                        .inner_margin(egui::Margin::symmetric(5, 3)).corner_radius(4.)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 3.;
                                ui.checkbox(&mut fx.enabled, "").on_hover_text("Ativar efeito");
                                let width = (ui.available_width() - 88.).max(12.);
                                let (area, label) = ui.allocate_exact_size(vec2(width, 22.), Sense::click());
                                ui.painter().with_clip_rect(area.intersect(ui.clip_rect())).text(area.left_center()+vec2(3.,0.),
                                    egui::Align2::LEFT_CENTER, &fx.name, egui::FontId::proportional(13.),
                                    if sel { ACCENT_ORANGE } else { TEXT_PRIMARY });
                                if label.on_hover_text(&fx.name).clicked() {
                                    vfx.selected_effect = Some(i);
                                    ui_state.selected_emitter = 0;
                                }
                                if widgets::icon_button(ui, Icon::Solo, fx.solo, "Solo").clicked() { fx.solo = !fx.solo; }
                                if widgets::icon_button(ui, if fx.muted { Icon::EyeOff } else { Icon::Eye }, fx.muted, "Ocultar ou mostrar").clicked() { fx.muted = !fx.muted; }
                                ui.menu_button("...", |ui| {
                                    if ui.button("Duplicar").clicked() { to_dup = Some(i); ui.close_menu(); }
                                    if ui.button(egui::RichText::new("Remover").color(ACCENT_RED)).clicked() { to_remove = Some(i); ui.close_menu(); }
                                });
                            });
                        });
                });
            }
        });
        if let Some(rm) = to_remove {
            return VfxUiAction::Edit(VfxEdit::Remove(rm));
        }
        if let Some(dp) = to_dup {
            return VfxUiAction::Edit(VfxEdit::Duplicate(dp));
        }
    }

    widgets::section_header(ui, &format!("Biblioteca  ·  {}", VfxPreset::all().len()));
    let field_width = ui.available_width() - 6.;
    widgets::search_field(ui, &mut ui_state.search, "Buscar efeito…", field_width);
    egui::ComboBox::from_id_salt("vfx_category_filter")
        .selected_text(ui_state.category.map_or("Todas as categorias", |category| category.label()))
        .width(ui.available_width()).show_ui(ui, |ui| {
            ui.selectable_value(&mut ui_state.category, None, "Todas as categorias");
            for &cat in VfxCategory::all() {
                ui.selectable_value(&mut ui_state.category, Some(cat), cat.label());
            }
        });
    ui.add_space(2.);
    let q = ui_state.search.trim().to_lowercase();
    egui::ScrollArea::vertical().id_salt("vfx_preset_lib_scroll").show(ui, |ui| {
        let mut found = false;
        for &preset in VfxPreset::all() {
            if let Some(cat) = ui_state.category {
                if preset.category() != cat {
                    continue;
                }
            }
            if !q.is_empty()
                && !preset.title().to_lowercase().contains(&q)
                && !preset.id().to_lowercase().contains(&q)
            {
                continue;
            }
            found = true;
            let ac = preset.accent_color();
            let swatch = Color32::from_rgb(
                (ac[0].clamp(0.0, 1.0) * 255.0) as u8,
                (ac[1].clamp(0.0, 1.0) * 255.0) as u8,
                (ac[2].clamp(0.0, 1.0) * 255.0) as u8,
            );
            let title = preset.title().split_once(". ").map_or(preset.title(), |(_, label)| label);
            let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 53.), Sense::hover());
            if !ui.is_rect_visible(row) { continue; }
            let button = Rect::from_center_size(row.right_center()-vec2(17., 0.), vec2(25., 25.));
            let drag = ui.interact(Rect::from_min_max(row.min, row.max-vec2(35., 0.)),
                ui.id().with(("vfx_drag",preset.id())), Sense::drag());
            if drag.dragged() { egui::DragAndDrop::set_payload(ui.ctx(), preset); }
            let add = ui.interact(button, ui.id().with(("add", preset.id())), Sense::click()).on_hover_text(format!("Adicionar {title}"));
            let p = ui.painter();
            p.rect_filled(row, 5., if ui.rect_contains_pointer(row) { theme::BG_HOVER } else { BG_SURFACE });
            let badge = Rect::from_center_size(row.left_center()+vec2(28.,0.),vec2(44.,44.));
            p.rect_filled(badge, 6., BG_DEEP);
            p.circle_filled(badge.center(), 19., swatch.gamma_multiply(0.14));
            let glyph = match preset.category() {
                VfxCategory::Auras => Icon::Sun, VfxCategory::Combat => Icon::FocusFrame,
                VfxCategory::Elemental => Icon::Material, VfxCategory::Magic => Icon::AiSpark,
                VfxCategory::Cosmic => Icon::Rotate, VfxCategory::Environment => Icon::Curve,
            };
            if drag.hovered() && !drag.dragged() {
                if ui_state.preview.as_ref().is_none_or(|(k,sys)| *k!=preset || sys.time>3.) {
                    ui_state.preview=Some((preset,preview_system(preset)));
                }
                if let Some((_,sys))=&mut ui_state.preview {
                    sys.step(ui.input(|i| i.stable_dt.clamp(0.,0.06)),&Scene::default(),None);
                    draw_preset_preview(p,badge,sys,swatch);
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
                    drag.on_hover_ui(|ui|{
                        ui.strong(title);
                        let (rect,_)=ui.allocate_exact_size(vec2(190.,136.),Sense::hover());
                        ui.painter().rect_filled(rect,6.,BG_DEEP);
                        draw_preset_preview(ui.painter(),rect,sys,swatch);
                        ui.small("Prévia simplificada  ·  Arraste para a cena");
                    });
                }
            } else {
                crate::icons::paint(p, badge.shrink(10.), glyph, swatch);
            }
            let txt_rect = Rect::from_min_max(row.min+vec2(57.,0.),row.max-vec2(34.,0.));
            let txt = p.with_clip_rect(txt_rect.intersect(ui.clip_rect()));
            txt.text(txt_rect.min+vec2(0.,7.), egui::Align2::LEFT_TOP,title,egui::FontId::proportional(14.),TEXT_PRIMARY);
            txt.text(txt_rect.min+vec2(0.,28.),egui::Align2::LEFT_TOP,preset.category().label(),egui::FontId::proportional(11.),TEXT_DIM);
            let hot = add.hovered() || add.has_focus();
            p.rect_filled(button,4., if hot { theme::ACCENT_ORANGE_DIM } else { BG_INPUT });
            crate::icons::paint(p,button.shrink(5.),Icon::Plus,if hot { ACCENT_ORANGE } else { TEXT_SECONDARY });
            if add.clicked() {
                act = VfxUiAction::Edit(VfxEdit::Add(preset));
            }
        }

        if !found { ui.colored_label(TEXT_DIM, "Nenhum efeito encontrado."); }
        // Saved custom presets section
        if !ui_state.custom_presets.is_empty() {
            widgets::section_header(ui, "Presets Personalizados");
            for (lbl, raw_json) in &ui_state.custom_presets {
                if ui.button(format!("+ {lbl}")).clicked() {
                    if let Ok(fx) = serde_json::from_str(raw_json) {
                        act = VfxUiAction::Edit(VfxEdit::Custom(fx));
                    }
                }
            }
        }
    });

    act
}

pub fn draw_vfx_inspector_panel(
    ui: &mut egui::Ui,
    vfx: &mut VfxSystem,
    scene: &Scene,
    ui_state: &mut VfxUiState,
) -> VfxUiAction {
    let mut act = VfxUiAction::None;

    egui::ScrollArea::vertical().id_salt("vfx_inspector_scroll").show(ui, |ui| {
        // Post-FX HDR / Bloom / Color Grading global section
        ui.collapsing(egui::RichText::new("Pós-Processamento HDR & Bloom").strong().color(ACCENT_ORANGE), |ui| {
            ui.checkbox(&mut vfx.post.bloom_enabled, "Bloom HDR Multi-Mip");
            ui.add(egui::Slider::new(&mut vfx.post.bloom_intensity, 0.0..=1.5).text("Intensidade Bloom"));
            ui.add(egui::Slider::new(&mut vfx.post.bloom_threshold, 0.2..=3.0).text("Limiar Bloom"));
            ui.add(egui::Slider::new(&mut vfx.post.bloom_soft_knee, 0.05..=1.0).text("Soft Knee"));
            ui.checkbox(&mut vfx.post.tonemap_enabled, "ACES Filmic Tone Mapping");
            ui.add(egui::Slider::new(&mut vfx.post.exposure, 0.3..=2.5).text("Exposição"));
            ui.add(egui::Slider::new(&mut vfx.post.contrast, 0.7..=1.5).text("Contraste"));
            ui.add(egui::Slider::new(&mut vfx.post.saturation, 0.0..=1.8).text("Saturação"));
            ui.add(egui::Slider::new(&mut vfx.post.temperature, -1.0..=1.0).text("Temperatura"));
            ui.add(egui::Slider::new(&mut vfx.post.vignette_intensity, 0.0..=0.7).text("Vignette"));
            ui.add(egui::Slider::new(&mut vfx.post.chromatic_aberration, 0.0..=0.015).text("Aberração Cromática"));
            ui.add(egui::Slider::new(&mut vfx.post.motion_blur_strength, 0.0..=2.0).text("Motion Blur"));
            ui.checkbox(&mut vfx.post.distortion_enabled, "Distorção de Calor / Refração");
        });

        ui.collapsing(egui::RichText::new("Exportação & Presets").strong().color(TEXT_PRIMARY), |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui.button("PNG Seq (Alpha)...").clicked() { act = VfxUiAction::ExportPngSeqDialog; }
                if ui.button("Sprite Sheet...").clicked() { act = VfxUiAction::ExportSpriteSheetDialog; }
                if ui.button("Flipbook...").clicked() { act = VfxUiAction::ExportFlipbookDialog; }
                if ui.button("MP4 (ffmpeg)...").clicked() { act = VfxUiAction::ExportMp4Dialog; }
                if ui.button("GLB Baked...").clicked() { act = VfxUiAction::ExportGlbDialog; }
                if ui.button("Dados JSON...").clicked() { act = VfxUiAction::ExportJsonDialog; }
            });
            ui.horizontal(|ui| {
                ui.text_edit_singleline(&mut ui_state.preset_save_name);
                if ui.button("Salvar Preset").clicked() {
                    if let Some(fx) = vfx.selected_effect.and_then(|i| vfx.effects.get(i)) {
                        if let Ok(raw) = serde_json::to_string(fx) {
                            ui_state.custom_presets.push((ui_state.preset_save_name.clone(), raw));
                        }
                    }
                }
            });
        });

        ui.separator();

        let Some(fx_idx) = vfx.selected_effect else {
            ui.colored_label(TEXT_SECONDARY, "Selecione ou aplique um efeito na aba Biblioteca VFX.");
            return;
        };
        let Some(fx) = vfx.effects.get_mut(fx_idx) else { return; };

        widgets::section_header(ui, "Efeito selecionado");
        ui.horizontal(|ui| {
            ui.label("Nome:");
            ui.add(egui::TextEdit::singleline(&mut fx.name).desired_width(ui.available_width() - 5.));
        });
        widgets::parameter(ui, "Intensidade", &mut fx.intensity, 0.1..=5.);
        widgets::parameter(ui, "Escala global", &mut fx.global_scale, 0.2..=3.);
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut fx.loop_playback, "Loop");
            ui.checkbox(&mut fx.use_gpu_compute, "GPU Compute");
            let mut s_i = fx.seed as i64;
            ui.label("Seed:");
            if ui.add(egui::DragValue::new(&mut s_i).range(1..=999_999)).changed() {
                fx.seed = s_i.max(1) as u64;
                fx.sim.reset(fx.seed, &fx.emitters);
            }
        });

        // Attachment Target Selector
        widgets::section_header(ui, "Vinculação");
        let cur_lbl = fx.attach_target.label();
        egui::ComboBox::from_id_salt("vfx_attach_cb")
            .selected_text(cur_lbl)
            .width(210.0)
            .show_ui(ui, |ui| {
                for tgt in [
                    VfxAttachTarget::Global,
                    VfxAttachTarget::HandRight,
                    VfxAttachTarget::HandLeft,
                    VfxAttachTarget::Head,
                    VfxAttachTarget::Feet,
                ] {
                    if ui.selectable_label(fx.attach_target == tgt, tgt.label()).clicked() {
                        fx.attach_target = tgt.clone();
                        for e in &mut fx.emitters { e.attach_target = tgt.clone(); }
                        for t in &mut fx.trails { t.attach_target = tgt.clone(); }
                    }
                }
                for n in scene.nodes.iter().take(24) {
                    let nt = VfxAttachTarget::Node(n.name.clone());
                    if ui.selectable_label(fx.attach_target == nt, format!("Obj/Bone: {}", n.name)).clicked() {
                        fx.attach_target = nt.clone();
                        for e in &mut fx.emitters { e.attach_target = nt.clone(); }
                        for t in &mut fx.trails { t.attach_target = nt.clone(); }
                    }
                }
            });

        // Emitter Tabs & Solo/Mute
        if !fx.emitters.is_empty() {
            widgets::section_header(ui, "Emissor de Partículas");
            ui_state.selected_emitter = ui_state.selected_emitter.min(fx.emitters.len() - 1);
            ui.horizontal_wrapped(|ui| {
                for ei in 0..fx.emitters.len() {
                    if ui.selectable_label(ui_state.selected_emitter == ei, &fx.emitters[ei].name).clicked() {
                        ui_state.selected_emitter = ei;
                    }
                }
            });

            let em = &mut fx.emitters[ui_state.selected_emitter];
            ui.horizontal(|ui| {
                ui.checkbox(&mut em.enabled, "Ativo");
                ui.checkbox(&mut em.solo, "Solo");
                ui.checkbox(&mut em.muted, "Mute");
            });

            // Shape Combo
            egui::ComboBox::from_id_salt("vfx_shape_cb")
                .selected_text(em.shape.label())
                .width(160.0)
                .show_ui(ui, |ui| {
                    for sh in [
                        EmissionShape::Point,
                        EmissionShape::Sphere { radius: 0.75, shell_only: false },
                        EmissionShape::Hemisphere { radius: 0.75 },
                        EmissionShape::Cone { angle_deg: 25.0, radius: 0.4 },
                        EmissionShape::Box { extents: [1.0, 0.5, 1.0] },
                        EmissionShape::Circle { radius: 0.8 },
                        EmissionShape::Ring { inner_radius: 0.7, outer_radius: 1.2 },
                        EmissionShape::Cylinder { radius: 0.75, height: 1.5 },
                        EmissionShape::MeshSurface { node_name: String::new() },
                    ] {
                        if ui.selectable_label(em.shape.shape_id() == sh.shape_id(), sh.label()).clicked() {
                            em.shape = sh;
                        }
                    }
                });

            widgets::parameter(ui, "Emissão / s", &mut em.spawn_rate, 0.0..=1000.0);
            widgets::parameter(ui, "Limite", &mut em.max_particles, 16..=8000);
            ui.horizontal(|ui| {
                ui.label("Vida (s):");
                ui.add(egui::DragValue::new(&mut em.lifetime[0]).speed(0.02).range(0.05..=8.0));
                ui.add(egui::DragValue::new(&mut em.lifetime[1]).speed(0.02).range(0.1..=10.0));
            });
            ui.horizontal(|ui| {
                ui.label("Vel.:");
                ui.add(egui::DragValue::new(&mut em.speed[0]).speed(0.05).range(0.0..=15.0));
                ui.add(egui::DragValue::new(&mut em.speed[1]).speed(0.05).range(0.0..=20.0));
            });
            widgets::parameter(ui, "Resistência", &mut em.drag, 0.0..=6.0);
            widgets::parameter(ui, "Turbulência", &mut em.turbulence_strength, 0.0..=6.0);
            widgets::parameter(ui, "Ruído", &mut em.curl_noise_strength, 0.0..=6.0);
            widgets::parameter(ui, "Vórtice", &mut em.vortex_strength, -8.0..=8.0);
            widgets::parameter(ui, "Atração", &mut em.attractor_strength, -10.0..=10.0);
            ui.checkbox(&mut em.collision_enabled, "Colisão no Chão");

            // Interactive Color Gradient Editor
            widgets::section_header(ui, "Gradiente (Cor ao Longo da Vida)");
            draw_gradient_editor(ui, &mut em.color_over_life, &mut ui_state.selected_stop);

            // Interactive Bézier Curve Editor
            widgets::section_header(ui, "Curvas Bézier (Tamanho / Opacidade)");
            ui.label("Tamanho:");
            draw_curve_editor(ui, "size_curve", 0, &mut em.size_over_life, &mut ui_state.dragging_curve_pt);
            ui.label("Opacidade:");
            draw_curve_editor(ui, "op_curve", 1, &mut em.opacity_over_life, &mut ui_state.dragging_curve_pt);

            // Material & Shader
            widgets::section_header(ui, "Material & Shader VFX");
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("vfx_blend_cb")
                    .selected_text(em.material.blend.label())
                    .width(120.0)
                    .show_ui(ui, |ui| {
                        for &b in VfxBlendMode::all() {
                            ui.selectable_value(&mut em.material.blend, b, b.label());
                        }
                    });
                egui::ComboBox::from_id_salt("vfx_rmode_cb")
                    .selected_text(em.material.render_mode.label())
                    .width(125.0)
                    .show_ui(ui, |ui| {
                        for &rm in VfxRenderMode::all() {
                            ui.selectable_value(&mut em.material.render_mode, rm, rm.label());
                        }
                    });
            });
            egui::ComboBox::from_id_salt("vfx_tex_cb")
                .selected_text(format!("{:?}", em.material.texture))
                .width(160.0)
                .show_ui(ui, |ui| {
                    for &tk in VfxTextureKind::all() {
                        ui.selectable_value(&mut em.material.texture, tk, format!("{tk:?}"));
                    }
                });
            ui.add(egui::Slider::new(&mut em.material.emissive_hdr, 0.2..=8.0).text("Emissive HDR"));
            ui.add(egui::Slider::new(&mut em.material.dissolve_amount, 0.0..=1.0).text("Dissolve"));
            ui.add(egui::Slider::new(&mut em.material.fresnel_power, 0.5..=5.0).text("Fresnel"));
            ui.add(egui::Slider::new(&mut em.material.distortion_strength, 0.0..=0.1).text("Distortion"));
            ui.add(egui::Slider::new(&mut em.material.soft_particle_fade, 0.02..=2.0).text("Soft Fade"));
        }

        // Trails / Ribbons / Lightning
        widgets::section_header(ui, "Trails, Beams & Raios");
        ui.horizontal(|ui| {
            if ui.small_button("+ Raio").clicked() {
                fx.trails.push(VfxTrailConfig {
                    name: "Raio".to_string(),
                    kind: VfxRibbonKind::ElectricBeam,
                    texture: VfxTextureKind::LightningBolt,
                    ..Default::default()
                });
                fx.sync_runtimes();
            }
            if ui.small_button("+ Ribbon").clicked() {
                fx.trails.push(VfxTrailConfig {
                    name: "Espiral".to_string(),
                    kind: VfxRibbonKind::EnergySpiral,
                    ..Default::default()
                });
                fx.sync_runtimes();
            }
            if ui.small_button("+ Shockwave").clicked() {
                fx.trails.push(VfxTrailConfig {
                    name: "Onda".to_string(),
                    kind: VfxRibbonKind::ShockwaveRing,
                    ..Default::default()
                });
                fx.sync_runtimes();
            }
        });
        if !fx.trails.is_empty() {
            ui_state.selected_trail = ui_state.selected_trail.min(fx.trails.len() - 1);
            ui.horizontal_wrapped(|ui| {
                for ti in 0..fx.trails.len() {
                    if ui.selectable_label(ui_state.selected_trail == ti, &fx.trails[ti].name).clicked() {
                        ui_state.selected_trail = ti;
                    }
                }
            });
            let tr = &mut fx.trails[ui_state.selected_trail];
            ui.checkbox(&mut tr.enabled, "Camada Ativa");
            ui.add(egui::Slider::new(&mut tr.width, 0.02..=0.8).text("Largura"));
            ui.add(egui::Slider::new(&mut tr.radius, 0.1..=4.5).text("Raio"));
            ui.add(egui::Slider::new(&mut tr.length, 0.1..=4.5).text("Comprimento"));
            ui.add(egui::Slider::new(&mut tr.noise_amp, 0.0..=0.8).text("Ruído"));
            ui.add(egui::Slider::new(&mut tr.branches, 0..=6).text("Ramificações"));
            ui.add(egui::Slider::new(&mut tr.emissive_hdr, 0.2..=8.0).text("HDR Brilho"));
        }
    });

    act
}

fn local_time(time: f32, duration: f32, looping: bool) -> f32 {
    if duration <= 0.05 { return 0.; }
    if looping { time.rem_euclid(duration) } else { time.clamp(0., duration) }
}

#[test]
fn ruler_follows_effect_cycle() {
    assert_eq!(local_time(13.5, 6., true), 1.5);
    assert_eq!(local_time(13.5, 6., false), 6.);
    assert_eq!(local_time(42., 0., true), 0.);
}

pub fn draw_vfx_timeline_panel(ui: &mut egui::Ui, vfx: &mut VfxSystem, scene: &Scene) {
    let selected = vfx.selected_effect.and_then(|i| vfx.effects.get(i));
    let duration = selected.map_or(8., |fx| fx.timeline.duration.max(0.1));
    let looping = selected.map_or(vfx.looping, |fx| fx.timeline.looping);
    let time = local_time(vfx.time, duration, looping);
    ui.horizontal_wrapped(|ui| {
        if widgets::icon_button(ui, if vfx.playing { Icon::Pause } else { Icon::Play }, vfx.playing, "Reproduzir / Pausar VFX").clicked() {
            vfx.playing = !vfx.playing;
        }
        if widgets::icon_button(ui, Icon::Stop, false, "Parar e Resetar Seed").clicked() {
            vfx.playing = false;
            vfx.reset_all();
        }
        if ui.small_button("+1 Frame").clicked() {
            vfx.playing = false;
            vfx.seek(local_time(time + 1. / 30., duration, looping), scene);
        }
        if widgets::icon_button(ui, Icon::Loop, vfx.looping, "Loop VFX").clicked() {
            vfx.looping = !vfx.looping;
        }
        ui.add(egui::DragValue::new(&mut vfx.speed).speed(0.05).range(0.1..=4.0).suffix("x"));

        ui.separator();
        ui.colored_label(ACCENT_CYAN, egui::RichText::new(format!("{time:05.2} / {duration:05.2} s")).monospace());
        ui.separator();
        ui.label("Qualidade");
        egui::ComboBox::from_id_salt("vfx_qual_cb")
            .selected_text(vfx.quality.label())
            .width(135.0)
            .show_ui(ui, |ui| {
                for &q in VfxQualityTier::all() {
                    ui.selectable_value(&mut vfx.quality, q, q.label());
                }
            });
    });

    // Match the ruler to the selected effect. Each lane shows real emission keys.
    let width = ui.available_width().max(1.);
    let label_w = (width * 0.28).min(176.);
    let lane_h = 23.;
    let h = (ui.available_height()-38.).clamp(64., 190.).min(27. + lane_h * vfx.effects.len().max(1) as f32);
    let mut seek = None;
    let mut select = None;
    egui::ScrollArea::vertical().id_salt("vfx_tracks").max_height(h).show(ui, |ui| {
        let size = vec2(ui.available_width(), 26. + lane_h*vfx.effects.len() as f32);
        let (rect, input) = ui.allocate_exact_size(size, Sense::click_and_drag());
        let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        let x0 = rect.left()+label_w;
        let span = (rect.right()-x0-18.).max(1.);
        let to_x = |t: f32| x0 + (t/duration).clamp(0.,1.)*span;
        p.rect_filled(rect, 4., BG_DEEP);
        let font = egui::FontId::proportional(11.5);
        p.text(rect.min+vec2(8.,12.), egui::Align2::LEFT_CENTER, "Efeitos", font.clone(), TEXT_DIM);
        let divisions = (span / 72.).floor().clamp(2., 10.) as usize;
        for k in 0..=divisions*5 {
            let t = duration * k as f32/(divisions*5) as f32;
            let x = to_x(t);
            let major = k%5==0;
            p.vline(x, rect.top()+if major { 16. } else { 20. }..=rect.bottom(),
                Stroke::new(1.0_f32, if major { theme::BORDER_STRONG } else { BG_SURFACE }));
            if major {
                p.text(Pos2::new(x,rect.top()+9.),egui::Align2::CENTER_CENTER,
                    format!("{t:.2}"),egui::FontId::monospace(10.5),TEXT_DIM);
            }
        }
        for (i, fx) in vfx.effects.iter().enumerate() {
            let y = rect.top()+26.+(i as f32+0.5)*lane_h;
            let active = vfx.selected_effect == Some(i);
            let col = if !fx.enabled || fx.muted { TEXT_DIM } else if active { ACCENT_ORANGE } else { ACCENT_CYAN };
            let head = Rect::from_min_max(Pos2::new(rect.left(), y-10.),Pos2::new(x0-5., y+10.));
            p.rect_filled(head, 3., if active { theme::ACCENT_ORANGE_DIM } else { BG_SURFACE });
            p.with_clip_rect(head.intersect(p.clip_rect())).text(head.left_center()+vec2(7.,0.),egui::Align2::LEFT_CENTER,
                &fx.name,font.clone(),if active { ACCENT_ORANGE } else { TEXT_SECONDARY });
            let end = to_x(fx.timeline.duration);
            p.rect_filled(Rect::from_min_max(Pos2::new(x0,y-9.),Pos2::new(end,y+9.)),3., col.gamma_multiply(0.15));
            for key in &fx.timeline.intensity_keys {
                if key.time>duration {continue;}
                let pt=Pos2::new(to_x(key.time),y);
                p.add(egui::Shape::convex_polygon(vec![pt-vec2(0.,3.5),pt+vec2(3.5,0.),pt+vec2(0.,3.5),pt-vec2(3.5,0.)], col,Stroke::NONE));
            }
            for ev in &fx.timeline.events {
                if ev.time<=duration { p.vline(to_x(ev.time),y-8. ..=y+8., Stroke::new(2.0_f32,TEXT_PRIMARY)); }
            }
        }
        let x=to_x(time);
        p.vline(x,rect.top()+17. ..=rect.bottom(), Stroke::new(1.6f32,ACCENT_ORANGE));
        p.rect_filled(Rect::from_min_size(Pos2::new(x-4.,rect.top()+16.),vec2(8.,6.)),2.,ACCENT_ORANGE);
        if input.clicked() || input.dragged() {
            if let Some(pos)=input.interact_pointer_pos() {
                if pos.x>=x0 {
                    seek=Some(((pos.x-x0)/span).clamp(0.,1.)*duration);
                } else if input.clicked() && pos.y>=rect.top()+26. {
                    let i = ((pos.y-rect.top()-26.)/lane_h) as usize;
                    if i<vfx.effects.len() {select=Some(i);}
                }
            }
        }
        input.on_hover_text("Clique ou arraste para navegar. Os losangos indicam chaves de intensidade.");
    });
    if let Some(i)=select { vfx.selected_effect=Some(i); }
    if let Some(t)=seek { vfx.playing=false; vfx.seek(t,scene); }

    if let Some(fx_idx) = vfx.selected_effect {
        if let Some(fx) = vfx.effects.get_mut(fx_idx) {
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut fx.timeline.sync_with_scene_anim, "Sincronizar animação");
                if ui.small_button("+ Passo").clicked() {
                    fx.timeline.events.push(VfxEvent {
                        time: vfx.time % fx.timeline.duration.max(1.0),
                        kind: VfxEventKind::FootstepDust,
                        label: "Passo".to_string(),
                        emitter_index: Some(0),
                        burst_count: 45,
                        trigger_shockwave: false,
                        duration: 0.4,
                        target_override: Some(VfxAttachTarget::Feet),
                    });
                }
                if ui.small_button("+ Choque").clicked() {
                    fx.timeline.events.push(VfxEvent {
                        time: vfx.time % fx.timeline.duration.max(1.0),
                        kind: VfxEventKind::ShockwaveTrigger,
                        label: "Onda".to_string(),
                        emitter_index: Some(0),
                        burst_count: 90,
                        trigger_shockwave: true,
                        duration: 1.0,
                        target_override: None,
                    });
                }
            });
            ui.horizontal_wrapped(|ui| {
                for ev in &fx.timeline.events {
                    ui.colored_label(ACCENT_ORANGE, format!("◆ {:.2}s {}", ev.time, ev.label));
                }
            });
        }
    }
}

fn draw_gradient_editor(ui: &mut egui::Ui, grad: &mut ColorGradient, selected_stop: &mut usize) {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width().max(140.0), 22.0), Sense::click());
    let p = ui.painter();
    p.rect_filled(rect, 3.0, BG_INPUT);
    let steps = (rect.width() / 3.).clamp(36., 150.) as usize;
    for i in 0..steps {
        let t0 = i as f32 / steps as f32;
        let t1 = (i + 1) as f32 / steps as f32;
        let c = grad.sample((t0 + t1) * 0.5);
        let col = Color32::from_rgba_unmultiplied(
            (c[0].clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0) as u8,
            (c[1].clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0) as u8,
            (c[2].clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0) as u8,
            (c[3].clamp(0.0, 1.0) * 255.0) as u8,
        );
        let sub = Rect::from_min_max(
            Pos2::new(rect.min.x + t0 * rect.width(), rect.min.y + 1.0),
            Pos2::new(rect.min.x + t1 * rect.width(), rect.max.y - 1.0),
        );
        p.rect_filled(sub, 0.0, col);
    }
    p.rect_stroke(rect, 3.0, Stroke::new(1.0_f32, BORDER_SUBTLE), egui::StrokeKind::Inside);

    if resp.clicked() {
        if let Some(ptr) = resp.interact_pointer_pos() {
            let t = ((ptr.x - rect.min.x) / rect.width()).clamp(0.0, 1.0);
            if let Some((idx, _)) = grad.stops.iter().enumerate().min_by(|(_, a), (_, b)| {
                (a.t - t).abs().total_cmp(&(b.t - t).abs())
            }) {
                if (grad.stops[idx].t - t).abs() < 0.06 {
                    *selected_stop = idx;
                } else {
                    grad.stops.push(GradientStop { t, color: grad.sample(t) });
                    grad.sort();
                }
            }
        }
    }

    for (idx, st) in grad.stops.iter().enumerate() {
        let x = rect.min.x + st.t * rect.width();
        let col = if idx == *selected_stop { ACCENT_ORANGE } else { Color32::WHITE };
        p.circle_filled(Pos2::new(x, rect.center().y), 4.5, col);
    }

    if !grad.stops.is_empty() {
        let idx = (*selected_stop).min(grad.stops.len() - 1);
        *selected_stop = idx;
        ui.horizontal(|ui| {
            ui.label(format!("Stop #{idx}:"));
            if ui.add(egui::Slider::new(&mut grad.stops[idx].t, 0.0..=1.0)).changed() {
                grad.sort();
            }
            let mut srgb = [
                grad.stops[idx].color[0].clamp(0.0, 1.0).powf(1.0 / 2.2),
                grad.stops[idx].color[1].clamp(0.0, 1.0).powf(1.0 / 2.2),
                grad.stops[idx].color[2].clamp(0.0, 1.0).powf(1.0 / 2.2),
                grad.stops[idx].color[3].clamp(0.0, 1.0),
            ];
            if ui.color_edit_button_rgba_unmultiplied(&mut srgb).changed() {
                grad.stops[idx].color = [srgb[0].powf(2.2), srgb[1].powf(2.2), srgb[2].powf(2.2), srgb[3]];
            }
            if grad.stops.len() > 2 && ui.small_button("-").clicked() {
                grad.stops.remove(idx);
            }
        });
    }
}

fn draw_curve_editor(
    ui: &mut egui::Ui,
    id_salt: &str,
    curve_id: u8,
    curve: &mut FloatCurve,
    dragging: &mut Option<(u8, usize)>,
) {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width().max(140.0), 54.0), Sense::click_and_drag());
    let p = ui.painter();
    p.rect_filled(rect, 3.0, BG_INPUT);
    p.rect_stroke(rect, 3.0, Stroke::new(1.0_f32, BORDER_SUBTLE), egui::StrokeKind::Inside);

    let max_val = curve.keys.iter().map(|k| k.value).fold(1.2_f32, f32::max).max(1.0);
    let to_screen = |t: f32, v: f32| -> Pos2 {
        Pos2::new(
            rect.min.x + t.clamp(0.0, 1.0) * rect.width(),
            rect.max.y - (v / max_val).clamp(0.0, 1.0) * rect.height(),
        )
    };

    if resp.drag_started() || resp.clicked() {
        if let Some(ptr) = resp.interact_pointer_pos() {
            let best = curve
                .keys
                .iter()
                .enumerate()
                .map(|(i, k)| (i, to_screen(k.t, k.value).distance(ptr)))
                .min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((i, d)) = best {
                if d < 10.0 {
                    *dragging = Some((curve_id, i));
                } else if resp.clicked() {
                    let t = ((ptr.x - rect.min.x) / rect.width()).clamp(0.0, 1.0);
                    let v = ((rect.max.y - ptr.y) / rect.height()).clamp(0.0, 1.0) * max_val;
                    curve.keys.push(sculta_vfx::CurveKey { t, value: v, in_tangent: 0.0, out_tangent: 0.0 });
                    curve.sort();
                    curve.auto_tangents();
                }
            }
        }
    }
    if resp.dragged() {
        if let Some((cid, ki)) = *dragging {
            if cid == curve_id {
                if let (Some(ptr), Some(k)) = (resp.interact_pointer_pos(), curve.keys.get_mut(ki)) {
                    k.t = ((ptr.x - rect.min.x) / rect.width()).clamp(0.0, 1.0);
                    k.value = ((rect.max.y - ptr.y) / rect.height()).clamp(0.0, 1.0) * max_val;
                    curve.sort();
                    curve.auto_tangents();
                }
            }
        }
    }
    if resp.drag_stopped() && dragging.map_or(false, |(c, _)| c == curve_id) {
        *dragging = None;
    }

    let mut pts = Vec::with_capacity(33);
    for i in 0..=32 {
        let t = i as f32 / 32.0;
        pts.push(to_screen(t, curve.sample(t)));
    }
    p.add(egui::Shape::line(pts, Stroke::new(1.5_f32, ACCENT_ORANGE)));
    for k in &curve.keys {
        p.circle_filled(to_screen(k.t, k.value), 3.6, Color32::WHITE);
    }
    let _ = id_salt;
}


fn preview_system(preset: VfxPreset) -> VfxSystem {
    let scene=Scene::default();
    let mut sys=VfxSystem::default();
    sys.add_preset(None,preset,VfxAttachTarget::Global,42,&scene);
    for _ in 0..9 {sys.step(1./30.,&scene,None);}
    sys
}

fn draw_preset_preview(p:&egui::Painter, rect:Rect,sys:&VfxSystem,accent:Color32){
    let p=p.with_clip_rect(rect.intersect(p.clip_rect()));
    let scale=rect.height()/3.8;
    let project=|v:[f32;3]| rect.center()+vec2(v[0]+0.26*v[2],0.62-v[1]+0.35*v[2])*scale;
    let mut any=false;
    for fx in &sys.effects {
        for a in fx.sim.emitters.iter().flat_map(|e| &e.particles).filter(|a|a.alive).take(160){
            let c=project(a.pos);
            if !rect.contains(c){continue}
            any=true;
            let r=(a.size*scale*0.45).clamp(0.85,scale*0.32);
            let col=Color32::from_rgba_unmultiplied((a.color[0]*255.) as u8,(a.color[1]*255.) as u8,
                (a.color[2]*255.) as u8,(a.color[3]*220.) as u8);
            p.circle_filled(c,r*2.,col.gamma_multiply(0.18));
            p.circle_filled(c,r,col);
        }
        for trail in &fx.trails {
            let mut v=Vec::new();
            sculta_vfx::build_ribbon_mesh(trail,&mut Default::default(),glam::Vec3::ZERO,None,
                glam::Vec3::new(0.,1.,5.),sys.time,42,&mut v,&mut Vec::new());
            for pair in v.chunks_exact(2).take(250){
                p.line_segment([project(pair[0].pos),project(pair[1].pos)],Stroke::new(1.6_f32,accent));
                any=true;
            }
        }
    }
    if !any {crate::icons::paint(&p,rect.shrink(rect.height()*0.26),Icon::AiSpark,accent);}
}

#[test]
fn preview_is_isolated_and_bounded(){
    for &preset in VfxPreset::all(){
        let sys=preview_system(preset);
        assert_eq!(sys.effects.len(),1);
        assert!(sys.time>0. && sys.time<0.4);
    }
}
