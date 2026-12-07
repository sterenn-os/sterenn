#!/usr/bin/env python3
# /// script
# requires-python = ">=3.12"
# dependencies = ["numpy==2.5.5", "pillow==13.0.0", "scipy==1.18.1"]
# ///
"""The fine lines of the line wallpapers, as a transparent SVG (5120x2880),
cyan to the logo's blue, drawn as thin as the orbits of the arcs and release
wallpapers:
- waves: waves of lines rising to the right
- shooting-stars: a meteor shower, every trail from the same point
- star-trails: a long exposure, the stars turning around the pole, set at
  the place of the release wallpapers' star (release.py HERO); the Little
  Bear's stars draw their true arcs, Polaris the small one by the pole
Usage: concept.py waves|shooting-stars|star-trails OUT.svg. Render with
render.js, then lay over shaders/field.frag with compose.py lines (build.sh).
"""
import math
import random
import sys

import night_sky
from release import HERO
from stars import STARS

W, H = 5120, 2880
BRAND, CYAN = (0x4f, 0x8d, 0xff), (0x5f, 0xe3, 0xff)
HAZE = (0xee, 0xf3, 0xff)
GOLD = (0xff, 0xe2, 0xc4)


def mix(a, b, t):
    t = min(max(t, 0), 1)
    return "#" + "".join(f"{round(x + (y - x) * t):02x}" for x, y in zip(a, b))


def waves():
    o = ['<defs><filter id="g2" x="-50%" y="-50%" width="200%" height="200%">'
         '<feGaussianBlur stdDeviation="90"/></filter></defs>',
         '<ellipse cx="3000" cy="1500" rx="1700" ry="600" fill="#4f8dff" opacity=".12" filter="url(#g2)"/>']
    for j in range(46):
        t = j / 45
        y0 = 2300 - t * 900
        amp = 380 + t * 260
        ph = t * 2.2
        pts = []
        # a point every 8 px: no visible corners, even on a 5K screen
        for x in range(0, W + 9, 8):
            y = y0 + amp * math.sin(x / W * 2.4 * math.pi + ph) * (.6 + .4 * math.sin(x / W * math.pi)) - t * 0.12 * x
            pts.append(f"{x} {y:.1f}")
        s = math.sin(t * math.pi)
        o.append(f'<path d="M{" L".join(pts)}" fill="none" stroke="{mix(BRAND, CYAN, t)}" '
                 f'stroke-width="{2.2 + 2.4 * s:.2f}" opacity="{.22 + .5 * s:.2f}"/>')
    return o


def shooting_stars():
    # all from the same point of the sky (the radiant), off the top left
    rx, ry = -.12 * W, -.18 * H
    rnd = random.Random(21)
    defs, paths = [], []
    for i in range(42):
        x, y = rnd.uniform(.15, 1.02) * W, rnd.uniform(.02, .72) * H
        dist = math.hypot(x - rx, y - ry)
        ux, uy = (x - rx) / dist, (y - ry) / dist
        mag = rnd.random() ** 2.5  # few bright ones
        length = 180 + 900 * mag + rnd.uniform(0, 120)
        tx, ty = x - ux * length, y - uy * length
        head = "#eef3ff" if mag > .55 else "#5fe3ff"
        # the trail fades out behind the head
        defs.append(f'<linearGradient id="m{i}" gradientUnits="userSpaceOnUse" x1="{tx:.0f}" y1="{ty:.0f}" '
                    f'x2="{x:.0f}" y2="{y:.0f}"><stop offset="0" stop-color="#4f8dff" stop-opacity="0"/>'
                    f'<stop offset=".7" stop-color="#5fe3ff" stop-opacity="{.35 + .4 * mag:.2f}"/>'
                    f'<stop offset="1" stop-color="{head}" stop-opacity="{.55 + .45 * mag:.2f}"/></linearGradient>')
        paths.append(f'<path d="M{tx:.1f} {ty:.1f} L{x:.1f} {y:.1f}" stroke="url(#m{i})" '
                     f'stroke-width="{2.2 + 3.4 * mag:.2f}" stroke-linecap="round" fill="none"/>')
    return ["<defs>" + "".join(defs) + "</defs>"] + paths


def star_trails():
    cx, cy = W / 2 + HERO[0] * H, H / 2 - HERO[1] * H
    far = math.hypot(max(cx, W - cx), max(cy, H - cy))
    sweep = math.radians(42)  # the same exposure for every star
    o = ['<defs><radialGradient id="glow"><stop offset="0" stop-color="#cfe0ff" stop-opacity=".3"/>'
         '<stop offset="1" stop-color="#4f8dff" stop-opacity="0"/></radialGradient></defs>',
         f'<circle cx="{cx:.1f}" cy="{cy:.1f}" r="170" fill="url(#glow)"/>']
    rnd = random.Random(45)
    # the stars the eye can see, at the scale of the Polaris wallpaper (none
    # right by the pole), and the Little Bear at its true place; the faintest
    # first, so that the bright ones lie on top
    sky = [star for star in night_sky.stars(6.1).tolist() if star[1] < 87]
    sky += [list(star[1:]) for star in STARS["Polaris"][0]]
    for ra, dec, m, bv in sorted(sky, key=lambda star: -star[2]):
        r = math.radians(90 - dec) * 1.93 * H
        if r > far:
            continue
        a0 = math.radians(ra)
        mag = min(max((6.3 - m) / 4.3, 0), 1) ** 1.25
        x0, y0 = cx + r * math.cos(a0), cy - r * math.sin(a0)
        x1, y1 = cx + r * math.cos(a0 + sweep), cy - r * math.sin(a0 + sweep)
        if mag < .4:
            col = mix(BRAND, CYAN, .35 + .5 * rnd.random())
        else:
            # white for the brightest, a little gold for the orange ones
            warm = min(max((bv - .6) / .9, 0), 1) * .5 * mag
            col = mix([c + (h - c) * mag for c, h in zip(CYAN, HAZE)], GOLD, warm)
        o.append(f'<path d="M{x0:.1f} {y0:.1f} A{r:.1f} {r:.1f} 0 0 0 {x1:.1f} {y1:.1f}" fill="none" '
                 f'stroke="{col}" stroke-width="{1.5 + 3.4 * mag:.2f}" stroke-linecap="round" '
                 f'opacity="{.26 + .62 * mag:.2f}"/>')
    return o


LINES = {"waves": waves, "shooting-stars": shooting_stars, "star-trails": star_trails}

if __name__ == "__main__":
    body = LINES[sys.argv[1]]()
    with open(sys.argv[2], "w") as svg:
        svg.write(f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {W} {H}" width="{W}" height="{H}">'
                  + "".join(body) + "</svg>")
