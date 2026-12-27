//! OGG Vorbis decoder (via `lewton`) + 3-tier AAudio fallback mixer for Android 10 (Infinix Hot 9 Play).
//! Tiers:
//!   1. PCM_FLOAT + LOW_LATENCY
//!   2. PCM_FLOAT + NONE
//!   3. PCM_I16   + NONE

use lewton::inside_ogg::OggStreamReader;
use std::io::Cursor;
use std::sync::{Arc, Mutex};

#[derive(Default)]
pub struct DecodedAudio {
    pub sample_rate: u32,
    pub channels: u16,
    pub samples: Vec<f32>, // interleaved stereo f32
}

pub fn decode_ogg_to_stereo_f32(bytes: &[u8]) -> Result<DecodedAudio, String> {
    let cursor = Cursor::new(bytes);
    let mut reader = OggStreamReader::new(cursor).map_err(|e| format!("OGG open: {e}"))?;
    let sr = reader.ident_hdr.audio_sample_rate;
    let ch = reader.ident_hdr.audio_channels as usize;
    let mut out = Vec::new();
    while let Some(packet) = reader
        .read_dec_packet_itl()
        .map_err(|e| format!("OGG decode: {e}"))?
    {
        if ch == 1 {
            for s in packet {
                let v = s as f32 / 32768.0;
                out.push(v);
                out.push(v);
            }
        } else {
            for frame in packet.chunks(ch) {
                let l = frame[0] as f32 / 32768.0;
                let r = if ch > 1 { frame[1] as f32 / 32768.0 } else { l };
                out.push(l);
                out.push(r);
            }
        }
    }
    Ok(DecodedAudio {
        sample_rate: sr,
        channels: 2,
        samples: out,
    })
}

pub struct MixerState {
    pub music_samples: Vec<f32>,
    pub music_pos: usize,
    pub music_loop: bool,
    pub music_playing: bool,
    pub music_volume: f32,
    pub voices_samples: Vec<f32>,
    pub voices_pos: usize,
    pub sfx_queue: Vec<(Vec<f32>, usize)>,
    pub sfx_volume: f32,
    pub song_time_ms: f64,
    pub sample_rate: u32,
}

impl Default for MixerState {
    fn default() -> Self {
        Self {
            music_samples: Vec::new(),
            music_pos: 0,
            music_loop: true,
            music_playing: false,
            music_volume: 0.75,
            voices_samples: Vec::new(),
            voices_pos: 0,
            sfx_queue: Vec::new(),
            sfx_volume: 0.85,
            song_time_ms: 0.0,
            sample_rate: 48000,
        }
    }
}

impl MixerState {
    pub fn mix_stereo(&mut self, out: &mut [f32]) {
        let frames = out.len() / 2;
        for f in 0..frames {
            let mut l = 0.0f32;
            let mut r = 0.0f32;
            if self.music_playing && !self.music_samples.is_empty() {
                if self.music_pos + 1 < self.music_samples.len() {
                    l += self.music_samples[self.music_pos] * self.music_volume;
                    r += self.music_samples[self.music_pos + 1] * self.music_volume;
                    self.music_pos += 2;
                    self.song_time_ms += 1000.0 / (self.sample_rate.max(1) as f64);
                } else if self.music_loop {
                    self.music_pos = 0;
                } else {
                    self.music_playing = false;
                }
            }
            if self.music_playing && !self.voices_samples.is_empty() && self.voices_pos + 1 < self.voices_samples.len() {
                l += self.voices_samples[self.voices_pos] * self.music_volume;
                r += self.voices_samples[self.voices_pos + 1] * self.music_volume;
                self.voices_pos += 2;
            }
            let mut sfx_i = 0;
            while sfx_i < self.sfx_queue.len() {
                let (ref buf, ref mut pos) = self.sfx_queue[sfx_i];
                if *pos + 1 < buf.len() {
                    l += buf[*pos] * self.sfx_volume;
                    r += buf[*pos + 1] * self.sfx_volume;
                    *pos += 2;
                    sfx_i += 1;
                } else {
                    self.sfx_queue.swap_remove(sfx_i);
                }
            }
            out[f * 2] = l.clamp(-1.0, 1.0);
            out[f * 2 + 1] = r.clamp(-1.0, 1.0);
        }
    }
}

pub struct AudioEngine {
    pub mixer: Arc<Mutex<MixerState>>,
    #[cfg(target_os = "android")]
    stream_ptr: usize,
}

impl Default for AudioEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl AudioEngine {
    pub fn new() -> Self {
        Self {
            mixer: Arc::new(Mutex::new(MixerState::default())),
            #[cfg(target_os = "android")]
            stream_ptr: 0,
        }
    }

    pub fn play_music_bytes(&self, bytes: &[u8], looped: bool) {
        if let Ok(decoded) = decode_ogg_to_stereo_f32(bytes) {
            if let Ok(mut m) = self.mixer.lock() {
                m.sample_rate = decoded.sample_rate.max(8000);
                m.music_samples = decoded.samples;
                m.voices_samples.clear();
                m.music_pos = 0;
                m.voices_pos = 0;
                m.song_time_ms = 0.0;
                m.music_loop = looped;
                m.music_playing = true;
            }
        }
    }

    pub fn play_song_stems(&self, inst_bytes: &[u8], voice_bytes: Option<&[u8]>) {
        if let Ok(inst) = decode_ogg_to_stereo_f32(inst_bytes) {
            let voices = voice_bytes
                .and_then(|b| decode_ogg_to_stereo_f32(b).ok())
                .map(|d| d.samples)
                .unwrap_or_default();
            if let Ok(mut m) = self.mixer.lock() {
                m.sample_rate = inst.sample_rate.max(8000);
                m.music_samples = inst.samples;
                m.voices_samples = voices;
                m.music_pos = 0;
                m.voices_pos = 0;
                m.song_time_ms = 0.0;
                m.music_loop = false;
                m.music_playing = true;
            }
        }
    }

    pub fn play_sfx_bytes(&self, bytes: &[u8]) {
        if let Ok(decoded) = decode_ogg_to_stereo_f32(bytes) {
            if let Ok(mut m) = self.mixer.lock() {
                m.sfx_queue.push((decoded.samples, 0));
            }
        }
    }

    pub fn pause(&self) {
        if let Ok(mut m) = self.mixer.lock() {
            m.music_playing = false;
        }
    }

    pub fn resume(&self) {
        if let Ok(mut m) = self.mixer.lock() {
            if !m.music_samples.is_empty() {
                m.music_playing = true;
            }
        }
    }

    pub fn song_time_ms(&self) -> f64 {
        self.mixer.lock().map(|m| m.song_time_ms).unwrap_or(0.0)
    }

    #[cfg(target_os = "android")]
    pub fn start_aaudio(&mut self) {
        self.stop_aaudio();
        if let Some(ptr) = android_aaudio::open_with_3tier_fallback(Arc::clone(&self.mixer)) {
            self.stream_ptr = ptr;
        }
    }

    #[cfg(target_os = "android")]
    pub fn stop_aaudio(&mut self) {
        if self.stream_ptr != 0 {
            android_aaudio::close(self.stream_ptr);
            self.stream_ptr = 0;
        }
    }
}

#[cfg(target_os = "android")]
mod android_aaudio {
    use super::MixerState;
    use core::ffi::c_void;
    use std::sync::{Arc, Mutex};

    const AAUDIO_FORMAT_PCM_I16: i32 = 1;
    const AAUDIO_FORMAT_PCM_FLOAT: i32 = 2;
    const AAUDIO_PERFORMANCE_MODE_NONE: i32 = 10;
    const AAUDIO_PERFORMANCE_MODE_LOW_LATENCY: i32 = 12;
    const AAUDIO_CALLBACK_RESULT_CONTINUE: i32 = 0;

    type DataCallback = extern "C" fn(*mut c_void, *mut c_void, *mut c_void, i32) -> i32;

    #[link(name = "aaudio")]
    extern "C" {
        fn AAudio_createStreamBuilder(builder: *mut *mut c_void) -> i32;
        fn AAudioStreamBuilder_setFormat(builder: *mut c_void, format: i32);
        fn AAudioStreamBuilder_setChannelCount(builder: *mut c_void, count: i32);
        fn AAudioStreamBuilder_setSampleRate(builder: *mut c_void, rate: i32);
        fn AAudioStreamBuilder_setPerformanceMode(builder: *mut c_void, mode: i32);
        fn AAudioStreamBuilder_setDataCallback(
            builder: *mut c_void,
            cb: DataCallback,
            user_data: *mut c_void,
        );
        fn AAudioStreamBuilder_openStream(builder: *mut c_void, stream: *mut *mut c_void) -> i32;
        fn AAudioStreamBuilder_delete(builder: *mut c_void) -> i32;
        fn AAudioStream_requestStart(stream: *mut c_void) -> i32;
        fn AAudioStream_requestStop(stream: *mut c_void) -> i32;
        fn AAudioStream_close(stream: *mut c_void) -> i32;
    }

    struct CallbackCtx {
        mixer: Arc<Mutex<MixerState>>,
        is_i16: bool,
    }

    extern "C" fn aaudio_cb(
        _stream: *mut c_void,
        user_data: *mut c_void,
        audio_data: *mut c_void,
        num_frames: i32,
    ) -> i32 {
        let frames = num_frames.max(0) as usize;
        let samples = frames * 2;
        let ctx = unsafe { &*(user_data as *const CallbackCtx) };
        let mut scratch = vec![0.0f32; samples];
        if let Ok(mut m) = ctx.mixer.try_lock() {
            m.mix_stereo(&mut scratch);
        }
        unsafe {
            if ctx.is_i16 {
                let out = core::slice::from_raw_parts_mut(audio_data as *mut i16, samples);
                for i in 0..samples {
                    out[i] = (scratch[i] * 32767.0).clamp(-32768.0, 32767.0) as i16;
                }
            } else {
                let out = core::slice::from_raw_parts_mut(audio_data as *mut f32, samples);
                out.copy_from_slice(&scratch);
            }
        }
        AAUDIO_CALLBACK_RESULT_CONTINUE
    }

    pub fn open_with_3tier_fallback(mixer: Arc<Mutex<MixerState>>) -> Option<usize> {
        let tiers = [
            (AAUDIO_FORMAT_PCM_FLOAT, AAUDIO_PERFORMANCE_MODE_LOW_LATENCY, false, "PCM_FLOAT+LOW_LATENCY"),
            (AAUDIO_FORMAT_PCM_FLOAT, AAUDIO_PERFORMANCE_MODE_NONE, false, "PCM_FLOAT+NONE"),
            (AAUDIO_FORMAT_PCM_I16, AAUDIO_PERFORMANCE_MODE_NONE, true, "PCM_I16+NONE"),
        ];
        for (fmt, mode, is_i16, label) in tiers {
            unsafe {
                let mut builder: *mut c_void = core::ptr::null_mut();
                if AAudio_createStreamBuilder(&mut builder) != 0 || builder.is_null() {
                    continue;
                }
                let ctx = Box::new(CallbackCtx {
                    mixer: Arc::clone(&mixer),
                    is_i16,
                });
                let ctx_ptr = Box::into_raw(ctx) as *mut c_void;
                AAudioStreamBuilder_setFormat(builder, fmt);
                AAudioStreamBuilder_setChannelCount(builder, 2);
                AAudioStreamBuilder_setSampleRate(builder, 48000);
                AAudioStreamBuilder_setPerformanceMode(builder, mode);
                AAudioStreamBuilder_setDataCallback(builder, aaudio_cb, ctx_ptr);
                let mut stream: *mut c_void = core::ptr::null_mut();
                let open_rc = AAudioStreamBuilder_openStream(builder, &mut stream);
                AAudioStreamBuilder_delete(builder);
                if open_rc == 0 && !stream.is_null() {
                    if AAudioStream_requestStart(stream) == 0 {
                        log::info!("AAudio started using tier: {label}");
                        return Some(stream as usize);
                    }
                    AAudioStream_close(stream);
                }
                let _ = Box::from_raw(ctx_ptr as *mut CallbackCtx);
                log::warn!("AAudio tier {label} failed (rc={open_rc})");
            }
        }
        None
    }

    pub fn close(stream_ptr: usize) {
        if stream_ptr != 0 {
            unsafe {
                let s = stream_ptr as *mut c_void;
                AAudioStream_requestStop(s);
                AAudioStream_close(s);
            }
        }
    }
}
