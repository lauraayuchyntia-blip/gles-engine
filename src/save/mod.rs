//! Persistent JSON save data for Gles Engine (options, highscores, mod states).

use crate::core::scoring::ScoringSystem;
use crate::input::TouchConfig;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedScore {
    pub score: i32,
    pub accuracy: f64,
    pub rank: String,
    pub max_combo: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineSettings {
    /// Defaults to `true` on mobile (matching official FNF Mobile), always 1-tap toggleable by touch.
    pub downscroll: bool,
    pub ghost_tapping: bool,
    pub botplay: bool,
    pub flashing_lights: bool,
    pub naughtyness: bool,
    pub auto_pause: bool,
    pub framerate_cap: u32, // 60, 90, 120, 0 = unlocked
    pub scoring_system: ScoringSystem,
    pub scroll_speed_override: f32, // 0.0 = chart default
    pub audio_offset_ms: i32,
    pub master_volume: f32,
    pub inst_volume: f32,
    pub voices_volume: f32,
    pub note_splashes: bool,
    pub selected_character: String,
    pub selected_stage: String,
    pub touch: TouchConfig,
}

impl Default for EngineSettings {
    fn default() -> Self {
        Self {
            downscroll: cfg!(target_os = "android"),
            ghost_tapping: true,
            botplay: false,
            flashing_lights: true,
            naughtyness: true,
            auto_pause: true,
            framerate_cap: 60,
            scoring_system: ScoringSystem::Pbot1,
            scroll_speed_override: 0.0,
            audio_offset_ms: 0,
            master_volume: 0.85,
            inst_volume: 0.90,
            voices_volume: 1.0,
            note_splashes: true,
            selected_character: "bf".to_string(),
            selected_stage: "main_stage".to_string(),
            touch: TouchConfig::default(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SaveData {
    pub settings: EngineSettings,
    /// Keyed by `<song_id>:<difficulty>`.
    pub highscores: HashMap<String, SavedScore>,
    /// Keyed by `mod_id` -> enabled flag.
    pub mod_enabled: HashMap<String, bool>,
}

impl SaveData {
    pub fn score_key(song_id: &str, diff: &str) -> String {
        format!("{}:{}", song_id.to_ascii_lowercase(), diff.to_ascii_lowercase())
    }

    pub fn load(path: &Path) -> Self {
        let Ok(text) = fs::read_to_string(path) else {
            return Self::default();
        };
        serde_json::from_str(&text).unwrap_or_default()
    }

    pub fn save(&self, path: &Path) {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = fs::write(path, json);
        }
    }

    pub fn record_score(&mut self, song_id: &str, diff: &str, score: i32, accuracy: f64, rank: &str, max_combo: u32) -> bool {
        let key = Self::score_key(song_id, diff);
        let is_new_best = match self.highscores.get(&key) {
            Some(prev) => score > prev.score,
            None => true,
        };
        if is_new_best {
            self.highscores.insert(
                key,
                SavedScore {
                    score,
                    accuracy,
                    rank: rank.to_string(),
                    max_combo,
                },
            );
        }
        is_new_best
    }

    pub fn get_score(&self, song_id: &str, diff: &str) -> Option<&SavedScore> {
        self.highscores.get(&Self::score_key(song_id, diff))
    }

    pub fn reset_all(&mut self) {
        *self = Self::default();
    }

    pub fn default_path(base_dir: Option<&Path>) -> PathBuf {
        match base_dir {
            Some(d) => d.join("gles_save.json"),
            None => PathBuf::from("gles_save.json"),
        }
    }
}
