#!/usr/bin/env python3
"""The waves of the waves wallpaper, as a transparent SVG (5120x2880): fine
lines, cyan at the top to the logo's blue, drawn as thin as the orbits of
the arcs and release wallpapers.
Usage: concept.py waves OUT.svg. Render with render.js, then lay over the
field of shaders/waves.frag with compose.py waves.
"""
import math
import sys

out = sys.argv[2]
W, H = 5120, 2880
BRAND, CYAN = (0x4f, 0x8d, 0xff), (0x5f, 0xe3, 0xff)


def mix(a, b, t):
    return "#" + "".join(f"{round(x + (y - x) * t):02x}" for x, y in zip(a, b))


o = [f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {W} {H}" width="{W}" height="{H}"><defs>',
     '<filter id="g2" x="-50%" y="-50%" width="200%" height="200%"><feGaussianBlur stdDeviation="90"/></filter>',
     '</defs>',
     '<ellipse cx="3000" cy="1500" rx="1700" ry="600" fill="#4f8dff" opacity=".12" filter="url(#g2)"/>']
for j in range(46):
    t = j / 45
    y0 = 2300 - t * 900
    amp = 380 + t * 260
    ph = t * 2.2
    pts = []
    for x in range(0, W + 81, 80):
        y = y0 + amp * math.sin(x / W * 2.4 * math.pi + ph) * (.6 + .4 * math.sin(x / W * math.pi)) - t * 0.12 * x
        pts.append(f"{x} {y:.1f}")
    s = math.sin(t * math.pi)
    o.append(f'<path d="M{" L".join(pts)}" fill="none" stroke="{mix(BRAND, CYAN, t)}" '
             f'stroke-width="{2.2 + 2.4 * s:.2f}" opacity="{.22 + .5 * s:.2f}"/>')
o.append('</svg>')
open(out, "w").write("".join(o))
