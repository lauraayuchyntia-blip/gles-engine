//! Pure-Rust multi-track audio engine:
//! - Mixes `inst` + `voices_player` + `voices_opponent` + one-shot SFX
//! - Independent Master / Inst / Voices volume & player-voice muting on miss
//! - OGG Vorbis (`lewton` + `ogg`) & 16-bit PCM WAV decoding
//! - Procedural synth backing & countdown/miss/menu SFX
//! - Native Android `AAudio` 48 kHz stereo output with 3-tier compatibility fallback:
//!   1. PCM_FLOAT + LOW_LATENCY
//!   2. PCM_FLOAT + NONE (safe for MediaTek / Android 10)
//!   3. PCM_I16   + NONE (universal fallback)

use crate::core::constants::{AUDIO_CHANNELS, AUDIO_SAMPLE_RATE};
use std::fs::File;
use std::path::Path;
use std::sync::{
    atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering},
    Arc, Mutex,
};

#[derive(Clone, Default)]
pub struct AudioTrack {
    pub samples: Arc<Vec<f32>>,
    pub duration_ms: f64,
}

#[derive(Clone)]
struct ActiveSfx {
    samples: Arc<Vec<f32>>,
    cursor: usize,
    gain: f32,
}

#[derive(Clone, Copy)]
pub enum SfxKind {
    Scroll,
    Confirm,
    Cancel,
    Countdown3,
    Countdown2,
    Countdown1,
    CountdownGo,
    Miss,
}

pub struct MixerState {
    pub inst: Option<AudioTrack>,
    pub voices_player: Option<AudioTrack>,
    pub voices_opponent: Option<AudioTrack>,
    pub sfx_queue: Vec<ActiveSfx>,
}

pub struct AudioEngine {
    playing: Arc<AtomicBool>,
    looping: Arc<AtomicBool>,
    player_voice_muted: Arc<AtomicBool>,
    position_frames: Arc<AtomicUsize>,
    master_vol_bits: Arc<AtomicU32>,
    inst_vol_bits: Arc<AtomicU32>,
    voices_vol_bits: Arc<AtomicU32>,
    mixer: Arc<Mutex<MixerState>>,
    #[cfg(target_os = "android")]
    stream: Option<android_aaudio::AAudioHandle>,
}

impl Default for AudioEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl AudioEngine {
    pub fn new() -> Self {
        let playing = Arc::new(AtomicBool::new(false));
        let looping = Arc::new(AtomicBool::new(false));
        let player_voice_muted = Arc::new(AtomicBool::new(false));
        let position_frames = Arc::new(AtomicUsize::new(0));
        let master_vol_bits = Arc::new(AtomicU32::new(0.85f32.to_bits()));
        let inst_vol_bits = Arc::new(AtomicU32::new(0.90f32.to_bits()));
        let voices_vol_bits = Arc::new(AtomicU32::new(1.0f32.to_bits()));
        let mixer = Arc::new(Mutex::new(MixerState {
            inst: None,
            voices_player: None,
            voices_opponent: None,
            sfx_queue: Vec::new(),
        }));

        #[cfg(target_os = "android")]
        let stream = android_aaudio::start_stream(
            playing.clone(),
            looping.clone(),
            player_voice_muted.clone(),
            position_frames.clone(),
            master_vol_bits.clone(),
            inst_vol_bits.clone(),
            voices_vol_bits.clone(),
            mixer.clone(),
        );

        Self {
            playing,
            looping,
            player_voice_muted,
            position_frames,
            master_vol_bits,
            inst_vol_bits,
            voices_vol_bits,
            mixer,
            #[cfg(target_os = "android")]
            stream,
        }
    }

    pub fn load_song_tracks(
        &mut self,
        inst_path: Option<&Path>,
        voices_player_path: Option<&Path>,
        voices_opponent_path: Option<&Path>,
        bpm: f64,
        duration_ms: f64,
    ) {
        let inst = match inst_path {
            Some(p) => match decode_audio_file(p) {
                Ok(t) => {
                    log::info!("Loaded inst: {} ({:.1}s)", p.display(), t.duration_ms / 1000.0);
                    t
                }
                Err(e) => {
                    log::warn!("Failed to decode inst {}: {e}; using synth fallback", p.display());
                    synthesize_demo_track(bpm, duration_ms)
                }
            },
            None => synthesize_demo_track(bpm, duration_ms),
        };
        let voices_player = voices_player_path.and_then(|p| match decode_audio_file(p) {
            Ok(t) => {
                log::info!("Loaded player voices: {} ({:.1}s)", p.display(), t.duration_ms / 1000.0);
                Some(t)
            }
            Err(e) => {
                log::warn!("Failed to decode player voices {}: {e}", p.display());
                None
            }
        });
        let voices_opponent = voices_opponent_path.and_then(|p| match decode_audio_file(p) {
            Ok(t) => {
                log::info!("Loaded opponent voices: {} ({:.1}s)", p.display(), t.duration_ms / 1000.0);
                Some(t)
            }
            Err(e) => {
                log::warn!("Failed to decode opponent voices {}: {e}", p.display());
                None
            }
        });

        if let Ok(mut m) = self.mixer.lock() {
            m.inst = Some(inst);
            m.voices_player = voices_player;
            m.voices_opponent = voices_opponent;
        }
        self.player_voice_muted.store(false, Ordering::Relaxed);
        self.looping.store(false, Ordering::Relaxed);
        self.position_frames.store(0, Ordering::SeqCst);
    }

    pub fn load_menu_music(&mut self, path: &Path) -> bool {
        let track = match decode_audio_file(path) {
            Ok(t) => t,
            Err(e) => {
                log::error!("Failed to load menu music {}: {e}", path.display());
                return false;
            }
        };
        log::info!(
            "Loaded menu music: {} ({:.1}s)",
            path.display(),
            track.duration_ms / 1000.0
        );
        if let Ok(mut m) = self.mixer.lock() {
            m.inst = Some(track);
            m.voices_player = None;
            m.voices_opponent = None;
        }
        self.player_voice_muted.store(false, Ordering::Relaxed);
        self.looping.store(true, Ordering::Relaxed);
        self.position_frames.store(0, Ordering::SeqCst);
        self.playing.store(true, Ordering::SeqCst);
        true
    }

    pub fn set_looping(&self, enabled: bool) {
        self.looping.store(enabled, Ordering::Relaxed);
    }

    pub fn play_sfx(&self, kind: SfxKind) {
        let (freq, dur_ms, gain) = match kind {
            SfxKind::Scroll => (520.0, 45.0, 0.14),
            SfxKind::Confirm => (740.0, 95.0, 0.18),
            SfxKind::Cancel => (280.0, 90.0, 0.16),
            SfxKind::Countdown3 => (392.0, 140.0, 0.22),
            SfxKind::Countdown2 => (440.0, 140.0, 0.22),
            SfxKind::Countdown1 => (493.88, 140.0, 0.22),
            SfxKind::CountdownGo => (783.99, 220.0, 0.26),
            SfxKind::Miss => (135.0, 120.0, 0.20),
        };
        let frames = ((dur_ms / 1000.0) * AUDIO_SAMPLE_RATE as f64) as usize;
        let mut buf = Vec::with_capacity(frames * AUDIO_CHANNELS);
        for i in 0..frames {
            let t = i as f32 / AUDIO_SAMPLE_RATE as f32;
            let env = (1.0 - (i as f32 / frames as f32)).powf(1.6);
            let s = (std::f32::consts::TAU * freq * t).sin() * env;
            buf.push(s);
            buf.push(s);
        }
        if let Ok(mut m) = self.mixer.try_lock() {
            m.sfx_queue.push(ActiveSfx {
                samples: Arc::new(buf),
                cursor: 0,
                gain,
            });
        }
    }

    pub fn set_player_voice_muted(&self, muted: bool) {
        self.player_voice_muted.store(muted, Ordering::Relaxed);
    }

    pub fn set_volumes(&self, master: f32, inst: f32, voices: f32) {
        self.master_vol_bits.store(master.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
        self.inst_vol_bits.store(inst.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
        self.voices_vol_bits.store(voices.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    }

    pub fn play(&self) {
        self.playing.store(true, Ordering::SeqCst);
    }

    pub fn pause(&self) {
        self.playing.store(false, Ordering::SeqCst);
    }

    pub fn stop(&self) {
        self.playing.store(false, Ordering::SeqCst);
        self.position_frames.store(0, Ordering::SeqCst);
        self.player_voice_muted.store(false, Ordering::Relaxed);
    }

    pub fn position_ms(&self) -> f64 {
        let frames = self.position_frames.load(Ordering::Relaxed) as f64;
        (frames / AUDIO_SAMPLE_RATE as f64) * 1000.0
    }

    pub fn is_active(&self) -> bool {
        #[cfg(target_os = "android")]
        {
            return self.stream.is_some();
        }
        #[cfg(not(target_os = "android"))]
        {
            false
        }
    }
}

pub fn decode_audio_file(path: &Path) -> Result<AudioTrack, String> {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "ogg" => decode_ogg(path),
        "wav" => decode_wav(path),
        _ => Err(format!("Unsupported audio format: {ext}")),
    }
}

fn decode_ogg(path: &Path) -> Result<AudioTrack, String> {
    let file = File::open(path).map_err(|e| format!("Failed to open OGG: {e}"))?;
    let mut reader = lewton::inside_ogg::OggStreamReader::new(file)
        .map_err(|e| format!("Invalid OGG stream: {e}"))?;
    let src_rate = reader.ident_hdr.audio_sample_rate;
    let src_ch = reader.ident_hdr.audio_channels as usize;

    let mut stereo = Vec::new();
    while let Some(pkt) = reader
        .read_dec_packet_itl()
        .map_err(|e| format!("OGG decode error: {e}"))?
    {
        if src_ch == 1 {
            for s in pkt {
                let f = s as f32 / 32768.0;
                stereo.push(f);
                stereo.push(f);
            }
        } else {
            for frame in pkt.chunks(src_ch) {
                let l = frame.first().copied().unwrap_or(0) as f32 / 32768.0;
                let r = frame.get(1).copied().unwrap_or(frame[0]) as f32 / 32768.0;
                stereo.push(l);
                stereo.push(r);
            }
        }
    }

    let resampled = resample_stereo(&stereo, src_rate, AUDIO_SAMPLE_RATE);
    let dur_ms = (resampled.len() / AUDIO_CHANNELS) as f64 / AUDIO_SAMPLE_RATE as f64 * 1000.0;
    Ok(AudioTrack {
        samples: Arc::new(resampled),
        duration_ms: dur_ms,
    })
}

fn decode_wav(path: &Path) -> Result<AudioTrack, String> {
    let data = std::fs::read(path).map_err(|e| format!("Failed to open WAV: {e}"))?;
    if data.len() < 44 || &data[0..4] != b"RIFF" || &data[8..12] != b"WAVE" {
        return Err("Invalid WAV header".into());
    }
    let ch = u16::from_le_bytes([data[22], data[23]]) as usize;
    let rate = u32::from_le_bytes([data[24], data[25], data[26], data[27]]);
    let bits = u16::from_le_bytes([data[34], data[35]]);
    if bits != 16 || ch == 0 {
        return Err("Only 16-bit PCM WAV supported".into());
    }
    let mut pos = 12;
    let mut pcm_slice = &data[44..];
    while pos + 8 <= data.len() {
        let id = &data[pos..pos + 4];
        let sz = u32::from_le_bytes([data[pos + 4], data[pos + 5], data[pos + 6], data[pos + 7]]) as usize;
        if id == b"data" {
            let end = (pos + 8 + sz).min(data.len());
            pcm_slice = &data[pos + 8..end];
            break;
        }
        pos += 8 + sz;
    }
    let mut stereo = Vec::with_capacity((pcm_slice.len() / (2 * ch)) * 2);
    for frame in pcm_slice.chunks(2 * ch) {
        if frame.len() < 2 {
            break;
        }
        let l = i16::from_le_bytes([frame[0], frame[1]]) as f32 / 32768.0;
        let r = if ch >= 2 && frame.len() >= 4 {
            i16::from_le_bytes([frame[2], frame[3]]) as f32 / 32768.0
        } else {
            l
        };
        stereo.push(l);
        stereo.push(r);
    }
    let resampled = resample_stereo(&stereo, rate, AUDIO_SAMPLE_RATE);
    let dur_ms = (resampled.len() / AUDIO_CHANNELS) as f64 / AUDIO_SAMPLE_RATE as f64 * 1000.0;
    Ok(AudioTrack {
        samples: Arc::new(resampled),
        duration_ms: dur_ms,
    })
}

fn resample_stereo(input: &[f32], src_rate: u32, dst_rate: u32) -> Vec<f32> {
    if src_rate == dst_rate || src_rate == 0 || input.is_empty() {
        return input.to_vec();
    }
    let src_frames = input.len() / 2;
    let dst_frames = ((src_frames as f64) * (dst_rate as f64 / src_rate as f64)) as usize;
    let mut out = Vec::with_capacity(dst_frames * 2);
    for i in 0..dst_frames {
        let pos = (i as f64) * (src_rate as f64 / dst_rate as f64);
        let idx = (pos as usize).min(src_frames.saturating_sub(1));
        out.push(input[idx * 2]);
        out.push(input[idx * 2 + 1]);
    }
    out
}

pub fn synthesize_demo_track(bpm: f64, duration_ms: f64) -> AudioTrack {
    let total_frames = ((duration_ms / 1000.0) * AUDIO_SAMPLE_RATE as f64) as usize;
    let mut buf = vec![0.0f32; total_frames * AUDIO_CHANNELS];
    let beat_sec = 60.0 / bpm.max(40.0);
    let start_sec = 1.8;
    let bass_freqs = [110.0f32, 110.0, 130.81, 146.83];

    for i in 0..total_frames {
        let t = i as f64 / AUDIO_SAMPLE_RATE as f64;
        if t < start_sec {
            continue;
        }
        let song_t = t - start_sec;
        let beat_idx = (song_t / beat_sec) as usize;
        let beat_phase = (song_t % beat_sec) as f32;
        let half_phase = (song_t % (beat_sec * 0.5)) as f32;

        let kick_env = (-beat_phase * 18.0).exp();
        let kick_freq = 48.0 + 95.0 * (-beat_phase * 28.0).exp();
        let kick = (std::f32::consts::TAU * kick_freq * beat_phase).sin() * kick_env * 0.34;

        let is_off = half_phase < beat_phase;
        let hat = if is_off {
            let n = ((i.wrapping_mul(1_103_515_245).wrapping_add(12_345)) & 0xFFFF) as f32 / 32768.0 - 1.0;
            n * (-half_phase * 42.0).exp() * 0.07
        } else {
            0.0
        };

        let bf = bass_freqs[(beat_idx / 4) % bass_freqs.len()];
        let bass = (std::f32::consts::TAU * bf * song_t as f32).sin() * (-beat_phase * 5.0).exp() * 0.14;
        let sample = (kick + hat + bass).clamp(-0.9, 0.9);
        buf[i * 2] = sample;
        buf[i * 2 + 1] = sample;
    }

    AudioTrack {
        samples: Arc::new(buf),
        duration_ms,
    }
}

#[cfg(target_os = "android")]
mod android_aaudio {
    use super::{MixerState, AUDIO_CHANNELS, AUDIO_SAMPLE_RATE};
    use std::ffi::c_void;
    use std::ptr;
    use std::sync::{
        atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering},
        Arc, Mutex,
    };

    type AAudioStreamBuilder = c_void;
    type AAudioStream = c_void;
    type AAudioDataCallback = Option<unsafe extern "C" fn(*mut AAudioStream, *mut c_void, *mut c_void, i32) -> i32>;

    const AAUDIO_OK: i32 = 0;
    const AAUDIO_CALLBACK_CONTINUE: i32 = 0;
    const AAUDIO_FORMAT_PCM_I16: i32 = 1;
    const AAUDIO_FORMAT_PCM_FLOAT: i32 = 2;
    const AAUDIO_PERFORMANCE_MODE_NONE: i32 = 10;
    const AAUDIO_PERFORMANCE_MODE_LOW_LATENCY: i32 = 12;
    const AAUDIO_DIRECTION_OUTPUT: i32 = 0;
    const AAUDIO_USAGE_GAME: i32 = 14;
    const AAUDIO_CONTENT_TYPE_MUSIC: i32 = 2;

    #[link(name = "aaudio")]
    extern "C" {
        fn AAudio_createStreamBuilder(builder: *mut *mut AAudioStreamBuilder) -> i32;
        fn AAudioStreamBuilder_setDirection(builder: *mut AAudioStreamBuilder, dir: i32);
        fn AAudioStreamBuilder_setSampleRate(builder: *mut AAudioStreamBuilder, rate: i32);
        fn AAudioStreamBuilder_setChannelCount(builder: *mut AAudioStreamBuilder, channels: i32);
        fn AAudioStreamBuilder_setFormat(builder: *mut AAudioStreamBuilder, format: i32);
        fn AAudioStreamBuilder_setPerformanceMode(builder: *mut AAudioStreamBuilder, mode: i32);
        fn AAudioStreamBuilder_setUsage(builder: *mut AAudioStreamBuilder, usage: i32);
        fn AAudioStreamBuilder_setContentType(builder: *mut AAudioStreamBuilder, content_type: i32);
        fn AAudioStreamBuilder_setDataCallback(builder: *mut AAudioStreamBuilder, cb: AAudioDataCallback, user_data: *mut c_void);
        fn AAudioStreamBuilder_openStream(builder: *mut AAudioStreamBuilder, stream: *mut *mut AAudioStream) -> i32;
        fn AAudioStreamBuilder_delete(builder: *mut AAudioStreamBuilder) -> i32;
        fn AAudioStream_requestStart(stream: *mut AAudioStream) -> i32;
        fn AAudioStream_requestStop(stream: *mut AAudioStream) -> i32;
        fn AAudioStream_close(stream: *mut AAudioStream) -> i32;
        fn AAudioStream_getFormat(stream: *mut AAudioStream) -> i32;
        fn AAudioStream_getSampleRate(stream: *mut AAudioStream) -> i32;
    }

    struct CallbackCtx {
        playing: Arc<AtomicBool>,
        looping: Arc<AtomicBool>,
        player_voice_muted: Arc<AtomicBool>,
        position_frames: Arc<AtomicUsize>,
        master_vol_bits: Arc<AtomicU32>,
        inst_vol_bits: Arc<AtomicU32>,
        voices_vol_bits: Arc<AtomicU32>,
        mixer: Arc<Mutex<MixerState>>,
        use_i16: bool,
        mix_scratch: Mutex<Vec<f32>>,
    }

    pub struct AAudioHandle {
        stream: *mut AAudioStream,
        _ctx: Box<CallbackCtx>,
    }

    fn mix_into_f32(ctx: &CallbackCtx, out: &mut [f32], n_frames: usize) {
        out.fill(0.0);
        let master = f32::from_bits(ctx.master_vol_bits.load(Ordering::Relaxed));
        let inst_vol = f32::from_bits(ctx.inst_vol_bits.load(Ordering::Relaxed));
        let voices_vol = f32::from_bits(ctx.voices_vol_bits.load(Ordering::Relaxed));
        let mute_p = ctx.player_voice_muted.load(Ordering::Relaxed);

        if let Ok(mut m) = ctx.mixer.try_lock() {
            if ctx.playing.load(Ordering::Relaxed) {
                let start_frame = ctx.position_frames.load(Ordering::Relaxed);
                for f in 0..n_frames {
                    let idx = (start_frame + f) * AUDIO_CHANNELS;
                    let (mut l, mut r) = (0.0f32, 0.0f32);
                    if let Some(inst) = &m.inst {
                        if idx + 1 < inst.samples.len() {
                            l += inst.samples[idx] * inst_vol;
                            r += inst.samples[idx + 1] * inst_vol;
                        }
                    }
                    if !mute_p {
                        if let Some(vp) = &m.voices_player {
                            if idx + 1 < vp.samples.len() {
                                l += vp.samples[idx] * voices_vol;
                                r += vp.samples[idx + 1] * voices_vol;
                            }
                        }
                    }
                    if let Some(vo) = &m.voices_opponent {
                        if idx + 1 < vo.samples.len() {
                            l += vo.samples[idx] * voices_vol;
                            r += vo.samples[idx + 1] * voices_vol;
                        }
                    }
                    out[f * 2] += l;
                    out[f * 2 + 1] += r;
                }
                let mut next_frame = start_frame + n_frames;
                if ctx.looping.load(Ordering::Relaxed) {
                    if let Some(inst) = &m.inst {
                        let total = inst.samples.len() / AUDIO_CHANNELS;
                        if total > 0 && next_frame >= total {
                            next_frame %= total;
                        }
                    }
                }
                ctx.position_frames.store(next_frame, Ordering::Relaxed);
            }

            m.sfx_queue.retain_mut(|sfx| {
                let rem = (sfx.samples.len().saturating_sub(sfx.cursor)) / AUDIO_CHANNELS;
                let take = n_frames.min(rem);
                for f in 0..take {
                    let si = sfx.cursor + f * AUDIO_CHANNELS;
                    out[f * 2] += sfx.samples[si] * sfx.gain;
                    out[f * 2 + 1] += sfx.samples[si + 1] * sfx.gain;
                }
                sfx.cursor += take * AUDIO_CHANNELS;
                sfx.cursor < sfx.samples.len()
            });
        }

        for s in out.iter_mut() {
            *s = (*s * master).clamp(-0.98, 0.98);
        }
    }

    unsafe extern "C" fn data_cb(_stream: *mut AAudioStream, user_data: *mut c_void, audio_data: *mut c_void, num_frames: i32) -> i32 {
        let ctx = &*(user_data as *const CallbackCtx);
        let n_frames = num_frames.max(0) as usize;
        let total_samples = n_frames * AUDIO_CHANNELS;

        if ctx.use_i16 {
            let out_i16 = std::slice::from_raw_parts_mut(audio_data as *mut i16, total_samples);
            if let Ok(mut tmp) = ctx.mix_scratch.try_lock() {
                if tmp.len() < total_samples {
                    tmp.resize(total_samples, 0.0);
                }
                mix_into_f32(ctx, &mut tmp[..total_samples], n_frames);
                for i in 0..total_samples {
                    out_i16[i] = (tmp[i] * 32767.0) as i16;
                }
            } else {
                out_i16.fill(0);
            }
        } else {
            let out_f32 = std::slice::from_raw_parts_mut(audio_data as *mut f32, total_samples);
            mix_into_f32(ctx, out_f32, n_frames);
        }

        AAUDIO_CALLBACK_CONTINUE
    }

    unsafe fn try_open(
        ctx_ptr: *mut c_void,
        format: i32,
        perf_mode: i32,
    ) -> Result<*mut AAudioStream, i32> {
        let mut builder: *mut AAudioStreamBuilder = ptr::null_mut();
        let rc = AAudio_createStreamBuilder(&mut builder);
        if rc != AAUDIO_OK || builder.is_null() {
            return Err(rc);
        }
        AAudioStreamBuilder_setDirection(builder, AAUDIO_DIRECTION_OUTPUT);
        AAudioStreamBuilder_setSampleRate(builder, AUDIO_SAMPLE_RATE as i32);
        AAudioStreamBuilder_setChannelCount(builder, AUDIO_CHANNELS as i32);
        AAudioStreamBuilder_setFormat(builder, format);
        AAudioStreamBuilder_setPerformanceMode(builder, perf_mode);
        AAudioStreamBuilder_setUsage(builder, AAUDIO_USAGE_GAME);
        AAudioStreamBuilder_setContentType(builder, AAUDIO_CONTENT_TYPE_MUSIC);
        AAudioStreamBuilder_setDataCallback(builder, Some(data_cb), ctx_ptr);
        let mut stream: *mut AAudioStream = ptr::null_mut();
        let res = AAudioStreamBuilder_openStream(builder, &mut stream);
        AAudioStreamBuilder_delete(builder);
        if res != AAUDIO_OK || stream.is_null() {
            Err(res)
        } else {
            Ok(stream)
        }
    }

    pub fn start_stream(
        playing: Arc<AtomicBool>,
        looping: Arc<AtomicBool>,
        player_voice_muted: Arc<AtomicBool>,
        position_frames: Arc<AtomicUsize>,
        master_vol_bits: Arc<AtomicU32>,
        inst_vol_bits: Arc<AtomicU32>,
        voices_vol_bits: Arc<AtomicU32>,
        mixer: Arc<Mutex<MixerState>>,
    ) -> Option<AAudioHandle> {
        let mut ctx = Box::new(CallbackCtx {
            playing,
            looping,
            player_voice_muted,
            position_frames,
            master_vol_bits,
            inst_vol_bits,
            voices_vol_bits,
            mixer,
            use_i16: false,
            mix_scratch: Mutex::new(vec![0.0f32; 2048]),
        });

        let attempts = [
            (AAUDIO_FORMAT_PCM_FLOAT, AAUDIO_PERFORMANCE_MODE_LOW_LATENCY, "PCM_FLOAT+LOW_LATENCY"),
            (AAUDIO_FORMAT_PCM_FLOAT, AAUDIO_PERFORMANCE_MODE_NONE, "PCM_FLOAT+NONE"),
            (AAUDIO_FORMAT_PCM_I16, AAUDIO_PERFORMANCE_MODE_NONE, "PCM_I16+NONE"),
        ];

        for (fmt, mode, label) in attempts {
            ctx.use_i16 = fmt == AAUDIO_FORMAT_PCM_I16;
            let ctx_ptr = &mut *ctx as *mut CallbackCtx as *mut c_void;
            unsafe {
                match try_open(ctx_ptr, fmt, mode) {
                    Ok(stream) => {
                        let actual_fmt = AAudioStream_getFormat(stream);
                        let actual_rate = AAudioStream_getSampleRate(stream);
                        ctx.use_i16 = actual_fmt == AAUDIO_FORMAT_PCM_I16;
                        let start_rc = AAudioStream_requestStart(stream);
                        if start_rc == AAUDIO_OK {
                            log::info!(
                                "AAudio started ({label}): fmt={actual_fmt} rate={actual_rate}"
                            );
                            return Some(AAudioHandle { stream, _ctx: ctx });
                        }
                        log::warn!("AAudio requestStart failed ({label}): rc={start_rc}");
                        AAudioStream_close(stream);
                    }
                    Err(e) => {
                        log::warn!("AAudio openStream failed ({label}): rc={e}");
                    }
                }
            }
        }
        log::error!("All AAudio stream configurations failed!");
        None
    }

    impl Drop for AAudioHandle {
        fn drop(&mut self) {
            unsafe {
                AAudioStream_requestStop(self.stream);
                AAudioStream_close(self.stream);
            }
        }
    }
}
