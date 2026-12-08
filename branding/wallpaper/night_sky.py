#!/usr/bin/env python3
# /// script
# requires-python = ">=3.12"
# dependencies = ["numpy==2.5.5", "pillow==13.0.0"]
# ///
"""A night sky behind the wallpapers, scattered as the real one is: few
bright stars, many faint ones, more of them towards the Milky Way. Flat dots
sized by magnitude, faintly tinted. The same on every run.
A chart says which part of that sky a wallpaper shows: the right ascension
and declination of its centre (degrees), how far it is turned (degrees), its
scale (frame heights per radian) and where its centre sits (heights of the
frame, y up, 0 at the centre). Before the turn north is up and east to the
left, as on a sky chart.
Needs numpy and pillow.
Usage: night_sky.py IMAGE.png RA DEC TURN SCALE X Y [--to MAG] [--size K]
[--gain K] [--fade Y0 Y1]   (draws over the image; see draw())
"""
import argparse
import math

import numpy as np
from PIL import Image

FAINTEST = 8.2                    # magnitude of the faintest dots
BRIGHTEST = 2.5                   # none that would rival a constellation's stars
GALACTIC_POLE = (192.8595, 27.1283)


def stars(to=FAINTEST):
    """The whole sky down to magnitude `to`: right ascension, declination
    (degrees), magnitude, B-V colour."""
    rng = np.random.default_rng(45)
    # the real sky has about 9100 stars to magnitude 6.5, 3.2 times more
    # with each magnitude before that, 2.8 times after
    count = round(9100 * 10 ** ((.5 if to < 6.5 else .45) * (to - 6.5)))
    ra, dec = rng.uniform(0, 360, count * 5), np.degrees(np.arcsin(rng.uniform(-1, 1, count * 5)))
    pole_ra, pole_dec = (math.radians(v) for v in GALACTIC_POLE)
    lat = np.degrees(np.arcsin(np.sin(np.radians(dec)) * math.sin(pole_dec)
                               + np.cos(np.radians(dec)) * math.cos(pole_dec) * np.cos(np.radians(ra) - pole_ra)))
    keep = rng.uniform(0, 1, count * 5) < (1 + 3.2 * np.exp(-np.abs(lat) / 15)) / 4.2
    ra, dec = ra[keep][:count], dec[keep][:count]
    rank = np.log10(rng.uniform(0, 1, count) * count / 9100)
    mag = np.maximum(6.5 + rank / np.where(rank < 0, .5, .45), BRIGHTEST)
    return np.column_stack([ra, dec, mag, rng.normal(.6, .35, count)])


def place(chart, ra, dec):
    """Where sky positions (degrees) fall in the frame: x, y, and whether
    they are on the chart's side of the sky."""
    ra0, dec0, turn, scale, cx, cy = chart
    ra, dec, ra0, dec0, turn = (np.radians(v) for v in (ra, dec, ra0, dec0, turn))
    x = np.cos(dec) * np.sin(ra - ra0)
    y = np.cos(dec0) * np.sin(dec) - np.sin(dec0) * np.cos(dec) * np.cos(ra - ra0)
    c = np.arccos(np.clip(np.sin(dec0) * np.sin(dec) + np.cos(dec0) * np.cos(dec) * np.cos(ra - ra0), -1, 1))
    k = np.where(c > 1e-9, c / np.maximum(np.sin(c), 1e-9), 1.) * scale
    x, y = -x * k, y * k
    return cx + x * np.cos(turn) - y * np.sin(turn), cy + x * np.sin(turn) + y * np.cos(turn), c < 1.4


def tint(bv):
    """The colour of a star from its B-V (sRGB, 0 to 1): blue-white to gold."""
    knots = [-.3, 0., .4, .8, 1.2, 1.6]
    return np.stack([np.interp(bv, knots, [.78, .86, .98, 1., 1., 1.]),
                     np.interp(bv, knots, [.86, .91, .97, .96, .92, .88]),
                     np.interp(bv, knots, [1., 1., 1., .92, .84, .76])], -1)


def dots(img, x, y, radius, alpha, color):
    """Flat round dots over img: centres and radii in pixels."""
    h, w = img.shape[:2]
    for i in np.argsort(-radius):
        r = radius[i]
        n = math.ceil(r + 1.5)
        xs = np.arange(max(math.floor(x[i]) - n, 0), min(math.floor(x[i]) + n + 2, w))
        ys = np.arange(max(math.floor(y[i]) - n, 0), min(math.floor(y[i]) + n + 2, h))
        if not len(xs) or not len(ys):
            continue
        d = np.hypot(xs[None, :] + .5 - x[i], ys[:, None] + .5 - y[i])
        # smaller than a pixel: a soft point of the same light
        cover = np.clip(r + .5 - d, 0, 1) if r >= .75 else np.exp(-d * d / .6) * r * r / .6
        a = (cover * alpha[i])[..., None]
        part = img[ys[0]:ys[-1] + 1, xs[0]:xs[-1] + 1]
        part[:] = part * (1 - a) + color[i] * a


def draw(img, chart, to=FAINTEST, keep_off=(), lines=(), box=None, size=1., gain=1., fade=None):
    """Draw the stars of a chart over img (float RGB, 0 to 1). None within
    keep_off (x, y, radius), on lines (x0, y0, x1, y1) or inside box
    (x0, y0, x1, y1), all in frame units. size and gain scale the dots and
    their light; fade (y0, y1) thins them out below y1, none left below y0,
    as a sky does towards a lit horizon."""
    h, w = img.shape[:2]
    sky = stars(to)
    x, y, near = place(chart, sky[:, 0], sky[:, 1])
    keep = near & (np.abs(x) < w / h / 2 + .02) & (np.abs(y) < .52)
    if fade:
        t = np.clip((y - fade[0]) / (fade[1] - fade[0]), 0, 1)
        keep &= np.random.default_rng(3).uniform(0, 1, len(x)) < t * t * (3 - 2 * t)
    for x0, y0, r in keep_off:
        keep &= np.hypot(x - x0, y - y0) > r
    for x0, y0, x1, y1 in lines:
        t = np.clip(((x - x0) * (x1 - x0) + (y - y0) * (y1 - y0)) / ((x1 - x0) ** 2 + (y1 - y0) ** 2), 0, 1)
        keep &= np.hypot(x - x0 - t * (x1 - x0), y - y0 - t * (y1 - y0)) > .006
    if box:
        keep &= ~((x > box[0]) & (x < box[2]) & (y > box[1]) & (y < box[3]))
    x, y, mag, bv = x[keep], y[keep], sky[keep, 2], sky[keep, 3]
    radius = np.interp(mag, [1.5, 3., 4.5, 6., 7., 8.5], [3.6, 2.7, 1.9, 1.25, .9, .6]) * h / 1440 * size
    alpha = np.interp(mag, [1.5, 4.5, 6., 7., 8.5], [.95, .85, .7, .5, .3]) * gain
    color = .62 * np.array([.93, .96, 1.]) + .38 * tint(bv)
    dots(img, (x + w / h / 2) * h, (.5 - y) * h, radius, alpha, color)


if __name__ == "__main__":
    args = argparse.ArgumentParser()
    args.add_argument("image")
    args.add_argument("chart", type=float, nargs=6)
    args.add_argument("--to", type=float, default=FAINTEST)
    args.add_argument("--size", type=float, default=1.)
    args.add_argument("--gain", type=float, default=1.)
    args.add_argument("--fade", type=float, nargs=2)
    args = args.parse_args()
    picture = np.asarray(Image.open(args.image).convert("RGB")).astype(np.float32) / 255
    draw(picture, args.chart, to=args.to, size=args.size, gain=args.gain, fade=args.fade)
    Image.fromarray((np.clip(picture, 0, 1) * 255 + .5).astype(np.uint8)).save(args.image)
