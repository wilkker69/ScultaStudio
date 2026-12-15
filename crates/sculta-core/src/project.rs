use crate::scene::{CameraState, ReferenceImage};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StudioAssetEntry {
    pub id: String,
    pub label: String,
    pub category: String,
    pub glb_path: String,
    pub forma_path: Option<String>,
    pub reference_path: Option<String>,
    pub thumbnail_path: Option<String>,
    pub has_animation: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProjectFile {
    pub version: u32,
    pub name: String,
    pub model_path: String,
    pub camera: CameraState,
    pub references: Vec<ReferenceImage>,
    pub forma_code: String,
    pub active_clip: usize,
    pub timeline_time: f32,
    pub workspace: String,
}

pub fn app_data_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("ScultaStudio")
}

pub fn save_project_file(path: impl AsRef<Path>, proj: &ProjectFile) -> Result<()> {
    if let Some(parent) = path.as_ref().parent() {
        fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(proj)?;
    fs::write(path, json)?;
    Ok(())
}

pub fn load_project_file(path: impl AsRef<Path>) -> Result<ProjectFile> {
    let raw = fs::read_to_string(path)?;
    Ok(serde_json::from_str(&raw)?)
}

pub fn autosave_path() -> PathBuf {
    app_data_dir().join("autosave.sculta.json")
}

pub fn recent_projects_path() -> PathBuf {
    app_data_dir().join("recent.json")
}

pub fn load_recent_projects() -> Vec<String> {
    let p = recent_projects_path();
    fs::read_to_string(p)
        .ok()
        .and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok())
        .unwrap_or_default()
}

pub fn push_recent_project(path: &str) {
    let mut recents = load_recent_projects();
    recents.retain(|x| x != path);
    recents.insert(0, path.to_string());
    recents.truncate(12);
    let p = recent_projects_path();
    if let Some(dir) = p.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let _ = fs::write(p, serde_json::to_string_pretty(&recents).unwrap_or_default());
}

/// Locate bundled demos both from a source checkout and beside a portable executable.
pub fn studio_root() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        for dir in exe.ancestors().skip(1).take(4) {
            if dir.join("demos/LuaDeIris/LuaDeIris.glb").is_file() {
                return dir.to_owned();
            }
        }
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

pub fn workspace_root() -> PathBuf {
    if let Some(dir) = std::env::var_os("SCULTA_WORKSPACE").filter(|s| !s.is_empty()) {
        return PathBuf::from(dir);
    }
    let root = studio_root();
    // Retain the existing sibling-project layout for installations that have it.
    if let Some(parent) = root.parent() {
        if parent.join("VacaSaturno/VacaSaturno.glb").is_file() {
            return parent.to_owned();
        }
    }
    root.join("demos")
}

pub fn sample_path(relative: &str) -> PathBuf {
    if relative.starts_with("demos/") {
        studio_root().join(relative)
    } else {
        workspace_root().join(relative)
    }
}

pub fn discover_workspace_assets(root: impl AsRef<Path>) -> Vec<StudioAssetEntry> {
    let root = root.as_ref();
    let mut list = Vec::new();

    // Curated test targets requested by the user (verified on disk)
    let curated = [
        (
            "LuaDeIris",
            "Lua de Íris",
            "VFX",
            studio_root().join("demos/LuaDeIris/LuaDeIris.glb"),
            None,
            Some(studio_root().join("demos/LuaDeIris/Conceito.png")),
            Some(studio_root().join("demos/LuaDeIris/Capa.png")),
            true,
        ),
        (
            "VacaSaturno",
            "Vaca Saturno",
            "Personagens",
            root.join("VacaSaturno\\VacaSaturno.glb"),
            None,
            Some(root.join("VacaSaturno\\references\\Vaca.png")),
            Some(root.join("VacaSaturno\\review\\Frente.png")),
            false,
        ),
        (
            "SubaruAnime",
            "Subaru Anime",
            "Anime",
            root.join("Roblox\\EstilosAnime\\Atelie\\Subaru\\SubaruAnime.glb"),
            None,
            Some(root.join("Roblox\\EstilosAnime\\Atelie\\Subaru\\references\\Expressoes.webp")),
            Some(root.join("Roblox\\EstilosAnime\\Atelie\\Subaru\\review\\AnimeRosto.png")),
            false,
        ),
        (
            "SubaruMovimento",
            "Subaru Movimento (5 clips)",
            "Animação",
            root.join("Roblox\\EstilosAnime\\Atelie\\Subaru\\SubaruMovimento.glb"),
            None,
            Some(root.join("Roblox\\EstilosAnime\\Atelie\\Subaru\\references\\Subaru.jpg")),
            Some(root.join("Roblox\\EstilosAnime\\Atelie\\Subaru\\review\\Frente.png")),
            true,
        ),
        (
            "BrasaMovimento",
            "Estilos Anime · Brasa Movimento",
            "Animação",
            root.join("Roblox\\EstilosAnime\\Atelie\\GLB\\BrasaMovimento.glb"),
            None,
            None,
            Some(root.join("Roblox\\EstilosAnime\\Atelie\\review\\Brasa.png")),
            true,
        ),
        (
            "ChaleCodex",
            "Chalé Low Poly (Codex PBR)",
            "Cenários",
            root.join("codex_cottage_skill\\cottage_textured.glb"),
            Some(root.join("codex_cottage_skill\\cottage.forma")),
            Some(root.join("lowpoly_houses\\cottage.png")),
            Some(root.join("codex_cottage_skill\\review\\pbr_iso.png")),
            false,
        ),
        (
            "ChaleV2",
            "Chalé v2 (Animado)",
            "Cenários",
            root.join("lowpoly_cottage_v2\\cottage_v2_animated.glb"),
            Some(root.join("lowpoly_cottage_v2\\cottage_v2.forma")),
            Some(root.join("lowpoly_houses\\cottage.png")),
            Some(root.join("lowpoly_cottage_v2\\render_v2_after_iso.png")),
            true,
        ),
        (
            "GuinchoManual",
            "Guincho Manual (Morphs + Anim)",
            "Mecânica",
            root.join("GuinchoManual\\guincho_animated.glb"),
            None,
            None,
            None,
            true,
        ),
        (
            "Orbit",
            "Orbit · Revólver PBR",
            "Props",
            root.join("Orbit\\orbit_animated.glb"),
            Some(root.join("Orbit\\orbit.forma")),
            Some(root.join("Orbit\\reference.png")),
            Some(root.join("Orbit\\render_after_iso.png")),
            true,
        ),
        (
            "ArmaSciFi",
            "Arma Sci-Fi",
            "Props",
            root.join("forma_arma\\arma_animated.glb"),
            Some(root.join("forma_arma\\arma.forma")),
            Some(root.join("forma_arma\\reference.png")),
            Some(root.join("forma_arma\\render_after_iso.png")),
            true,
        ),
    ];

    let mut seen_paths = std::collections::HashSet::new();
    for (id, label, cat, glb, forma, ref_p, thumb, anim) in curated {
        if glb.is_file() {
            let glb_s = glb.to_string_lossy().to_string();
            seen_paths.insert(glb_s.to_lowercase());
            list.push(StudioAssetEntry {
                id: id.to_string(),
                label: label.to_string(),
                category: cat.to_string(),
                glb_path: glb_s,
                forma_path: forma.filter(|p| p.is_file()).map(|p| p.to_string_lossy().to_string()),
                reference_path: ref_p.filter(|p| p.is_file()).map(|p| p.to_string_lossy().to_string()),
                thumbnail_path: thumb.filter(|p| p.is_file()).map(|p| p.to_string_lossy().to_string()),
                has_animation: anim,
            });
        }
    }

    // Also include remaining EstilosAnime looks if present
    let estilos_glb_dir = root.join("Roblox\\EstilosAnime\\Atelie\\GLB");
    if estilos_glb_dir.is_dir() {
        if let Ok(rd) = fs::read_dir(&estilos_glb_dir) {
            for ent in rd.flatten() {
                let p = ent.path();
                if p.extension().and_then(|s| s.to_str()).map_or(false, |e| e.eq_ignore_ascii_case("glb")) {
                    let s = p.to_string_lossy().to_string();
                    if seen_paths.insert(s.to_lowercase()) {
                        let stem = p.file_stem().and_then(|x| x.to_str()).unwrap_or("Estilo").to_string();
                        list.push(StudioAssetEntry {
                            id: format!("Estilo_{stem}"),
                            label: format!("Estilos Anime · {stem}"),
                            category: "Anime".to_string(),
                            glb_path: s,
                            forma_path: None,
                            reference_path: None,
                            thumbnail_path: None,
                            has_animation: stem.to_lowercase().contains("movimento"),
                        });
                    }
                }
            }
        }
    }

    // Auto-discover any top-level project folders under root
    if let Ok(rd) = fs::read_dir(root) {
        for ent in rd.flatten() {
            let dir = ent.path();
            if !dir.is_dir() {
                continue;
            }
            let dir_name = dir.file_name().and_then(|s| s.to_str()).unwrap_or("").to_string();
            if matches!(dir_name.as_str(), "viewer_3d" | "ScultaStudio" | ".git" | ".claude" | "target") {
                continue;
            }
            if let Ok(sub) = fs::read_dir(&dir) {
                let mut best_glb: Option<PathBuf> = None;
                let mut forma: Option<PathBuf> = None;
                for f in sub.flatten() {
                    let fp = f.path();
                    if let Some(ext) = fp.extension().and_then(|s| s.to_str()) {
                        if ext.eq_ignore_ascii_case("glb") {
                            let fn_low = fp.file_name().and_then(|s| s.to_str()).unwrap_or("").to_lowercase();
                            if fn_low.contains("animated") || (best_glb.is_none()) || (fn_low.contains("textured") && !best_glb.as_ref().unwrap().to_string_lossy().to_lowercase().contains("animated")) {
                                best_glb = Some(fp);
                            }
                        } else if ext.eq_ignore_ascii_case("forma") && forma.is_none() {
                            forma = Some(fp);
                        }
                    }
                }
                if let Some(g) = best_glb {
                    let gs = g.to_string_lossy().to_string();
                    if seen_paths.insert(gs.to_lowercase()) {
                        list.push(StudioAssetEntry {
                            id: dir_name.clone(),
                            label: dir_name.replace('_', " "),
                            category: "Workspace".to_string(),
                            glb_path: gs,
                            forma_path: forma.map(|p| p.to_string_lossy().to_string()),
                            reference_path: None,
                            thumbnail_path: None,
                            has_animation: g.to_string_lossy().to_lowercase().contains("animated"),
                        });
                    }
                }
            }
        }
    }

    list
}
