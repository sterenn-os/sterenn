#!/usr/bin/env python3
# /// script
# requires-python = ">=3.12"
# dependencies = ["numpy==2.5.5", "pillow==13.0.0"]
# ///
"""The fields of the line wallpapers, concept.py draws their lines over
them. Each has its own, so that no two wallpapers look alike:
- waves: the open sea, petrol blue deep at the bottom, lighter towards the
  top, a soft light along the crest of the waves
- shooting-stars: dusk, an azure horizon at the bottom rising to indigo
- star-trails: deep night, a teal glow low down, a little light around the
  pole the stars turn around
Gradients between a few colours, mixed in OKLab so that no grey band shows
between two hues, finely dithered. Positions in frame heights, y up, 0 at
the centre.
Usage: field.py waves|shooting-stars|star-trails OUT.png
"""
import math
import sys

import numpy as np
from PIL import Image

W, H = 5120, 2880
FIELDS = {
    # stops (position along the gradient, colour), the gradient's tilt (its
    # line leans by x * tilt), then soft lights
    "waves": dict(stops=[(-.66, "#072d6a"), (-.1, "#003f71"), (.66, "#005375")], tilt=.2,
                  crest=dict(color="#00698f", k=.42, at=(.08, -.02), size=(.62, .2), turn=-.38)),
    "shooting-stars": dict(stops=[(-.55, "#1473a7"), (-.3, "#0f54a5"), (.05, "#1d369a"), (.52, "#261d7a")],
                           tilt=.05),
    "star-trails": dict(stops=[(-.66, "#00507a"), (-.27, "#003069"), (.2, "#071f5d"), (.66, "#142872")], tilt=0,
                        glow=dict(color="#15378b", k=.5, at=(-.46, .17), size=.4)),
}
M1 = np.array([[.4122214708, .5363325363, .0514459929], [.2119034982, .6806995451, .1073969566],
               [.0883024619, .2817188376, .6299787005]])
M2 = np.array([[.2104542553, .7936177850, -.0040720468], [1.9779984951, -2.4285922050, .4505937099],
               [.0259040371, .7827717662, -.8086757660]])


def oklab(rgb):
    """sRGB (0 to 1, last axis) to OKLab."""
    rgb = np.asarray(rgb, np.float64)
    lin = np.where(rgb <= .04045, rgb / 12.92, ((rgb + .055) / 1.055) ** 2.4)
    return np.cbrt(lin @ M1.T) @ M2.T


def srgb(lab):
    """OKLab to sRGB, clipped to 0 to 1."""
    lin = np.clip(((lab @ np.linalg.inv(M2).T) ** 3) @ np.linalg.inv(M1).T, 0, None)
    return np.clip(np.where(lin <= .0031308, lin * 12.92, 1.055 * lin ** (1 / 2.4) - .055), 0, 1)


def color(hex_):
    return oklab([int(hex_[i:i + 2], 16) / 255 for i in (1, 3, 5)])


def smooth(t):
    return t * t * (3 - 2 * t)


def field(name, px, py):
    """The field's colours (OKLab) at these points."""
    f = FIELDS[name]
    pos = [p for p, _ in f["stops"]]
    labs = [color(c) for _, c in f["stops"]]
    t = np.clip(py + px * f["tilt"], pos[0], pos[-1])
    lab = np.zeros(t.shape + (3,))
    for i in range(len(pos) - 1):
        part = (t >= pos[i]) & (t <= pos[i + 1])
        u = smooth((t[part] - pos[i]) / (pos[i + 1] - pos[i]))[:, None]
        lab[part] = labs[i] * (1 - u) + labs[i + 1] * u
    if "glow" in f:
        g = f["glow"]
        a = np.exp(-((px - g["at"][0]) ** 2 + (py - g["at"][1]) ** 2) / g["size"]) * g["k"]
        lab += (color(g["color"]) - lab) * a[..., None]
    if "crest" in f:
        # a long soft light, turned along the waves' crest
        g = f["crest"]
        c, s = math.cos(g["turn"]), math.sin(g["turn"])
        dx, dy = px - g["at"][0], py - g["at"][1]
        u, v = (dx * c - dy * s) / g["size"][0], (dx * s + dy * c) / g["size"][1]
        lab += (color(g["color"]) - lab) * (np.exp(-u * u - v * v) * g["k"])[..., None]
    return lab


def main():
    name, out = sys.argv[1:3]
    rng = np.random.default_rng(57)
    img = np.zeros((H, W, 3), np.uint8)
    for top in range(0, H, 360):         # by bands of rows, to keep memory low
        y, x = np.mgrid[top:top + 360, 0:W].astype(np.float64)
        rgb = srgb(field(name, (x + .5 - W / 2) / H, (H / 2 - y - .5) / H)) * 255
        # a fine dither (a level up or down at most) keeps the gradients free of bands
        rgb += (rng.uniform(-.5, .5, rgb.shape[:2]) + rng.uniform(-.5, .5, rgb.shape[:2]))[..., None]
        img[top:top + 360] = np.clip(rgb + .5, 0, 255).astype(np.uint8)
    Image.fromarray(img).save(out)


if __name__ == "__main__":
    main()
