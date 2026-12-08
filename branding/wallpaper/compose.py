#!/usr/bin/env python3
# /// script
# requires-python = ">=3.12"
# dependencies = ["numpy==2.5.5", "pillow==13.0.0"]
# ///
"""Composite the sky and foreground.png, add a fine grain (prevents banding in
the gradients) and write the final JPEG.
Usage: compose.py dark OUT.jpg (reads sky.png and foreground.png),
compose.py lines OUT.jpg FIELD.png LINES.png (the lines of a line wallpaper,
concept.py, over their field, with a finer grain), or compose.py jpeg OUT.jpg
IN.png (a shader wallpaper as it is)."""
import sys
import numpy as np
from PIL import Image

mode, out = sys.argv[1], sys.argv[2]


def finish(img):
    a = np.asarray(img.convert("RGB")).astype(np.float32)
    grain = np.random.default_rng(57).normal(0, 2.2, a.shape[:2]).astype(np.float32)[..., None]
    Image.fromarray(np.clip(a + grain, 0, 255).astype(np.uint8)).save(out, quality=92, subsampling=0, optimize=True)


if mode == "jpeg":
    Image.open(sys.argv[3]).convert("RGB").save(out, quality=90, optimize=True)
    sys.exit()
if mode == "lines":
    field = np.asarray(Image.open(sys.argv[3]).convert("RGB")).astype(np.float32)
    lines = np.asarray(Image.open(sys.argv[4]).convert("RGBA")).astype(np.float32)
    a = lines[..., 3:4] / 255
    img = field * (1 - a) + lines[..., :3] * a
    img += np.random.default_rng(57).normal(0, 1.2, img.shape[:2])[..., None]
    Image.fromarray(np.clip(img, 0, 255).astype(np.uint8)).save(out, quality=90, optimize=True)
    sys.exit()
sky = np.asarray(Image.open("sky.png").convert("RGB")).astype(np.float32) / 255
h, w = sky.shape[:2]
y, x = np.mgrid[0:h, 0:w]
spot = np.exp(-(((x - 3250) / 1900.0) ** 2 + ((y - 1500) / 1300.0) ** 2))[..., None]
dist = np.clip(np.sqrt(((x - w / 2) / w) ** 2 + ((y - h / 2) / h) ** 2) * 1.6, 0, 1)[..., None]
# quieter sky: dimmed Milky Way, a blue glow behind the planet, soft vignette
sky = (sky * 0.6 + spot * np.array([.05, .14, .42])) * (1 - 0.55 * dist)
sky = Image.fromarray((np.clip(sky, 0, 1) * 255).astype(np.uint8)).convert("RGBA")
finish(Image.alpha_composite(sky, Image.open("foreground.png").convert("RGBA")))
