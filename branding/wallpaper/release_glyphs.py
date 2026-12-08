#!/usr/bin/env python3
# /// script
# requires-python = ">=3.12"
# dependencies = ["fonttools==4.69.1"]
# ///
"""Write release-glyphs.json: the outlines of every release name of
build_files/release-names in Manrope Regular, for the release wallpapers'
corner (release.py), after "Sterenn OS" (logo/glyphs.json, SemiBold).
Same units and layout as logo/glyphs.py (2000 per em, y down, baseline and
first letter's left edge at 0, a slightly tighter tracking). "space" (from
the ink of the last "S" to the next pen position) and "lead" (the name's
first left side bearing) make the usual word gap together.

Usage (needs fontTools and Manrope's variable font from Google Fonts):
  curl -fsSLo Manrope.ttf 'https://raw.githubusercontent.com/google/fonts/main/ofl/manrope/Manrope%5Bwght%5D.ttf'
  python3 release_glyphs.py Manrope.ttf
"""
import json
import sys
from pathlib import Path

from fontTools.pens.boundsPen import BoundsPen
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont

HERE = Path(__file__).resolve().parent
NAMES = [line.split()[1] for line in (HERE / "../../build_files/release-names").read_text().splitlines()
         if line[:1].isdigit()]
TRACKING_EM = -0.01  # as logo/glyphs.py


def font(weight):
    return instantiateVariableFont(TTFont(sys.argv[1]), {"wght": weight})


def outline(f, word):
    glyphs, cmap, hmtx = f.getGlyphSet(), f.getBestCmap(), f["hmtx"]
    tracking = TRACKING_EM * f["head"].unitsPerEm

    def bounds(name):
        pen = BoundsPen(glyphs)
        glyphs[name].draw(pen)
        return pen.bounds

    first = bounds(cmap[ord(word[0])])[0]
    pen = SVGPathPen(glyphs, ntos=lambda v: f"{round(v, 1):g}")
    x = -first
    for letter in word:
        name = cmap[ord(letter)]
        glyphs[name].draw(TransformPen(pen, (1, 0, 0, -1, x, 0)))
        x += hmtx[name][0] + tracking
    last = cmap[ord(word[-1])]
    x -= hmtx[last][0] + tracking
    return {"d": pen.getCommands(), "width": round(x + bounds(last)[2], 1), "lead": first}


def space(f):
    glyphs, cmap, hmtx = f.getGlyphSet(), f.getBestCmap(), f["hmtx"]
    pen = BoundsPen(glyphs)
    glyphs[cmap[ord("S")]].draw(pen)
    tracking = TRACKING_EM * f["head"].unitsPerEm
    return round(hmtx[cmap[ord("S")]][0] - pen.bounds[2] + hmtx[cmap[ord(" ")]][0] + 2 * tracking, 1)


regular, semibold = font(400), font(600)
(HERE / "release-glyphs.json").write_text(json.dumps(
    {"space": space(semibold), "names": {name: outline(regular, name) for name in NAMES}},
    separators=(",", ":")))
