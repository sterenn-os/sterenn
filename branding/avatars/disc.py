# /// script
# requires-python = ">=3.12"
# dependencies = ["numpy==2.5.5", "pillow==13.0.0"]
# ///
"""Textures of the Moon and Sun avatars: the disc cut out of a NASA picture
from images.nasa.gov, both in the public domain.
moon: "Waning Gibbous", NASA's Scientific Visualization Studio, drawn from
Lunar Reconnaissance Orbiter data (GSFC_20171208_Archive_e001860).
sun: "SDO:AIA Full-Disk View of Launching Filament", the Sun in extreme
ultraviolet by the Solar Dynamics Observatory (GSFC_20171208_Archive_e002069).
Usage: python3 disc.py moon|sun SOURCE.jpg OUT.jpg
Needs pillow and numpy.
"""
import sys

import numpy as np
from PIL import Image

# level: what counts as lit, of 255. limbs: the sides of the disc that end on
# a limb (the Moon's right side ends on its night). margin: half-width of the
# texture in radii of the disc (DISC in the shader is 1 / margin).
DISCS = {
    "moon": {"level": 28, "limbs": "left", "margin": 1.015, "size": 1536},
    "sun": {"level": 60, "limbs": "both", "margin": 1.19, "size": 712},
}


def main(which, source, out):
    disc = DISCS[which]
    image = Image.open(source).convert("RGB")
    lit = np.asarray(image).astype(float).mean(axis=2) > disc["level"]
    # The first (and last) lit pixel of each row, then the circle that fits
    # those points best once the stray ones are out
    points = []
    for y, row in enumerate(lit):
        if row.sum() > 50:
            xs = np.flatnonzero(row)
            points += [(xs[0], y)] + ([(xs[-1], y)] if disc["limbs"] == "both" else [])
    points = np.array(points, float)
    for _ in range(3):
        a = np.c_[2 * points, np.ones(len(points))]
        cx, cy, c = np.linalg.lstsq(a, (points ** 2).sum(axis=1), rcond=None)[0]
        radius = np.sqrt(c + cx * cx + cy * cy)
        points = points[np.abs(np.hypot(points[:, 0] - cx, points[:, 1] - cy) - radius) < 3]
    half = radius * disc["margin"]
    box = [round(v) for v in (cx - half, cy - half, cx + half, cy + half)]
    texture = Image.new("RGB", (disc["size"],) * 2)
    texture.paste(image.crop(box).resize(texture.size, Image.LANCZOS))
    texture.save(out, quality=92)


if __name__ == "__main__":
    main(*sys.argv[1:4])
