# Friday Night Funkin' V-Slice — Rust + OpenGL ES 3.0 Android Port

Port native Rust + OpenGL ES 3.0 (`1280×720 sensorLandscape`) yang mereplikasi frontend & logika *Friday Night Funkin' V-Slice* (`FunkinCrew/Funkin`) dan otomatis mengambil aset resmi dari `FunkinCrew/funkin.assets` saat build di GitHub Actions.

## Fitur Utama
- **Orientasi Fix `sensorLandscape`** (tidak terputar portrait lagi).
- **Renderer OpenGL ES 3.0** (`#version 300 es`) dengan antrian `DrawCmd` painter's-order + auto-batching (stabil di GPU **PowerVR GE8320** / Infinix Hot 9 Play, Android 10).
- **Scoring & Parser V-Slice 2.x Asli** — konstanta PBOT1 (`Scoring.hx` dari `FunkinCrew/Funkin`): SICK `±45ms`, GOOD `±90ms`, BAD `±135ms`, SHIT `±160ms`, max score `500`, miss `-100`.
- **Frontend V-Slice Lengkap**: Title (`logoBumpin`), Main Menu (Story Mode, Freeplay, Options, Credits), Story Mode (`week1`, `dad`/`bf`/`gf` props, difficulty arrows), Freeplay, Gameplay (Stage Week 1, `NOTE_assets` + sustain holds, `healthBar` + ikon bop, countdown `ready`/`set`/`go`, popup rating, tombol pause, hitbox 4 jalur sentuh), Results.
- **Audio 3-Tier AAudio Fallback** (`PCM_FLOAT+LOW_LATENCY` → `PCM_FLOAT+NONE` → `PCM_I16+NONE`) + decoder OGG Vorbis (`lewton`) + restart otomatis saat `MainEvent::Resume`.
- **Optimasi Tekstur Infinix Hot 9 Play**: `scripts/bundle_vslice_assets.py` mengecilkan PNG `> 1536 px` ke `≤ 1536 px` sambil menskalakan koordinat Sparrow XML 1:1.

## Cara Build APK (GitHub Actions)
1. Upload/extract isi ZIP ini ke repository GitHub baru (branch `main`).
2. Buka tab **Actions** → workflow **Build FNF V-Slice Rust Android APK** akan jalan otomatis (atau klik **Run workflow**).
3. Workflow akan:
   - Sparse-clone aset resmi dari `https://github.com/FunkinCrew/funkin.assets` (Week 1 + Tutorial + Menu + Audio + UI).
   - Menjalankan `bundle_vslice_assets.py` untuk optimasi `≤ 1536 px`.
   - Menjalankan `cargo test --lib`.
   - Meng-compile `libfnf_vslice_rs.so` untuk `arm64-v8a` dan `armeabi-v7a` dengan NDK r26 LTS (`26.3.11579264`).
   - Mem-package & meng-upload artifact `fnf-vslice-rust-android-debug-apk`.

## Perbaikan dari Error Build Sebelumnya
- Memperbaiki `error[E0616]` (`menu_music_path` sekarang `pub`).
- Menghapus dependency `ogg = "0.9"` yang tidak terpakai (`lewton` sudah membawa decoder OGG).
- `android:extractNativeLibs="true"`, `minSdk 26`, `useLegacyPackaging true`, dan signing `v1 + v2`.
