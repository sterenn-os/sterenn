#!/usr/bin/env python3
# /// script
# requires-python = ">=3.12"
# dependencies = ["numpy==2.5.5", "pillow==13.0.0", "scipy==1.18.1"]
# ///
"""The boot screen's pictures: the stars and lines of the release's
constellation, and its chart (circles and small stars), all where the
release's wallpaper has them (../wallpaper/release.py), so that the
wallpaper can fade in over them (build_files/20-cosmic.sh makes that last
picture).

Each picture is light on transparency, at the size it has on a 2560x1440
screen. Their places go in sterenn.script, between its two "places" lines.
Usage: build.py  (rewrites the pictures and the places, for a new release)
"""
import math
import re
import sys
from pathlib import Path

import numpy as np
from PIL import Image

HERE = Path(__file__).resolve().parent
sys.path[:0] = [str(HERE.parent / "wallpaper"), str(HERE.parent / "logo")]
import night_sky  # noqa: E402
import release  # noqa: E402
from stars import STARS  # noqa: E402

THEME = HERE.parents[1] / "system_files/usr/share/plymouth/themes/sterenn"
W, H = 2560, 1440
PX = 1 / H  # a pixel, in frame units (release.py)
PAD = 3     # pixels around a line, for its soft edges


def linear(rgb):
    return (np.array([rgb >> 16, rgb >> 8 & 255, rgb & 255]) / 255) ** 2.2


# The colors of the wallpaper's shader (shaders/release.frag), in linear light
BRAND, SKY, ICE, HAZE, CYAN = map(linear, (0x4f8dff, 0x8fb6ff, 0xcfe0ff, 0xeef3ff, 0x5fe3ff))


def mix(a, b, t):
    return a + (b - a) * t


def smooth(a, b, x):
    t = np.clip((x - a) / (b - a), 0, 1)
    return t * t * (3 - 2 * t)


def save(name, rgb, alpha):
    pixels = np.dstack([np.broadcast_to(rgb, (*alpha.shape, 3)), alpha])
    Image.fromarray((np.clip(pixels, 0, 1) * 255 + .5).astype(np.uint8), "RGBA").save(
        THEME / f"{name}.png", optimize=True)


def save_light(name, light):
    """Light on black, as a color on transparency."""
    alpha = light.max(-1)
    save(name, np.where(alpha[..., None] > 1 / 512, light / np.maximum(alpha, 1 / 512)[..., None], 0), alpha)


def pixel(x, y):
    return W / 2 + x * H, H / 2 - y * H


def shine(magnitude):
    return min(max((5.2 - magnitude) / 3.3, 0), 1)


def radius(magnitude):
    return mix(1.9, 5.4, shine(magnitude) ** 1.2) * PX


def star(size, magnitude, tint, first):
    """A star, and the four rays of the release's own (the first one)."""
    along = (np.arange(size) + .5 - size / 2) * PX
    x, y = np.meshgrid(along, along)
    d, r = np.hypot(x, y)[..., None], radius(magnitude)
    light = mix(HAZE, tint, .12) * smooth(r + .8 * PX, r - .8 * PX, d) * 1.6
    light = light + mix(mix(BRAND, ICE, .6), tint, .55) * (
        np.exp(-d / (r * 1.5)) * .55 + np.exp(-d / (r * 6)) * (.05 + .11 * shine(magnitude)))
    if first:
        ax, ay, thin = abs(x)[..., None], abs(y)[..., None], .55 * PX

        def ray(across, out):
            return np.exp(-across / thin) * (np.exp(-out / .02) * .9 + np.exp(-out / .042) * .3) * smooth(.22, .06, out)
        soft = np.exp(-ax / (thin * 5) - ay / .03) + np.exp(-ay / (thin * 5) - ax / .03)
        light = light + HAZE * ((ray(ax, ay) + ray(ay, ax)) * 1.25 + soft * .1 + np.exp(-d / .0032) * 1.5)
        light = light + mix(BRAND, ICE, .45) * (np.exp(-d / .022) * .3 + np.exp(-d / .11) * .05)
    light = light * np.clip(1 - d / (size / 2 * PX), 0, 1) ** 2.2 * 1.68
    # the shader's tone curve
    return np.clip(light * (2.51 * light + .03) / (light * (2.43 * light + .59) + .14), 0, 1) ** (1 / 2.2)


def line(a, b, left, top, width, height):
    """How much each pixel holds of the line from a to b, which stops short
    of both stars."""
    (ax, ay, am), (bx, by, bm) = a, b
    (x0, y0), (x1, y1) = pixel(ax, ay), pixel(bx, by)
    length = math.hypot(x1 - x0, y1 - y0)
    ux, uy = (x1 - x0) / length, (y1 - y0) / length
    x, y = np.meshgrid(np.arange(width) + left + .5 - x0, np.arange(height) + top + .5 - y0)
    along, across = (x * ux + y * uy) * PX, abs(x * uy - y * ux) * PX
    gap_a, gap_b = radius(am) * 1.9 + .0075, radius(bm) * 1.9 + .0075
    return (smooth(1.32 * PX, .32 * PX, across) * smooth(gap_a, gap_a + .004, along)
            * smooth(gap_b, gap_b + .004, length * PX - along) * .75)


def chart(name, stars, lines):
    """The small stars and the circles around the release's star."""
    sky = np.zeros((H * 2, W * 2, 3), np.float32)
    night_sky.draw(sky, release.chart(name), keep_off=[(x, y, .032) for x, y, _ in stars],
                   lines=[stars[a][:2] + stars[b][:2] for a, b in lines], box=release.clear(name))
    small = np.asarray(Image.fromarray((np.clip(sky, 0, 1) * 255 + .5).astype(np.uint8)).resize(
        (W, H), Image.LANCZOS)).astype(np.float32) / 255
    cx, cy = pixel(*stars[0][:2])
    x, y = np.meshgrid(np.arange(W) + .5 - cx, np.arange(H) + .5 - cy)
    r = np.hypot(x, y) * PX
    rings = np.zeros((H, W, 3))
    for i in range(1, 5):
        at, half = i * .33, mix(1.15, .7, i / 7) * PX
        ring = smooth(half + PX, max(half - .6 * PX, 0), abs(r - at)) * .6 * .78 ** i
        rings += mix(CYAN, BRAND, np.clip(.5 + y * PX / at * .5, 0, 1)[..., None]) ** (1 / 2.2) * ring[..., None]
    return np.maximum(small, rings)


def travel(lines):
    """The lines in the order the light goes along them, from the first star."""
    seen, left, order = {0}, list(lines), []
    while left:
        for pair in list(left):
            a, b = pair if pair[0] in seen else pair[::-1]
            if a in seen:
                order.append((a, b))
                left.remove(pair)
                seen.add(b)
                break
        else:
            sys.exit("a part of the constellation is not joined to its first star")
    return order


def main():
    _, name = release.releases()[-1]
    stars, lines = release.figure(name)
    THEME.mkdir(parents=True, exist_ok=True)
    for old in THEME.glob("*.png"):
        old.unlink()
    places = []
    for i, (x, y, magnitude) in enumerate(stars):
        size = 660 if i == 0 else 186
        save_light(f"star{i}", star(size, magnitude, night_sky.tint(STARS[name][0][i][4]) ** 2.2, i == 0))
        x, y = pixel(x, y)
        places.append(f"star[{i}].x = {x - size / 2:.0f}; star[{i}].y = {y - size / 2:.0f};")
    for i, (a, b) in enumerate(travel(lines)):
        (x0, y0), (x1, y1) = pixel(*stars[a][:2]), pixel(*stars[b][:2])
        left, top = math.floor(min(x0, x1)) - PAD, math.floor(min(y0, y1)) - PAD
        width, height = math.ceil(max(x0, x1)) + PAD - left, math.ceil(max(y0, y1)) + PAD - top
        save(f"line{i}", mix(ICE, SKY, .25) ** (1 / 2.2), line(stars[a], stars[b], left, top, width, height))
        places.append(f"line[{i}].x = {left}; line[{i}].y = {top}; line[{i}].star = {b}; "
                      f"line[{i}].left = {int(x1 < x0)}; line[{i}].up = {int(y1 < y0)};")
    save_light("chart", chart(name, stars, lines))
    script = THEME / "sterenn.script"
    text = "\n".join([f"# {name}'s places", f"stars = {len(stars)};", f"lines = {len(lines)};", *places, "# end of places"])
    text, found = re.subn(r"(?ms)^# \w+'s places$.*^# end of places$", text, script.read_text())
    if found != 1:
        sys.exit(f"{script}: no lines for the places")
    script.write_text(text)


if __name__ == "__main__":
    main()
