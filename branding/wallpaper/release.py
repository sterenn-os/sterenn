#!/usr/bin/env python3
"""The release wallpapers: one per Sterenn OS release, after its star
(build_files/release-names), each the default wallpaper of its release. They
follow the same rules, so that they make a series:
- the release's star sits where the logo sits on the arcs wallpaper, left of
  centre, the only star with four thin rays
- its constellation, from the stars' real positions (stars.py), drawn as on
  a sky chart (azimuthal equidistant projection around the star, north up
  and east left as seen looking up), turned so that it unfolds from the star
  towards the lower right, the same size for every release, inside BOX:
  clear of the panel, the dock and the name, and whole on 4:3 screens
- circles around the star, as far apart on every release, that echo the
  orbits of the arcs wallpaper, over its night-blue field
  (shaders/release.frag); only the scatter of the small stars changes
- "Sterenn OS" and the release's name in the bottom right corner, where
  the arcs wallpaper had its name, the release's name in Manrope Regular,
  pale blue (release-glyphs.json, written by release_glyphs.py)
Usage: release.py OUT_DIR   (sterenn-<Fedora release>-<name>.jpg for each
                             release up to Containerfile's BASE_TAG)
       release.py --defines NAME   (the shader's defines, to try changes)
Needs numpy, pillow and scipy, and node with playwright.
"""
import json
import math
import os
import subprocess
import sys
import tempfile
from pathlib import Path

import numpy as np
from PIL import Image
from scipy.ndimage import gaussian_filter

import logo_mark
from stars import STARS

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
W, H = logo_mark.W, logo_mark.H
# In frame units (heights of the frame, y up, 0 at the centre)
HERO = (-.46, .17)            # where the star sits
SPAN = .60                    # from the star to the figure's farthest star
TOWARD = math.radians(-22)    # the way the figure unfolds from the star
BOX = (-.62, -.30, .30, .40)  # the figure stays inside (x0, y0, x1, y1)
NAME_COLOR = "#9fc4ff"
GLYPHS = json.loads((HERE / "release-glyphs.json").read_text())
WORD = json.loads((HERE / "../logo/glyphs.json").read_text())["Sterenn OS"]


def releases(everyone=False):
    """(Fedora release, name) of every release up to the image's."""
    base = int(next(line.split('"')[1] for line in (ROOT / "Containerfile").read_text().splitlines()
                    if line.startswith("ARG BASE_TAG=")))
    names = [line.split() for line in (ROOT / "build_files/release-names").read_text().splitlines()
             if line[:1].isdigit()]
    return [(int(fedora), name) for fedora, name in names if everyone or int(fedora) <= base]


def project(stars):
    """Positions around the first star, in radians of sky, east to the left."""
    ra0, dec0 = math.radians(stars[0][1]), math.radians(stars[0][2])
    out = []
    for _, ra, dec, mag in stars:
        ra, dec = math.radians(ra), math.radians(dec)
        x = math.cos(dec) * math.sin(ra - ra0)
        y = math.cos(dec0) * math.sin(dec) - math.sin(dec0) * math.cos(dec) * math.cos(ra - ra0)
        c = math.acos(max(-1., min(1., math.sin(dec0) * math.sin(dec)
                                   + math.cos(dec0) * math.cos(dec) * math.cos(ra - ra0))))
        k = c / math.sin(c) if c > 1e-9 else 1.
        out.append((-x * k, y * k, mag))
    return out


def figure(name):
    """The stars (x, y, magnitude) in frame units, and the lines."""
    stars, lines = STARS[name]
    p = project(stars)
    cx = sum(s[0] for s in p[1:]) / (len(p) - 1)
    cy = sum(s[1] for s in p[1:]) / (len(p) - 1)
    turn = TOWARD - math.atan2(cy, cx)
    ct, st = math.cos(turn), math.sin(turn)
    p = [(x * ct - y * st, x * st + y * ct, m) for x, y, m in p]
    xs, ys = [x for x, _, _ in p], [y for _, y, _ in p]
    far = max(math.hypot(x, y) for x, y, _ in p)
    # the same size for every release, smaller only when it would not fit
    scale = min(SPAN / far, (BOX[2] - BOX[0]) / (max(xs) - min(xs)), (BOX[3] - BOX[1]) / (max(ys) - min(ys)))
    # the star moves away from its place only to keep the figure in the box
    hx = min(max(HERO[0], BOX[0] - min(xs) * scale), BOX[2] - max(xs) * scale)
    hy = min(max(HERO[1], BOX[1] - min(ys) * scale), BOX[3] - max(ys) * scale)
    return [(hx + x * scale, hy + y * scale, m) for x, y, m in p], lines


def corner(name):
    """The SVG of "Sterenn OS <name>" (right-aligned at logo_mark.NAME_BOX,
    where the arcs wallpaper had its name, same letters) and its box in
    pixels."""
    k = logo_mark.NAME_K                    # pixels per logo unit
    s = 54 / WORD["ascender"]               # logo units per font unit (logo/build.py)
    own = GLYPHS["names"][name]
    word = logo_mark.TEXT_RIGHT - 118       # "Sterenn OS", in logo units
    gap = GLYPHS["space"] + own["lead"]       # font units
    total = word + (gap + own["width"]) * s
    right, bottom = logo_mark.NAME_BOX[2], logo_mark.NAME_BOX[3]
    x0, top = right - total * k, bottom - 62 * k
    logo = logo_mark.LOGO
    text = logo[logo.index('<g transform="translate(118'):logo.rindex("</svg>")]
    baseline = bottom - 8 * k               # the logo's baseline is at y 73 of 81
    svg = (f'<g transform="translate({x0 - 118 * k:.1f} {top - 19 * k:.1f}) scale({k:.4f})">{text}</g>'
           f'<g transform="translate({x0 + (word + gap * s) * k:.1f} {baseline:.1f}) '
           f'scale({k * s:.5f})"><path fill="{NAME_COLOR}" d="{own["d"]}"/></g>')
    return svg, (x0, top, right, bottom)


def defines(name, fedora):
    stars, lines = figure(name)
    _, (x0, y0, x1, y1) = corner(name)
    # no small stars right around the name, where one would read as a full stop
    pad = 60
    clear = [(x0 - pad - W / 2) / H, (H / 2 - y1 - pad) / H, (x1 + pad - W / 2) / H, (H / 2 - y0 + pad) / H]
    if clear[0] < BOX[2] and clear[3] > BOX[1]:
        sys.exit(f"the name of {name} runs into the constellation's box")
    st = ", ".join(f"vec3({x:.4f}, {y:.4f}, {m})" for x, y, m in stars)
    ln = ", ".join(f"ivec2({a}, {b})" for a, b in lines)
    return (f"#define NS {len(stars)}\n#define NL {len(lines)}\n#define SEED {fedora * 37.:.1f}\n"
            f"#define CLEAR vec4({', '.join(f'{v:.4f}' for v in clear)})\n"
            f"const vec3 ST[NS] = vec3[NS]({st});\nconst ivec2 LN[NL] = ivec2[NL]({ln});")


def render(fedora, name, out):
    with tempfile.TemporaryDirectory() as tmp:
        env = dict(os.environ, SHADER_DEFINES=defines(name, fedora))
        subprocess.run(["node", str(HERE / "shaders/render.js"), "release", f"{tmp}/sky.png"], check=True, env=env)
        svg, _ = corner(name)
        (Path(tmp) / "name.svg").write_text(
            f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {W} {H}">{svg}</svg>')
        subprocess.run(["node", str(HERE / "render.js"), f"{tmp}/name.svg", f"{tmp}/name.png"], check=True)
        fg = np.asarray(Image.open(f"{tmp}/name.png").convert("RGBA")).astype(np.float32) / 255
        bg = np.asarray(Image.open(f"{tmp}/sky.png").convert("RGB")).astype(np.float32) / 255
    ys, xs = np.nonzero(fg[..., 3] > .02)
    x0, y0, x1, y1 = logo_mark.safe_box()
    if xs.max() > x1 or ys.max() > y1:
        sys.exit(f"the name of {name} leaves the safe box {logo_mark.safe_box()}")
    # the same soft glow behind the letters as on the arcs wallpaper
    a = fg[..., 3:4]
    glow = gaussian_filter(a[..., 0], 70)[..., None]
    img = bg + glow * np.array([79, 141, 255], np.float32) / 255 * .45
    img = img * (1 - a) + fg[..., :3] * a
    img = np.clip(img, 0, 1) * 255
    img += np.random.default_rng(fedora).normal(0, .8, img.shape[:2])[..., None]
    Image.fromarray(np.clip(img, 0, 255).astype(np.uint8)).save(out, quality=90, optimize=True)


def main():
    if sys.argv[1] == "--defines":
        name = sys.argv[2]
        fedora = next(f for f, n in releases(everyone=True) if n == name)
        print(defines(name, fedora))
        return
    for fedora, name in releases():
        if name not in STARS:
            sys.exit(f"no stars for {name} in stars.py")
        out = Path(sys.argv[1]) / f"sterenn-{fedora}-{name.lower()}.jpg"
        render(fedora, name, out)
        print(out)


if __name__ == "__main__":
    main()
