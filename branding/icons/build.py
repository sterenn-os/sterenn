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
FIRST_STEPS_ICON = HICOLOR_APPS / "sterenn-welcome.svg"
DOCS_ICON = HICOLOR_APPS / "sterenn-docs.svg"
UPDATE_ICON = HICOLOR_APPS / "sterenn-update.svg"
TOUR_STORE_ICON = HICOLOR_APPS / "sterenn-tour-store.svg"
TOOLS_ICON = HICOLOR_APPS / "sterenn-tools.svg"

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
UPDATE = tela_app(circle_arrow(13.5, 165, 40) + circle_arrow(13.5, 345, 220, ".45"))

# A wrench, with a screwdriver behind it in translucent white: the
# Maintenance page of Control Center
WRENCH = (
    '<g transform="translate(32 32) rotate(45)">'
    '<rect x="-2.6" y="-17" width="5.2" height="14" rx="1.2" fill="#fff" opacity=".45"/>'
    '<rect x="-4.2" y="-3" width="8.4" height="20" rx="4.2" fill="#fff" opacity=".45"/></g>'
    '<mask id="wrench-jaw"><rect x="-20" y="-24" width="40" height="44" fill="#fff"/>'
    '<path d="M-3.2 -25h6.4v8.5a3.2 3.2 0 0 1 -6.4 0z" fill="#000"/></mask>'
    '<g transform="translate(32 32) rotate(-45)"><g mask="url(#wrench-jaw)">'
    '<circle cx="0" cy="-12" r="8.6" fill="#fff"/>'
    '<rect x="-3.4" y="-8" width="6.8" height="25" rx="3.4" fill="#fff"/></g></g>'
)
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

# The first steps tour's page icons, in the same style as the dock buttons
# (and the Keyboard shortcuts app's icon)
# Your computer: a screen on its stand
TOUR_COMPUTER = tela_app(
    '<path d="M27.5 43h9l1.5 5h-12z" fill="#fff" opacity=".45"/>'
    '<rect x="21" y="47" width="22" height="3.4" rx="1.7" fill="#fff"/>'
    '<rect x="14" y="16" width="36" height="27" rx="3.5" fill="#fff"/>'
    '<rect x="17.5" y="19.5" width="29" height="20" rx="1.5" fill="#4f8dff"/>'
    '<path d="M17.5 33.5L31 19.5h8L17.5 39.5z" fill="#fff" opacity=".3"/>'
)
# Keyboard shortcuts: a keyboard
TOUR_KEYBOARD = tela_app(
    '<rect x="12" y="20" width="40" height="25" rx="4" fill="#fff"/>'
    + "".join(f'<rect x="{16 + i * 6.6:.1f}" y="24" width="5" height="5" rx="1.2" fill="#4f8dff" opacity=".55"/>'
              for i in range(5))
    + "".join(f'<rect x="{19.3 + i * 6.6:.1f}" y="30.5" width="5" height="5" rx="1.2" fill="#4f8dff" opacity=".55"/>'
              for i in range(4))
    + '<rect x="22" y="37.5" width="20" height="4" rx="1.2" fill="#4f8dff"/>'
)
# Accessibility (the welcome page's row): a person, arms open
TOUR_ACCESSIBILITY = tela_app(
    '<circle cx="32" cy="18.5" r="4" fill="#fff"/>'
    '<path d="M19 26.5l13 2 13-2M32 28.5v8M32 36.5l-6 11M32 36.5l6 11" fill="none" stroke="#fff" '
    'stroke-width="3.6" stroke-linecap="round" stroke-linejoin="round"/>'
)
# Your passwords: a password field (four dots on translucent white) and a key
TOUR_PASSWORDS = tela_app(
    '<rect x="13" y="16" width="38" height="15" rx="4" fill="#fff" opacity=".45"/>'
    + "".join(f'<circle cx="{x}" cy="23.5" r="2.3" fill="#fff"/>' for x in (20, 27, 34, 41))
    + '<path d="M24 33a8 8 0 1 1 0 16a8 8 0 0 1 0-16zm0 5a3 3 0 1 0 0 6a3 3 0 0 0 0-6z'
    'M31 39.3h17v4.4h-3v4h-4v-4h-2.5v3h-4v-3H31z" fill="#fff" fill-rule="evenodd"/>'
)
# A child's first steps tour, the rows of "Your rules": the screen time (a
# clock), the time left as the panel shows it (a disc partly empty), the
# bedtime (a crescent moon), the warnings before the end (a bell), more time
# (a plus in a ring) and the protected internet (a shield, ticked)
TOUR_RING = '<circle cx="32" cy="32" r="13" fill="none" stroke="#fff" stroke-width="3.6"{}/>'
TOUR_TIME = tela_app(
    TOUR_RING.format("")
    + '<path d="M32 24.5v8l5.5 3.5" fill="none" stroke="#fff" stroke-width="3.6" stroke-linecap="round" '
    'stroke-linejoin="round"/>'
)
TOUR_DISC = tela_app(
    TOUR_RING.format(' opacity=".45"')
    + '<path d="M32 32V23.4a8.6 8.6 0 1 1-7.45 12.9z" fill="#fff"/>'
)
TOUR_BEDTIME = tela_app(
    '<path d="M35.5 17.6a14.8 14.8 0 1 0 11 19.6a11.6 11.6 0 0 1-11-19.6z" fill="#fff"/>'
    '<circle cx="43.5" cy="21.5" r="1.9" fill="#fff" opacity=".45"/>'
)
TOUR_WARNING = tela_app(
    '<path d="M32 17.5a9.5 9.5 0 0 1 9.5 9.5v6.5l3.4 5.3a1.2 1.2 0 0 1-1 1.8H20.1a1.2 1.2 0 0 1-1-1.8'
    'l3.4-5.3V27a9.5 9.5 0 0 1 9.5-9.5z" fill="#fff"/>'
    '<path d="M27.8 43.8a4.3 4.3 0 0 0 8.4 0z" fill="#fff" opacity=".45"/>'
    '<rect x="30.4" y="14" width="3.2" height="5" rx="1.6" fill="#fff"/>'
)
TOUR_MORE_TIME = tela_app(
    TOUR_RING.format(' opacity=".45"')
    + '<path d="M32 25.5v13M25.5 32h13" fill="none" stroke="#fff" stroke-width="3.6" stroke-linecap="round"/>'
)
TOUR_WEB_FILTER = tela_app(
    '<path d="M32 15.5l12.5 4.6v9.9c0 8.4-5.2 14.6-12.5 17.5c-7.3-2.9-12.5-9.1-12.5-17.5v-9.9z" '
    'fill="#fff"/>'
    '<path d="M26 31.5l4.5 4.5 7.8-8.6" fill="none" stroke="#4f8dff" stroke-width="3.6" '
    'stroke-linecap="round" stroke-linejoin="round"/>'
)
# Your phone (its launcher): a phone, its screen lit in the accent
PHONE = tela_app(
    '<rect x="21" y="13" width="22" height="38" rx="5" fill="#fff"/>'
    '<rect x="24" y="17.5" width="16" height="26.5" rx="1.8" fill="#4f8dff"/>'
    '<path d="M24 34L40 18v8.5L24 42.5z" fill="#fff" opacity=".3"/>'
    '<rect x="29" y="46" width="6" height="2.4" rx="1.2" fill="#4f8dff"/>'
)
TOUR_ICONS = {
    "sterenn-tour-accessibility": TOUR_ACCESSIBILITY,
    "sterenn-tour-passwords": TOUR_PASSWORDS,
    "sterenn-tour-computer": TOUR_COMPUTER,
    "sterenn-tour-keyboard": TOUR_KEYBOARD,
    "sterenn-tour-time": TOUR_TIME,
    "sterenn-tour-disc": TOUR_DISC,
    "sterenn-tour-bedtime": TOUR_BEDTIME,
    "sterenn-tour-warning": TOUR_WARNING,
    "sterenn-tour-more-time": TOUR_MORE_TIME,
    "sterenn-tour-web-filter": TOUR_WEB_FILTER,
}

# Control Center's Appearance page: a palette with its paint wells
PALETTE = ('M32 14C21.5 14 14 21.6 14 31.5S21.8 50 31 50c3.3 0 4.6-1.9 4.6-4.1 0-1.4-.6-2.4-.6-3.6'
           ' 0-1.9 1.5-3.3 3.4-3.3H44c3.6 0 6-2.6 6-6.6C50 22.4 42.3 14 32 14z')
PALETTE_WELLS = [(23.5, 33.5), (24.5, 24.5), (32.5, 20.5), (40.5, 24.5)]
TOOLS_APPEARANCE = tela_app(
    f'<path d="{PALETTE}" fill="#fff"/>'
    + "".join(f'<circle cx="{x}" cy="{y}" r="3.2" fill="#4f8dff"{" opacity=\".55\"" if i == 3 else ""}/>'
              for i, (x, y) in enumerate(PALETTE_WELLS))
)


# The symbolic icons of Control Center's sidebar: the glyph of each page's
# icon, alone, in one color (the app tints them), the translucent parts kept
# translucent. Drawn in the 64px space of the app icons, shown through a
# 40px window around the glyph. The accent details become holes (masks).
def mask(name, holes):
    return (f'<mask id="{name}"><rect width="64" height="64" fill="#fff"/>{holes}</mask>')


def tools_symbolic(body, defs=""):
    return ('<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="12 12 40 40">'
            + (f"<defs>{defs}</defs>" if defs else "")
            # (a mask stays white: gray would make it translucent)
            + "".join(part if part.startswith("<mask") else part.replace("#fff", SYMBOLIC_COLOR)
                      for part in re.split(r"(<mask.*?</mask>)", body))
            + "</svg>\n")


TOOLS_SYMBOLIC = {
    # Four tiles, as on a dashboard, one translucent
    "overview": tools_symbolic(
        '<rect x="16" y="16" width="14" height="14" rx="3.5" fill="#fff"/>'
        '<rect x="34" y="16" width="14" height="14" rx="3.5" fill="#fff" opacity=".45"/>'
        '<rect x="16" y="34" width="14" height="14" rx="3.5" fill="#fff"/>'
        '<rect x="34" y="34" width="14" height="14" rx="3.5" fill="#fff"/>'),
    # Two circling arrows (UPDATE)
    "updates": tools_symbolic(circle_arrow(13.5, 165, 40, width=4.6, head=6.6)
                              + circle_arrow(13.5, 345, 220, ".45", width=4.6, head=6.6)),
    # The wrench and screwdriver
    "maintenance": tools_symbolic(WRENCH),
    # A screen on its stand (TOUR_COMPUTER), the screen hollow
    "computer": tools_symbolic(
        '<path fill-rule="evenodd" d="M17.5 16h29a3.5 3.5 0 0 1 3.5 3.5v20a3.5 3.5 0 0 1-3.5 3.5h-29'
        'a3.5 3.5 0 0 1-3.5-3.5v-20a3.5 3.5 0 0 1 3.5-3.5zM18.5 20.5v18h27v-18z" fill="#fff"/>'
        '<path d="M27.5 43h9l1.5 5h-12z" fill="#fff" opacity=".45"/>'
        '<rect x="21" y="47" width="22" height="3.6" rx="1.8" fill="#fff"/>'),
    # The store's bag with the logo mark (TOUR_STORE), the handle translucent
    "software": tools_symbolic(
        '<path d="M25 24v-3a7 7 0 0 1 14 0v3" fill="none" stroke="#fff" stroke-width="3.6" '
        'stroke-linecap="round" opacity=".45"/>'
        '<path mask="url(#bag-mark)" d="M18.5 24h27a1.5 1.5 0 0 1 1.5 1.6l-1.4 19.6a3 3 0 0 1-3 2.8H21.4'
        'a3 3 0 0 1-3-2.8L17 25.6a1.5 1.5 0 0 1 1.5-1.6z" fill="#fff"/>',
        mask("bag-mark", emblem(32, 36, 7.5, "#000"))),
    # The palette (TOOLS_APPEARANCE), its wells hollow
    "appearance": tools_symbolic(
        f'<path mask="url(#wells)" d="{PALETTE}" fill="#fff"/>',
        mask("wells", "".join(f'<circle cx="{x}" cy="{y}" r="3.2" fill="#000"/>' for x, y in PALETTE_WELLS))),
    # The open book with the logo mark (DOCS), the left page translucent
    "help": tools_symbolic(
        '<path d="M32 22c-4.5-3.5-10-4.5-15-4.5v24c5 0 10.5 1 15 4.5z" fill="#fff" opacity=".45"/>'
        '<path mask="url(#book-mark)" d="M32 22c4.5-3.5 10-4.5 15-4.5v24c-5 0-10.5 1-15 4.5z" fill="#fff"/>',
        mask("book-mark", emblem(39.5, 31, 6, "#000"))),
}



# The symbol of Control Center's "Change computers" tool, on its tile and at
# the top of its page: the old computer's screen (translucent), the new one's,
# and an arrow from the first to the second. Same 64px space and 40px window
# as TOOLS_SYMBOLIC, drawn bold: the app shows it at 18 and 22 px.
def screen(x, y, w=19, h=14.5, t=4, r=2.8):
    """A screen on its stand, the screen hollow; x, y: its top left corner"""
    def n(v):
        return f"{v:g}"
    cx = x + w / 2
    side, top = w - 2 * r, h - 2 * r
    return (f'<path fill-rule="evenodd" d="M{n(x + r)} {n(y)}h{n(side)}a{r} {r} 0 0 1 {r} {r}v{n(top)}'
            f'a{r} {r} 0 0 1 -{r} {r}h-{n(side)}a{r} {r} 0 0 1 -{r} -{r}v-{n(top)}a{r} {r} 0 0 1 {r} -{r}z'
            f'M{n(x + t)} {n(y + t)}v{n(h - 2 * t)}h{n(w - 2 * t)}v-{n(h - 2 * t)}z" fill="#fff"/>'
            f'<rect x="{n(cx - 2.5)}" y="{n(y + h - 1)}" width="5" height="4.1" fill="#fff"/>'
            f'<rect x="{n(cx - 6)}" y="{n(y + h + 2.6)}" width="12" height="3" rx="1.5" fill="#fff"/>')


# (the translucent screen is one group, so that its overlapping parts are
# not darker)
TOOLS_TRANSFER = tools_symbolic(
    f'<g opacity=".45">{screen(12, 28)}</g>' + screen(33, 28)
    + '<path d="M21.5 25C22.5 13 35.5 12 40.3 19.3" fill="none" stroke="#fff" stroke-width="4" '
    'stroke-linecap="round"/>'
    '<path d="M42 25.8l-6.6-7.4h13.2z" fill="#fff" transform="rotate(-16 42 25.8)"/>')


# Icon -> names (the desktop entries of the dock buttons and of the apps
# they open). The first name gets the file, the others are links to it.
# Sterenn OS's own launchers that deal with files (Bring your things, the
# phone transfer) and the first steps tour: a white folder on the accent
# disk, its back panel with the tab in translucent white
TOUR_FILES = tela_app(
    '<path d="M15 20a2.5 2.5 0 0 1 2.5-2.5h9l3.5 3.5h17.5a2.5 2.5 0 0 1 2.5 2.5v20a2.5 2.5 0 0 1'
    '-2.5 2.5h-30a2.5 2.5 0 0 1-2.5-2.5z" fill="#fff" opacity=".45"/>'
    '<path d="M15 27.5a2.5 2.5 0 0 1 2.5-2.5h30a2.5 2.5 0 0 1 2.5 2.5v16a2.5 2.5 0 0 1'
    '-2.5 2.5h-30a2.5 2.5 0 0 1-2.5-2.5z" fill="#fff"/>'
)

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
    FIRST_STEPS_ICON.write_text(WELCOME)
    DOCS_ICON.write_text(DOCS)
    UPDATE_ICON.write_text(UPDATE)
    TOOLS_ICON.write_text(TOOLS)
    TOUR_STORE_ICON.write_text(TOUR_STORE)
    (HICOLOR_APPS / "sterenn-tools-appearance.svg").write_text(TOOLS_APPEARANCE)
    for name, icon in TOOLS_SYMBOLIC.items():
        (HICOLOR_APPS / f"sterenn-tools-{name}-symbolic.svg").write_text(icon)
    (HICOLOR_APPS / "sterenn-tools-transfer-symbolic.svg").write_text(TOOLS_TRANSFER)
    (HICOLOR_APPS / "sterenn-phone.svg").write_text(PHONE)
    # Bring your things and the phone transfer: a folder in the accent
    for name, icon in {**TOUR_ICONS, "sterenn-tour-files": TOUR_FILES}.items():
        (HICOLOR_APPS / f"{name}.svg").write_text(icon)
    (APPS / "sterenn-installer.svg").write_text(INSTALLER)


if __name__ == "__main__":
    main()
