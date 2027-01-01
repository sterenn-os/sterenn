#!/usr/bin/env python3
# /// script
# requires-python = ">=3.12"
# dependencies = ["numpy==2.5.5", "pillow==13.0.0", "scipy==1.18.1"]
# ///
"""The release wallpapers: one per Sterenn OS release, after its star
(build_files/release-names), each its release's default wallpaper. They
make a series:
- the star sits left of center, with four rays,
- its constellation (stars.py) is drawn as on a sky chart around it, turned
  to unfold toward the lower right, the same size every time, inside BOX
  (clear of the panel, the dock and the name, whole on 4:3 screens),
- circles around the star, as orbits, on its night-blue field
  (shaders/release.frag), small stars around them (night_sky.py),
- "Sterenn OS" and the release's name in the bottom right corner, the name in
  Manrope Regular, pale blue (release-glyphs.json, from release_glyphs.py).
Needs numpy, pillow and scipy, and node with playwright.
Usage: release.py OUT_DIR   (sterenn-<Fedora release>-<name>.jpg for each
                             release up to Containerfile's BASE_TAG)
       release.py --defines NAME   (the shader's defines, to try changes)
       release.py --figures   (every release's constellation, which the first
                             steps tour draws: res/release-figures.json)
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
import night_sky
from stars import STARS

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
W, H = logo_mark.W, logo_mark.H
# In frame units (heights of the frame, y up, 0 at the center)
HERO = (-.46, .17)            # where the star sits
SPAN = .60                    # from the star to the figure's farthest star
TOWARD = math.radians(-22)    # the way the figure unfolds from the star
BOX = (-.62, -.30, .30, .40)  # the figure stays inside (x0, y0, x1, y1)
NAME_COLOR = "#9fc4ff"
GLYPHS = json.loads((HERE / "release-glyphs.json").read_text())
WORD = json.loads((HERE / "../logo/glyphs.json").read_text())["Sterenn OS"]


def releases():
    """(Fedora release, name) of every release up to the image's."""
    base = int(next(line.split('"')[1] for line in (ROOT / "Containerfile").read_text().splitlines()
                    if line.startswith("ARG BASE_TAG=")))
    names = [line.split() for line in (ROOT / "build_files/release-names").read_text().splitlines()
             if line[:1].isdigit()]
    return [(int(fedora), name) for fedora, name in names if int(fedora) <= base]


def project(stars):
    """Positions around the first star, in radians of sky, east to the left."""
    ra0, dec0 = math.radians(stars[0][1]), math.radians(stars[0][2])
    out = []
    for _, ra, dec, mag, _ in stars:
        ra, dec = math.radians(ra), math.radians(dec)
        x = math.cos(dec) * math.sin(ra - ra0)
        y = math.cos(dec0) * math.sin(dec) - math.sin(dec0) * math.cos(dec) * math.cos(ra - ra0)
        c = math.acos(max(-1., min(1., math.sin(dec0) * math.sin(dec)
                                   + math.cos(dec0) * math.cos(dec) * math.cos(ra - ra0))))
        k = c / math.sin(c) if c > 1e-9 else 1.
        out.append((-x * k, y * k, mag))
    return out


def layout(name):
    """How the figure lies on the frame: its stars around the first one
    (turned, in radians of sky), the turn, the scale and the first star's
    place."""
    p = project(STARS[name][0])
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
    return p, turn, scale, hx, hy


def figure(name):
    """The stars (x, y, magnitude) in frame units, and the lines."""
    p, _, scale, hx, hy = layout(name)
    return [(hx + x * scale, hy + y * scale, m) for x, y, m in p], STARS[name][1]


def travel(lines):
    """The lines in the order the light goes along them, from the first star."""
    seen, left, order = {0}, list(lines), []
    while left:
        for pair in left:
            a, b = pair if pair[0] in seen else pair[::-1]
            if a in seen:
                order.append((a, b))
                left.remove(pair)
                seen.add(b)
                break
        else:
            sys.exit("a part of the constellation is not joined to its first star")
    return order


def figures():
    """Every release's figure, as the first steps tour reads it: a line each,
    its stars and its lines as travel() orders them."""
    found = []
    for name in STARS:
        stars, lines = figure(name)
        stars = [(round(x, 4), round(y, 4), magnitude) for x, y, magnitude in stars]
        found.append(f'  "{name}": {json.dumps([stars, travel(lines)])}')
    return "{\n" + ",\n".join(found) + "\n}"


def chart(name):
    """The sky the figure is drawn on, as night_sky reads it."""
    _, turn, scale, hx, hy = layout(name)
    _, ra, dec, _, _ = STARS[name][0][0]
    return ra, dec, math.degrees(turn), scale, hx, hy


def corner(name):
    """The SVG of "Sterenn OS <name>" (right-aligned at logo_mark.NAME_BOX,
    in the letters of the logo) and its box in pixels."""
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


def clear(name):
    """The box around the name (frame units) that stays empty: a small star
    there would read as a full stop."""
    _, (x0, y0, x1, y1) = corner(name)
    pad = 60
    box = [(x0 - pad - W / 2) / H, (H / 2 - y1 - pad) / H, (x1 + pad - W / 2) / H, (H / 2 - y0 + pad) / H]
    if box[0] < BOX[2] and box[3] > BOX[1]:
        sys.exit(f"the name of {name} runs into the constellation's box")
    return box


def defines(name):
    stars, lines = figure(name)
    st = ", ".join(f"vec3({x:.4f}, {y:.4f}, {m})" for x, y, m in stars)
    # each star's own color, in the shaders' linear light
    tn = ", ".join("vec3({:.3f}, {:.3f}, {:.3f})".format(*night_sky.tint(bv) ** 2.2) for *_, bv in STARS[name][0])
    ln = ", ".join(f"ivec2({a}, {b})" for a, b in lines)
    return (f"#define NS {len(stars)}\n#define NL {len(lines)}\n"
            f"#define CLEAR vec4({', '.join(f'{v:.4f}' for v in clear(name))})\n"
            f"const vec3 ST[NS] = vec3[NS]({st});\nconst vec3 TINT[NS] = vec3[NS]({tn});\n"
            f"const ivec2 LN[NL] = ivec2[NL]({ln});")


def render(fedora, name, out):
    with tempfile.TemporaryDirectory() as tmp:
        env = dict(os.environ, SHADER_DEFINES=defines(name))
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
    # the small stars around, none of them on the figure or by the name
    stars, lines = figure(name)
    night_sky.draw(bg, chart(name), keep_off=[(x, y, .032) for x, y, _ in stars],
                   lines=[stars[a][:2] + stars[b][:2] for a, b in lines], box=clear(name))
    # a soft blue glow behind the letters
    a = fg[..., 3:4]
    glow = gaussian_filter(a[..., 0], 70)[..., None]
    img = bg + glow * np.array([79, 141, 255], np.float32) / 255 * .45
    img = img * (1 - a) + fg[..., :3] * a
    img = np.clip(img, 0, 1) * 255
    img += np.random.default_rng(fedora).normal(0, .8, img.shape[:2])[..., None]
    Image.fromarray(np.clip(img, 0, 255).astype(np.uint8)).save(out, quality=90, optimize=True)


def main():
    if sys.argv[1] == "--defines":
        print(defines(sys.argv[2]))
        return
    if sys.argv[1] == "--figures":
        print(figures())
        return
    for fedora, name in releases():
        if name not in STARS:
            sys.exit(f"no stars for {name} in stars.py")
        out = Path(sys.argv[1]) / f"sterenn-{fedora}-{name.lower()}.jpg"
        render(fedora, name, out)
        print(out)


if __name__ == "__main__":
    main()
