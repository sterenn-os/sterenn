#!/usr/bin/env python3
# /// script
# requires-python = ">=3.12"
# dependencies = ["fonttools==4.69.1"]
# ///
"""Write glyphs.json: the outlines of the wordmark "sterenn" and of the full
name "Sterenn OS" (the wallpaper and the boot screen), in Manrope SemiBold
(weight 600), each word as one SVG path laid out with the font's own spacing
and a slightly tighter tracking. Units are the font's (2000 per em), y down,
the baseline at 0 and the first letter's left edge at 0. Each word also
records its width and the height of the "l" (its ascender), which build.py
uses to size the letters.

Needs fontTools and Manrope's variable font from Google Fonts:
  curl -fsSLo Manrope.ttf 'https://raw.githubusercontent.com/google/fonts/main/ofl/manrope/Manrope%5Bwght%5D.ttf'
  python3 glyphs.py Manrope.ttf
"""
import json
import sys
from pathlib import Path

from fontTools.pens.boundsPen import BoundsPen
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont

WORDS = ("sterenn", "Sterenn OS")
WEIGHT = 600
TRACKING_EM = -0.01  # added after each letter, in em

font = instantiateVariableFont(TTFont(sys.argv[1]), {"wght": WEIGHT})
glyphs, cmap, hmtx = font.getGlyphSet(), font.getBestCmap(), font["hmtx"]
TRACKING = TRACKING_EM * font["head"].unitsPerEm


def bounds(name):
    pen = BoundsPen(glyphs)
    glyphs[name].draw(pen)
    return pen.bounds


def outline(word):
    first = bounds(cmap[ord(word[0])])[0]
    pen = SVGPathPen(glyphs, ntos=lambda v: f"{round(v, 1):g}")
    x = -first
    for letter in word:
        name = cmap[ord(letter)]
        glyphs[name].draw(TransformPen(pen, (1, 0, 0, -1, x, 0)))
        x += hmtx[name][0] + TRACKING
    # the ink's right edge: the last letter's advance does not count
    last = cmap[ord(word[-1])]
    x -= hmtx[last][0] + TRACKING
    width = x + bounds(last)[2]
    return {"d": pen.getCommands(), "width": round(width, 1),
            "ascender": bounds(cmap[ord("l")])[3]}


(Path(__file__).parent / "glyphs.json").write_text(
    json.dumps({word: outline(word) for word in WORDS}, separators=(",", ":")))
