"""The icons of Sterenn OS's own launchers, drawn in relief.

Each one is an object that fills a disc of the accent blue: white where the
light falls, the blues of the logo for the rest, one deep part, a touch of
the logo's cyan. The light comes from the top left. Control Center wears the
logo itself (build.py).

Used by build.py, which writes the files and measures each subject.
"""
import math
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "logo"))
import mark  # noqa: E402

# The logo's three blues, the tones between them and those of its shade
CYAN, BLUE, DEEP = mark.COLORS
WHITE, PALE, LIGHT, AZURE = "#fff", "#e2edff", "#a3c8ff", "#6fa9ff"
SHADED, NAVY = "#3a72ea", "#173a9c"

# From the lit side of a disc to its other side: by day, by night
DAY = (AZURE, BLUE, SHADED)
NIGHT = (BLUE, SHADED, DEEP)

DOWN, ACROSS, SLANTED = (0, 0, 0, 1), (0, 0, 1, 0), (0, 0, 1, 1)


def svg(body, defs=""):
    return ('<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64" viewBox="0 0 64 64">'
            f"<defs>{defs}</defs>{body}</svg>\n")


def stops(*colors):
    """Colors spread evenly, or placed: (offset, color, opacity)"""
    text = ""
    for i, color in enumerate(colors):
        if isinstance(color, str):
            color = (i / (len(colors) - 1), color, 1)
        offset, tone, opacity = color
        text += (f'<stop offset="{offset:g}" stop-color="{tone}"'
                 + (f' stop-opacity="{opacity:g}"' if opacity < 1 else "") + "/>")
    return text


def gradient(name, line, *colors):
    x1, y1, x2, y2 = line
    return (f'<linearGradient id="{name}" x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}">'
            + stops(*colors) + "</linearGradient>")


def relief(subject, defs="", disc=DAY):
    """The subject on its lit disc, which cuts what reaches past its edge"""
    for name, colors in ("white", (WHITE, PALE)), ("deep", (DEEP, NAVY)):
        if f"url(#{name})" in subject:
            defs = gradient(name, DOWN, *colors) + defs
    return svg(
        '<g clip-path="url(#disc)"><rect width="64" height="64" fill="url(#fill)"/>'
        f'<rect width="64" height="64" fill="url(#sheen)"/><g id="subject">{subject}</g></g>'
        '<circle cx="32" cy="32" r="26.5" fill="none" stroke="url(#rim)"/>',
        '<clipPath id="disc"><circle cx="32" cy="32" r="27"/></clipPath>'
        + gradient("fill", (.2, 0, .8, 1), (0, disc[0], 1), (.55, disc[1], 1), (1, disc[2], 1))
        + '<radialGradient id="sheen" cx=".28" cy=".1" r=".8">' + stops((0, WHITE, .22), (.65, WHITE, 0))
        + "</radialGradient>"
        + gradient("rim", (.15, .05, .85, .95),
                   (0, WHITE, .42), (.45, WHITE, 0), (.6, NAVY, 0), (1, NAVY, .32))
        + defs)


# A soft shadow, in layers from the widest to the narrowest: how far each one
# reaches past the shape on both sides together, and how dark the shadow is by
# then. (Not an SVG blur: it would be computed again at each drawing.)
SOFT = ((4.8, .05), (3.8, .12), (2.8, .22), (1.8, .36), (.9, .53), (0, .74))


def shadow(name, shape, opacity, dy=0, dx=0, stroke=0):
    """The shape's shadow, dx and dy further. The shape has no color of its
    own, stroke is the width of the line it is drawn with"""
    layers, reached = f'<g id="{name}">{shape}</g>', 0
    text = ""
    for width, share in SOFT:
        alpha = 1 - (1 - opacity * share) / (1 - reached)
        reached = opacity * share
        text += f'<g stroke-width="{width + stroke:g}" opacity="{alpha:.3f}">{layers}</g>'
        layers = f'<use href="#{name}"/>'
    return (f'<g fill="{NAVY}" stroke="{NAVY}" stroke-linejoin="round" transform="translate({dx} {dy})">'
            f"{text}</g>")


def halo(name, color=WHITE):
    """The gradient of a light with no edge (`glow`)"""
    return (f'<radialGradient id="{name}">'
            + stops((0, color, 1), (.35, color, .86), (.55, color, .5), (.78, color, .14), (1, color, 0))
            + "</radialGradient>")


def glow(name, x, y, r, opacity):
    return f'<circle cx="{x:g}" cy="{y:g}" r="{r + 4.4:g}" fill="url(#{name})" opacity="{opacity}"/>'


def path(d, fill, rest=""):
    return f'<path d="{d}" fill="{fill}"{rest}/>'


def line(d, color, width, rest=""):
    return (f'<path d="{d}" fill="none" stroke="{color}" stroke-width="{width}" stroke-linecap="round" '
            f'stroke-linejoin="round"{rest}/>')


def circle(x, y, r, fill, opacity=1):
    return (f'<circle cx="{x:g}" cy="{y:g}" r="{r:g}" fill="{fill}"'
            + (f' opacity="{opacity:g}"' if opacity < 1 else "") + "/>")


def rect(x, y, width, height, radius, fill="", opacity=1):
    return (f'<rect x="{x:g}" y="{y:g}" width="{width:g}" height="{height:g}" rx="{radius:g}"'
            + (f' fill="{fill}"' if fill else "") + (f' opacity="{opacity:g}"' if opacity < 1 else "") + "/>")


def sparkle(x, y, r, fill=WHITE, opacity=1):
    """A star with four points"""
    return path(f"M{x} {y - r:g}Q{x} {y} {x + r:g} {y}Q{x} {y} {x} {y + r:g}Q{x} {y} {x - r:g} {y}"
                f"Q{x} {y} {x} {y - r:g}z", fill, f' opacity="{opacity:g}"' if opacity < 1 else "")


def turned(angle, body):
    return f'<g transform="rotate({angle} 32 32)">{body}</g>'


def logo(x, y, r):
    """The logo on a white disc a little larger than it"""
    return circle(x, y, r, WHITE) + (f'<g transform="translate({x} {y}) scale({r * .86 / mark.R:.4f})">'
                                     f"{mark.svg()}</g>")


# --- First steps: a rocket and its trail of light -----------------------------

def welcome():
    hull = "M0 -17C6.4 -12 7.8 -5 7.8 2V9.4H-7.8V2C-7.8 -5 -6.4 -12 0 -17z"
    fins = "M-7.8 .5L-14 8V14.5L-7.8 10.4z", "M7.8 .5L14 8V14.5L7.8 10.4z"
    ship = (
        path(fins[0], LIGHT) + path(fins[1], "#84b5ff")
        + path("M-4.6 11.6h9.2C4.6 18 2 24 0 30C-2 24 -4.6 18 -4.6 11.6z", "url(#flame)")
        + path("M-2.2 11.6h4.4C2.2 14.8 1 17.8 0 20.4C-1 17.8 -2.2 14.8 -2.2 11.6z", WHITE)
        + path(hull, WHITE) + path("M0 -17C6.4 -12 7.8 -5 7.8 2V9.4H0z", PALE)
        + path("M0 -17C3.4 -14.4 5.4 -11.4 6.5 -8.2H-6.5C-5.4 -11.4 -3.4 -14.4 0 -17z", DEEP)
        + path("M0 -17C3.4 -14.4 5.4 -11.4 6.5 -8.2H0z", NAVY)
        + path("M-6 9.4h12l-1.3 2.4h-9.4z", DEEP)
        + circle(0, -2.2, 4.3, DEEP) + circle(0, -2.2, 3, "url(#glass)")
        + line("M-1.9 -3.4a2.3 2.3 0 0 1 2.4 -1.4", WHITE, .9, ' opacity=".85"')
    )
    cast = "".join(f'<path d="{d}"/>' for d in (hull, *fins))
    return relief(
        path("M27 33L5 62L2 59z", "url(#trail)") + path("M31 37L9 64L5.5 62z", "url(#trail)", ' opacity=".7"')
        + sparkle(15.5, 17, 3.6, opacity=.85) + sparkle(48.5, 49.5, 2.6, opacity=.6)
        + circle(24, 10.6, .9, WHITE, .6) + circle(53, 36, .8, WHITE, .5)
        + '<g transform="translate(34 30) rotate(45) scale(1.3)">' + shadow("cast", cast, .34, 1.2, 1.2) + ship + "</g>",
        gradient("flame", DOWN, CYAN, (1, CYAN, 0)) + gradient("glass", SLANTED, CYAN, BLUE)
        + gradient("trail", (1, 0, 0, 1), (0, WHITE, .34), (1, WHITE, 0)))


# --- Updates: two arrows around the logo's planet -----------------------------

def swoosh(start, sweep=132, r=16.2, tail=2.2, width=6.6, head=7.8, length=9.6):
    """An arc around the middle that widens clockwise from its tail (start, in
    degrees from the right), then its arrowhead"""
    def at(radius, angle):
        a = math.radians(angle)
        return 32 + radius * math.cos(a), 32 + radius * math.sin(a)
    outer, inner = [], []
    steps = 28
    for i in range(steps + 1):
        k = i / steps
        half = (tail + (width - tail) * (1 - (1 - k) ** 2)) / 2
        outer.append(at(r + half, start + sweep * k))
        inner.append(at(r - half, start + sweep * k))
    neck = start + sweep - 1.5
    points = [*outer, at(r + head, neck), at(r - .6, start + sweep + math.degrees(length / r)),
              at(r - head, neck), *reversed(inner)]
    return "M" + "L".join(f"{x:.2f} {y:.2f}" for x, y in points) + "z"


def update():
    lit, shaded = swoosh(182), swoosh(2)

    def arrow(d, fill, side):
        def drawn(color, move=""):
            return path(d, color, f' stroke="{color}" stroke-width="1.5" stroke-linejoin="round"{move}')
        return drawn(side, ' transform="translate(0 1.5)"') + drawn(fill)
    return relief(
        shadow("cast", f'<path d="{lit}"/><path d="{shaded}"/>', .36, 2.8, stroke=1.5)
        + arrow(shaded, "url(#cyan)", NAVY) + arrow(lit, "url(#white)", LIGHT)
        + glow("light", 32, 32, 6.4, .45) + logo(32, 32, 6.6),
        gradient("cyan", SLANTED, CYAN, "#76c2ff") + halo("light"))


# --- Parental controls: a shield that holds a parent and a child --------------

SHIELD = ("M32 8.2C37.6 12.6 44.6 14.7 51.2 15.1V30.4C51.2 42.6 43.2 51 32 55.8"
          "C20.8 51 12.8 42.6 12.8 30.4V15.1C19.4 14.7 26.4 12.6 32 8.2z")


def parental():
    inside = ' transform="translate(32 31.8) scale(.79) translate(-32 -31.8)"'
    child = ('<circle cx="36.9" cy="34.2" r="3.6"/>'
             '<path d="M30.4 54C30.4 46 33 40.2 36.9 40.2S43.4 46 43.4 54z"/>')
    return relief(
        shadow("cast", f'<path d="{SHIELD}"/>', .4, 2.4) + path(SHIELD, WHITE)
        + path("M32 8.2C37.6 12.6 44.6 14.7 51.2 15.1V30.4C51.2 42.6 43.2 51 32 55.8z", PALE)
        + path(SHIELD, "url(#field)", inside)
        + '<g clip-path="url(#inside)"><g fill="url(#parent)"><circle cx="26.6" cy="26.4" r="4.6"/>'
        '<path d="M17.4 54C17.4 40.8 21.1 33.4 26.6 33.4S35.8 40.8 35.8 54z"/></g>'
        + shadow("behind", child, .5, .6, -.8) + f'<g fill="{WHITE}">{child}</g></g>',
        gradient("field", (.2, 0, .8, 1), BLUE, NAVY) + gradient("parent", DOWN, CYAN, AZURE)
        + f'<clipPath id="inside"><path d="{SHIELD}"{inside}/></clipPath>')


# --- Keyboard shortcuts: a keyboard, the two keys of a shortcut lit -----------

def keyboard():
    # Each row: its height, then its keys (left, width, lit)
    rows = (
        (22.4, [(12.8 + i * 6.6, 5.4, i == 4) for i in range(6)]),
        (29, [(16.1 + i * 6.6, 5.4, False) for i in range(5)]),
        (35.6, [(12.8, 5.4, True), (19.4, 25.2, False), (45.8, 5.4, False)]),
    )
    keys = lights = ""
    for y, row in rows:
        for x, width, lit in row:
            keys += rect(x, y, width, 5.4, 1.4, CYAN if lit else PALE, 1 if lit else .9)
            if lit:
                lights += glow("light", x + width / 2, y + 2.7, 4.4, .75)
    side = rect(8, 20.6, 48, 28.4, 5.8, LIGHT)
    well = (10.8, 20.4, 42.4, 22.8, 3.4)
    return relief(
        turned(-7, shadow("cast", rect(8, 20.6, 48, 28.4, 5.8), .4, 2.6, .8) + side
               + rect(8, 17.6, 48, 28.4, 5.8, "url(#white)") + rect(*well, "url(#deep)")
               + f'<g clip-path="url(#well)">{lights}</g>{keys}'),
        halo("light", CYAN) + f'<clipPath id="well">{rect(*well)}</clipPath>')


# --- Family board: two voices, one in the light and one in the shade ----------

def board():
    other = ("M27 8.6h20.5a6.4 6.4 0 0 1 6.4 6.4v11.4a6.4 6.4 0 0 1-6.4 6.4h-.9v5.4a.9.9 0 0 1-1.5.7l-6.6-6.1"
             "h-11.5a6.4 6.4 0 0 1-6.4-6.4v-11.4a6.4 6.4 0 0 1 6.4-6.4z")
    note = ("M14.4 22.4h25.2a6.6 6.6 0 0 1 6.6 6.6v13.6a6.6 6.6 0 0 1-6.6 6.6h-13.6l-7.7 7.1a1 1 0 0 1-1.7-.7"
            "v-6.4h-2.2a6.6 6.6 0 0 1-6.6-6.6v-13.6a6.6 6.6 0 0 1 6.6-6.6z")
    return relief(
        shadow("other", f'<path d="{other}"/>', .3, 1.6, .4) + path(other, "url(#deep)")
        + circle(31.6, 17.2, 1.9, WHITE, .95) + circle(37.3, 17.2, 1.9, WHITE, .8) + circle(43, 17.2, 1.9, WHITE, .65)
        + shadow("note", f'<path d="{note}"/>', .42, 2.2, .8) + path(note, "url(#white)")
        + rect(14.4, 29, 25.2, 3.5, 1.75, BLUE) + rect(14.4, 35.1, 25.2, 3.5, 1.75, AZURE)
        + rect(14.4, 41.2, 14.4, 3.5, 1.75, AZURE))


# --- Your phone: the phone, a picture on its way to the computer --------------

def phone():
    return relief(
        turned(-9, shadow("cast", rect(20.5, 9.3, 23, 45.4, 5.4), .4, 2.4, 1.5)
               + rect(21.8, 10.4, 23, 45.4, 5.4, LIGHT) + rect(20.5, 9.3, 23, 45.4, 5.4, WHITE)
               + rect(22.7, 11.5, 18.6, 41, 3.4, "url(#screen)")
               + path("M22.7 14.9a3.4 3.4 0 0 1 3.4-3.4h7.2l-10.6 17z", WHITE, ' opacity=".1"')
               + rect(28.6, 13.2, 6.8, 2.1, 1.05, NAVY)
               + rect(25.2, 18.4, 13.6, 11, 2.2, "url(#picture)") + circle(34.6, 22, 1.7, WHITE)
               + path("M25.2 27.6l3.7-3.6l3.1 2.8l2.2-1.7l4.6 3.4v.3a2.2 2.2 0 0 1-2.2 2.2h-9.2a2.2 2.2 0 0 1-2.2-2.2z",
                      WHITE, ' opacity=".9"')
               + rect(25.2, 32.6, 9.4, 2.5, 1.25, WHITE, .75) + rect(25.2, 37, 13.6, 2.5, 1.25, WHITE, .4)
               + rect(25.2, 41.4, 6.8, 2.5, 1.25, WHITE, .4) + rect(28.2, 48.4, 7.6, 1.7, .85, WHITE, .7))
        + '<g transform="translate(-3.4 3.2)">' + line("M46.2 15.2a8.6 8.6 0 0 1 6.1 6.1", WHITE, 2.5)
        + line("M47.4 9.6a14.2 14.2 0 0 1 10.5 10.5", WHITE, 2.5, ' opacity=".55"') + "</g>",
        gradient("screen", SLANTED, BLUE, NAVY) + gradient("picture", DOWN, CYAN, AZURE))


# --- The guide: an open book, the logo's planet on its page -------------------

def docs():
    cover = "M8.6 23.2Q20.5 18 32 23.2Q43.5 18 55.4 23.2V50.4Q43.5 45.6 32 50.8Q20.5 45.6 8.6 50.4z"
    text = "".join(line(f"M15.4 {y}Q22 {y - 2:g} 28.2 {y + .6:g}", color, 2)
                   for y, color in ((25.2, BLUE), (30.4, AZURE), (35.6, AZURE), (40.8, LIGHT)))
    planet = (circle(42.6, 30.6, 6.8, "url(#planet)")
              + '<g fill="none" stroke="#fff" stroke-width="1.5"><path d="M36.1 28.8Q42.6 25.6 49.2 29"/>'
              '<path d="M36.5 33.4Q42.6 30.4 48.9 33.6"/></g>')
    return relief(
        '<g transform="translate(0 -1.6)">' + shadow("cast", f'<path d="{cover}"/>', .4, 2.6)
        + path(cover, "url(#deep)")
        + path("M10.8 21.6Q21.6 17 32 21.8Q42.4 17 53.2 21.6V48.4Q42.4 44.2 32 48.8Q21.6 44.2 10.8 48.4z", LIGHT)
        + path("M11.4 19.8Q22 15.4 32 20.2V47.4Q22 43 11.4 46.8z", "url(#left)")
        + path("M52.6 19.8Q42 15.4 32 20.2V47.4Q42 43 52.6 46.8z", "url(#right)")
        + text + planet + line("M37.2 40.6Q42.6 38.8 48 40.8", AZURE, 2)
        + path("M24.6 14.8h4.8v12.4l-2.4-2.3l-2.4 2.3z", CYAN) + "</g>",
        gradient("left", ACROSS, (0, WHITE, 1), (.78, WHITE, 1), (1, LIGHT, 1))
        + gradient("right", ACROSS, (0, LIGHT, 1), (.24, PALE, 1), (1, PALE, 1))
        + gradient("planet", DOWN, CYAN, BLUE, DEEP))


# --- Capsule of the day: a print of a ringed planet, another one behind it ----

def capsule():
    card = (9.8, 15.2, 44.4, 35.8, 4.6)
    sky = (13, 18.4, 38, 25, 2.4)
    return relief(
        '<g transform="rotate(10 32 32)">' + rect(13.5, 13.5, 39, 33, 4.2, WHITE, .4) + "</g>"
        + turned(-5, shadow("cast", rect(*card), .4, 2.4, .6) + rect(*card, "url(#white)")
                 + rect(*sky, "url(#space)")
                 + f'<g clip-path="url(#sky)">{glow("light", 32, 31, 9, .28)}</g>'
                 + line("M20.2 34.2A12.4 3.8 -16 0 1 43.8 27.4", WHITE, 1.7, ' opacity=".55"')
                 + circle(32, 30.8, 7.2, "url(#planet)")
                 + line("M25.4 28.2Q32 25.6 38.8 28.6", WHITE, 1.2, ' opacity=".4"')
                 + line("M20.2 34.2A12.4 3.8 -16 0 0 43.8 27.4", WHITE, 2)
                 + sparkle(44.6, 23, 3.3) + circle(17.8, 22.6, .9, WHITE, .8) + circle(46, 39, .8, WHITE, .7)
                 + circle(23.6, 40.2, .7, WHITE, .6) + rect(13.4, 45.8, 15, 2.4, 1.2, AZURE)),
        gradient("space", SLANTED, DEEP, NAVY) + gradient("planet", (.2, 0, .8, 1), CYAN, BLUE)
        + halo("light", CYAN) + f'<clipPath id="sky">{rect(*sky)}</clipPath>')


# --- Downloads: an arrow landing on a planet ----------------------------------

def downloads():
    arrow = ('<rect x="28.3" y="9.6" width="7.4" height="19.6" rx="2.4"/>'
             '<path d="M20.6 25.4h22.8a1.5 1.5 0 0 1 1.05 2.57l-11.4 11.2a1.5 1.5 0 0 1-2.1 0l-11.4-11.2'
             'a1.5 1.5 0 0 1 1.05-2.57z"/>')
    return relief(
        sparkle(15, 21.5, 2.8, opacity=.8) + circle(48.5, 16.5, 1, WHITE, .75) + circle(45.4, 29, .8, WHITE, .55)
        + circle(19.5, 33, .8, WHITE, .5)
        + circle(35, 71.5, 35.5, WHITE, .13) + circle(35, 71.5, 32, "url(#planet)")
        + '<circle cx="35" cy="71.5" r="31.5" fill="none" stroke="#fff" stroke-width="1.1" opacity=".8"/>'
        '<ellipse cx="32.4" cy="42.4" rx="12.9" ry="4.6" fill="url(#ground)" opacity=".4"/>'
        + shadow("cast", arrow, .32, 1.6, .8) + f'<g fill="url(#white)">{arrow}</g>'
        + path("M32 9.6h1.3a2.4 2.4 0 0 1 2.4 2.4v13.4h7.7a1.5 1.5 0 0 1 1.05 2.57l-11.4 11.2a1.5 1.5 0 0 1-1.05.43z",
               PALE),
        gradient("planet", DOWN, (0, PALE, 1), (.3, LIGHT, 1), (1, AZURE, 1)) + halo("ground", NAVY), NIGHT)


# --- Explorer's missions: the star won, the first of a constellation ----------

def missions():
    x, y = 28.6, 36.4
    points = []
    for i in range(10):
        r, a = (7.5 if i % 2 else 17), math.radians(i * 36 - 90)
        points.append(f"{x + r * math.cos(a):.2f} {y + r * math.sin(a):.2f}")
    star = "M" + "L".join(points) + "z"
    facets = "".join(path(f"M{x} {y}L{points[i]}L{points[i + 1]}z", "url(#facet)") for i in range(0, 10, 2))
    return relief(
        circle(13.6, 17, 1.1, WHITE, .7) + circle(50.4, 41.6, 1, WHITE, .6) + circle(22, 11.4, .8, WHITE, .5)
        + line("M39.6 27.4L44.2 21L51.4 22.6L49.2 14.6", WHITE, 1.3, ' opacity=".55"')
        + circle(44.2, 21, 2.2, WHITE) + circle(51.4, 22.6, 1.7, CYAN) + circle(49.2, 14.6, 1.9, WHITE)
        + glow("light", x, y, 13, .3) + shadow("cast", f'<path d="{star}"/>', .38, 2.2, .6, stroke=2.6)
        + path(star, WHITE, ' stroke="#fff" stroke-width="2.6" stroke-linejoin="round"') + facets,
        gradient("facet", SLANTED, PALE, LIGHT) + halo("light"))


# --- Tonight's sky: the Moon over the hills -----------------------------------

def sky():
    # A circle of radius 14.8 around 27.5, 28.6, less the one of radius 12.5
    # around 34.8, 23.2
    crescent = "M26.52 13.83A14.8 14.8 0 1 0 41.34 33.86A12.5 12.5 0 0 1 26.52 13.83z"
    return relief(
        sparkle(43.6, 16.4, 6.4) + sparkle(48.6, 32.4, 3.6, CYAN) + circle(14.5, 13.5, 1, WHITE, .7)
        + circle(39.4, 41.4, .9, WHITE, .6) + circle(52, 22.6, .7, WHITE, .5)
        + circle(27.5, 28.6, 14.8, WHITE, .1) + shadow("cast", f'<path d="{crescent}"/>', .3, 1.8, .6)
        + path(crescent, "url(#moon)")
        + path("M-2 48.6Q14 40 30 47.2T66 42.6V66H-2z", DEEP) + path("M-2 55.2Q20 47.6 40 54.2T66 51.6V66H-2z", NAVY),
        gradient("moon", (.1, .1, .7, 1), (0, WHITE, 1), (.6, WHITE, 1), (1, LIGHT, 1)), NIGHT)


# --- Bring your things: a folder with papers in it ----------------------------

def files():
    back = ("M10.6 17.6a4 4 0 0 1 4-4h10.2a4 4 0 0 1 2.9 1.2l2.9 3h18.8a4 4 0 0 1 4 4v24a4 4 0 0 1-4 4H14.6"
            "a4 4 0 0 1-4-4z")
    front = "M8.4 29.6a3.6 3.6 0 0 1 3.6-3.9h40a3.6 3.6 0 0 1 3.6 3.9l-1.7 17.6a4 4 0 0 1-4 3.6H14.1a4 4 0 0 1-4-3.6z"
    return relief(
        '<g transform="translate(2.6 1.6) scale(.92)">'
        + shadow("cast", f'<path d="{back}"/><path d="{front}"/>', .4, 2.6) + path(back, "url(#deep)")
        + turned(4, rect(17, 18.8, 33, 20, 2.4, CYAN)) + turned(-2, rect(14.6, 20.8, 34, 20, 2.4, WHITE))
        + turned(-2, line("M18.6 24.4h17", AZURE, 1.6))
        + shadow("edge", f'<path d="{front}"/>', .3, -.4) + path(front, "url(#front)")
        + line("M12.4 26.6h39.2", WHITE, 1.1) + "</g>",
        gradient("front", DOWN, WHITE, PALE, LIGHT))


# --- Install a program: a shopping bag with the logo --------------------------

def bag():
    body = "M16.4 23.4h31.2a2.6 2.6 0 0 1 2.6 2.4l1.9 24a4 4 0 0 1-4 4.3H15.9a4 4 0 0 1-4-4.3l1.9-24a2.6 2.6 0 0 1 2.6-2.4z"
    handle = "M23.4 29.4v-9a8.6 8.6 0 0 1 17.2 0v9"
    return relief(
        '<g transform="translate(2.6 .4) scale(.92)">' + line("M25.4 25v-6.6a8.6 8.6 0 0 1 17.2 0v6.6", DEEP, 3.2)
        + shadow("cast", f'<path d="{body}"/>', .4, 2.6) + path(body, "url(#white)")
        + path("M32 23.4h15.6a2.6 2.6 0 0 1 2.6 2.4l1.9 24a4 4 0 0 1-4 4.3H32z", PALE)
        + line(handle, LIGHT, 3.2) + logo(32, 40, 8.6) + "</g>")


# --- The live ISO's installer: an arrow going down into the computer ----------

def installer():
    arrow = ('<rect x="28.3" y="9.6" width="7.4" height="17" rx="2.4"/>'
             '<path d="M21.6 23.4h20.8a1.5 1.5 0 0 1 1.05 2.57l-10.4 10.2a1.5 1.5 0 0 1-2.1 0l-10.4-10.2'
             'a1.5 1.5 0 0 1 1.05-2.57z"/>')
    return relief(
        shadow("cast", rect(11.5, 32, 41, 16.6, 4.6), .4, 2.6) + rect(11.5, 32, 41, 14, 4.6, "url(#deep)")
        + shadow("over", arrow, .4, 1.4, .8) + f'<g fill="url(#white)">{arrow}</g>'
        + path("M32 9.6h1.3a2.4 2.4 0 0 1 2.4 2.4v11.4h6.7a1.5 1.5 0 0 1 1.05 2.57l-10.4 10.2a1.5 1.5 0 0 1-1.05.43z",
               PALE)
        + rect(11.5, 38.2, 41, 10.4, 4.6, "url(#white)")
        + rect(16.4, 42.1, 18, 2.6, 1.3, AZURE) + circle(46.6, 43.4, 1.8, CYAN))


LAUNCHERS = {
    "sterenn-welcome": welcome(),
    "sterenn-docs": docs(),
    "sterenn-update": update(),
    "sterenn-tour-store": bag(),
    "sterenn-tour-keyboard": keyboard(),
    "sterenn-tour-files": files(),
    "sterenn-phone": phone(),
    "sterenn-parental-controls": parental(),
    "sterenn-board": board(),
    "sterenn-sky": sky(),
    "sterenn-missions": missions(),
    "sterenn-capsule": capsule(),
    "sterenn-downloads": downloads(),
}
INSTALLER = installer()
