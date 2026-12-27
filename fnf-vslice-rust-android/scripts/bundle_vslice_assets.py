#!/usr/bin/env python3
"""
Bundles official FunkinCrew/funkin.assets files into android/app/src/main/assets/vslice/
with automatic <= 1536 px PNG downscaling and 1:1 Sparrow XML coordinate scaling
for Infinix Hot 9 Play (PowerVR GE8320, 4 GB RAM, Android 10).
"""
import argparse
import os
import shutil
import sys
import xml.etree.ElementTree as ET
from pathlib import Path
from PIL import Image

MAX_DIM = 1536


def copy_and_downscale_png(src: Path, dst: Path) -> float:
    dst.parent.mkdir(parents=True, exist_ok=True)
    with Image.open(src) as img:
        w, h = img.size
        scale = 1.0
        if max(w, h) > MAX_DIM:
            scale = MAX_DIM / float(max(w, h))
            nw = max(1, int(round(w * scale)))
            nh = max(1, int(round(h * scale)))
            img = img.convert("RGBA").resize((nw, nh), Image.Resampling.LANCZOS)
            print(f"Downscaled {src.name}: {w}x{h} -> {nw}x{nh} (scale {scale:.3f})")
        img.save(dst, format="PNG", optimize=True)
        return scale


def scale_sparrow_xml(src: Path, dst: Path, scale: float) -> None:
    dst.parent.mkdir(parents=True, exist_ok=True)
    if abs(scale - 1.0) < 1e-4:
        shutil.copy2(src, dst)
        return
    tree = ET.parse(src)
    root = tree.getroot()
    int_attrs = ("x", "y", "width", "height", "frameX", "frameY", "frameWidth", "frameHeight")
    for sub in root.findall("SubTexture"):
        for attr in int_attrs:
            val = sub.get(attr)
            if val is not None:
                try:
                    sub.set(attr, str(int(round(float(val) * scale))))
                except ValueError:
                    pass
    tree.write(dst, encoding="utf-8", xml_declaration=True)


def bundle_pair(repo: Path, out: Path, png_rel: str, xml_rel: str, out_stem: str) -> list[str]:
    png_src = repo / png_rel
    xml_src = repo / xml_rel
    if not png_src.exists() or not xml_src.exists():
        print(f"WARN: missing sheet {png_rel} / {xml_rel}")
        return []
    png_dst = out / f"{out_stem}.png"
    xml_dst = out / f"{out_stem}.xml"
    scale = copy_and_downscale_png(png_src, png_dst)
    scale_sparrow_xml(xml_src, xml_dst, scale)
    return [f"{out_stem}.png", f"{out_stem}.xml"]


def bundle_image(repo: Path, out: Path, src_rel: str, dst_rel: str) -> list[str]:
    src = repo / src_rel
    if not src.exists():
        print(f"WARN: missing image {src_rel}")
        return []
    copy_and_downscale_png(src, out / dst_rel)
    return [dst_rel]


def bundle_raw(repo: Path, out: Path, src_rel: str, dst_rel: str) -> list[str]:
    src = repo / src_rel
    if not src.exists():
        print(f"WARN: missing file {src_rel}")
        return []
    dst = out / dst_rel
    dst.parent.mkdir(parents=True, exist_ok=True)
    shutil.copy2(src, dst)
    return [dst_rel]


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--repo", required=True, help="Path to FunkinCrew/funkin.assets checkout")
    ap.add_argument("--out", default="android/app/src/main/assets/vslice")
    ap.add_argument("--songs", nargs="*", default=["bopeebo", "fresh", "dad-battle", "tutorial"])
    args = ap.parse_args()

    repo = Path(args.repo)
    out = Path(args.out)
    if out.exists():
        shutil.rmtree(out)
    out.mkdir(parents=True, exist_ok=True)

    index: list[str] = []

    # Static UI & Stage Images (exact official FunkinCrew/funkin.assets paths)
    images = [
        ("preload/images/menuBG.png", "images/menuBG.png"),
        ("preload/images/menuDesat.png", "images/menuDesat.png"),
        ("shared/images/stageback.png", "images/stageback.png"),
        ("shared/images/stagefront.png", "images/stagefront.png"),
        ("shared/images/stagecurtains.png", "images/stagecurtains.png"),
        ("shared/images/healthBar.png", "images/healthBar.png"),
        ("preload/images/icons/icon-bf.png", "images/icon-bf.png"),
        ("preload/images/icons/icon-dad.png", "images/icon-dad.png"),
        ("preload/images/storymenu/titles/week1.png", "images/week1.png"),
        ("preload/images/storymenu/difficulties/easy.png", "images/diff_easy.png"),
        ("preload/images/storymenu/difficulties/normal.png", "images/diff_normal.png"),
        ("preload/images/storymenu/difficulties/hard.png", "images/diff_hard.png"),
        ("shared/images/ui/countdown/funkin/ready.png", "images/ready.png"),
        ("shared/images/ui/countdown/funkin/set.png", "images/set.png"),
        ("shared/images/ui/countdown/funkin/go.png", "images/go.png"),
        ("preload/images/ui/popup/funkin/sick.png", "images/sick.png"),
        ("preload/images/ui/popup/funkin/good.png", "images/good.png"),
        ("preload/images/ui/popup/funkin/bad.png", "images/bad.png"),
        ("preload/images/ui/popup/funkin/shit.png", "images/shit.png"),
    ]
    for s, d in images:
        index.extend(bundle_image(repo, out, s, d))

    # Sparrow XML Animated Sprite Sheets
    sheets = [
        ("preload/images/logoBumpin.png", "preload/images/logoBumpin.xml", "images/logoBumpin"),
        ("preload/images/NOTE_assets.png", "preload/images/NOTE_assets.xml", "images/NOTE_assets"),
        ("preload/images/storymenu/props/dad.png", "preload/images/storymenu/props/dad.xml", "images/dad"),
        ("preload/images/storymenu/props/bf.png", "preload/images/storymenu/props/bf.xml", "images/bf"),
        ("preload/images/storymenu/props/gf.png", "preload/images/storymenu/props/gf.xml", "images/gf"),
        ("preload/images/mainmenu/storymode.png", "preload/images/mainmenu/storymode.xml", "images/menu_story_mode"),
        ("preload/images/mainmenu/freeplay.png", "preload/images/mainmenu/freeplay.xml", "images/menu_freeplay"),
        ("preload/images/mainmenu/options.png", "preload/images/mainmenu/options.xml", "images/menu_options"),
        ("preload/images/mainmenu/credits.png", "preload/images/mainmenu/credits.xml", "images/menu_credits"),
    ]
    for p, x, stem in sheets:
        index.extend(bundle_pair(repo, out, p, x, stem))

    # Menu Music & SFX
    audio = [
        ("preload/music/freakyMenu/freakyMenu.ogg", "music/freakyMenu.ogg"),
        ("preload/sounds/confirmMenu.ogg", "sounds/confirmMenu.ogg"),
        ("preload/sounds/cancelMenu.ogg", "sounds/cancelMenu.ogg"),
        ("preload/sounds/scrollMenu.ogg", "sounds/scrollMenu.ogg"),
    ]
    for s, d in audio:
        index.extend(bundle_raw(repo, out, s, d))

    # Songs (V-Slice JSON metadata + chart + Inst.ogg + Voices-bf.ogg)
    bundled_songs = 0
    for song in args.songs:
        meta = bundle_raw(
            repo, out,
            f"preload/data/songs/{song}/{song}-metadata.json",
            f"data/songs/{song}/{song}-metadata.json",
        )
        chart = bundle_raw(
            repo, out,
            f"preload/data/songs/{song}/{song}-chart.json",
            f"data/songs/{song}/{song}-chart.json",
        )
        inst = bundle_raw(repo, out, f"songs/{song}/Inst.ogg", f"songs/{song}/Inst.ogg")
        voices = bundle_raw(repo, out, f"songs/{song}/Voices-bf.ogg", f"songs/{song}/Voices-bf.ogg")
        if meta or chart or inst:
            bundled_songs += 1
            index.extend(meta + chart + inst + voices)

    (out / "bundle_index.txt").write_text("\n".join(index) + "\n", encoding="utf-8")
    print(f"Done: {bundled_songs} songs, {len(index)} files -> {out}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
