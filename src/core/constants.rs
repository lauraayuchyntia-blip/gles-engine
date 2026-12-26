//! Core gameplay constants mirrored from FunkinCrew/Funkin V-Slice (`source/funkin/util/Constants.hx`).

pub const ENGINE_NAME: &str = "GLES ENGINE";
pub const ENGINE_VERSION: &str = "1.0.0";
pub const TARGET_API_LABEL: &str = "OpenGL ES 3.0";

pub const DEFAULT_BPM: f64 = 100.0;
pub const SECS_PER_MIN: f64 = 60.0;
pub const MS_PER_SEC: f64 = 1000.0;
pub const STEPS_PER_BEAT: i32 = 4;
pub const DEFAULT_BEATS_PER_MEASURE: i32 = 4;
pub const DEFAULT_TIME_SIGNATURE_DEN: i32 = 4;

// Virtual design resolution (16:9 landscape, scales cleanly to any aspect ratio)
pub const DESIGN_WIDTH: f32 = 1280.0;
pub const DESIGN_HEIGHT: f32 = 720.0;

// PowerVR GE8320 safe texture dimension cap for warnings/downscaling
pub const MAX_RECOMMENDED_TEXTURE_PX: u32 = 1536;

// Health bounds (0.0 ..= 2.0, starts at 1.0)
pub const HEALTH_MAX: f32 = 2.0;
pub const HEALTH_STARTING: f32 = HEALTH_MAX / 2.0;
pub const HEALTH_MIN: f32 = 0.0;

pub const HEALTH_KILLER_BONUS: f32 = 2.0 / 100.0 * HEALTH_MAX;
pub const HEALTH_SICK_BONUS: f32 = 1.5 / 100.0 * HEALTH_MAX;
pub const HEALTH_GOOD_BONUS: f32 = 0.75 / 100.0 * HEALTH_MAX;
pub const HEALTH_BAD_BONUS: f32 = 0.0;
pub const HEALTH_SHIT_BONUS: f32 = -1.0 / 100.0 * HEALTH_MAX;
pub const HEALTH_HOLD_BONUS_PER_SECOND: f32 = 6.0 / 100.0 * HEALTH_MAX;
pub const HEALTH_MISS_PENALTY: f32 = -4.0 / 100.0 * HEALTH_MAX;
pub const HEALTH_GHOST_MISS_PENALTY: f32 = -4.0 / 100.0 * HEALTH_MAX;
pub const HEALTH_MINE_PENALTY: f32 = -15.0 / 100.0 * HEALTH_MAX;

// Score bonuses
pub const SCORE_GHOST_MISS_PENALTY: i32 = -10;
pub const SCORE_HOLD_BONUS_PER_SECOND: f32 = 250.0;

// Audio target (48 kHz stereo matches Android 10 MediaTek Helio A25 native rate)
pub const AUDIO_SAMPLE_RATE: u32 = 48_000;
pub const AUDIO_CHANNELS: usize = 2;

// Note directions: 0 = Left, 1 = Down, 2 = Up, 3 = Right
pub const NUM_LANES: usize = 4;

/// Calm unslop RGBA note colors inspired by FNF (Left=Purple, Down=Cyan/Blue, Up=Green, Right=Coral/Red)
pub const COLOR_NOTES: [[f32; 4]; NUM_LANES] = [
    [0.76, 0.29, 0.92, 1.0], // Left  (Purple)
    [0.00, 0.80, 0.98, 1.0], // Down  (Cyan)
    [0.14, 0.86, 0.42, 1.0], // Up    (Green)
    [0.98, 0.24, 0.36, 1.0], // Right (Red)
];

pub const COLOR_HEALTH_RED: [f32; 4] = [0.92, 0.24, 0.30, 1.0];
pub const COLOR_HEALTH_GREEN: [f32; 4] = [0.22, 0.86, 0.46, 1.0];

// Calm neutral dark UI palette with a single cyan accent
pub const UI_BG: [f32; 4] = [0.06, 0.07, 0.09, 1.0];
pub const UI_SURFACE: [f32; 4] = [0.10, 0.12, 0.16, 0.94];
pub const UI_SURFACE_ALT: [f32; 4] = [0.14, 0.17, 0.22, 0.96];
pub const UI_BORDER: [f32; 4] = [0.22, 0.26, 0.33, 0.85];
pub const UI_TEXT: [f32; 4] = [0.93, 0.95, 0.98, 1.0];
pub const UI_TEXT_MUTED: [f32; 4] = [0.60, 0.65, 0.74, 1.0];
pub const UI_ACCENT: [f32; 4] = [0.10, 0.78, 0.96, 1.0];
