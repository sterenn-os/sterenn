#!/usr/bin/python3
# /// script
# requires-python = ">=3.12"
# dependencies = ["pillow==13.0.0"]
# ///
"""Illustrations of the Sterenn OS tours (build_files/first_steps).

- tour-welcome.svg (600 x 220), written to system_files/usr/share/sterenn:
  the welcome page, a night sky with the Milky Way and the glowing logo
- branding/logo/sterenn-readme-banner.svg (840 x 200): the same sky with
  the logo and the name "Sterenn OS" in white, the header of the README

No SVG filter: a window would blur again each time it opens (80 ms for
the welcome). The Milky Way is a small picture blurred here, the glow
behind the logo a gradient. Run from the repository root (needs Pillow):
python3 branding/tour/build.py
"""

import base64
import io
import math
import pathlib
import random
import sys

from PIL import Image, ImageDraw, ImageFilter

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1] / "logo"))
import mark as logo_mark  # noqa: E402

OUT = pathlib.Path("system_files/usr/share/sterenn")

# The dark accent, and the color of the stars
ACCENT = "#4f8dff"
STAR = "#e6f3ff"


def defs(width, height):
    return f'''<defs>
<clipPath id="card"><rect width="{width}" height="{height}" rx="16"/></clipPath>
<radialGradient id="sky" cx=".5" cy=".55" r=".75"><stop offset="0" stop-color="#1e3f92"/><stop offset=".45" stop-color="#0f2259"/><stop offset="1" stop-color="#030924"/></radialGradient>
<radialGradient id="glow">{glow_stops()}</radialGradient>
</defs>'''


# How soft the edges are: the standard deviation of their blur
SOFT = 14


def soft(distance):
    """How much of a shape blurred by SOFT is left this far inside its edge."""
    return 0.5 * (1 + math.erf(distance / (SOFT * math.sqrt(2))))


def glow_stops():
    """A disc of radius 58 with a soft edge (the glow behind the logo)."""
    reach = 58 + 3 * SOFT
    return "".join(f'<stop offset="{d / reach:.3f}" stop-color="{ACCENT}" '
                   f'stop-opacity="{.32 * soft(58 - d):.3f}"/>' for d in range(0, int(reach) + 1, 5))


def stars(width, height, count, clear, seed):
    """Small stars, none in the `clear` (half width, half height) middle box."""
    rng = random.Random(seed)
    out = []
    for _ in range(count):
        x, y = rng.uniform(6, width - 6), rng.uniform(6, height - 6)
        if abs(x - width / 2) < clear[0] and abs(y - height / 2) < clear[1]:
            continue
        r = rng.choice([0.6, 0.7, 0.8, 0.9, 1.1, 1.3])
        o = rng.choice([0.35, 0.5, 0.6, 0.8, 0.9])
        out.append(f'<circle cx="{x:.1f}" cy="{y:.1f}" r="{r}" opacity="{o}"/>')
    return f'<g fill="{STAR}">{"".join(out)}</g>'


def middle_line(start, c1, c2, middle, c4, end):
    """Points along the Milky Way's middle line: a curve, then its smooth
    continuation (an SVG path's C, then S)."""
    c3 = (2 * middle[0] - c2[0], 2 * middle[1] - c2[1])
    points = []
    for p0, p1, p2, p3 in ((start, c1, c2, middle), (middle, c3, c4, end)):
        for i in range(61):
            t = i / 60
            u = 1 - t
            points.append(tuple(u**3 * p0[k] + 3 * u * u * t * p1[k] + 3 * u * t * t * p2[k]
                                + t**3 * p3[k] for k in (0, 1)))
    return points


def milky_way(width, height, *curve, scale=0.5):
    """The Milky Way, a band 70 wide blurred by SOFT, as a picture at half
    size (a blur stays smooth when enlarged). It fades at both ends, along
    the diagonal of its middle line's box."""
    line = middle_line(*curve)
    margin = 3 * SOFT
    size = (round((width + 2 * margin) * scale), round((height + 2 * margin) * scale))
    shape = Image.new("L", size, 0)
    at = [((x + margin) * scale, (y + margin) * scale) for x, y in line]
    ImageDraw.Draw(shape).line(at, fill=255, width=round(70 * scale), joint="curve")
    shape = shape.filter(ImageFilter.GaussianBlur(SOFT * scale))
    m = round(margin * scale)
    shape = shape.crop((m, m, m + round(width * scale), m + round(height * scale)))
    left, right = min(x for x, _ in line), max(x for x, _ in line)
    top, bottom = min(y for _, y in line), max(y for _, y in line)
    ends, middle = (0x5F, 0x86, 0xD6), (0x7A, 0xA0, 0xE8)
    band = Image.new("RGBA", shape.size)
    pixels = band.load()
    for j in range(shape.height):
        for i in range(shape.width):
            x, y = (i + 0.5) / scale, (j + 0.5) / scale
            along = ((x - left) / (right - left) - (y - top) / (bottom - top) + 1) / 2
            near = 1 - abs(min(max(along, 0), 1) * 2 - 1)
            color = tuple(round(e + (c - e) * near) for e, c in zip(ends, middle))
            pixels[i, j] = color + (round(.35 * near * shape.getpixel((i, j))),)
    png = io.BytesIO()
    band.save(png, "PNG", optimize=True)
    data = base64.b64encode(png.getvalue()).decode()
    return f'<image width="{width}" height="{height}" href="data:image/png;base64,{data}"/>'


def sky(width, height, *milky):
    return (f'<rect width="{width}" height="{height}" fill="url(#sky)"/>'
            f'{milky_way(width, height, *milky)}')


def welcome():
    w, h = 600, 220
    return f'''<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}">
<!-- Generated by branding/tour/build.py -->
{defs(w, h)}
<g clip-path="url(#card)">
{sky(w, h, (-40, 250), (120, 150), (260, 160), (360, 90), (560, -10), (660, -30))}
{stars(w, h, 70, (95, 95), 7)}
<g transform="translate(300 110) scale(1.5)">
{mark()}
</g>
</g>
</svg>
'''


def mark():
    """The logo mark (branding/logo/mark.py) as drawn on the tour, in a soft
    blue glow, centered on (0, 0)."""
    return (f'<circle r="{58 + 3 * SOFT}" fill="url(#glow)"/>'
            f'{logo_mark.svg()}')


def readme_banner():
    w, h = 840, 200
    # The name: the lettering of the horizontal logo, in white
    logo = pathlib.Path("branding/logo/sterenn-os-logo-horizontal-dark.svg").read_text()
    name = logo[logo.index('<g transform="translate(118'):logo.rindex("</g>") + 4]
    name = name.replace('fill="#e6f3ff"', 'fill="#ffffff"')
    width = float(logo.split('viewBox="0 0 ')[1].split()[0])  # x 100 high
    k = 1.3
    x0, y0 = (w - width * k) / 2, (h - 100 * k) / 2
    return f'''<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}">
<!-- Generated by branding/tour/build.py -->
<title>Sterenn OS</title>
{defs(w, h)}
<g clip-path="url(#card)">
{sky(w, h, (-40, 230), (160, 150), (330, 150), (470, 85), (760, -10), (880, -30))}
{stars(w, h, 90, (390, 72), 5)}
<g transform="translate({x0:.1f} {y0:.1f}) scale({k})">
<g transform="translate(50 50)">
{logo_mark.svg()}
</g>
{name}
</g>
</g>
</svg>
'''


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    (OUT / "tour-welcome.svg").write_text(welcome())
    pathlib.Path("branding/logo/sterenn-readme-banner.svg").write_text(readme_banner())


if __name__ == "__main__":
    main()
