#!/usr/bin/env python3
"""Checks that the screenshots the website, its guide and the README show are dark.

They are the boot test's screenshots (tests/vm-lib.sh) of the image that
becomes stable (website/fetch-screenshots.sh), shown in every language of
the website: English (the test system's language, checked by desktop_tour)
and the dark theme, Sterenn OS's default. A light one means a step before it
left the session in the light theme.

Light: over a quarter of the middle of the screen, where windows open, is
white or light grey (light windows: 38 % and more; dark ones: 10 % at most,
the Settings theme gallery and its light previews).

Usage: tests/check-site-shots.py <screenshot dir>
Prints the share of each screenshot; exits 1 when one is light.
"""
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LIGHT_SHARE = 0.25


def site_shots():
    """The screenshot names the website pages and the README show."""
    # The pictures cut from a screenshot (website/guide/images.txt), by name
    cut_from = {}
    for line in (ROOT / "website/guide/images.txt").read_text(encoding="utf-8").splitlines():
        if line.strip() and not line.startswith("#"):
            image, shot = line.split()[:2]
            cut_from[image] = shot
    names = set(cut_from.values())
    # The guide pages (docs/) only show these pictures
    files = [ROOT / "README.md", *sorted(f for f in (ROOT / "website").rglob("*.html") if "docs" not in f.parts)]
    for file in files:
        text = file.read_text(encoding="utf-8")
        names.update(re.findall(r"img/screenshots/([a-z0-9-]+?)(?:-960|-win|-pop)?\.webp", text))
        # A block is named after its screenshot, or after its picture
        names.update(cut_from.get(name, name) for name in re.findall(r"<!-- shot:([a-z0-9-]+) -->", text))
    return sorted(names)


def light_share(path):
    """The share of white or light grey pixels in the middle of the screen."""
    # Here only: the lint lists the shots (site_shots) without Pillow
    from PIL import Image, ImageChops

    image = Image.open(path).convert("RGB")
    width, height = image.size
    middle = image.crop((width // 4, height // 4, width * 3 // 4, height * 3 // 4))
    bright = middle.convert("L").point(lambda v: 255 if v > 150 else 0)
    grey = middle.convert("HSV").getchannel("S").point(lambda v: 255 if v < 90 else 0)
    light = ImageChops.multiply(bright, grey)
    return light.histogram()[255] / (light.width * light.height)


def main():
    shots = Path(sys.argv[1])
    light = []
    for name in site_shots():
        found = sorted(shots.glob(f"[0-9][0-9]-{name}.png")) + sorted(shots.glob(f"[0-9][0-9]-{name}.ppm"))
        if not found:
            print(f"::warning::Website screenshots: no {name} screenshot to check")
            continue
        share = light_share(found[0])
        print(f"{found[0].name}: {share:.0%} light")
        if share > LIGHT_SHARE:
            light.append(found[0].name)
            print(f"::error::Website screenshots: {found[0].name} is light ({share:.0%} of the middle "
                  "of the screen), the website shows only dark ones")
    return 1 if light else 0


if __name__ == "__main__":
    sys.exit(main())
