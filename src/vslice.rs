use serde::Deserialize;
use std::collections::HashMap;

// Exact PBOT1 scoring constants from FunkinCrew/Funkin source/funkin/play/scoring/Scoring.hx
pub const PBOT1_MAX_SCORE: f64 = 500.0;
pub const PBOT1_SCORING_OFFSET: f64 = 54.99;
pub const PBOT1_SCORING_SLOPE: f64 = 0.080;
pub const PBOT1_MIN_SCORE: f64 = 9.0;
pub const PBOT1_MISS_SCORE: i32 = -100;
pub const PBOT1_PERFECT_THRESHOLD_MS: f64 = 5.0;
pub const PBOT1_SICK_THRESHOLD_MS: f64 = 45.0;
pub const PBOT1_GOOD_THRESHOLD_MS: f64 = 90.0;
pub const PBOT1_BAD_THRESHOLD_MS: f64 = 135.0;
pub const PBOT1_SHIT_THRESHOLD_MS: f64 = 160.0;
pub const PBOT1_MISS_THRESHOLD_MS: f64 = 160.0;

pub const HEALTH_MIN: f32 = 0.0;
pub const HEALTH_MAX: f32 = 2.0;
pub const HEALTH_START: f32 = 1.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Judgement {
    Sick,
    Good,
    Bad,
    Shit,
    Miss,
}

impl Judgement {
    pub fn as_str(&self) -> &'static str {
        match self {
            Judgement::Sick => "sick",
            Judgement::Good => "good",
            Judgement::Bad => "bad",
            Judgement::Shit => "shit",
            Judgement::Miss => "miss",
        }
    }

    pub fn health_delta(&self) -> f32 {
        match self {
            Judgement::Sick => 0.045,
            Judgement::Good => 0.025,
            Judgement::Bad => 0.005,
            Judgement::Shit => -0.02,
            Judgement::Miss => -0.095,
        }
    }

    pub fn accuracy_weight(&self) -> f32 {
        match self {
            Judgement::Sick => 1.0,
            Judgement::Good => 0.75,
            Judgement::Bad => 0.4,
            Judgement::Shit => 0.1,
            Judgement::Miss => 0.0,
        }
    }
}

pub fn judge_note_pbot1(ms_timing: f64) -> Judgement {
    let abs = ms_timing.abs();
    if abs <= PBOT1_SICK_THRESHOLD_MS {
        Judgement::Sick
    } else if abs <= PBOT1_GOOD_THRESHOLD_MS {
        Judgement::Good
    } else if abs <= PBOT1_BAD_THRESHOLD_MS {
        Judgement::Bad
    } else if abs <= PBOT1_SHIT_THRESHOLD_MS {
        Judgement::Shit
    } else {
        Judgement::Miss
    }
}

pub fn score_note_pbot1(ms_timing: f64) -> i32 {
    let abs = ms_timing.abs();
    if abs > PBOT1_MISS_THRESHOLD_MS {
        return PBOT1_MISS_SCORE;
    }
    if abs < PBOT1_PERFECT_THRESHOLD_MS {
        return PBOT1_MAX_SCORE as i32;
    }
    let factor = 1.0 - (1.0 / (1.0 + (-PBOT1_SCORING_SLOPE * (abs - PBOT1_SCORING_OFFSET)).exp()));
    (PBOT1_MAX_SCORE * factor + PBOT1_MIN_SCORE).min(PBOT1_MAX_SCORE) as i32
}

pub fn compute_rank(accuracy_pct: f32) -> &'static str {
    if accuracy_pct >= 100.0 {
        "P"
    } else if accuracy_pct >= 90.0 {
        "E"
    } else if accuracy_pct >= 80.0 {
        "G"
    } else if accuracy_pct >= 60.0 {
        "N"
    } else {
        "L"
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct SongMetadata {
    #[serde(default)]
    pub version: String,
    #[serde(rename = "songName", default)]
    pub song_name: String,
    #[serde(default)]
    pub artist: String,
    #[serde(default)]
    pub charter: String,
    #[serde(rename = "playData", default)]
    pub play_data: PlayData,
    #[serde(rename = "timeChanges", default)]
    pub time_changes: Vec<TimeChange>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct PlayData {
    #[serde(default)]
    pub difficulties: Vec<String>,
    #[serde(default)]
    pub stage: String,
    #[serde(default)]
    pub ratings: HashMap<String, i32>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TimeChange {
    #[serde(default)]
    pub t: f64,
    #[serde(default)]
    pub bpm: f64,
}

impl SongMetadata {
    pub fn initial_bpm(&self) -> f64 {
        self.time_changes
            .first()
            .map(|c| c.bpm)
            .filter(|b| *b > 1.0)
            .unwrap_or(100.0)
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct SongChartFile {
    #[serde(default)]
    pub version: String,
    #[serde(rename = "scrollSpeed", default)]
    pub scroll_speed: HashMap<String, f32>,
    #[serde(default)]
    pub events: Vec<ChartEvent>,
    #[serde(default)]
    pub notes: HashMap<String, Vec<RawNote>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ChartEvent {
    pub t: f64,
    pub e: String,
    #[serde(default)]
    pub v: serde_json::Value,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RawNote {
    pub t: f64,
    pub d: u8,
    #[serde(default)]
    pub l: f64,
    #[serde(default)]
    pub k: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Note {
    pub time_ms: f64,
    pub lane: u8, // 0..3
    pub is_player: bool,
    pub sustain_ms: f64,
    pub hit: bool,
    pub missed: bool,
    pub holding: bool,
}

#[derive(Debug, Clone)]
pub struct ParsedChart {
    pub scroll_speed: f32,
    pub notes: Vec<Note>,
    pub camera_focus_events: Vec<(f64, u8)>, // (time_ms, 0=player 1=opponent)
}

pub fn parse_vslice_chart(json_bytes: &[u8], difficulty: &str) -> Result<ParsedChart, String> {
    let file: SongChartFile =
        serde_json::from_slice(json_bytes).map_err(|e| format!("Chart JSON error: {e}"))?;
    let speed = file
        .scroll_speed
        .get(difficulty)
        .or_else(|| file.scroll_speed.get("normal"))
        .copied()
        .unwrap_or(1.5)
        .max(0.5);

    let raw_notes = file
        .notes
        .get(difficulty)
        .or_else(|| file.notes.get("normal"))
        .or_else(|| file.notes.values().next())
        .cloned()
        .unwrap_or_default();

    let mut notes: Vec<Note> = raw_notes
        .into_iter()
        .map(|n| Note {
            time_ms: n.t,
            lane: n.d % 4,
            is_player: n.d < 4,
            sustain_ms: n.l.max(0.0),
            hit: false,
            missed: false,
            holding: false,
        })
        .collect();
    notes.sort_by(|a, b| a.time_ms.partial_cmp(&b.time_ms).unwrap_or(std::cmp::Ordering::Equal));

    let mut camera_focus_events = Vec::new();
    for ev in &file.events {
        if ev.e == "FocusCamera" {
            let target = if let Some(n) = ev.v.as_u64() {
                n as u8
            } else if let Some(obj) = ev.v.as_object() {
                obj.get("char").and_then(|c| c.as_u64()).unwrap_or(0) as u8
            } else {
                0
            };
            camera_focus_events.push((ev.t, target));
        }
    }

    Ok(ParsedChart {
        scroll_speed: speed,
        notes,
        camera_focus_events,
    })
}

#[derive(Debug, Clone, Deserialize)]
pub struct LevelData {
    #[serde(default)]
    pub name: String,
    #[serde(rename = "titleAsset", default)]
    pub title_asset: String,
    #[serde(default)]
    pub songs: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct ScoreTracker {
    pub score: i32,
    pub combo: u32,
    pub max_combo: u32,
    pub sick: u32,
    pub good: u32,
    pub bad: u32,
    pub shit: u32,
    pub miss: u32,
    pub health: f32,
    pub last_judgement: Option<(Judgement, f32)>, // (judgement, timer)
    weight_sum: f32,
    judged_count: u32,
}

impl ScoreTracker {
    pub fn new() -> Self {
        Self {
            health: HEALTH_START,
            ..Default::default()
        }
    }

    pub fn record(&mut self, j: Judgement, ms_timing: f64) {
        self.health = (self.health + j.health_delta()).clamp(HEALTH_MIN, HEALTH_MAX);
        self.weight_sum += j.accuracy_weight();
        self.judged_count += 1;
        match j {
            Judgement::Sick => {
                self.sick += 1;
                self.combo += 1;
                self.score += score_note_pbot1(ms_timing);
            }
            Judgement::Good => {
                self.good += 1;
                self.combo += 1;
                self.score += score_note_pbot1(ms_timing);
            }
            Judgement::Bad => {
                self.bad += 1;
                self.combo += 1;
                self.score += score_note_pbot1(ms_timing);
            }
            Judgement::Shit => {
                self.shit += 1;
                self.combo = 0;
                self.score += score_note_pbot1(ms_timing);
            }
            Judgement::Miss => {
                self.miss += 1;
                self.combo = 0;
                self.score += PBOT1_MISS_SCORE;
            }
        }
        if self.combo > self.max_combo {
            self.max_combo = self.combo;
        }
        self.last_judgement = Some((j, 0.75));
    }

    pub fn accuracy_pct(&self) -> f32 {
        if self.judged_count == 0 {
            100.0
        } else {
            (self.weight_sum / self.judged_count as f32) * 100.0
        }
    }

    pub fn tick(&mut self, dt: f32) {
        if let Some((_, t)) = &mut self.last_judgement {
            *t -= dt;
            if *t <= 0.0 {
                self.last_judgement = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pbot1_scoring_matches_upstream() {
        assert_eq!(score_note_pbot1(0.0), 500);
        assert_eq!(score_note_pbot1(4.9), 500);
        assert_eq!(score_note_pbot1(165.0), -100);
        assert!(score_note_pbot1(45.0) > score_note_pbot1(90.0));
        assert!(score_note_pbot1(90.0) > score_note_pbot1(135.0));
        assert_eq!(judge_note_pbot1(10.0), Judgement::Sick);
        assert_eq!(judge_note_pbot1(70.0), Judgement::Good);
        assert_eq!(judge_note_pbot1(120.0), Judgement::Bad);
        assert_eq!(judge_note_pbot1(150.0), Judgement::Shit);
        assert_eq!(judge_note_pbot1(180.0), Judgement::Miss);
    }

    #[test]
    fn parse_bopeebo_sample_chart() {
        let sample = br#"{
          "version": "2.0.0",
          "scrollSpeed": { "easy": 1.2, "normal": 1.3, "hard": 1.6 },
          "events": [{ "t": 0, "e": "FocusCamera", "v": 1 }],
          "notes": {
            "normal": [
              { "t": 0, "d": 6 },
              { "t": 600, "d": 7, "l": 525 },
              { "t": 2400, "d": 2 }
            ]
          }
        }"#;
        let parsed = parse_vslice_chart(sample, "normal").unwrap();
        assert!((parsed.scroll_speed - 1.3).abs() < 0.001);
        assert_eq!(parsed.notes.len(), 3);
        assert!(!parsed.notes[0].is_player);
        assert_eq!(parsed.notes[0].lane, 2);
        assert!(parsed.notes[2].is_player);
        assert_eq!(parsed.notes[2].lane, 2);
        assert_eq!(parsed.camera_focus_events, vec![(0.0, 1)]);
    }
}
