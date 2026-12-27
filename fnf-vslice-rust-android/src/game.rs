use crate::assets::AssetStore;
use crate::atlas::SparrowAtlas;
use crate::renderer::{Color, DrawQueue, TexInfo, VIRTUAL_H, VIRTUAL_W};
use crate::vslice::{
    compute_rank, judge_note_pbot1, parse_vslice_chart, Judgement, ParsedChart, ScoreTracker,
    SongMetadata, PBOT1_MISS_THRESHOLD_MS,
};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Title,
    MainMenu,
    StoryMenu,
    Freeplay,
    Gameplay,
    Paused,
    Results,
    Options,
    Credits,
}

#[derive(Debug, Clone)]
pub enum GameAction {
    PlayMusic { rel_path: String, looped: bool },
    PlaySongStems { inst_path: String, voices_path: Option<String> },
    PlaySfx { rel_path: String },
    PauseAudio,
    ResumeAudio,
}

#[derive(Default)]
pub struct LoadedSprites {
    pub tex: HashMap<String, TexInfo>,
    pub atlases: HashMap<String, SparrowAtlas>,
}

impl LoadedSprites {
    pub fn get_tex(&self, key: &str) -> Option<TexInfo> {
        self.tex.get(key).copied()
    }
}

pub struct Game {
    pub screen: Screen,
    pub menu_music_path: String,
    pub time: f32,
    pub song_time_ms: f64,
    pub bpm: f64,
    pub selected_menu_idx: usize,
    pub selected_diff_idx: usize, // 0=easy, 1=normal, 2=hard
    pub selected_song_idx: usize,
    pub songs: Vec<String>,
    pub current_song: String,
    pub current_meta: Option<SongMetadata>,
    pub chart: Option<ParsedChart>,
    pub score: ScoreTracker,
    pub downscroll: bool,
    pub ghost_tapping: bool,
    pub scroll_speed_mult: f32,
    pub hitbox_alpha: f32,
    pub lane_pressed: [bool; 4],
    pub lane_flash: [f32; 4],
    pub opponent_sing_timer: [f32; 4],
    pub player_sing_timer: [f32; 4],
    pub countdown_timer: f32, // >0 while counting down 3..2..1..GO
    pub sprites: LoadedSprites,
    pub pending_actions: Vec<GameAction>,
    pub hscript: crate::hscript::HScriptEngine,
    pub cam_zoom_bonus: f32,
    pub last_beat: i32,
    pub status_banner: String,
}

const DIFFS: [&str; 3] = ["easy", "normal", "hard"];
const LANE_COLORS: [u32; 4] = [0xC24B99, 0x00FFFF, 0x12FA05, 0xF9393F];
const LANE_NAMES: [&str; 4] = ["LEFT", "DOWN", "UP", "RIGHT"];

impl Game {
    pub fn new(store: &AssetStore) -> Self {
        let songs = store.list_songs();
        Self {
            screen: Screen::Title,
            menu_music_path: "music/freakyMenu.ogg".to_string(),
            time: 0.0,
            song_time_ms: 0.0,
            bpm: 102.0,
            selected_menu_idx: 0,
            selected_diff_idx: 1, // normal
            selected_song_idx: 0,
            current_song: songs.first().cloned().unwrap_or_else(|| "bopeebo".into()),
            songs,
            current_meta: None,
            chart: None,
            score: ScoreTracker::new(),
            downscroll: false,
            ghost_tapping: true,
            scroll_speed_mult: 1.0,
            hitbox_alpha: 0.22,
            lane_pressed: [false; 4],
            lane_flash: [0.0; 4],
            opponent_sing_timer: [0.0; 4],
            player_sing_timer: [0.0; 4],
            countdown_timer: 0.0,
            sprites: LoadedSprites::default(),
            pending_actions: vec![GameAction::PlayMusic {
                rel_path: "music/freakyMenu.ogg".into(),
                looped: true,
            }],
            hscript: crate::hscript::HScriptEngine::new(),
            cam_zoom_bonus: 0.0,
            last_beat: -1,
            status_banner: String::new(),
        }
    }

    pub fn difficulty(&self) -> &'static str {
        DIFFS[self.selected_diff_idx.min(2)]
    }

    pub fn beat_pulse(&self) -> f32 {
        let beat_sec = 60.0 / self.bpm.max(40.0) as f32;
        let phase = (self.time % beat_sec) / beat_sec;
        (1.0 - phase).powf(3.0)
    }

    pub fn start_song(&mut self, store: &AssetStore, song_id: &str) {
        self.current_song = song_id.to_string();
        let meta_rel = format!("data/songs/{song_id}/{song_id}-metadata.json");
        self.current_meta = store
            .read_bytes(&meta_rel)
            .and_then(|b| serde_json::from_slice(&b).ok());
        self.bpm = self
            .current_meta
            .as_ref()
            .map(|m| m.initial_bpm())
            .unwrap_or(100.0);

        let chart_rel = format!("data/songs/{song_id}/{song_id}-chart.json");
        if let Some(bytes) = store.read_bytes(&chart_rel) {
            match parse_vslice_chart(&bytes, self.difficulty()) {
                Ok(parsed) => {
                    self.chart = Some(parsed);
                    self.status_banner.clear();
                }
                Err(e) => {
                    self.chart = None;
                    self.status_banner = e;
                }
            }
        } else {
            // Fallback playable mini-chart if user launches without bundled JSON
            self.chart = Some(ParsedChart {
                scroll_speed: 1.5,
                notes: (0..24)
                    .map(|i| crate::vslice::Note {
                        time_ms: 1500.0 + i as f64 * 500.0,
                        lane: (i % 4) as u8,
                        is_player: i % 8 >= 4,
                        sustain_ms: 0.0,
                        hit: false,
                        missed: false,
                        holding: false,
                    })
                    .collect(),
                camera_focus_events: vec![],
            });
            self.status_banner = "Chart fallback (bundle assets via CI)".into();
        }

        self.score = ScoreTracker::new();
        self.song_time_ms = 0.0;
        self.countdown_timer = 2.0;
        self.lane_pressed = [false; 4];
        self.hscript.clear();
        for (name, src) in store.mods.active_scripts() {
            self.hscript.load_source(name, &src);
        }
        let _ = self.hscript.call_all("onCreate", &[]);
        let _ = self.hscript.call_all("onSongStart", &[]);
        self.cam_zoom_bonus = 0.0;
        self.last_beat = -1;
        self.screen = Screen::Gameplay;
        self.pending_actions.push(GameAction::PlaySongStems {
            inst_path: format!("songs/{song_id}/Inst.ogg"),
            voices_path: Some(format!("songs/{song_id}/Voices-bf.ogg")),
        });
    }

    pub fn press_lane(&mut self, lane: usize) {
        if lane >= 4 || self.screen != Screen::Gameplay {
            return;
        }
        self.lane_pressed[lane] = true;
        self.lane_flash[lane] = 0.14;
        self.player_sing_timer[lane] = 0.35;

        let Some(chart) = self.chart.as_mut() else {
            return;
        };
        let mut best_idx: Option<usize> = None;
        let mut best_abs = PBOT1_MISS_THRESHOLD_MS + 1.0;
        for (i, n) in chart.notes.iter().enumerate() {
            if !n.is_player || n.hit || n.missed || n.lane as usize != lane {
                continue;
            }
            let diff = (n.time_ms - self.song_time_ms).abs();
            if diff <= PBOT1_MISS_THRESHOLD_MS && diff < best_abs {
                best_abs = diff;
                best_idx = Some(i);
            }
        }

        if let Some(idx) = best_idx {
            let n = &mut chart.notes[idx];
            let timing = n.time_ms - self.song_time_ms;
            n.hit = true;
            if n.sustain_ms > 0.0 {
                n.holding = true;
            }
            let j = judge_note_pbot1(timing);
            self.score.record(j, timing);
            let eff = self.hscript.call_all("onNoteHit", &[("lane", crate::hscript::ScriptVal::Num(lane as f64))]);
            self.cam_zoom_bonus += eff.camera_zoom_delta;
        } else if !self.ghost_tapping {
            self.score.record(Judgement::Miss, 200.0);
        }
    }

    pub fn release_lane(&mut self, lane: usize) {
        if lane < 4 {
            self.lane_pressed[lane] = false;
        }
    }

    pub fn handle_pointer_down(&mut self, store: &AssetStore, vx: f32, vy: f32) {
        match self.screen {
            Screen::Title => {
                self.screen = Screen::MainMenu;
                self.pending_actions.push(GameAction::PlaySfx {
                    rel_path: "sounds/confirmMenu.ogg".into(),
                });
            }
            Screen::MainMenu => {
                // Match authentic V-Slice main menu stack: Story Mode, Freeplay, Options, Credits
                if (320.0..=960.0).contains(&vx) {
                    if (130.0..=250.0).contains(&vy) {
                        self.selected_menu_idx = 0;
                        self.screen = Screen::StoryMenu;
                        self.sfx_confirm();
                    } else if (260.0..=380.0).contains(&vy) {
                        self.selected_menu_idx = 1;
                        self.screen = Screen::Freeplay;
                        self.sfx_confirm();
                    } else if (390.0..=510.0).contains(&vy) {
                        self.selected_menu_idx = 2;
                        self.screen = Screen::Options;
                        self.sfx_confirm();
                    } else if (520.0..=640.0).contains(&vy) {
                        self.selected_menu_idx = 3;
                        self.screen = Screen::Credits;
                        self.sfx_confirm();
                    }
                }
            }
            Screen::StoryMenu => {
                if vx < 140.0 && vy < 100.0 {
                    self.screen = Screen::MainMenu;
                    self.sfx_cancel();
                    return;
                }
                // Difficulty arrows on right panel
                if (860.0..=940.0).contains(&vx) && (490.0..=570.0).contains(&vy) {
                    self.selected_diff_idx = (self.selected_diff_idx + 2) % 3;
                    self.sfx_scroll();
                } else if (1160.0..=1250.0).contains(&vx) && (490.0..=570.0).contains(&vy) {
                    self.selected_diff_idx = (self.selected_diff_idx + 1) % 3;
                    self.sfx_scroll();
                } else if vy > 120.0 && vy < 460.0 {
                    let first = self.songs.first().cloned().unwrap_or_else(|| "bopeebo".into());
                    self.sfx_confirm();
                    self.start_song(store, &first);
                }
            }
            Screen::Freeplay => {
                if vx < 140.0 && vy < 100.0 {
                    self.screen = Screen::MainMenu;
                    self.sfx_cancel();
                    return;
                }
                if (900.0..=1240.0).contains(&vx) && vy > 560.0 {
                    self.selected_diff_idx = (self.selected_diff_idx + 1) % 3;
                    self.sfx_scroll();
                    return;
                }
                let row = ((vy - 120.0) / 86.0) as isize;
                if row >= 0 && (row as usize) < self.songs.len() {
                    self.selected_song_idx = row as usize;
                    let song = self.songs[self.selected_song_idx].clone();
                    self.sfx_confirm();
                    self.start_song(store, &song);
                }
            }
            Screen::Gameplay => {
                // Pause button top-right (authentic V-Slice mobile placement)
                if vx >= 1170.0 && vy <= 105.0 {
                    self.screen = Screen::Paused;
                    self.pending_actions.push(GameAction::PauseAudio);
                    return;
                }
                // 4-lane mobile hitbox across bottom screen
                let lane = ((vx / VIRTUAL_W) * 4.0).floor().clamp(0.0, 3.0) as usize;
                self.press_lane(lane);
            }
            Screen::Paused => {
                if (440.0..=840.0).contains(&vx) {
                    if (220.0..=300.0).contains(&vy) {
                        self.screen = Screen::Gameplay;
                        self.pending_actions.push(GameAction::ResumeAudio);
                    } else if (320.0..=400.0).contains(&vy) {
                        let s = self.current_song.clone();
                        self.start_song(store, &s);
                    } else if (420.0..=500.0).contains(&vy) {
                        self.screen = Screen::MainMenu;
                        self.pending_actions.push(GameAction::PlayMusic {
                            rel_path: self.menu_music_path.clone(),
                            looped: true,
                        });
                    }
                }
            }
            Screen::Results => {
                self.screen = Screen::MainMenu;
                self.pending_actions.push(GameAction::PlayMusic {
                    rel_path: self.menu_music_path.clone(),
                    looped: true,
                });
            }
            Screen::Options => {
                if vx < 140.0 && vy < 100.0 {
                    self.screen = Screen::MainMenu;
                    self.sfx_cancel();
                    return;
                }
                if (220.0..=1060.0).contains(&vx) {
                    if (180.0..=250.0).contains(&vy) {
                        self.downscroll = !self.downscroll;
                        self.sfx_scroll();
                    } else if (270.0..=340.0).contains(&vy) {
                        self.ghost_tapping = !self.ghost_tapping;
                        self.sfx_scroll();
                    } else if (360.0..=430.0).contains(&vy) {
                        self.scroll_speed_mult = if self.scroll_speed_mult >= 1.5 {
                            0.8
                        } else {
                            self.scroll_speed_mult + 0.1
                        };
                        self.sfx_scroll();
                    } else if (450.0..=520.0).contains(&vy) {
                        self.hitbox_alpha = if self.hitbox_alpha >= 0.4 {
                            0.1
                        } else {
                            self.hitbox_alpha + 0.1
                        };
                        self.sfx_scroll();
                    }
                }
            }
            Screen::Credits => {
                self.screen = Screen::MainMenu;
                self.sfx_cancel();
            }
        }
    }

    pub fn handle_pointer_up(&mut self, vx: f32) {
        if self.screen == Screen::Gameplay {
            let lane = ((vx / VIRTUAL_W) * 4.0).floor().clamp(0.0, 3.0) as usize;
            self.release_lane(lane);
        }
    }

    fn sfx_confirm(&mut self) {
        self.pending_actions.push(GameAction::PlaySfx {
            rel_path: "sounds/confirmMenu.ogg".into(),
        });
    }
    fn sfx_cancel(&mut self) {
        self.pending_actions.push(GameAction::PlaySfx {
            rel_path: "sounds/cancelMenu.ogg".into(),
        });
    }
    fn sfx_scroll(&mut self) {
        self.pending_actions.push(GameAction::PlaySfx {
            rel_path: "sounds/scrollMenu.ogg".into(),
        });
    }

    pub fn update(&mut self, dt: f32, audio_song_ms: Option<f64>) {
        self.time += dt;
        self.score.tick(dt);
        for i in 0..4 {
            self.lane_flash[i] = (self.lane_flash[i] - dt).max(0.0);
            self.opponent_sing_timer[i] = (self.opponent_sing_timer[i] - dt).max(0.0);
            self.player_sing_timer[i] = (self.player_sing_timer[i] - dt).max(0.0);
        }

        if self.screen != Screen::Gameplay {
            return;
        }
        if self.countdown_timer > 0.0 {
            self.countdown_timer = (self.countdown_timer - dt).max(0.0);
        }
        if let Some(ms) = audio_song_ms {
            if ms > 0.0 {
                self.song_time_ms = ms;
            } else {
                self.song_time_ms += dt as f64 * 1000.0;
            }
        } else {
            self.song_time_ms += dt as f64 * 1000.0;
        }

        self.cam_zoom_bonus *= (1.0 - dt * 5.0).max(0.0);
        let cur_beat = ((self.song_time_ms / 1000.0) * (self.bpm.max(40.0) / 60.0)) as i32;
        if cur_beat != self.last_beat && cur_beat >= 0 {
            self.last_beat = cur_beat;
            let eff = self.hscript.call_all("onBeatHit", &[("beat", crate::hscript::ScriptVal::Num(cur_beat as f64))]);
            self.cam_zoom_bonus += eff.camera_zoom_delta;
        }
        if let Some(chart) = self.chart.as_mut() {
            let now = self.song_time_ms;
            let mut all_done = !chart.notes.is_empty();
            for n in &mut chart.notes {
                if !n.is_player {
                    if !n.hit && n.time_ms <= now {
                        n.hit = true;
                        self.opponent_sing_timer[n.lane as usize] = 0.28;
                    }
                    continue;
                }
                if !n.hit && !n.missed {
                    all_done = false;
                    if now - n.time_ms > PBOT1_MISS_THRESHOLD_MS {
                        n.missed = true;
                        self.score.record(Judgement::Miss, now - n.time_ms);
                    }
                }
                if n.holding && now >= n.time_ms + n.sustain_ms {
                    n.holding = false;
                }
            }
            if all_done && now > chart.notes.last().map(|n| n.time_ms + 1500.0).unwrap_or(0.0) {
                self.screen = Screen::Results;
                self.pending_actions.push(GameAction::PauseAudio);
            }
        }
    }

    pub fn render(&self, q: &mut DrawQueue) {
        match self.screen {
            Screen::Title => self.render_title(q),
            Screen::MainMenu => self.render_main_menu(q),
            Screen::StoryMenu => self.render_story_menu(q),
            Screen::Freeplay => self.render_freeplay(q),
            Screen::Gameplay => self.render_gameplay(q),
            Screen::Paused => {
                self.render_gameplay(q);
                self.render_pause_overlay(q);
            }
            Screen::Results => self.render_results(q),
            Screen::Options => self.render_options(q),
            Screen::Credits => self.render_credits(q),
        }
    }

    fn render_bg_or_yellow(&self, q: &mut DrawQueue, key: &str, tint: Color) {
        if let Some(t) = self.sprites.get_tex(key) {
            q.sprite(t.id, 0.0, 0.0, VIRTUAL_W, VIRTUAL_H, tint);
        } else {
            q.rect(0.0, 0.0, VIRTUAL_W, VIRTUAL_H, Color::hex(0xFDE871, 1.0));
            // Subtle diagonal sketch stripes matching authentic FNF yellow background
            for i in 0..16 {
                q.rect(i as f32 * 90.0 - 40.0, 0.0, 26.0, VIRTUAL_H, Color::hex(0xE8C84A, 0.28));
            }
        }
    }

    fn render_title(&self, q: &mut DrawQueue) {
        q.clear(Color::BLACK);
        let pulse = 1.0 + self.beat_pulse() * 0.045;
        if let Some(a) = self.sprites.atlases.get("logoBumpin") {
            if let Some(f) = a.anim_frame("bump", self.time, 24.0, true) {
                let (u0, v0, u1, v1) = a.uv_rect(f);
                let w = 640.0 * pulse;
                let h = 420.0 * pulse;
                q.sprite_uv(a.tex_id, (VIRTUAL_W - w) * 0.5, 60.0, w, h, u0, v0, u1, v1, Color::WHITE, false);
            }
        } else {
            q.text("FRIDAY NIGHT", 340.0, 140.0, 8.0, Color::hex(0x38BDF8, 1.0));
            q.text("FUNKIN", 440.0, 230.0, 9.5, Color::hex(0xFDE047, 1.0));
            q.text("V-SLICE RUST", 450.0, 340.0, 5.0, Color::hex(0xF472B6, 1.0));
        }
        let blink = if ((self.time * 2.5) as i32) % 2 == 0 { 1.0 } else { 0.35 };
        q.text("TAP TO START", 440.0, 560.0, 5.5, Color::rgba(1.0, 1.0, 1.0, blink));
    }

    fn render_main_menu(&self, q: &mut DrawQueue) {
        q.clear(Color::hex(0xFDE871, 1.0));
        self.render_bg_or_yellow(q, "menuBG", Color::WHITE);

        let items = [
            ("menu_story_mode", "STORY MODE", 130.0),
            ("menu_freeplay", "FREEPLAY", 260.0),
            ("menu_options", "OPTIONS", 390.0),
            ("menu_credits", "CREDITS", 520.0),
        ];

        for (idx, (atlas_key, label, y)) in items.iter().enumerate() {
            let selected = idx == self.selected_menu_idx;
            if let Some(a) = self.sprites.atlases.get(*atlas_key) {
                let anim = if selected { "selected" } else { "idle" };
                if let Some(f) = a.anim_frame(anim, self.time, 24.0, true).or_else(|| a.frames.first()) {
                    let (u0, v0, u1, v1) = a.uv_rect(f);
                    let w = 520.0;
                    let h = 110.0;
                    q.sprite_uv(
                        a.tex_id,
                        (VIRTUAL_W - w) * 0.5,
                        *y,
                        w,
                        h,
                        u0,
                        v0,
                        u1,
                        v1,
                        Color::WHITE,
                        false,
                    );
                    continue;
                }
            }
            // Crisp outline-style button matching mobile FNF V-Slice look
            q.rect(350.0, *y + 8.0, 580.0, 92.0, Color::BLACK);
            let bg = if selected {
                Color::hex(0xFFFFFF, 1.0)
            } else {
                Color::hex(0x1E293B, 0.92)
            };
            let fg = if selected { Color::BLACK } else { Color::WHITE };
            q.rect(358.0, *y + 16.0, 564.0, 76.0, bg);
            let tx = 640.0 - (label.len() as f32 * 6.0 * 5.0) * 0.5;
            q.text(label, tx, *y + 36.0, 5.0, fg);
        }
        q.text("V0.8.7", 24.0, VIRTUAL_H - 36.0, 3.0, Color::BLACK);
    }

    fn render_story_menu(&self, q: &mut DrawQueue) {
        q.clear(Color::BLACK);
        // Top header strip
        q.rect(0.0, 0.0, VIRTUAL_W, 56.0, Color::BLACK);
        q.text("< BACK", 28.0, 16.0, 3.5, Color::WHITE);
        q.text("LEVEL SCORE: 0", 190.0, 16.0, 3.5, Color::WHITE);
        q.text("DADDY DEAREST", 880.0, 16.0, 3.5, Color::hex(0xE2E8F0, 1.0));

        // Authentic yellow Story Mode character band (matches Screenshot_20261227-022018.png)
        q.rect(0.0, 56.0, VIRTUAL_W, 384.0, Color::hex(0xF9CF51, 1.0));
        let props = [("dad", 160.0), ("bf", 510.0), ("gf", 860.0)];
        for (key, x) in props {
            if let Some(a) = self.sprites.atlases.get(key) {
                if let Some(f) = a.anim_frame("idle", self.time, 24.0, true).or_else(|| a.frames.first()) {
                    let (u0, v0, u1, v1) = a.uv_rect(f);
                    q.sprite_uv(a.tex_id, x, 80.0, 290.0, 330.0, u0, v0, u1, v1, Color::WHITE, false);
                }
            } else {
                q.rect(x + 40.0, 120.0, 200.0, 260.0, Color::rgba(0.0, 0.0, 0.0, 0.16));
                q.text(&key.to_uppercase(), x + 100.0, 235.0, 4.0, Color::BLACK);
            }
        }

        // Bottom panel: Tracks left, Week title center, Difficulty selector right
        q.rect(0.0, 440.0, VIRTUAL_W, 280.0, Color::BLACK);
        q.text("TRACKS", 90.0, 470.0, 4.0, Color::hex(0xE55777, 1.0));
        for (i, s) in self.songs.iter().take(3).enumerate() {
            q.text(&s.to_uppercase(), 90.0, 525.0 + i as f32 * 40.0, 3.8, Color::hex(0xE55777, 1.0));
        }

        if let Some(t) = self.sprites.get_tex("week1") {
            q.sprite(t.id, 430.0, 480.0, 380.0, 120.0, Color::WHITE);
        } else {
            q.text("WEEK 1", 495.0, 495.0, 7.0, Color::WHITE);
        }
        q.text("TAP BANNER TO PLAY", 455.0, 625.0, 3.0, Color::hex(0xFDE047, 1.0));

        // Difficulty selector
        let diff_tex = format!("diff_{}", self.difficulty());
        q.text("<", 890.0, 515.0, 6.0, Color::hex(0x38BDF8, 1.0));
        if let Some(t) = self.sprites.get_tex(&diff_tex) {
            q.sprite(t.id, 955.0, 495.0, 200.0, 80.0, Color::WHITE);
        } else {
            q.text(&self.difficulty().to_uppercase(), 965.0, 515.0, 5.2, Color::hex(0xFDE047, 1.0));
        }
        q.text(">", 1190.0, 515.0, 6.0, Color::hex(0x38BDF8, 1.0));
    }

    fn render_freeplay(&self, q: &mut DrawQueue) {
        self.render_bg_or_yellow(q, "menuDesat", Color::hex(0x334155, 1.0));
        q.rect(0.0, 0.0, VIRTUAL_W, 84.0, Color::rgba(0.0, 0.0, 0.0, 0.65));
        q.text("< BACK", 28.0, 28.0, 3.5, Color::WHITE);
        q.text("FREEPLAY", 520.0, 22.0, 5.0, Color::WHITE);

        for (i, song) in self.songs.iter().enumerate() {
            let y = 120.0 + i as f32 * 86.0;
            let sel = i == self.selected_song_idx;
            q.rect(
                80.0,
                y,
                1120.0,
                72.0,
                if sel {
                    Color::hex(0xFDE047, 0.95)
                } else {
                    Color::rgba(0.05, 0.08, 0.14, 0.85)
                },
            );
            let fg = if sel { Color::BLACK } else { Color::WHITE };
            q.text(&song.to_uppercase(), 160.0, y + 20.0, 4.5, fg);
            if let Some(icon) = self.sprites.get_tex("icon-dad") {
                q.sprite_uv(icon.id, 92.0, y + 8.0, 56.0, 56.0, 0.0, 0.0, 0.5, 1.0, Color::WHITE, false);
            }
        }
        q.rect(920.0, 580.0, 280.0, 72.0, Color::rgba(0.0, 0.0, 0.0, 0.78));
        q.text(&format!("DIFF: {}", self.difficulty().to_uppercase()), 946.0, 602.0, 3.6, Color::hex(0x38BDF8, 1.0));
    }

    fn render_gameplay(&self, q: &mut DrawQueue) {
        q.clear(Color::hex(0x1E1B2E, 1.0));
        // Authentic Week 1 stage layers (painter's order: back -> front -> curtains)
        if let Some(bg) = self.sprites.get_tex("stageback") {
            q.sprite(bg.id, 0.0, 0.0, VIRTUAL_W, VIRTUAL_H, Color::WHITE);
        } else {
            q.rect(0.0, 0.0, VIRTUAL_W, 500.0, Color::hex(0x3B2D54, 1.0));
        }
        if let Some(fr) = self.sprites.get_tex("stagefront") {
            q.sprite(fr.id, 0.0, 440.0, VIRTUAL_W, 280.0, Color::WHITE);
        } else {
            q.rect(0.0, 500.0, VIRTUAL_W, 220.0, Color::hex(0x6B4E3D, 1.0));
        }
        if let Some(curt) = self.sprites.get_tex("stagecurtains") {
            q.sprite(curt.id, 0.0, 0.0, VIRTUAL_W, VIRTUAL_H, Color::WHITE);
        }

        // Characters (Dad left, GF center back, BF right)
        let bop = self.beat_pulse() * 10.0;
        let opp_sing = self.opponent_sing_timer.iter().any(|&t| t > 0.0);
        let ply_sing = self.player_sing_timer.iter().any(|&t| t > 0.0);
        if let Some(a) = self.sprites.atlases.get("dad") {
            if let Some(f) = a.anim_frame("idle", self.time, 24.0, true).or_else(|| a.frames.first()) {
                let (u0, v0, u1, v1) = a.uv_rect(f);
                q.sprite_uv(a.tex_id, 130.0, 220.0 + if opp_sing { -14.0 } else { bop * 0.4 }, 280.0, 340.0, u0, v0, u1, v1, Color::WHITE, false);
            }
        }
        if let Some(a) = self.sprites.atlases.get("gf") {
            if let Some(f) = a.anim_frame("idle", self.time, 24.0, true).or_else(|| a.frames.first()) {
                let (u0, v0, u1, v1) = a.uv_rect(f);
                q.sprite_uv(a.tex_id, 500.0, 240.0 + bop * 0.3, 280.0, 290.0, u0, v0, u1, v1, Color::WHITE, false);
            }
        }
        if let Some(a) = self.sprites.atlases.get("bf") {
            if let Some(f) = a.anim_frame("idle", self.time, 24.0, true).or_else(|| a.frames.first()) {
                let (u0, v0, u1, v1) = a.uv_rect(f);
                q.sprite_uv(a.tex_id, 850.0, 250.0 + if ply_sing { -14.0 } else { bop * 0.4 }, 270.0, 310.0, u0, v0, u1, v1, Color::WHITE, false);
            }
        }

        // Strumline coordinates (opponent left, player right — landscape V-Slice layout!)
        let receptor_y = if self.downscroll { 560.0 } else { 72.0 };
        let opp_x0 = 96.0;
        let ply_x0 = 700.0;
        let lane_step = 112.0;
        let note_sz = 96.0;

        // Draw receptors
        for lane in 0..4 {
            let ox = opp_x0 + lane as f32 * lane_step;
            let px = ply_x0 + lane as f32 * lane_step;
            self.draw_note_quad(q, ox, receptor_y, note_sz, lane, true, false);
            self.draw_note_quad(q, px, receptor_y, note_sz, lane, true, self.lane_pressed[lane] || self.lane_flash[lane] > 0.0);
        }

        // Draw scrolling notes & sustains
        if let Some(chart) = &self.chart {
            let speed = 0.45 * chart.scroll_speed * self.scroll_speed_mult; // px per ms
            let dir = if self.downscroll { -1.0 } else { 1.0 };
            for n in &chart.notes {
                if n.hit && !n.holding {
                    continue;
                }
                let dt_ms = n.time_ms - self.song_time_ms;
                let y = receptor_y + dt_ms as f32 * speed * dir;
                if !(-160.0..=VIRTUAL_H + 160.0).contains(&y) {
                    continue;
                }
                let base_x = if n.is_player { ply_x0 } else { opp_x0 };
                let x = base_x + n.lane as f32 * lane_step;
                if n.sustain_ms > 0.0 {
                    let hold_h = n.sustain_ms as f32 * speed;
                    let hy = if self.downscroll { y - hold_h } else { y + note_sz * 0.5 };
                    q.rect(x + note_sz * 0.35, hy, note_sz * 0.3, hold_h, Color::hex(LANE_COLORS[n.lane as usize], 0.72));
                }
                if !n.missed {
                    self.draw_note_quad(q, x, y, note_sz, n.lane as usize, false, false);
                }
            }
        }

        // Mobile 4-lane translucent touch hitbox overlay at bottom
        for lane in 0..4 {
            let hx = lane as f32 * (VIRTUAL_W / 4.0);
            let a = if self.lane_pressed[lane] {
                self.hitbox_alpha + 0.25
            } else {
                self.hitbox_alpha * 0.45
            };
            q.rect(hx + 2.0, VIRTUAL_H - 120.0, VIRTUAL_W / 4.0 - 4.0, 118.0, Color::hex(LANE_COLORS[lane], a));
        }

        // Authentic V-Slice health bar & icons
        let hb_w = 600.0;
        let hb_h = 20.0;
        let hb_x = (VIRTUAL_W - hb_w) * 0.5;
        let hb_y = if self.downscroll { 46.0 } else { 616.0 };
        let hp_ratio = (self.score.health / 2.0).clamp(0.0, 1.0);
        // Opponent left (red), Player right (green)
        q.rect(hb_x - 4.0, hb_y - 4.0, hb_w + 8.0, hb_h + 8.0, Color::BLACK);
        q.rect(hb_x, hb_y, hb_w * (1.0 - hp_ratio), hb_h, Color::hex(0xFF0000, 1.0));
        q.rect(hb_x + hb_w * (1.0 - hp_ratio), hb_y, hb_w * hp_ratio, hb_h, Color::hex(0x66FF33, 1.0));

        let icon_x = hb_x + hb_w * (1.0 - hp_ratio);
        let icon_sz = 92.0 + self.beat_pulse() * 14.0;
        if let Some(t) = self.sprites.get_tex("icon-dad") {
            let u0 = if hp_ratio > 0.8 { 0.5 } else { 0.0 };
            q.sprite_uv(t.id, icon_x - icon_sz + 14.0, hb_y - icon_sz * 0.48, icon_sz, icon_sz, u0, 0.0, u0 + 0.5, 1.0, Color::WHITE, false);
        }
        if let Some(t) = self.sprites.get_tex("icon-bf") {
            let u0 = if hp_ratio < 0.2 { 0.5 } else { 0.0 };
            q.sprite_uv(t.id, icon_x - 14.0, hb_y - icon_sz * 0.48, icon_sz, icon_sz, u0, 0.0, u0 + 0.5, 1.0, Color::WHITE, true);
        }

        // HUD Score / Miss / Accuracy / Rank
        let acc = self.score.accuracy_pct();
        let hud = format!(
            "SCORE:{} MISS:{} ACC:{:.1}% RANK:{}",
            self.score.score,
            self.score.miss,
            acc,
            compute_rank(acc)
        );
        q.text(&hud, 355.0, hb_y + 34.0, 2.8, Color::WHITE);

        // Judgement popup
        if let Some((j, timer)) = self.score.last_judgement {
            let alpha = (timer / 0.75).clamp(0.0, 1.0);
            if let Some(t) = self.sprites.get_tex(j.as_str()) {
                q.sprite(t.id, 550.0, 270.0, 190.0, 82.0, Color::rgba(1.0, 1.0, 1.0, alpha));
            } else {
                q.text(&j.as_str().to_uppercase(), 560.0, 290.0, 6.0, Color::rgba(1.0, 0.92, 0.25, alpha));
            }
        }

        // Countdown popup
        if self.countdown_timer > 0.0 {
            let label = if self.countdown_timer > 1.33 {
                "ready"
            } else if self.countdown_timer > 0.66 {
                "set"
            } else {
                "go"
            };
            if let Some(t) = self.sprites.get_tex(label) {
                q.sprite(t.id, 470.0, 260.0, 340.0, 150.0, Color::WHITE);
            } else {
                q.text(&label.to_uppercase(), 540.0, 300.0, 8.0, Color::hex(0xFDE047, 1.0));
            }
        }

        // Pause button (top-right, authentic V-Slice mobile style)
        q.rect(1188.0, 22.0, 68.0, 68.0, Color::rgba(0.0, 0.0, 0.0, 0.55));
        q.rect(1206.0, 36.0, 12.0, 40.0, Color::WHITE);
        q.rect(1228.0, 36.0, 12.0, 40.0, Color::WHITE);
    }

    fn draw_note_quad(
        &self,
        q: &mut DrawQueue,
        x: f32,
        y: f32,
        sz: f32,
        lane: usize,
        is_receptor: bool,
        pressed: bool,
    ) {
        if let Some(a) = self.sprites.atlases.get("notes") {
            let prefix = if is_receptor {
                if pressed {
                    match lane {
                        0 => "left confirm",
                        1 => "down confirm",
                        2 => "up confirm",
                        _ => "right confirm",
                    }
                } else {
                    match lane {
                        0 => "arrowLEFT",
                        1 => "arrowDOWN",
                        2 => "arrowUP",
                        _ => "arrowRIGHT",
                    }
                }
            } else {
                match lane {
                    0 => "purple0",
                    1 => "blue0",
                    2 => "green0",
                    _ => "red0",
                }
            };
            if let Some(f) = a.first_frame_by_prefix(prefix) {
                let (u0, v0, u1, v1) = a.uv_rect(f);
                q.sprite_uv(a.tex_id, x, y, sz, sz, u0, v0, u1, v1, Color::WHITE, false);
                return;
            }
        }
        // Clean geometric arrow fallback if atlas not yet bundled
        let col = if is_receptor {
            if pressed {
                Color::hex(LANE_COLORS[lane], 0.95)
            } else {
                Color::rgba(0.75, 0.78, 0.85, 0.75)
            }
        } else {
            Color::hex(LANE_COLORS[lane], 1.0)
        };
        q.rect(x + 8.0, y + 8.0, sz - 16.0, sz - 16.0, Color::BLACK);
        q.rect(x + 12.0, y + 12.0, sz - 24.0, sz - 24.0, col);
        q.text(&LANE_NAMES[lane][..1], x + 36.0, y + 32.0, 4.0, Color::BLACK);
    }

    fn render_pause_overlay(&self, q: &mut DrawQueue) {
        q.rect(0.0, 0.0, VIRTUAL_W, VIRTUAL_H, Color::rgba(0.0, 0.0, 0.0, 0.72));
        q.text("PAUSED", 535.0, 120.0, 7.0, Color::WHITE);
        let btns = [("RESUME", 220.0), ("RESTART", 320.0), ("EXIT TO MENU", 420.0)];
        for (label, y) in btns {
            q.rect(440.0, y, 400.0, 76.0, Color::hex(0x1E293B, 1.0));
            q.rect(444.0, y + 4.0, 392.0, 68.0, Color::hex(0x38BDF8, 1.0));
            let tx = 640.0 - (label.len() as f32 * 6.0 * 3.8) * 0.5;
            q.text(label, tx, y + 24.0, 3.8, Color::BLACK);
        }
    }

    fn render_results(&self, q: &mut DrawQueue) {
        self.render_bg_or_yellow(q, "menuDesat", Color::hex(0x1E293B, 1.0));
        let acc = self.score.accuracy_pct();
        q.text("RESULTS", 500.0, 60.0, 6.5, Color::hex(0xFDE047, 1.0));
        q.text(&format!("SONG: {}", self.current_song.to_uppercase()), 180.0, 180.0, 4.5, Color::WHITE);
        q.text(&format!("SCORE: {}", self.score.score), 180.0, 250.0, 4.5, Color::WHITE);
        q.text(&format!("ACC: {:.2}%", acc), 180.0, 320.0, 4.5, Color::hex(0x22C55E, 1.0));
        q.text(&format!("RANK: {}", compute_rank(acc)), 180.0, 390.0, 5.5, Color::hex(0x38BDF8, 1.0));
        q.text(&format!("SICK:{} GOOD:{} BAD:{} SHIT:{} MISS:{}", self.score.sick, self.score.good, self.score.bad, self.score.shit, self.score.miss), 180.0, 480.0, 3.5, Color::WHITE);
        q.text("TAP TO CONTINUE", 460.0, 600.0, 4.2, Color::hex(0xFDE047, 1.0));
    }

    fn render_options(&self, q: &mut DrawQueue) {
        self.render_bg_or_yellow(q, "menuDesat", Color::hex(0x0F172A, 1.0));
        q.text("< BACK", 28.0, 28.0, 3.5, Color::WHITE);
        q.text("OPTIONS", 510.0, 48.0, 5.5, Color::hex(0xFDE047, 1.0));
        let rows = [
            (format!("DOWNSCROLL: {}", if self.downscroll { "ON" } else { "OFF" }), 180.0),
            (format!("GHOST TAPPING: {}", if self.ghost_tapping { "ON" } else { "OFF" }), 270.0),
            (format!("SCROLL SPEED: {:.1}X", self.scroll_speed_mult), 360.0),
            (format!("HITBOX OPACITY: {:.0}%", self.hitbox_alpha * 100.0), 450.0),
        ];
        for (txt, y) in rows {
            q.rect(220.0, y, 840.0, 66.0, Color::rgba(0.12, 0.16, 0.25, 0.92));
            q.text(&txt, 260.0, y + 20.0, 4.0, Color::WHITE);
        }
    }

    fn render_credits(&self, q: &mut DrawQueue) {
        self.render_bg_or_yellow(q, "menuDesat", Color::hex(0x0F172A, 1.0));
        q.text("CREDITS", 510.0, 90.0, 6.0, Color::hex(0xFDE047, 1.0));
        q.text("FUNKIN CREW - ORIGINAL FNF V-SLICE", 260.0, 240.0, 3.8, Color::WHITE);
        q.text("RUST GLES3 ENGINE - ANDROID 10 PORT", 260.0, 320.0, 3.8, Color::hex(0x38BDF8, 1.0));
        q.text("TAP ANYWHERE TO RETURN", 410.0, 560.0, 3.6, Color::hex(0x94A3B8, 1.0));
    }
}
