#!/usr/bin/env python3
# /// script
# requires-python = ">=3.12"
# dependencies = ["numpy==2.5.5", "pillow==13.0.0", "scipy==1.18.1"]
# ///
"""The painted wallpapers: big simple shapes modelled by light, each its own
kind of picture in its own single hue (paint.py has the tools):
- aurora: curtains of the northern lights folding across a teal night
- comet: its tail as wide veils of light, each with one sharp lit edge
- crescent: a crescent and the rings behind it, cut out of indigo paper
- ringed-planet: a matte world and its rings, in steel blue
- solar-eclipse: the night disc of the Moon in the Sun's corona, ink blue
- supernova: a star that bursts, its wave fronts and spikes of light
The small stars come from night_sky.py where the subject is a sky.
Usage: painted.py NAME OUT.jpg
"""
import math
import random
import sys

import numpy as np

import night_sky
from paint import (BRAND, CYAN, LIGHT, NIGHT, PX, PY, K, blur, cast, circle_sd, mask_of, night, night_blue,
                   one_hue, paper, point, ramp, save, screen, sm, two_tone, unit)


def aurora():
    rnd = random.Random(4)
    img = two_tone("#0d1f6c", "#132a86", lean=.05)
    night_sky.draw(img, (340, 10, 15, 1.93, 0., 0.), to=6.4, gain=.8)
    curtains = [  # baseline height, its swells (amplitude, wavelength, phase), how tall, how bright
        (.02, ((.10, 2.3, .6), (.035, .85, 2.0)), .46, .50),
        (-.16, ((.12, 1.9, 2.4), (.040, .70, .3)), .40, .66),
        (-.30, ((.09, 1.6, 4.4), (.030, .60, 3.3)), .34, .58),
    ]
    for y0, swells, tall, k in curtains:
        base = y0 + sum(a * np.sin(2 * math.pi * PX / wl + ph) for a, wl, ph in swells) + .05 * PX
        slope = sum(a * 2 * math.pi / wl * np.cos(2 * math.pi * PX / wl + ph) for a, wl, ph in swells)
        h = PY - base
        up = np.clip(h, 0, None)
        # brighter where the curtain folds away from us
        fold = .55 + .45 * np.clip(np.abs(slope) / .35, 0, 1)
        rays = sum(w * np.sin(f * (PX + .06 * h) + rnd.uniform(0, 6.28)) for f, w in ((23., .5), (57., .3), (131., .2)))
        rays = .62 + .38 * rays
        hang = (h > 0) * np.exp(-up / tall) * (1 - np.exp(-up / .010))
        middle = .35 + .65 * np.exp(-((PX - .10) / .85) ** 2)
        low = np.exp(-up / (tall * .45))[..., None]
        img = screen(img, (hang * rays * fold * middle * k)[..., None] * (CYAN * low + BRAND * (1 - low)))
        hem = np.exp(-(up / .012) ** 2) * (h > -.002) * fold * middle * k * .55
        img = screen(img, hem[..., None] * (CYAN * .6 + LIGHT * .4))
    return one_hue(img, 232, .6, -.01, .78)


def veil(head, axis, turn, bend, side):
    """One edge of the comet's tail: a curve that leaves the head along
    `axis` turned by `turn` degrees and bends away (bend per unit of length).
    Returns its signed distance in points, negative inside the veil (side 1
    for its upper edge, -1 for its lower one), and the distance from the
    head along the axis."""
    a = math.atan2(axis[1], axis[0]) + math.radians(turn)
    qx, qy = PX - head[0], PY - head[1]
    s = qx * math.cos(a) + qy * math.sin(a)
    w = -qx * math.sin(a) + qy * math.cos(a)
    along = np.clip(s, 0, None)
    return (w - bend * along ** 2) * -side * K / np.sqrt(1 + (2 * bend * along) ** 2), s


def comet():
    head, sun = (.42, .20), (1.30, .66)
    img = night_blue(glow=(head[0] - .25, head[1] - .10), k=.62, size=.55)
    night_sky.draw(img, (250, 30, 20, 1.93, 0., 0.), to=6.0, keep_off=[(head[0], head[1], .10)])
    axis = unit((head[0] - sun[0], head[1] - sun[1]))
    near = np.exp(-np.hypot(PX - head[0], PY - head[1]) / .42)     # the light of the head
    # the dust tail, from its widest veil (behind) to its narrowest (in front):
    # turn and bend of the upper edge, of the lower edge, light
    for i, (t0, b0, t1, b1, k) in enumerate([(-8.0, -.085, 21., .30, .30),
                                             (-5.4, -.058, 12.5, .19, .38),
                                             (-3.2, -.036, 5.6, .10, .50)]):
        up, s = veil(head, axis, t0, b0, 1)
        lo, _ = veil(head, axis, t1, b1, -1)
        m = mask_of(np.maximum(np.maximum(up, lo), -s * K))
        fade = np.clip(1 - s / 1.55, 0, 1) ** 1.7
        img = cast(img, m * fade, 30, 6, 18, .22)
        img = screen(img, (m * fade * k * (.35 + .65 * near))[..., None] * (BRAND * .72 + CYAN * .28))
        glow = np.exp(-np.clip(-up, 0, None) / (40 + 18 * i)) * m * fade * (.10 + .50 * near)
        img = screen(img, glow[..., None] * (CYAN * .55 + BRAND * .45))
        lip = np.clip(1 - np.abs(up + 1.4) / 1.5, 0, 1) * (s > 0) * (lo < 0) * fade * (.20 + .70 * near)
        img = screen(img, lip[..., None] * (CYAN * .5 + LIGHT * .5))
    # the gas tail: straight, narrow, bluer
    up, s = veil(head, axis, -15.5, 0., 1)
    lo, _ = veil(head, axis, -11.5, 0., -1)
    m = mask_of(np.maximum(np.maximum(up, lo), -s * K))
    fade = np.clip(1 - s / 1.7, 0, 1) ** 1.3
    img = screen(img, (m * fade * (.16 + .30 * near))[..., None] * (CYAN * .75 + BRAND * .25))
    lip = np.clip(1 - np.abs(up + 1.4) / 1.5, 0, 1) * (s > 0) * (lo < 0) * fade * (.15 + .5 * near)
    img = screen(img, lip[..., None] * (CYAN * .6 + LIGHT * .4))
    return point(img, head)


def crescent():
    c, R = (.27, -.01), .33
    pale = ("#668de2", "#9cb7ee")
    img = two_tone("#122c8c", "#1a3aa6", lean=.25)
    for r, col, k in ((1.02, "#17349a", .34), (.74, "#1c3ca8", .40), (.52, "#2246b8", .46)):
        img = paper(img, circle_sd((c[0] + .04, c[1] + .02), r), col, 44, -10, -26, k, edge=.08)
    # the lit disc, paler towards its sun, then the night side cut over it
    lit = ramp(np.clip(.5 + ((PX - c[0]) * .6 - (PY - c[1]) * .5) / R * .5, 0, 1), [(0, pale[0]), (1, pale[1])])
    img = paper(img, circle_sd((c[0] + .050, c[1] - .012), R), lit, 30, -8, -22, .46)
    img = paper(img, circle_sd((c[0] - .045, c[1] + .020), R * .985), "#152f92", 26, 10, -16, .50)
    for (x, y), r in (((-.50, .23), .012), ((-.33, -.20), .008), ((-.62, -.05), .006)):
        img = paper(img, circle_sd((x, y), r), pale[1], 8, -3, -7, .40, edge=0)
    return one_hue(img, 284, .5, -.01, .78)


# The rings in planet radii, as Saturn's: inner, outer, how opaque, tone inside, tone outside
RINGS = [(1.24, 1.52, .34, .16, .30), (1.53, 1.95, .94, .62, 1.0), (2.03, 2.27, .82, .50, .40)]


def rings(rho):
    """Opacity and tone of the rings at a distance from the planet's axis."""
    a, t = np.zeros_like(rho), np.zeros_like(rho)
    for r0, r1, opacity, t0, t1 in RINGS:
        m = sm(r0 - .006, r0 + .006, rho) * (1 - sm(r1 - .006, r1 + .006, rho))
        a += m * opacity
        t += m * (t0 + (t1 - t0) * np.clip((rho - r0) / (r1 - r0), 0, 1))
    return np.clip(a, 0, 1), t


def ringed_planet():
    c, R, tilt, opening = (.47, -.07), .29, math.radians(-20), math.radians(15)
    L = unit((-.74, .46, .42))
    img = night_blue(glow=(c[0] - .45, c[1] + .25), k=.6, size=.5)
    night_sky.draw(img, (150, 12, 40, 1.93, .2, .1), to=6.3, keep_off=[(c[0], c[1], R * 2.4)])
    ct, st, sb, cb = math.cos(tilt), math.sin(tilt), math.sin(opening), math.cos(opening)
    # the frame turned so that the rings' long axis is u, the light in that frame
    u = ((PX - c[0]) * ct + (PY - c[1]) * st) / R
    v = (-(PX - c[0]) * st + (PY - c[1]) * ct) / R
    Lr = np.array([L[0] * ct + L[1] * st, -L[0] * st + L[1] * ct, L[2]])
    # the rings, darker in the planet's shadow, a hair of light on their outer edges
    w = v / sb
    rho = np.hypot(u, w)
    alpha, tone = rings(rho)
    p3 = np.stack([u, w * sb, -w * cb], -1)
    along = p3 @ Lr
    shadow = (1 - sm(.86, 1.10, np.linalg.norm(p3 - along[..., None] * Lr, axis=-1))) * (along < 0)
    del p3
    ring_col = ramp(np.clip(tone * (1 - .66 * shadow), 0, 1), [(0, "#1a3da8"), (.35, "#2c5fdc"), (.7, "#5a93ff"), (1, "#a9c8ff")])
    lip = sum(np.exp(-((rho - r1 + .004) / .006) ** 2) for _, r1, *_ in RINGS) * (1 - shadow) * .55
    ring_col = screen(ring_col, lip[..., None] * (CYAN * .6 + LIGHT * .4))
    # a faint light around the world on the side of its sun
    d = np.hypot(PX - c[0], PY - c[1])
    side = np.clip(.55 + .45 * ((PX - c[0]) * L[0] + (PY - c[1]) * L[1]) / (d + 1e-6), 0, 1)
    img = screen(img, (np.exp(-np.clip(d / R - 1, 0, None) / .55) * side * .20)[..., None] * (BRAND * .7 + CYAN * .3))
    back = (alpha * (v > 0))[..., None]
    img = img * (1 - back) + ring_col * back
    # the planet: a matte sphere, soft cloud bands along the rings' plane, the rings' shadow on it
    nz = np.sqrt(np.clip(1 - u * u - v * v, 0, 1))
    lat = v * cb + nz * sb
    bands = np.sin(lat * 8.5 + .6) * .42 + np.sin(lat * 19. + 2.1) * .20
    lam = u * Lr[0] + v * Lr[1] + nz * Lr[2]
    plane = np.array([0., cb, sb])
    s3 = np.stack([u, v, nz], -1)
    tt = -(s3 @ plane) / (Lr @ plane)
    q = s3 + tt[..., None] * Lr
    del s3
    qa, _ = rings(np.hypot(q[..., 0], q[..., 1] * sb - q[..., 2] * cb))
    rsh = blur((qa * (tt > 0)).astype(np.float32), 7) * .50
    lam = lam * (1 - rsh) - rsh * .25
    t = np.clip((lam + .18) / 1.18, 0, 1) ** .85
    t = np.clip(t + bands * (.035 + .11 * t), 0, 1)
    col = ramp(t, [(0, "#0b1a68"), (.22, "#10278a"), (.50, "#1f4cc2"), (.78, "#3f78ee"), (1, "#7aa9ff")])
    limb = (1 - nz) ** 3 * np.clip(lam * 1.4 + .35, 0, 1) * .6
    col = screen(col, limb[..., None] * (CYAN * .6 + LIGHT * .4))
    m = mask_of((np.hypot(u, v) - 1) * R * K)[..., None]
    img = img * (1 - m) + col * m
    front = (alpha * (v <= 0))[..., None]
    img = img * (1 - front) + ring_col * front
    return one_hue(img, 256, .8, -.05, .55)


def solar_eclipse():
    c, R = (.27, .02), .205
    img = two_tone("#11277c", "#163194", lean=.10)
    night_sky.draw(img, (120, 30, -30, 1.93, 0., 0.), to=6.2, keep_off=[(c[0], c[1], R * 1.25)])
    r = np.hypot(PX - c[0], PY - c[1]) / R
    th = np.arctan2(PY - c[1], PX - c[0])
    out = np.clip(r - 1, 0, None)
    # the corona: wide and soft, a little longer along one axis, as the Sun's own
    shape = 1 + .30 * np.cos(2 * (th - .5)) + .10 * np.cos(4 * th + 1.) + .06 * np.cos(7 * th + 2.)
    img = screen(img, (np.exp(-out / (.62 * shape)) * .42)[..., None] * BRAND)
    img = screen(img, (np.exp(-out / (.20 * shape)) * .50)[..., None] * (BRAND * .5 + CYAN * .5))
    img = screen(img, (np.exp(-out / .045) * .85)[..., None] * (CYAN * .4 + LIGHT * .6))
    img = night(img, mask_of((r - 1) * R * K), two_tone("#0e2170", "#152f8e", lean=.10), deep=.22)
    img = screen(img, np.exp(-((r - 1.006) / .010) ** 2)[..., None] * np.ones(3, np.float32))
    # the last bead of sunlight on the edge
    a = math.radians(138)
    img = point(img, (c[0] + R * 1.004 * math.cos(a), c[1] + R * 1.004 * math.sin(a)), k=.75, glow=.9)
    return one_hue(img, 252, .8, -.012, .74)


STAR = (-.4135, -.0208)     # the bursting star, left of centre


def spikes(img, n=34):
    """Thin spikes of light around the bursting star, each tapering to nothing."""
    rnd = random.Random(7)
    qx, qy = PX - STAR[0], PY - STAR[1]
    acc = np.zeros_like(PX)
    for j in range(n):
        a = 2 * math.pi * (j + rnd.uniform(-.38, .38)) / n
        ln = .10 + .52 * rnd.random() ** 2.0
        w0 = rnd.uniform(.0020, .0042) * (.7 + ln)
        s = qx * math.cos(a) + qy * math.sin(a)
        u = np.clip(s / ln, 0, 1)
        p = np.abs(-qx * math.sin(a) + qy * math.cos(a)) / (w0 * (1 - u) ** .8 + 1e-5)
        acc = np.maximum(acc, np.exp(-p * p) * (s > 0) * (1 - u) ** 1.6 * rnd.uniform(.45, 1.))
    img = screen(img, (blur(acc, 5) * .35)[..., None] * (BRAND * .5 + CYAN * .5))
    return screen(img, (acc * .80)[..., None] * (CYAN * .45 + LIGHT * .55))


def supernova():
    d = np.hypot(PX - STAR[0], PY - STAR[1])
    th = np.arctan2(PY - STAR[1], PX - STAR[0])
    img = ramp(np.clip(d / 1.7, 0, 1), [(0, "#2d4f90"), (.45, "#223d74"), (1, "#192b55")])
    # the wave fronts: each a soft light that swells up to its crest, then
    # drops into a thin shadow; brighter on one side, each its own
    prev = .03
    for i in range(5):
        r = .17 * 1.75 ** i
        gap, k = r - prev, .92 * .72 ** i
        side = .84 + .16 * np.cos(th - (2.3 + .8 * i))
        inside = np.clip((r - d) * K * .5 + .5, 0, 1)
        wake = np.exp(-np.clip(r - d, 0, None) / (gap * .36)) * inside
        soft = np.exp(-((d - r) / (.006 + .004 * i)) ** 2)
        crest = np.exp(-((d - r) / (.0016 + .0009 * i)) ** 2)
        shade = (np.exp(-np.clip(d - r, 0, None) / (gap * .16 + .01)) * (1 - inside) * .26 * (.5 + .5 * k))[..., None]
        img = img * (1 - shade) + NIGHT * shade
        col = CYAN + (BRAND - CYAN) * min(1., i * .25)
        img = screen(img, (wake * k * .44 * side)[..., None] * (BRAND * .72 + CYAN * .28))
        img = screen(img, (soft * k * .45 * side)[..., None] * (col * .7 + LIGHT * .3))
        img = screen(img, (crest * min(1., k * 1.3) * side)[..., None] * (col * .5 + LIGHT * .5))
        prev = r
    img = spikes(img)
    img = screen(img, (np.exp(-d / .12) * .374)[..., None] * (BRAND * .6 + CYAN * .4))
    img = screen(img, (np.exp(-d / .034) * .66)[..., None] * (CYAN * .5 + LIGHT * .5))
    return screen(img, np.exp(-(d / .018) ** 2)[..., None] * np.ones(3, np.float32))


PICTURES = {"aurora": aurora, "comet": comet, "crescent": crescent, "ringed-planet": ringed_planet,
            "solar-eclipse": solar_eclipse, "supernova": supernova}

if __name__ == "__main__":
    save(PICTURES[sys.argv[1]]().astype(np.float32), sys.argv[2])
