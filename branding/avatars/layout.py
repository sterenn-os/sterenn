"""Writes offsets.json from the motifs rendered alone, on a transparent
background, at 512x512: the shift that centres each motif's box on whole
pixels of the picture, and the sparkles (make.SPARKLES) that keep 10 px
clear of it, three at most.
Usage: python3 layout.py <PNG dir>
"""
import json
import pathlib
import sys

import numpy as np
from PIL import Image

import make

layout = {}
for name in make.MOTIFS:
    seen = np.array(Image.open(pathlib.Path(sys.argv[1]) / f"{name}.png"))[:, :, 3] > 40
    ys, xs = np.nonzero(seen)
    # Half pixels of the 256 px drawing are whole pixels of the picture
    dx, dy = (511 - xs.min() - xs.max()) / 2, (511 - ys.min() - ys.max()) / 2
    seen = np.roll(seen, (round(dy), round(dx)), (0, 1))
    clear = []
    for i, (x, y, r) in enumerate(make.SPARKLES):
        box = seen[max(0, 2 * (y - r - 10)):2 * (y + r + 10), max(0, 2 * (x - r - 10)):2 * (x + r + 10)]
        if not box.any() and len(clear) < 3:
            clear.append(i)
    layout[name] = {"shift": [round(dx) / 2, round(dy) / 2], "sparkles": clear}
lines = ",\n".join(f" {json.dumps(name)}: {json.dumps(value)}" for name, value in layout.items())
(pathlib.Path(__file__).parent / "offsets.json").write_text("{\n" + lines + "\n}\n")
