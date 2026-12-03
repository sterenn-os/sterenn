"""OKLCH colours (https://bottosson.github.io/posts/oklab/) at a given
contrast with white, as WCAG measures it, kept inside sRGB."""
import math


def _linear(L, C, h):
    """Linear sRGB of an OKLCH colour"""
    a, b = C * math.cos(math.radians(h)), C * math.sin(math.radians(h))
    l = (L + 0.3963377774 * a + 0.2158037573 * b) ** 3
    m = (L - 0.1055613458 * a - 0.0638541728 * b) ** 3
    s = (L - 0.0894841775 * a - 1.2914855480 * b) ** 3
    return (4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
            -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
            -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s)


def _fits(rgb):
    return all(-1e-6 <= c <= 1 + 1e-6 for c in rgb)


def _chroma(L, h, C):
    """The chroma up to C that sRGB can show at lightness L"""
    if _fits(_linear(L, C, h)):
        return C
    lo, hi = 0.0, C
    for _ in range(30):
        mid = (lo + hi) / 2
        lo, hi = (mid, hi) if _fits(_linear(L, mid, h)) else (lo, mid)
    return lo


def _hex(rgb):
    def encode(c):
        c = min(1.0, max(0.0, c))
        return 12.92 * c if c <= 0.0031308 else 1.055 * c ** (1 / 2.4) - 0.055
    return "#%02x%02x%02x" % tuple(round(encode(c) * 255) for c in rgb)


def at_contrast(h, C, ratio):
    """The colour of hue h, chroma up to C, whose contrast with white is `ratio`"""
    want = 1.05 / ratio - 0.05
    lo, hi = 0.0, 1.0
    for _ in range(40):
        L = (lo + hi) / 2
        r, g, b = _linear(L, _chroma(L, h, C), h)
        lo, hi = (L, hi) if 0.2126 * r + 0.7152 * g + 0.0722 * b < want else (lo, L)
    return _hex(_linear(lo, _chroma(lo, h, C), h))
