#!/usr/bin/env python3
"""
Bundles official FunkinCrew/funkin.assets songs (charts + metadata + OGG audio),
menu music (freakyMenu.ogg), and REAL FNF PNG+XML sprites (auto-downscaled <= 1536 px
WITH matching Sparrow XML coordinate scaling for PowerVR GE8320 safety!) into
android/app/src/main/assets/mods/fnf_official/.
"""
import argparse
import json
import re
import shutil
import sys
from pathlib import Path

CORE_SONGS = ["tutorial", "bopeebo", "fresh", "dadbattle"]
MAX_TEX_PX = 1536

# (target_name_in_images_dir, candidate_filenames_to_search_in_funkin_assets)
SPAROW_TARGETS = [
    ("bf", ["BOYFRIEND"]),
    ("dad", ["DADDY_DEAREST", "daddy_dearest"]),
    ("gf", ["GF_assets", "gf_assets"]),
    ("notes", ["NOTE_assets", "notes"]),
    ("logoBumpin", ["logoBumpin"]),
    ("menu_story_mode", ["story_mode", "menu_story_mode"]),
    ("menu_freeplay", ["freeplay", "menu_freeplay"]),
    ("menu_options", ["options", "menu_options"]),
    ("menu_credits", ["credits", "menu_credits"]),
    ("story_bf", ["storymenu_bf", "bf"]),
    ("story_dad", ["storymenu_dad", "dad"]),
    ("story_gf", ["storymenu_gf", "gf"]),
]

STATIC_IMAGE_TARGETS = [
    ("menuBG.png", ["menuBG.png"]),
    ("menuDesat.png", ["menuDesat.png", "menuBGBlue.png"]),
    ("stageback.png", ["stageback.png"]),
    ("stagefront.png", ["stagefront.png"]),
    ("stagecurtains.png", ["stagecurtains.png"]),
    ("healthBar.png", ["healthBar.png"]),
    ("icon-bf.png", ["icon-bf.png"]),
    ("icon-dad.png", ["icon-dad.png"]),
    ("ready.png", ["ready.png"]),
    ("set.png", ["set.png"]),
    ("go.png", ["go.png"]),
    ("sick.png", ["sick.png"]),
    ("good.png", ["good.png"]),
    ("bad.png", ["bad.png"]),
    ("shit.png", ["shit.png"]),
    ("week1.png", ["week1.png"]),
]


def build_file_index(assets_root: Path) -> dict[str, list[Path]]:
    idx: dict[str, list[Path]] = {}
    for p in assets_root.rglob("*"):
        if p.is_file() and p.suffix.lower() in (".png", ".xml"):
            idx.setdefault(p.name.lower(), []).append(p)
    # Prefer shared/preload/week1 over exclude/other folders
    def rank(path: Path) -> tuple[int, int]:
        s = str(path).lower().replace("\\", "/")
        if "exclude" in s:
            r = 9
        elif "storymenu/props" in s:
            r = 8
        elif "/shared/images/characters/" in s:
            r = 0
        elif "/shared/" in s:
            r = 1
        elif "/week1/" in s:
            r = 2
        elif "/preload/" in s:
            r = 3
        else:
            r = 4
        return (r, len(s))
    for k in idx:
        idx[k].sort(key=rank)
    return idx


def scale_sparrow_xml(xml_text: str, sx: float, sy: float) -> str:
    attrs_x = ("x", "width", "frameX", "frameWidth")
    attrs_y = ("y", "height", "frameY", "frameHeight")

    def repl_subtexture(m: re.Match) -> str:
        tag = m.group(0)
        for a in attrs_x:
            tag = re.sub(
                rf'\b{a}="(-?\d+)"',
                lambda mm: f'{a}="{round(int(mm.group(1)) * sx)}"',
                tag,
            )
        for a in attrs_y:
            tag = re.sub(
                rf'\b{a}="(-?\d+)"',
                lambda mm: f'{a}="{round(int(mm.group(1)) * sy)}"',
                tag,
            )
        return tag

    return re.sub(r"<SubTexture\b[^>]*/>", repl_subtexture, xml_text)


def copy_image_and_optional_xml(
    png_src: Path,
    png_dst: Path,
    xml_src: Path | None = None,
    xml_dst: Path | None = None,
) -> tuple[float, float]:
    png_dst.parent.mkdir(parents=True, exist_ok=True)
    sx, sy = 1.0, 1.0
    try:
        from PIL import Image
        with Image.open(png_src) as im:
            w, h = im.size
            if max(w, h) > MAX_TEX_PX:
                scale = MAX_TEX_PX / max(w, h)
                nw = max(1, round(w * scale))
                nh = max(1, round(h * scale))
                sx, sy = nw / w, nh / h
                im = im.resize((nw, nh), Image.Resampling.BILINEAR)
                im.save(png_dst, optimize=True)
                print(f"Downscaled {png_src.name}: {w}x{h} -> {nw}x{nh} (scale {sx:.3f})")
            else:
                shutil.copy2(png_src, png_dst)
    except Exception:
        shutil.copy2(png_src, png_dst)

    if xml_src and xml_dst and xml_src.exists():
        xml_dst.parent.mkdir(parents=True, exist_ok=True)
        txt = xml_src.read_text(encoding="utf-8", errors="replace")
        if sx != 1.0 or sy != 1.0:
            txt = scale_sparrow_xml(txt, sx, sy)
        xml_dst.write_text(txt, encoding="utf-8")
    return sx, sy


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
    out_images = out_root / "images"
    out_images.mkdir(parents=True, exist_ok=True)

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

    # Dynamic recursive asset index for real FNF sprites & backgrounds
    file_idx = build_file_index(assets_root)

    for target_stem, candidates in SPAROW_TARGETS:
        found_png = None
        found_xml = None
        for stem in candidates:
            png_hits = file_idx.get(f"{stem.lower()}.png", [])
            xml_hits = file_idx.get(f"{stem.lower()}.xml", [])
            if png_hits and xml_hits:
                prefer_story = target_stem.startswith("story_")
                prefer_menu = target_stem.startswith("menu_")
                ordered = sorted(
                    png_hits,
                    key=lambda p: (
                        0 if (prefer_story and "storymenu/props" in str(p).lower()) else
                        0 if (prefer_menu and "mainmenu" in str(p).lower()) else 1,
                    ),
                )
                for ph in ordered:
                    same_dir_xml = ph.with_suffix(".xml")
                    if same_dir_xml.exists():
                        found_png = ph
                        found_xml = same_dir_xml
                        break
                if not found_png:
                    found_png = png_hits[0]
                    found_xml = xml_hits[0]
                break
        if found_png and found_xml:
            copy_image_and_optional_xml(
                found_png,
                out_images / f"{target_stem}.png",
                found_xml,
                out_images / f"{target_stem}.xml",
            )
            copied_files.append(f"images/{target_stem}.png")
            copied_files.append(f"images/{target_stem}.xml")
            print(f"Bundled Sparrow sheet: {target_stem} <- {found_png.relative_to(assets_root)}")
        else:
            print(f"NOTE: Sparrow sheet not found for {target_stem} (tried {candidates})")

    for dst_name, candidates in STATIC_IMAGE_TARGETS:
        found_png = None
        for cand in candidates:
            hits = file_idx.get(cand.lower(), [])
            if hits:
                found_png = hits[0]
                break
        if found_png:
            copy_image_and_optional_xml(found_png, out_images / dst_name)
            copied_files.append(f"images/{dst_name}")
            print(f"Bundled image: {dst_name} <- {found_png.relative_to(assets_root)}")
        else:
            print(f"NOTE: Image not found for {dst_name} (tried {candidates})")

    manifest = {
        "id": "fnf_official",
        "name": "FNF Official Assets",
        "author": "FunkinCrew",
        "version": "1.2.0",
        "description": f"Bundled official FNF assets ({args.scope}: {bundled_count} songs + real sprites + stage + menu music).",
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
