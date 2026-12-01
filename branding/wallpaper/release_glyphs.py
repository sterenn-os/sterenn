#!/usr/bin/env python3
"""Write release-glyphs.json: the outlines of every release name of
build_files/release-names ("Polaris"...) in Manrope Regular (weight 400), for
the release wallpapers' corner (release.py), where the name follows
"Sterenn OS" (logo/glyphs.json, SemiBold). Same units and layout as
logo/glyphs.py: the font's (2000 per em), y down, the baseline at 0, the
first letter's left edge at 0, a slightly tighter tracking. "space" is the
gap from the ink of the "S" that ends "Sterenn OS" to the next word's pen
position (the S's right side bearing and a SemiBold space), "lead" the left
side bearing of each name's first letter: together, the usual word gap.

Needs fontTools and Manrope's variable font from Google Fonts:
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
