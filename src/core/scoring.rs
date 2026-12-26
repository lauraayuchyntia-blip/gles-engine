//! Scoring & judgement engine rewritten from FunkinCrew/Funkin (`source/funkin/play/scoring/Scoring.hx`).
//! Supports PBOT1 (default V-Slice sigmoid), Week 7, and Legacy scoring systems.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScoringSystem {
    Pbot1,
    Week7,
    Legacy,
}

impl Default for ScoringSystem {
    fn default() -> Self {
        Self::Pbot1
    }
}

impl ScoringSystem {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Pbot1 => "PBOT1 (V-Slice)",
            Self::Week7 => "WEEK 7",
            Self::Legacy => "LEGACY",
        }
    }

    pub fn next(&self) -> Self {
        match self {
            Self::Pbot1 => Self::Week7,
            Self::Week7 => Self::Legacy,
            Self::Legacy => Self::Pbot1,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Judgement {
    Sick,
    Good,
    Bad,
    Shit,
    Miss,
}

impl Judgement {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Sick => "SICK!",
            Self::Good => "GOOD",
            Self::Bad => "BAD",
            Self::Shit => "SHIT",
            Self::Miss => "MISS",
        }
    }

    pub fn color(&self) -> [f32; 4] {
        match self {
            Self::Sick => [0.16, 0.88, 0.98, 1.0],
            Self::Good => [0.24, 0.88, 0.48, 1.0],
            Self::Bad => [0.96, 0.72, 0.22, 1.0],
            Self::Shit => [0.94, 0.42, 0.26, 1.0],
            Self::Miss => [0.92, 0.22, 0.30, 1.0],
        }
    }
}

// PBOT1 constants (Funkin V-Slice)
pub const PBOT1_MAX_SCORE: i32 = 500;
pub const PBOT1_SCORING_OFFSET: f64 = 54.99;
pub const PBOT1_SCORING_SLOPE: f64 = 0.080;
pub const PBOT1_MIN_SCORE: f64 = 9.0;
pub const PBOT1_MISS_SCORE: i32 = -100;
pub const PBOT1_PERFECT_THRESHOLD: f64 = 5.0;
pub const PBOT1_SICK_THRESHOLD: f64 = 45.0;
pub const PBOT1_GOOD_THRESHOLD: f64 = 90.0;
pub const PBOT1_BAD_THRESHOLD: f64 = 135.0;
pub const PBOT1_SHIT_THRESHOLD: f64 = 160.0;

// Legacy constants (10 frames at 60fps ~= 166.67ms)
pub const LEGACY_HIT_WINDOW: f64 = (10.0 / 60.0) * 1000.0;
pub const LEGACY_MISS_SCORE: i32 = -10;

pub fn hit_window_ms(system: ScoringSystem) -> f64 {
    match system {
        ScoringSystem::Pbot1 => PBOT1_SHIT_THRESHOLD,
        ScoringSystem::Week7 => 160.0,
        ScoringSystem::Legacy => LEGACY_HIT_WINDOW,
    }
}

pub fn score_note(ms_timing: f64, system: ScoringSystem) -> i32 {
    let abs_t = ms_timing.abs();
    match system {
        ScoringSystem::Pbot1 => {
            if abs_t > PBOT1_SHIT_THRESHOLD {
                PBOT1_MISS_SCORE
            } else if abs_t < PBOT1_PERFECT_THRESHOLD {
                PBOT1_MAX_SCORE
            } else {
                let factor = 1.0
                    - (1.0 / (1.0 + (-PBOT1_SCORING_SLOPE * (abs_t - PBOT1_SCORING_OFFSET)).exp()));
                (PBOT1_MAX_SCORE as f64 * factor + PBOT1_MIN_SCORE) as i32
            }
        }
        ScoringSystem::Week7 | ScoringSystem::Legacy => match judge_note(ms_timing, system) {
            Judgement::Sick => 350,
            Judgement::Good => 200,
            Judgement::Bad => 100,
            Judgement::Shit => 50,
            Judgement::Miss => LEGACY_MISS_SCORE,
        },
    }
}

pub fn judge_note(ms_timing: f64, system: ScoringSystem) -> Judgement {
    let abs_t = ms_timing.abs();
    match system {
        ScoringSystem::Pbot1 => {
            if abs_t <= PBOT1_SICK_THRESHOLD {
                Judgement::Sick
            } else if abs_t <= PBOT1_GOOD_THRESHOLD {
                Judgement::Good
            } else if abs_t <= PBOT1_BAD_THRESHOLD {
                Judgement::Bad
            } else if abs_t <= PBOT1_SHIT_THRESHOLD {
                Judgement::Shit
            } else {
                Judgement::Miss
            }
        }
        ScoringSystem::Week7 => {
            if abs_t <= 36.0 {
                Judgement::Sick
            } else if abs_t <= 88.0 {
                Judgement::Good
            } else if abs_t <= 128.0 {
                Judgement::Bad
            } else if abs_t <= 160.0 {
                Judgement::Shit
            } else {
                Judgement::Miss
            }
        }
        ScoringSystem::Legacy => {
            let ratio = abs_t / LEGACY_HIT_WINDOW;
            if ratio <= 0.2 {
                Judgement::Sick
            } else if ratio <= 0.75 {
                Judgement::Good
            } else if ratio <= 0.90 {
                Judgement::Bad
            } else if ratio <= 1.0 {
                Judgement::Shit
            } else {
                Judgement::Miss
            }
        }
    }
}

pub fn miss_score(system: ScoringSystem) -> i32 {
    match system {
        ScoringSystem::Pbot1 => PBOT1_MISS_SCORE,
        ScoringSystem::Week7 | ScoringSystem::Legacy => LEGACY_MISS_SCORE,
    }
}

#[derive(Debug, Clone, Default)]
pub struct ScoreTally {
    pub score: i32,
    pub combo: u32,
    pub max_combo: u32,
    pub sick: u32,
    pub good: u32,
    pub bad: u32,
    pub shit: u32,
    pub missed: u32,
    pub total_notes_judged: u32,
    pub weighted_hits: f64,
}

impl ScoreTally {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn record(&mut self, judgement: Judgement, delta_score: i32) {
        self.score += delta_score;
        self.total_notes_judged += 1;
        match judgement {
            Judgement::Sick => {
                self.sick += 1;
                self.combo += 1;
                self.weighted_hits += 1.0;
            }
            Judgement::Good => {
                self.good += 1;
                self.combo += 1;
                self.weighted_hits += 0.80;
            }
            Judgement::Bad => {
                self.bad += 1;
                self.combo += 1;
                self.weighted_hits += 0.50;
            }
            Judgement::Shit => {
                self.shit += 1;
                self.combo = 0;
                self.weighted_hits += 0.25;
            }
            Judgement::Miss => {
                self.missed += 1;
                self.combo = 0;
            }
        }
        if self.combo > self.max_combo {
            self.max_combo = self.combo;
        }
    }

    pub fn accuracy_percent(&self) -> f64 {
        if self.total_notes_judged == 0 {
            return 100.0;
        }
        (self.weighted_hits / self.total_notes_judged as f64) * 100.0
    }

    pub fn rank_letter(&self) -> &'static str {
        if self.total_notes_judged == 0 {
            return "-";
        }
        let acc = self.accuracy_percent();
        if self.missed == 0 && self.good == 0 && self.bad == 0 && self.shit == 0 {
            "P"
        } else if acc >= 90.0 {
            "E"
        } else if acc >= 80.0 {
            "G"
        } else if acc >= 60.0 {
            "S"
        } else {
            "L"
        }
    }
}
