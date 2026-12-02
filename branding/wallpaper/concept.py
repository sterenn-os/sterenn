#!/usr/bin/env python3
"""The fine lines of the line wallpapers, as a transparent SVG (5120x2880),
cyan to the logo's blue, drawn as thin as the orbits of the arcs and release
wallpapers:
- waves: waves of lines rising to the right
- galaxy: a tilted spiral galaxy, each arm a bundle of strands
- star-trails: a long exposure, the stars turning around the place of the
  release wallpapers' star (release.py HERO)
Usage: concept.py waves|galaxy|star-trails OUT.svg. Render with render.js,
then lay over shaders/field.frag with compose.py lines (build.sh).
"""
import math
import random
import sys

from release import HERO

W, H = 5120, 2880
BRAND, CYAN = (0x4f, 0x8d, 0xff), (0x5f, 0xe3, 0xff)
ICE, HAZE = (0xcf, 0xe0, 0xff), (0xee, 0xf3, 0xff)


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


def galaxy():
    cx, cy, tilt, turn, rim = .55 * W, .50 * H, .46, math.radians(-16), 2700

    def place(u, v):
        v *= tilt
        return (cx + u * math.cos(turn) - v * math.sin(turn),
                cy + u * math.sin(turn) + v * math.cos(turn))

    o = ['<defs><radialGradient id="core"><stop offset="0" stop-color="#cfe0ff" stop-opacity=".55"/>'
         '<stop offset=".35" stop-color="#8fb6ff" stop-opacity=".22"/>'
         '<stop offset="1" stop-color="#4f8dff" stop-opacity="0"/></radialGradient></defs>',
         f'<ellipse cx="{cx:.0f}" cy="{cy:.0f}" rx="620" ry="{620 * tilt:.0f}" fill="url(#core)" '
         f'transform="rotate({math.degrees(turn):.1f} {cx:.0f} {cy:.0f})"/>']
    rnd = random.Random(7)
    strands = 36
    for arm in range(2):
        for j in range(strands):
            # off the middle of the arm, where strands are thicker and brighter
            off = (j / (strands - 1) - .5) * 1.25 + rnd.uniform(-.05, .05)
            pitch = .40 + rnd.uniform(-.02, .02)
            start = 150 * (1 + rnd.uniform(-.12, .12))
            th0, th1 = .3 + rnd.uniform(0, .6), 2.6 * math.pi + rnd.uniform(-.8, .2)
            weight = max(0, 1 - abs(off) / .68) ** 1.4
            pts = []
            for i in range(261):
                th = th0 + (th1 - th0) * i / 260
                r = start * math.exp(pitch * th)
                if r > rim:
                    break
                a = th + off + arm * math.pi
                pts.append((r, place(r * math.cos(a), r * math.sin(a))))
            # short pieces, each strand fading in from the core and out at the rim
            for k in range(0, len(pts) - 1, 6):
                piece = pts[k:k + 7]
                t = piece[len(piece) // 2][0] / rim
                op = min(.9, (.16 + .7 * weight) * min(1, t / .10) * (1 - t) ** .9)
                if op < .02:
                    continue
                col = mix(CYAN, BRAND, (t - .1) / .7) if t > .1 else mix(ICE, CYAN, t / .1)
                d = "M" + " L".join(f"{x:.1f} {y:.1f}" for _, (x, y) in piece)
                o.append(f'<path d="{d}" fill="none" stroke="{col}" stroke-width="{2.2 + 2 * weight:.2f}" '
                         f'stroke-linecap="round" opacity="{op:.2f}"/>')
    return o


def star_trails():
    cx, cy = W / 2 + HERO[0] * H, H / 2 - HERO[1] * H
    far = math.hypot(max(cx, W - cx), max(cy, H - cy))
    sweep = math.radians(42)  # the same exposure for every star
    o = ['<defs><radialGradient id="glow"><stop offset="0" stop-color="#cfe0ff" stop-opacity=".45"/>'
         '<stop offset="1" stop-color="#4f8dff" stop-opacity="0"/></radialGradient></defs>']
    rnd = random.Random(45)
    for _ in range(480):
        r = 60 + math.sqrt(rnd.random()) * far  # evenly spread over the sky
        a0 = rnd.random() * 2 * math.pi
        mag = rnd.random() ** 3  # few bright stars
        x0, y0 = cx + r * math.cos(a0), cy + r * math.sin(a0)
        x1, y1 = cx + r * math.cos(a0 + sweep), cy + r * math.sin(a0 + sweep)
        col = mix(BRAND, CYAN, rnd.random() * .9) if mag < .55 else mix(CYAN, HAZE, mag)
        o.append(f'<path d="M{x0:.1f} {y0:.1f} A{r:.1f} {r:.1f} 0 0 1 {x1:.1f} {y1:.1f}" fill="none" '
                 f'stroke="{col}" stroke-width="{1.8 + 3.2 * mag:.2f}" stroke-linecap="round" '
                 f'opacity="{.22 + .6 * mag:.2f}"/>')
    # the pole star barely moves
    o.append(f'<circle cx="{cx:.1f}" cy="{cy:.1f}" r="150" fill="url(#glow)"/>')
    o.append(f'<circle cx="{cx:.1f}" cy="{cy:.1f}" r="11" fill="#eef3ff"/>')
    return o


LINES = {"waves": waves, "galaxy": galaxy, "star-trails": star_trails}

if __name__ == "__main__":
    body = LINES[sys.argv[1]]()
    with open(sys.argv[2], "w") as svg:
        svg.write(f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {W} {H}" width="{W}" height="{H}">'
                  + "".join(body) + "</svg>")
