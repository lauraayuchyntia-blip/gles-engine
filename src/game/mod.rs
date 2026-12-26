//! Full Gles Engine state machine rewritten from FunkinCrew/Funkin V-Slice.
//! Fully wired: SpriteManager (PNG + Sparrow XML), DialogueState (`dialogue.json`),
//! ScriptEngine (timed events / `.gscript`), ChartEditor (8-lane x 16-step touch grid),
//! and `freakyMenu.ogg` looping menu music.

pub mod chart_editor;

use crate::audio::{AudioEngine, SfxKind};
use crate::chart::LoadedSong;
use crate::core::conductor::Conductor;
use crate::core::constants::{
    COLOR_HEALTH_GREEN, COLOR_HEALTH_RED, COLOR_NOTES, DESIGN_HEIGHT, DESIGN_WIDTH,
    HEALTH_BAD_BONUS, HEALTH_GOOD_BONUS, HEALTH_HOLD_BONUS_PER_SECOND,
    HEALTH_MAX, HEALTH_MIN, HEALTH_MISS_PENALTY, HEALTH_SHIT_BONUS, HEALTH_SICK_BONUS,
    HEALTH_STARTING, NUM_LANES, SCORE_GHOST_MISS_PENALTY, SCORE_HOLD_BONUS_PER_SECOND,
    UI_ACCENT, UI_BG, UI_BORDER, UI_SURFACE, UI_SURFACE_ALT, UI_TEXT,
    UI_TEXT_MUTED,
};
use crate::core::scoring::{
    hit_window_ms, judge_note, miss_score, score_note, Judgement, ScoreTally,
};
use crate::cutscene::DialogueState;
use crate::game::chart_editor::{ChartEditorState, EDITOR_LANES, EDITOR_STEPS};
use crate::input::{compute_touch_zones, InputState, Rect, TouchLayoutMode};
use crate::modding::ModManager;
use crate::render::sprite_manager::SpriteManager;
use crate::render::BatchRenderer;
use crate::save::SaveData;
use crate::scripting::{ScriptAction, ScriptEngine};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreenState {
    Title,
    MainMenu,
    StoryMode,
    Freeplay,
    CharacterSelect,
    ChartEditor,
    Play,
    Result,
    Mods,
    Options,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OptionsTab {
    Prefs,
    Controls,
    Audio,
    Save,
}

#[derive(Debug, Clone)]
struct SplashParticle {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    life: f32,
    color: [f32; 4],
}

pub struct Game {
    pub state: ScreenState,
    pub paused: bool,
    pub save_path: PathBuf,
    pub save: SaveData,
    pub conductor: Conductor,
    pub mod_manager: ModManager,
    pub audio: AudioEngine,
    pub renderer: BatchRenderer,
    pub sprites: SpriteManager,
    pub scripts: ScriptEngine,
    pub dialogue: DialogueState,
    pub editor: ChartEditorState,
    pub input: InputState,

    // Menu music
    pub menu_music_path: Option<PathBuf>,
    menu_music_playing: bool,

    // Menu navigation
    pub menu_index: usize,
    pub song_index: usize,
    pub diff_index: usize,
    pub options_tab: OptionsTab,
    pub char_index: usize,
    pub stage_index: usize,

    // Story mode playlist
    pub story_active: bool,
    pub story_queue: Vec<usize>,
    pub story_total_score: i32,

    // Active gameplay state
    pub active_song: Option<LoadedSong>,
    pub script_scroll_speed: Option<f32>,
    pub tally: ScoreTally,
    pub health: f32,
    pub song_time_ms: f64,
    pub countdown_step: i32,
    pub last_judgement: Option<(Judgement, f32, i32)>,
    pub receptor_flash: [f32; NUM_LANES],
    pub player_pose: (i8, f32),
    pub opp_pose: (i8, f32),
    pub flashes: Vec<SplashParticle>,
    pub flash_alpha: f32,
    pub flash_color: [f32; 3],
    pub shake_intensity: f32,
    pub beat_bop: f32,
    pub elapsed_sec: f64,
    pub new_highscore: bool,
    pub reset_confirm_armed: bool,
    pub status_banner: Option<(String, f32)>,
}

const MENU_ITEMS: [&str; 6] = [
    "STORY MODE",
    "FREEPLAY",
    "CHARACTERS",
    "CHART EDITOR",
    "MODS",
    "OPTIONS",
];
const DIFFS: [&str; 3] = ["easy", "normal", "hard"];
const BUILTIN_CHARS: [(&str, [f32; 4]); 3] = [
    ("BF (CYAN)", [0.10, 0.78, 0.96, 1.0]),
    ("PICO (GREEN)", [0.22, 0.86, 0.46, 1.0]),
    ("NENE (CORAL)", [0.98, 0.30, 0.44, 1.0]),
];
const BUILTIN_STAGES: [(&str, [f32; 4]); 3] = [
    ("MAIN STAGE", [0.06, 0.07, 0.09, 1.0]),
    ("PHILLY NIGHT", [0.05, 0.08, 0.13, 1.0]),
    ("STUDIO DARK", [0.08, 0.07, 0.09, 1.0]),
];

impl Game {
    pub fn new(mod_paths: Vec<PathBuf>, save_path: PathBuf) -> Self {
        let save = SaveData::load(&save_path);
        let mut mod_manager = ModManager::new(mod_paths);
        for m in &mut mod_manager.mods {
            if let Some(&enabled) = save.mod_enabled.get(&m.manifest.id) {
                m.manifest.enabled = enabled;
            }
        }

        // Load bundled / mod Sparrow XML character atlases (PowerVR GE8320 safe)
        let mut sprites = SpriteManager::new();
        for m in &mod_manager.mods {
            if !m.manifest.enabled {
                continue;
            }
            let img_dir = m.root_dir.join("images");
            sprites.load_sparrow_pair("bf", &img_dir.join("bf.png"), &img_dir.join("bf.xml"));
            sprites.load_sparrow_pair("dad", &img_dir.join("dad.png"), &img_dir.join("dad.xml"));
            sprites.load_sparrow_pair("gf", &img_dir.join("gf.png"), &img_dir.join("gf.xml"));
            sprites.load_sparrow_pair("notes", &img_dir.join("notes.png"), &img_dir.join("notes.xml"));
            sprites.load_sparrow_pair("logoBumpin", &img_dir.join("logoBumpin.png"), &img_dir.join("logoBumpin.xml"));
            sprites.load_image("menuBG", &img_dir.join("menuBG.png"));
            sprites.load_image("menuDesat", &img_dir.join("menuDesat.png"));
            sprites.load_image("stageback", &img_dir.join("stageback.png"));
            sprites.load_image("stagefront", &img_dir.join("stagefront.png"));
            sprites.load_image("stagecurtains", &img_dir.join("stagecurtains.png"));
            sprites.load_image("healthBar", &img_dir.join("healthBar.png"));
            sprites.load_image("icon-bf", &img_dir.join("icon-bf.png"));
            sprites.load_image("icon-dad", &img_dir.join("icon-dad.png"));
            sprites.load_image("ready", &img_dir.join("ready.png"));
            sprites.load_image("set", &img_dir.join("set.png"));
            sprites.load_image("go", &img_dir.join("go.png"));
            sprites.load_image("sick", &img_dir.join("sick.png"));
            sprites.load_image("good", &img_dir.join("good.png"));
            sprites.load_image("bad", &img_dir.join("bad.png"));
            sprites.load_image("shit", &img_dir.join("shit.png"));
            sprites.load_image("week1", &img_dir.join("week1.png"));
            sprites.load_sparrow_pair("menu_story_mode", &img_dir.join("menu_story_mode.png"), &img_dir.join("menu_story_mode.xml"));
            sprites.load_sparrow_pair("menu_freeplay", &img_dir.join("menu_freeplay.png"), &img_dir.join("menu_freeplay.xml"));
            sprites.load_sparrow_pair("menu_options", &img_dir.join("menu_options.png"), &img_dir.join("menu_options.xml"));
            sprites.load_sparrow_pair("menu_credits", &img_dir.join("menu_credits.png"), &img_dir.join("menu_credits.xml"));
            sprites.load_sparrow_pair("story_bf", &img_dir.join("story_bf.png"), &img_dir.join("story_bf.xml"));
            sprites.load_sparrow_pair("story_dad", &img_dir.join("story_dad.png"), &img_dir.join("story_dad.xml"));
            sprites.load_sparrow_pair("story_gf", &img_dir.join("story_gf.png"), &img_dir.join("story_gf.xml"));
        }

        // Locate freakyMenu.ogg from bundled fnf_official or any enabled mod
        let mut menu_music_path: Option<PathBuf> = None;
        for m in &mod_manager.mods {
            if !m.manifest.enabled {
                continue;
            }
            for rel in ["music/freakyMenu.ogg", "music/freakyMenu/freakyMenu.ogg"] {
                let p = m.root_dir.join(rel);
                if p.exists() {
                    menu_music_path = Some(p);
                    break;
                }
            }
            if menu_music_path.is_some() {
                break;
            }
        }

        let audio = AudioEngine::new();
        audio.set_volumes(
            save.settings.master_volume,
            save.settings.inst_volume,
            save.settings.voices_volume,
        );

        let mut game = Self {
            state: ScreenState::Title,
            paused: false,
            save_path,
            save,
            conductor: Conductor::new(120.0),
            mod_manager,
            audio,
            renderer: BatchRenderer::new(),
            sprites,
            scripts: ScriptEngine::new(),
            dialogue: DialogueState::default(),
            editor: ChartEditorState::default(),
            input: InputState::default(),
            menu_music_path,
            menu_music_playing: false,
            menu_index: 0,
            song_index: 0,
            diff_index: 1,
            options_tab: OptionsTab::Prefs,
            char_index: 0,
            stage_index: 0,
            story_active: false,
            story_queue: Vec::new(),
            story_total_score: 0,
            active_song: None,
            script_scroll_speed: None,
            tally: ScoreTally::default(),
            health: HEALTH_STARTING,
            song_time_ms: 0.0,
            countdown_step: -1,
            last_judgement: None,
            receptor_flash: [0.0; NUM_LANES],
            player_pose: (-1, 0.0),
            opp_pose: (-1, 0.0),
            flashes: Vec::new(),
            flash_alpha: 0.0,
            flash_color: [0.92, 0.22, 0.30],
            shake_intensity: 0.0,
            beat_bop: 0.0,
            elapsed_sec: 0.0,
            new_highscore: false,
            reset_confirm_armed: false,
            status_banner: None,
        };
        game.ensure_menu_music();
        game
    }

    pub fn ensure_menu_music(&mut self) {
        if self.menu_music_playing {
            return;
        }
        if let Some(path) = self.menu_music_path.clone() {
            if self.audio.load_menu_music(&path) {
                self.menu_music_playing = true;
            }
        }
    }

    fn persist_save(&self) {
        self.save.save(&self.save_path);
    }

    fn banner(&mut self, msg: &str) {
        self.status_banner = Some((msg.to_string(), 1.6));
    }

    pub fn update(&mut self, dt_sec: f32) {
        let dt = dt_sec.clamp(0.0, 0.05);
        self.elapsed_sec += dt as f64;
        self.beat_bop = (self.beat_bop - dt * 4.5).max(0.0);
        self.flash_alpha = (self.flash_alpha - dt * 3.0).max(0.0);
        self.shake_intensity = (self.shake_intensity - dt * 24.0).max(0.0);

        if self.shake_intensity > 0.05 {
            self.renderer.shake_x = (self.elapsed_sec * 97.0).sin() as f32 * self.shake_intensity;
            self.renderer.shake_y = (self.elapsed_sec * 113.0).cos() as f32 * self.shake_intensity;
        } else {
            self.renderer.shake_x = 0.0;
            self.renderer.shake_y = 0.0;
        }

        for f in &mut self.receptor_flash {
            *f = (*f - dt * 5.5).max(0.0);
        }
        if self.player_pose.1 > 0.0 {
            self.player_pose.1 -= dt;
            if self.player_pose.1 <= 0.0 {
                self.player_pose.0 = -1;
            }
        }
        if self.opp_pose.1 > 0.0 {
            self.opp_pose.1 -= dt;
            if self.opp_pose.1 <= 0.0 {
                self.opp_pose.0 = -1;
            }
        }
        self.flashes.retain_mut(|p| {
            p.x += p.vx * dt;
            p.y += p.vy * dt;
            p.life -= dt * 2.4;
            p.life > 0.0
        });
        if let Some((_, ref mut t)) = self.status_banner {
            *t -= dt;
            if *t <= 0.0 {
                self.status_banner = None;
            }
        }
        if let Some((_, ref mut t, _)) = self.last_judgement {
            *t -= dt;
            if *t <= 0.0 {
                self.last_judgement = None;
            }
        }

        match self.state {
            ScreenState::Title => self.update_title(),
            ScreenState::MainMenu => self.update_main_menu(),
            ScreenState::StoryMode => self.update_story_mode(),
            ScreenState::Freeplay => self.update_freeplay(),
            ScreenState::CharacterSelect => self.update_char_select(),
            ScreenState::ChartEditor => self.update_chart_editor(),
            ScreenState::Play => self.update_play(dt),
            ScreenState::Result => self.update_result(),
            ScreenState::Mods => self.update_mods(),
            ScreenState::Options => self.update_options(),
        }

        self.renderer.camera_zoom = 1.0 + self.beat_bop * 0.022;
        self.input.begin_frame();
    }

    fn update_title(&mut self) {
        let tick = self.conductor.update(self.elapsed_sec * 1000.0);
        if tick.beat_hit {
            self.beat_bop = 1.0;
        }
        if self.input.key_confirm || !self.input.tap_events.is_empty() {
            self.audio.play_sfx(SfxKind::Confirm);
            self.state = ScreenState::MainMenu;
        }
    }

    fn update_main_menu(&mut self) {
        let tick = self.conductor.update(self.elapsed_sec * 1000.0);
        if tick.beat_hit {
            self.beat_bop = 0.5;
        }
        if self.input.key_up {
            self.menu_index = (self.menu_index + MENU_ITEMS.len() - 1) % MENU_ITEMS.len();
            self.audio.play_sfx(SfxKind::Scroll);
        }
        if self.input.key_down {
            self.menu_index = (self.menu_index + 1) % MENU_ITEMS.len();
            self.audio.play_sfx(SfxKind::Scroll);
        }
        if self.input.key_back {
            self.audio.play_sfx(SfxKind::Cancel);
            self.state = ScreenState::Title;
            return;
        }

        let mut activated: Option<usize> = None;
        if self.input.key_confirm {
            activated = Some(self.menu_index);
        }
        for (tx, ty) in self.input.tap_events.clone() {
            for i in 0..MENU_ITEMS.len() {
                if menu_button_rect(i).contains(tx, ty) {
                    self.menu_index = i;
                    activated = Some(i);
                }
            }
        }

        if let Some(idx) = activated {
            self.audio.play_sfx(SfxKind::Confirm);
            match idx {
                0 => self.state = ScreenState::StoryMode,
                1 => self.state = ScreenState::Freeplay,
                2 => self.state = ScreenState::CharacterSelect,
                3 => self.state = ScreenState::ChartEditor,
                4 => self.state = ScreenState::Mods,
                5 => self.state = ScreenState::Options,
                _ => {}
            }
        }
    }

    fn update_story_mode(&mut self) {
        if self.input.key_back {
            self.audio.play_sfx(SfxKind::Cancel);
            self.state = ScreenState::MainMenu;
            return;
        }
        for (tx, ty) in self.input.tap_events.clone() {
            if back_button_rect().contains(tx, ty) {
                self.audio.play_sfx(SfxKind::Cancel);
                self.state = ScreenState::MainMenu;
                return;
            }
            if (Rect { x: 60.0, y: 80.0, w: 1160.0, h: 560.0 }).contains(tx, ty) {
                self.audio.play_sfx(SfxKind::Confirm);
                self.story_active = true;
                self.story_total_score = 0;
                self.story_queue = (1..self.mod_manager.songs.len()).collect();
                self.start_song(0);
                return;
            }
        }
    }

    fn update_freeplay(&mut self) {
        let count = self.mod_manager.songs.len().max(1);
        if self.input.key_back {
            self.audio.play_sfx(SfxKind::Cancel);
            self.state = ScreenState::MainMenu;
            return;
        }
        if self.input.key_up {
            self.song_index = (self.song_index + count - 1) % count;
            self.audio.play_sfx(SfxKind::Scroll);
        }
        if self.input.key_down {
            self.song_index = (self.song_index + 1) % count;
            self.audio.play_sfx(SfxKind::Scroll);
        }
        if self.input.key_confirm {
            self.story_active = false;
            self.start_song(self.song_index);
            return;
        }

        for (tx, ty) in self.input.tap_events.clone() {
            if back_button_rect().contains(tx, ty) {
                self.audio.play_sfx(SfxKind::Cancel);
                self.state = ScreenState::MainMenu;
                return;
            }
            for d in 0..DIFFS.len() {
                let dr = Rect { x: 820.0 + d as f32 * 140.0, y: 24.0, w: 126.0, h: 44.0 };
                if dr.contains(tx, ty) {
                    self.diff_index = d;
                    self.audio.play_sfx(SfxKind::Scroll);
                    return;
                }
            }
            for i in 0..self.mod_manager.songs.len().min(6) {
                if list_row_rect(i).contains(tx, ty) {
                    self.song_index = i;
                    self.story_active = false;
                    self.start_song(i);
                    return;
                }
            }
        }
    }

    fn update_char_select(&mut self) {
        if self.input.key_back {
            self.audio.play_sfx(SfxKind::Cancel);
            self.state = ScreenState::MainMenu;
            return;
        }
        for (tx, ty) in self.input.tap_events.clone() {
            if back_button_rect().contains(tx, ty) {
                self.audio.play_sfx(SfxKind::Cancel);
                self.state = ScreenState::MainMenu;
                return;
            }
            for i in 0..BUILTIN_CHARS.len() {
                if (Rect { x: 70.0 + i as f32 * 386.0, y: 150.0, w: 356.0, h: 210.0 }).contains(tx, ty) {
                    self.char_index = i;
                    self.save.settings.selected_character = BUILTIN_CHARS[i].0.to_string();
                    self.persist_save();
                    self.audio.play_sfx(SfxKind::Confirm);
                    return;
                }
            }
            for i in 0..BUILTIN_STAGES.len() {
                if (Rect { x: 70.0 + i as f32 * 386.0, y: 440.0, w: 356.0, h: 170.0 }).contains(tx, ty) {
                    self.stage_index = i;
                    self.save.settings.selected_stage = BUILTIN_STAGES[i].0.to_string();
                    self.persist_save();
                    self.audio.play_sfx(SfxKind::Confirm);
                    return;
                }
            }
        }
    }

    fn update_chart_editor(&mut self) {
        if self.input.key_back {
            self.audio.play_sfx(SfxKind::Cancel);
            self.state = ScreenState::MainMenu;
            return;
        }
        let prev_btn = Rect { x: 60.0, y: 92.0, w: 160.0, h: 42.0 };
        let next_btn = Rect { x: 236.0, y: 92.0, w: 160.0, h: 42.0 };
        let hold_btn = Rect { x: 412.0, y: 92.0, w: 220.0, h: 42.0 };
        let save_btn = Rect { x: 1000.0, y: 92.0, w: 220.0, h: 42.0 };

        let grid_x = 120.0;
        let grid_y = 154.0;
        let cell_w = 130.0;
        let cell_h = 33.0;

        for (tx, ty) in self.input.tap_events.clone() {
            if back_button_rect().contains(tx, ty) {
                self.audio.play_sfx(SfxKind::Cancel);
                self.state = ScreenState::MainMenu;
                return;
            }
            if prev_btn.contains(tx, ty) {
                self.editor.section_index = self.editor.section_index.saturating_sub(1);
                self.audio.play_sfx(SfxKind::Scroll);
                return;
            }
            if next_btn.contains(tx, ty) {
                self.editor.section_index += 1;
                self.audio.play_sfx(SfxKind::Scroll);
                return;
            }
            if hold_btn.contains(tx, ty) {
                self.editor.default_hold_ms = if self.editor.default_hold_ms > 1.0 { 0.0 } else { 250.0 };
                self.audio.play_sfx(SfxKind::Scroll);
                return;
            }
            if save_btn.contains(tx, ty) {
                let base = self.save_path.parent().unwrap_or_else(|| std::path::Path::new("."));
                let out_path = base
                    .join("mods")
                    .join("custom_chart")
                    .join("songs")
                    .join(&self.editor.song_id)
                    .join("song.gles.json");
                let meta_path = base.join("mods").join("custom_chart").join("mod.gmod.json");
                if !meta_path.exists() {
                    if let Some(p) = meta_path.parent() {
                        let _ = std::fs::create_dir_all(p);
                    }
                    let _ = std::fs::write(
                        &meta_path,
                        r#"{"id":"custom_chart","name":"Custom Charts","author":"Player","version":"1.0.0","description":"Saved from Gles Chart Editor","priority":20,"enabled":true,"engine_api":"1.0"}"#,
                    );
                }
                match self.editor.save_to_gmod_json(&out_path) {
                    Ok(()) => {
                        self.mod_manager.rescan();
                        self.audio.play_sfx(SfxKind::Confirm);
                        self.banner("SAVED TO SONG.GLES.JSON");
                    }
                    Err(e) => {
                        self.banner(&format!("SAVE ERR: {e}"));
                    }
                }
                return;
            }

            if tx >= grid_x && tx < grid_x + cell_w * EDITOR_LANES as f32
                && ty >= grid_y && ty < grid_y + cell_h * EDITOR_STEPS as f32
            {
                let col = ((tx - grid_x) / cell_w) as usize;
                let step = ((ty - grid_y) / cell_h) as usize;
                self.editor.toggle_cell(col, step);
                self.audio.play_sfx(SfxKind::Scroll);
                return;
            }
        }
    }

    pub fn start_song(&mut self, index: usize) {
        let Some(mut song) = self.mod_manager.songs.get(index).cloned() else {
            return;
        };
        song.difficulty = DIFFS[self.diff_index].to_string();
        song.reset_runtime_state();
        self.conductor.audio_offset_ms = self.save.settings.audio_offset_ms as f64;
        self.conductor.map_time_changes(song.time_changes.clone());
        self.scripts.reset_for_song(song.events.len());
        self.script_scroll_speed = None;

        // Check for optional dialogue.json next to the song's audio file
        self.dialogue = song
            .inst_path
            .as_ref()
            .and_then(|p| p.parent())
            .and_then(DialogueState::load_for_song)
            .unwrap_or_default();

        self.audio.stop();
        self.menu_music_playing = false;
        self.audio.set_volumes(
            self.save.settings.master_volume,
            self.save.settings.inst_volume,
            self.save.settings.voices_volume,
        );
        self.audio.load_song_tracks(
            song.inst_path.as_deref(),
            song.voices_player_path.as_deref(),
            song.voices_opponent_path.as_deref(),
            song.initial_bpm(),
            song.duration_ms,
        );
        if !self.dialogue.active {
            self.audio.play();
        }

        self.tally.reset();
        self.health = HEALTH_STARTING;
        self.song_time_ms = 0.0;
        self.countdown_step = 3;
        self.last_judgement = None;
        self.flashes.clear();
        self.player_pose = (-1, 0.0);
        self.opp_pose = (-1, 0.0);
        self.new_highscore = false;
        self.paused = false;
        self.active_song = Some(song);
        self.state = ScreenState::Play;
    }

    fn spawn_splash(&mut self, x: f32, y: f32, color: [f32; 4]) {
        if !self.save.settings.note_splashes {
            return;
        }
        for i in 0..6 {
            let angle = (i as f32 / 6.0) * std::f32::consts::TAU + (self.elapsed_sec as f32);
            let spd = 140.0 + (i % 3) as f32 * 55.0;
            self.flashes.push(SplashParticle {
                x,
                y,
                vx: angle.cos() * spd,
                vy: angle.sin() * spd,
                life: 1.0,
                color,
            });
        }
    }

    fn update_play(&mut self, dt: f32) {
        let taps = self.input.tap_events.clone();

        // Active Dialogue cutscene before song begins
        if self.dialogue.active {
            self.dialogue.update(dt);
            let skip_btn = Rect { x: DESIGN_WIDTH - 134.0, y: 20.0, w: 112.0, h: 42.0 };
            if self.input.key_back {
                self.dialogue.skip();
                self.audio.play();
                return;
            }
            for &(tx, ty) in &taps {
                if skip_btn.contains(tx, ty) {
                    self.dialogue.skip();
                    self.audio.play();
                    return;
                }
                if self.dialogue.advance() {
                    self.audio.play();
                    return;
                }
                self.audio.play_sfx(SfxKind::Scroll);
            }
            if self.input.key_confirm && self.dialogue.advance() {
                self.audio.play();
            }
            return;
        }

        let pause_btn = Rect { x: DESIGN_WIDTH - 124.0, y: 18.0, w: 102.0, h: 42.0 };
        for &(tx, ty) in &taps {
            if !self.paused && pause_btn.contains(tx, ty) {
                self.paused = true;
                self.audio.pause();
                return;
            }
        }
        if self.input.key_back {
            self.paused = !self.paused;
            if self.paused { self.audio.pause(); } else { self.audio.play(); }
            return;
        }
        if self.paused {
            for (tx, ty) in taps {
                if (Rect { x: 460.0, y: 240.0, w: 360.0, h: 54.0 }).contains(tx, ty) {
                    self.paused = false;
                    self.audio.play();
                    return;
                }
                if (Rect { x: 460.0, y: 308.0, w: 360.0, h: 54.0 }).contains(tx, ty) {
                    self.start_song(self.song_index);
                    return;
                }
                if (Rect { x: 460.0, y: 376.0, w: 360.0, h: 54.0 }).contains(tx, ty) {
                    self.save.settings.downscroll = !self.save.settings.downscroll;
                    self.persist_save();
                    return;
                }
                if (Rect { x: 460.0, y: 444.0, w: 360.0, h: 54.0 }).contains(tx, ty) {
                    self.save.settings.botplay = !self.save.settings.botplay;
                    self.persist_save();
                    return;
                }
                if (Rect { x: 460.0, y: 512.0, w: 360.0, h: 54.0 }).contains(tx, ty) {
                    self.audio.stop();
                    self.paused = false;
                    self.story_active = false;
                    self.state = ScreenState::Freeplay;
                    self.ensure_menu_music();
                    return;
                }
            }
            return;
        }

        if self.audio.is_active() {
            let a_ms = self.audio.position_ms();
            if a_ms > self.song_time_ms {
                self.song_time_ms = a_ms;
            } else {
                self.song_time_ms += (dt as f64) * 1000.0;
            }
        } else {
            self.song_time_ms += (dt as f64) * 1000.0;
        }

        // Countdown 3-2-1-GO
        let next_cd = if self.song_time_ms < 450.0 {
            3
        } else if self.song_time_ms < 900.0 {
            2
        } else if self.song_time_ms < 1350.0 {
            1
        } else if self.song_time_ms < 1800.0 {
            0
        } else {
            -1
        };
        if next_cd != self.countdown_step {
            self.countdown_step = next_cd;
            match next_cd {
                3 => self.audio.play_sfx(SfxKind::Countdown3),
                2 => self.audio.play_sfx(SfxKind::Countdown2),
                1 => self.audio.play_sfx(SfxKind::Countdown1),
                0 => self.audio.play_sfx(SfxKind::CountdownGo),
                _ => {}
            }
        }

        let tick = self.conductor.update(self.song_time_ms);
        if tick.beat_hit {
            self.beat_bop = 0.85;
        }

        // Run ScriptEngine on timed song events
        if let Some(song) = &self.active_song {
            self.scripts.update_events(&song.events, self.song_time_ms);
        }
        for action in self.scripts.drain_actions() {
            match action {
                ScriptAction::CameraZoom { amount } => self.beat_bop = (self.beat_bop + amount * 8.0).min(2.0),
                ScriptAction::ShakeCamera { intensity } => self.shake_intensity = intensity.max(self.shake_intensity),
                ScriptAction::FlashScreen { r, g, b, alpha } => {
                    if self.save.settings.flashing_lights {
                        self.flash_color = [r, g, b];
                        self.flash_alpha = alpha.clamp(0.0, 0.85);
                    }
                }
                ScriptAction::SetScrollSpeed { speed } => self.script_scroll_speed = Some(speed),
                ScriptAction::ShowBanner { text } => self.banner(&text),
                ScriptAction::ChangeBpm { bpm } => self.conductor.bpm = bpm.max(20.0),
            }
        }

        let sys = self.save.settings.scoring_system;
        let window = hit_window_ms(sys);
        let botplay = self.save.settings.botplay;
        let ghost = self.save.settings.ghost_tapping;
        let downscroll = self.save.settings.downscroll;
        let receptor_y = if downscroll { 560.0 } else { 118.0 };
        let plr_start_x = 772.0;
        let lane_step = 104.0;
        let song_t = self.conductor.effective_position();

        let mut pending_splashes = Vec::new();
        let mut song_finished = false;
        let mut missed_any = false;

        if let Some(song) = self.active_song.as_mut() {
            for n in &mut song.notes {
                if !n.is_player && !n.hit && song_t >= n.time_ms {
                    n.hit = true;
                    self.opp_pose = (n.lane as i8, 0.28);
                }
            }

            if botplay {
                for n in &mut song.notes {
                    if n.is_player && !n.hit && song_t >= n.time_ms {
                        n.hit = true;
                        let lane = (n.lane as usize).min(NUM_LANES - 1);
                        self.receptor_flash[lane] = 1.0;
                        self.player_pose = (lane as i8, 0.28);
                        self.audio.set_player_voice_muted(false);
                        pending_splashes.push((plr_start_x + lane as f32 * lane_step, receptor_y, COLOR_NOTES[lane]));
                        self.tally.record(Judgement::Sick, score_note(0.0, sys));
                        self.health = (self.health + HEALTH_SICK_BONUS).clamp(HEALTH_MIN, HEALTH_MAX);
                        self.last_judgement = Some((Judgement::Sick, 0.55, 0));
                        if n.length_ms > 0.0 {
                            n.holding = true;
                        }
                    }
                }
            } else {
                for lane in 0..NUM_LANES {
                    if self.input.lane_just_pressed[lane] {
                        self.receptor_flash[lane] = 1.0;
                        let mut best_idx: Option<usize> = None;
                        let mut best_abs = f64::MAX;
                        for (i, n) in song.notes.iter().enumerate() {
                            if !n.is_player || n.hit || n.missed || n.lane as usize != lane {
                                continue;
                            }
                            let diff = (song_t - n.time_ms).abs();
                            if diff <= window && diff < best_abs {
                                best_abs = diff;
                                best_idx = Some(i);
                            }
                        }
                        if let Some(i) = best_idx {
                            let n = &mut song.notes[i];
                            let diff_ms = song_t - n.time_ms;
                            let j = judge_note(diff_ms, sys);
                            let pts = score_note(diff_ms, sys);
                            n.hit = true;
                            if n.length_ms > 0.0 {
                                n.holding = true;
                            }
                            self.player_pose = (lane as i8, 0.28);
                            self.audio.set_player_voice_muted(false);
                            if j == Judgement::Sick {
                                pending_splashes.push((plr_start_x + lane as f32 * lane_step, receptor_y, COLOR_NOTES[lane]));
                            }
                            self.tally.record(j, pts);
                            let dh = match j {
                                Judgement::Sick => HEALTH_SICK_BONUS,
                                Judgement::Good => HEALTH_GOOD_BONUS,
                                Judgement::Bad => HEALTH_BAD_BONUS,
                                Judgement::Shit => HEALTH_SHIT_BONUS,
                                Judgement::Miss => HEALTH_MISS_PENALTY,
                            };
                            self.health = (self.health + dh).clamp(HEALTH_MIN, HEALTH_MAX);
                            self.last_judgement = Some((j, 0.60, diff_ms as i32));
                        } else if !ghost {
                            self.tally.score += SCORE_GHOST_MISS_PENALTY;
                            self.health = (self.health + HEALTH_MISS_PENALTY).clamp(HEALTH_MIN, HEALTH_MAX);
                            missed_any = true;
                        }
                    }
                }
            }

            for n in &mut song.notes {
                if !n.is_player {
                    continue;
                }
                if n.holding && n.length_ms > 0.0 {
                    let lane = (n.lane as usize).min(NUM_LANES - 1);
                    if botplay || self.input.lane_held[lane] {
                        n.hold_progress_ms = (n.hold_progress_ms + (dt as f64) * 1000.0).min(n.length_ms);
                        self.health = (self.health + HEALTH_HOLD_BONUS_PER_SECOND * dt).clamp(HEALTH_MIN, HEALTH_MAX);
                        self.tally.score += (SCORE_HOLD_BONUS_PER_SECOND * dt) as i32;
                        if n.hold_progress_ms >= n.length_ms {
                            n.holding = false;
                        }
                    } else {
                        n.holding = false;
                    }
                }
                if !n.hit && !n.missed && song_t - n.time_ms > window {
                    n.missed = true;
                    missed_any = true;
                    self.tally.record(Judgement::Miss, miss_score(sys));
                    self.health = (self.health + HEALTH_MISS_PENALTY).clamp(HEALTH_MIN, HEALTH_MAX);
                    self.last_judgement = Some((Judgement::Miss, 0.55, window as i32));
                }
            }

            if self.song_time_ms >= song.duration_ms {
                song_finished = true;
            }
        }

        if missed_any {
            self.audio.set_player_voice_muted(true);
            self.audio.play_sfx(SfxKind::Miss);
            if self.save.settings.flashing_lights {
                self.flash_color = [0.92, 0.22, 0.30];
                self.flash_alpha = 0.25;
            }
        }
        for (sx, sy, col) in pending_splashes {
            self.spawn_splash(sx, sy, col);
        }

        if song_finished {
            self.audio.stop();
            if let Some(song) = &self.active_song {
                self.new_highscore = self.save.record_score(
                    &song.id,
                    &song.difficulty,
                    self.tally.score,
                    self.tally.accuracy_percent(),
                    self.tally.rank_letter(),
                    self.tally.max_combo,
                );
                self.persist_save();
            }
            if self.story_active && !self.story_queue.is_empty() {
                self.story_total_score += self.tally.score;
                let next_idx = self.story_queue.remove(0);
                self.start_song(next_idx);
            } else {
                self.story_active = false;
                self.state = ScreenState::Result;
                self.ensure_menu_music();
            }
        }
    }

    fn update_result(&mut self) {
        if self.input.key_confirm || self.input.key_back {
            self.state = ScreenState::Freeplay;
            return;
        }
        for (tx, ty) in self.input.tap_events.clone() {
            if (Rect { x: 410.0, y: 540.0, w: 220.0, h: 58.0 }).contains(tx, ty) {
                self.start_song(self.song_index);
                return;
            }
            if (Rect { x: 650.0, y: 540.0, w: 220.0, h: 58.0 }).contains(tx, ty) {
                self.state = ScreenState::Freeplay;
                return;
            }
        }
    }

    fn update_mods(&mut self) {
        if self.input.key_back {
            self.state = ScreenState::MainMenu;
            return;
        }
        let rescan = Rect { x: DESIGN_WIDTH - 220.0, y: 24.0, w: 186.0, h: 46.0 };
        for (tx, ty) in self.input.tap_events.clone() {
            if back_button_rect().contains(tx, ty) {
                self.state = ScreenState::MainMenu;
                return;
            }
            if rescan.contains(tx, ty) {
                self.mod_manager.rescan();
                self.banner("MODS RESCANNED");
                return;
            }
            for i in 0..self.mod_manager.mods.len().min(6) {
                if list_row_rect(i).contains(tx, ty) {
                    self.mod_manager.toggle_mod(i);
                    let id = self.mod_manager.mods[i].manifest.id.clone();
                    let en = self.mod_manager.mods[i].manifest.enabled;
                    self.save.mod_enabled.insert(id, en);
                    self.persist_save();
                    self.audio.play_sfx(SfxKind::Scroll);
                    return;
                }
            }
        }
    }

    fn update_options(&mut self) {
        if self.input.key_back {
            self.audio.play_sfx(SfxKind::Cancel);
            self.state = ScreenState::MainMenu;
            return;
        }
        let tabs = [OptionsTab::Prefs, OptionsTab::Controls, OptionsTab::Audio, OptionsTab::Save];
        for (tx, ty) in self.input.tap_events.clone() {
            if back_button_rect().contains(tx, ty) {
                self.audio.play_sfx(SfxKind::Cancel);
                self.state = ScreenState::MainMenu;
                return;
            }
            for (i, tab) in tabs.iter().enumerate() {
                if option_tab_rect(i).contains(tx, ty) {
                    self.options_tab = *tab;
                    self.reset_confirm_armed = false;
                    self.audio.play_sfx(SfxKind::Scroll);
                    return;
                }
            }

            let mut changed = false;
            match self.options_tab {
                OptionsTab::Prefs => {
                    for i in 0..7 {
                        if option_row_rect(i).contains(tx, ty) {
                            match i {
                                0 => self.save.settings.downscroll = !self.save.settings.downscroll,
                                1 => self.save.settings.ghost_tapping = !self.save.settings.ghost_tapping,
                                2 => self.save.settings.botplay = !self.save.settings.botplay,
                                3 => self.save.settings.flashing_lights = !self.save.settings.flashing_lights,
                                4 => self.save.settings.note_splashes = !self.save.settings.note_splashes,
                                5 => self.save.settings.auto_pause = !self.save.settings.auto_pause,
                                6 => self.save.settings.naughtyness = !self.save.settings.naughtyness,
                                _ => {}
                            }
                            changed = true;
                        }
                    }
                }
                OptionsTab::Controls => {
                    for i in 0..4 {
                        if option_row_rect(i).contains(tx, ty) {
                            match i {
                                0 => self.save.settings.touch.mode = self.save.settings.touch.mode.next(),
                                1 => {
                                    self.save.settings.touch.scale = if self.save.settings.touch.scale >= 1.35 {
                                        0.75
                                    } else {
                                        (self.save.settings.touch.scale + 0.15).min(1.40)
                                    };
                                }
                                2 => {
                                    self.save.settings.touch.opacity = if self.save.settings.touch.opacity >= 0.85 {
                                        0.25
                                    } else {
                                        (self.save.settings.touch.opacity + 0.15).min(0.90)
                                    };
                                }
                                3 => {
                                    self.save.settings.framerate_cap = match self.save.settings.framerate_cap {
                                        60 => 90,
                                        90 => 120,
                                        120 => 0,
                                        _ => 60,
                                    };
                                }
                                _ => {}
                            }
                            changed = true;
                        }
                    }
                }
                OptionsTab::Audio => {
                    for i in 0..6 {
                        if option_row_rect(i).contains(tx, ty) {
                            match i {
                                0 => self.save.settings.scoring_system = self.save.settings.scoring_system.next(),
                                1 => {
                                    self.save.settings.scroll_speed_override = match self.save.settings.scroll_speed_override as i32 {
                                        0 => 2.0,
                                        2 => 2.5,
                                        _ => if self.save.settings.scroll_speed_override < 3.4 { 3.5 } else { 0.0 },
                                    };
                                }
                                2 => {
                                    self.save.settings.audio_offset_ms = match self.save.settings.audio_offset_ms {
                                        -25 => 0,
                                        0 => 25,
                                        25 => 50,
                                        50 => -50,
                                        _ => -25,
                                    };
                                }
                                3 => self.save.settings.master_volume = step_vol(self.save.settings.master_volume),
                                4 => self.save.settings.inst_volume = step_vol(self.save.settings.inst_volume),
                                5 => self.save.settings.voices_volume = step_vol(self.save.settings.voices_volume),
                                _ => {}
                            }
                            self.audio.set_volumes(
                                self.save.settings.master_volume,
                                self.save.settings.inst_volume,
                                self.save.settings.voices_volume,
                            );
                            changed = true;
                        }
                    }
                }
                OptionsTab::Save => {
                    if option_row_rect(0).contains(tx, ty) {
                        if self.reset_confirm_armed {
                            self.save.reset_all();
                            self.reset_confirm_armed = false;
                            self.banner("SAVE DATA RESET");
                            changed = true;
                        } else {
                            self.reset_confirm_armed = true;
                            self.banner("TAP AGAIN TO CONFIRM RESET");
                        }
                    }
                }
            }
            if changed {
                self.persist_save();
                self.audio.play_sfx(SfxKind::Scroll);
            }
        }
    }

    pub fn render(&mut self) {
        let stage_bg = BUILTIN_STAGES[self.stage_index % BUILTIN_STAGES.len()].1;
        self.renderer.begin(if self.state == ScreenState::Play { stage_bg } else { UI_BG });
        match self.state {
            ScreenState::Title => self.render_title(),
            ScreenState::MainMenu => self.render_main_menu(),
            ScreenState::StoryMode => self.render_story_mode(),
            ScreenState::Freeplay => self.render_freeplay(),
            ScreenState::CharacterSelect => self.render_char_select(),
            ScreenState::ChartEditor => self.render_chart_editor(),
            ScreenState::Play => self.render_play(),
            ScreenState::Result => self.render_result(),
            ScreenState::Mods => self.render_mods(),
            ScreenState::Options => self.render_options(),
        }
        if let Some((msg, _)) = &self.status_banner {
            self.renderer.draw_rect(380.0, 20.0, 520.0, 42.0, UI_SURFACE_ALT);
            self.renderer.draw_rect_outline(380.0, 20.0, 520.0, 42.0, 2.0, UI_ACCENT);
            self.renderer.draw_text_centered(msg, DESIGN_WIDTH * 0.5, 32.0, 2.4, UI_TEXT);
        }
    }

    fn render_character_or_sprite(&mut self, key: &str, cx: f32, base_y: f32, accent: [f32; 4], pose: i8) {
        let prefix = match pose {
            0 => if key == "bf" { "BF NOTE LEFT" } else { "Dad Sing Note LEFT" },
            1 => if key == "bf" { "BF NOTE DOWN" } else { "Dad Sing Note DOWN" },
            2 => if key == "bf" { "BF NOTE UP" } else { "Dad Sing Note UP" },
            3 => if key == "bf" { "BF NOTE RIGHT" } else { "Dad Sing Note RIGHT" },
            _ => match key {
                "bf" => "BF idle dance",
                "gf" => "GF Dancing Beat",
                _ => "Dad idle dance",
            },
        };
        if let Some(sheet) = self.sprites.sheets.get(key) {
            if let Some(frame) = sheet.atlas.frame_for_anim(prefix, self.elapsed_sec, 12.0, true) {
                let u0 = frame.x as f32 / sheet.tex_width.max(1) as f32;
                let v0 = frame.y as f32 / sheet.tex_height.max(1) as f32;
                let u1 = (frame.x + frame.w) as f32 / sheet.tex_width.max(1) as f32;
                let v1 = (frame.y + frame.h) as f32 / sheet.tex_height.max(1) as f32;
                let draw_h = if key == "gf" { 300.0 } else { 320.0 };
                let draw_w = draw_h * (frame.w.max(1) as f32 / frame.h.max(1) as f32);
                self.renderer.draw_textured_quad(
                    sheet.tex_id,
                    cx - draw_w * 0.5,
                    base_y - draw_h,
                    draw_w,
                    draw_h,
                    u0,
                    v0,
                    u1,
                    v1,
                    [1.0, 1.0, 1.0, 1.0],
                );
                return;
            }
            if let Some(frame) = sheet.atlas.frames.first() {
                let u0 = frame.x as f32 / sheet.tex_width.max(1) as f32;
                let v0 = frame.y as f32 / sheet.tex_height.max(1) as f32;
                let u1 = (frame.x + frame.w) as f32 / sheet.tex_width.max(1) as f32;
                let v1 = (frame.y + frame.h) as f32 / sheet.tex_height.max(1) as f32;
                let draw_h = if key == "gf" { 300.0 } else { 320.0 };
                let draw_w = draw_h * (frame.w.max(1) as f32 / frame.h.max(1) as f32);
                self.renderer.draw_textured_quad(sheet.tex_id, cx - draw_w * 0.5, base_y - draw_h, draw_w, draw_h, u0, v0, u1, v1, [1.0, 1.0, 1.0, 1.0]);
                return;
            }
        }
        self.renderer.draw_character_silhouette(cx, base_y, 1.0, accent, pose, self.beat_bop);
    }

    fn draw_note_sprite(&mut self, prefix: &str, cx: f32, cy: f32, size: f32, alpha: f32) -> bool {
        if let Some(sheet) = self.sprites.sheets.get("notes") {
            let candidates = [
                prefix,
                match prefix {
                    "arrowLEFT" => "arrow static instance 1",
                    "arrowDOWN" => "arrow static instance 2",
                    "arrowUP" => "arrow static instance 3",
                    "arrowRIGHT" => "arrow static instance 4",
                    "purple0" => "purple",
                    "blue0" => "blue",
                    "green0" => "green",
                    "red0" => "red",
                    _ => prefix,
                },
            ];
            for cand in candidates {
                if let Some(frame) = sheet.atlas.frame_for_anim(cand, self.elapsed_sec, 24.0, true) {
                    let u0 = frame.x as f32 / sheet.tex_width.max(1) as f32;
                    let v0 = frame.y as f32 / sheet.tex_height.max(1) as f32;
                    let u1 = (frame.x + frame.w) as f32 / sheet.tex_width.max(1) as f32;
                    let v1 = (frame.y + frame.h) as f32 / sheet.tex_height.max(1) as f32;
                    self.renderer.draw_textured_quad(
                        sheet.tex_id,
                        cx - size * 0.5,
                        cy - size * 0.5,
                        size,
                        size,
                        u0,
                        v0,
                        u1,
                        v1,
                        [1.0, 1.0, 1.0, alpha],
                    );
                    return true;
                }
            }
        }
        false
    }

    fn draw_sheet_any(&mut self, key: &str, prefixes: &[&str], cx: f32, cy: f32, draw_h: f32, fps: f64, alpha: f32) -> bool {
        if let Some(sheet) = self.sprites.sheets.get(key) {
            for pref in prefixes {
                if let Some(frame) = sheet.atlas.frame_for_anim(pref, self.elapsed_sec, fps, true) {
                    let u0 = frame.x as f32 / sheet.tex_width.max(1) as f32;
                    let v0 = frame.y as f32 / sheet.tex_height.max(1) as f32;
                    let u1 = (frame.x + frame.w) as f32 / sheet.tex_width.max(1) as f32;
                    let v1 = (frame.y + frame.h) as f32 / sheet.tex_height.max(1) as f32;
                    let dw = draw_h * (frame.w.max(1) as f32 / frame.h.max(1) as f32);
                    self.renderer.draw_textured_quad(
                        sheet.tex_id,
                        cx - dw * 0.5,
                        cy - draw_h * 0.5,
                        dw,
                        draw_h,
                        u0,
                        v0,
                        u1,
                        v1,
                        [1.0, 1.0, 1.0, alpha],
                    );
                    return true;
                }
            }
            // Fallback to first frame in atlas if prefix names differ across funkin.assets versions
            if let Some(frame) = sheet.atlas.frames.first() {
                let u0 = frame.x as f32 / sheet.tex_width.max(1) as f32;
                let v0 = frame.y as f32 / sheet.tex_height.max(1) as f32;
                let u1 = (frame.x + frame.w) as f32 / sheet.tex_width.max(1) as f32;
                let v1 = (frame.y + frame.h) as f32 / sheet.tex_height.max(1) as f32;
                let dw = draw_h * (frame.w.max(1) as f32 / frame.h.max(1) as f32);
                self.renderer.draw_textured_quad(
                    sheet.tex_id,
                    cx - dw * 0.5,
                    cy - draw_h * 0.5,
                    dw,
                    draw_h,
                    u0,
                    v0,
                    u1,
                    v1,
                    [1.0, 1.0, 1.0, alpha],
                );
                return true;
            }
        }
        false
    }

    fn draw_image_key(&mut self, key: &str, x: f32, y: f32, w: f32, h: f32, tint: [f32; 4]) -> bool {
        if let Some(img) = self.sprites.images.get(key) {
            self.renderer.draw_textured_quad(img.tex_id, x, y, w, h, 0.0, 0.0, 1.0, 1.0, tint);
            return true;
        }
        false
    }

    fn render_title(&mut self) {
        let has_menu_bg = self.draw_image_key("menuBG", 0.0, 0.0, DESIGN_WIDTH, DESIGN_HEIGHT, [0.95, 0.95, 0.95, 1.0]);
        let has_logo = if let Some(sheet) = self.sprites.sheets.get("logoBumpin") {
            if let Some(frame) = sheet.atlas.frame_for_anim("logo bumpin", self.elapsed_sec, 24.0, true) {
                let u0 = frame.x as f32 / sheet.tex_width.max(1) as f32;
                let v0 = frame.y as f32 / sheet.tex_height.max(1) as f32;
                let u1 = (frame.x + frame.w) as f32 / sheet.tex_width.max(1) as f32;
                let v1 = (frame.y + frame.h) as f32 / sheet.tex_height.max(1) as f32;
                let scale = 1.0 + self.beat_bop * 0.06;
                let dh = 360.0 * scale;
                let dw = dh * (frame.w.max(1) as f32 / frame.h.max(1) as f32);
                self.renderer.draw_textured_quad(sheet.tex_id, DESIGN_WIDTH * 0.5 - dw * 0.5, 60.0, dw, dh, u0, v0, u1, v1, [1.0, 1.0, 1.0, 1.0]);
                true
            } else { false }
        } else { false };
        let r = &mut self.renderer;
        if !has_menu_bg {
            r.draw_rect(0.0, 0.0, DESIGN_WIDTH, DESIGN_HEIGHT, [0.99, 0.91, 0.44, 1.0]);
            r.draw_rect(0.0, DESIGN_HEIGHT * 0.58, DESIGN_WIDTH, DESIGN_HEIGHT * 0.42, [0.96, 0.51, 0.68, 0.55]);
        }
        if !has_logo {
            let start_x = DESIGN_WIDTH * 0.5 - 92.0 * 1.5;
            for lane in 0..NUM_LANES {
                let bop = if lane == (self.conductor.current_beat.max(0) as usize % 4) { 14.0 * self.beat_bop } else { 0.0 };
                r.draw_arrow(start_x + lane as f32 * 92.0, 170.0 - bop, 74.0, lane as u8, COLOR_NOTES[lane], [0.02, 0.03, 0.04, 1.0]);
            }
            r.draw_text_centered("FRIDAY NIGHT FUNKIN'", DESIGN_WIDTH * 0.5, 290.0, 6.2, [1.0, 1.0, 1.0, 1.0]);
        }
        let pulse = 0.70 + 0.30 * (self.elapsed_sec * 3.5).sin() as f32;
        r.draw_rect(380.0, 520.0, 520.0, 68.0, [0.05, 0.05, 0.09, 0.78]);
        r.draw_rect_outline(380.0, 520.0, 520.0, 68.0, 3.0, [1.0, 1.0, 1.0, pulse]);
        r.draw_text_centered("TAP TO START", DESIGN_WIDTH * 0.5, 542.0, 3.8, [1.0, 1.0, 1.0, pulse]);
    }

    fn render_main_menu(&mut self) {
        let has_bg = self.draw_image_key("menuBG", 0.0, 0.0, DESIGN_WIDTH, DESIGN_HEIGHT, [1.0, 0.95, 0.65, 1.0]);
        if !has_bg {
            self.renderer.draw_rect(0.0, 0.0, DESIGN_WIDTH, DESIGN_HEIGHT, [0.99, 0.91, 0.44, 1.0]);
        }
        for (i, label) in MENU_ITEMS.iter().enumerate() {
            let rect = menu_button_rect(i);
            let sel = i == self.menu_index;
            let bop = if sel { 8.0 * self.beat_bop } else { 0.0 };
            let sprite_info = match *label {
                "STORY MODE" => Some(("menu_story_mode", if sel { &["story_mode white", "story_mode selected"][..] } else { &["story_mode basic", "story_mode idle"][..] })),
                "FREEPLAY" => Some(("menu_freeplay", if sel { &["freeplay white", "freeplay selected"][..] } else { &["freeplay basic", "freeplay idle"][..] })),
                "OPTIONS" => Some(("menu_options", if sel { &["options white", "options selected"][..] } else { &["options basic", "options idle"][..] })),
                "MODS" => Some(("menu_credits", if sel { &["credits white", "credits selected"][..] } else { &["credits basic", "credits idle"][..] })),
                _ => None,
            };
            let drew_sprite = if let Some((sk, prefs)) = sprite_info {
                self.draw_sheet_any(sk, prefs, DESIGN_WIDTH * 0.5, rect.y + rect.h * 0.5, (if sel { 92.0 } else { 76.0 }) + bop, 24.0, 1.0)
            } else {
                false
            };
            if !drew_sprite {
                let scale = if sel { 4.4 } else { 3.5 };
                let cy = rect.y + 18.0;
                // Thick black comic outline behind bold white text (authentic FNF bubble look)
                self.renderer.draw_text_centered(label, DESIGN_WIDTH * 0.5 - 3.0, cy + 3.0, scale, [0.0, 0.0, 0.0, 1.0]);
                self.renderer.draw_text_centered(label, DESIGN_WIDTH * 0.5 + 3.0, cy + 3.0, scale, [0.0, 0.0, 0.0, 1.0]);
                self.renderer.draw_text_centered(label, DESIGN_WIDTH * 0.5, cy - 3.0, scale, [0.0, 0.0, 0.0, 1.0]);
                self.renderer.draw_text_centered(label, DESIGN_WIDTH * 0.5, cy + 4.0, scale, [0.0, 0.0, 0.0, 1.0]);
                self.renderer.draw_text_centered(label, DESIGN_WIDTH * 0.5, cy, scale, if sel { [1.0, 0.98, 0.85, 1.0] } else { [1.0, 1.0, 1.0, 0.95] });
            }
        }
    }

    fn render_story_mode(&mut self) {
        self.renderer.draw_rect(0.0, 0.0, DESIGN_WIDTH, DESIGN_HEIGHT, [0.0, 0.0, 0.0, 1.0]);
        // Top black header bar
        self.renderer.draw_text(&format!("LEVEL SCORE: {}", self.tally.score), 36.0, 18.0, 2.6, [1.0, 1.0, 1.0, 1.0]);
        self.renderer.draw_text("DADDY DEAREST", DESIGN_WIDTH - 340.0, 18.0, 2.6, [0.68, 0.68, 0.68, 1.0]);
        // Middle FNF yellow strip with real animated props
        self.renderer.draw_rect(0.0, 64.0, DESIGN_WIDTH, 392.0, [0.98, 0.81, 0.32, 1.0]);
        if !self.draw_sheet_any("story_dad", &["Dad idle dance", "idle"], 250.0, 270.0, 320.0, 12.0, 1.0) {
            self.render_character_or_sprite("dad", 250.0, 430.0, [0.92, 0.24, 0.30, 1.0], -1);
        }
        if !self.draw_sheet_any("story_bf", &["BF idle dance", "idle"], DESIGN_WIDTH * 0.5, 290.0, 290.0, 12.0, 1.0) {
            self.render_character_or_sprite("bf", DESIGN_WIDTH * 0.5, 430.0, [0.19, 0.69, 0.82, 1.0], -1);
        }
        if !self.draw_sheet_any("story_gf", &["GF Dancing Beat", "idle"], DESIGN_WIDTH - 250.0, 280.0, 300.0, 12.0, 1.0) {
            self.render_character_or_sprite("gf", DESIGN_WIDTH - 250.0, 430.0, [0.85, 0.25, 0.45, 1.0], -1);
        }
        // Bottom black area: TRACKS (left), WEEK 1 banner (center), < NORMAL > (right)
        self.renderer.draw_text("TRACKS", 130.0, 492.0, 2.6, [0.90, 0.34, 0.47, 1.0]);
        for (i, trk) in ["BOPEEBO", "FRESH", "DADBATTLE"].iter().enumerate() {
            self.renderer.draw_text(trk, 118.0, 540.0 + i as f32 * 34.0, 2.2, [0.90, 0.34, 0.47, 1.0]);
        }
        if !self.draw_image_key("week1", DESIGN_WIDTH * 0.5 - 200.0, 490.0, 400.0, 110.0, [1.0, 1.0, 1.0, 1.0]) {
            self.renderer.draw_text_centered("WEEK 1", DESIGN_WIDTH * 0.5, 520.0, 5.2, [1.0, 1.0, 1.0, 1.0]);
        }
        self.renderer.draw_text_centered(&format!("< {} >", DIFFS[self.diff_index].to_uppercase()), DESIGN_WIDTH - 210.0, 522.0, 3.4, [1.0, 0.94, 0.35, 1.0]);
        self.renderer.draw_text_centered("TAP TO PLAY", DESIGN_WIDTH * 0.5, 650.0, 2.4, [0.85, 0.85, 0.85, 0.9]);
        // Back button top-left
        self.renderer.draw_rect(12.0, 14.0, 0.0, 0.0, [0.0, 0.0, 0.0, 0.0]);
    }

    fn render_freeplay(&mut self) {
        let _ = self.draw_image_key("menuDesat", 0.0, 0.0, DESIGN_WIDTH, DESIGN_HEIGHT, [0.57, 0.44, 0.99, 1.0]);
        let r = &mut self.renderer;
        render_header(r, "FREEPLAY");
        for (d, name) in DIFFS.iter().enumerate() {
            let dr = Rect { x: 820.0 + d as f32 * 140.0, y: 24.0, w: 126.0, h: 44.0 };
            let active = d == self.diff_index;
            r.draw_rect(dr.x, dr.y, dr.w, dr.h, if active { UI_SURFACE_ALT } else { UI_SURFACE });
            r.draw_rect_outline(dr.x, dr.y, dr.w, dr.h, 2.0, if active { UI_ACCENT } else { UI_BORDER });
            r.draw_text_centered(&name.to_uppercase(), dr.x + dr.w * 0.5, dr.y + 15.0, 2.0, if active { UI_ACCENT } else { UI_TEXT });
        }
        let active_diff = DIFFS[self.diff_index];
        for (i, song) in self.mod_manager.songs.iter().take(6).enumerate() {
            let rect = list_row_rect(i);
            let sel = i == self.song_index;
            r.draw_rect(rect.x, rect.y, rect.w, rect.h, if sel { UI_SURFACE_ALT } else { UI_SURFACE });
            r.draw_rect_outline(rect.x, rect.y, rect.w, rect.h, 2.0, if sel { UI_ACCENT } else { UI_BORDER });
            r.draw_text(&song.title, rect.x + 24.0, rect.y + 18.0, 3.0, UI_TEXT);
            let hs = self.save.get_score(&song.id, active_diff);
            let hs_txt = hs.map(|s| format!("BEST {} ({})", s.score, s.rank)).unwrap_or_else(|| "NO SCORE".into());
            r.draw_text(&format!("{}  |  {:.0} BPM  |  {}  |  {}", song.artist, song.initial_bpm(), hs_txt, song.mod_id), rect.x + 24.0, rect.y + 48.0, 1.9, UI_TEXT_MUTED);
            r.draw_text("PLAY >", rect.x + rect.w - 130.0, rect.y + 26.0, 2.6, UI_ACCENT);
        }
    }

    fn render_char_select(&mut self) {
        let _ = self.draw_image_key("menuDesat", 0.0, 0.0, DESIGN_WIDTH, DESIGN_HEIGHT, [0.40, 0.65, 0.98, 1.0]);
        let r = &mut self.renderer;
        render_header(r, "CHARACTERS & STAGES");
        r.draw_text("PLAYER CHARACTER", 70.0, 114.0, 2.4, UI_TEXT_MUTED);
        for (i, (name, col)) in BUILTIN_CHARS.iter().enumerate() {
            let x = 70.0 + i as f32 * 386.0;
            let sel = i == self.char_index;
            r.draw_rect(x, 150.0, 356.0, 210.0, if sel { UI_SURFACE_ALT } else { UI_SURFACE });
            r.draw_rect_outline(x, 150.0, 356.0, 210.0, 2.0, if sel { UI_ACCENT } else { UI_BORDER });
            r.draw_character_silhouette(x + 178.0, 315.0, 0.9, *col, -1, self.beat_bop);
            r.draw_text_centered(name, x + 178.0, 326.0, 2.1, UI_TEXT);
        }
        r.draw_text("STAGE BACKGROUND", 70.0, 404.0, 2.4, UI_TEXT_MUTED);
        for (i, (name, col)) in BUILTIN_STAGES.iter().enumerate() {
            let x = 70.0 + i as f32 * 386.0;
            let sel = i == self.stage_index;
            r.draw_rect(x, 440.0, 356.0, 170.0, *col);
            r.draw_rect_outline(x, 440.0, 356.0, 170.0, 3.0, if sel { UI_ACCENT } else { UI_BORDER });
            r.draw_text_centered(name, x + 178.0, 514.0, 2.4, UI_TEXT);
        }
    }

    fn render_chart_editor(&mut self) {
        let r = &mut self.renderer;
        render_header(r, "CHART EDITOR");

        for (rect, label, active) in [
            (Rect { x: 60.0, y: 92.0, w: 160.0, h: 42.0 }, "< PREV SEC", false),
            (Rect { x: 236.0, y: 92.0, w: 160.0, h: 42.0 }, "NEXT SEC >", false),
            (
                Rect { x: 412.0, y: 92.0, w: 220.0, h: 42.0 },
                if self.editor.default_hold_ms > 1.0 { "HOLD: 250MS" } else { "HOLD: OFF" },
                self.editor.default_hold_ms > 1.0,
            ),
            (Rect { x: 1000.0, y: 92.0, w: 220.0, h: 42.0 }, "SAVE JSON", true),
        ] {
            r.draw_rect(rect.x, rect.y, rect.w, rect.h, if active { UI_SURFACE_ALT } else { UI_SURFACE });
            r.draw_rect_outline(rect.x, rect.y, rect.w, rect.h, 2.0, if active { UI_ACCENT } else { UI_BORDER });
            r.draw_text_centered(label, rect.x + rect.w * 0.5, rect.y + 14.0, 2.0, if active { UI_ACCENT } else { UI_TEXT });
        }
        r.draw_text(
            &format!("SEC {} | NOTES {}", self.editor.section_index + 1, self.editor.notes.len()),
            664.0,
            106.0,
            2.1,
            UI_TEXT_MUTED,
        );

        let grid_x = 120.0;
        let grid_y = 154.0;
        let cell_w = 130.0;
        let cell_h = 33.0;
        for step in 0..EDITOR_STEPS {
            for col in 0..EDITOR_LANES {
                let x = grid_x + col as f32 * cell_w;
                let y = grid_y + step as f32 * cell_h;
                let beat_row = step % 4 == 0;
                let filled = self.editor.has_note(col, step);
                let bg = if filled {
                    COLOR_NOTES[col % 4]
                } else if col < 4 {
                    if beat_row { [0.14, 0.12, 0.15, 0.95] } else { [0.09, 0.09, 0.12, 0.95] }
                } else if beat_row {
                    [0.12, 0.16, 0.21, 0.95]
                } else {
                    [0.08, 0.11, 0.15, 0.95]
                };
                r.draw_rect(x + 1.0, y + 1.0, cell_w - 2.0, cell_h - 2.0, bg);
            }
        }
        r.draw_text("OPPONENT (LEFT)", grid_x + 150.0, grid_y + EDITOR_STEPS as f32 * cell_h + 10.0, 1.9, UI_TEXT_MUTED);
        r.draw_text("PLAYER (RIGHT)", grid_x + cell_w * 4.0 + 160.0, grid_y + EDITOR_STEPS as f32 * cell_h + 10.0, 1.9, UI_ACCENT);
    }

    fn render_play(&mut self) {
        let downscroll = self.save.settings.downscroll;
        let receptor_y = if downscroll { 560.0 } else { 118.0 };
        let opp_start_x = 152.0;
        let plr_start_x = 772.0;
        let lane_step = 104.0;
        let arrow_size = 78.0;
        let song_t = self.conductor.effective_position();
        let speed = if let Some(sp) = self.script_scroll_speed {
            sp
        } else if let Some(song) = &self.active_song {
            if self.save.settings.scroll_speed_override > 0.1 {
                self.save.settings.scroll_speed_override
            } else {
                song.scroll_speed
            }
        } else {
            2.4
        };
        let px_per_ms = 0.45 * speed;

        let has_stage = self.draw_image_key("stageback", -40.0, -40.0, DESIGN_WIDTH + 80.0, 580.0, [1.0, 1.0, 1.0, 1.0]);
        if has_stage {
            let _ = self.draw_image_key("stagefront", -40.0, 460.0, DESIGN_WIDTH + 80.0, 280.0, [1.0, 1.0, 1.0, 1.0]);
            let _ = self.draw_image_key("stagecurtains", -40.0, -30.0, DESIGN_WIDTH + 80.0, 420.0, [1.0, 1.0, 1.0, 1.0]);
        } else {
            self.renderer.draw_rect(0.0, 560.0, DESIGN_WIDTH, 160.0, [0.09, 0.11, 0.15, 0.55]);
        }
        let plr_accent = BUILTIN_CHARS[self.char_index % BUILTIN_CHARS.len()].1;
        let opp_pose = self.opp_pose.0;
        let plr_pose = self.player_pose.0;
        if self.sprites.sheets.contains_key("gf") {
            self.render_character_or_sprite("gf", DESIGN_WIDTH * 0.5, 560.0, [0.85, 0.25, 0.45, 1.0], -1);
        }
        self.render_character_or_sprite("dad", 290.0, 620.0, [0.92, 0.24, 0.30, 1.0], opp_pose);
        self.render_character_or_sprite("bf", 960.0, 620.0, plr_accent, plr_pose);

        // No dark boxes covering BF / Dad / GF — clean open stage just like official FNF!

        let zones = compute_touch_zones(&self.save.settings.touch);
        match self.save.settings.touch.mode {
            TouchLayoutMode::Hitbox4Lane => {
                for (i, z) in zones.iter().enumerate() {
                    if self.input.lane_held[i] {
                        self.renderer.draw_rect(z.x, z.y, z.w, z.h, [COLOR_NOTES[i][0], COLOR_NOTES[i][1], COLOR_NOTES[i][2], 0.10]);
                    }
                    self.renderer.draw_rect(z.x, 0.0, 1.0, DESIGN_HEIGHT, [0.22, 0.26, 0.34, 0.25]);
                }
            }
            TouchLayoutMode::ArrowsBottom | TouchLayoutMode::VirtualButtons => {
                let op = self.save.settings.touch.opacity.clamp(0.15, 0.95);
                for (i, z) in zones.iter().enumerate() {
                    let active = self.input.lane_held[i];
                    let alpha = if active { (op + 0.3).min(0.95) } else { op * 0.55 };
                    self.renderer.draw_rect(z.x, z.y, z.w, z.h, [COLOR_NOTES[i][0], COLOR_NOTES[i][1], COLOR_NOTES[i][2], alpha * 0.32]);
                    self.renderer.draw_rect_outline(z.x, z.y, z.w, z.h, 3.0, [COLOR_NOTES[i][0], COLOR_NOTES[i][1], COLOR_NOTES[i][2], alpha]);
                    self.renderer.draw_arrow(z.x + z.w * 0.5, z.y + z.h * 0.5, z.w * 0.44, i as u8, [COLOR_NOTES[i][0], COLOR_NOTES[i][1], COLOR_NOTES[i][2], alpha], [0.02, 0.03, 0.04, alpha]);
                }
            }
        }

        let static_prefixes = ["arrowLEFT", "arrowDOWN", "arrowUP", "arrowRIGHT"];
        let confirm_prefixes = ["left confirm", "down confirm", "up confirm", "right confirm"];
        for lane in 0..NUM_LANES {
            let ox = opp_start_x + lane as f32 * lane_step;
            if !self.draw_note_sprite(static_prefixes[lane], ox, receptor_y, arrow_size * 1.15, 0.92) {
                self.renderer.draw_arrow(ox, receptor_y, arrow_size, lane as u8, [0.24, 0.27, 0.34, 0.85], [0.08, 0.09, 0.12, 1.0]);
            }
            let flash = self.receptor_flash[lane];
            let px = plr_start_x + lane as f32 * lane_step;
            let pref = if flash > 0.2 { confirm_prefixes[lane] } else { static_prefixes[lane] };
            if !self.draw_note_sprite(pref, px, receptor_y, (arrow_size + flash * 10.0) * 1.15, 1.0) {
                let p_fill = [
                    0.24 + (COLOR_NOTES[lane][0] - 0.24) * flash,
                    0.27 + (COLOR_NOTES[lane][1] - 0.27) * flash,
                    0.34 + (COLOR_NOTES[lane][2] - 0.34) * flash,
                    1.0,
                ];
                self.renderer.draw_arrow(px, receptor_y, arrow_size + flash * 8.0, lane as u8, p_fill, [0.05, 0.06, 0.08, 1.0]);
            }
        }

        let note_prefixes = ["purple0", "blue0", "green0", "red0"];
        let mut draw_notes: Vec<(f32, f32, u8)> = Vec::new();
        if let Some(song) = &self.active_song {
            for n in &song.notes {
                if n.hit && !n.holding { continue; }
                let base_x = if n.is_player { plr_start_x } else { opp_start_x };
                let cx = base_x + (n.lane as f32) * lane_step;
                let dt_ms = n.time_ms - song_t;
                let y = if downscroll { receptor_y - (dt_ms as f32) * px_per_ms } else { receptor_y + (dt_ms as f32) * px_per_ms };
                if y < -140.0 || y > DESIGN_HEIGHT + 240.0 { continue; }
                let c = COLOR_NOTES[(n.lane as usize) % NUM_LANES];
                if n.length_ms > 0.0 {
                    let rem_ms = (n.length_ms - n.hold_progress_ms).max(0.0);
                    let trail_h = (rem_ms as f32) * px_per_ms;
                    let start_y = if n.holding { receptor_y } else { y };
                    let trail_y = if downscroll { start_y - trail_h } else { start_y };
                    self.renderer.draw_rect(cx - 12.0, trail_y, 24.0, trail_h, [c[0], c[1], c[2], 0.65]);
                }
                if !n.hit {
                    draw_notes.push((cx, y, n.lane));
                }
            }
        }
        for (cx, y, lane) in draw_notes {
            let pref = note_prefixes[(lane as usize) % NUM_LANES];
            if !self.draw_note_sprite(pref, cx, y, arrow_size * 1.15, 1.0) {
                let c = COLOR_NOTES[(lane as usize) % NUM_LANES];
                self.renderer.draw_arrow(cx, y, arrow_size, lane, c, [0.02, 0.03, 0.04, 1.0]);
            }
        }

        for p in &self.flashes {
            let mut c = p.color;
            c[3] = p.life.clamp(0.0, 1.0);
            let s = 12.0 * p.life.max(0.2);
            self.renderer.draw_rect(p.x - s * 0.5, p.y - s * 0.5, s, s, c);
        }

        if self.dialogue.active {
            let bx = 80.0;
            let by = 480.0;
            let bw = 1120.0;
            let bh = 180.0;
            self.renderer.draw_rect(bx, by, bw, bh, UI_SURFACE_ALT);
            self.renderer.draw_rect_outline(bx, by, bw, bh, 3.0, UI_ACCENT);
            if let Some(line) = self.dialogue.current_line() {
                self.renderer.draw_text(&line.speaker.to_uppercase(), bx + 32.0, by + 24.0, 2.8, line.color);
            }
            let vis = self.dialogue.visible_text();
            self.renderer.draw_text(&vis, bx + 32.0, by + 76.0, 2.4, UI_TEXT);
            self.renderer.draw_text("TAP TO CONTINUE", bx + bw - 260.0, by + bh - 34.0, 1.8, UI_TEXT_MUTED);
            self.renderer.draw_rect(DESIGN_WIDTH - 134.0, 20.0, 112.0, 42.0, UI_SURFACE);
            self.renderer.draw_rect_outline(DESIGN_WIDTH - 134.0, 20.0, 112.0, 42.0, 2.0, UI_BORDER);
            self.renderer.draw_text_centered("SKIP", DESIGN_WIDTH - 78.0, 33.0, 2.1, UI_TEXT);
            return;
        }

        if self.countdown_step >= 0 {
            let sprite_key = match self.countdown_step {
                2 => Some("ready"),
                1 => Some("set"),
                0 => Some("go"),
                _ => None,
            };
            let drew = sprite_key.map_or(false, |k| {
                self.draw_image_key(k, DESIGN_WIDTH * 0.5 - 220.0, 210.0, 440.0, 180.0, [1.0, 1.0, 1.0, 1.0])
            });
            if !drew {
                let lbl = match self.countdown_step { 3 => "3", 2 => "2", 1 => "1", _ => "GO!" };
                self.renderer.draw_text_centered(lbl, DESIGN_WIDTH * 0.5, 290.0, 11.0, UI_ACCENT);
            }
        } else if let Some((j, t, ms)) = self.last_judgement {
            let alpha = (t / 0.60).clamp(0.0, 1.0);
            let rkey = match j {
                Judgement::Sick => Some("sick"),
                Judgement::Good => Some("good"),
                Judgement::Bad => Some("bad"),
                Judgement::Shit => Some("shit"),
                Judgement::Miss => None,
            };
            let drew = rkey.map_or(false, |k| {
                self.draw_image_key(k, DESIGN_WIDTH * 0.5 - 125.0, 250.0, 250.0, 110.0, [1.0, 1.0, 1.0, alpha])
            });
            if !drew {
                let mut jc = j.color();
                jc[3] = alpha;
                self.renderer.draw_text_centered(j.label(), DESIGN_WIDTH * 0.5, 290.0, 5.2, jc);
            }
            self.renderer.draw_text_centered(&format!("{} MS", ms), DESIGN_WIDTH * 0.5, 360.0, 2.0, [UI_TEXT_MUTED[0], UI_TEXT_MUTED[1], UI_TEXT_MUTED[2], alpha]);
            if self.tally.combo > 0 {
                self.renderer.draw_text_centered(&format!("{}", self.tally.combo), DESIGN_WIDTH * 0.5, 386.0, 4.2, [UI_TEXT[0], UI_TEXT[1], UI_TEXT[2], alpha]);
            }
        }

        let hb_w = 560.0;
        let hb_h = 18.0;
        let hb_x = (DESIGN_WIDTH - hb_w) * 0.5;
        let hb_y = if downscroll { 48.0 } else { 646.0 };
        let ratio = (self.health / HEALTH_MAX).clamp(0.0, 1.0);
        let split_x = hb_x + hb_w * (1.0 - ratio);
        self.renderer.draw_rect(hb_x - 4.0, hb_y - 4.0, hb_w + 8.0, hb_h + 8.0, [0.0, 0.0, 0.0, 1.0]);
        self.renderer.draw_rect(hb_x, hb_y, hb_w * (1.0 - ratio), hb_h, COLOR_HEALTH_RED);
        self.renderer.draw_rect(split_x, hb_y, hb_w * ratio, hb_h, COLOR_HEALTH_GREEN);
        let _ = self.draw_image_key("healthBar", hb_x - 6.0, hb_y - 5.0, hb_w + 12.0, hb_h + 10.0, [1.0, 1.0, 1.0, 0.35]);
        let icon_s = 58.0 + self.beat_bop * 14.0;
        let icon_y = hb_y + hb_h * 0.5 - icon_s * 0.5;
        if let Some(img) = self.sprites.images.get("icon-dad") {
            let u1 = if ratio > 0.80 { 1.0 } else { 0.5 };
            let u0 = if ratio > 0.80 { 0.5 } else { 0.0 };
            self.renderer.draw_textured_quad(img.tex_id, split_x - icon_s - 4.0, icon_y, icon_s, icon_s, u0, 0.0, u1, 1.0, [1.0, 1.0, 1.0, 1.0]);
        } else {
            self.renderer.draw_rect(split_x - 32.0, hb_y + hb_h * 0.5 - 16.0, 30.0, 30.0, COLOR_HEALTH_RED);
        }
        if let Some(img) = self.sprites.images.get("icon-bf") {
            let u0 = if ratio < 0.20 { 0.5 } else { 0.0 };
            let u1 = if ratio < 0.20 { 1.0 } else { 0.5 };
            self.renderer.draw_textured_quad(img.tex_id, split_x + 4.0, icon_y, icon_s, icon_s, u0, 0.0, u1, 1.0, [1.0, 1.0, 1.0, 1.0]);
        } else {
            self.renderer.draw_rect(split_x + 4.0, hb_y + hb_h * 0.5 - 16.0, 30.0, 30.0, plr_accent);
        }

        let hud = format!(
            "SCORE {}  |  MISS {}  |  ACC {:.1}%  |  RANK {}{}",
            self.tally.score,
            self.tally.missed,
            self.tally.accuracy_percent(),
            self.tally.rank_letter(),
            if self.save.settings.botplay { "  |  BOTPLAY" } else { "" }
        );
        self.renderer.draw_text_centered(&hud, DESIGN_WIDTH * 0.5, hb_y + 28.0, 2.1, UI_TEXT);

        if self.flash_alpha > 0.01 {
            self.renderer.draw_rect(0.0, 0.0, DESIGN_WIDTH, DESIGN_HEIGHT, [self.flash_color[0], self.flash_color[1], self.flash_color[2], self.flash_alpha]);
        }

        self.renderer.draw_rect(DESIGN_WIDTH - 124.0, 18.0, 102.0, 42.0, UI_SURFACE);
        self.renderer.draw_rect_outline(DESIGN_WIDTH - 124.0, 18.0, 102.0, 42.0, 2.0, UI_BORDER);
        self.renderer.draw_text_centered("PAUSE", DESIGN_WIDTH - 73.0, 31.0, 2.2, UI_TEXT);

        if self.paused {
            self.renderer.draw_rect(0.0, 0.0, DESIGN_WIDTH, DESIGN_HEIGHT, [0.02, 0.03, 0.05, 0.80]);
            self.renderer.draw_text_centered("PAUSED", DESIGN_WIDTH * 0.5, 160.0, 6.0, UI_TEXT);
            let btns = [
                "RESUME",
                "RESTART",
                if self.save.settings.downscroll { "DOWNSCROLL: ON" } else { "DOWNSCROLL: OFF" },
                if self.save.settings.botplay { "BOTPLAY: ON" } else { "BOTPLAY: OFF" },
                "EXIT TO FREEPLAY",
            ];
            for (i, label) in btns.iter().enumerate() {
                let y = 240.0 + i as f32 * 68.0;
                self.renderer.draw_rect(460.0, y, 360.0, 54.0, UI_SURFACE_ALT);
                self.renderer.draw_rect_outline(460.0, y, 360.0, 54.0, 2.0, if i == 0 { UI_ACCENT } else { UI_BORDER });
                self.renderer.draw_text_centered(label, DESIGN_WIDTH * 0.5, y + 18.0, 2.4, UI_TEXT);
            }
        }
    }

    fn render_result(&mut self) {
        let _ = self.draw_image_key("menuBG", 0.0, 0.0, DESIGN_WIDTH, DESIGN_HEIGHT, [0.35, 0.35, 0.45, 1.0]);
        let r = &mut self.renderer;
        r.draw_rect(0.0, 0.0, DESIGN_WIDTH, 6.0, UI_ACCENT);
        r.draw_text_centered(if self.new_highscore { "NEW HIGHSCORE!" } else { "RESULTS" }, DESIGN_WIDTH * 0.5, 72.0, 5.4, if self.new_highscore { UI_ACCENT } else { UI_TEXT });
        r.draw_rect(310.0, 150.0, 660.0, 356.0, UI_SURFACE);
        r.draw_rect_outline(310.0, 150.0, 660.0, 356.0, 2.0, UI_BORDER);
        r.draw_text_centered(self.tally.rank_letter(), 460.0, 238.0, 16.0, UI_ACCENT);
        r.draw_text(&format!("SCORE:     {}", self.tally.score), 610.0, 200.0, 2.8, UI_TEXT);
        r.draw_text(&format!("ACCURACY:  {:.2}%", self.tally.accuracy_percent()), 610.0, 240.0, 2.8, UI_TEXT);
        r.draw_text(&format!("MAX COMBO: {}", self.tally.max_combo), 610.0, 280.0, 2.8, UI_TEXT);
        r.draw_text(&format!("SICK: {}", self.tally.sick), 610.0, 336.0, 2.3, Judgement::Sick.color());
        r.draw_text(&format!("GOOD: {}", self.tally.good), 780.0, 336.0, 2.3, Judgement::Good.color());
        r.draw_text(&format!("BAD:  {}", self.tally.bad), 610.0, 376.0, 2.3, Judgement::Bad.color());
        r.draw_text(&format!("SHIT: {}", self.tally.shit), 780.0, 376.0, 2.3, Judgement::Shit.color());
        r.draw_text(&format!("MISS: {}", self.tally.missed), 610.0, 416.0, 2.3, Judgement::Miss.color());
        r.draw_rect(410.0, 540.0, 220.0, 58.0, UI_SURFACE_ALT);
        r.draw_rect_outline(410.0, 540.0, 220.0, 58.0, 2.0, UI_ACCENT);
        r.draw_text_centered("RETRY", 520.0, 560.0, 2.8, UI_TEXT);
        r.draw_rect(650.0, 540.0, 220.0, 58.0, UI_SURFACE);
        r.draw_rect_outline(650.0, 540.0, 220.0, 58.0, 2.0, UI_BORDER);
        r.draw_text_centered("FREEPLAY", 760.0, 560.0, 2.8, UI_TEXT);
    }

    fn render_mods(&mut self) {
        let _ = self.draw_image_key("menuDesat", 0.0, 0.0, DESIGN_WIDTH, DESIGN_HEIGHT, [0.45, 0.80, 0.68, 1.0]);
        let r = &mut self.renderer;
        render_header(r, "MODS (GMOD V1)");
        r.draw_rect(DESIGN_WIDTH - 220.0, 24.0, 186.0, 46.0, UI_SURFACE_ALT);
        r.draw_rect_outline(DESIGN_WIDTH - 220.0, 24.0, 186.0, 46.0, 2.0, UI_ACCENT);
        r.draw_text_centered("RESCAN", DESIGN_WIDTH - 127.0, 39.0, 2.4, UI_TEXT);
        if self.mod_manager.mods.is_empty() {
            r.draw_rect(120.0, 150.0, 1040.0, 210.0, UI_SURFACE);
            r.draw_rect_outline(120.0, 150.0, 1040.0, 210.0, 2.0, UI_BORDER);
            r.draw_text_centered("NO EXTERNAL MODS FOUND", DESIGN_WIDTH * 0.5, 200.0, 3.4, UI_TEXT);
            r.draw_text_centered("DROP GMOD FOLDERS INTO /ANDROID/DATA/COM.GLESENGINE.FNF/FILES/MODS/", DESIGN_WIDTH * 0.5, 258.0, 2.0, UI_TEXT_MUTED);
            r.draw_text_centered("SUPPORTS MOD.GMOD.JSON & V-SLICE _POLYMOD_META.JSON", DESIGN_WIDTH * 0.5, 296.0, 2.0, UI_ACCENT);
            return;
        }
        for (i, m) in self.mod_manager.mods.iter().take(6).enumerate() {
            let rect = list_row_rect(i);
            let on = m.manifest.enabled;
            r.draw_rect(rect.x, rect.y, rect.w, rect.h, if on { UI_SURFACE_ALT } else { UI_SURFACE });
            r.draw_rect_outline(rect.x, rect.y, rect.w, rect.h, 2.0, if on { UI_ACCENT } else { UI_BORDER });
            r.draw_text(&m.manifest.name, rect.x + 24.0, rect.y + 18.0, 3.0, UI_TEXT);
            r.draw_text(&format!("V{}  |  {}  |  {} SONGS  |  BY {}", m.manifest.version, m.format_label, m.song_count, m.manifest.author), rect.x + 24.0, rect.y + 48.0, 1.9, UI_TEXT_MUTED);
            r.draw_text(if on { "ENABLED" } else { "DISABLED" }, rect.x + rect.w - 160.0, rect.y + 28.0, 2.4, if on { UI_ACCENT } else { UI_TEXT_MUTED });
        }
    }

    fn render_options(&mut self) {
        let _ = self.draw_image_key("menuDesat", 0.0, 0.0, DESIGN_WIDTH, DESIGN_HEIGHT, [0.92, 0.45, 0.65, 1.0]);
        let r = &mut self.renderer;
        render_header(r, "OPTIONS (TOUCH READY)");
        let tab_names = ["PREFS", "CONTROLS", "AUDIO", "SAVE"];
        let tabs = [OptionsTab::Prefs, OptionsTab::Controls, OptionsTab::Audio, OptionsTab::Save];
        for (i, (label, tab)) in tab_names.iter().zip(tabs.iter()).enumerate() {
            let tr = option_tab_rect(i);
            let active = self.options_tab == *tab;
            r.draw_rect(tr.x, tr.y, tr.w, tr.h, if active { UI_SURFACE_ALT } else { UI_SURFACE });
            r.draw_rect_outline(tr.x, tr.y, tr.w, tr.h, 2.0, if active { UI_ACCENT } else { UI_BORDER });
            r.draw_text_centered(label, tr.x + tr.w * 0.5, tr.y + 16.0, 2.3, if active { UI_ACCENT } else { UI_TEXT });
        }

        let rows: Vec<(&str, String)> = match self.options_tab {
            OptionsTab::Prefs => vec![
                ("DOWNSCROLL (NO KEYBOARD NEEDED)", on_off(self.save.settings.downscroll)),
                ("GHOST TAPPING", on_off(self.save.settings.ghost_tapping)),
                ("BOTPLAY", on_off(self.save.settings.botplay)),
                ("FLASHING LIGHTS", on_off(self.save.settings.flashing_lights)),
                ("NOTE SPLASHES", on_off(self.save.settings.note_splashes)),
                ("AUTO PAUSE", on_off(self.save.settings.auto_pause)),
                ("NAUGHTYNESS", on_off(self.save.settings.naughtyness)),
            ],
            OptionsTab::Controls => vec![
                ("CONTROLS SCHEME", self.save.settings.touch.mode.label().to_string()),
                ("BUTTON SCALE", format!("{:.0}%", self.save.settings.touch.scale * 100.0)),
                ("BUTTON OPACITY", format!("{:.0}%", self.save.settings.touch.opacity * 100.0)),
                ("FRAMERATE CAP", if self.save.settings.framerate_cap == 0 { "UNLOCKED".into() } else { format!("{} FPS", self.save.settings.framerate_cap) }),
            ],
            OptionsTab::Audio => vec![
                ("SCORING SYSTEM", self.save.settings.scoring_system.label().to_string()),
                ("SCROLL SPEED", if self.save.settings.scroll_speed_override <= 0.1 { "CHART DEFAULT".into() } else { format!("{:.1}X", self.save.settings.scroll_speed_override) }),
                ("AUDIO OFFSET", format!("{} MS", self.save.settings.audio_offset_ms)),
                ("MASTER VOLUME", format!("{:.0}%", self.save.settings.master_volume * 100.0)),
                ("INST VOLUME", format!("{:.0}%", self.save.settings.inst_volume * 100.0)),
                ("VOICES VOLUME", format!("{:.0}%", self.save.settings.voices_volume * 100.0)),
            ],
            OptionsTab::Save => vec![
                (
                    if self.reset_confirm_armed { "TAP AGAIN TO ERASE ALL SAVED SCORES" } else { "RESET ALL SAVE DATA & HIGHSCORES" },
                    format!("{} SCORES", self.save.highscores.len()),
                ),
            ],
        };

        for (i, (label, val)) in rows.iter().enumerate() {
            let rect = option_row_rect(i);
            r.draw_rect(rect.x, rect.y, rect.w, rect.h, UI_SURFACE);
            r.draw_rect_outline(rect.x, rect.y, rect.w, rect.h, 2.0, UI_BORDER);
            r.draw_text(label, rect.x + 22.0, rect.y + 18.0, 2.3, UI_TEXT);
            r.draw_text(val, rect.x + rect.w - 280.0, rect.y + 18.0, 2.3, UI_ACCENT);
        }

        if self.options_tab == OptionsTab::Controls {
            let px = 320.0;
            let py = 430.0;
            let pw = 640.0;
            let ph = 250.0;
            r.draw_rect(px, py, pw, ph, [0.04, 0.05, 0.07, 0.95]);
            r.draw_rect_outline(px, py, pw, ph, 2.0, UI_ACCENT);
            r.draw_text_centered("LIVE TOUCH PREVIEW (1:1 IN-GAME SCALE)", DESIGN_WIDTH * 0.5, py + 10.0, 1.8, UI_TEXT_MUTED);
            let zones = compute_touch_zones(&self.save.settings.touch);
            let sx = pw / DESIGN_WIDTH;
            let sy = (ph - 30.0) / DESIGN_HEIGHT;
            let op = self.save.settings.touch.opacity.clamp(0.15, 0.95);
            for (i, z) in zones.iter().enumerate() {
                r.draw_rect(px + z.x * sx, py + 26.0 + z.y * sy, z.w * sx, z.h * sy, [COLOR_NOTES[i][0], COLOR_NOTES[i][1], COLOR_NOTES[i][2], op * 0.35]);
                r.draw_rect_outline(px + z.x * sx, py + 26.0 + z.y * sy, z.w * sx, z.h * sy, 2.0, [COLOR_NOTES[i][0], COLOR_NOTES[i][1], COLOR_NOTES[i][2], op]);
            }
        }
    }
}

fn step_vol(v: f32) -> f32 {
    if v >= 0.95 { 0.25 } else { (v + 0.25).min(1.0) }
}

fn on_off(b: bool) -> String {
    if b { "ON".into() } else { "OFF".into() }
}

fn render_header(r: &mut BatchRenderer, title: &str) {
    r.draw_rect(0.0, 0.0, DESIGN_WIDTH, 6.0, UI_ACCENT);
    let back = back_button_rect();
    r.draw_rect(back.x, back.y, back.w, back.h, UI_SURFACE);
    r.draw_rect_outline(back.x, back.y, back.w, back.h, 2.0, UI_BORDER);
    r.draw_text_centered("< BACK", back.x + back.w * 0.5, back.y + 15.0, 2.3, UI_TEXT);
    r.draw_text(title, 200.0, 32.0, 4.0, UI_TEXT);
}

fn back_button_rect() -> Rect {
    Rect { x: 34.0, y: 24.0, w: 136.0, h: 46.0 }
}

fn menu_button_rect(i: usize) -> Rect {
    Rect { x: DESIGN_WIDTH * 0.5 - 300.0, y: 118.0 + i as f32 * 92.0, w: 600.0, h: 72.0 }
}

fn list_row_rect(i: usize) -> Rect {
    Rect { x: 56.0, y: 108.0 + i as f32 * 92.0, w: 1168.0, h: 76.0 }
}

fn option_tab_rect(i: usize) -> Rect {
    Rect { x: 56.0 + i as f32 * 296.0, y: 92.0, w: 280.0, h: 48.0 }
}

fn option_row_rect(i: usize) -> Rect {
    Rect { x: 56.0, y: 156.0 + i as f32 * 62.0, w: 1168.0, h: 52.0 }
}
