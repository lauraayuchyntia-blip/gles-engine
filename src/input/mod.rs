//! Multi-touch mobile controls (4-Lane Hitbox, Arrows Bottom, Virtual Buttons)
//! plus hardware keyboard / gamepad bindings.

use crate::core::constants::{DESIGN_HEIGHT, DESIGN_WIDTH, NUM_LANES};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TouchLayoutMode {
    Hitbox4Lane,
    ArrowsBottom,
    VirtualButtons,
}

impl Default for TouchLayoutMode {
    fn default() -> Self {
        Self::Hitbox4Lane
    }
}

impl TouchLayoutMode {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Hitbox4Lane => "4-LANE HITBOX",
            Self::ArrowsBottom => "ARROWS (BOTTOM)",
            Self::VirtualButtons => "VIRTUAL BUTTONS",
        }
    }

    pub fn next(&self) -> Self {
        match self {
            Self::Hitbox4Lane => Self::ArrowsBottom,
            Self::ArrowsBottom => Self::VirtualButtons,
            Self::VirtualButtons => Self::Hitbox4Lane,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TouchConfig {
    pub mode: TouchLayoutMode,
    pub scale: f32,
    pub opacity: f32,
    pub tint_hex_argb: String,
}

impl Default for TouchConfig {
    fn default() -> Self {
        Self {
            mode: TouchLayoutMode::Hitbox4Lane,
            scale: 1.0,
            opacity: 0.45,
            tint_hex_argb: "#731AC7F5".to_string(),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }
}

/// Shared exact button/hitbox geometry used identically by Options live preview and in-game overlay.
pub fn compute_touch_zones(cfg: &TouchConfig) -> [Rect; NUM_LANES] {
    match cfg.mode {
        TouchLayoutMode::Hitbox4Lane => {
            let lane_w = DESIGN_WIDTH / 4.0;
            [
                Rect { x: 0.0, y: 0.0, w: lane_w, h: DESIGN_HEIGHT },
                Rect { x: lane_w, y: 0.0, w: lane_w, h: DESIGN_HEIGHT },
                Rect { x: lane_w * 2.0, y: 0.0, w: lane_w, h: DESIGN_HEIGHT },
                Rect { x: lane_w * 3.0, y: 0.0, w: lane_w, h: DESIGN_HEIGHT },
            ]
        }
        TouchLayoutMode::ArrowsBottom => {
            let s = cfg.scale.clamp(0.65, 1.45);
            let btn = 128.0 * s;
            let gap = 22.0 * s;
            let total_w = btn * 4.0 + gap * 3.0;
            let start_x = (DESIGN_WIDTH - total_w) * 0.5;
            let y = DESIGN_HEIGHT - btn - 18.0;
            [
                Rect { x: start_x, y, w: btn, h: btn },
                Rect { x: start_x + (btn + gap), y, w: btn, h: btn },
                Rect { x: start_x + (btn + gap) * 2.0, y, w: btn, h: btn },
                Rect { x: start_x + (btn + gap) * 3.0, y, w: btn, h: btn },
            ]
        }
        TouchLayoutMode::VirtualButtons => {
            let s = cfg.scale.clamp(0.65, 1.45);
            let btn = 112.0 * s;
            let gap = 14.0 * s;
            let bottom_y = DESIGN_HEIGHT - btn - 28.0;
            [
                Rect { x: 34.0, y: bottom_y, w: btn, h: btn },
                Rect { x: 34.0 + btn + gap, y: bottom_y, w: btn, h: btn },
                Rect { x: DESIGN_WIDTH - 34.0 - btn * 2.0 - gap, y: bottom_y, w: btn, h: btn },
                Rect { x: DESIGN_WIDTH - 34.0 - btn, y: bottom_y, w: btn, h: btn },
            ]
        }
    }
}

#[derive(Debug, Default)]
pub struct InputState {
    pub lane_held: [bool; NUM_LANES],
    pub lane_just_pressed: [bool; NUM_LANES],
    pub lane_just_released: [bool; NUM_LANES],
    pub tap_events: Vec<(f32, f32)>,
    pub key_confirm: bool,
    pub key_back: bool,
    pub key_up: bool,
    pub key_down: bool,
    pub key_left: bool,
    pub key_right: bool,
    active_pointers: HashMap<i32, Option<usize>>,
    key_lanes: [bool; NUM_LANES],
    touch_lanes: [bool; NUM_LANES],
}

impl InputState {
    pub fn begin_frame(&mut self) {
        self.lane_just_pressed = [false; NUM_LANES];
        self.lane_just_released = [false; NUM_LANES];
        self.tap_events.clear();
        self.key_confirm = false;
        self.key_back = false;
        self.key_up = false;
        self.key_down = false;
        self.key_left = false;
        self.key_right = false;
    }

    pub fn on_touch_down(&mut self, pointer_id: i32, x: f32, y: f32, cfg: &TouchConfig) {
        self.tap_events.push((x, y));
        let zones = compute_touch_zones(cfg);
        let hit_lane = zones.iter().position(|r| r.contains(x, y));
        self.active_pointers.insert(pointer_id, hit_lane);
        self.recompute_touch_lanes();
    }

    pub fn on_touch_move(&mut self, pointer_id: i32, x: f32, y: f32, cfg: &TouchConfig) {
        let zones = compute_touch_zones(cfg);
        let hit_lane = zones.iter().position(|r| r.contains(x, y));
        if let Some(slot) = self.active_pointers.get_mut(&pointer_id) {
            *slot = hit_lane;
            self.recompute_touch_lanes();
        }
    }

    pub fn on_touch_up(&mut self, pointer_id: i32) {
        self.active_pointers.remove(&pointer_id);
        self.recompute_touch_lanes();
    }

    pub fn clear_pointers(&mut self) {
        self.active_pointers.clear();
        self.recompute_touch_lanes();
    }

    fn recompute_touch_lanes(&mut self) {
        let mut next = [false; NUM_LANES];
        for lane in self.active_pointers.values().flatten() {
            if *lane < NUM_LANES {
                next[*lane] = true;
            }
        }
        self.touch_lanes = next;
        self.sync_combined_lanes();
    }

    pub fn on_key_lane(&mut self, lane: usize, down: bool) {
        if lane < NUM_LANES {
            self.key_lanes[lane] = down;
            self.sync_combined_lanes();
        }
    }

    fn sync_combined_lanes(&mut self) {
        for i in 0..NUM_LANES {
            let now = self.touch_lanes[i] || self.key_lanes[i];
            if now && !self.lane_held[i] {
                self.lane_just_pressed[i] = true;
            } else if !now && self.lane_held[i] {
                self.lane_just_released[i] = true;
            }
            self.lane_held[i] = now;
        }
    }
}
