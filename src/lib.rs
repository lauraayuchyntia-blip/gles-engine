pub mod assets;
pub mod atlas;
pub mod audio;
pub mod game;
pub mod hscript;
pub mod mods;
pub mod renderer;
pub mod vslice;

#[cfg(target_os = "android")]
mod android_entry {
    use crate::assets::{sync_apk_assets, AssetStore};
    use crate::atlas::SparrowAtlas;
    use crate::audio::AudioEngine;
    use crate::game::{Game, GameAction};
    use crate::renderer::gl::{load_png_texture, GlesRenderer};
    use crate::renderer::{DrawQueue, VIRTUAL_H, VIRTUAL_W};
    use android_activity::input::{InputEvent, MotionAction};
    use android_activity::{AndroidApp, InputStatus, MainEvent, PollEvent};
    use core::ffi::c_void;
    use std::time::{Duration, Instant};

    #[link(name = "EGL")]
    extern "C" {
        fn eglGetDisplay(display_id: *mut c_void) -> *mut c_void;
        fn eglInitialize(dpy: *mut c_void, major: *mut i32, minor: *mut i32) -> i32;
        fn eglChooseConfig(
            dpy: *mut c_void,
            attrib_list: *const i32,
            configs: *mut *mut c_void,
            config_size: i32,
            num_config: *mut i32,
        ) -> i32;
        fn eglCreateContext(
            dpy: *mut c_void,
            config: *mut c_void,
            share: *mut c_void,
            attrib_list: *const i32,
        ) -> *mut c_void;
        fn eglCreateWindowSurface(
            dpy: *mut c_void,
            config: *mut c_void,
            win: *mut c_void,
            attrib_list: *const i32,
        ) -> *mut c_void;
        fn eglMakeCurrent(
            dpy: *mut c_void,
            draw: *mut c_void,
            read: *mut c_void,
            ctx: *mut c_void,
        ) -> i32;
        fn eglSwapBuffers(dpy: *mut c_void, surface: *mut c_void) -> i32;
        fn eglDestroySurface(dpy: *mut c_void, surface: *mut c_void) -> i32;
        fn eglQuerySurface(
            dpy: *mut c_void,
            surface: *mut c_void,
            attribute: i32,
            value: *mut i32,
        ) -> i32;
    }

    const EGL_RED_SIZE: i32 = 0x3024;
    const EGL_GREEN_SIZE: i32 = 0x3023;
    const EGL_BLUE_SIZE: i32 = 0x3022;
    const EGL_ALPHA_SIZE: i32 = 0x3021;
    const EGL_RENDERABLE_TYPE: i32 = 0x3040;
    const EGL_OPENGL_ES3_BIT: i32 = 0x0040;
    const EGL_SURFACE_TYPE: i32 = 0x3033;
    const EGL_WINDOW_BIT: i32 = 0x0004;
    const EGL_CONTEXT_CLIENT_VERSION: i32 = 0x3098;
    const EGL_NONE: i32 = 0x3038;
    const EGL_WIDTH: i32 = 0x3057;
    const EGL_HEIGHT: i32 = 0x3056;

    struct EglState {
        display: *mut c_void,
        config: *mut c_void,
        context: *mut c_void,
        surface: *mut c_void,
    }

    impl EglState {
        unsafe fn init(window: *mut c_void) -> Option<Self> {
            let display = eglGetDisplay(core::ptr::null_mut());
            if display.is_null() {
                return None;
            }
            let (mut maj, mut min) = (0, 0);
            if eglInitialize(display, &mut maj, &mut min) == 0 {
                return None;
            }
            let cfg_attribs = [
                EGL_RENDERABLE_TYPE, EGL_OPENGL_ES3_BIT,
                EGL_SURFACE_TYPE, EGL_WINDOW_BIT,
                EGL_RED_SIZE, 8,
                EGL_GREEN_SIZE, 8,
                EGL_BLUE_SIZE, 8,
                EGL_ALPHA_SIZE, 8,
                EGL_NONE,
            ];
            let mut config = core::ptr::null_mut();
            let mut num = 0;
            if eglChooseConfig(display, cfg_attribs.as_ptr(), &mut config, 1, &mut num) == 0 || num == 0 {
                return None;
            }
            let ctx_attribs = [EGL_CONTEXT_CLIENT_VERSION, 3, EGL_NONE];
            let context = eglCreateContext(display, config, core::ptr::null_mut(), ctx_attribs.as_ptr());
            if context.is_null() {
                return None;
            }
            let surface = eglCreateWindowSurface(display, config, window, core::ptr::null());
            if surface.is_null() {
                return None;
            }
            eglMakeCurrent(display, surface, surface, context);
            Some(Self { display, config, context, surface })
        }

        unsafe fn recreate_surface(&mut self, window: *mut c_void) {
            if !self.surface.is_null() {
                eglDestroySurface(self.display, self.surface);
            }
            self.surface = eglCreateWindowSurface(self.display, self.config, window, core::ptr::null());
            if !self.surface.is_null() {
                eglMakeCurrent(self.display, self.surface, self.surface, self.context);
            }
        }

        unsafe fn size(&self) -> (i32, i32) {
            let (mut w, mut h) = (1280, 720);
            if !self.surface.is_null() {
                eglQuerySurface(self.display, self.surface, EGL_WIDTH, &mut w);
                eglQuerySurface(self.display, self.surface, EGL_HEIGHT, &mut h);
            }
            (w.max(1), h.max(1))
        }
    }

    fn load_bundled_sprites(store: &AssetStore, game: &mut Game) {
        let images = [
            ("menuBG", "images/menuBG.png"),
            ("menuDesat", "images/menuDesat.png"),
            ("stageback", "images/stageback.png"),
            ("stagefront", "images/stagefront.png"),
            ("stagecurtains", "images/stagecurtains.png"),
            ("healthBar", "images/healthBar.png"),
            ("icon-bf", "images/icon-bf.png"),
            ("icon-dad", "images/icon-dad.png"),
            ("week1", "images/week1.png"),
            ("diff_easy", "images/diff_easy.png"),
            ("diff_normal", "images/diff_normal.png"),
            ("diff_hard", "images/diff_hard.png"),
            ("ready", "images/ready.png"),
            ("set", "images/set.png"),
            ("go", "images/go.png"),
            ("sick", "images/sick.png"),
            ("good", "images/good.png"),
            ("bad", "images/bad.png"),
            ("shit", "images/shit.png"),
        ];
        for (key, rel) in images {
            if let Some(bytes) = store.read_bytes(rel) {
                if let Some(tex) = load_png_texture(&bytes) {
                    game.sprites.tex.insert(key.to_string(), tex);
                }
            }
        }

        let sheets: &[(&str, &str, &str, &[(&str, &str)])] = &[
            ("logoBumpin", "images/logoBumpin.png", "images/logoBumpin.xml", &[("bump", "logo bumpin")]),
            ("notes", "images/NOTE_assets.png", "images/NOTE_assets.xml", &[("purple", "purple0")]),
            ("dad", "images/dad.png", "images/dad.xml", &[("idle", "idle0")]),
            ("bf", "images/bf.png", "images/bf.xml", &[("idle", "idle0")]),
            ("gf", "images/gf.png", "images/gf.xml", &[("idle", "idle0")]),
            ("menu_story_mode", "images/menu_story_mode.png", "images/menu_story_mode.xml", &[("idle", "storymode idle"), ("selected", "storymode selected")]),
            ("menu_freeplay", "images/menu_freeplay.png", "images/menu_freeplay.xml", &[("idle", "freeplay idle"), ("selected", "freeplay selected")]),
            ("menu_options", "images/menu_options.png", "images/menu_options.xml", &[("idle", "options idle"), ("selected", "options selected")]),
            ("menu_credits", "images/menu_credits.png", "images/menu_credits.xml", &[("idle", "credits idle"), ("selected", "credits selected")]),
        ];
        for (key, png_rel, xml_rel, anims) in sheets {
            if let (Some(png), Some(xml)) = (store.read_bytes(png_rel), store.read_string(xml_rel)) {
                if let Some(tex) = load_png_texture(&png) {
                    if let Ok(mut atlas) = SparrowAtlas::parse_xml(&xml, tex.id, tex.w, tex.h) {
                        for (aname, prefix) in *anims {
                            atlas.add_prefix_anim(aname, prefix);
                        }
                        game.sprites.atlases.insert((*key).to_string(), atlas);
                    }
                }
            }
        }
    }

    fn flush_actions(store: &AssetStore, audio: &AudioEngine, game: &mut Game) {
        let actions: Vec<GameAction> = game.pending_actions.drain(..).collect();
        for act in actions {
            match act {
                GameAction::PlayMusic { rel_path, looped } => {
                    if let Some(bytes) = store.read_bytes(&rel_path) {
                        audio.play_music_bytes(&bytes, looped);
                    }
                }
                GameAction::PlaySongStems { inst_path, voices_path } => {
                    if let Some(inst) = store.read_bytes(&inst_path) {
                        let voices = voices_path.and_then(|p| store.read_bytes(&p));
                        audio.play_song_stems(&inst, voices.as_deref());
                    }
                }
                GameAction::PlaySfx { rel_path } => {
                    if let Some(bytes) = store.read_bytes(&rel_path) {
                        audio.play_sfx_bytes(&bytes);
                    }
                }
                GameAction::PauseAudio => audio.pause(),
                GameAction::ResumeAudio => audio.resume(),
            }
        }
    }

    #[no_mangle]
    pub fn android_main(app: AndroidApp) {
        android_logger::init_once(
            android_logger::Config::default()
                .with_max_level(log::LevelFilter::Info)
                .with_tag("fnf-vslice-rs"),
        );
        log::info!("Starting FNF V-Slice Rust Engine (GLES 3.0, sensorLandscape)");

        let asset_root = sync_apk_assets(&app);
        let store = AssetStore::new(asset_root);
        let mut game = Game::new(&store);
        let mut audio = AudioEngine::new();
        audio.start_aaudio();

        let mut egl: Option<EglState> = None;
        let mut renderer: Option<GlesRenderer> = None;
        let mut queue = DrawQueue::new();
        let mut screen_w = 1280i32;
        let mut screen_h = 720i32;
        let mut last = Instant::now();
        let mut quit = false;
        let mut paused = false;

        while !quit {
            app.poll_events(Some(Duration::from_millis(4)), |ev| match ev {
                PollEvent::Main(MainEvent::InitWindow { .. }) => {
                    if let Some(win) = app.native_window() {
                        unsafe {
                            let ptr = win.ptr().as_ptr() as *mut c_void;
                            if let Some(ref mut e) = egl {
                                e.recreate_surface(ptr);
                            } else {
                                egl = EglState::init(ptr);
                                if egl.is_some() {
                                    renderer = GlesRenderer::new().ok();
                                    load_bundled_sprites(&store, &mut game);
                                }
                            }
                            if let Some(ref e) = egl {
                                let (w, h) = e.size();
                                screen_w = w;
                                screen_h = h;
                            }
                        }
                    }
                }
                PollEvent::Main(MainEvent::TerminateWindow { .. }) => {}
                PollEvent::Main(MainEvent::Pause) => {
                    paused = true;
                    audio.pause();
                }
                PollEvent::Main(MainEvent::Resume { .. }) => {
                    paused = false;
                    // Critical Infinix Hot 9 Play fix: restart AAudio stream on Resume
                    audio.start_aaudio();
                    if game.screen == crate::game::Screen::Title
                        || game.screen == crate::game::Screen::MainMenu
                    {
                        if let Some(b) = store.read_bytes(&game.menu_music_path) {
                            audio.play_music_bytes(&b, true);
                        }
                    } else if game.screen == crate::game::Screen::Gameplay {
                        audio.resume();
                    }
                }
                PollEvent::Main(MainEvent::Destroy) => {
                    quit = true;
                }
                _ => {}
            });

            if let Ok(mut iter) = app.input_events_iter() {
                while iter.next(|ev| {
                    if let InputEvent::MotionEvent(me) = ev {
                        let action = me.action();
                        let idx = me.pointer_index();
                        let p = me.pointer_at_index(idx);
                        let vx = (p.x() / screen_w.max(1) as f32) * VIRTUAL_W;
                        let vy = (p.y() / screen_h.max(1) as f32) * VIRTUAL_H;
                        match action {
                            MotionAction::Down | MotionAction::PointerDown => {
                                game.handle_pointer_down(&store, vx, vy);
                            }
                            MotionAction::Up | MotionAction::PointerUp | MotionAction::Cancel => {
                                game.handle_pointer_up(vx);
                            }
                            _ => {}
                        }
                        return InputStatus::Handled;
                    }
                    InputStatus::Unhandled
                }) {}
            }

            flush_actions(&store, &audio, &mut game);

            let now = Instant::now();
            let dt = (now - last).as_secs_f32().min(0.05);
            last = now;

            if !paused {
                let song_ms = if game.screen == crate::game::Screen::Gameplay {
                    Some(audio.song_time_ms())
                } else {
                    None
                };
                game.update(dt, song_ms);
            }

            if let (Some(ref e), Some(ref mut r)) = (&egl, &mut renderer) {
                unsafe {
                    if !e.surface.is_null() {
                        let (w, h) = e.size();
                        screen_w = w;
                        screen_h = h;
                        game.render(&mut queue);
                        r.render(&queue, screen_w, screen_h);
                        eglSwapBuffers(e.display, e.surface);
                    }
                }
            }
        }
        audio.stop_aaudio();
    }
}
