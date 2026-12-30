#!/usr/bin/env python3
"""Build the Sterenn theme for Firefox 157 and later: a static theme.

One theme holds both looks. Firefox picks "dark_theme" while COSMIC is dark.
Its colors are those of the frosted Sterenn windows. A silver wireframe fox,
lit by the four-ray star of the release wallpapers, looks up at it from a
deep sky, its head over the tab strip and the address bar row: nothing
tied to one release. The address field and the selected tab stay opaque.

Firefox installs only add-ons signed by Mozilla: sign-addon.yml has it signed
into system_files/usr/share/sterenn/firefox/sterenn-theme.xpi. Each change
needs a new VERSION (Mozilla signs each once): Firefox gets it from the site
(website/extensions.py).

Usage: python3 build.py OUTPUT_DIR      (writes the theme's files)
       python3 build.py pack OUTPUT.xpi (unsigned)
       python3 build.py --check XPI     (fails when XPI is not signed, or
       its files differ from this script's, e.g. a change here that was not
       followed by a new signed file)
"""
import json
import math
import pathlib
import random
import sys
import zipfile

ID = "firefox-theme@sterenn-os.github.io"
VERSION = "1.4"
UPDATES = "https://sterenn-os.org/extensions/updates.json"

DARK = {
    # The glass of Sterenn OS windows over the wallpaper
    "frame": "#142c68",
    "frame_inactive": "#1a2b57",
    "tab_background_text": "#c9d6f5",
    # Lighter than the frame and ringed with the logo's cyan: Firefox draws
    # no shadow under the selected tab
    "tab_selected": "#2b4689",
    "tab_text": "#ffffff",
    "tab_line": "rgba(127, 224, 255, 0.55)",
    "tab_loading": "#7fe0ff",
    # About #152e6b over the frame: the fox shows through
    "toolbar": "rgba(29, 55, 122, 0.15)",
    "toolbar_text": "#eef3ff",
    "bookmark_text": "#eef3ff",
    "icons": "#eef3ff",
    "icons_attention": "#7fe0ff",
    "button_background_hover": "rgba(255, 255, 255, 0.10)",
    "button_background_active": "rgba(255, 255, 255, 0.17)",
    # No line between the tabs and the address bar: it would cross the fox
    "toolbar_top_separator": "rgba(0, 0, 0, 0)",
    "toolbar_bottom_separator": "rgba(4, 12, 40, 0.55)",
    "toolbar_vertical_separator": "rgba(160, 200, 255, 0.20)",
    "toolbar_field": "#10245a",
    "toolbar_field_border": "rgba(160, 200, 255, 0.20)",
    "toolbar_field_text": "#ffffff",
    "toolbar_field_focus": "#0e2054",
    "toolbar_field_text_focus": "#ffffff",
    "toolbar_field_border_focus": "#4f8dff",
    "toolbar_field_highlight": "rgba(79, 141, 255, 0.60)",
    "toolbar_field_highlight_text": "#ffffff",
    "popup": "#18326f",
    "popup_text": "#ffffff",
    "popup_border": "rgba(160, 200, 255, 0.20)",
    "popup_highlight": "#2b4689",
    "popup_highlight_text": "#ffffff",
    "sidebar": "#1b3576",
    "sidebar_text": "#ffffff",
    "sidebar_border": "rgba(4, 12, 40, 0.55)",
    # Firefox writes the hint of the search field at 54% of ntp_text: these
    # keep its contrast over 4.5:1
    "ntp_background": "#10245a",
    "ntp_card_background": "#1c3673",
    "ntp_text": "#ffffff",
}

# The light glass of Sterenn OS windows, the drawing in blue ink
LIGHT = {
    "frame": "#c6d0e4",
    "frame_inactive": "#ccd2de",
    "tab_background_text": "#1f2a44",
    "tab_selected": "#f6f8fd",
    "tab_text": "#0b1530",
    "tab_line": "rgba(29, 71, 196, 0.35)",
    "tab_loading": "#1d47c4",
    # About #ccd5e7 over the frame: the fox shows through
    "toolbar": "rgba(236, 241, 250, 0.15)",
    "toolbar_text": "#16213b",
    "bookmark_text": "#16213b",
    "icons": "#16213b",
    "icons_attention": "#1d47c4",
    "button_background_hover": "rgba(13, 30, 80, 0.08)",
    "button_background_active": "rgba(13, 30, 80, 0.14)",
    "toolbar_top_separator": "rgba(0, 0, 0, 0)",
    "toolbar_bottom_separator": "rgba(29, 63, 168, 0.16)",
    "toolbar_vertical_separator": "rgba(29, 63, 168, 0.20)",
    "toolbar_field": "#fbfcff",
    "toolbar_field_border": "rgba(29, 63, 168, 0.20)",
    "toolbar_field_text": "#0b1530",
    "toolbar_field_focus": "#ffffff",
    "toolbar_field_text_focus": "#0b1530",
    "toolbar_field_border_focus": "#1d47c4",
    "toolbar_field_highlight": "rgba(29, 71, 196, 0.25)",
    "toolbar_field_highlight_text": "#0b1530",
    "popup": "#f8faff",
    "popup_text": "#0b1530",
    "popup_border": "rgba(29, 63, 168, 0.18)",
    "popup_highlight": "#dbe5f8",
    "popup_highlight_text": "#0b1530",
    "sidebar": "#e4eaf5",
    "sidebar_text": "#0b1530",
    "sidebar_border": "rgba(29, 63, 168, 0.16)",
    "ntp_background": "#e9eef8",
    "ntp_card_background": "#ffffff",
    "ntp_text": "#000000",
}

# The top toolbars of Firefox 157: tab strip, navigation and bookmarks
HEADER = 118
# The drawing, anchored to the window's top right corner: wide enough for
# most screens, its sky thinning out toward the tabs
WIDTH, HEIGHT = 2560, 160

# The fox's head and chest in profile, looking up to the left, as a
# wireframe: its outline (running so that (dy, -dx) points out), points
# inside, the height of each point in a rounded relief, and the triangles
# between them (indices into both, outline first)
FOX_RING = (
    (122, 57), (132, 70), (146, 86), (160, 104), (172, 124), (178, 146), (140, 150), (100, 150),
    (56, 146), (55, 124), (57, 108), (62, 94), (66, 80), (62, 68), (57.5, 59), (47, 50.5),
    (36, 44.5), (24.5, 39), (15.5, 34), (9, 26.5), (6.5, 19.5), (11, 16.5), (23.5, 16), (38, 15),
    (51, 12.5), (60, 8.5), (68.5, 5.5), (73.5, -3), (80, -14), (86, -23.5), (92, -31.5), (95, -22),
    (97.5, -11), (100.5, 0), (102.5, 9.5), (108, 17), (112.5, 30), (115, 47),
)
FOX_INSIDE = (
    (47.5, 18), (59.5, 18.5), (59, 12.5), (32.5, 21), (19.5, 24.5), (37.5, 36.5), (51, 31), (67.5, 30.5),
    (72.5, 15.5), (87.5, 4), (87, -14.5), (92.5, 19.5), (102.5, 30), (82.5, 36), (68, 47), (86, 49),
    (103, 46.5), (115.5, 138), (96, 126.5), (136.5, 113), (74, 132), (114, 87), (93.5, 94.5), (117, 113.5),
    (77.5, 112), (97.5, 77), (146.5, 127.5), (130, 93), (80.5, 67.5), (160.5, 138),
)
FOX_RELIEF = (
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 19.7, 27.3, 16.1, 21.4, 25.8, 25.1, 38.3, 43.3, 29.6, 33.4,
    21.9, 34.1, 28, 49.5, 36.1, 48.5, 31.1, 31, 43, 44.3, 35.4, 44.9,
    49.6, 54.3, 41.1, 50.4, 42, 36.8, 37.6, 27.9,
)
FOX_FACETS = (
    (21, 19, 20), (19, 42, 18), (42, 21, 22), (42, 19, 21), (44, 39, 45), (39, 44, 38), (42, 17, 18), (64, 3, 4),
    (0, 59, 63), (59, 65, 61), (39, 46, 45), (66, 53, 63), (66, 12, 13), (50, 35, 36), (65, 1, 2), (1, 59, 0),
    (1, 65, 59), (53, 54, 63), (54, 0, 63), (54, 50, 36), (41, 23, 38), (41, 44, 43), (44, 41, 38), (17, 41, 43),
    (41, 17, 42), (23, 41, 22), (41, 42, 22), (24, 39, 38), (23, 24, 38), (44, 15, 43), (58, 7, 8), (9, 58, 8),
    (62, 9, 10), (9, 62, 58), (11, 62, 10), (67, 4, 5), (67, 64, 4), (65, 57, 61), (61, 57, 55), (57, 64, 55),
    (64, 57, 3), (3, 57, 2), (57, 65, 2), (31, 29, 30), (46, 51, 45), (51, 54, 53), (54, 51, 50), (37, 54, 36),
    (54, 37, 0), (40, 24, 25), (24, 40, 39), (40, 46, 39), (16, 17, 43), (15, 16, 43), (52, 44, 45), (52, 15, 44),
    (52, 14, 15), (51, 52, 45), (52, 51, 53), (66, 52, 53), (52, 66, 13), (14, 52, 13), (60, 66, 63), (66, 60, 12),
    (59, 60, 63), (60, 11, 12), (11, 60, 62), (60, 59, 61), (56, 61, 55), (62, 56, 58), (56, 60, 61), (60, 56, 62),
    (7, 56, 55), (56, 7, 58), (64, 6, 55), (67, 6, 64), (6, 7, 55), (6, 67, 5), (50, 49, 35), (51, 49, 50),
    (47, 49, 46), (49, 51, 46), (48, 29, 31), (26, 47, 46), (26, 40, 25), (40, 26, 46), (33, 34, 47), (34, 49, 47),
    (49, 34, 35), (32, 33, 47), (48, 32, 47), (32, 48, 31), (26, 27, 47), (48, 28, 29), (28, 48, 47), (27, 28, 47),
)
# Lines over the mesh (far ear, inner edge of the near ear, mouth), the eye,
# and the nose and ear tips, where a glint sits
FOX_LINES = (
    ((96, 1.9), (101.4, -9.2), (106.4, -18.4), (110.8, -24.6), (110.5, -13.4), (110, -1.3), (108.6, 14.8)),
    ((91.9, -31.7), (86.7, -12.3), (87.3, 4.1)),
    ((9.2, 25.4), (18.4, 30.4), (29.7, 34.8), (37.5, 36.5)),
)
FOX_EYE = ((47.4, 18.7), (53, 16.7), (59.3, 18.4), (54.1, 20.8))
FOX_NOSE, FOX_EAR_TIP = (6.3, 19.6), (91.9, -31.7)
# Its size and place: the head over the tab strip and the address bar
# row, between the address field and the account button, its nape 209 px from
# the right, the neck fading out over the bookmarks bar. The star it looks at,
# up to the left, lights it
FOX_SCALE = .72
FOX_LEFT = WIDTH - 209 - 115 * FOX_SCALE
FOX_TOP = 2 - min(y for _, y in FOX_RING) * FOX_SCALE
STAR = (round(FOX_LEFT + min(x for x, _ in FOX_RING) * FOX_SCALE - 98), 10)
# How much of the fox shows down the header (y in px, opacity): whole over the
# tabs and the address bar, gone at the end of the bookmarks bar
FOX_FADE = ((0, 1), (62, 1), (74, .82), (84, .56), (94, .3), (104, .11), (114, 0))
STARLIGHT = (-.55, -.6, .58)


def svg(body, width=WIDTH, height=HEIGHT, defs=""):
    return (f'<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" '
            f'viewBox="0 0 {width} {height}">\n<defs>{defs}</defs>\n{body}</svg>\n').encode()


def tint(bv):
    """A star's color from its B-V, blue-white to gold (as the wallpaper's
    night_sky.tint)."""
    knots = (-.3, 0., .4, .8, 1.2, 1.6)
    channels = ((.78, .86, .98, 1., 1., 1.), (.86, .91, .97, .96, .92, .88), (1., 1., 1., .92, .84, .76))
    bv = min(max(bv, knots[0]), knots[-1])
    i = next(i for i in range(1, len(knots)) if bv <= knots[i])
    t = (bv - knots[i - 1]) / (knots[i] - knots[i - 1])
    return "#" + "".join(f"{round((c[i - 1] + (c[i] - c[i - 1]) * t) * 255):02x}" for c in channels)


def dust(seed, count, width, dark, faint=False, keep=()):
    """Small stars, most of them faint as in the real sky, sized and lit by
    magnitude, none within keep's circles (x, y, radius). Fixed seed: the
    same sky on every build."""
    rng = random.Random(seed)
    dots = []
    for _ in range(count):
        x, y = rng.uniform(0, width), rng.uniform(2, HEADER - 2)
        mag = 8.2 - 5.2 * (1 - rng.random() ** .35)
        warm = rng.random()
        if any(math.hypot(x - kx, y - ky) < kr for kx, ky, kr in keep):
            continue
        shine = min(max((7.6 - mag) / 4.6, 0.), 1.) * (.5 if faint else 1.)
        r = .38 + .78 * shine ** 1.4
        if dark:
            color = tint(.2 + warm) if warm < .35 else "#eef3ff"
            alpha = .16 + .62 * shine
        else:
            color = "#2f6bff" if warm < .3 else "#1d3fa8"
            alpha = .10 + .40 * shine
        dots.append(f'<circle cx="{x:.1f}" cy="{y:.1f}" r="{r:.2f}" fill="{color}" fill-opacity="{alpha:.2f}"/>\n')
    return "".join(dots)


def glint(x, y, size, color, opacity=.95):
    """A tiny four-ray star."""
    w = size * .16
    return (f'<path d="M{x - size:.2f},{y} Q{x},{y - w:.2f} {x + size:.2f},{y} Q{x},{y + w:.2f} {x - size:.2f},{y}Z '
            f'M{x},{y - size:.2f} Q{x + w:.2f},{y} {x},{y + size:.2f} Q{x - w:.2f},{y} {x},{y - size:.2f}Z" '
            f'fill="{color}" fill-opacity="{opacity}"/>')


def fox_box():
    """Left, top and right of the fox in the drawing."""
    xs, ys = [x for x, _ in FOX_RING], [y for _, y in FOX_RING]
    return (FOX_LEFT + min(xs) * FOX_SCALE, FOX_TOP + min(ys) * FOX_SCALE,
            FOX_LEFT + max(xs) * FOX_SCALE)


def lighting(points):
    """How much light each facet catches from the star, 0 to 1: the mesh as
    a rounded relief lit from the upper left, front."""
    size = math.hypot(*STARLIGHT)
    light = []
    for facet in FOX_FACETS:
        (ax, ay, az), (bx, by, bz), (cx, cy, cz) = ((*points[i], FOX_RELIEF[i]) for i in facet)
        u, v = (bx - ax, by - ay, bz - az), (cx - ax, cy - ay, cz - az)
        n = (u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0])
        if n[2] < 0:
            n = tuple(-c for c in n)
        light.append(max(0., sum(a * b for a, b in zip(n, STARLIGHT)) / math.hypot(*n) / size))

    # Stretched so that the darkest and brightest twentieth reach 0 and 1
    def rank(q):
        ordered = sorted(light)
        at = q * (len(ordered) - 1)
        low = int(at)
        return ordered[low] + (ordered[min(low + 1, len(ordered) - 1)] - ordered[low]) * (at - low)
    low, high = rank(.05), rank(.95)
    return [min(max((b - low) / (high - low), 0.), 1.) for b in light]


def fox(dark):
    """The fox as a silver wireframe lit by the star: facets catching its
    light, lines brighter where they face it, a few lit points, stardust
    off the back of the head, glints at the tips. In light mode, steel lines
    on a white breath of light, the facets in shadow tinted instead. Fixed
    seed: the same on every build."""
    if dark:
        head, tail, node, near, far, bloom = "#ffffff", "#c3d0ea", "#ffffff", "#d6e6ff", "#a9bde8", .95
        lines, lit = (.28, .5, .75, 1.), (.9, .45)
    else:
        head, tail, node, near, far, bloom = "#2c3a58", "#56688e", "#1f2b45", "#ffffff", "#ffffff", .55
        lines, lit = (.4, .58, .78, .95), (.5, .25)
    px = 1 / FOX_SCALE      # one screen pixel, in the fox's units
    points = FOX_RING + FOX_INSIDE
    outline = len(FOX_RING)
    left, right = min(x for x, _ in FOX_RING), max(x for x, _ in FOX_RING)
    rng = random.Random(5)
    stops = "".join(f'<stop offset="{y / HEIGHT:.4g}" stop-color="#fff" stop-opacity="{a}"/>' for y, a in FOX_FADE)
    defs = (f'<linearGradient id="line" x1="{left:g}" y1="0" x2="{right:g}" y2="0" gradientUnits="userSpaceOnUse">'
            f'<stop offset="0" stop-color="{head}"/><stop offset="1" stop-color="{tail}"/></linearGradient>'
            f'<linearGradient id="bloom" x1="{left:g}" y1="0" x2="{right:g}" y2="0" gradientUnits="userSpaceOnUse">'
            f'<stop offset="0" stop-color="{near}"/><stop offset="1" stop-color="{far}"/></linearGradient>'
            f'<radialGradient id="lit"><stop offset="0" stop-color="{node}" stop-opacity="{lit[0]}"/>'
            f'<stop offset=".35" stop-color="{near}" stop-opacity="{lit[1]}"/>'
            f'<stop offset="1" stop-color="{near}" stop-opacity="0"/></radialGradient>'
            f'<filter id="wide" x="-15%" y="-30%" width="130%" height="160%">'
            f'<feGaussianBlur stdDeviation="{2.2 * px:.2f}"/></filter>'
            f'<filter id="close" x="-15%" y="-30%" width="130%" height="160%">'
            f'<feGaussianBlur stdDeviation="{.8 * px:.2f}"/></filter>'
            f'<linearGradient id="fade" x1="0" y1="0" x2="0" y2="1">{stops}</linearGradient>'
            f'<mask id="fading" maskUnits="userSpaceOnUse" x="0" y="0" width="{WIDTH}" height="{HEIGHT}">'
            f'<rect x="0" y="0" width="{WIDTH}" height="{HEIGHT}" fill="url(#fade)"/></mask>')
    light = lighting(points)
    # Facets: lit by the star at night, shaded by day
    body = ""
    for facet, b in zip(FOX_FACETS, light):
        alpha = .01 + .46 * b ** 2 if dark else .02 + .30 * (1 - b) ** 2
        body += (f'<polygon points="{" ".join(f"{x:g},{y:g}" for x, y in (points[i] for i in facet))}" '
                 f'fill="url(#line)" fill-opacity="{alpha:.3f}"/>\n')
    # The lines inside, in four brightnesses, brighter beside lit facets
    beside = {}
    for facet, b in zip(FOX_FACETS, light):
        for a, c in zip(facet, facet[1:] + facet[:1]):
            beside.setdefault((min(a, c), max(a, c)), []).append(b)
    inside, shades = "", ["", "", "", ""]
    for (a, b), lights in sorted(beside.items()):
        if a < outline and b < outline and (b - a == 1 or b - a == outline - 1):
            continue
        segment = f"M{points[a][0]:g},{points[a][1]:g}L{points[b][0]:g},{points[b][1]:g}"
        inside += segment
        shades[min(3, max(0, int((max(lights) * .8 + .35 * rng.random()) * 4)))] += segment
    # The outline, brightest where it faces the star
    rims = ["", "", ""]
    for i in range(outline):
        (x1, y1), (x2, y2) = FOX_RING[i], FOX_RING[(i + 1) % outline]
        out = ((y2 - y1) / math.hypot(x2 - x1, y2 - y1), (x1 - x2) / math.hypot(x2 - x1, y2 - y1))
        facing = (out[0] * STARLIGHT[0] + out[1] * STARLIGHT[1]) / math.hypot(*STARLIGHT[:2])
        rims[0 if facing < .2 else 1 if facing < .6 else 2] += f"M{x1:g},{y1:g}L{x2:g},{y2:g}"
    ring = "M" + "L".join(f"{x:g},{y:g}" for x, y in FOX_RING) + "Z"
    strokes = "".join(f'<path d="M{"L".join(f"{x:g},{y:g}" for x, y in line)}" fill="none" stroke="STROKE" '
                      f'stroke-width="WIDTH" stroke-opacity="{alpha}" stroke-linejoin="round"/>'
                      for line, alpha in zip(FOX_LINES, (.55, .8, .8)))
    body += (f'<g filter="url(#wide)" opacity="{bloom}">'
             f'<path d="{ring}" fill="none" stroke="url(#bloom)" stroke-width="{2.6 * px:.2f}" stroke-linejoin="round"/>'
             f'<path d="{inside}" fill="none" stroke="url(#bloom)" stroke-width="{1.1 * px:.2f}" stroke-opacity=".8"/>'
             + strokes.replace("STROKE", "url(#bloom)").replace("WIDTH", f"{2 * px:.2f}") + '</g>\n'
             f'<g filter="url(#close)" opacity="{bloom}">'
             f'<path d="{ring}" fill="none" stroke="url(#bloom)" stroke-width="{1.6 * px:.2f}" stroke-linejoin="round"/></g>\n')
    for shade, alpha in zip(shades, lines):
        body += (f'<path d="{shade}" fill="none" stroke="url(#line)" stroke-opacity="{alpha}" '
                 f'stroke-width="{.5 * px:.2f}" stroke-linecap="round"/>\n')
    for rim, alpha in zip(rims, (.6, .85, 1)):
        body += (f'<path d="{rim}" fill="none" stroke="url(#line)" stroke-opacity="{alpha}" '
                 f'stroke-width="{(1.15 if alpha == 1 else .9) * px:.2f}" stroke-linecap="round"/>\n')
    body += strokes.replace("STROKE", "url(#line)").replace("WIDTH", f"{.9 * px:.2f}") + "\n"
    if dark:
        # Stardust leaving the back of the head and the ear, away from the
        # star, smaller and fainter as it drifts off, none near the buttons
        drift = random.Random(17)
        for i in range(outline):
            (x1, y1), (x2, y2) = FOX_RING[i], FOX_RING[(i + 1) % outline]
            length = math.hypot(x2 - x1, y2 - y1)
            nx, ny = (y2 - y1) / length, (x1 - x2) / length
            if min(y1, y2) > 62 or max(x1, x2) < 70 or nx < .25:
                continue
            for _ in range(int(length / 1.1)):
                t = drift.random()
                d = 1.5 + 34 * drift.random() ** 2.6
                x, y = x1 + (x2 - x1) * t + nx * d + d * .3, y1 + (y2 - y1) * t + ny * d - d * .55
                if FOX_LEFT + x * FOX_SCALE > WIDTH - 170:
                    continue
                fade = 1 - d / 38
                body += (f'<circle cx="{x:.1f}" cy="{y:.1f}" r="{(.18 + .32 * fade * drift.random()) * px:.2f}" '
                         f'fill="{node}" fill-opacity="{(.2 + .7 * fade) * drift.random() ** .6:.2f}"/>')
                if drift.random() < .05 * fade:
                    body += f'<circle cx="{x:.1f}" cy="{y:.1f}" r="{1.8 * px:.2f}" fill="url(#lit)"/>'
        body += "\n"
    # Its points, more of them lit on the bright side
    brightness = [0.] * len(points)
    for facet, b in zip(FOX_FACETS, light):
        for i in facet:
            brightness[i] = max(brightness[i], b)
    glow = ""
    for i, (x, y) in enumerate(points):
        r = (.62 if i < outline else .5) * px
        body += (f'<circle cx="{x:g}" cy="{y:g}" r="{r:.2f}" fill="{node}" '
                 f'fill-opacity="{.45 + .55 * brightness[i] * rng.random():.2f}"/>')
        if rng.random() < .05 + .2 * brightness[i]:
            glow += f'<circle cx="{x:g}" cy="{y:g}" r="{2.4 * px:.2f}" fill="url(#lit)"/>'
    body += f"\n{glow}\n"
    body += glint(*FOX_NOSE, round(4.2 * px, 2), node) + glint(*FOX_EAR_TIP, round(3 * px, 2), node) + "\n"
    # The eye, with a spark of light in it
    body += f'<polygon points="{" ".join(f"{x:g},{y:g}" for x, y in FOX_EYE)}" fill="{node}"/>'
    ex, ey = (sum(c) / len(FOX_EYE) for c in zip(*FOX_EYE))
    if dark:
        body += f'<circle cx="{ex:.1f}" cy="{ey:.1f}" r="{3 * px:.2f}" fill="url(#lit)"/>\n'
    else:
        body += f'<circle cx="{ex - 1:.1f}" cy="{ey - .6:.1f}" r="{.45 * px:.2f}" fill="#ffffff"/>\n'
    return defs, (f'<g mask="url(#fading)"><g transform="translate({FOX_LEFT},{FOX_TOP:.2f}) '
                  f'scale({FOX_SCALE})">\n{body}</g></g>\n')


def mix(a, b, t):
    return "#" + "".join(f"{round(int(a[i:i + 2], 16) * (1 - t) + int(b[i:i + 2], 16) * t):02x}"
                         for i in (1, 3, 5))


def star(dark):
    """The star of the release wallpapers, small: a bright heart, four rays
    as thin as a hair fading out, a soft breath of light. In light mode, a
    crisp ink star on a pale halo."""
    x, y = STAR
    across, up = 46, 18      # half lengths of the rays
    if dark:
        core, ray, halo, glow, halo_a, glow_a = "#ffffff", "#eef3ff", "#eef3ff", mix("#4f8dff", "#cfe0ff", .45), .55, .16
        heart = 2.1
    else:
        core, ray, halo, glow, halo_a, glow_a = "#1d3fa8", "#2f6bff", "#ffffff", "#7fb3ff", .85, .22
        heart = 2.4

    def fade(name, vertical):
        end = 'x2="0" y2="1"' if vertical else ""
        edge = (.40, .60) if vertical else (.42, .58)
        return (f'<linearGradient id="{name}" {end}><stop offset="0" stop-color="{ray}" stop-opacity="0"/>'
                f'<stop offset="{edge[0]}" stop-color="{ray}" stop-opacity=".3"/>'
                f'<stop offset=".5" stop-color="{ray}" stop-opacity=".95"/>'
                f'<stop offset="{edge[1]}" stop-color="{ray}" stop-opacity=".3"/>'
                f'<stop offset="1" stop-color="{ray}" stop-opacity="0"/></linearGradient>')

    defs = (f'<radialGradient id="glow"><stop offset="0" stop-color="{glow}" stop-opacity="{glow_a}"/>'
            f'<stop offset="1" stop-color="{glow}" stop-opacity="0"/></radialGradient>'
            f'<radialGradient id="halo"><stop offset="0" stop-color="{halo}" stop-opacity="{halo_a}"/>'
            f'<stop offset=".35" stop-color="{halo}" stop-opacity="{halo_a / 4:.3f}"/>'
            f'<stop offset="1" stop-color="{halo}" stop-opacity="0"/></radialGradient>'
            + fade("across", False) + fade("up", True))
    body = (f'<circle cx="{x}" cy="{y}" r="34" fill="url(#glow)"/>\n'
            f'<circle cx="{x}" cy="{y}" r="16" fill="url(#halo)"/>\n'
            f'<rect x="{x - across}" y="{y - .4}" width="{2 * across}" height=".8" fill="url(#across)"/>\n'
            f'<rect x="{x - .4}" y="{y - up}" width=".8" height="{2 * up}" fill="url(#up)"/>\n'
            f'<circle cx="{x}" cy="{y}" r="{heart}" fill="{core}"/>\n')
    return defs, body


def nebula(dark):
    """Soft clouds of light along the tab strip, a pale one around the fox."""
    clouds = (((330, 20), 260, 30, "#cfe0ff", "#ffffff", .10, .16),
              ((620, 16), 340, 34, "#7a5cff", "#b9b0ff", .10, .14),
              ((1050, 24), 420, 30, "#33b8ff", "#9fd6ff", .08, .14),
              ((1600, 18), 460, 34, "#6a7dff", "#b7c4ff", .07, .12),
              ((2150, 22), 420, 30, "#3fa0ff", "#a9cfff", .05, .10))
    defs, body = "", ""
    for i, ((left, y), rx, ry, night, day, night_a, day_a) in enumerate(clouds):
        color, alpha = (night, night_a) if dark else (day, day_a)
        defs += (f'<radialGradient id="cloud{i}"><stop offset="0" stop-color="{color}" stop-opacity="{alpha}"/>'
                 f'<stop offset=".55" stop-color="{color}" stop-opacity="{alpha * .45:.3f}"/>'
                 f'<stop offset="1" stop-color="{color}" stop-opacity="0"/></radialGradient>')
        body += f'<ellipse cx="{WIDTH - left}" cy="{y}" rx="{rx}" ry="{ry}" fill="url(#cloud{i})"/>\n'
    return defs, body


def backlight(dark):
    """A breath of light behind the fox's head."""
    left, _, right = fox_box()
    color, alpha = ("#bcd4ff", .20) if dark else ("#ffffff", .75)
    return (f'<radialGradient id="back"><stop offset="0" stop-color="{color}" stop-opacity="{alpha}"/>'
            f'<stop offset=".45" stop-color="{color}" stop-opacity="{alpha * .4:.3f}"/>'
            f'<stop offset="1" stop-color="{color}" stop-opacity="0"/></radialGradient>',
            f'<ellipse cx="{left + (right - left) * .45:.1f}" cy="27" rx="153" ry="61" fill="url(#back)"/>\n')


def stars(dark, keep):
    """Stars at three depths along the tab strip, thicker toward the fox:
    dust, small tinted stars, a few bright ones with a glint. None near the
    window buttons or within keep's ellipses (x, y, radius). Fixed seed."""
    rng = random.Random(12)

    def free(x, y, pad=0):
        return all(math.hypot(x - kx, (y - ky) * 1.6) > kr + pad for kx, ky, kr in keep)

    def across(u):
        return WIDTH - 205 - u * (WIDTH - 225)

    def near(x):
        return 1 - min((WIDTH - x) / (WIDTH * .9), 1)
    out = ""
    for _ in range(900):
        x, y = across(rng.random() ** 1.25), rng.uniform(2, 41)
        if not free(x, y) or rng.random() > .35 + .65 * near(x):
            continue
        alpha = (.10 + .35 * rng.random() ** 2) * (1 if dark else .7)
        out += (f'<circle cx="{x:.1f}" cy="{y:.1f}" r="{.3 + .25 * rng.random():.2f}" '
                f'fill="{"#dfe8ff" if dark else "#1d3fa8"}" fill-opacity="{alpha:.2f}"/>')
    out += "\n"
    for _ in range(140):
        x, y = across(rng.random() ** 1.4), rng.uniform(3, 39)
        if not free(x, y, 4) or rng.random() > .3 + .7 * near(x):
            continue
        bv = rng.choice((-.1, .1, .3, .5, .9, 1.3))
        color = tint(bv) if dark else ("#2f6bff" if bv < .4 else "#1d3fa8")
        alpha = (.35 + .45 * rng.random()) * (1 if dark else .75)
        out += (f'<circle cx="{x:.1f}" cy="{y:.1f}" r="{.55 + .35 * rng.random():.2f}" '
                f'fill="{color}" fill-opacity="{alpha:.2f}"/>')
    out += "\n"
    bright = []
    for _ in range(400):
        if len(bright) == 9:
            break
        x, y = across(rng.random() ** 1.1), rng.uniform(7, 34)
        if free(x, y, 18) and all(math.hypot(x - a, y - b) >= 160 for a, b in bright):
            bright.append((x, y))
    for x, y in bright:
        bv = rng.choice((-.2, 0, .2, .6, 1.1))
        color = tint(bv) if dark else "#1d3fa8"
        size = 3 + 2.5 * rng.random()
        out += (f'<circle cx="{x:.1f}" cy="{y:.1f}" r="{size * 1.4:.1f}" fill="url(#shine)"/>'
                f'<circle cx="{x:.1f}" cy="{y:.1f}" r=".9" fill="{color}"/>'
                + glint(round(x, 1), round(y, 1), round(size, 2), color, .8 if dark else .6) + "\n")
    shine = "#cfe0ff" if dark else "#9fbfff"
    return (f'<radialGradient id="shine"><stop offset="0" stop-color="{shine}" stop-opacity="{.35 if dark else .4}"/>'
            f'<stop offset="1" stop-color="{shine}" stop-opacity="0"/></radialGradient>', out)


def drawing(dark):
    """Clouds, the light behind the fox, the stars, the star and the fox."""
    left, _, right = fox_box()
    keep = [((left + right) / 2, 30, 96.8), (*STAR, 26)]
    cloud_defs, clouds = nebula(dark)
    back_defs, back = backlight(dark)
    sky_defs, sky_stars = stars(dark, keep)
    star_defs, light = star(dark)
    fox_defs, head = fox(dark)
    return svg(clouds + back + sky_stars + light + head,
               defs=cloud_defs + back_defs + sky_defs + star_defs + fox_defs)


def sky(dark):
    """Faint small stars across the whole header, tiled sideways."""
    return svg(dust(45 if dark else 46, 60, 1600, dark, faint=True), width=1600)


def files():
    """The theme's files, by path inside the add-on."""
    # The version is in the names: under a name it already drew, an open
    # Firefox keeps the earlier drawing until its next start
    drawings = {name: f"{name}-{VERSION}.svg" for name in ("fox-dark", "fox-light", "sky-dark", "sky-light")}

    def look(colors, mode):
        return {
            "colors": colors,
            "images": {"additional_backgrounds": [drawings[f"fox-{mode}"], drawings[f"sky-{mode}"]]},
            "properties": {
                "additional_backgrounds_alignment": ["right top", "left top"],
                "additional_backgrounds_tiling": ["no-repeat", "repeat-x"],
                # Not behind the sidebar and vertical tabs, which take the
                # frame color
                "backgrounds_area": "top_toolbars",
            },
        }

    manifest = {
        "manifest_version": 2,
        "name": "Sterenn",
        "version": VERSION,
        "description": "The colors of Sterenn OS, in light and dark mode.",
        "browser_specific_settings": {
            "gecko": {"id": ID, "strict_min_version": "157.0", "update_url": UPDATES},
        },
        "theme": look(LIGHT, "light"),
        "dark_theme": look(DARK, "dark"),
    }
    return {
        # Without a final newline: the signed file has none
        "manifest.json": json.dumps(manifest, indent=2).encode(),
        drawings["fox-dark"]: drawing(True),
        drawings["fox-light"]: drawing(False),
        drawings["sky-dark"]: sky(True),
        drawings["sky-light"]: sky(False),
    }


def pack(output):
    with zipfile.ZipFile(output, "w", zipfile.ZIP_DEFLATED) as archive:
        for name, data in sorted(files().items()):
            info = zipfile.ZipInfo(name, date_time=(2026, 1, 1, 0, 0, 0))
            info.external_attr = 0o644 << 16
            archive.writestr(info, data, zipfile.ZIP_DEFLATED)


def check(xpi):
    """Fail unless xpi is signed and holds exactly the theme's files."""
    wanted = files()
    with zipfile.ZipFile(xpi) as archive:
        names = set(archive.namelist())
        signature = {n for n in names if n.startswith("META-INF/")}
        problems = []
        if not {"META-INF/cose.sig", "META-INF/mozilla.rsa"} & signature:
            problems.append("not signed by Mozilla (no META-INF/cose.sig or mozilla.rsa)")
        content = names - signature
        if content != set(wanted):
            problems.append(f"holds {sorted(content)}, the theme is {sorted(wanted)}")
        for name in sorted(content & set(wanted)):
            if archive.read(name) != wanted[name]:
                problems.append(f"{name} differs from build.py's")
    if problems:
        sys.exit(f"{xpi}: " + "; ".join(problems)
                 + ". After a change, raise VERSION and have it signed: see .github/workflows/sign-addon.yml")
    print(f"{xpi}: signed, version {VERSION}, same files as build.py")


def main():
    if len(sys.argv) == 3 and sys.argv[1] == "--check":
        check(sys.argv[2])
    elif len(sys.argv) == 3 and sys.argv[1] == "pack":
        pack(sys.argv[2])
    elif len(sys.argv) == 2 and not sys.argv[1].startswith("-"):
        out = pathlib.Path(sys.argv[1])
        out.mkdir(parents=True, exist_ok=True)
        for name, data in files().items():
            (out / name).write_bytes(data)
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main()
