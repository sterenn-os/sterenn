#!/usr/bin/python3
# /// script
# requires-python = ">=3.12"
# dependencies = ["pillow==13.0.0"]
# ///
"""Small copies of the wallpapers, for the first steps tour's "Make it yours"
page (build_files/first_steps): decoding the 5K originals would make the
page slow and heavy. 224 x 126 (shown at 92 x 52, sharp on HiDPI screens);
twice that for the release wallpapers (sterenn-45-polaris.jpg...), as the
tour shows the release's own in the place of four.

Written to system_files/usr/share/sterenn/wallpapers, one per wallpaper
of system_files/usr/share/backgrounds/sterenn, same file name; the image
build test checks that every wallpaper has one. Run from the repository root
after adding or changing a wallpaper: python3 branding/tour/thumbnails.py
(needs Pillow).
"""

import pathlib
import re

from PIL import Image

SOURCE = pathlib.Path("system_files/usr/share/backgrounds/sterenn")
OUT = pathlib.Path("system_files/usr/share/sterenn/wallpapers")
SIZE = (224, 126)
RELEASE_SIZE = (448, 252)

OUT.mkdir(parents=True, exist_ok=True)
for old in OUT.glob("*.jpg"):
    if not (SOURCE / old.name).exists():
        old.unlink()
for wallpaper in sorted(SOURCE.glob("*.jpg")):
    size = RELEASE_SIZE if re.match(r"sterenn-\d+-", wallpaper.name) else SIZE
    with Image.open(wallpaper) as image:
        image = image.convert("RGB")
        # Zoomed to fill, like the desktop does (scaling_mode: Zoom)
        ratio = max(size[0] / image.width, size[1] / image.height)
        image = image.resize(
            (round(image.width * ratio), round(image.height * ratio)),
            Image.Resampling.LANCZOS,
        )
        left = (image.width - size[0]) // 2
        top = (image.height - size[1]) // 2
        image = image.crop((left, top, left + size[0], top + size[1]))
        image.save(OUT / wallpaper.name, quality=85, optimize=True, progressive=True)
    print(OUT / wallpaper.name)
