//! Unmodified FNF V-Slice mod loader (`mods/<mod_name>/`).
//! Mirrors the V-Slice / LuaSlice workflow: drop an unmodified mod folder into
//! app internal storage `mods/` and it is auto-discovered without porting.

use serde::Deserialize;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Deserialize)]
pub struct PolymodMeta {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub mod_version: String,
}

#[derive(Debug, Clone)]
pub struct ModEntry {
    pub id: String,
    pub title: String,
    pub root: PathBuf,
    pub enabled: bool,
    pub song_ids: Vec<String>,
    pub script_paths: Vec<PathBuf>,
}

pub struct ModManager {
    pub mods_dir: PathBuf,
    pub mods: Vec<ModEntry>,
}

impl ModManager {
    pub fn scan(base_dir: &Path) -> Self {
        let mods_dir = base_dir.join("mods");
        let _ = fs::create_dir_all(&mods_dir);
        let mut mods = Vec::new();

        if let Ok(entries) = fs::read_dir(&mods_dir) {
            for e in entries.flatten() {
                let path = e.path();
                if !path.is_dir() {
                    continue;
                }
                let id = e.file_name().to_string_lossy().to_string();
                let meta_path = path.join("_polymod_meta.json");
                let title = fs::read(&meta_path)
                    .ok()
                    .and_then(|b| serde_json::from_slice::<PolymodMeta>(&b).ok())
                    .map(|m| m.title)
                    .filter(|t| !t.is_empty())
                    .unwrap_or_else(|| id.clone());

                let mut song_ids = Vec::new();
                if let Ok(sd) = fs::read_dir(path.join("data/songs")) {
                    for s in sd.flatten() {
                        if s.path().is_dir() {
                            song_ids.push(s.file_name().to_string_lossy().to_string());
                        }
                    }
                }
                song_ids.sort();

                let mut script_paths = Vec::new();
                collect_hxc_scripts(&path.join("scripts"), &mut script_paths);

                mods.push(ModEntry {
                    id,
                    title,
                    root: path,
                    enabled: true,
                    song_ids,
                    script_paths,
                });
            }
        }
        mods.sort_by(|a, b| a.id.cmp(&b.id));
        Self { mods_dir, mods }
    }

    /// Resolve an asset relative path across enabled mods first (overlay order),
    /// returning `Some(full_path)` if a mod supplies/overrides it.
    pub fn resolve_asset(&self, rel: &str) -> Option<PathBuf> {
        for m in self.mods.iter().filter(|m| m.enabled) {
            let candidate = m.root.join(rel);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
        None
    }

    pub fn active_scripts(&self) -> Vec<(String, String)> {
        let mut out = Vec::new();
        for m in self.mods.iter().filter(|m| m.enabled) {
            for p in &m.script_paths {
                if let Ok(src) = fs::read_to_string(p) {
                    let name = format!("{}/{}", m.id, p.file_name().unwrap_or_default().to_string_lossy());
                    out.push((name, src));
                }
            }
        }
        out
    }

    pub fn extra_songs(&self) -> Vec<String> {
        let mut out = Vec::new();
        for m in self.mods.iter().filter(|m| m.enabled) {
            for s in &m.song_ids {
                if !out.contains(s) {
                    out.push(s.clone());
                }
            }
        }
        out
    }
}

fn collect_hxc_scripts(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            collect_hxc_scripts(&p, out);
        } else if matches!(p.extension().and_then(|x| x.to_str()), Some("hxc") | Some("hx")) {
            out.push(p);
        }
    }
}
