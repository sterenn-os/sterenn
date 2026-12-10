"""Tools of the painted wallpapers (painted.py): a frame of 5120x2880 pixels,
colours mixed in OKLab, light added as a screen (never past white, never
greying), shapes cut out of paper with a soft shadow behind them.
Positions in frame heights, y up, 0 at the centre. Edges, lips and shadows
in points, a pixel of a 1440p screen (two pixels here), so that they keep
their look at any size."""
import numpy as np
from PIL import Image
from scipy.ndimage import gaussian_filter, zoom

from field import M1, M2, oklab, srgb

W, H = 5120, 2880
PT = H / 1440                       # pixels per point
K = 1440                            # points per frame height
_rows, _cols = np.mgrid[0:H, 0:W].astype(np.float32)
PX, PY = (_cols + .5 - W / 2) / H, (H / 2 - _rows - .5) / H
del _rows, _cols


def hexc(h):
    """A "#rrggbb" colour as sRGB, 0 to 1."""
    return np.array([int(h[i:i + 2], 16) for i in (1, 3, 5)], np.float32) / 255


BRAND, CYAN = hexc("#4f8dff"), hexc("#5fe3ff")
LIGHT = np.array([.86, .93, 1.], np.float32)
NIGHT = np.array([7, 18, 78], np.float32) / 255    # shadows are a deep blue, never grey


def unit(v):
    v = np.asarray(v, np.float64)
    return v / np.linalg.norm(v)


def sm(a, b, v):
    t = np.clip((v - a) / (b - a), 0, 1)
    return t * t * (3 - 2 * t)


def ramp(t, stops):
    """Colours along t from stops [(position, hex)], smooth between them,
    mixed in OKLab."""
    pos = [p for p, _ in stops]
    labs = [oklab(hexc(c)) for _, c in stops]
    t = np.clip(t, pos[0], pos[-1])
    out = np.zeros(t.shape + (3,), np.float32)
    for i in range(len(stops) - 1):
        part = (t >= pos[i]) & (t <= pos[i + 1])
        u = (t[part] - pos[i]) / (pos[i + 1] - pos[i])
        u = (u * u * (3 - 2 * u))[:, None]
        out[part] = labs[i] * (1 - u) + labs[i + 1] * u
    return srgb(out).astype(np.float32)


def two_tone(lo, hi, lean):
    """A night from lo at the bottom to hi at the top, its line leaning by
    x * lean."""
    return ramp(np.clip((PY + PX * lean + .6) / 1.2, 0, 1), [(0, lo), (1, hi)])


def night_blue(glow, k, size):
    """The night blue of the release wallpapers (shaders/common.glsl,
    nightField and finish) with its soft light at `glow`."""
    low, high, light = (hexc(c).astype(np.float64) ** 2.2 for c in ("#14234a", "#1a2f63", "#22407e"))
    t = sm(0, 1, np.clip((PY + PX * .3 + .6) / 1.2, 0, 1))[..., None]
    col = low + (high - low) * t
    g = (np.exp(-((PX - glow[0]) ** 2 + (PY - glow[1]) ** 2) / size) * k)[..., None]
    col = (col + (light - col) * g) * 1.6 * 1.05
    col = np.clip((col * (2.51 * col + .03)) / (col * (2.43 * col + .59) + .14), 0, 1)
    lum = (col @ np.array([.2126, .7152, .0722]))[..., None]
    col = col + (col * np.array([.92, .9, 1.08]) - col) * sm(.35, 0., lum) * .5
    col = col + (col * np.array([1.04, 1.01, .97]) - col) * sm(.6, 1., lum) * .4
    return (col ** (1 / 2.2)).astype(np.float32)


def screen(img, light):
    return 1 - (1 - img) * (1 - np.clip(light, 0, 1))


def spot(c, size):
    """A soft round weight around a point, 1 at its heart."""
    return np.exp(-((PX - c[0]) ** 2 + (PY - c[1]) ** 2) / size)


def point(img, p, k=1., glow=1.):
    """A point of light: a white heart in a small blue bloom."""
    d = np.hypot(PX - p[0], PY - p[1])
    img = screen(img, (np.exp(-d / (.050 * k)) * .60 * glow)[..., None] * (BRAND * .5 + CYAN * .5))
    img = screen(img, (np.exp(-(d / (.011 * k)) ** 2) * .95)[..., None] * LIGHT)
    return screen(img, (np.exp(-d / (.014 * k)) * .55)[..., None] * LIGHT)


def circle_sd(c, r):
    """Signed distance to a circle in points, negative inside."""
    return (np.hypot(PX - c[0], PY - c[1]) - r) * K


def mask_of(sd):
    """Where a shape is, from its signed distance in points, smooth over one
    pixel."""
    return np.clip(.5 - sd * PT, 0, 1).astype(np.float32)


def blur(a, sigma):
    """A gaussian blur, sigma in points. A wide one runs on a quarter-size
    copy: the same soft shadow, many times faster."""
    s = sigma * PT
    axes = (1, 1, 0)[:a.ndim]
    if s < 24:
        return gaussian_filter(a, tuple(s * v for v in axes))
    small = a.reshape(H // 4, 4, W // 4, 4, *a.shape[2:]).mean((1, 3))
    small = gaussian_filter(small, tuple(s / 4 * v for v in axes))
    return zoom(small, tuple(4 if v else 1 for v in axes), order=1, mode="nearest", grid_mode=True)


def shift(a, dx, dy):
    """An image moved dx points right and dy down, its edges repeated."""
    dx, dy = round(dx * PT), round(dy * PT)
    pad = [(max(dy, 0), max(-dy, 0)), (max(dx, 0), max(-dx, 0))] + [(0, 0)] * (a.ndim - 2)
    return np.pad(a, pad, mode="edge")[max(-dy, 0):max(-dy, 0) + H, max(-dx, 0):max(-dx, 0) + W]


def cast(img, mask, sigma, dx, dy, k):
    """The soft shadow a shape throws on what lies behind it."""
    sh = (blur(shift(mask, dx, dy), sigma) * k)[..., None]
    return img * (1 - sh) + NIGHT * sh


def paper(img, sd, color, sigma, dx, dy, k, edge=.10):
    """An opaque cut-out (signed distance sd) laid over img: its shadow,
    its colour (hex or image), a hair of light just inside its edge."""
    m = mask_of(sd)
    img = cast(img, m, sigma, dx, dy, k)
    col = hexc(color) if isinstance(color, str) else color
    out = img * (1 - m[..., None]) + col * m[..., None]
    if edge:
        lip = np.clip(1 - np.abs(sd + 1.6) / 1.6, 0, 1) * edge
        out = out + lip[..., None] * np.array([.75, .85, 1.], np.float32)
    return np.clip(out, 0, 1)


def night(img, m, bg, deep=0.):
    """Hide what lies behind a shape with the night itself."""
    m = m[..., None]
    return img * (1 - m) + bg * (1 - deep) * m


def one_hue(img, hue, spread, dl, kc, base=264.5):
    """Turn a picture drawn in the brand's blue (hue `base`) to another single
    hue in OKLCH: the field to `hue`, other blues to hue + spread x their
    distance from it; lightness moved by dl, chroma scaled by kc, and pulled
    back where the new hue cannot hold it in sRGB."""
    inv1, inv2 = np.linalg.inv(M1).T, np.linalg.inv(M2).T
    out = np.empty_like(img)
    for top in range(0, H, 360):        # by bands of rows, to keep memory low
        lab = oklab(img[top:top + 360].reshape(-1, 3))
        L = np.clip(lab[:, 0] + dl, 0, 1)
        C = np.hypot(lab[:, 1], lab[:, 2]) * kc
        h = np.degrees(np.arctan2(lab[:, 2], lab[:, 1]))
        h = np.radians(hue + ((h - base + 180) % 360 - 180) * spread)
        k = np.ones_like(C)
        for _ in range(14):
            lin = np.clip((np.stack([L, C * k * np.cos(h), C * k * np.sin(h)], -1) @ inv2) ** 3 @ inv1, 0, None)
            rgb = np.where(lin <= .0031308, lin * 12.92, 1.055 * lin ** (1 / 2.4) - .055)
            bad = rgb.max(1) > 1.003
            if not bad.any():
                break
            k[bad] *= .9
        out[top:top + 360] = np.clip(rgb, 0, 1).reshape(-1, W, 3)
    return out


def save(img, path, seed=11):
    """Write the JPEG with a fine grain, which keeps the gradients free of
    bands."""
    img = img + np.random.default_rng(seed).normal(0, 1.1, img.shape[:2]).astype(np.float32)[..., None] / 255
    Image.fromarray((np.clip(img, 0, 1) * 255 + .5).astype(np.uint8)).save(path, quality=90, optimize=True)

