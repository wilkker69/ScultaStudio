use egui::Key;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum KeyAction {
    ToolSelect,
    ToolMove,
    ToolRotate,
    ToolScale,
    ToggleEditMode,
    FrameSelected,
    ResetCamera,
    ToggleOrtho,
    ViewFront,
    ViewRight,
    ViewTop,
    PlayPause,
    ToggleWireframe,
    ToggleGrid,
    HideSelected,
    UnhideAll,
    Fullscreen,
    TogglePresentation,
    OpenHome,
}

impl KeyAction {
    pub fn all() -> &'static [Self] {
        &[
            Self::ToolSelect,
            Self::ToolMove,
            Self::ToolRotate,
            Self::ToolScale,
            Self::ToggleEditMode,
            Self::FrameSelected,
            Self::ResetCamera,
            Self::ToggleOrtho,
            Self::ViewFront,
            Self::ViewRight,
            Self::ViewTop,
            Self::PlayPause,
            Self::ToggleWireframe,
            Self::ToggleGrid,
            Self::HideSelected,
            Self::UnhideAll,
            Self::Fullscreen,
            Self::TogglePresentation,
            Self::OpenHome,
        ]
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::ToolSelect => "Ferramenta Selecionar",
            Self::ToolMove => "Ferramenta Mover (Blender G)",
            Self::ToolRotate => "Ferramenta Girar (Blender R)",
            Self::ToolScale => "Ferramenta Escala (Blender S)",
            Self::ToggleEditMode => "Alternar Object / Edit Mode",
            Self::FrameSelected => "Enquadrar Seleção",
            Self::ResetCamera => "Resetar Câmera",
            Self::ToggleOrtho => "Alternar Orto / Perspectiva",
            Self::ViewFront => "Vista Frontal",
            Self::ViewRight => "Vista Direita",
            Self::ViewTop => "Vista Superior",
            Self::PlayPause => "Play / Pausar Animação",
            Self::ToggleWireframe => "Alternar Wireframe",
            Self::ToggleGrid => "Mostrar / Ocultar Grade",
            Self::HideSelected => "Ocultar Seleção",
            Self::UnhideAll => "Mostrar Todos Objetos",
            Self::Fullscreen => "Tela Cheia",
            Self::TogglePresentation => "Modo Apresentação",
            Self::OpenHome => "Tela Inicial / Projetos",
        }
    }

    pub fn default_key(&self) -> &'static str {
        match self {
            Self::ToolSelect => "Q",
            Self::ToolMove => "G",
            Self::ToolRotate => "R",
            Self::ToolScale => "S",
            Self::ToggleEditMode => "Tab",
            Self::FrameSelected => "F",
            Self::ResetCamera => "Home",
            Self::ToggleOrtho => "Num5",
            Self::ViewFront => "Num1",
            Self::ViewRight => "Num3",
            Self::ViewTop => "Num7",
            Self::PlayPause => "Space",
            Self::ToggleWireframe => "Z",
            Self::ToggleGrid => "V",
            Self::HideSelected => "H",
            Self::UnhideAll => "U",
            Self::Fullscreen => "F11",
            Self::TogglePresentation => "F9",
            Self::OpenHome => "F1",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Keymap {
    pub bindings: HashMap<KeyAction, String>,
}

impl Default for Keymap {
    fn default() -> Self {
        let mut bindings = HashMap::new();
        for a in KeyAction::all() {
            bindings.insert(*a, a.default_key().to_string());
        }
        Self { bindings }
    }
}

impl Keymap {
    fn path() -> PathBuf {
        sculta_core::project::app_data_dir().join("keymap.json")
    }

    pub fn load() -> Self {
        if let Ok(raw) = fs::read_to_string(Self::path()) {
            if let Ok(mut km) = serde_json::from_str::<Self>(&raw) {
                for a in KeyAction::all() {
                    km.bindings.entry(*a).or_insert_with(|| a.default_key().to_string());
                }
                return km;
            }
        }
        Self::default()
    }

    pub fn save(&self) {
        let p = Self::path();
        if let Some(d) = p.parent() {
            let _ = fs::create_dir_all(d);
        }
        if let Ok(j) = serde_json::to_string_pretty(self) {
            let _ = fs::write(p, j);
        }
    }

    pub fn key_name(&self, action: KeyAction) -> &str {
        self.bindings.get(&action).map(String::as_str).unwrap_or(action.default_key())
    }

    pub fn set_binding(&mut self, action: KeyAction, key: Key) {
        self.bindings.insert(action, format!("{key:?}"));
        self.save();
    }

    pub fn pressed(&self, i: &egui::InputState, action: KeyAction) -> bool {
        if i.modifiers.ctrl || i.modifiers.alt {
            return false;
        }
        let name = self.key_name(action);
        if let Some(k) = parse_key_name(name) {
            return i.key_pressed(k);
        }
        false
    }
}

pub fn parse_key_name(name: &str) -> Option<Key> {
    match name {
        "Q" => Some(Key::Q),
        "W" => Some(Key::W),
        "E" => Some(Key::E),
        "R" => Some(Key::R),
        "G" => Some(Key::G),
        "S" => Some(Key::S),
        "F" => Some(Key::F),
        "H" => Some(Key::H),
        "U" => Some(Key::U),
        "V" => Some(Key::V),
        "Z" => Some(Key::Z),
        "X" => Some(Key::X),
        "Y" => Some(Key::Y),
        "Tab" => Some(Key::Tab),
        "Space" => Some(Key::Space),
        "Home" => Some(Key::Home),
        "Num1" => Some(Key::Num1),
        "Num3" => Some(Key::Num3),
        "Num5" => Some(Key::Num5),
        "Num7" => Some(Key::Num7),
        "F1" => Some(Key::F1),
        "F9" => Some(Key::F9),
        "F11" => Some(Key::F11),
        other => Key::from_name(other),
    }
}
