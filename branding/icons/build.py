#!/usr/bin/env python3
"""Generate the Sterenn OS icons drawn on top of Tela circle.

- places: folders (in the logo blues, with a white symbol), home, desktop,
  network and trash.
- mimetypes: common file types (a light page in the color of its type).
- apps: the COSMIC dock buttons, our launchers and tours, the apps that
  Tela has no icon for (OFFERED) and Mozilla's logos at the size of the
  disks, so that the app lists look alike. Control Center wears the logo mark.
- actions: the power menu's suspend and restart icons, like Tela's shutdown.

The icon theme (build_files/icon_theme/compose.py) puts them in front of
Tela; every other icon still comes from Tela.
Usage: python3 build.py  (rewrites build_files/icon_theme/layer/)
       python3 build.py --check  (the launchers' files match this script and
       keep the fullness rule: needs rsvg-convert and python3 with pillow)
"""
import math
import os
import re
import shutil
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "logo"))
import mark  # noqa: E402

REPO = HERE.parent.parent
LAYER = REPO / "build_files" / "icon_theme" / "layer"
APPS = REPO / "iso_files" / "welcome"
HICOLOR_APPS = REPO / "system_files/usr/share/icons/hicolor/scalable/apps"
SKY_DIR = REPO / "build_files/first_steps/sky"

def stroke(d, width=2.2):
    return (f'<path d="{d}" fill="none" stroke="currentColor" stroke-width="{width}" '
            'stroke-linecap="round" stroke-linejoin="round"/>')


def fill(d):
    return f'<path d="{d}" fill="currentColor"/>'


def dot(x, y, r):
    return fill(f"M{x - r} {y}a{r} {r} 0 1 0 {2 * r} 0a{r} {r} 0 1 0 {-2 * r} 0")


# Symbols drawn in a 24x24 box centered on 0,0, in currentColor
GLYPHS = {
    "documents": stroke("M-6 -9h8l4 4v14h-12z") + stroke("M-3 -1h6M-3 3h6M-3 7h4", 1.8),
    "download": stroke("M0 -9v13M-6 -2l6 6 6-6") + stroke("M-8 9h16"),
    "music": stroke("M-3 6v-13l10 -3v13") + dot(-3, 6, 3.6) + dot(7, 3, 3.6),
    "pictures": stroke("M-9 -7h18v14h-18z") + stroke("M-9 5l6-6 5 5 3-3 4 4", 2) + dot(4, -3.5, 2.2),
    "videos": stroke("M-9 -7h18v14h-18z") + fill("M-2.5 -4v8l7 -4z"),
    "desktop": stroke("M-10 -8h20v13h-20z") + stroke("M-4 9h8M0 5v4"),
    "home": stroke("M-9 0l9-8 9 8M-6 -2v10h12v-10") + fill("M-2 8v-5h4v5z"),
    "templates": stroke("M-8 -9h16v18h-16z") + stroke("M-4 -4h8M-4 0h8M-4 4h4", 1.8),
    "publicshare": dot(-6, 0, 3) + dot(6, -6, 3) + dot(6, 6, 3) + stroke("M-6 0l12-6M-6 0l12 6", 2),
    # A gamepad
    "games": stroke("M-6.5 -6h13a5 5 0 0 1 4.9 4.1l1.3 7.2a3 3 0 0 1-5.1 2.6L4.5 4.5h-9l-3.1 3.4"
                    "a3 3 0 0 1-5.1-2.6l1.3-7.2A5 5 0 0 1-6.5 -6z", 2.1)
    + stroke("M-6 -2.5v5M-8.5 0h5", 2) + dot(5, -2, 1.5) + dot(7.6, 0.8, 1.5),
    # A grown-up and a child: the Family folder shared by the accounts
    "family": stroke("M-3.5 -4.2a3.3 3.3 0 1 0 0.01 0zM-10.5 9a7 7 0 0 1 14 0")
    + stroke("M7.2 -0.4a2.4 2.4 0 1 0 0.01 0zM3.6 9a3.6 3.6 0 0 1 7.2 0"),
    "network": stroke("M0 -9a9 9 0 1 0 0.01 0z")
    + stroke("M-9 0h18M0 -9c-4 4-4 14 0 18M0 -9c4 4 4 14 0 18", 1.8),
    "recent": stroke("M0 -9a9 9 0 1 0 0.01 0z") + stroke("M0 -5v5l4 3"),
    "trash": stroke("M-9 -6h18M-3 -6v-3h6v3M-7 -6l1.5 15h11l1.5-15") + stroke("M-2 -1v6M2 -1v6", 1.8),
    "trash-full": stroke("M-9 -4h18M-7 -4l1.5 13h11l1.5-13") + stroke("M-5 -7l3-4 3 3 3-3 3 4", 1.8)
    + stroke("M-2 1v4M2 1v4", 1.8),
    "text": stroke("M-6 -6h12M-6 -2h12M-6 2h12M-6 6h7", 2),
    "document": fill("M-7 -8h14v4h-14z") + stroke("M-6 1h12M-6 5h12M-6 9h8", 1.8),
    "spreadsheet": stroke("M-7 -7h14v15h-14zM-7 -2h14M-7 3h14M-1 -7v15", 1.8),
    "presentation": stroke("M-8 -7h16v11h-16z", 2) + stroke("M0 4v5M-4 9h8", 2)
    + fill("M-4 1v-4h2.5v4zM-0.5 1v-6h2.5v6zM3 1v-2.5h2.5v2.5z"),
    "pdf": stroke("M-7 7c3-1 6-6 7-12c0-3-2-3-2 0c0 3 3 9 9 10c2 0 2-2 0-2c-5 0-11 3-14 6c-1 1 0 2 1 1", 1.9),
    "image": stroke("M-9 7l6-7 4 4 3-3 5 6z", 2) + dot(4, -5, 2.6),
    "audio": stroke("M-3 6v-13l9 -2.5v13") + dot(-3, 6, 3.4) + dot(6, 3.5, 3.4),
    "video": fill("M-5 -8v16l13-8z"),
    "archive": fill("M-3 -11h3v2.5h-3zM0 -8.5h3v2.5h-3zM-3 -6h3v2.5h-3zM0 -3.5h3v2.5h-3z")
    + stroke("M-3.5 1h7v8h-7zM-3.5 5h7", 2),
    "script": stroke("M-7 -5l5 5-5 5M1 6h7", 2.4),
    "code": stroke("M-4 -6l-6 6 6 6M4 -6l6 6-6 6M2 -9l-4 18", 2.2),
    "font": stroke("M-8 9l8-18 8 18M-4.5 2h9", 2.4),
    "disc": stroke("M0 -9a9 9 0 1 0 0.01 0z") + dot(0, 0, 2.5),
    "package": stroke("M0 -9l8 4v10l-8 4-8-4v-10zM-8 -5l8 4 8-4M0 -1v10", 2),
    "unknown": stroke("M-4 -4a4 4 0 1 1 6 3.5c-1.5 1-2 2-2 3.5", 2.4) + dot(0, 8, 1.6),
}


def svg(body, defs=""):
    return ('<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64" viewBox="0 0 64 64">'
            f"<defs>{defs}</defs>{body}</svg>\n")


def glyph(name, x, y, scale, color):
    if not name:
        return ""
    return f'<g color="{color}" transform="translate({x} {y}) scale({scale})">{GLYPHS[name]}</g>'


# --- Folders -----------------------------------------------------------------

FOLDER_DEFS = (
    '<linearGradient id="back" x1="0" y1="0" x2="0" y2="1">'
    '<stop offset="0" stop-color="#3a74ea"/><stop offset="1" stop-color="#2556c8"/></linearGradient>'
    '<linearGradient id="front" x1=".15" y1="0" x2=".85" y2="1">'
    '<stop offset="0" stop-color="#78aeff"/><stop offset=".55" stop-color="#4f8dff"/>'
    '<stop offset="1" stop-color="#2f6bff"/></linearGradient>'
)
# The back panel and its tab, every corner rounded
FOLDER_BACK = ("M9 9h13.2a3 3 0 0 1 2.4 1.2l2.4 3.1a3 3 0 0 0 2.4 1.2H55a4 4 0 0 1 4 4V52"
               "a4 4 0 0 1-4 4H9a4 4 0 0 1-4-4V13a4 4 0 0 1 4-4z")
# The front panel of an open folder, tilted towards the viewer: wider at the top
FOLDER_FRONT_OPEN = ("M6.2 25h51.6a2.6 2.6 0 0 1 2.6 2.9l-1.5 24.4a4 4 0 0 1-4 3.7H9.1"
                     "a4 4 0 0 1-4-3.7L3.6 27.9A2.6 2.6 0 0 1 6.2 25z")


def folder(name, open_=False):
    """A whole folder: the back panel with its tab, a sheet of paper, the
    lighter front panel with the white symbol.

    Nothing is cut: an earlier round version clipped the folder to a disk,
    which cut the tab in half and left a straight band across the top, so
    the folders looked unfinished. It spans 54 px, like the disk of Tela
    circle's icons.
    """
    if open_:
        paper = '<rect x="9" y="15" width="46" height="14" rx="2" fill="#eaf2ff"/>'
        front = f'<path d="{FOLDER_FRONT_OPEN}" fill="url(#front)"/>'
        top, left, right, middle = 25.0, 6.6, 57.4, 40.5
    else:
        paper = '<rect x="9" y="16.5" width="46" height="14" rx="2" fill="#eaf2ff"/>'
        front = '<rect x="5" y="21" width="54" height="35" rx="4" fill="url(#front)"/>'
        top, left, right, middle = 21.0, 9.0, 55.0, 38.5
    body = (
        f'<path d="{FOLDER_BACK}" fill="url(#back)"/>'
        + paper
        + front
        # A light edge along the top of the front panel
        + f'<path d="M{left} {top + 0.6}H{right}" stroke="#d6e8ff" stroke-width="1.2" '
        'stroke-linecap="round" opacity=".85"/>'
        + glyph(name, 32, middle, 1.05, "#ffffff")
    )
    return svg(body, FOLDER_DEFS)


# Tela's file names: the icon theme also takes every Tela alias of them.
PLACES = {
    "default-folder": None,
    "default-folder-open": "open",
    "default-folder-documents": "documents",
    "default-folder-download": "download",
    "default-folder-music": "music",
    "default-folder-pictures": "pictures",
    "default-folder-video": "videos",
    "default-folder-templates": "templates",
    "default-folder-publicshare": "publicshare",
    "default-folder-games": "games",
    # Tela has no icon for the Projects folder (xdg-user-dirs): our own name,
    # which COSMIC Files asks for (build_files/filemanager/patch.py)
    "folder-projects": "code",
    # The Family folder (/var/home/Family): our own name too
    "folder-family": "family",
    "default-folder-recent": "recent",
    "default-user-desktop": "desktop",
    "default-user-home": "home",
    "default-network": "network",
    "user-trash": "trash",
    "user-trash-full": "trash-full",
}

# --- File types --------------------------------------------------------------

# Symbol -> (color, Tela names). The first name gets the file, the others are
# links to it. Tela's own aliases of all of them follow (compose.py).
MIMETYPES = {
    "text": ("#4f8dff", ["text-x-generic", "text-markdown", "text-x-readme", "text-richtext"]),
    "document": ("#4f8dff", ["x-office-document", "libreoffice-oasis-text", "application-vnd.ms-word",
                             "application-msword-template",
                             "application-vnd.oasis.opendocument.text-template"]),
    "spreadsheet": ("#3fbf7f", ["x-office-spreadsheet", "libreoffice-oasis-spreadsheet",
                                "application-vnd.ms-excel",
                                "application-vnd.oasis.opendocument.spreadsheet-template"]),
    "presentation": ("#ff8a4c", ["x-office-presentation", "libreoffice-oasis-presentation",
                                 "application-vnd.ms-powerpoint",
                                 "application-vnd.oasis.opendocument.presentation-template"]),
    "pdf": ("#ff5d6c", ["application-pdf"]),
    "image": ("#2ec4c4", ["image-x-generic"]),
    "audio": ("#ff6fb0", ["audio-x-generic"]),
    "video": ("#a873ff", ["video-x-generic"]),
    "archive": ("#f0a83a", ["package-x-generic", "application-x-archive", "application-x-zip",
                            "application-x-tar", "application-x-compressed-tar",
                            "application-x-bzip-compressed-tar", "application-x-lzma-compressed-tar",
                            "application-x-gzip", "application-x-bzip", "application-x-rar"]),
    "script": ("#8ea6d8", ["text-x-script", "application-x-shellscript", "application-x-executable"]),
    "code": ("#5fc8ff", ["text-html", "text-xml", "application-json", "application-x-yaml", "text-css"]),
    "font": ("#8ea6d8", ["font-x-generic"]),
    "disc": ("#4f8dff", ["application-x-cd-image", "application-x-iso9660-image"]),
    "package": ("#4f8dff", ["application-x-rpm", "application-vnd.flatpak.ref", "application-vnd.flatpak",
                            "application-vnd.appimage"]),
    "unknown": ("#8a94ad", ["unknown", "application-octet-stream"]),
}

PAGE = "M14 5H42L54 17V55A4 4 0 0 1 50 59H14A4 4 0 0 1 10 55V9A4 4 0 0 1 14 5z"
PAGE_DEFS = ('<linearGradient id="page" x1="0" y1="0" x2="0" y2="1">'
             '<stop offset="0" stop-color="#f7faff"/><stop offset="1" stop-color="#e3ebfa"/></linearGradient>')


def page(name, color):
    """A light page with a folded corner in the color of the file type."""
    body = (f'<path d="{PAGE}" fill="url(#page)" stroke="#b9c6e2" stroke-width="1"/>'
            f'<path d="M42 5V13A4 4 0 0 0 46 17H54z" fill="{color}"/>'
            + glyph(name, 32, 34, 1.05, color))
    return svg(body, PAGE_DEFS)


# --- Applications ------------------------------------------------------------

# --- COSMIC dock buttons ------------------------------------------------------

# Drawn like Tela circle's application icons: a disk in the accent, white
# symbols, the less important parts in translucent white.
# The disk darkens slightly towards the bottom, as Tela's lower half does, but
# in the disk's own fill: a shape laid over the disk would add a second
# anti-aliased edge (a darker rim) and a seam across the middle.
def shaded(color, amount=0.1):
    rgb = [int(color[i:i + 2], 16) for i in (1, 3, 5)]
    return "#" + "".join(f"{round(c * (1 - amount)):02x}" for c in rgb)


def disk(color, r=27):
    defs = ('<linearGradient id="disk-fill" x1="0" y1="0" x2="0" y2="1">'
            f'<stop offset=".5" stop-color="{color}"/><stop offset="1" stop-color="{shaded(color)}"/>'
            '</linearGradient>')
    return defs, f'<circle cx="32" cy="32" r="{r}" fill="url(#disk-fill)"/>'


SETTINGS_COLOR = "#5f6b86"

# Tela's symbolic gray (the apps recolor symbolic icons)
SYMBOLIC_COLOR = "#565656"


def tela_app(body, color="#4f8dff"):
    defs, circle = disk(color)
    return svg(circle + body, defs)


def emblem(cx, cy, r, color):
    """The logo mark in one color (with the wider gaps of one-color marks),
    centered on (cx, cy) with radius r."""
    return (f'<g transform="translate({cx} {cy}) scale({r / mark.R:.4f})">'
            + mark.svg(color, mark.GAP_SMALL) + "</g>")


def tile(x, y, size, opacity=None, radius=1.6):
    alpha = f' opacity="{opacity}"' if opacity else ""
    return f'<rect x="{x}" y="{y}" width="{size}" height="{size}" rx="{radius}" fill="#fff"{alpha}/>'


# The app library: a grid of applications
APPLICATIONS = tela_app("".join(
    tile(18 + col * 10, 18 + row * 10, 8, None if (row, col) == (1, 1) else ".75")
    for row in range(3) for col in range(3)
))
# Workspaces: two windows, one behind the other
WORKSPACES = tela_app(
    '<rect x="15" y="17" width="23" height="17" rx="2" fill="#fff" opacity=".45"/>'
    '<rect x="26" y="28" width="23" height="19" rx="2" fill="#fff"/>'
    '<path d="M28 28h19a2 2 0 0 1 2 2v2H26v-2a2 2 0 0 1 2-2z" fill="#2f6bff"/>'
)
# The launcher: search over applications
LAUNCHER = tela_app(
    tile(16, 16, 9, ".45") + tile(16, 27, 9, ".45") + tile(27, 16, 9, ".45")
    + '<circle cx="34" cy="34" r="9.5" fill="#4f8dff"/>'
    '<circle cx="34" cy="34" r="7.5" fill="none" stroke="#fff" stroke-width="3.6"/>'
    '<path d="M39.6 39.6l7.4 7.4" stroke="#fff" stroke-width="4.4" stroke-linecap="round"/>'
)


def store(color):
    """The first steps tour's store: a white shopping bag with the logo mark."""
    return tela_app(
        '<path d="M25 24v-3a7 7 0 0 1 14 0v3" fill="none" stroke="#fff" stroke-width="3" stroke-linecap="round"/>'
        '<path d="M18.5 24h27a1.5 1.5 0 0 1 1.5 1.6l-1.4 19.6a3 3 0 0 1-3 2.8H21.4a3 3 0 0 1-3-2.8L17 25.6'
        'a1.5 1.5 0 0 1 1.5-1.6z" fill="#fff"/>'
        + emblem(32, 36, 7.5, color),
        color,
    )


# COSMIC Store: a shop front that fills the whole disk, as the Files folder
# does. A striped awning across the top, straight stripes ending in a
# scalloped edge with a soft shadow under it; on the shop front below, a white
# install arrow going down into a tray. The Store is not a Sterenn OS app, so
# it keeps a color of its own (teal) and does not carry the Sterenn OS logo.
STORE_FRONT = ("#7fe6e2", "#46d0cf", "#2cbcbc")
STORE_STRIPES = ("#1aa3a3", "#fff")


def store_awning(stripes=7, y=21):
    """The awning: straight stripes down to y, each ending in a scallop."""
    width = 64 / stripes
    r = width / 2
    centers = [k * width + r for k in range(stripes)]
    shadow = "".join(f'<circle cx="{cx:g}" cy="{y + 2:.2f}" r="{r:g}" fill="#000" opacity=".12"/>'
                     for cx in centers)
    body = ""
    for k, cx in enumerate(centers):
        # the outer stripes reach past the disk's edge
        left = cx - r - (1 if k == 0 else 0)
        right = cx + r + (1 if k == stripes - 1 else 0)
        color = STORE_STRIPES[k % 2]
        body += (f'<rect x="{left:g}" y="-1" width="{right - left:g}" height="{y + 1:.2f}" fill="{color}"/>'
                 f'<circle cx="{cx:g}" cy="{y:.2f}" r="{r:g}" fill="{color}"/>')
    return shadow + body


STORE = svg(
    '<g clip-path="url(#disk)">'
    '<rect width="64" height="64" fill="url(#front)"/>'
    # the install arrow going down into a tray
    '<path d="M32 29.5v13M26 37l6 6 6-6M21.5 44v3a3 3 0 0 0 3 3h15a3 3 0 0 0 3-3v-3" fill="none" '
    'stroke="#fff" stroke-width="4" stroke-linecap="round" stroke-linejoin="round"/>'
    + store_awning()
    + '</g>',
    '<clipPath id="disk"><circle cx="32" cy="32" r="27"/></clipPath>'
    '<linearGradient id="front" x1=".2" y1="0" x2=".8" y2="1">'
    f'<stop offset="0" stop-color="{STORE_FRONT[0]}"/><stop offset=".5" stop-color="{STORE_FRONT[1]}"/>'
    f'<stop offset="1" stop-color="{STORE_FRONT[2]}"/></linearGradient>',
)
# The tour's apps page keeps the white bag, in the accent, as every page icon
# there is blue.
TOUR_STORE = store("#4f8dff")
# The settings: two sliders
SETTINGS = tela_app(
    '<rect x="16" y="21" width="32" height="4" rx="2" fill="#fff" opacity=".45"/>'
    '<rect x="16" y="39" width="32" height="4" rx="2" fill="#fff" opacity=".45"/>'
    '<rect x="16" y="21" width="22" height="4" rx="2" fill="#fff"/>'
    '<rect x="16" y="39" width="10" height="4" rx="2" fill="#fff"/>'
    '<circle cx="38" cy="23" r="5" fill="#fff"/><circle cx="26" cy="41" r="5" fill="#fff"/>',
    SETTINGS_COLOR,
)

# The Documentation launcher: an open book with the logo mark
DOCS = tela_app(
    '<path d="M32 22c-4.5-3.5-10-4.5-15-4.5v24c5 0 10.5 1 15 4.5z" fill="#fff" opacity=".75"/>'
    '<path d="M32 22c4.5-3.5 10-4.5 15-4.5v24c-5 0-10.5 1-15 4.5z" fill="#fff"/>'
    '<path d="M21 25.5c2.7 .3 5.2 .9 7.5 1.8M21 30.5c2.7 .3 5.2 .9 7.5 1.8M21 35.5c2.7 .3 5.2 .9 7.5 1.8" '
    'stroke="#4f8dff" stroke-width="1.8" stroke-linecap="round" fill="none"/>'
    + emblem(39.5, 31, 5.5, "#4f8dff")
)

# The live ISO installer: an arrow going down into a tray
INSTALLER = tela_app(
    '<path d="M17 36v6a4 4 0 0 0 4 4h22a4 4 0 0 0 4-4v-6" fill="none" stroke="#fff" stroke-opacity=".45" '
    'stroke-width="4" stroke-linecap="round" stroke-linejoin="round"/>'
    '<rect x="29.5" y="15" width="5" height="17" rx="2.5" fill="#fff"/>'
    '<path d="M22.5 28.5a2.2 2.2 0 0 1 3.1-3.1L32 31.8l6.4-6.4a2.2 2.2 0 0 1 3.1 3.1l-8 8a2.1 2.1 0 0 1-3 0z" fill="#fff"/>')

# The welcome tour (live ISO) and first steps tour (installed system): a rocket
WELCOME = tela_app(
    '<g transform="translate(32 32) rotate(45) scale(1.05)">'
    '<path d="M-7.5 1L-13 7.5V13L-7.5 9.5zM7.5 1L13 7.5V13L7.5 9.5z" fill="#fff" opacity=".45"/>'
    '<path d="M-4 11.5h8C4 15 2 18 0 20.5C-2 18 -4 15 -4 11.5z" fill="#fff" opacity=".45"/>'
    '<path d="M0 -17C6 -12 7.5 -5 7.5 2V9h-15V2C-7.5 -5 -6 -12 0 -17z" fill="#fff"/>'
    '<circle cx="0" cy="-3" r="3.6" fill="#4f8dff"/></g>'
)


def circle_arrow(r, start, end, opacity=None, head=6.2, width=5):
    """A clockwise arc around the center, from angle start to end (degrees,
    counterclockwise from the right), ending in an arrowhead."""
    def at(angle, radius=r):
        a = math.radians(angle)
        return 32 + radius * math.cos(a), 32 - radius * math.sin(a)
    (x0, y0), (x1, y1) = at(start), at(end)
    a = math.radians(end)
    tip = (x1 + math.sin(a) * head * 1.05, y1 + math.cos(a) * head * 1.05)
    (bx1, by1), (bx2, by2) = at(end, r + head), at(end, r - head)
    alpha = f' opacity="{opacity}"' if opacity else ""
    return (f'<g{alpha}><path d="M{x0:.2f} {y0:.2f}A{r} {r} 0 0 1 {x1:.2f} {y1:.2f}" fill="none" '
            f'stroke="#fff" stroke-width="{width}" stroke-linecap="round"/>'
            f'<path d="M{tip[0]:.2f} {tip[1]:.2f}L{bx1:.2f} {by1:.2f}L{bx2:.2f} {by2:.2f}z" fill="#fff" '
            'stroke="#fff" stroke-width="1.6" stroke-linejoin="round"/></g>')


# The System Update launcher and the tour's updates page: two circling arrows,
# the lower one translucent
UPDATE = tela_app(circle_arrow(13.5, 165, 40, width=5.6) + circle_arrow(13.5, 345, 220, ".45", width=5.6))

# Control Center, the way into everything Sterenn OS adds (first in the
# dock): the logo mark, as big as the disks of the other app icons
TOOLS = svg(f'<g transform="translate(32 32) scale({27 / mark.R:.4f})">{mark.svg()}</g>')

# The first steps tour's commands page: a prompt in a terminal window
COMMANDS = tela_app(
    '<rect x="15" y="18" width="34" height="28" rx="4" fill="none" stroke="#fff" stroke-opacity=".45" '
    'stroke-width="3.5"/>'
    '<path d="M22.5 26.5l5.5 5-5.5 5" fill="none" stroke="#fff" stroke-width="3.6" stroke-linecap="round" '
    'stroke-linejoin="round"/>'
    '<rect x="31" y="35" width="11" height="3.6" rx="1.8" fill="#fff"/>'
)
# The tour's tiling page: three windows side by side
TILING = tela_app(
    '<rect x="16" y="17" width="15" height="30" rx="2.5" fill="#fff"/>'
    '<rect x="33" y="17" width="15" height="14" rx="2.5" fill="#fff" opacity=".45"/>'
    '<rect x="33" y="33" width="15" height="14" rx="2.5" fill="#fff" opacity=".45"/>'
)

# Our launchers' icons, in the same style as the dock buttons. Their symbol
# covers 11 to 28 % of the disk and its longer side spans 52 to 66 % of the
# disk (but the planet of Downloads, an edge across it), so that none of the
# group looks fuller than the others. `build.py --check` measures each one
# (INK, SPAN) and refuses one outside the rule.
def scaled(body, k, cx=32, cy=32.5):
    """A symbol drawn larger, brought down to k of its size around cx, cy"""
    return f'<g transform="translate({cx} {cy}) scale({k}) translate({-cx} {-cy})">{body}</g>'


# Keyboard shortcuts: a keyboard
TOUR_KEYBOARD = tela_app(scaled(
    '<rect x="12" y="20" width="40" height="25" rx="4" fill="#fff"/>'
    + "".join(f'<rect x="{16 + i * 6.6:.1f}" y="24" width="5" height="5" rx="1.2" fill="#4f8dff" opacity=".55"/>'
              for i in range(5))
    + "".join(f'<rect x="{19.3 + i * 6.6:.1f}" y="30.5" width="5" height="5" rx="1.2" fill="#4f8dff" opacity=".55"/>'
              for i in range(4))
    + '<rect x="22" y="37.5" width="20" height="4" rx="1.2" fill="#4f8dff"/>', 0.85))
# Your phone: a phone, its screen in the accent
PHONE = tela_app(
    '<rect x="22" y="14.5" width="20" height="35" rx="4.6" fill="#fff"/>'
    '<rect x="25" y="18.6" width="14" height="24.4" rx="1.6" fill="#4f8dff"/>'
    '<rect x="29.2" y="45" width="5.6" height="2.2" rx="1.1" fill="#4f8dff"/>'
)
# Family board: a speech bubble with two lines of a note
BOARD = tela_app(scaled(
    '<path d="M21 18.5h22a4.6 4.6 0 0 1 4.6 4.6v14.8a4.6 4.6 0 0 1-4.6 4.6H31.5l-7 6v-6H21'
    'a4.6 4.6 0 0 1-4.6-4.6V23.1a4.6 4.6 0 0 1 4.6-4.6z" fill="#fff"/>'
    '<rect x="22.4" y="25.6" width="19.2" height="2.6" rx="1.3" fill="#4f8dff"/>'
    '<rect x="22.4" y="32" width="12.8" height="2.6" rx="1.3" fill="#4f8dff"/>', 0.93))
# Tonight's sky: a crescent Moon and two stars
def sparkle(x, y, r):
    return (f'<path d="M{x} {y - r}Q{x} {y} {x + r} {y}Q{x} {y} {x} {y + r}Q{x} {y} {x - r} {y}'
            f'Q{x} {y} {x} {y - r}z" fill="#fff"/>')


SKY = tela_app(
    '<mask id="crescent"><circle cx="28" cy="34" r="13" fill="#fff"/>'
    '<circle cx="34.5" cy="29" r="11" fill="#000"/></mask>'
    '<circle cx="28" cy="34" r="13" fill="#fff" mask="url(#crescent)"/>'
    + sparkle(41.5, 21, 6.5) + sparkle(46, 34.5, 3.6)
)
# Explorer's missions: a star lit, joined by a line to the next ones, still
# faint, as the missions' sky map draws a constellation
MISSIONS = tela_app(
    '<path d="M29 35L42.5 23.5L47 15" fill="none" stroke="#fff" stroke-width="1.6"'
    ' stroke-linecap="round" opacity=".45"/>'
    '<circle cx="42.5" cy="23.5" r="2.6" fill="#fff" opacity=".45"/>'
    '<circle cx="47" cy="15" r="2" fill="#fff" opacity=".45"/>'
    '<path d="M29 21.5L32.3 30.5L41.8 30.8L34.3 36.7L36.9 45.9L29 40.6L21.1 45.9L23.7 36.7'
    'L16.2 30.8L25.7 30.5z" fill="#fff" stroke="#fff" stroke-width="1.4" stroke-linejoin="round"/>'
)
# Capsule of the day: a picture in its frame, a ringed planet and a star
CAPSULE = tela_app(
    '<rect x="14.5" y="18" width="35" height="28" rx="4" fill="#fff"/>'
    '<rect x="18" y="21.5" width="28" height="21" rx="1.6" fill="#4f8dff"/>'
    '<circle cx="29" cy="33" r="5.2" fill="#fff"/>'
    '<ellipse cx="29" cy="33" rx="9" ry="2.6" transform="rotate(-18 29 33)" fill="none"'
    ' stroke="#fff" stroke-width="1.5" opacity=".6"/>'
    + sparkle(40.5, 26.5, 3.4)
)
# Parental controls: a grown-up (translucent) and a child
PARENTAL = tela_app(
    '<g fill="#fff" opacity=".45"><circle cx="25" cy="19.5" r="6"/>'
    '<path d="M14.5 44v-6.5a10.5 10.5 0 0 1 21 0V44z"/></g>'
    '<g fill="#fff"><circle cx="40" cy="28.5" r="4.6"/>'
    '<path d="M32.2 46v-4.4a7.8 7.8 0 0 1 15.6 0V46z"/></g>'
)

# Control Center's own symbols, in one color (the app tints it), the
# translucent parts kept translucent, drawn like the rows' symbols below:
# 16 px, lines 2 px wide on the pixel grid. The details cut out of a part
# are masks.
def tools_symbolic(body):
    return ('<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16">'
            # (a mask stays white: gray would make it translucent)
            + "".join(part if part.startswith("<mask") else part.replace("#fff", SYMBOLIC_COLOR)
                      for part in re.split(r"(<mask.*?</mask>)", body))
            + "</svg>\n")


# When something is wrong: a wrench over a screwdriver in translucent white
TOOLS_MAINTENANCE = tools_symbolic(
    '<g transform="rotate(45 8 8)" opacity=".45">'
    '<rect x="7" y="-.2" width="2" height="7" fill="#fff"/>'
    '<rect x="6.1" y="6.3" width="3.8" height="9.9" rx="1.9" fill="#fff"/></g>'
    '<mask id="jaw"><rect width="16" height="16" fill="#fff"/>'
    '<path d="M6.75-1h2.5v3.6a1.25 1.25 0 0 1-2.5 0z" fill="#000" transform="rotate(-45 8 8)"/></mask>'
    '<g mask="url(#jaw)"><g transform="rotate(-45 8 8)">'
    '<circle cx="8" cy="3.3" r="3.7" fill="#fff"/>'
    '<rect x="6.75" y="5" width="2.5" height="11.2" rx="1.25" fill="#fff"/></g></g>'
)


def computer(x):
    """A screen 7 px wide with its foot, the screen hollow; x: its left side"""
    return (f'<path fill-rule="evenodd" d="M{x + 1} 7h5a1 1 0 0 1 1 1v4a1 1 0 0 1-1 1h-5a1 1 0 0 1-1-1v-4'
            f'a1 1 0 0 1 1-1zM{x + 2} 9v2h3v-2z" fill="#fff"/>'
            f'<path d="M{x + 1} 15v-1c0-1 1-1 1-1h3s1 0 1 1v1z" fill="#fff"/>')


# Change computers, on its tile and at the top of its page: the old
# computer (translucent), the new one, and an arrow from the first to the
# second. (The translucent computer is one group, so that its parts do not
# overlap darker.)
TOOLS_TRANSFER = tools_symbolic(
    f'<g opacity=".45">{computer(0)}</g>' + computer(9)
    + '<path d="M3 6V3a2 2 0 0 1 2-2h6a2 2 0 0 1 2 2" fill="none" stroke="#fff" stroke-width="2" '
    'stroke-linecap="round"/>'
    '<path d="M10 3h6l-3 3z" fill="#fff"/>'
)


# Tonight's sky's symbols, drawn the same way (the app tints them): the
# notebook, a shooting star for a meteor shower, a ringed planet
SKY_SYMBOLIC = {
    "notebook": tools_symbolic(
        '<path d="M5 1h6a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H5z" fill="none" stroke="#fff" stroke-width="2" '
        'stroke-linejoin="round"/>'
        '<path d="M2 4h3M2 8h3M2 12h3" fill="none" stroke="#fff" stroke-width="2" stroke-linecap="round"/>'
        '<path d="M9 5l.8 1.7 1.7.8-1.7.8L9 10l-.8-1.7-1.7-.8 1.7-.8z" fill="#fff"/>'),
    "meteor": tools_symbolic(
        '<path d="M5 7.2l1.05 2.15 2.15 1.05-2.15 1.05L5 13.6l-1.05-2.15L1.8 10.4l2.15-1.05z" fill="#fff"/>'
        '<path d="M8.5 7.5L14 2M11 9.5l3.5-3.5M6.5 5L10 1.5" fill="none" stroke="#fff" stroke-width="2" '
        'stroke-linecap="round"/>'),
    "planet": tools_symbolic(
        '<path d="M3.9 9.9C2.1 11 1.1 12 1.4 12.6c.5 1 4-.2 7.7-2.5s6-4.9 5.5-5.9c-.3-.6-1.6-.4-3.4.3" '
        'fill="none" stroke="#fff" stroke-width="2" stroke-linecap="round"/>'
        '<circle cx="8" cy="8" r="3.9" fill="#fff"/>'),
    # The Moon as its sight names it (the crescent is Tela's own), the part
    # in the dark in translucent white. The full one has its seas.
    "moon-half": tools_symbolic(
        '<circle cx="8" cy="8" r="6.5" fill="#fff" opacity=".35"/>'
        '<path d="M8 1.5a6.5 6.5 0 0 1 0 13z" fill="#fff"/>'),
    "moon-gibbous": tools_symbolic(
        '<circle cx="8" cy="8" r="6.5" fill="#fff" opacity=".35"/>'
        '<path d="M8 1.5a6.5 6.5 0 0 1 0 13a3.6 6.5 0 0 1 0-13z" fill="#fff"/>'),
    "moon-full": tools_symbolic(
        '<circle cx="8" cy="8" r="6.5" fill="#fff" opacity=".72"/>'
        '<path d="M8 1.5a6.5 6.5 0 0 1 0 13a6.5 6.5 0 0 1 0-13z'
        'M5.8 3.6a2 2 0 0 0 0 4a2 2 0 0 0 0-4z'
        'M9.4 8.6a1.6 1.6 0 0 0 0 3.2a1.6 1.6 0 0 0 0-3.2z" fill="#fff" fill-rule="evenodd"/>'),
}


# Icon -> names (the desktop entries of the dock buttons and of the apps
# they open). The first name gets the file, the others are links to it.
# Sterenn OS's own launchers that deal with files (Bring your things, the
# phone transfer) and the first steps tour: a white folder on the accent
# disk, its back panel with the tab in translucent white
TOUR_FILES = tela_app(
    '<path d="M16.5 21.5a2.3 2.3 0 0 1 2.3-2.3h8l3.2 3.2h15.2a2.3 2.3 0 0 1 2.3 2.3v17.6a2.3 2.3 0 0 1'
    '-2.3 2.3h-26.4a2.3 2.3 0 0 1-2.3-2.3z" fill="#fff" opacity=".45"/>'
    '<path d="M16.5 30.3a2.3 2.3 0 0 1 2.3-2.3h26.4a2.3 2.3 0 0 1 2.3 2.3v12a2.3 2.3 0 0 1'
    '-2.3 2.3h-26.4a2.3 2.3 0 0 1-2.3-2.3z" fill="#fff"/>'
)

# Downloads: a white arrow landing on a planet, whose translucent curve
# fills the bottom of the disk (a circle of radius 31 around 36, 70.5, cut
# by a circle of radius 23.5 around the middle)
DOWNLOADS = tela_app(
    '<path d="M14.74 47.94A31 31 0 0 1 52.17 44.05A23.5 23.5 0 0 1 14.74 47.94z" fill="#fff" opacity=".45"/>'
    '<rect x="28.6" y="11.5" width="6.8" height="18.2" rx="2.2" fill="#fff"/>'
    '<path d="M21.2 26.1h21.6a1.4 1.4 0 0 1 1 2.4l-10.8 10.6a1.4 1.4 0 0 1-2 0'
    'l-10.8-10.6a1.4 1.4 0 0 1 1-2.4z" fill="#fff"/>'
)

# The fullness rule of LAUNCHERS (see above): ink and longer side, in % of
# the disk; Downloads' planet runs across the disk
INK = (11, 28)
SPAN = (52, 66)
SPAN_EXCEPT = {"sterenn-downloads"}

# (not Control Center's, sterenn-tools: the logo mark fills its disk)
LAUNCHERS = {
    "sterenn-welcome": WELCOME,
    "sterenn-docs": DOCS,
    "sterenn-update": UPDATE,
    "sterenn-tour-store": TOUR_STORE,
    "sterenn-tour-keyboard": TOUR_KEYBOARD,
    "sterenn-tour-files": TOUR_FILES,
    "sterenn-phone": PHONE,
    "sterenn-parental-controls": PARENTAL,
    "sterenn-board": BOARD,
    "sterenn-sky": SKY,
    "sterenn-missions": MISSIONS,
    "sterenn-capsule": CAPSULE,
    "sterenn-downloads": DOWNLOADS,
}

# COSMIC Files: the folder fills the whole disk, as Tela's terminal and text
# editor icons do. From the top: a deeper cap above the folder, with the
# folder's rounded tab on the left; two sheets of paper nearly as wide as the
# folder; the front panel across the disk, with a light top edge and a soft
# shadow on the paper. COSMIC Files is not a Sterenn OS app, so like the Store
# it gets a color of its own (amber), and the accent stays for Sterenn OS's
# own apps.
FILES_CAP = "#c8730f"
FILES_BACK = ("#f0a535", "#dc8a1c")
FILES_FRONT = ("#ffd879", "#ffbf45", "#f5a524")
FILES_EDGE = "#fff1c9"
FILES_SHEET = "#fff3da"
FILES = svg(
    '<g clip-path="url(#disk)">'
    '<rect width="64" height="64" fill="url(#back)"/>'
    f'<path d="M-1 -1H65V19.5H34.4a3 3 0 0 1-2.4-1.2l-2.6-3.6a3 3 0 0 0-2.4-1.2H-1z" fill="{FILES_CAP}"/>'
    '<path d="M-1 13.5H27a3 3 0 0 1 2.4 1.2l2.6 3.6a3 3 0 0 0 2.4 1.2H65" fill="none" '
    'stroke="#fff" stroke-opacity=".4"/>'
    f'<rect x="12" y="18.5" width="41" height="24" rx="2" fill="{FILES_SHEET}" transform="rotate(2 32.5 30)"/>'
    '<rect x="11" y="17" width="42" height="24" rx="2" fill="#fff" transform="rotate(-1.5 32 29)"/>'
    '<path d="M16 21.4h22M16 24.6h31M16 27.8h26" stroke="#000" stroke-opacity=".12" stroke-width="1.3" '
    'stroke-linecap="round" transform="rotate(-1.5 32 29)"/>'
    '<rect y="27.3" width="64" height="2.2" fill="url(#lip)"/>'
    '<rect y="29.5" width="64" height="40" fill="url(#front)"/>'
    f'<path d="M0 30.1H64" stroke="{FILES_EDGE}" stroke-width="1.2" opacity=".9"/>'
    '</g>',
    '<clipPath id="disk"><circle cx="32" cy="32" r="27"/></clipPath>'
    '<linearGradient id="back" x1="0" y1="0" x2="0" y2="1">'
    f'<stop offset="0" stop-color="{FILES_BACK[0]}"/><stop offset="1" stop-color="{FILES_BACK[1]}"/>'
    '</linearGradient>'
    '<linearGradient id="front" x1=".2" y1="0" x2=".8" y2="1">'
    f'<stop offset="0" stop-color="{FILES_FRONT[0]}"/><stop offset=".5" stop-color="{FILES_FRONT[1]}"/>'
    f'<stop offset="1" stop-color="{FILES_FRONT[2]}"/></linearGradient>'
    '<linearGradient id="lip" x1="0" y1="0" x2="0" y2="1">'
    '<stop offset="0" stop-opacity="0"/><stop offset="1" stop-opacity=".16"/></linearGradient>',
)

# Apps Sterenn OS offers (first steps tour, Tools) that Tela has no icon for.
# build_files/icon_theme/check_app_icons.py fails the build when another one
# is missing.
# Kalzium (periodic table): an atom
KALZIUM = tela_app("".join(
    f'<ellipse cx="32" cy="32" rx="17" ry="6.6" fill="none" stroke="#fff" stroke-width="2.6" '
    f'transform="rotate({angle} 32 32)"{opacity}/>'
    for angle, opacity in ((-30, ""), (30, ' stroke-opacity=".75"'), (90, ' stroke-opacity=".45"'))
) + '<circle cx="32" cy="32" r="4.2" fill="#fff"/>', "#3aa676")
# DistroShelf (other Linux distributions in containers): a shelf of boxes
DISTROSHELF = tela_app(
    '<g transform="translate(32 32.5) scale(1.12) translate(-32 -32.5)">'
    '<rect x="17" y="18" width="3" height="29" rx="1.5" fill="#fff"/>'
    '<rect x="44" y="18" width="3" height="29" rx="1.5" fill="#fff"/>'
    '<rect x="17" y="30" width="30" height="3" rx="1.5" fill="#fff"/>'
    '<rect x="17" y="43" width="30" height="3" rx="1.5" fill="#fff"/>'
    + tile(22, 21.5, 8, ".75", 1.4) + tile(32, 21.5, 8, ".45", 1.4)
    + tile(22, 34.5, 8, ".45", 1.4) + tile(32, 34.5, 8, ".75", 1.4)
    + '</g>', "#e0823d")
OFFERED = {
    "kalzium": (KALZIUM, ["org.kde.kalzium"]),
    "distroshelf": (DISTROSHELF, ["com.ranfdev.DistroShelf"]),
}

# Firefox and Thunderbird wear their official logos (mozilla/, Mozilla's
# files unchanged): Mozilla's trademark rules forbid redrawing them, changing
# their colors or setting them on a disk, as Tela's icons do. Only their size
# is ours: the round body 52 px wide, so that the fox's tail and the bird's
# head, which stick out of it, end level with the 54 px disks.
# Name -> (file, point of the logo put in the middle, radius of its body)
MOZILLA_LOGOS = {
    # the globe's center is (256, 256): a little lower, under the tail
    "firefox": ("firefox.svg", 256, 251, 240),
    "thunderbird": ("thunderbird.svg", 104.16, 105, 85.23),
}


def mozilla_logo(name):
    """The logo's whole file, scaled into the icon, with its notice."""
    file, x, y, radius = MOZILLA_LOGOS[name]
    text = (HERE / "mozilla" / file).read_text()
    # (an XML declaration can only open a file; the license comment stays)
    logo = re.sub(r"<\?xml.*?\?>", "", text).strip()
    notice = (f"The {name.title()} logo, unchanged, from Mozilla's sources: MPL 2.0 (https://mozilla.org/MPL/2.0/). "
              f"{name.title()} is a trademark of the Mozilla Foundation.")
    return svg(f"<!-- {notice} -->"
               f'<g transform="translate(32 32) scale({26 / radius:.5f}) translate({-x} {-y})">{logo}</g>')

DOCK = {
    "applications": (APPLICATIONS, ["com.system76.CosmicPanelAppButton", "com.system76.CosmicAppLibrary"]),
    "workspaces": (WORKSPACES, ["com.system76.CosmicPanelWorkspacesButton", "com.system76.CosmicWorkspaces",
                                "com.system76.CosmicAppletWorkspaces"]),
    "launcher": (LAUNCHER, ["com.system76.CosmicPanelLauncherButton", "com.system76.CosmicLauncher"]),
    "store": (STORE, ["com.system76.CosmicStore"]),
    "settings": (SETTINGS, ["com.system76.CosmicSettings"]),
    "files": (FILES, ["com.system76.CosmicFiles"]),
    # Tela's update icon, which the first steps tour shows on its updates page
    "update": (UPDATE, ["system-software-update"]),
    # Tela's help icon, which the first steps tour shows on its last page
    "help": (DOCS, ["help-browser"]),
    # The icons the tour shows on its commands and tiling pages. Only these
    # names, which nothing else installed uses: the terminal app keeps its icon.
    "commands": (COMMANDS, ["org.gnome.Terminal"]),
    "tiling": (TILING, ["cs-tiling"]),
}

# Session action symbolic icons, 16x16, in Tela's symbolic gray. They are
# drawn with strokes, then outlined into plain fills: GTK recolors symbolic
# icons by forcing their fill, which would fill an unoutlined stroke.
# (names, path); the first name gets the file, the others are links to it.
ACTIONS = [
    # A crescent moon
    (["system-suspend-symbolic"],
     "M7.31,2.04 C6.12,4.03 6.45,6.57 8.11,8.18 C9.77,9.8 12.32,10.06 14.28,8.82 C14,12.13 11.2,14.66 7.88,14.6 C4.56,14.54 1.86,11.91 1.71,8.59 C1.55,5.27 4,2.4 7.31,2.04 Z"),
    # An open ring with a clockwise arrowhead, like the shutdown ring
    (["system-reboot-symbolic", "system-restart-symbolic"],
     "M14.07,6.17 Q16.18,10.68 12.46,14 Q8.74,17.31 4.5,14.71 Q0.25,12.11 1.52,7.29 Q2.65,3.02 6.69,2.4 L6.63,0.84 Q6.63,0.71 6.7,0.6 Q6.8,0.47 6.96,0.44 Q7.12,0.41 7.26,0.5 L10.74,2.88 Q10.8,2.91 10.83,2.96 Q10.94,3.09 10.92,3.26 Q10.9,3.42 10.77,3.52 L7.46,6.14 Q7.35,6.22 7.22,6.23 Q7.06,6.23 6.94,6.12 Q6.82,6.01 6.81,5.84 L6.76,4.43 Q4.2,4.98 3.45,7.8 Q2.57,11.18 5.54,13.01 Q8.52,14.83 11.13,12.51 Q13.74,10.18 12.26,7.01 Q12.09,6.64 12.23,6.25 Q12.37,5.86 12.74,5.68 Q13.12,5.51 13.51,5.65 Q13.9,5.79 14.07,6.17 Z"),
    # The password field's button (libcosmic asks for these two names, which
    # COSMIC's own theme draws as eyes; Tela draws a list and a red-eye tool):
    # an eye while the password is hidden, a crossed eye while it shows
    (["document-properties-symbolic"],
     "M1.53,9.52 L2.06,10.18 L2.62,10.77 L3.22,11.29 L3.85,11.74 L4.50,12.12 L5.18,12.43 L5.87,12.68 L6.57,12.85 L7.28,12.95 L8,12.99 L8.72,12.95 L9.43,12.85 L10.13,12.68 L10.82,12.43 L11.50,12.12 L12.15,11.74 L12.78,11.29 L13.38,10.77 L13.94,10.18 L14.47,9.52 L14.96,8.80 L15.40,8 L14.96,7.20 L14.47,6.48 L13.94,5.82 L13.38,5.23 L12.78,4.71 L12.15,4.26 L11.50,3.88 L10.82,3.57 L10.13,3.32 L9.43,3.15 L8.72,3.05 L8,3.01 L7.28,3.05 L6.57,3.15 L5.87,3.32 L5.18,3.57 L4.50,3.88 L3.85,4.26 L3.22,4.71 L2.62,5.23 L2.06,5.82 L1.53,6.48 L1.04,7.20 L0.60,8 L1.04,8.80 Z M3.10,6.93 L3.93,6.06 L4.38,5.70 L5.35,5.11 L5.86,4.90 L6.92,4.61 L7.46,4.53 L8.54,4.53 L9.61,4.73 L10.14,4.90 L11.14,5.38 L11.62,5.70 L12.50,6.47 L12.90,6.93 L13.60,8 L13.27,8.56 L12.50,9.53 L12.07,9.94 L11.14,10.62 L10.65,10.89 L9.61,11.27 L8.54,11.47 L7.46,11.47 L6.39,11.27 L5.35,10.89 L4.38,10.30 L3.50,9.53 L2.73,8.56 L2.40,8 Z M10.40,7.88 L10.33,7.42 L10.17,6.97 L9.93,6.57 L9.61,6.22 L9.23,5.94 L8.81,5.74 L8.35,5.63 L7.88,5.60 L7.42,5.67 L6.97,5.83 L6.57,6.07 L6.22,6.39 L5.94,6.77 L5.74,7.19 L5.63,7.65 L5.60,8.12 L5.67,8.58 L5.83,9.03 L6.07,9.43 L6.39,9.78 L6.77,10.06 L7.19,10.26 L7.65,10.37 L8.12,10.40 L8.58,10.33 L9.03,10.17 L9.43,9.93 L9.78,9.61 L10.06,9.23 L10.26,8.81 L10.37,8.35 Z"),
    (["image-red-eye-symbolic"],
     "M2.62,10.77 L3.22,11.29 L3.85,11.74 L4.50,12.12 L5.18,12.43 L5.87,12.68 L6.57,12.85 L7.28,12.95 L8,12.99 L8.72,12.95 L9.73,12.77 L8.51,11.47 L7.46,11.47 L6.92,11.39 L5.86,11.10 L4.86,10.62 L4.38,10.30 L3.50,9.53 L2.73,8.56 L2.40,8 L3.10,6.93 L3.67,6.31 L2.65,5.21 L2.06,5.82 L1.53,6.48 L1.04,7.20 L0.60,8 L1.04,8.80 L1.53,9.52 L2.06,10.18 Z M13.94,10.18 L14.47,9.52 L14.96,8.80 L15.40,8 L14.96,7.20 L14.47,6.48 L13.94,5.82 L13.38,5.23 L12.78,4.71 L12.15,4.26 L11.50,3.88 L10.82,3.57 L10.13,3.32 L9.43,3.15 L8.72,3.05 L8,3.01 L7.28,3.05 L6.27,3.23 L7.49,4.53 L8.54,4.53 L9.08,4.61 L10.14,4.90 L11.14,5.38 L12.07,6.06 L12.90,6.93 L13.60,8 L12.90,9.07 L12.33,9.69 L13.35,10.79 Z M10.37,7.60 L10.06,6.77 L9.70,6.30 L9.13,5.88 L8.55,5.67 Z M5.63,8.40 L5.94,9.23 L6.30,9.70 L6.87,10.12 L7.45,10.33 Z M13.27,14.80 L13.54,14.96 L13.85,15 L14.15,14.92 L14.40,14.73 L14.56,14.46 L14.60,14.15 L14.52,13.85 L14.38,13.65 L2.78,1.25 L2.53,1.07 L2.23,1 L1.92,1.05 L1.65,1.22 L1.47,1.47 L1.40,1.77 L1.45,2.08 L1.62,2.35 Z"),
]


# Places' symbolic icons that the icon themes do not have, 16x16 like the
# session actions: the Family folder in COSMIC Files' sidebar, a grown-up
# and a child (filled shapes that do not overlap: evenodd)
PLACES_SYMBOLIC = {
    "folder-family-symbolic":
    "M2.6,4.3 a2.6,2.6 0 1 0 5.2,0 a2.6,2.6 0 1 0 -5.2,0 Z"
    "M0.7,14.5 a4.5,4.5 0 0 1 9,0 Z"
    "M10.7,7.6 a2,2 0 1 0 4,0 a2,2 0 1 0 -4,0 Z"
    "M9.8,14.5 a2.9,2.9 0 0 1 5.8,0 Z",
}


# Rows the icon themes have no symbol for, drawn like Tela's symbols
# (lines 2 px wide on the 16 px grid). A child's rules in the first steps
# tour: the time left as the panel's disc shows it, in the ring of a clock
# face; more time, a plus in the same ring; the protected internet, a
# shield with a tick. Update's automatic updates: two arrows that follow
# each other round (Tela's view-refresh is Repair's). A note received on
# the family board: two ticks (one is the theme's object-select).
RING = "M8 0a8 8 0 1 0 0 16a8 8 0 0 0 0-16zm0 2a6 6 0 1 1 0 12a6 6 0 0 1 0-12z"
SHIELD = ("M8 .4l6.6 2.3v5.5c0 3.6-2.7 6.2-6.6 7.7c-3.9-1.5-6.6-4.1-6.6-7.7V2.7z"
          "M8 2.5L3.4 4.1v4.1c0 2.5 1.8 4.4 4.6 5.6c2.8-1.2 4.6-3.1 4.6-5.6V4.1z")
RULES_SYMBOLIC = {
    "sterenn-time-left-symbolic": RING + "M8 8V3.8a4.2 4.2 0 1 1-3.64 6.3z",
    "sterenn-more-time-symbolic": RING + "M7 4.5h2V7h2.5v2H9v2.5H7V9H4.5V7H7z",
    "sterenn-web-filter-symbolic": SHIELD + "M10.3 5.3l1.4 1.4-4.45 4.45-2.7-2.7 1.4-1.4 1.3 1.3z",
    "sterenn-automatic-updates-symbolic":
    "M1.15 6.54A7 7 0 0 1 11.29 1.82L12.23 0.05L14.35 4.58L9.41 5.35L10.35 3.59A5 5 0 0 0 3.11 6.96z"
    "M14.85 9.46A7 7 0 0 1 4.71 14.18L3.77 15.95L1.65 11.42L6.59 10.65L5.65 12.41A5 5 0 0 0 12.89 9.04z",
    "sterenn-received-symbolic":
    "M3.87 12.57L4.41 12.55L4.87 12.24L6.13 10.73L6.13 10.86L6.39 11.31L7.39 12.31L7.86 12.57L8.39 12.56"
    "L8.84 12.27L15.14 5.37L15.38 4.91L15.35 4.4L15.07 3.96L14.61 3.72L14.1 3.75L13.66 4.03L8.07 10.15"
    "L7.81 9.89L7.36 9.63L7.06 9.63L10.67 5.34L10.88 4.87L10.84 4.36L10.54 3.93L10.07 3.72L9.56 3.76"
    "L9.13 4.06L4.04 10.12L1.91 7.99L1.46 7.73L0.94 7.73L0.49 7.99L0.23 8.44L0.23 8.96L0.49 9.41L3.39 12.31z",
}


def symbolic(d):
    return ('<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16">'
            f'<path fill="{SYMBOLIC_COLOR}" fill-rule="evenodd" d="{d}"/></svg>\n')


def main():
    shutil.rmtree(LAYER, ignore_errors=True)
    places = LAYER / "places"
    mimetypes = LAYER / "mimetypes"
    apps = LAYER / "apps"
    places.mkdir(parents=True)
    mimetypes.mkdir()
    apps.mkdir()
    actions = LAYER / "actions"
    actions.mkdir()

    for names, d in ACTIONS:
        (actions / f"{names[0]}.svg").write_text(symbolic(d))
        for alias in names[1:]:
            os.symlink(f"{names[0]}.svg", actions / f"{alias}.svg")

    for icon, names in [*DOCK.values(), *OFFERED.values()]:
        (apps / f"{names[0]}.svg").write_text(icon)
        for alias in names[1:]:
            os.symlink(f"{names[0]}.svg", apps / f"{alias}.svg")
    # Tela's names: the icon theme adds its aliases (org.mozilla.firefox...)
    for name in MOZILLA_LOGOS:
        (apps / f"{name}.svg").write_text(mozilla_logo(name))

    for name, symbol in PLACES.items():
        is_open = symbol == "open"
        (places / f"{name}.svg").write_text(folder(None if is_open else symbol, open_=is_open))

    for name, d in PLACES_SYMBOLIC.items():
        (places / f"{name}.svg").write_text(symbolic(d))

    for symbol, (color, names) in MIMETYPES.items():
        (mimetypes / f"{names[0]}.svg").write_text(page(symbol, color))
        for alias in names[1:]:
            os.symlink(f"{names[0]}.svg", mimetypes / f"{alias}.svg")

    (APPS / "sterenn-welcome.svg").write_text(WELCOME)
    # Also the icon of the installed system's first steps tour
    (HICOLOR_APPS / "sterenn-tools.svg").write_text(TOOLS)
    (HICOLOR_APPS / "sterenn-tools-maintenance-symbolic.svg").write_text(TOOLS_MAINTENANCE)
    (HICOLOR_APPS / "sterenn-tools-transfer-symbolic.svg").write_text(TOOLS_TRANSFER)
    for name, icon in SKY_SYMBOLIC.items():
        (SKY_DIR / f"{name}.svg").write_text(icon)
    for name, d in RULES_SYMBOLIC.items():
        (HICOLOR_APPS / f"{name}.svg").write_text(symbolic(d))
    for name, icon in LAUNCHERS.items():
        (HICOLOR_APPS / f"{name}.svg").write_text(icon)
    (APPS / "sterenn-installer.svg").write_text(INSTALLER)


def fullness(name, icon, size=640):
    """The symbol's ink (white weighted by how white it is, over the disk's
    own colour) and its longer side, in % of the disk"""
    import subprocess
    import tempfile
    from PIL import Image

    def render(svg_text, out):
        path = Path(out).with_suffix(".svg")
        path.write_text(svg_text)
        subprocess.run(["rsvg-convert", "-w", str(size), "-h", str(size), "-o", out, str(path)], check=True)
        return Image.open(out).convert("RGB")

    with tempfile.TemporaryDirectory() as tmp:
        full = render(icon, f"{tmp}/{name}.png")
        defs, circle = disk("#4f8dff")
        alone = render(svg(circle, defs), f"{tmp}/disk.png")
    scale = size / 64
    centre, radius = 32 * scale, 27 * scale
    ink = inside = 0.0
    xs, ys = [], []
    for y in range(size):
        for x in range(size):
            if (x + 0.5 - centre) ** 2 + (y + 0.5 - centre) ** 2 > radius ** 2:
                continue
            inside += 1
            shown, under = full.getpixel((x, y)), alone.getpixel((x, y))
            white = sum(max(0, min(1, (a - b) / (255 - b))) for a, b in zip(shown, under) if b < 255) / 3
            ink += white
            if white > 0.1:
                xs.append(x)
                ys.append(y)
    span = max(max(xs) - min(xs) + 1, max(ys) - min(ys) + 1) / (2 * radius) if xs else 0
    return 100 * ink / inside, 100 * span


def check():
    """The launchers' files are this script's, and keep the fullness rule"""
    errors = 0
    for name, icon in LAUNCHERS.items():
        path = HICOLOR_APPS / f"{name}.svg"
        if not path.exists() or path.read_text() != icon:
            print(f"{path.relative_to(REPO)}: not what build.py writes (run it)")
            errors += 1
        ink, span = fullness(name, icon)
        fits = INK[0] <= ink <= INK[1] and (name in SPAN_EXCEPT or SPAN[0] <= span <= SPAN[1])
        print(f"{name}: ink {ink:.1f} %, longer side {span:.0f} %" + ("" if fits else "  OUTSIDE THE RULE"))
        errors += not fits
    return errors == 0


if __name__ == "__main__":
    if sys.argv[1:] == ["--check"]:
        sys.exit(0 if check() else 1)
    main()
