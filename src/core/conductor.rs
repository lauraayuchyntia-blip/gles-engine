//! Musical timing Conductor rewritten from FunkinCrew/Funkin (`source/funkin/Conductor.hx`).
//! Supports variable BPM and arbitrary time signatures via sorted `SongTimeChange` entries.

use crate::core::constants::{
    DEFAULT_BEATS_PER_MEASURE, DEFAULT_BPM, DEFAULT_TIME_SIGNATURE_DEN, MS_PER_SEC, SECS_PER_MIN,
    STEPS_PER_BEAT,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimeChange {
    /// Timestamp in milliseconds where this tempo/signature begins.
    #[serde(rename = "t")]
    pub time_stamp: f64,
    /// Optional precomputed beat time.
    #[serde(rename = "b", default)]
    pub beat_time: f64,
    /// Beats per minute at this change.
    #[serde(rename = "bpm")]
    pub bpm: f64,
    /// Time signature numerator (beats per measure).
    #[serde(rename = "n", default = "default_num")]
    pub time_sig_num: i32,
    /// Time signature denominator (note value per beat).
    #[serde(rename = "d", default = "default_den")]
    pub time_sig_den: i32,
}

fn default_num() -> i32 {
    DEFAULT_BEATS_PER_MEASURE
}
fn default_den() -> i32 {
    DEFAULT_TIME_SIGNATURE_DEN
}

impl Default for TimeChange {
    fn default() -> Self {
        Self {
            time_stamp: 0.0,
            beat_time: 0.0,
            bpm: DEFAULT_BPM,
            time_sig_num: DEFAULT_BEATS_PER_MEASURE,
            time_sig_den: DEFAULT_TIME_SIGNATURE_DEN,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ConductorTick {
    pub step_hit: bool,
    pub beat_hit: bool,
    pub measure_hit: bool,
}

#[derive(Debug, Clone)]
pub struct Conductor {
    pub time_changes: Vec<TimeChange>,
    pub song_position: f64,
    pub audio_offset_ms: f64,

    pub bpm: f64,
    pub time_sig_num: i32,
    pub time_sig_den: i32,

    pub current_step: i32,
    pub current_beat: i32,
    pub current_measure: i32,

    pub current_step_time: f64,
    pub current_beat_time: f64,
    pub current_measure_time: f64,
}

impl Default for Conductor {
    fn default() -> Self {
        let mut c = Self {
            time_changes: vec![TimeChange::default()],
            song_position: 0.0,
            audio_offset_ms: 0.0,
            bpm: DEFAULT_BPM,
            time_sig_num: DEFAULT_BEATS_PER_MEASURE,
            time_sig_den: DEFAULT_TIME_SIGNATURE_DEN,
            current_step: -1,
            current_beat: -1,
            current_measure: -1,
            current_step_time: 0.0,
            current_beat_time: 0.0,
            current_measure_time: 0.0,
        };
        c.recompute_beat_times();
        c
    }
}

impl Conductor {
    pub fn new(bpm: f64) -> Self {
        let mut c = Self::default();
        c.force_bpm(bpm);
        c
    }

    pub fn force_bpm(&mut self, bpm: f64) {
        let safe_bpm = if bpm > 1.0 { bpm } else { DEFAULT_BPM };
        self.time_changes = vec![TimeChange {
            time_stamp: 0.0,
            beat_time: 0.0,
            bpm: safe_bpm,
            time_sig_num: DEFAULT_BEATS_PER_MEASURE,
            time_sig_den: DEFAULT_TIME_SIGNATURE_DEN,
        }];
        self.bpm = safe_bpm;
        self.time_sig_num = DEFAULT_BEATS_PER_MEASURE;
        self.time_sig_den = DEFAULT_TIME_SIGNATURE_DEN;
        self.current_step = -1;
        self.current_beat = -1;
        self.current_measure = -1;
    }

    pub fn map_time_changes(&mut self, mut changes: Vec<TimeChange>) {
        if changes.is_empty() {
            changes.push(TimeChange::default());
        }
        changes.sort_by(|a, b| a.time_stamp.total_cmp(&b.time_stamp));
        self.time_changes = changes;
        self.recompute_beat_times();
        self.bpm = self.time_changes[0].bpm;
        self.time_sig_num = self.time_changes[0].time_sig_num.max(1);
        self.time_sig_den = self.time_changes[0].time_sig_den.max(1);
        self.current_step = -1;
        self.current_beat = -1;
        self.current_measure = -1;
    }

    fn recompute_beat_times(&mut self) {
        if self.time_changes.is_empty() {
            return;
        }
        self.time_changes[0].beat_time = 0.0;
        for i in 1..self.time_changes.len() {
            let prev = self.time_changes[i - 1].clone();
            let dt_ms = (self.time_changes[i].time_stamp - prev.time_stamp).max(0.0);
            let beat_len_ms = Self::beat_length_for(prev.bpm, prev.time_sig_den);
            self.time_changes[i].beat_time = prev.beat_time + dt_ms / beat_len_ms;
        }
    }

    pub fn beat_length_for(bpm: f64, time_sig_den: i32) -> f64 {
        let safe_bpm = if bpm > 1.0 { bpm } else { DEFAULT_BPM };
        let quarter_ms = (SECS_PER_MIN / safe_bpm) * MS_PER_SEC;
        let den_factor = 4.0 / (time_sig_den.max(1) as f64);
        quarter_ms * den_factor
    }

    pub fn beat_length_ms(&self) -> f64 {
        Self::beat_length_for(self.bpm, self.time_sig_den)
    }

    pub fn step_length_ms(&self) -> f64 {
        self.beat_length_ms() / (STEPS_PER_BEAT as f64)
    }

    pub fn measure_length_ms(&self) -> f64 {
        self.beat_length_ms() * (self.time_sig_num.max(1) as f64)
    }

    pub fn effective_position(&self) -> f64 {
        self.song_position + self.audio_offset_ms
    }

    pub fn update(&mut self, song_pos_ms: f64) -> ConductorTick {
        self.song_position = song_pos_ms;
        let pos = self.effective_position();

        let mut active = &self.time_changes[0];
        for tc in &self.time_changes {
            if pos >= tc.time_stamp {
                active = tc;
            } else {
                break;
            }
        }

        self.bpm = if active.bpm > 1.0 {
            active.bpm
        } else {
            DEFAULT_BPM
        };
        self.time_sig_num = active.time_sig_num.max(1);
        self.time_sig_den = active.time_sig_den.max(1);

        let beat_ms = Self::beat_length_for(self.bpm, self.time_sig_den);
        let beat_time = active.beat_time + (pos - active.time_stamp) / beat_ms;
        let step_time = beat_time * (STEPS_PER_BEAT as f64);
        let measure_time = beat_time / (self.time_sig_num as f64);

        let new_step = step_time.floor() as i32;
        let new_beat = beat_time.floor() as i32;
        let new_measure = measure_time.floor() as i32;

        let step_hit = new_step != self.current_step && new_step >= 0;
        let beat_hit = new_beat != self.current_beat && new_beat >= 0;
        let measure_hit = new_measure != self.current_measure && new_measure >= 0;

        self.current_step_time = step_time;
        self.current_beat_time = beat_time;
        self.current_measure_time = measure_time;

        self.current_step = new_step;
        self.current_beat = new_beat;
        self.current_measure = new_measure;

        ConductorTick {
            step_hit,
            beat_hit,
            measure_hit,
        }
    }
}
