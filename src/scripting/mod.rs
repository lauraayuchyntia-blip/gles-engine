//! Pure-Rust lightweight mod event & script engine (`.gscript` / ChartEvent interpreter).
//! Executes safe built-in actions triggered on beat, step, note hit, miss, or chart timestamp.

use crate::chart::ChartEvent;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ScriptAction {
    CameraZoom { amount: f32 },
    FlashScreen { r: f32, g: f32, b: f32, alpha: f32 },
    ShakeCamera { intensity: f32 },
    SetScrollSpeed { speed: f32 },
    ShowBanner { text: String },
    ChangeBpm { bpm: f64 },
}

#[derive(Debug, Clone)]
pub struct ScriptEngine {
    pub triggered_events: Vec<bool>,
    pub pending_actions: Vec<ScriptAction>,
}

impl Default for ScriptEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl ScriptEngine {
    pub fn new() -> Self {
        Self {
            triggered_events: Vec::new(),
            pending_actions: Vec::new(),
        }
    }

    pub fn reset_for_song(&mut self, event_count: usize) {
        self.triggered_events = vec![false; event_count];
        self.pending_actions.clear();
    }

    /// Evaluates timed chart events against current `song_time_ms`.
    pub fn update_events(&mut self, events: &[ChartEvent], song_time_ms: f64) {
        if self.triggered_events.len() != events.len() {
            self.triggered_events.resize(events.len(), false);
        }
        for (i, ev) in events.iter().enumerate() {
            if self.triggered_events[i] || song_time_ms < ev.time_ms {
                continue;
            }
            self.triggered_events[i] = true;
            if let Some(action) = parse_event_action(ev) {
                self.pending_actions.push(action);
            }
        }
    }

    /// Parses simple line-based `.gscript` commands (`zoom 0.08`, `shake 8`, `banner HELLO`, `bpm 140`, `speed 3.0`, `flash 1 1 1 0.3`).
    pub fn exec_line(&mut self, line: &str) {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with("//") {
            return;
        }
        let mut parts = trimmed.split_whitespace();
        let cmd = parts.next().unwrap_or("").to_ascii_lowercase();
        match cmd.as_str() {
            "zoom" => {
                if let Some(v) = parts.next().and_then(|s| s.parse::<f32>().ok()) {
                    self.pending_actions.push(ScriptAction::CameraZoom { amount: v.clamp(-0.5, 0.5) });
                }
            }
            "shake" => {
                if let Some(v) = parts.next().and_then(|s| s.parse::<f32>().ok()) {
                    self.pending_actions.push(ScriptAction::ShakeCamera { intensity: v.clamp(0.0, 24.0) });
                }
            }
            "speed" => {
                if let Some(v) = parts.next().and_then(|s| s.parse::<f32>().ok()) {
                    self.pending_actions.push(ScriptAction::SetScrollSpeed { speed: v.clamp(0.5, 6.0) });
                }
            }
            "bpm" => {
                if let Some(v) = parts.next().and_then(|s| s.parse::<f64>().ok()) {
                    self.pending_actions.push(ScriptAction::ChangeBpm { bpm: v.clamp(20.0, 400.0) });
                }
            }
            "banner" => {
                let text = parts.collect::<Vec<_>>().join(" ");
                if !text.is_empty() {
                    self.pending_actions.push(ScriptAction::ShowBanner { text });
                }
            }
            "flash" => {
                let r = parts.next().and_then(|s| s.parse().ok()).unwrap_or(1.0);
                let g = parts.next().and_then(|s| s.parse().ok()).unwrap_or(1.0);
                let b = parts.next().and_then(|s| s.parse().ok()).unwrap_or(1.0);
                let a = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0.35);
                self.pending_actions.push(ScriptAction::FlashScreen { r, g, b, alpha: a });
            }
            _ => {}
        }
    }

    pub fn drain_actions(&mut self) -> Vec<ScriptAction> {
        std::mem::take(&mut self.pending_actions)
    }
}

fn parse_event_action(ev: &ChartEvent) -> Option<ScriptAction> {
    match ev.event_type.as_str() {
        "ZoomCamera" | "CameraZoom" => {
            let amt = ev.value.get("zoom").and_then(|v| v.as_f64()).unwrap_or(0.08) as f32;
            Some(ScriptAction::CameraZoom { amount: amt })
        }
        "ShakeCamera" => {
            let i = ev.value.get("intensity").and_then(|v| v.as_f64()).unwrap_or(6.0) as f32;
            Some(ScriptAction::ShakeCamera { intensity: i })
        }
        "FlashScreen" => {
            let a = ev.value.get("alpha").and_then(|v| v.as_f64()).unwrap_or(0.3) as f32;
            Some(ScriptAction::FlashScreen { r: 1.0, g: 1.0, b: 1.0, alpha: a })
        }
        "SetScrollSpeed" | "ScrollSpeed" => {
            let s = ev.value.get("speed").and_then(|v| v.as_f64()).unwrap_or(2.5) as f32;
            Some(ScriptAction::SetScrollSpeed { speed: s.clamp(0.5, 6.0) })
        }
        "ShowBanner" => {
            let text = ev.value.get("text").and_then(|v| v.as_str()).unwrap_or("").to_string();
            if text.is_empty() { None } else { Some(ScriptAction::ShowBanner { text }) }
        }
        "ChangeBpm" => {
            let bpm = ev.value.get("bpm").and_then(|v| v.as_f64()).unwrap_or(120.0);
            Some(ScriptAction::ChangeBpm { bpm })
        }
        _ => None,
    }
}
