"""The Sterenn OS mark, "sky layers": a disc cut into three bands by two curved
gaps, like the layers of the sky seen from space, tilted a little.

Logo units: the disc is centered on (0, 0) with radius R, y pointing down
(SVG). The gaps follow two big circles whose centers lie below the disc, so
each band boundary is an arc and every shape is exact (no masks or clips):
the marks render the same in browsers, librsvg and the prompt font.

Used by build.py (the SVGs), ../prompt-font/build.py (the logo glyph),
../icons/build.py (Control Center's icon) and ../icons/launchers.py (the
planet on the bag and in the arrows of Updates).
"""
import math

R = 46.0
# The two gaps: center (x, y) and radius of the circle each one follows
GAPS = (((0.0, 112.0), 122.0), ((0.0, 146.0), 122.0))
# Gap widths (upper, lower) in the full-color mark. The upper gap borders the
# palest blue, which spreads into the dark gap and makes it look thinner
# than the lower one (irradiation): it is drawn a little wider, so both look
# alike.
GAP = (5.5, 4.9)
GAP_SMALL = 9.0    # in one-color marks, which have nothing else to split the bands
TILT = -12.0       # degrees, the right side up
# Top (lightest) to bottom
COLORS = ("#7fe0ff", "#4f8dff", "#1d47c4")
# On light backgrounds, where the palest blue would fade away
COLORS_LIGHT = ("#3ea6ec", "#2f6bff", "#1d3fa8")


def _intersections(c1, r1, c2, r2):
    """The two points where two circles cross, left one first."""
    (x1, y1), (x2, y2) = c1, c2
    d = math.hypot(x2 - x1, y2 - y1)
    a = (r1 * r1 - r2 * r2 + d * d) / (2 * d)
    h = math.sqrt(r1 * r1 - a * a)
    xm, ym = x1 + a * (x2 - x1) / d, y1 + a * (y2 - y1) / d
    p = (xm + h * (y2 - y1) / d, ym - h * (x2 - x1) / d)
    q = (xm - h * (y2 - y1) / d, ym + h * (x2 - x1) / d)
    return sorted([p, q])


def bands(gap=GAP):
    """The three bands, top to bottom, each a closed list of arcs
    (center, radius, start, end, clockwise), drawn clockwise on screen
    (y down). gap is the width of both gaps, or of the upper and the lower
    one."""
    disc = ((0.0, 0.0), R)
    (a, ra), (b, rb) = GAPS
    upper, lower = gap if isinstance(gap, tuple) else (gap, gap)
    a_out, a_in, b_out, b_in = ra + upper / 2, ra - upper / 2, rb + lower / 2, rb - lower / 2
    top_l, top_r = _intersections(*disc, a, a_out)
    mid_al, mid_ar = _intersections(*disc, a, a_in)
    mid_bl, mid_br = _intersections(*disc, b, b_out)
    bot_l, bot_r = _intersections(*disc, b, b_in)
    return [
        # over the top of the disc, then back along the first gap's upper edge
        [((0, 0), R, top_l, top_r, True), (a, a_out, top_r, top_l, False)],
        # along the first gap's lower edge, down the right side of the disc,
        # back along the second gap's upper edge, up the left side
        [(a, a_in, mid_al, mid_ar, True), ((0, 0), R, mid_ar, mid_br, True),
         (b, b_out, mid_br, mid_bl, False), ((0, 0), R, mid_bl, mid_al, True)],
        # along the second gap's lower edge, then under the disc
        [(b, b_in, bot_l, bot_r, True), ((0, 0), R, bot_r, bot_l, True)],
    ]


def _turn(p):
    t = math.radians(TILT)
    return (p[0] * math.cos(t) - p[1] * math.sin(t), p[0] * math.sin(t) + p[1] * math.cos(t))


def _f(p):
    x, y = _turn(p)
    return f"{x:.3f} {y:.3f}"


def paths(gap=GAP):
    """SVG path data of the three bands (every arc here is under 180 degrees)."""
    out = []
    for band in bands(gap):
        d = f"M{_f(band[0][2])}"
        for _, r, _, end, clockwise in band:
            d += f"A{r:g} {r:g} 0 0 {1 if clockwise else 0} {_f(end)}"
        out.append(d + "Z")
    return out


def polygons(gap=GAP, step=2.0):
    """The bands as polygons (lists of points, y down), one point every
    `step` degrees along each arc, for outlines that cannot hold arcs."""
    out = []
    for band in bands(gap):
        points = []
        for (cx, cy), r, start, end, clockwise in band:
            a0 = math.atan2(start[1] - cy, start[0] - cx)
            a1 = math.atan2(end[1] - cy, end[0] - cx)
            # clockwise on screen (y down) is increasing angles
            sweep = (a1 - a0) % (2 * math.pi) if clockwise else -((a0 - a1) % (2 * math.pi))
            n = max(2, math.ceil(abs(math.degrees(sweep)) / step))
            points += [_turn((cx + r * math.cos(a0 + sweep * i / n), cy + r * math.sin(a0 + sweep * i / n)))
                       for i in range(n)]
        out.append(points)
    return out


def svg(colors=COLORS, gap=GAP):
    """The mark's shapes, one path per band."""
    if isinstance(colors, str):
        colors = (colors,) * 3
    return "".join(f'<path d="{d}" fill="{c}"/>' for d, c in zip(paths(gap), colors))
