//! Lightweight touch-friendly 4-lane x 16-step Chart Editor for mobile.
//! Exports directly to native GMod v1 `song.gles.json`.

use crate::chart::{ChartNote, GModSongFile};
use crate::core::conductor::TimeChange;
use std::fs;
use std::path::Path;

pub const EDITOR_STEPS: usize = 16;
pub const EDITOR_LANES: usize = 8; // 0..3 Opponent, 4..7 Player

#[derive(Debug, Clone)]
pub struct ChartEditorState {
    pub song_id: String,
    pub title: String,
    pub bpm: f64,
    pub scroll_speed: f32,
    pub section_index: usize,
    pub notes: Vec<ChartNote>,
    pub default_hold_ms: f64,
}

impl Default for ChartEditorState {
    fn default() -> Self {
        Self {
            song_id: "custom_chart".to_string(),
            title: "CUSTOM CHART".to_string(),
            bpm: 120.0,
            scroll_speed: 2.4,
            section_index: 0,
            notes: Vec::new(),
            default_hold_ms: 0.0,
        }
    }
}

impl ChartEditorState {
    pub fn step_ms(&self) -> f64 {
        (60.0 / self.bpm.max(40.0)) * 1000.0 / 4.0
    }

    pub fn section_start_ms(&self) -> f64 {
        (self.section_index * EDITOR_STEPS) as f64 * self.step_ms()
    }

    pub fn toggle_cell(&mut self, col_lane: usize, step_in_section: usize) {
        if col_lane >= EDITOR_LANES || step_in_section >= EDITOR_STEPS {
            return;
        }
        let is_player = col_lane >= 4;
        let lane = (col_lane % 4) as u8;
        let t = self.section_start_ms() + (step_in_section as f64) * self.step_ms();

        if let Some(idx) = self.notes.iter().position(|n| {
            n.is_player == is_player && n.lane == lane && (n.time_ms - t).abs() < 8.0
        }) {
            self.notes.remove(idx);
        } else {
            self.notes.push(ChartNote {
                time_ms: t,
                lane,
                is_player,
                length_ms: self.default_hold_ms,
                kind: String::new(),
                hit: false,
                missed: false,
                holding: false,
                hold_progress_ms: 0.0,
            });
            self.notes.sort_by(|a, b| a.time_ms.total_cmp(&b.time_ms));
        }
    }

    pub fn has_note(&self, col_lane: usize, step_in_section: usize) -> bool {
        let is_player = col_lane >= 4;
        let lane = (col_lane % 4) as u8;
        let t = self.section_start_ms() + (step_in_section as f64) * self.step_ms();
        self.notes.iter().any(|n| {
            n.is_player == is_player && n.lane == lane && (n.time_ms - t).abs() < 8.0
        })
    }

    pub fn save_to_gmod_json(&self, out_path: &Path) -> Result<(), String> {
        let file = GModSongFile {
            id: self.song_id.clone(),
            title: self.title.clone(),
            artist: "Gles Chart Editor".to_string(),
            difficulty: "normal".to_string(),
            scroll_speed: self.scroll_speed,
            time_changes: vec![TimeChange {
                time_stamp: 0.0,
                beat_time: 0.0,
                bpm: self.bpm,
                time_sig_num: 4,
                time_sig_den: 4,
            }],
            notes: self.notes.clone(),
            events: Vec::new(),
            inst: None,
            voices_player: None,
            voices_opponent: None,
        };
        if let Some(parent) = out_path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let json = serde_json::to_string_pretty(&file).map_err(|e| e.to_string())?;
        fs::write(out_path, json).map_err(|e| e.to_string())
    }
}
