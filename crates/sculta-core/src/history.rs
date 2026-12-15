use crate::scene::{MaterialData, MeshData, Scene, SceneNode};

#[derive(Clone, Debug)]
pub struct SceneSnapshot {
    pub label: String,
    pub is_ai: bool,
    pub nodes: Vec<SceneNode>,
    pub meshes: Vec<MeshData>,
    pub materials: Vec<MaterialData>,
}

impl SceneSnapshot {
    pub fn capture(scene: &Scene, label: impl Into<String>, is_ai: bool) -> Self {
        Self {
            label: label.into(),
            is_ai,
            nodes: scene.nodes.clone(),
            meshes: scene.meshes.clone(),
            materials: scene.materials.clone(),
        }
    }

    pub fn restore_into(&self, scene: &mut Scene) {
        let same_topology = scene.nodes.len() == self.nodes.len()
            && scene.meshes.len() == self.meshes.len();
        scene.nodes = self.nodes.clone();
        scene.meshes = self.meshes.clone();
        scene.materials = self.materials.clone();
        for m in &mut scene.meshes {
            m.dirty = true;
            m.geometry_version = m.geometry_version.wrapping_add(1);
        }
        scene.update_world_transforms();
        scene.scene_version += 1;
        scene.material_version += 1;
        if !same_topology {
            scene.topology_version += 1;
        }
    }
}

#[derive(Default)]
pub struct HistoryStack {
    undo_stack: Vec<SceneSnapshot>,
    redo_stack: Vec<SceneSnapshot>,
    pending_tx: Option<SceneSnapshot>,
    max_entries: usize,
}

impl HistoryStack {
    pub fn new(max_entries: usize) -> Self {
        Self {
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            pending_tx: None,
            max_entries: max_entries.max(8),
        }
    }

    pub fn clear(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.pending_tx = None;
    }

    pub fn push(&mut self, scene: &Scene, label: impl Into<String>, is_ai: bool) {
        if self.undo_stack.len() >= self.max_entries {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(SceneSnapshot::capture(scene, label, is_ai));
        self.redo_stack.clear();
    }

    pub fn begin_tx(&mut self, scene: &Scene, label: impl Into<String>) {
        self.pending_tx = Some(SceneSnapshot::capture(scene, label, true));
    }

    pub fn commit_tx(&mut self) {
        if let Some(snap) = self.pending_tx.take() {
            if self.undo_stack.len() >= self.max_entries {
                self.undo_stack.remove(0);
            }
            self.undo_stack.push(snap);
            self.redo_stack.clear();
        }
    }

    pub fn rollback_tx(&mut self, scene: &mut Scene) -> Option<String> {
        if let Some(snap) = self.pending_tx.take() {
            let lbl = snap.label.clone();
            snap.restore_into(scene);
            Some(lbl)
        } else {
            self.undo(scene)
        }
    }

    pub fn undo(&mut self, scene: &mut Scene) -> Option<String> {
        let prev = self.undo_stack.pop()?;
        let lbl = prev.label.clone();
        self.redo_stack.push(SceneSnapshot::capture(scene, lbl.clone(), prev.is_ai));
        prev.restore_into(scene);
        Some(lbl)
    }

    pub fn redo(&mut self, scene: &mut Scene) -> Option<String> {
        let next = self.redo_stack.pop()?;
        let lbl = next.label.clone();
        self.undo_stack.push(SceneSnapshot::capture(scene, lbl.clone(), next.is_ai));
        next.restore_into(scene);
        Some(lbl)
    }

    pub fn entries(&self) -> &[SceneSnapshot] {
        &self.undo_stack
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn has_pending_tx(&self) -> bool {
        self.pending_tx.is_some()
    }
}
