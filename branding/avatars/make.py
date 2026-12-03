"""Profile pictures (avatars) of Sterenn OS: retro mission patches, each a
single motif on a field of its own colour, with the sewn edge of an
embroidered patch.

Writes svg/<name>.svg, or with `--motifs DIR` the motifs alone, which
layout.py measures into offsets.json: the shift that centres each motif and
the sparkles that keep clear of it. export.js renders the 512x512 PNGs of
system_files/usr/share/pixmaps/faces.
"""
import itertools
import json
import math
import pathlib
import sys

HERE = pathlib.Path(__file__).parent
CREAM, SAND, NAVY, INK = "#f5e8cc", "#e3d2ae", "#22304f", "#151b2e"
MUSTARD, ORANGE, RED, LTEAL, SKY, ICE, GREEN = "#e7ae45", "#ec7b3d", "#d2513f", "#7fc4c0", "#4f86b8", "#9fd0e8", "#a6d46c"
# One field colour per avatar, at three depths: lively (3.2:1 with the cream
# drawing), deep (6.5:1) and night (10:1), spread so that any two stay far
# apart. check() holds both rules. planet.png is also the default picture,
# hence its blue, close to the accent colour
FIELDS = {
    "eclipse": "#8c352f", "astronaut": "#cd6057", "radio-dish": "#7f4100", "rover": "#c06c0e",
    "satellite": "#a57a00", "telescope": "#5e8f2b", "lander": "#185e1d", "earth": "#009465",
    "black-hole": "#005d4e", "rocket": "#009097", "ufo": "#003b49", "moon": "#005972",
    "capsule": "#008abe", "constellation": "#003667", "planet": "#5080d5", "star": "#474994",
    "galaxy": "#3a2c67", "comet": "#8b72d0", "station": "#693f87", "orbit": "#a968bc",
    "alien": "#c0609a", "shooting-star": "#86345a",
}
# Where sparkles may go, as x, y and size; layout.py keeps those clear of the motif
SPARKLES = [(64, 66, 9), (192, 64, 8), (64, 192, 7), (194, 192, 8), (128, 34, 6), (128, 222, 6), (34, 128, 6), (222, 128, 6)]


def _rgb(colour):
    def linear(c):
        c /= 255
        return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4
    return [linear(int(colour[i:i + 2], 16)) for i in (1, 3, 5)]


def contrast(a, b):
    y = [0.2126 * r + 0.7152 * g + 0.0722 * b for r, g, b in (_rgb(a), _rgb(b))]
    return (max(y) + 0.05) / (min(y) + 0.05)


def oklab(colour):
    """https://bottosson.github.io/posts/oklab/"""
    r, g, b = _rgb(colour)
    l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b) ** (1 / 3)
    m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b) ** (1 / 3)
    s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b) ** (1 / 3)
    return (0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s,
            1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s,
            0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s)


def check():
    for name, colour in FIELDS.items():
        assert contrast(colour, CREAM) >= 3, f"{name}: the drawing needs 3:1 on {colour}"
    for a, b in itertools.combinations(FIELDS, 2):
        assert math.dist(oklab(FIELDS[a]), oklab(FIELDS[b])) >= 0.055, f"{a} and {b} look alike"


def spark(x, y, r, fill):
    k = r * 0.22
    return (f'<path d="M{x} {y - r}Q{x + k} {y - k} {x + r} {y}Q{x + k} {y + k} {x} {y + r}'
            f'Q{x - k} {y + k} {x - r} {y}Q{x - k} {y - k} {x} {y - r}z" fill="{fill}"/>')


def polar(r, degrees, cx=128, cy=128):
    return cx + r * math.cos(math.radians(degrees)), cy + r * math.sin(math.radians(degrees))


def scaled(k, body):
    return f'<g transform="translate(128 128) scale({k}) translate(-128 -128)">{body}</g>'


def rocket():
    return ('<g transform="translate(128 128) scale(1.1) rotate(35) translate(-128 -128)">'
            f'<path d="M128 50c22 18 30 46 30 78v30h-60v-30c0-32 8-60 30-78z" fill="{CREAM}"/>'
            f'<path d="M128 50c10 8 17 18 22 30h-44c5-12 12-22 22-30z" fill="{RED}"/>'
            f'<path d="M98 132l-22 30v14l22-10zM158 132l22 30v14l-22-10z" fill="{RED}"/>'
            f'<rect x="122" y="140" width="12" height="30" rx="5" fill="{RED}"/>'
            f'<circle cx="128" cy="104" r="12" fill="{NAVY}" stroke="{MUSTARD}" stroke-width="5"/>'
            f'<path d="M104 160h48c-4 20-12 34-24 46c-12-12-20-26-24-46z" fill="{MUSTARD}"/>'
            f'<path d="M116 160h24c-2 12-6 20-12 28c-6-8-10-16-12-28z" fill="{ORANGE}"/></g>')


def ufo():
    lights = "".join(f'<circle cx="{x}" cy="{y}" r="5" fill="{MUSTARD}"/>'
                     for x, y in ((80, 130), (104, 138), (128, 141), (152, 138), (176, 130)))
    return (f'<path d="M110 146h36l28 62H82z" fill="{CREAM}" opacity=".22"/>'
            f'<path d="M96 112c0-22 14-36 32-36s32 14 32 36z" fill="{LTEAL}"/>'
            '<path d="M106 96q10-12 24-12" stroke="#fff" stroke-width="4" fill="none" stroke-linecap="round" opacity=".8"/>'
            f'<ellipse cx="128" cy="124" rx="74" ry="22" fill="{CREAM}"/><ellipse cx="128" cy="118" rx="44" ry="10" fill="{SAND}"/>'
            f'<path d="M58 128q70 26 140 0" stroke="{ORANGE}" stroke-width="5" fill="none"/>' + lights)


def planet():
    # The back of the ring, the planet, then the front of the ring
    return (f'<ellipse cx="128" cy="128" rx="92" ry="24" fill="none" stroke="{ORANGE}" stroke-width="12" transform="rotate(-18 128 128)"/>'
            f'<circle cx="128" cy="128" r="48" fill="{MUSTARD}"/>'
            f'<path d="M84 116q44-12 88 0M82 136q46-10 92 2" stroke="{CREAM}" stroke-width="7" fill="none" opacity=".55"/>'
            f'<path d="M36 156A92 24 -18 0 0 211 101" stroke="{ORANGE}" stroke-width="12" fill="none"/>')


def satellite():
    antennas = "".join('<path d="M128 128L%.0f %.0f" stroke="%s" stroke-width="4" stroke-linecap="round"/>' % (*polar(100, a), NAVY)
                       for a in (150, 165, 195, 210))
    return (antennas + f'<circle cx="138" cy="118" r="38" fill="{CREAM}"/>'
            '<path d="M106 110a32 32 0 0 1 32-30" stroke="#fff" stroke-width="6" fill="none" stroke-linecap="round"/>'
            f'<path d="M102 124q36 14 72 0" stroke="{NAVY}" stroke-width="3" fill="none" opacity=".4"/>')


def astronaut():
    return scaled(1.08, f'<rect x="78" y="164" width="100" height="26" rx="10" fill="{CREAM}"/>'
                  f'<rect x="86" y="172" width="84" height="6" rx="3" fill="{NAVY}" opacity=".3"/>'
                  f'<circle cx="128" cy="114" r="56" fill="{CREAM}"/>'
                  f'<path d="M84 116c0-28 20-46 44-46s44 18 44 46c0 16-20 26-44 26s-44-10-44-26z" fill="{NAVY}"/>'
                  f'<path d="M98 104q10-20 32-22" stroke="{ICE}" stroke-width="7" fill="none" stroke-linecap="round" opacity=".85"/>'
                  f'<circle cx="152" cy="98" r="4" fill="{ICE}" opacity=".8"/>'
                  f'<rect x="120" y="50" width="16" height="10" rx="3" fill="{MUSTARD}"/>')


def moon():
    return (f'<path d="M150 56a72 72 0 1 0 30 128a58 58 0 1 1 -30 -128z" fill="{CREAM}"/>'
            f'<circle cx="96" cy="150" r="10" fill="{SAND}"/><circle cx="112" cy="186" r="6" fill="{SAND}"/>'
            f'<circle cx="84" cy="112" r="6" fill="{SAND}"/>')


def comet():
    tail = "".join(f'<path d="M{170 - k * 6} {80 + k * 12}L{60 - k * 4} {170 + k * 14}" stroke="{c}" stroke-width="10" stroke-linecap="round"/>'
                   for k, c in enumerate((MUSTARD, ORANGE, RED)))
    return tail + f'<circle cx="172" cy="86" r="24" fill="{CREAM}"/><circle cx="172" cy="86" r="12" fill="#fff"/>'


def orbit():
    rings = "".join(f'<ellipse cx="128" cy="128" rx="84" ry="28" fill="none" stroke="{CREAM}" stroke-width="7" transform="rotate({a} 128 128)"/>'
                    for a in (0, 60, 120))
    return (rings + f'<circle cx="128" cy="128" r="18" fill="{NAVY}"/>'
            + "".join(f'<circle cx="{x}" cy="{y}" r="8" fill="{MUSTARD}"/>' for x, y in ((212, 128), (86, 55), (86, 201))))


# Land: Natural Earth 1:110m (public domain), orthographic view (earth-ortho.py)
LAND = (HERE / "earth-land.txt").read_text().strip()


def earth():
    orbit = '<path d="M44 140A88 26 -16 0 {} 212 116" stroke="%s" stroke-width="6" fill="none"/>' % MUSTARD
    return (orbit.format(1) + f'<clipPath id="e"><circle cx="128" cy="128" r="60"/></clipPath><circle cx="128" cy="128" r="60" fill="{SKY}"/>'
            f'<path d="{LAND}" fill="{CREAM}" stroke="{CREAM}" stroke-width="4" stroke-linejoin="round" clip-path="url(#e)"/>'
            '<path d="M86 104a50 50 0 0 1 34-26" stroke="#fff" stroke-width="5" fill="none" stroke-linecap="round" opacity=".7"/>'
            + orbit.format(0) + f'<circle cx="206" cy="128" r="8" fill="{ORANGE}"/>')


def rover():
    def wheel(x):
        return (f'<circle cx="{x}" cy="168" r="21" fill="{NAVY}"/>'
                f'<circle cx="{x}" cy="168" r="16" fill="none" stroke="{CREAM}" stroke-width="4" stroke-dasharray="5 3.4"/>'
                f'<circle cx="{x}" cy="168" r="6" fill="{MUSTARD}"/>')
    return (f'<path d="M60 154a26 26 0 0 1 50 0M146 154a26 26 0 0 1 50 0" stroke="{CREAM}" stroke-width="6" fill="none"/>'
            f'<rect x="54" y="146" width="148" height="10" rx="5" fill="{CREAM}"/>'
            f'<path d="M96 146v-32h16v32zM120 146v-32h16v32z" fill="{MUSTARD}"/>'
            f'<rect x="146" y="118" width="26" height="28" rx="4" fill="{CREAM}"/>'
            f'<path d="M159 118V88" stroke="{CREAM}" stroke-width="4"/><path d="M135 82a24 14 0 0 0 48 0z" fill="{CREAM}"/>'
            + wheel(85) + wheel(171))


def lander():
    feet = "".join(f'<ellipse cx="{x}" cy="198" rx="10" ry="4" fill="{CREAM}"/>' for x in (62, 98, 158, 194))
    return (f'<path d="M90 146L62 196M166 146l28 50M106 154l-8 42M150 154l8 42" stroke="{CREAM}" stroke-width="5" stroke-linecap="round"/>'
            + feet + f'<path d="M80 126h96l-8 32h-80z" fill="{MUSTARD}"/>'
            f'<path d="M96 130v24M112 130v26M128 130v26M144 130v26M160 130v24" stroke="{ORANGE}" stroke-width="2.5"/>'
            f'<path d="M94 126l8-40h34l10 12h10l6 28z" fill="{CREAM}"/><path d="M108 98h16l-4 14h-16z" fill="{NAVY}"/>'
            f'<path d="M150 98l10-22" stroke="{CREAM}" stroke-width="3"/><path d="M150 76a12 7 -25 0 0 22 -10z" fill="{CREAM}"/>')


def star():
    """The starburst of the atomic age"""
    rays = ""
    for k in range(8):
        x, y = polar(76 if k % 2 == 0 else 52, 45 * k + 22.5)
        rays += (f'<path d="M128 128L{x:.1f} {y:.1f}" stroke="{CREAM}" stroke-width="4" stroke-linecap="round"/>'
                 f'<circle cx="{x:.1f}" cy="{y:.1f}" r="{7 if k % 2 == 0 else 5}" fill="{MUSTARD if k % 2 == 0 else CREAM}"/>')
    return rays + spark(128, 128, 50, MUSTARD) + f'<circle cx="128" cy="128" r="9" fill="{CREAM}"/>'


def eclipse():
    corona = ""
    for i, a in enumerate(range(0, 360, 20)):
        (x0, y0), (x1, y1), (x2, y2) = polar(54, a - 5), polar(84 if i % 2 == 0 else 70, a), polar(54, a + 5)
        corona += f'<path d="M{x0:.1f} {y0:.1f}L{x1:.1f} {y1:.1f}L{x2:.1f} {y2:.1f}z" fill="{MUSTARD}"/>'
    return (corona + f'<circle cx="128" cy="128" r="58" fill="{CREAM}"/><circle cx="128" cy="128" r="52" fill="{INK}"/>'
            + spark(170, 88, 16, "#fff"))


def station():
    def wing(x, y):
        return (f'<rect x="{x}" y="{y}" width="32" height="46" rx="3" fill="{MUSTARD}"/>'
                f'<path d="M{x + 16} {y}v46M{x} {y + 15}h32M{x} {y + 31}h32" stroke="{ORANGE}" stroke-width="2.5"/>')
    return ('<g transform="rotate(-12 128 128)">'
            f'<rect x="40" y="123" width="176" height="10" rx="4" fill="{CREAM}"/>'
            + wing(44, 70) + wing(44, 140) + wing(180, 70) + wing(180, 140)
            + f'<path d="M60 116v7M60 133v7M196 116v7M196 133v7" stroke="{CREAM}" stroke-width="4"/>'
            f'<rect x="112" y="84" width="32" height="88" rx="12" fill="{CREAM}"/>'
            f'<rect x="86" y="116" width="84" height="24" rx="10" fill="{CREAM}"/>'
            f'<path d="M112 104h32M112 152h32" stroke="{SAND}" stroke-width="4"/><circle cx="128" cy="128" r="7" fill="{NAVY}"/>'
            f'<path d="M128 84V68" stroke="{CREAM}" stroke-width="3.5"/><path d="M114 66a14 8 0 0 0 28 0z" fill="{CREAM}"/>'
            f'<path d="M128 172v4" stroke="{CREAM}" stroke-width="4"/><circle cx="128" cy="180" r="5" fill="{RED}"/></g>')


def radio_dish():
    return ('<g transform="rotate(-30 120 120)">'
            f'<path d="M58 104a62 62 0 0 0 124 0z" fill="{CREAM}"/><path d="M58 104a62 20 0 0 0 124 0z" fill="{SAND}"/>'
            f'<path d="M120 104V64" stroke="{CREAM}" stroke-width="4"/><circle cx="120" cy="60" r="7" fill="{RED}"/></g>'
            f'<path d="M118 150l-24 54h48z" fill="{CREAM}"/><rect x="82" y="200" width="72" height="10" rx="5" fill="{CREAM}"/>'
            f'<path d="M166 68a26 26 0 0 1 22 22M172 48a46 46 0 0 1 38 38" stroke="{MUSTARD}" stroke-width="6" stroke-linecap="round" fill="none"/>')


def constellation():
    """The Big Dipper"""
    stars = [(48, 102), (84, 90), (114, 104), (140, 126), (150, 168), (206, 172), (214, 130)]
    line = "M" + " L".join(f"{x} {y}" for x, y in stars) + " L140 126"
    return (f'<path d="{line}" stroke="{CREAM}" stroke-width="3" fill="none" stroke-dasharray="6 5" opacity=".7"/>'
            + "".join(spark(x, y, r, MUSTARD if i in (0, 3, 6) else CREAM)
                      for i, ((x, y), r) in enumerate(zip(stars, (14, 12, 13, 16, 13, 14, 12)))))


def black_hole():
    # The far side of the disc bends over the hole
    disc = '<path d="M40 136A88 24 -12 0 {} 216 120" stroke="%s" stroke-width="14" fill="none"/>' % ORANGE
    return (disc.format(1) + f'<path d="M84 128a44 44 0 0 1 88 0" stroke="{MUSTARD}" stroke-width="9" fill="none"/>'
            f'<circle cx="128" cy="128" r="40" fill="{INK}"/><circle cx="128" cy="128" r="43" fill="none" stroke="{CREAM}" stroke-width="4"/>'
            + disc.format(0)
            + f'<path d="M58 138A70 16 -12 0 0 198 120" stroke="{MUSTARD}" stroke-width="4" fill="none"/>')


def telescope():
    return (f'<path d="M128 132l-36 72M128 132l36 72M128 132v76" stroke="{NAVY}" stroke-width="7" stroke-linecap="round"/>'
            '<g transform="rotate(-28 128 112)">'
            f'<rect x="64" y="98" width="116" height="28" rx="6" fill="{CREAM}"/><rect x="150" y="98" width="10" height="28" fill="{RED}"/>'
            f'<rect x="176" y="90" width="18" height="44" rx="5" fill="{MUSTARD}"/><rect x="44" y="104" width="22" height="16" rx="4" fill="{MUSTARD}"/></g>'
            f'<circle cx="128" cy="132" r="10" fill="{MUSTARD}"/>')


def galaxy():
    # Two tapered arms turning around a bright core
    arms = ""
    for turn in (0, math.pi):
        left, right = [], []
        for i in range(70):
            t = i / 69
            a, r = turn + t * 3.0, 14 + t * 70
            w = 18 * math.sin(math.pi * min(1, t * 1.15)) ** 0.8 + 2.5
            x, y, nx, ny = r * math.cos(a), r * math.sin(a), math.cos(a), math.sin(a)
            left.append((x + nx * w / 2, y + ny * w / 2))
            right.append((x - nx * w / 2, y - ny * w / 2))
        path = "M" + " L".join(f"{128 + x:.1f} {128 + 0.6 * y:.1f}" for x, y in left + right[::-1]) + "z"
        arms += f'<path d="{path}" fill="{CREAM}" transform="rotate(-25 128 128)"/>'
    return scaled(1.15, '<ellipse cx="128" cy="128" rx="48" ry="28" fill="#e88f8a" opacity=".55" transform="rotate(-25 128 128)"/>'
                  + arms + f'<circle cx="128" cy="128" r="18" fill="{MUSTARD}"/><circle cx="128" cy="128" r="9" fill="#fff"/>')


def shooting_star():
    def star(r, inner):
        return "M" + " L".join("%.1f %.1f" % polar(r if i % 2 == 0 else inner, -80 + 36 * i, 160, 100) for i in range(10)) + "z"
    return (f'<path d="M132 124L52 186M146 140L90 196M122 110L60 150" stroke="{CREAM}" stroke-width="8" stroke-linecap="round"/>'
            f'<path d="{star(44, 19)}" fill="{MUSTARD}" stroke="{MUSTARD}" stroke-width="8" stroke-linejoin="round"/>'
            f'<path d="{star(20, 9)}" fill="{CREAM}"/>')


def capsule():
    """A capsule coming down under its striped parachute"""
    canopy = "M48 104a80 60 0 0 1 160 0q-16-10-32 0q-16-10-32 0q-16-10-32 0q-16-10-32 0q-16-10-32 0z"
    stripes = "".join(f'<path d="M128 40L{48 + 32 * i} 110h32z" fill="{RED}"/>' for i in (0, 2, 4))
    return (f'<clipPath id="canopy"><path d="{canopy}"/></clipPath><path d="{canopy}" fill="{CREAM}"/>'
            f'<g clip-path="url(#canopy)">{stripes}</g>'
            f'<path d="M50 104l62 74M206 104l-62 74M128 100v78" stroke="{CREAM}" stroke-width="3"/>'
            f'<path d="M110 176h36l12 34h-60z" fill="{CREAM}"/><rect x="122" y="186" width="12" height="10" rx="3" fill="{NAVY}"/>'
            f'<rect x="104" y="206" width="48" height="6" rx="3" fill="{SAND}"/>')


def alien():
    return (f'<path d="M108 76L92 46M148 76L164 46" stroke="{GREEN}" stroke-width="6" stroke-linecap="round"/>'
            f'<circle cx="90" cy="42" r="9" fill="{MUSTARD}"/><circle cx="166" cy="42" r="9" fill="{MUSTARD}"/>'
            f'<path d="M128 64c40 0 64 28 64 60 0 38-34 82-64 82s-64-44-64-82c0-32 24-60 64-60z" fill="{GREEN}"/>'
            f'<path d="M84 124c18-6 36 6 38 28-18 6-36-6-38-28zM172 124c-18-6-36 6-38 28 18 6 36-6 38-28z" fill="{INK}"/>')


MOTIFS = {"rocket": rocket, "ufo": ufo, "planet": planet, "satellite": satellite, "astronaut": astronaut, "moon": moon,
          "comet": comet, "orbit": orbit, "earth": earth, "rover": rover, "lander": lander, "star": star, "eclipse": eclipse,
          "station": station, "radio-dish": radio_dish, "constellation": constellation, "black-hole": black_hole,
          "telescope": telescope, "galaxy": galaxy, "shooting-star": shooting_star, "capsule": capsule, "alien": alien}
# A halftone shade in the bottom right corner, the light coming from the top left
DEFS = (f'<pattern id="dots" width="9" height="9" patternUnits="userSpaceOnUse" patternTransform="rotate(30)"><circle cx="4.5" cy="4.5" r="1.7" fill="{INK}"/></pattern>'
        '<radialGradient id="fade" cx=".75" cy=".8" r=".6"><stop offset="0" stop-color="#fff"/><stop offset="1" stop-color="#000"/></radialGradient>'
        '<mask id="shade"><rect width="256" height="256" fill="url(#fade)"/></mask>'
        '<linearGradient id="lit" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#fff" stop-opacity=".28"/>'
        '<stop offset=".5" stop-color="#fff" stop-opacity="0"/><stop offset="1" stop-color="#000" stop-opacity=".35"/></linearGradient>')


def sewn_edge(inner=109, outer=127):
    """The raised edge of an embroidered patch: cream thread wrapped round
    it in slanted stitches, lit from the top left"""
    middle, width = (inner + outer) / 2, outer - inner
    stitches = ""
    for k in range(170):
        (x0, y0), (x1, y1) = polar(inner, 360 * k / 170), polar(outer, 360 * k / 170 + 8)
        stitches += f'<path d="M{x0:.1f} {y0:.1f}L{x1:.1f} {y1:.1f}" stroke="{CREAM}" stroke-width="2.7" stroke-linecap="round"/>'
    return (f'<circle cx="128" cy="128" r="{middle}" fill="none" stroke="#a8977a" stroke-width="{width}"/>' + stitches
            + f'<circle cx="128" cy="128" r="{middle}" fill="none" stroke="url(#lit)" stroke-width="{width}"/>'
            + f'<circle cx="128" cy="128" r="{inner - 1.5}" fill="none" stroke="#000" stroke-width="3" opacity=".22"/>')


def svg(body, defs=""):
    return f'<svg xmlns="http://www.w3.org/2000/svg" width="256" height="256" viewBox="0 0 256 256"><defs>{defs}</defs>{body}</svg>\n'


def patch(name, layout):
    dx, dy = layout["shift"]
    sparkles = "".join(spark(*SPARKLES[i], MUSTARD if n == 0 and contrast(FIELDS[name], CREAM) > 6 else CREAM)
                       for n, i in enumerate(layout["sparkles"]))
    return svg(f'<circle cx="128" cy="128" r="112" fill="{FIELDS[name]}"/>'
               f'<rect width="256" height="256" fill="url(#dots)" opacity=".16" mask="url(#shade)"/>{sparkles}'
               f'<g transform="translate({dx} {dy})">{MOTIFS[name]()}</g>' + sewn_edge(), DEFS)


def main():
    check()
    assert set(MOTIFS) == set(FIELDS)
    if sys.argv[1:2] == ["--motifs"]:
        out = pathlib.Path(sys.argv[2])
        out.mkdir(parents=True, exist_ok=True)
        for name, motif in MOTIFS.items():
            (out / f"{name}.svg").write_text(svg(motif()))
        return
    layout = json.loads((HERE / "offsets.json").read_text())
    out = HERE / "svg"
    out.mkdir(exist_ok=True)
    for name in MOTIFS:
        (out / f"{name}.svg").write_text(patch(name, layout[name]))


if __name__ == "__main__":
    main()
