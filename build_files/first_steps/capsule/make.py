#!/usr/bin/env python3
# /// script
# requires-python = ">=3.12"
# dependencies = ["pillow==13.0.0"]
# ///
"""Capsule of the day: the pictures, from capsules.tsv (n, slug, category,
source, id, page, licence, credit, title, text).

  make.py fetch    downloads each source picture from NASA or ESA into
                   CACHE (a few hundred MB, kept out of the repository)
  make.py frames   cuts each one to a 1920 x 1080 frame with its view
  make.py thumbs   the small copies (270 x 180, the frame's centre) and
                   the CREDITS file, from the frames
  make.py          all three

A frame or a small copy holds nothing but pixels: no colour profile (the
sources in a wide colour space are converted to sRGB first), no EXIF, no
comment. The frames are committed: a frame shipped once is never removed
or renamed, as it may be someone's wallpaper.
"""

import io
import json
import os
import subprocess
import sys
import urllib.parse
import urllib.request
from pathlib import Path

from PIL import Image, ImageCms, ImageDraw, ImageFilter, ImageStat

HERE = Path(__file__).resolve().parent
REPO = HERE.parent.parent.parent
OUT = REPO / "system_files/usr/share/sterenn/capsule"
CREDITS = REPO / "system_files/usr/share/licenses/sterenn-capsule/CREDITS"
CACHE = Path(os.environ.get("CACHE", "/tmp/capsule-sources"))
# A generic client name: the sources need no more
AGENT = "capsule-pictures/1.0"
W, H = 1920, 1080
THUMB = (270, 180)
Image.MAX_IMAGE_PIXELS = None

# How each source is cut, when the centre of the source at full height is
# not the frame: (cx, cy) the frame's centre in the source and h its height,
# as fractions of the source; pad: the whole source with the black of space
# around it; box: keep only a part of the source first; blank: paint a
# label out with the colour next to it
VIEWS = {
    "earthrise": {"cy": 0.60},
    "blue-marble": {"pad": 1, "h": 1.04},
    "black-marble": {"pad": 1, "h": 1.04},
    "moon-transit": {"pad": 1},
    "nearside": {"pad": 1, "h": 1.06, "blank": [(0.0, 0.95, 0.09, 1.0)]},
    "far-side": {"pad": 1, "h": 1.06},
    "pale-blue-dot": {"cx": 0.5946, "cy": 0.5196, "h": 0.2783},
    "bootprint": {"cx": 0.55, "cy": 0.66, "h": 0.5},
    "mccandless": {"cy": 0.36},
    "sun": {"pad": 1},
    "mars": {"pad": 1, "h": 1.08},
    "io": {"pad": 1, "h": 1.08},
    "neptune": {"pad": 1, "h": 1.06},
    "pluto": {"pad": 1, "h": 1.06},
    "uranus": {"pad": 1},
    "jupiter": {"pad": 1},
    "venus": {"box": (0.52, 0, 1, 1), "pad": 1, "h": 1.04},
    "mars-sunset": {"cy": 0.63},
    "europa": {"pad": 1, "h": 1.0},
    "comet": {"cy": 0.5},
    "crab": {"pad": 1},
    "ring": {"pad": 1},
    "andromeda": {"cx": 0.52, "cy": 0.47, "h": 0.62},
    "stephan": {"cy": 0.46},
}


def capsules():
    lines = (HERE / "capsules.tsv").read_text(encoding="utf-8").splitlines()
    keys = lines[0].split("\t")
    return [dict(zip(keys, line.split("\t"))) for line in lines[1:] if line.strip()]


def source_file(slug):
    found = [path for path in CACHE.glob(f"{slug}.*") if path.stat().st_size > 20000]
    return found[0] if found else None


def fetch(capsule):
    slug, source, ident = capsule["slug"], capsule["source"], capsule["id"]
    if source_file(slug):
        return "kept"
    if source == "NASA":
        request = urllib.request.Request(
            "https://images-api.nasa.gov/asset/" + urllib.parse.quote(ident),
            headers={"User-Agent": AGENT},
        )
        with urllib.request.urlopen(request, timeout=90) as answer:
            items = json.load(answer)["collection"]["items"]
        hrefs = [item["href"].replace("http://", "https://") for item in items]
        urls = [h for h in hrefs if "~orig." in h] + [h for h in hrefs if h.endswith("~large.jpg")]
    else:
        host = "cdn.esahubble.org" if source == "ESA/Hubble" else "cdn.esawebb.org"
        urls = [
            f"https://{host}/archives/images/publicationjpg/{ident}.jpg",
            f"https://{host}/archives/images/large/{ident}.jpg",
        ]
    for url in urls:
        out = CACHE / f"{slug}.{url.rsplit('.', 1)[-1].lower()}"
        done = subprocess.run(
            ["curl", "-sS", "-L", "--fail", "--retry", "3", "-A", AGENT, "-o", str(out),
             urllib.parse.quote(url, safe=":/~%")],
            check=False,
        )
        if done.returncode == 0 and out.stat().st_size > 20000:
            return f"{out.stat().st_size // 1024} KB"
        out.unlink(missing_ok=True)
    raise SystemExit(f"{slug}: no source could be downloaded")


SRGB = ImageCms.createProfile("sRGB")


def srgb(picture):
    """The picture in sRGB, with nothing but its pixels"""
    icc = picture.info.get("icc_profile")
    if icc:
        profile = ImageCms.ImageCmsProfile(io.BytesIO(icc))
        if "sRGB" not in ImageCms.getProfileDescription(profile):
            if picture.mode not in ("RGB", "L"):
                picture = picture.convert("RGB")
            picture = ImageCms.profileToProfile(picture, profile, SRGB, outputMode="RGB")
    picture = picture.convert("RGB")
    picture.info.clear()
    return picture


def frame(slug):
    picture = srgb(Image.open(source_file(slug)))
    sw, sh = picture.size
    view = VIEWS.get(slug, {})
    if "box" in view:
        x0, y0, x1, y1 = view["box"]
        picture = picture.crop((int(x0 * sw), int(y0 * sh), int(x1 * sw), int(y1 * sh)))
        sw, sh = picture.size
    for x0, y0, x1, y1 in view.get("blank", []):
        colour = picture.getpixel((int(x0 * sw) - 3 if x0 > 0.01 else 0, int(y0 * sh)))
        ImageDraw.Draw(picture).rectangle(
            (int(x0 * sw), int(y0 * sh), int(x1 * sw), int(y1 * sh)), fill=colour
        )
    wide = sw / sh >= 16 / 9
    h = view.get("h", 1.0 if (wide or view.get("pad")) else (sw * 9 / 16) / sh)
    cx, cy = view.get("cx", 0.5), view.get("cy", 0.5)
    fh = h * sh
    fw = fh * 16 / 9
    left, top = cx * sw - fw / 2, cy * sh - fh / 2
    if left >= -0.5 and top >= -0.5 and left + fw <= sw + 0.5 and top + fh <= sh + 0.5:
        box = (round(left), round(top), round(left + fw), round(top + fh))
        return picture.crop(box).resize((W, H), Image.LANCZOS)
    # The source does not fill the frame: its own edge colour continues
    scale = H / fh
    small = picture.resize((max(1, round(sw * scale)), max(1, round(sh * scale))), Image.LANCZOS)
    edges = [small.crop((0, 0, 6, small.height)), small.crop((small.width - 6, 0, small.width, small.height))]
    medians = [ImageStat.Stat(edge).median for edge in edges]
    background = tuple(int((a + b) / 2) for a, b in zip(*medians))
    canvas = Image.new("RGB", (W, H), background)
    feather = 0 if max(background) <= 4 else 24
    if feather:
        mask = Image.new("L", small.size, 0)
        ImageDraw.Draw(mask).rectangle(
            (feather, feather, small.width - feather - 1, small.height - feather - 1), fill=255
        )
        mask = mask.filter(ImageFilter.GaussianBlur(feather / 2))
    else:
        mask = Image.new("L", small.size, 255)
    canvas.paste(small, (round(-left * scale), round(-top * scale)), mask)
    return canvas


def save(picture, path):
    picture.save(path, quality=88, optimize=True, progressive=True, subsampling="4:2:0")


def thumb(slug):
    picture = Image.open(OUT / f"{slug}.jpg").convert("RGB")
    width = picture.height * THUMB[0] // THUMB[1]
    left = (picture.width - width) // 2
    small = picture.crop((left, 0, left + width, picture.height)).resize(THUMB, Image.LANCZOS)
    small.info.clear()
    save(small, OUT / "thumbs" / f"{slug}.jpg")


def credits(rows):
    lines = [
        "Capsule of the day: the pictures",
        "",
        "Each picture was cropped and resized to the shape of a screen by",
        "Sterenn OS. NASA's pictures are not copyrighted; NASA has no part in",
        "Sterenn OS and does not endorse it. ESA's pictures are shared under",
        "the Creative Commons Attribution 4.0 International licence",
        "(https://creativecommons.org/licenses/by/4.0/); ESA has no part in",
        "Sterenn OS and does not endorse it.",
        "",
    ]
    for row in rows:
        lines += [
            f"{row['n']}. {row['title']} ({row['slug']}.jpg)",
            f"   Source: {row['page']}",
            f"   Credit: {row['credit']}",
            f"   Licence: {row['licence']}",
            "   Cropped and resized.",
            "",
        ]
    CREDITS.parent.mkdir(parents=True, exist_ok=True)
    CREDITS.write_text("\n".join(lines), encoding="utf-8")


def main():
    steps = sys.argv[1:] or ["fetch", "frames", "thumbs"]
    rows = capsules()
    if "fetch" in steps:
        CACHE.mkdir(parents=True, exist_ok=True)
        for row in rows:
            print(row["slug"], fetch(row), flush=True)
    if "frames" in steps:
        OUT.mkdir(parents=True, exist_ok=True)
        for row in rows:
            save(frame(row["slug"]), OUT / f"{row['slug']}.jpg")
            print(row["slug"], "framed", flush=True)
    if "thumbs" in steps:
        (OUT / "thumbs").mkdir(parents=True, exist_ok=True)
        for row in rows:
            thumb(row["slug"])
        credits(rows)
        print(len(rows), "small copies and CREDITS written")


if __name__ == "__main__":
    main()
