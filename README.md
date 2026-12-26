# gles engine (`gles engine.apk`)

Rewrite ringan *Friday Night Funkin'* (berdasarkan referensi `FunkinCrew/Funkin` V-Slice) dalam **100% Rust** dengan target rendering **OpenGL ES 3.0** (`#version 300 es`) dan output APK **`gles engine.apk`**.

## Fitur Utama
- **100% Rust Core**: `src/core` (`Conductor` BPM dinamis + time signature, `Scoring` PBOT1 sigmoid V-Slice / Week 7 / Legacy), `src/chart`, `src/modding`, `src/audio`, `src/input`, `src/render`, `src/game`.
- **Rendering Ringan OpenGL ES 3.0**: EGL 1.4 + GLES 3.0 batched 2D renderer (satu draw call per frame, zero GC, ramah VRAM PowerVR GE8320).
- **Audio Pure-Rust + Android AAudio**: Decode OGG Vorbis (`lewton`/`ogg`), 16-bit PCM WAV, generator synth beat built-in (bisa langsung dimainkan tanpa aset eksternal), dan output low-latency 48 kHz stereo via `libaaudio.so`.
- **Kontrol Mobile & Keyboard**: `4-Lane Hitbox` atau `Virtual Buttons` (skala & transparansi bisa diatur, formula sama persis antara UI dan in-game) + keyboard/gamepad (`A/S/W/D`, `D/F/J/K`, Arrow keys).
- **Kompatibilitas Android 10**: `minSdk 26`, `arm64-v8a` & `armeabi-v7a`, `extractNativeLibs="true"`, `useLegacyPackaging true`, signing v1 + v2.

## Format Mod: **GMod v1**
Letakkan folder mod di `/Android/data/com.glesengine.fnf/files/mods/`:

```text
mods/<nama_mod>/
  mod.gmod.json
  songs/<song_id>/
    song.gles.json      # Format native GMod (atau <id>-chart.json V-Slice / <id>.json Legacy)
    inst.ogg            # Opsional (otomatis synth jika tidak ada)
    voices_player.ogg   # Opsional
    voices_opponent.ogg # Opsional
  images/               # Disarankan PNG <= 1536 px (aman untuk PowerVR GE8320)
```

Selain **GMod v1**, engine ini juga otomatis membaca folder mod FNF V-Slice yang memiliki `_polymod_meta.json`.

## Build `gles engine.apk` via GitHub Actions
1. Upload/push isi proyek ini ke repositori GitHub.
2. Buka tab **Actions** → pilih workflow **Build gles engine.apk** (`.github/workflows/build-apk.yml`).
3. Download artifact **`gles-engine-apk`** berisi file **`gles engine.apk`**.
