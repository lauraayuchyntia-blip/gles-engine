//! Unified chart data & parsers for:
//! - Native GlesEngine `.gles.json` (GMod format)
//! - FunkinCrew/Funkin V-Slice `*-chart.json` + `*-metadata.json`
//! - Legacy FNF / Psych Engine section charts

use crate::core::conductor::TimeChange;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChartNote {
    /// Timestamp in milliseconds.
    pub time_ms: f64,
    /// Lane 0..=3 (0=Left, 1=Down, 2=Up, 3=Right).
    pub lane: u8,
    /// True if note belongs to player strumline, false if opponent.
    pub is_player: bool,
    /// Sustain duration in milliseconds (0.0 for tap note).
    pub length_ms: f64,
    /// Optional note kind ("normal", "mine", "alt", etc.).
    #[serde(default)]
    pub kind: String,
    // Runtime state
    #[serde(skip)]
    pub hit: bool,
    #[serde(skip)]
    pub missed: bool,
    #[serde(skip)]
    pub holding: bool,
    #[serde(skip)]
    pub hold_progress_ms: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChartEvent {
    pub time_ms: f64,
    pub event_type: String,
    #[serde(default)]
    pub value: serde_json::Value,
}

#[derive(Debug, Clone)]
pub struct LoadedSong {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub difficulty: String,
    pub available_difficulties: Vec<String>,
    pub scroll_speed: f32,
    pub time_changes: Vec<TimeChange>,
    pub notes: Vec<ChartNote>,
    pub events: Vec<ChartEvent>,
    pub inst_path: Option<PathBuf>,
    pub voices_player_path: Option<PathBuf>,
    pub voices_opponent_path: Option<PathBuf>,
    pub mod_id: String,
    pub is_builtin: bool,
    pub duration_ms: f64,
}

impl LoadedSong {
    pub fn initial_bpm(&self) -> f64 {
        self.time_changes
            .first()
            .map(|t| t.bpm)
            .unwrap_or(120.0)
    }

    pub fn reset_runtime_state(&mut self) {
        for n in &mut self.notes {
            n.hit = false;
            n.missed = false;
            n.holding = false;
            n.hold_progress_ms = 0.0;
        }
    }
}

// --- Native GMod `.gles.json` format ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GModSongFile {
    pub id: String,
    pub title: String,
    #[serde(default = "default_artist")]
    pub artist: String,
    #[serde(default = "default_diff")]
    pub difficulty: String,
    #[serde(default = "default_speed")]
    pub scroll_speed: f32,
    #[serde(default)]
    pub time_changes: Vec<TimeChange>,
    pub notes: Vec<ChartNote>,
    #[serde(default)]
    pub events: Vec<ChartEvent>,
    #[serde(default)]
    pub inst: Option<String>,
    #[serde(default)]
    pub voices_player: Option<String>,
    #[serde(default)]
    pub voices_opponent: Option<String>,
}

fn default_artist() -> String {
    "Unknown".to_string()
}
fn default_diff() -> String {
    "normal".to_string()
}
fn default_speed() -> f32 {
    2.4
}

pub fn parse_gmod_song(json_str: &str, base_dir: Option<&PathBuf>, mod_id: &str) -> Result<LoadedSong, String> {
    let parsed: GModSongFile =
        serde_json::from_str(json_str).map_err(|e| format!("Invalid GMod song JSON: {e}"))?;

    let mut notes = parsed.notes;
    notes.sort_by(|a, b| a.time_ms.total_cmp(&b.time_ms));
    let last_note_ms = notes
        .last()
        .map(|n| n.time_ms + n.length_ms + 2500.0)
        .unwrap_or(15_000.0);

    let time_changes = if parsed.time_changes.is_empty() {
        vec![TimeChange::default()]
    } else {
        parsed.time_changes
    };

    let resolve = |opt: Option<String>| -> Option<PathBuf> {
        opt.and_then(|rel| base_dir.map(|d| d.join(rel))).filter(|p| p.exists())
    };

    Ok(LoadedSong {
        id: parsed.id,
        title: parsed.title,
        artist: parsed.artist,
        difficulty: parsed.difficulty.clone(),
        available_difficulties: vec![parsed.difficulty],
        scroll_speed: parsed.scroll_speed.max(0.5),
        time_changes,
        notes,
        events: parsed.events,
        inst_path: resolve(parsed.inst),
        voices_player_path: resolve(parsed.voices_player),
        voices_opponent_path: resolve(parsed.voices_opponent),
        mod_id: mod_id.to_string(),
        is_builtin: false,
        duration_ms: last_note_ms,
    })
}

// --- FNF V-Slice format (`*-metadata.json` + `*-chart.json`) ---

#[derive(Debug, Clone, Deserialize)]
struct VSliceMetadata {
    #[serde(rename = "songName", default)]
    song_name: String,
    #[serde(default)]
    artist: String,
    #[serde(rename = "timeChanges", default)]
    time_changes: Vec<TimeChange>,
}

#[derive(Debug, Clone, Deserialize)]
struct VSliceNoteRaw {
    t: f64,
    d: i32,
    #[serde(default)]
    l: f64,
    #[serde(default)]
    k: String,
}

#[derive(Debug, Clone, Deserialize)]
struct VSliceEventRaw {
    t: f64,
    e: String,
    #[serde(default)]
    v: serde_json::Value,
}

#[derive(Debug, Clone, Deserialize)]
struct VSliceChartFile {
    #[serde(rename = "scrollSpeed", default)]
    scroll_speed: HashMap<String, f32>,
    #[serde(default)]
    notes: HashMap<String, Vec<VSliceNoteRaw>>,
    #[serde(default)]
    events: Vec<VSliceEventRaw>,
}

pub fn parse_vslice_song(
    id: &str,
    meta_json: Option<&str>,
    chart_json: &str,
    requested_diff: &str,
    mod_id: &str,
) -> Result<LoadedSong, String> {
    let chart: VSliceChartFile =
        serde_json::from_str(chart_json).map_err(|e| format!("Invalid V-Slice chart JSON: {e}"))?;
    let meta: Option<VSliceMetadata> = meta_json.and_then(|s| serde_json::from_str(s).ok());

    let mut available: Vec<String> = chart.notes.keys().cloned().collect();
    available.sort();
    let active_diff = if chart.notes.contains_key(requested_diff) {
        requested_diff.to_string()
    } else if chart.notes.contains_key("normal") {
        "normal".to_string()
    } else {
        available.first().cloned().unwrap_or_else(|| "normal".to_string())
    };

    let raw_notes = chart.notes.get(&active_diff).cloned().unwrap_or_default();
    let mut notes: Vec<ChartNote> = raw_notes
        .into_iter()
        .map(|n| {
            // V-Slice convention: d in 0..=3 is player strumline, d in 4..=7 is opponent
            let is_player = n.d < 4;
            let lane = (n.d.rem_euclid(4)) as u8;
            ChartNote {
                time_ms: n.t,
                lane,
                is_player,
                length_ms: n.l.max(0.0),
                kind: n.k,
                hit: false,
                missed: false,
                holding: false,
                hold_progress_ms: 0.0,
            }
        })
        .collect();
    notes.sort_by(|a, b| a.time_ms.total_cmp(&b.time_ms));

    let scroll_speed = chart
        .scroll_speed
        .get(&active_diff)
        .or_else(|| chart.scroll_speed.get("default"))
        .copied()
        .unwrap_or(2.4)
        .max(0.5);

    let events = chart
        .events
        .into_iter()
        .map(|e| ChartEvent {
            time_ms: e.t,
            event_type: e.e,
            value: e.v,
        })
        .collect();

    let (title, artist, time_changes) = if let Some(m) = meta {
        (
            if m.song_name.is_empty() {
                id.to_string()
            } else {
                m.song_name
            },
            if m.artist.is_empty() {
                "Unknown".to_string()
            } else {
                m.artist
            },
            if m.time_changes.is_empty() {
                vec![TimeChange::default()]
            } else {
                m.time_changes
            },
        )
    } else {
        (id.to_string(), "Unknown".to_string(), vec![TimeChange::default()])
    };

    let duration_ms = notes
        .last()
        .map(|n| n.time_ms + n.length_ms + 2500.0)
        .unwrap_or(15_000.0);

    Ok(LoadedSong {
        id: id.to_string(),
        title,
        artist,
        difficulty: active_diff,
        available_difficulties: if available.is_empty() {
            vec!["normal".to_string()]
        } else {
            available
        },
        scroll_speed,
        time_changes,
        notes,
        events,
        inst_path: None,
        voices_player_path: None,
        voices_opponent_path: None,
        mod_id: mod_id.to_string(),
        is_builtin: false,
        duration_ms,
    })
}

// --- Legacy FNF / Psych Engine format ---

#[derive(Debug, Clone, Deserialize)]
struct LegacyRoot {
    song: LegacySong,
}

#[derive(Debug, Clone, Deserialize)]
struct LegacySong {
    #[serde(default)]
    song: String,
    #[serde(default = "default_bpm_f64")]
    bpm: f64,
    #[serde(default = "default_speed_f64")]
    speed: f64,
    #[serde(default)]
    notes: Vec<LegacySection>,
}

fn default_bpm_f64() -> f64 {
    120.0
}
fn default_speed_f64() -> f64 {
    2.2
}

#[derive(Debug, Clone, Deserialize)]
struct LegacySection {
    #[serde(rename = "mustHitSection", default)]
    must_hit_section: bool,
    #[serde(rename = "sectionNotes", default)]
    section_notes: Vec<Vec<serde_json::Value>>,
    #[serde(rename = "changeBPM", default)]
    change_bpm: bool,
    #[serde(default)]
    bpm: f64,
}

pub fn parse_legacy_song(id: &str, json_str: &str, mod_id: &str) -> Result<LoadedSong, String> {
    let root: LegacyRoot =
        serde_json::from_str(json_str).map_err(|e| format!("Invalid Legacy chart JSON: {e}"))?;
    let s = root.song;

    let mut notes = Vec::new();
    let mut time_changes = vec![TimeChange {
        time_stamp: 0.0,
        beat_time: 0.0,
        bpm: if s.bpm > 1.0 { s.bpm } else { 120.0 },
        time_sig_num: 4,
        time_sig_den: 4,
    }];

    let mut cursor_ms = 0.0;
    let mut cur_bpm = time_changes[0].bpm;

    for sec in &s.notes {
        if sec.change_bpm && sec.bpm > 1.0 {
            cur_bpm = sec.bpm;
            time_changes.push(TimeChange {
                time_stamp: cursor_ms,
                beat_time: 0.0,
                bpm: cur_bpm,
                time_sig_num: 4,
                time_sig_den: 4,
            });
        }
        let section_len_ms = (60.0 / cur_bpm) * 1000.0 * 4.0;
        cursor_ms += section_len_ms;

        for raw in &sec.section_notes {
            if raw.len() < 2 {
                continue;
            }
            let t = raw[0].as_f64().unwrap_or(0.0);
            let d = raw[1].as_i64().unwrap_or(0) as i32;
            let l = raw.get(2).and_then(|v| v.as_f64()).unwrap_or(0.0).max(0.0);
            let lane = (d.rem_euclid(4)) as u8;
            let is_player = if sec.must_hit_section { d < 4 } else { d >= 4 };

            notes.push(ChartNote {
                time_ms: t,
                lane,
                is_player,
                length_ms: l,
                kind: String::new(),
                hit: false,
                missed: false,
                holding: false,
                hold_progress_ms: 0.0,
            });
        }
    }

    notes.sort_by(|a, b| a.time_ms.total_cmp(&b.time_ms));
    let duration_ms = notes
        .last()
        .map(|n| n.time_ms + n.length_ms + 2500.0)
        .unwrap_or(15_000.0);

    Ok(LoadedSong {
        id: id.to_string(),
        title: if s.song.is_empty() {
            id.to_string()
        } else {
            s.song
        },
        artist: "FNF Legacy".to_string(),
        difficulty: "normal".to_string(),
        available_difficulties: vec!["normal".to_string()],
        scroll_speed: (s.speed as f32).max(0.5),
        time_changes,
        notes,
        events: Vec::new(),
        inst_path: None,
        voices_player_path: None,
        voices_opponent_path: None,
        mod_id: mod_id.to_string(),
        is_builtin: false,
        duration_ms,
    })
}

/// Built-in playable songs synthesized procedurally in Rust so Gles Engine runs immediately with zero external assets.
pub fn builtin_songs() -> Vec<LoadedSong> {
    vec![build_demo_song("gles_beat", "GLES BEAT", 120.0, 2.35, 32), build_demo_song("night_pulse", "NIGHT PULSE", 142.0, 2.75, 40)]
}

fn build_demo_song(id: &str, title: &str, bpm: f64, scroll_speed: f32, total_beats: usize) -> LoadedSong {
    let beat_ms = (60.0 / bpm) * 1000.0;
    let start_offset = 1800.0; // comfortable countdown buffer
    let mut notes = Vec::new();

    // Alternating call-and-response phrases (4 beats opponent, 4 beats player)
    let pattern_a: [(f64, u8, f64); 5] = [
        (0.0, 0, 0.0),
        (0.5, 1, 0.0),
        (1.0, 2, 0.0),
        (1.5, 3, 0.0),
        (2.0, 2, 1.0),
    ];
    let pattern_b: [(f64, u8, f64); 6] = [
        (0.0, 3, 0.0),
        (0.5, 1, 0.0),
        (1.0, 0, 0.0),
        (1.5, 2, 0.0),
        (2.0, 3, 0.0),
        (2.5, 1, 1.0),
    ];

    let mut beat = 0usize;
    let mut phrase = 0usize;
    while beat < total_beats {
        let is_player = (phrase % 2) == 1;
        let use_b = (phrase / 2) % 2 == 1;
        let base_t = start_offset + (beat as f64) * beat_ms;

        if use_b {
            for &(offset_b, lane, hold_b) in &pattern_b {
                notes.push(ChartNote {
                    time_ms: base_t + offset_b * beat_ms,
                    lane,
                    is_player,
                    length_ms: hold_b * beat_ms,
                    kind: String::new(),
                    hit: false,
                    missed: false,
                    holding: false,
                    hold_progress_ms: 0.0,
                });
            }
        } else {
            for &(offset_b, lane, hold_b) in &pattern_a {
                notes.push(ChartNote {
                    time_ms: base_t + offset_b * beat_ms,
                    lane,
                    is_player,
                    length_ms: hold_b * beat_ms,
                    kind: String::new(),
                    hit: false,
                    missed: false,
                    holding: false,
                    hold_progress_ms: 0.0,
                });
            }
        }

        beat += 4;
        phrase += 1;
    }

    notes.sort_by(|a, b| a.time_ms.total_cmp(&b.time_ms));
    let duration_ms = start_offset + (total_beats as f64) * beat_ms + 2000.0;

    LoadedSong {
        id: id.to_string(),
        title: title.to_string(),
        artist: "Gles Engine Synth".to_string(),
        difficulty: "normal".to_string(),
        available_difficulties: vec!["easy".into(), "normal".into(), "hard".into()],
        scroll_speed,
        time_changes: vec![TimeChange {
            time_stamp: 0.0,
            beat_time: 0.0,
            bpm,
            time_sig_num: 4,
            time_sig_den: 4,
        }],
        notes,
        events: Vec::new(),
        inst_path: None,
        voices_player_path: None,
        voices_opponent_path: None,
        mod_id: "builtin".to_string(),
        is_builtin: true,
        duration_ms,
    }
}
