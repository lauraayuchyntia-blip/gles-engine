pub mod audio;
pub mod chart;
pub mod core;
pub mod cutscene;
pub mod game;
pub mod input;
pub mod modding;
pub mod render;
pub mod save;
pub mod scripting;

#[cfg(target_os = "android")]
mod android_entry {
    use crate::core::constants::{DESIGN_HEIGHT, DESIGN_WIDTH};
    use crate::game::{Game, ScreenState};
    use crate::render::gles3::Gles3Context;
    use crate::save::SaveData;
    use android_activity::input::{InputEvent, KeyAction, Keycode, MotionAction};
    use android_activity::{AndroidApp, InputStatus, MainEvent, PollEvent};
    use std::ffi::CString;
    use std::io::Read;
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};

    /// Extracts bundled `assets/mods/fnf_official/` from the APK into `target_root`.
    /// Re-extracts automatically whenever `bundle_index.txt` changes across APK updates.
    fn extract_bundled_assets(app: &AndroidApp, target_root: &Path) {
        let mgr = app.asset_manager();
        let Ok(index_name) = CString::new("mods/fnf_official/bundle_index.txt") else {
            return;
        };
        let Some(mut index_asset) = mgr.open(&index_name) else {
            log::info!("No bundled fnf_official assets found in APK (using built-in demo songs).");
            return;
        };
        let mut index_text = String::new();
        if index_asset.read_to_string(&mut index_text).is_err() {
            return;
        }

        let local_index_path = target_root.join("bundle_index.txt");
        if let Ok(existing) = std::fs::read_to_string(&local_index_path) {
            if existing == index_text && target_root.join("mod.gmod.json").exists() {
                log::info!("Bundled fnf_official assets already up to date.");
                return;
            }
        }

        let mut extracted = 0usize;
        for line in index_text.lines() {
            let rel = line.trim();
            if rel.is_empty() {
                continue;
            }
            let asset_path = format!("mods/fnf_official/{rel}");
            let Ok(c_path) = CString::new(asset_path.as_str()) else {
                continue;
            };
            let Some(mut asset) = mgr.open(&c_path) else {
                log::warn!("Missing bundled asset inside APK: {asset_path}");
                continue;
            };
            let out_path = target_root.join(rel);
            if let Some(parent) = out_path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let mut buf = Vec::new();
            if asset.read_to_end(&mut buf).is_ok() && std::fs::write(&out_path, &buf).is_ok() {
                extracted += 1;
            }
        }
        let _ = std::fs::create_dir_all(target_root);
        let _ = std::fs::write(&local_index_path, &index_text);
        log::info!(
            "Extracted {extracted} bundled FNF asset files into {}",
            target_root.display()
        );
    }

    #[no_mangle]
    pub fn android_main(app: AndroidApp) {
        android_logger::init_once(
            android_logger::Config::default().with_max_level(log::LevelFilter::Info),
        );
        log::info!("Starting GLES ENGINE (OpenGL ES 3.0 / Pure Rust)");

        let mut mod_paths = Vec::new();
        let mut save_base: Option<PathBuf> = None;

        if let Some(internal) = app.internal_data_path() {
            let mods_dir = internal.join("mods");
            let _ = std::fs::create_dir_all(&mods_dir);
            extract_bundled_assets(&app, &mods_dir.join("fnf_official"));
            mod_paths.push(mods_dir);
            save_base = Some(internal.to_path_buf());
        }
        if let Some(ext) = app.external_data_path() {
            let p = ext.join("mods");
            let _ = std::fs::create_dir_all(&p);
            mod_paths.push(p);
            if save_base.is_none() {
                save_base = Some(ext.to_path_buf());
            }
        }
        mod_paths.push(PathBuf::from("/sdcard/Android/data/com.glesengine.fnf/files/mods"));
        let save_path = SaveData::default_path(save_base.as_deref());

        let mut game = Game::new(mod_paths, save_path);
        log::info!(
            "Audio active: {}, menu music: {:?}, sprites loaded: {}",
            game.audio.is_active(),
            game.menu_music_path,
            game.sprites.total_loaded()
        );
        let mut gl_ctx: Option<Gles3Context> = None;
        let mut last_frame = Instant::now();
        let mut should_quit = false;

        while !should_quit {
            let timeout = if gl_ctx.is_some() {
                Some(Duration::from_millis(0))
            } else {
                Some(Duration::from_millis(50))
            };

            app.poll_events(timeout, |event| match event {
                PollEvent::Main(MainEvent::InitWindow { .. }) => {
                    if let Some(win) = app.native_window() {
                        match unsafe { Gles3Context::init(win.ptr().as_ptr() as *mut std::ffi::c_void) } {
                            Ok(ctx) => {
                                log::info!("EGL/OpenGL ES 3.0 initialized ({}x{})", ctx.width, ctx.height);
                                gl_ctx = Some(ctx);
                            }
                            Err(e) => {
                                log::error!("Failed to initialize OpenGL ES 3.0: {e}");
                            }
                        }
                    }
                }
                PollEvent::Main(MainEvent::TerminateWindow { .. }) => {
                    gl_ctx = None;
                }
                PollEvent::Main(MainEvent::Pause) => {
                    if game.save.settings.auto_pause {
                        game.audio.pause();
                    }
                }
                PollEvent::Main(MainEvent::Resume { .. }) => {
                    if game.state != ScreenState::Play || !game.paused {
                        game.audio.play();
                    }
                }
                PollEvent::Main(MainEvent::Destroy) => {
                    should_quit = true;
                }
                _ => {}
            });

            if let Ok(mut iter) = app.input_events_iter() {
                let (win_w, win_h) = gl_ctx
                    .as_ref()
                    .map(|c| (c.width.max(1) as f32, c.height.max(1) as f32))
                    .unwrap_or((DESIGN_WIDTH, DESIGN_HEIGHT));

                while iter.next(|event| {
                    match event {
                        InputEvent::MotionEvent(me) => {
                            let action = me.action();
                            let idx = me.pointer_index();
                            let p = me.pointer_at_index(idx);
                            let x = (p.x() / win_w) * DESIGN_WIDTH;
                            let y = (p.y() / win_h) * DESIGN_HEIGHT;
                            let id = p.pointer_id();
                            match action {
                                MotionAction::Down | MotionAction::PointerDown => {
                                    game.input.on_touch_down(id, x, y, &game.save.settings.touch);
                                }
                                MotionAction::Move => {
                                    game.input.on_touch_move(id, x, y, &game.save.settings.touch);
                                }
                                MotionAction::Up | MotionAction::PointerUp => {
                                    game.input.on_touch_up(id);
                                }
                                MotionAction::Cancel => {
                                    game.input.clear_pointers();
                                }
                                _ => {}
                            }
                            InputStatus::Handled
                        }
                        InputEvent::KeyEvent(ke) => {
                            let down = ke.action() == KeyAction::Down;
                            match ke.key_code() {
                                Keycode::A | Keycode::DpadLeft | Keycode::D => {
                                    game.input.on_key_lane(0, down);
                                    if down { game.input.key_left = true; }
                                }
                                Keycode::S | Keycode::DpadDown | Keycode::F => {
                                    game.input.on_key_lane(1, down);
                                    if down { game.input.key_down = true; }
                                }
                                Keycode::W | Keycode::DpadUp | Keycode::J => {
                                    game.input.on_key_lane(2, down);
                                    if down { game.input.key_up = true; }
                                }
                                Keycode::DpadRight | Keycode::K => {
                                    game.input.on_key_lane(3, down);
                                    if down { game.input.key_right = true; }
                                }
                                Keycode::Enter | Keycode::Space | Keycode::ButtonA => {
                                    if down { game.input.key_confirm = true; }
                                }
                                Keycode::Back | Keycode::Escape | Keycode::ButtonB => {
                                    if down { game.input.key_back = true; }
                                }
                                _ => {}
                            }
                            InputStatus::Handled
                        }
                        _ => InputStatus::Unhandled,
                    }
                }) {}
            }

            let now = Instant::now();
            let dt = (now - last_frame).as_secs_f32();
            last_frame = now;

            game.update(dt);
            game.render();

            if let Some(ctx) = gl_ctx.as_mut() {
                for up in game.sprites.take_pending_uploads() {
                    unsafe {
                        ctx.upload_texture(
                            up.tex_id,
                            up.texture.width,
                            up.texture.height,
                            &up.texture.rgba,
                        );
                    }
                }
                unsafe {
                    ctx.render(
                        game.renderer.clear_color,
                        &game.renderer.vertices,
                        &game.renderer.tex_batches,
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::chart::{parse_gmod_song, parse_legacy_song, parse_vslice_song};
    use crate::core::conductor::Conductor;
    use crate::core::scoring::{judge_note, score_note, Judgement, ScoringSystem};
    use crate::render::atlas::parse_sparrow_xml_str;
    use crate::save::SaveData;

    #[test]
    fn test_pbot1_scoring_matches_vslice() {
        assert_eq!(score_note(0.0, ScoringSystem::Pbot1), 500);
        assert_eq!(score_note(4.9, ScoringSystem::Pbot1), 500);
        assert_eq!(judge_note(20.0, ScoringSystem::Pbot1), Judgement::Sick);
        assert_eq!(judge_note(70.0, ScoringSystem::Pbot1), Judgement::Good);
        assert_eq!(judge_note(110.0, ScoringSystem::Pbot1), Judgement::Bad);
        assert_eq!(judge_note(150.0, ScoringSystem::Pbot1), Judgement::Shit);
        assert_eq!(judge_note(180.0, ScoringSystem::Pbot1), Judgement::Miss);
        assert_eq!(score_note(180.0, ScoringSystem::Pbot1), -100);
    }

    #[test]
    fn test_conductor_bpm_beats() {
        let mut c = Conductor::new(120.0);
        assert!(c.update(0.0).beat_hit);
        assert_eq!(c.current_beat, 0);
        assert!(c.update(500.0).beat_hit);
        assert_eq!(c.current_beat, 1);
    }

    #[test]
    fn test_sparrow_xml_parser() {
        let xml = r#"
        <TextureAtlas imagePath="bf.png">
            <SubTexture name="BF idle dance0000" x="0" y="0" width="100" height="120" />
            <SubTexture name="BF idle dance0001" x="100" y="0" width="100" height="120" />
        </TextureAtlas>"#;
        let atlas = parse_sparrow_xml_str(xml);
        assert_eq!(atlas.image_path, "bf.png");
        assert_eq!(atlas.frames.len(), 2);
        assert!(atlas.frame_for_anim("BF idle dance", 0.0, 24.0, true).is_some());
    }

    #[test]
    fn test_save_data_highscores() {
        let mut save = SaveData::default();
        assert!(save.record_score("gles_beat", "normal", 15000, 96.5, "E", 40));
        assert!(!save.record_score("gles_beat", "normal", 12000, 90.0, "G", 30));
        assert_eq!(save.get_score("gles_beat", "normal").unwrap().score, 15000);
    }

    #[test]
    fn test_vslice_gmod_legacy_chart_parsers() {
        let vslice = r#"{
            "scrollSpeed": {"normal": 2.6},
            "notes": {"normal": [{"t": 1000, "d": 0, "l": 0}, {"t": 1500, "d": 5, "l": 250}]},
            "events": []
        }"#;
        let song = parse_vslice_song("test", None, vslice, "normal", "mod_a").unwrap();
        assert_eq!(song.notes.len(), 2);
        assert!(song.notes[0].is_player);
        assert!(!song.notes[1].is_player);

        let gmod = r#"{
            "id": "demo", "title": "Demo", "scroll_speed": 2.4,
            "notes": [{"time_ms": 500, "lane": 2, "is_player": true, "length_ms": 0}]
        }"#;
        assert_eq!(parse_gmod_song(gmod, None, "mod_b").unwrap().title, "Demo");

        let legacy = r#"{
            "song": {
                "song": "Bopeebo", "bpm": 100, "speed": 1.3,
                "notes": [{"mustHitSection": true, "sectionNotes": [[0, 0, 0], [500, 4, 0]]}]
            }
        }"#;
        assert_eq!(parse_legacy_song("bopeebo", legacy, "mod_c").unwrap().notes.len(), 2);
    }

    #[test]
    fn test_script_engine_and_dialogue() {
        use crate::scripting::{ScriptAction, ScriptEngine};
        use crate::cutscene::{DialogueLine, DialogueState};

        let mut se = ScriptEngine::new();
        se.exec_line("zoom 0.1");
        se.exec_line("banner HELLO WORLD");
        let actions = se.drain_actions();
        assert_eq!(actions.len(), 2);
        assert!(matches!(actions[0], ScriptAction::CameraZoom { .. }));

        let mut dlg = DialogueState {
            active: true,
            lines: vec![DialogueLine {
                speaker: "BF".into(),
                text: "Beep!".into(),
                color: [0.1, 0.8, 1.0, 1.0],
            }],
            current_index: 0,
            char_reveal: 10.0,
        };
        assert_eq!(dlg.visible_text(), "Beep!");
        assert!(dlg.advance());
        assert!(!dlg.active);
    }
}
