"""The home page's sky chart: the release's star and its constellation
(branding/wallpaper/stars.py), the star on thin circles and rays like on a
star atlas, as an SVG inside the page. style.css colors it (svg.sky) and
gives the star names the site's font.
"""
import math
import runpy
from pathlib import Path

STARS = runpy.run_path(str(Path(__file__).resolve().parent.parent / "branding/wallpaper/stars.py"))["STARS"]

WIDTH, HEIGHT = 640, 560
# The release's star, and how far the constellation reaches from it
STAR_X, STAR_Y, SPAN = 150, 170, 400
# Where the constellation lies from its star: right, a little down
TOWARD = math.radians(-22)
# Every star stays this far inside the chart
MARGIN = 40
# A figure's line stops this far from each star
GAP = 9
# A name's letters (style.css: 15px capitals, spaced .14em): width, height
LETTER, CAPS = 12.5, 11
# The release star's name stands out (style.css: 19px, the titles' font)
LEAD_LETTER, LEAD_CAPS = 16, 14
# Where a name goes from its star, the first one with room: above right,
# below right, above left, below left, then level with it
PLACES = [(12, -10, "start"), (12, 20, "start"), (-12, -10, "end"), (-12, 20, "end"),
          (14, 5, "start"), (-14, 5, "end")]


def defs(x, y):
    """The circles and rays fade away from the star at (x, y) and before the
    chart's edges"""
    return (
        '<defs>'
        f'<radialGradient id="sky-r" cx="{x:g}" cy="{y:g}" r="520" gradientUnits="userSpaceOnUse">'
        '<stop offset=".35" stop-color="#fff"/><stop offset="1" stop-color="#fff" stop-opacity="0"/></radialGradient>'
        '<linearGradient id="sky-v" x2="0" y2="1"><stop offset="0" stop-color="#fff" stop-opacity="0"/>'
        '<stop offset=".2" stop-color="#fff"/><stop offset=".8" stop-color="#fff"/>'
        '<stop offset="1" stop-color="#fff" stop-opacity="0"/></linearGradient>'
        '<linearGradient id="sky-h"><stop offset="0" stop-color="#fff" stop-opacity="0"/>'
        '<stop offset=".15" stop-color="#fff"/><stop offset=".85" stop-color="#fff"/>'
        '<stop offset="1" stop-color="#fff" stop-opacity="0"/></linearGradient>'
        + "".join(f'<mask id="sky-m{k}"><rect width="{WIDTH}" height="{HEIGHT}" fill="url(#sky-{k})"/></mask>'
                  for k in "rvh")
        + '</defs>'
    )


def project(stars):
    """Each star's place on the sky around the first one (azimuthal
    equidistant projection), east to the left as seen from the ground"""
    ra0, dec0 = math.radians(stars[0][1]), math.radians(stars[0][2])
    out = []
    for _, ra, dec, _, _ in stars:
        ra, dec = math.radians(ra), math.radians(dec)
        x = math.cos(dec) * math.sin(ra - ra0)
        y = math.cos(dec0) * math.sin(dec) - math.sin(dec0) * math.cos(dec) * math.cos(ra - ra0)
        cos_c = math.sin(dec0) * math.sin(dec) + math.cos(dec0) * math.cos(dec) * math.cos(ra - ra0)
        c = math.acos(max(-1.0, min(1.0, cos_c)))
        k = c / math.sin(c) if c > 1e-9 else 1.0
        out.append((-x * k, y * k))
    return out


def place(sky):
    """The stars on the chart (y down): the release's star at STAR_X,
    STAR_Y and the farthest one SPAN away, unless the constellation needs
    a smaller scale or the star elsewhere to stay inside the margins"""
    left, right = min(x for x, _ in sky), max(x for x, _ in sky)
    low, high = min(y for _, y in sky), max(y for _, y in sky)
    scale = min(SPAN / max(math.hypot(x, y) for x, y in sky),
                (WIDTH - 2 * MARGIN) / (right - left), (HEIGHT - 2 * MARGIN) / (high - low))
    x0 = min(max(STAR_X, MARGIN - left * scale), WIDTH - MARGIN - right * scale)
    y0 = min(max(STAR_Y, MARGIN + high * scale), HEIGHT - MARGIN + low * scale)
    return [(x0 + x * scale, y0 - y * scale) for x, y in sky]


def overlaps(a, b):
    return a[0] < b[2] and b[0] < a[2] and a[1] < b[3] and b[1] < a[3]


def names(stars, at, sizes):
    """Each proper name (the other stars go by a Greek letter) where it
    covers no other name or star, inside the chart"""
    taken = [(x - r - 3, y - r - 3, x + r + 3, y + r + 3) for (x, y), r in zip(at, sizes)]
    # The release star's rays
    taken[0] = (at[0][0] - 26, at[0][1] - 26, at[0][0] + 26, at[0][1] + 26)
    out = []
    for i, ((name, *_), (x, y)) in enumerate(zip(stars, at)):
        if not name[0].isupper():
            continue
        letter, caps = (LEAD_LETTER, LEAD_CAPS) if i == 0 else (LETTER, CAPS)
        width = len(name) * letter
        fits = []
        for dx, dy, anchor in PLACES:
            left = x + dx if anchor == "start" else x + dx - width
            box = (left, y + dy - caps, left + width, y + dy)
            if 0 <= box[0] and box[2] <= WIDTH and 0 <= box[1] and box[3] <= HEIGHT:
                fits.append((box, dx, dy, anchor))
                # A little air around the letters too
                air = (box[0] - 3, box[1] - 3, box[2] + 3, box[3] + 3)
                if not any(overlaps(air, other) for j, other in enumerate(taken) if j != i):
                    break
        else:
            fits = fits[:1] or [(None, *PLACES[0])]
        box, dx, dy, anchor = fits[-1]
        if box:
            taken.append(box)
        end = "" if anchor == "start" else ' text-anchor="end"'
        lead = ' class="lead"' if i == 0 else ""
        out.append(f'<text{lead} x="{x + dx:.1f}" y="{y + dy:.1f}"{end}>{name}</text>')
    return out


def chart(release):
    """The chart of a release name of build_files/release-names, as SVG"""
    stars, lines = STARS[release]
    sky = project(stars)
    # Turned so that the constellation lies TOWARD from its star
    cx = sum(x for x, _ in sky[1:]) / (len(sky) - 1)
    cy = sum(y for _, y in sky[1:]) / (len(sky) - 1)
    turn = TOWARD - math.atan2(cy, cx)
    sky = [(x * math.cos(turn) - y * math.sin(turn), x * math.sin(turn) + y * math.cos(turn)) for x, y in sky]
    at = place(sky)
    x0, y0 = at[0]
    # Brighter stars are bigger
    sizes = [max(2.2, 5.6 - 0.8 * star[3]) for star in stars]

    # The order in which the lines reach the stars: the page draws the
    # figure in that order (style.css)
    order = {0: 0}
    for a, b in lines:
        for star in (a, b):
            order.setdefault(star, len(order))

    out = [f'<svg class="sky" viewBox="0 0 {WIDTH} {HEIGHT}" style="--lines: {len(lines)}" aria-hidden="true" focusable="false">', defs(x0, y0),
           '<g mask="url(#sky-mh)"><g mask="url(#sky-mv)"><g mask="url(#sky-mr)"><g class="orbits">']
    out += [f'<circle cx="{x0:g}" cy="{y0:g}" r="{r}"/>' for r in range(90, 541, 90)]
    out.append('</g><g class="rays">')
    for angle in range(0, 360, 30):
        dx, dy = math.cos(math.radians(angle)), math.sin(math.radians(angle))
        out.append(f'<path d="M{x0 + 40 * dx:.1f} {y0 + 40 * dy:.1f}L{x0 + 560 * dx:.1f} {y0 + 560 * dy:.1f}"/>')
    out.append('</g></g></g></g><g class="figure">')
    for i, (a, b) in enumerate(lines):
        (x1, y1), (x2, y2) = at[a], at[b]
        length = math.hypot(x2 - x1, y2 - y1)
        dx, dy = (x2 - x1) / length * GAP, (y2 - y1) / length * GAP
        out.append(f'<path d="M{x1 + dx:.1f} {y1 + dy:.1f}L{x2 - dx:.1f} {y2 - dy:.1f}" pathLength="1" style="--i: {i}"/>')
    out.append('</g><g class="stars">')
    out += [f'<circle cx="{x:.1f}" cy="{y:.1f}" r="{r:.1f}" style="--i: {order.get(n, len(lines))}"/>'
            for n, ((x, y), r) in enumerate(zip(at, sizes))]
    out += ['</g><g class="names">', *names(stars, at, sizes)]
    # The release's star: four thin rays
    out.append(f'</g><path class="spark" d="M{x0 - 26:.1f} {y0:.1f}H{x0 + 26:.1f}M{x0:.1f} {y0 - 26:.1f}V{y0 + 26:.1f}"/></svg>')
    return "".join(out)
