//! Lightweight dialogue & cutscene overlay system (`dialogue.json` support).

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DialogueLine {
    pub speaker: String,
    pub text: String,
    #[serde(default = "default_accent")]
    pub color: [f32; 4],
}

fn default_accent() -> [f32; 4] {
    [0.10, 0.78, 0.96, 1.0]
}

#[derive(Debug, Clone, Default)]
pub struct DialogueState {
    pub active: bool,
    pub lines: Vec<DialogueLine>,
    pub current_index: usize,
    pub char_reveal: f32,
}

impl DialogueState {
    pub fn load_for_song(song_dir: &Path) -> Option<Self> {
        let p = song_dir.join("dialogue.json");
        let text = fs::read_to_string(&p).ok()?;
        let lines: Vec<DialogueLine> = serde_json::from_str(&text).ok()?;
        if lines.is_empty() {
            return None;
        }
        Some(Self {
            active: true,
            lines,
            current_index: 0,
            char_reveal: 0.0,
        })
    }

    pub fn update(&mut self, dt: f32) {
        if !self.active {
            return;
        }
        self.char_reveal += dt * 48.0;
    }

    pub fn current_line(&self) -> Option<&DialogueLine> {
        self.lines.get(self.current_index)
    }

    pub fn visible_text(&self) -> String {
        let Some(line) = self.current_line() else {
            return String::new();
        };
        let count = (self.char_reveal as usize).min(line.text.chars().count());
        line.text.chars().take(count).collect()
    }

    /// Advances typewriter or moves to next line. Returns `true` when dialogue finishes.
    pub fn advance(&mut self) -> bool {
        let Some(line) = self.current_line() else {
            self.active = false;
            return true;
        };
        let full_len = line.text.chars().count();
        if (self.char_reveal as usize) < full_len {
            self.char_reveal = full_len as f32;
            return false;
        }
        if self.current_index + 1 < self.lines.len() {
            self.current_index += 1;
            self.char_reveal = 0.0;
            false
        } else {
            self.active = false;
            true
        }
    }

    pub fn skip(&mut self) {
        self.active = false;
    }
}
