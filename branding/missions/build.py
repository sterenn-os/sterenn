#!/usr/bin/python3
# /// script
# requires-python = ">=3.12"
# dependencies = ["pillow==13.0.0"]
# ///
"""The two pictures of the explorer's missions (build_files/first_steps,
missions_checks.rs): a ringed planet to rename and put in a folder, and a
comet to rescue from the trash. Drawn on the night of the release
wallpapers, 256 x 256, with no metadata: the window knows them by their
content, so redrawing them only changes which files it recognizes.

Written to build_files/first_steps/res/missions. Run from the repository
root: python3 branding/missions/build.py (needs Pillow).
"""

import math
import pathlib

from PIL import Image, ImageDraw, ImageFilter

OUT = pathlib.Path("build_files/first_steps/res/missions")
SIZE = 256
# Drawn four times bigger, then made smaller: smooth edges
SCALE = 4
NIGHT = [(0.0, (0x08, 0x0F, 0x2A)), (0.7, (0x10, 0x1D, 0x48)), (1.0, (0x1B, 0x2F, 0x68))]
# A few stars, the same in both pictures (x, y, radius)
STARS = [(30, 40, 1.4), (210, 28, 1.1), (232, 120, 1.6), (48, 200, 1.2), (150, 230, 1.0),
         (96, 22, 0.9), (20, 128, 0.9), (236, 214, 1.3), (120, 70, 0.8), (186, 176, 0.8)]


def night():
    big = SIZE * SCALE
    picture = Image.new("RGB", (big, big))
    draw = ImageDraw.Draw(picture)
    for y in range(big):
        at = y / (big - 1)
        for (a, low), (b, high) in zip(NIGHT, NIGHT[1:]):
            if a <= at <= b:
                t = (at - a) / (b - a)
                color = tuple(round(lo + (hi - lo) * t) for lo, hi in zip(low, high))
                draw.line([(0, y), (big, y)], fill=color)
                break
    for x, y, r in STARS:
        r *= SCALE
        draw.ellipse([x * SCALE - r, y * SCALE - r, x * SCALE + r, y * SCALE + r],
                     fill=(236, 242, 255))
    return picture


def ellipse(draw, cx, cy, rx, ry, **style):
    s = SCALE
    draw.ellipse([(cx - rx) * s, (cy - ry) * s, (cx + rx) * s, (cy + ry) * s], **style)


def planet():
    picture = night().convert("RGBA")
    s = SCALE
    big = SIZE * s
    cx, cy, r = 128, 130, 58

    def ring(front):
        layer = Image.new("RGBA", (big, big))
        draw = ImageDraw.Draw(layer)
        for rx, ry, width, color in [(112, 30, 7, (226, 204, 160, 255)),
                                     (96, 25, 5, (196, 168, 122, 255))]:
            ellipse(draw, cx, cy, rx, ry, outline=color, width=width * s)
        layer = layer.rotate(-18, center=(cx * s, cy * s), resample=Image.BICUBIC)
        # The front half of the rings is over the planet, the back under it
        mask = Image.new("L", (big, big), 0)
        ImageDraw.Draw(mask).rectangle([0, cy * s if front else 0, big, big if front else cy * s],
                                       fill=255)
        mask = mask.rotate(-18, center=(cx * s, cy * s))
        return layer, mask

    back, back_mask = ring(False)
    picture.paste(back, (0, 0), Image.composite(back, Image.new("RGBA", (big, big)), back_mask))
    body = Image.new("RGBA", (big, big))
    draw = ImageDraw.Draw(body)
    ellipse(draw, cx, cy, r, r, fill=(232, 196, 128, 255))
    # Bands, cut to the disc
    bands = Image.new("RGBA", (big, big))
    bdraw = ImageDraw.Draw(bands)
    for y, height, color in [(-34, 9, (214, 168, 98)), (-12, 7, (196, 146, 84)),
                             (8, 11, (216, 172, 104)), (30, 6, (190, 140, 80))]:
        bdraw.rectangle([0, (cy + y) * s, big, (cy + y + height) * s], fill=color + (255,))
    bands = bands.rotate(-18, center=(cx * s, cy * s), resample=Image.BICUBIC)
    disc = Image.new("L", (big, big), 0)
    ellipse(ImageDraw.Draw(disc), cx, cy, r, r, fill=255)
    body.paste(bands, (0, 0), Image.composite(bands, Image.new("RGBA", (big, big)), disc))
    # Night side: the lower right in shadow
    shadow = Image.new("L", (big, big), 0)
    ellipse(ImageDraw.Draw(shadow), cx - 18, cy - 18, r + 14, r + 14, fill=255)
    dark = Image.eval(shadow, lambda v: 255 - v).filter(ImageFilter.GaussianBlur(10 * s))
    dark = Image.composite(dark, Image.new("L", (big, big), 0), disc)
    dark = dark.point(lambda v: v * 0.55)
    body = Image.composite(Image.new("RGBA", (big, big), (16, 22, 56, 255)), body, dark)
    picture.alpha_composite(Image.composite(body, Image.new("RGBA", (big, big)), disc))
    front, front_mask = ring(True)
    picture.paste(front, (0, 0), Image.composite(front, Image.new("RGBA", (big, big)), front_mask))
    return picture.convert("RGB").resize((SIZE, SIZE), Image.LANCZOS)


def comet():
    picture = night().convert("RGBA")
    s = SCALE
    big = SIZE * s
    head = (176, 84)
    # The tail: a soft fan away from the Sun, towards the lower left
    tail = Image.new("RGBA", (big, big))
    draw = ImageDraw.Draw(tail)
    angle = math.radians(222)
    for n in range(60, 0, -1):
        t = n / 60
        length = 170 * t
        width = 4 + 30 * t
        x = head[0] + math.cos(angle) * length
        y = head[1] - math.sin(angle) * length
        alpha = round(150 * (1 - t) ** 1.4)
        ellipse(draw, x, y, width, width, fill=(150, 196, 255, alpha))
    tail = tail.filter(ImageFilter.GaussianBlur(6 * s))
    picture.alpha_composite(tail)
    glow = Image.new("RGBA", (big, big))
    ellipse(ImageDraw.Draw(glow), *head, 22, 22, fill=(170, 210, 255, 150))
    picture.alpha_composite(glow.filter(ImageFilter.GaussianBlur(8 * s)))
    core = Image.new("RGBA", (big, big))
    ellipse(ImageDraw.Draw(core), *head, 9, 9, fill=(245, 250, 255, 255))
    picture.alpha_composite(core)
    return picture.convert("RGB").resize((SIZE, SIZE), Image.LANCZOS)


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    for name, draw in [("mystery-planet", planet), ("comet", comet)]:
        # (no metadata: a PNG of pixels only)
        draw().save(OUT / f"{name}.png", optimize=True)
        print(OUT / f"{name}.png")


if __name__ == "__main__":
    main()
