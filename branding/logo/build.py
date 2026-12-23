#!/usr/bin/env python3
"""Generate the Sterenn OS logo SVGs.

The mark, "sky layers", is drawn by mark.py. The wordmark uses Manrope
SemiBold outlines (glyphs.json, written by glyphs.py), so the SVGs need no
font at runtime.
Usage: python3 build.py  (writes the SVGs next to this script and the
installed copies of the mark, and the PNGs when rsvg-convert is there)
"""
import json
import re
import shutil
import subprocess
from pathlib import Path

import mark

HERE = Path(__file__).resolve().parent
SHARE = HERE.parents[1] / "system_files/usr/share"
WORDS = json.loads((HERE / "glyphs.json").read_text())
# Letters sized so that the "l" is 54 units high, like the mark's 92 unit
# disc beside them. The baseline sits at y 73, so the letters span y 19 to 73
# (wallpaper/logo_mark.py and plymouth/render.js rely on this layout, and on
# the text starting at x 118)
ASCENDER, BASELINE, TEXT_X = 54.0, 73.0, 118


def svg(viewbox, body, title="Sterenn OS"):
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{viewbox}">'
            f"<title>{title}</title>{body}</svg>\n")


def horizontal(fill, colors, word="sterenn"):
    """The mark, then the word, in a box 100 units high."""
    letters = WORDS[word]
    scale = ASCENDER / letters["ascender"]
    body = (f'<g transform="translate(50 50)">{mark.svg(colors)}</g>'
            f'<g transform="translate({TEXT_X} {BASELINE:g}) scale({scale:.6f})">'
            f'<path fill="{fill}" d="{letters["d"]}"/></g>')
    return svg(f"0 0 {TEXT_X + letters['width'] * scale + 6:.1f} 100", body)


def name(fill, word="Sterenn OS"):
    """The word alone, in a box that fits its letters (the overshoot of the
    round ones included), for a page that sets it beside its own mark."""
    letters = WORDS[word]
    scale = ASCENDER / letters["ascender"]
    # The letters' extent: every point of the outline, control points
    # included (absolute M, L, Q, H and V commands)
    xs, ys, x, y = [], [], 0.0, 0.0
    for command, args in re.findall(r"([MLQHVZ])([^MLQHVZ]*)", letters["d"]):
        numbers = [float(n) for n in re.findall(r"-?[\d.]+", args)]
        if command == "H":
            xs += numbers
            x = numbers[-1]
        elif command == "V":
            ys += numbers
            y = numbers[-1]
        elif numbers:
            xs += numbers[0::2]
            ys += numbers[1::2]
            x, y = numbers[-2], numbers[-1]
        ys.append(y)
        xs.append(x)
    left, top = min(xs) * scale, min(ys) * scale
    width, height = (max(xs) - min(xs)) * scale, (max(ys) - min(ys)) * scale
    return svg(f"{left:.2f} {top:.2f} {width:.2f} {height:.2f}",
               f'<path fill="{fill}" transform="scale({scale:.6f})" d="{letters["d"]}"/>',
               word)


def favicon():
    """The mark for browser tabs: in the colors for light backgrounds when
    the browser is light, where the palest blue would fade away."""
    style = "".join(f".b{i}{{fill:{c}}}" for i, c in enumerate(mark.COLORS_LIGHT))
    paths = "".join(f'<path class="b{i}" d="{d}" fill="{c}"/>'
                    for i, (d, c) in enumerate(zip(mark.paths(), mark.COLORS)))
    return svg("-50 -50 100 100",
               f"<style>@media (prefers-color-scheme: light){{{style}}}</style>{paths}")


# The mark, also installed as the sterenn-logo icon (os-release's LOGO, the
# first steps tour)
for path in (HERE, SHARE / "icons/hicolor/scalable/apps", SHARE / "pixmaps"):
    (path / "sterenn-logo.svg").write_text(svg("-50 -50 100 100", mark.svg()))
# One-color mark for symbolic uses (the Sterenn OS group of the App Library),
# with wider gaps. The desktop recolors symbolic icons, #bebebe is only the
# convention
for path in (HERE, SHARE / "icons/hicolor/symbolic/apps"):
    (path / "sterenn-logo-symbolic.svg").write_text(
        svg("-50 -50 100 100", mark.svg("#bebebe", mark.GAP_SMALL)))
(HERE / "sterenn-logo-horizontal-dark.svg").write_text(horizontal("#e6f3ff", mark.COLORS))
(HERE / "sterenn-logo-horizontal-light.svg").write_text(horizontal("#0b2a8a", mark.COLORS_LIGHT))
# Mark + "Sterenn OS", for the default wallpaper and the boot screen
(HERE / "sterenn-os-logo-horizontal-dark.svg").write_text(
    horizontal("#e6f3ff", mark.COLORS, "Sterenn OS"))
# For the website: "Sterenn OS" alone, beside the mark in the header and the
# footer, and the mark as the pages' icon
(HERE / "sterenn-os-name-dark.svg").write_text(name("#e6f3ff"))
(HERE / "sterenn-favicon.svg").write_text(favicon())
# The mark as a 512 px PNG (Artifact Hub, image-template.env), and the
# "Sterenn OS" logo 200 px high for the website's link previews (og:image)
if shutil.which("rsvg-convert"):
    subprocess.run(["rsvg-convert", "-w", "512", "-h", "512", str(HERE / "sterenn-logo.svg"),
                    "-o", str(HERE / "sterenn-logo.png")], check=True)
    subprocess.run(["rsvg-convert", "-h", "200", str(HERE / "sterenn-os-logo-horizontal-dark.svg"),
                    "-o", str(HERE.parents[1] / "website/og-logo.png")], check=True)
    # Sterenn OS's logo over the pictures of Fedora's logo package that
    # programs ask for by name (the installer among them): the mark, or the
    # word for a light page (fedora-logo...) or a dark one (white, gdm)
    pixmaps = HERE.parents[1] / "system_files/usr/share/pixmaps"
    for target, source, height in (
            ("fedora-logo-icon.png", "sterenn-logo.svg", 256),
            ("fedora-logo-sprite.png", "sterenn-logo.svg", 256),
            ("fedora-logo.png", "sterenn-logo-horizontal-light.svg", 128),
            ("fedora_logo_med.png", "sterenn-logo-horizontal-light.svg", 96),
            ("fedora-logo-small.png", "sterenn-logo-horizontal-light.svg", 48),
            ("fedora_whitelogo_med.png", "sterenn-logo-horizontal-dark.svg", 96),
            ("fedora-gdm-logo.png", "sterenn-logo-horizontal-dark.svg", 64),
            ("system-logo-white.png", "sterenn-logo-horizontal-dark.svg", 128)):
        subprocess.run(["rsvg-convert", "-h", str(height), str(HERE / source),
                        "-o", str(pixmaps / target)], check=True)
    # The Downloads extension wears the mark. The Chrome Web Store wants
    # 96 px of picture with 16 px around it in the 128 px icon. Its button
    # in the browser's toolbar (16 and 32 px) fills its square, as the
    # other buttons there do.
    extension = HERE.parents[1] / "build_files/downloads_extension/icons"
    for size, margin in ((16, 0), (32, 0), (48, 0), (96, 0), (128, 16)):
        side = str(size - 2 * margin)
        subprocess.run(["rsvg-convert", "-w", side, "-h", side, "--page-width", str(size),
                        "--page-height", str(size), "--left", str(margin), "--top", str(margin),
                        str(HERE / "sterenn-logo.svg"), "-o", str(extension / f"{size}.png")],
                       check=True)
