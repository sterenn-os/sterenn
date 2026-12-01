#!/usr/bin/env python3
"""Foreground layer of the Sterenn OS logo scene (the website's header image),
as a transparent SVG.

The logo mark as a planet: the three bands of ../logo/mark.py, lit from the
top left with a soft shadow on the other side and a thin rim of light, in a
blue halo. The sky, the Milky Way and the stars are rendered by sky.py, and
show through the gaps between the bands.
Usage: foreground.py. Writes foreground.svg (5120x2880).
"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "logo"))
import mark  # noqa: E402

W, H = 5120, 2880
CX, CY = 3300, 1440              # planet centre
SCALE = 820 / mark.R             # mark units to pixels: a planet 820 px in radius
PR = mark.R * SCALE

# Each band lighter at its top left, darker at its bottom right
BANDS = (("#b4efff", "#7fe0ff", "#4fb6ef"), ("#7fb0ff", "#4f8dff", "#2f62e0"), ("#3a64dc", "#1d47c4", "#13308c"))

o = [f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {W} {H}" width="{W}" height="{H}">',
     '<title>Sterenn OS</title><defs>']
for i, (light, mid, dark) in enumerate(BANDS):
    o.append(f'<linearGradient id="band{i}" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="{light}"/>'
             f'<stop offset=".5" stop-color="{mid}"/><stop offset="1" stop-color="{dark}"/></linearGradient>')
o += ['<radialGradient id="halo"><stop offset="0" stop-color="#3f86ff" stop-opacity=".45"/>'
      '<stop offset=".45" stop-color="#2a5cff" stop-opacity=".12"/><stop offset="1" stop-color="#2a5cff" stop-opacity="0"/></radialGradient>',
      # the night side: a shadow growing towards the bottom right
      '<radialGradient id="shade" cx=".3" cy=".25" r="1"><stop offset=".45" stop-color="#020822" stop-opacity="0"/>'
      '<stop offset=".8" stop-color="#020822" stop-opacity=".5"/><stop offset="1" stop-color="#020822" stop-opacity=".8"/></radialGradient>',
      f'<clipPath id="bands"><g transform="translate({CX} {CY}) scale({SCALE:.4f})">'
      + "".join(f'<path d="{d}"/>' for d in mark.paths()) + '</g></clipPath>',
      '<filter id="b18" x="-50%" y="-50%" width="200%" height="200%"><feGaussianBlur stdDeviation="18"/></filter>',
      '</defs>']
o.append(f'<circle cx="{CX}" cy="{CY}" r="{PR * 3:.0f}" fill="url(#halo)"/>')
o.append(f'<g transform="translate({CX} {CY}) scale({SCALE:.4f})">'
         + "".join(f'<path d="{d}" fill="url(#band{i})"/>' for i, d in enumerate(mark.paths())) + '</g>')
o.append(f'<g clip-path="url(#bands)"><circle cx="{CX}" cy="{CY}" r="{PR:.0f}" fill="url(#shade)"/>'
         f'<circle cx="{CX}" cy="{CY}" r="{PR - 6:.0f}" fill="none" stroke="#e8fbff" stroke-width="16" '
         'opacity=".4" filter="url(#b18)"/></g>')
o.append('</svg>')
open("foreground.svg", "w").write("".join(o))
