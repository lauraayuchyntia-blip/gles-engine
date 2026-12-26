//! Lightweight GMod mod format loader with priority overlay.
//! Supports:
//! - Native GMod folders containing `mod.gmod.json`
//! - Compatibility with FunkinCrew/Funkin V-Slice folders containing `_polymod_meta.json`
//!
//! Layout of a GMod package:
//! ```text
//! mods/<mod_name>/
//!   mod.gmod.json
//!   songs/<song_id>/
//!     song.gles.json        (or <song_id>-chart.json + <song_id>-metadata.json, or legacy .json)
//!     inst.ogg / inst.wav
//!     voices_player.ogg
//!     voices_opponent.ogg
//!   images/                 (PowerVR GE8320 safe: PNG <= 1536 px recommended)
//!   characters/
//!   stages/
//! ```

use crate::chart::{builtin_songs, parse_gmod_song, parse_legacy_song, parse_vslice_song, LoadedSong};
use crate::core::constants::MAX_RECOMMENDED_TEXTURE_PX;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GModManifest {
    pub id: String,
    pub name: String,
    #[serde(default = "default_author")]
    pub author: String,
    #[serde(default = "default_version")]
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub priority: i32,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_api_version")]
    pub engine_api: String,
}

fn default_author() -> String {
    "Unknown".to_string()
}
fn default_version() -> String {
    "1.0.0".to_string()
}
fn default_true() -> bool {
    true
}
fn default_api_version() -> String {
    "1.0".to_string()
}

#[derive(Debug, Clone, Deserialize)]
struct PolymodMetaCompat {
    title: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    author: String,
    #[serde(default)]
    mod_version: String,
}

#[derive(Debug, Clone)]
pub struct InstalledMod {
    pub manifest: GModManifest,
    pub root_dir: PathBuf,
    pub format_label: String,
    pub song_count: usize,
    pub oversized_textures: Vec<String>,
}

pub struct ModManager {
    pub search_paths: Vec<PathBuf>,
    pub mods: Vec<InstalledMod>,
    pub songs: Vec<LoadedSong>,
}

impl ModManager {
    pub fn new(search_paths: Vec<PathBuf>) -> Self {
        let mut mgr = Self {
            search_paths,
            mods: Vec::new(),
            songs: builtin_songs(),
        };
        mgr.rescan();
        mgr
    }

    pub fn rescan(&mut self) {
        self.mods.clear();
        self.songs = builtin_songs();

        for base in &self.search_paths {
            let Ok(entries) = fs::read_dir(base) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_dir() {
                    continue;
                }
                if let Some(m) = self.inspect_mod_dir(&path) {
                    self.mods.push(m);
                }
            }
        }

        // Highest priority first
        self.mods
            .sort_by(|a, b| b.manifest.priority.cmp(&a.manifest.priority));

        let enabled_mods: Vec<InstalledMod> = self
            .mods
            .iter()
            .filter(|m| m.manifest.enabled)
            .cloned()
            .collect();

        for m in enabled_mods {
            let found = self.scan_mod_songs(&m.root_dir, &m.manifest.id);
            if let Some(slot) = self
                .mods
                .iter_mut()
                .find(|x| x.manifest.id == m.manifest.id && x.root_dir == m.root_dir)
            {
                slot.song_count = found.len();
            }
            self.songs.extend(found);
        }
    }

    fn inspect_mod_dir(&self, dir: &Path) -> Option<InstalledMod> {
        let gmod_meta = dir.join("mod.gmod.json");
        let polymod_meta = dir.join("_polymod_meta.json");

        let (manifest, format_label) = if gmod_meta.exists() {
            let text = fs::read_to_string(&gmod_meta).ok()?;
            let m: GModManifest = serde_json::from_str(&text).ok()?;
            (m, "GMod v1".to_string())
        } else if polymod_meta.exists() {
            let text = fs::read_to_string(&polymod_meta).ok()?;
            let p: PolymodMetaCompat = serde_json::from_str(&text).ok()?;
            let id = dir
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("polymod")
                .to_string();
            (
                GModManifest {
                    id,
                    name: p.title,
                    author: p.author,
                    version: if p.mod_version.is_empty() {
                        "1.0.0".to_string()
                    } else {
                        p.mod_version
                    },
                    description: p.description,
                    priority: 0,
                    enabled: true,
                    engine_api: "vslice-compat".to_string(),
                },
                "V-Slice Compat".to_string(),
            )
        } else {
            return None;
        };

        let oversized_textures = Self::audit_texture_sizes(&dir.join("images"));

        Some(InstalledMod {
            manifest,
            root_dir: dir.to_path_buf(),
            format_label,
            song_count: 0,
            oversized_textures,
        })
    }

    /// Warns on PNG/JPEG textures larger than 1536 px (PowerVR GE8320 safe cap).
    fn audit_texture_sizes(images_dir: &Path) -> Vec<String> {
        let mut warnings = Vec::new();
        let Ok(entries) = fs::read_dir(images_dir) else {
            return warnings;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            if let Some(ext) = p.extension().and_then(|s| s.to_str()) {
                if ext.eq_ignore_ascii_case("png")
                    || ext.eq_ignore_ascii_case("jpg")
                    || ext.eq_ignore_ascii_case("jpeg")
                {
                    if let Ok((w, h)) = image::image_dimensions(&p) {
                        if w > MAX_RECOMMENDED_TEXTURE_PX || h > MAX_RECOMMENDED_TEXTURE_PX {
                            warnings.push(format!(
                                "{} ({}x{})",
                                p.file_name().unwrap_or_default().to_string_lossy(),
                                w,
                                h
                            ));
                        }
                    }
                }
            }
        }
        warnings
    }

    fn scan_mod_songs(&self, root_dir: &Path, mod_id: &str) -> Vec<LoadedSong> {
        let mut result = Vec::new();
        let songs_dir = root_dir.join("songs");
        let Ok(entries) = fs::read_dir(&songs_dir) else {
            return result;
        };

        for entry in entries.flatten() {
            let song_dir = entry.path();
            if !song_dir.is_dir() {
                continue;
            }
            let song_id = song_dir
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("song")
                .to_string();

            // 1. Prefer native GMod format: `song.gles.json`
            let gmod_file = song_dir.join("song.gles.json");
            if gmod_file.exists() {
                if let Ok(text) = fs::read_to_string(&gmod_file) {
                    if let Ok(song) = parse_gmod_song(&text, Some(&song_dir), mod_id) {
                        result.push(song);
                        continue;
                    }
                }
            }

            // 2. Fallback: V-Slice `<id>-chart.json` + optional `<id>-metadata.json`
            let vslice_chart = song_dir.join(format!("{song_id}-chart.json"));
            if vslice_chart.exists() {
                if let Ok(chart_text) = fs::read_to_string(&vslice_chart) {
                    let meta_text = fs::read_to_string(song_dir.join(format!("{song_id}-metadata.json"))).ok();
                    if let Ok(mut song) =
                        parse_vslice_song(&song_id, meta_text.as_deref(), &chart_text, "normal", mod_id)
                    {
                        song.inst_path = find_audio(&song_dir, &["inst.ogg", "Inst.ogg", "inst.wav"]);
                        song.voices_player_path =
                            find_audio(&song_dir, &["voices_player.ogg", "Voices-bf.ogg", "Voices.ogg"]);
                        song.voices_opponent_path =
                            find_audio(&song_dir, &["voices_opponent.ogg", "Voices-dad.ogg"]);
                        result.push(song);
                        continue;
                    }
                }
            }

            // 3. Fallback: Legacy `<id>.json`
            let legacy_file = song_dir.join(format!("{song_id}.json"));
            if legacy_file.exists() {
                if let Ok(text) = fs::read_to_string(&legacy_file) {
                    if let Ok(mut song) = parse_legacy_song(&song_id, &text, mod_id) {
                        song.inst_path = find_audio(&song_dir, &["inst.ogg", "Inst.ogg", "inst.wav"]);
                        song.voices_player_path = find_audio(&song_dir, &["voices.ogg", "Voices.ogg"]);
                        result.push(song);
                    }
                }
            }
        }

        result
    }

    pub fn toggle_mod(&mut self, index: usize) {
        if let Some(m) = self.mods.get_mut(index) {
            m.manifest.enabled = !m.manifest.enabled;
        }
        let enabled_states: Vec<(String, PathBuf, bool)> = self
            .mods
            .iter()
            .map(|m| (m.manifest.id.clone(), m.root_dir.clone(), m.manifest.enabled))
            .collect();
        self.songs = builtin_songs();
        for (id, root, enabled) in enabled_states {
            if enabled {
                let found = self.scan_mod_songs(&root, &id);
                self.songs.extend(found);
            }
        }
    }
}

fn find_audio(dir: &Path, names: &[&str]) -> Option<PathBuf> {
    for n in names {
        let p = dir.join(n);
        if p.exists() {
            return Some(p);
        }
    }
    None
}
