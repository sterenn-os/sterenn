#!/usr/bin/env python3
"""Whether the panel, the dock and their words stand out on a wallpaper.

Usage: looks.py <folder of screenshots>, named <dark|light>-<wallpaper>
       looks.py --self-test

On each picture: the contrast of the edge of the panel and of the dock with
the wallpaper around them, and that of the panel's words with the lightest
or darkest place behind them.
"""
import sys
from pathlib import Path

from PIL import Image

EDGE, WORDS = 1.15, 4.5
# The panel and the dock on a screen of 1920 x 1080, with room for what they
# show to change: columns, their rows, and the rows of the wallpaper beside
BARS = {"panel": (range(700, 1220), range(8, 40), range(48, 72)),
        "dock": (range(780, 1140), range(1010, 1070), range(976, 1000))}
# The clock, in the middle of the panel
CLOCK = range(880, 1040)


def light(color):
    """The relative luminance of a color (WCAG 2.2)"""
    parts = [value / 255 for value in color[:3]]
    parts = [part / 12.92 if part <= 0.04045 else ((part + 0.055) / 1.055) ** 2.4 for part in parts]
    return 0.2126 * parts[0] + 0.7152 * parts[1] + 0.0722 * parts[2]


def contrast(one, other):
    return (max(one, other) + 0.05) / (min(one, other) + 0.05)


def middle(values):
    return sorted(values)[len(values) // 2]


def measure(picture):
    """The contrast of each edge, and that of the words at their worst spot"""
    pixels = picture.convert("RGB").load()
    found = {}
    for bar, (columns, rows, beside) in BARS.items():
        # (in a column, the glass has more rows than the words or the icons)
        glass = [middle([light(pixels[x, y]) for y in rows]) for x in columns]
        around = [light(pixels[x, y]) for x in columns for y in beside]
        found[bar] = contrast(middle(glass), sum(around) / len(around))
        if bar == "panel":
            clock = [light(pixels[x, y]) for x in CLOCK for y in rows]
            words = max(clock) if max(clock) - middle(glass) > middle(glass) - min(clock) else min(clock)
            found["words"] = min(contrast(words, behind) for behind in glass)
    return found


def self_test():
    def screen(wallpaper, glass, words):
        picture = Image.new("RGB", (1920, 1080), wallpaper)
        picture.paste(glass, (652, 4, 1266, 43))
        picture.paste(glass, (739, 1004, 1179, 1075))
        picture.paste(words, (900, 16, 1020, 30))
        return measure(picture)
    good = screen((40, 60, 110), (20, 28, 42), (240, 240, 240))
    assert good["panel"] > EDGE and good["dock"] > EDGE and good["words"] > WORDS, good
    assert screen((20, 28, 42), (22, 30, 44), (240, 240, 240))["dock"] < EDGE
    assert screen((40, 60, 110), (150, 160, 170), (240, 240, 240))["words"] < WORDS
    print("looks.py: self-test OK")


def main():
    if sys.argv[1:] == ["--self-test"]:
        return self_test()
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    pictures = sorted(path for path in Path(sys.argv[1]).iterdir() if path.name.startswith(("dark-", "light-")))
    if not pictures:
        sys.exit("no picture")
    low = False
    for path in pictures:
        found = measure(Image.open(path))
        wrong = [name for name, value in found.items() if value < (WORDS if name == "words" else EDGE)]
        low |= bool(wrong)
        print(f"{path.stem}: " + ", ".join(f"{name} {value:.2f}" for name, value in found.items())
              + (f": too low: {', '.join(wrong)}" if wrong else ""))
    return sys.exit(low)


if __name__ == "__main__":
    main()
