#!/usr/bin/env python3
# /// script
# requires-python = ">=3.12"
# dependencies = ["numpy==2.5.5", "pillow==13.0.0"]
# ///
"""Render the profile pictures (avatars) of Sterenn OS.

Each picture is a shader (shaders/NAME.frag) drawn at four times its size,
scaled down, cut to a disc with a thin light edge and written as a 512x512
PNG to system_files/usr/share/pixmaps/faces. avatars.json gives each its sky.

Usage: python3 avatars/build.py [NAME ...]   (every picture by default)
       python3 avatars/build.py --check      (only checks, renders no picture)
Needs python3 with pillow, and node with playwright.
"""
import itertools
import json
import math
import os
import subprocess
import sys
import tempfile
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageFilter

HERE = Path(__file__).resolve().parent
FACES = HERE.parents[1] / "system_files/usr/share/pixmaps/faces"
AVATARS = json.loads((HERE / "avatars.json").read_text())
SIZE = 512
# Width of the light edge inside the disc, and how opaque it is
EDGE, EDGE_ALPHA = 11, 96
# What is brighter than this, of 255, glows
GLOW_FROM = 205
# Two skies closer than this in OKLab look alike
APART = 0.055


def oklab(color):
    """https://bottosson.github.io/posts/oklab/"""
    def linear(c):
        c /= 255
        return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4
    r, g, b = (linear(int(color[i:i + 2], 16)) for i in (1, 3, 5))
    l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b) ** (1 / 3)
    m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b) ** (1 / 3)
    s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b) ** (1 / 3)
    return (0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s,
            1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s,
            0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s)


def check_skies():
    """Every picture has a sky of its own."""
    problems = []
    for a, b in itertools.combinations(AVATARS, 2):
        distance = math.dist(oklab(AVATARS[a]["sky"][0]), oklab(AVATARS[b]["sky"][0]))
        if distance < APART:
            problems.append(f"{a} and {b}: skies too alike ({distance:.3f})")
    return problems


def render(name, out, size, defines=""):
    subprocess.run(["node", str(HERE / "render.js"), name, str(out), str(size)],
                   check=True, env={**os.environ, "SHADER_DEFINES": defines})


def check_centered(name, folder):
    """The subject's box sits in the middle, to half a pixel of the picture."""
    axes = AVATARS[name].get("centered", "")
    if not axes:
        return []
    mask = folder / f"{name}-mask.png"
    render(name, mask, SIZE * 2, "#define MASK")
    left, top, right, bottom = Image.open(mask).convert("L").point(lambda v: 255 * (v > 127)).getbbox()
    off = {"x": (left + right) / 4 - SIZE / 2, "y": (top + bottom) / 4 - SIZE / 2}
    return [f"{name}: subject {off[axis]:+.2f} px off the middle in {axis}" for axis in axes if abs(off[axis]) > 0.5]


def glow(image):
    """Light spills around what is bright, as in a camera."""
    bright = image.point(lambda v: max(0, v - GLOW_FROM) * 255 // (255 - GLOW_FROM))
    for radius, strength in ((image.width / 260, .5), (image.width / 64, .42)):
        halo = bright.filter(ImageFilter.GaussianBlur(radius)).point(lambda v: int(v * strength))
        image = ImageChops.screen(image, halo)
    return image


def finish(source, out):
    """Glow, then a disc on a transparent background, a thin light edge inside it."""
    k = 4
    image = glow(Image.open(source).convert("RGB")).resize((SIZE * k, SIZE * k), Image.LANCZOS).convert("RGBA")
    edge = Image.new("RGBA", image.size, (0, 0, 0, 0))
    w = EDGE * k
    ImageDraw.Draw(edge).ellipse((w // 2, w // 2, image.width - 1 - w // 2, image.height - 1 - w // 2),
                                 outline=(255, 255, 255, EDGE_ALPHA), width=w)
    image = Image.alpha_composite(image, edge)
    disc = Image.new("L", image.size, 0)
    ImageDraw.Draw(disc).ellipse((0, 0, image.width - 1, image.height - 1), fill=255)
    image.putalpha(disc)
    image.resize((SIZE, SIZE), Image.LANCZOS).save(out, optimize=True)


def main(args):
    only_check = "--check" in args
    names = [a for a in args if not a.startswith("--")] or sorted(AVATARS)
    problems = check_skies()
    with tempfile.TemporaryDirectory() as tmp:
        folder = Path(tmp)
        for name in names:
            problems += check_centered(name, folder)
            if not only_check:
                render(name, folder / f"{name}.png", SIZE * 4)
                finish(folder / f"{name}.png", FACES / f"{name}.png")
                print(name)
    for problem in problems:
        print(problem, file=sys.stderr)
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
