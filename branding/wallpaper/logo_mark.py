#!/usr/bin/env python3
# /// script
# requires-python = ">=3.12"
# dependencies = ["numpy==2.5.5", "pillow==13.0.0", "scipy==1.18.1"]
# ///
"""Draw the logo mark over a rendered background, with a soft blue glow and
a sky of small stars (night_sky.py): the arcs wallpaper. Also where the
release wallpapers (release.py) put their name.
Usage: logo_mark.py BACKGROUND.png OUT.jpg
The mark sits at MARK (pixels), the orbits around it are spaced from
40 * SCALE pixels: keep LOGO and R of shaders/echoes.frag in step (see
defines()).
Needs numpy, pillow and scipy, and node with playwright (render.js).
"""
import subprocess
import sys
import tempfile
from pathlib import Path

import numpy as np
from PIL import Image
from scipy.ndimage import gaussian_filter

import night_sky

W, H = 5120, 2880
# The mark's place and size: those it has in a horizontal logo 559.7 logo
# units wide, drawn 2900 px wide and centred 60 px below the middle. The
# width of the name does not move it.
SCALE = 2900 / 559.7
MARK = (W / 2 - 559.7 * SCALE / 2 + 50 * SCALE, H / 2 + 60)
LOGO = (Path(__file__).parent / "../logo/sterenn-os-logo-horizontal-dark.svg").read_text()
# the horizontal logo's text runs from x 118 to its width less 6, and from
# y 19 to 81, in logo units
TEXT_RIGHT = float(LOGO.split('viewBox="0 0 ')[1].split()[0]) - 6
# COSMIC scales the wallpaper to fill the screen and crops the rest. The name
# of a release wallpaper sits close to the bottom right corner, just above the dock, as far right as
# it can while staying whole on these screen shapes (4:3, 5:4 and 21:9
# screens cut part of it).
RATIOS = {"16:9": 16 / 9, "16:10": 16 / 10, "3:2": 3 / 2}
BOTTOM = 0.075 * H  # from the bottom edge
RIGHT = 20  # from the right edge of the narrowest shape (3:2)


def visible(ratio):
    """The part of the wallpaper (x0, y0, x1, y1) a screen of this ratio shows."""
    w, h = min(W, H * ratio), min(H, W / ratio)
    return (W - w) / 2, (H - h) / 2, (W + w) / 2, (H + h) / 2


def safe_box():
    """The part every ratio in RATIOS shows."""
    boxes = [visible(r) for r in RATIOS.values()]
    return (max(b[0] for b in boxes), max(b[1] for b in boxes),
            min(b[2] for b in boxes), min(b[3] for b in boxes))


# The name: its letters as tall as those of a 559.7 units wide logo drawn
# 760 px wide
NAME_K = 760 / (559.7 - 118)
NAME_WIDTH = (TEXT_RIGHT - 118) * NAME_K
_right, _bottom = safe_box()[2] - RIGHT, H - BOTTOM
NAME_BOX = (_right - NAME_WIDTH, _bottom - 62 * NAME_K, _right, _bottom)
# The part of the sky behind the mark (night_sky.py): far from the Milky Way
SKY = (178, 57, 200, 1.75, .12, .02)


def defines():
    """Shader defines that centre the echoes on the mark."""
    x, y = (MARK[0] - W / 2) / H, (H / 2 - MARK[1]) / H
    return f"#define LOGO vec2({x:.4f}, {y:.4f})\n#define R {40 * SCALE / H:.4f}"


def main():
    here = Path(__file__).parent
    bg_path, out = sys.argv[1:3]
    logo = LOGO
    defs = logo[logo.index("<defs>"):logo.index("</defs>") + 7] if "<defs>" in logo else ""
    icon = logo[logo.index('<g transform="translate(50 50)">') + 32:logo.index('</g><g transform="translate(118')]
    svg = (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {W} {H}">{defs}'
           f'<g transform="translate({MARK[0]:.1f} {MARK[1]:.1f}) scale({SCALE:.4f})">{icon}</g></svg>')
    with tempfile.TemporaryDirectory() as tmp:
        (Path(tmp) / "mark.svg").write_text(svg)
        subprocess.run(["node", str(here / "render.js"), f"{tmp}/mark.svg", f"{tmp}/mark.png"], check=True)
        fg = np.asarray(Image.open(f"{tmp}/mark.png").convert("RGBA")).astype(np.float32) / 255
    bg = np.asarray(Image.open(bg_path).convert("RGB")).astype(np.float32) / 255
    # no star right by the mark
    night_sky.draw(bg, SKY, keep_off=[((MARK[0] - W / 2) / H, (H / 2 - MARK[1]) / H, .09)])
    a = fg[..., 3:4]
    glow = gaussian_filter(a[..., 0], 70)[..., None]
    img = bg + glow * np.array([79, 141, 255], np.float32) / 255 * .45
    img = img * (1 - a) + fg[..., :3] * a
    img = np.clip(img, 0, 1) * 255
    img += np.random.default_rng(1).normal(0, .8, img.shape[:2])[..., None]
    Image.fromarray(np.clip(img, 0, 255).astype(np.uint8)).save(out, quality=90, optimize=True)


if __name__ == "__main__":
    if sys.argv[1:] == ["--defines"]:
        print(defines())
    else:
        main()
