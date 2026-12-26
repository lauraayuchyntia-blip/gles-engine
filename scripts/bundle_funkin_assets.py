#!/usr/bin/env python3
"""
Bundles official FunkinCrew/funkin.assets songs (charts + metadata + OGG audio),
menu music (freakyMenu.ogg), and core PNG+XML character/icon sprites into
android/app/src/main/assets/mods/fnf_official/ so gles engine.apk boots
with real official FNF audio, charts, and sprites immediately.
"""
import argparse
import json
import shutil
import sys
from pathlib import Path

CORE_SONGS = ["tutorial", "bopeebo", "fresh", "dadbattle"]
CORE_IMAGES = [
    ("shared/images/BOYFRIEND.png", "images/bf.png"),
    ("shared/images/BOYFRIEND.xml", "images/bf.xml"),
    ("shared/images/DADDY_DEAREST.png", "images/dad.png"),
    ("shared/images/DADDY_DEAREST.xml", "images/dad.xml"),
    ("shared/images/icons/icon-bf.png", "images/icon-bf.png"),
    ("shared/images/icons/icon-dad.png", "images/icon-dad.png"),
]
MAX_TEX_PX = 1536


def copy_image_safe(src: Path, dst: Path) -> None:
    dst.parent.mkdir(parents=True, exist_ok=True)
    if src.suffix.lower() in (".png", ".jpg", ".jpeg"):
        try:
            from PIL import Image
            with Image.open(src) as im:
                w, h = im.size
                if max(w, h) > MAX_TEX_PX:
                    scale = MAX_TEX_PX / max(w, h)
                    im = im.resize((int(w * scale), int(h * scale)), Image.Resampling.BILINEAR)
                    im.save(dst, optimize=True)
                    print(f"Downscaled {src.name}: {w}x{h} -> {im.size[0]}x{im.size[1]}")
                    return
        except Exception:
            pass
    shutil.copy2(src, dst)


def copy_song(assets_root: Path, out_songs_dir: Path, song_id: str, copied: list[str]) -> bool:
    chart_src_dir = assets_root / "preload" / "data" / "songs" / song_id
    audio_src_dir = assets_root / "songs" / song_id

    chart_file = chart_src_dir / f"{song_id}-chart.json"
    meta_file = chart_src_dir / f"{song_id}-metadata.json"
    if not chart_file.exists():
        return False

    dst_dir = out_songs_dir / song_id
    dst_dir.mkdir(parents=True, exist_ok=True)

    shutil.copy2(chart_file, dst_dir / f"{song_id}-chart.json")
    copied.append(f"songs/{song_id}/{song_id}-chart.json")
    if meta_file.exists():
        shutil.copy2(meta_file, dst_dir / f"{song_id}-metadata.json")
        copied.append(f"songs/{song_id}/{song_id}-metadata.json")

    if audio_src_dir.exists():
        for cand in ["Inst.ogg", "inst.ogg"]:
            p = audio_src_dir / cand
            if p.exists():
                shutil.copy2(p, dst_dir / "inst.ogg")
                copied.append(f"songs/{song_id}/inst.ogg")
                break

        voice_files = sorted(
            p for p in audio_src_dir.iterdir()
            if p.is_file() and p.name.lower().startswith("voices") and p.suffix.lower() == ".ogg"
        )
        player_voice = None
        opp_voice = None
        for vf in voice_files:
            low = vf.name.lower()
            if "-bf" in low or "-player" in low or low == "voices.ogg":
                player_voice = player_voice or vf
            elif opp_voice is None:
                opp_voice = vf
        if player_voice:
            shutil.copy2(player_voice, dst_dir / "voices_player.ogg")
            copied.append(f"songs/{song_id}/voices_player.ogg")
        if opp_voice:
            shutil.copy2(opp_voice, dst_dir / "voices_opponent.ogg")
            copied.append(f"songs/{song_id}/voices_opponent.ogg")

    return True


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--assets-dir", required=True)
    parser.add_argument("--out-dir", default="android/app/src/main/assets/mods/fnf_official")
    parser.add_argument("--scope", choices=["core", "all"], default="core")
    args = parser.parse_args()

    assets_root = Path(args.assets_dir)
    out_root = Path(args.out_dir)
    if out_root.exists():
        shutil.rmtree(out_root)
    out_songs = out_root / "songs"
    out_songs.mkdir(parents=True, exist_ok=True)

    if args.scope == "core":
        song_ids = CORE_SONGS
    else:
        data_songs_dir = assets_root / "preload" / "data" / "songs"
        if not data_songs_dir.exists():
            print(f"Missing {data_songs_dir}", file=sys.stderr)
            return 1
        song_ids = sorted(p.name for p in data_songs_dir.iterdir() if p.is_dir())

    copied_files: list[str] = []
    bundled_count = 0
    for sid in song_ids:
        if copy_song(assets_root, out_songs, sid, copied_files):
            bundled_count += 1
            print(f"Bundled song: {sid}")

    # Menu music (freakyMenu.ogg)
    for rel_menu in ["preload/music/freakyMenu/freakyMenu.ogg", "preload/music/freakyMenu.ogg"]:
        p = assets_root / rel_menu
        if p.exists():
            dst = out_root / "music" / "freakyMenu.ogg"
            dst.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(p, dst)
            copied_files.append("music/freakyMenu.ogg")
            print(f"Bundled menu music: {rel_menu}")
            break

    # Core character/icon sprites (auto-downscaled <= 1536 px for PowerVR GE8320)
    for src_rel, dst_rel in CORE_IMAGES:
        src = assets_root / src_rel
        if src.exists():
            copy_image_safe(src, out_root / dst_rel)
            copied_files.append(dst_rel)
            print(f"Bundled sprite asset: {dst_rel}")

    manifest = {
        "id": "fnf_official",
        "name": "FNF Official Assets",
        "author": "FunkinCrew",
        "version": "1.1.0",
        "description": f"Bundled official FNF assets ({args.scope}: {bundled_count} songs + sprites + menu music).",
        "priority": 100,
        "enabled": True,
        "engine_api": "1.0",
    }
    (out_root / "mod.gmod.json").write_text(json.dumps(manifest, indent=2), encoding="utf-8")
    copied_files.insert(0, "mod.gmod.json")

    (out_root / "bundle_index.txt").write_text("\n".join(copied_files) + "\n", encoding="utf-8")
    print(f"Done: {bundled_count} songs, {len(copied_files)} files -> {out_root}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
