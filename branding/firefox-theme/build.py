#!/usr/bin/env python3
"""Build the Sterenn theme for Firefox: a static theme (colors and pictures,
no code).

One theme holds both looks: "theme" is the light one and "dark_theme" the
dark one. Firefox picks the dark one while the desktop is in dark mode (its
-moz-system-dark-theme media query, which follows COSMIC through the settings
portal), so it switches with COSMIC. Websites follow the theme too (Firefox's
"Website appearance: Automatic").

Dark: the night blue of the wallpaper with a few faint stars over the whole
header, and two thin orbits on the right with the logo mark riding on one of
them, as the default wallpaper's orbits around the mark. The toolbars are
slightly see-through, as COSMIC's frosted glass, so the stars and the orbits
show behind them; the selected tab, the address bar and the menus stay
opaque. Light: COSMIC's light colors with the orbits alone, in the light
theme's accent, and the mark in its colors for light backgrounds. The accents are those of the COSMIC themes that
build_files/theme writes: #4f8dff (dark) and #1d47c4 (light), with COSMIC's
own text color on them for highlights (selected text, the selected address
bar suggestion, the sidebar's selected row).

Firefox draws the pictures behind the header, from its top: the stars repeat
across the window's width, the orbits stay at the right end, past the
address bar.

Firefox installs only add-ons signed by Mozilla, themes included. The image
ships the signed file, system_files/usr/share/sterenn/firefox/sterenn-theme.xpi,
made by .github/workflows/sign-firefox-theme.yml from this script's output.
Any change here needs a new VERSION (Mozilla signs each version once) and a
new signed file. Firefox installs a newer version when it starts and turns it
on, also for users who picked another theme, so change the version only when
the theme changes.

Usage: python3 build.py OUTPUT_DIR      (writes the theme's files)
       python3 build.py --check XPI     (fails when XPI is not signed, or
       its files differ from this script's, e.g. a change here that was not
       followed by a new signed file)
"""
import json
import math
import pathlib
import random
import sys
import zipfile

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1] / "logo"))
import mark  # noqa: E402  (the logo mark, ../logo/mark.py)

ID = "theme@sterenn-os.github.io"
VERSION = "1.0"

DARK_ACCENT = "#4f8dff"
LIGHT_ACCENT = "#1d47c4"

DARK = {
    # The wallpaper's night blue, deeper than COSMIC's slate window color
    "frame": "#0e1830",
    "frame_inactive": "#0e1830",
    "tab_background_text": "#c3cde3",
    "tab_selected": "#263760",
    "tab_text": "#ffffff",
    "tab_line": DARK_ACCENT,
    "tab_loading": DARK_ACCENT,
    # About #18243f over the frame, with the stars showing through
    "toolbar": "rgba(28, 40, 70, 0.72)",
    "toolbar_text": "#e9eef6",
    "bookmark_text": "#e9eef6",
    "icons": "#e9eef6",
    "icons_attention": DARK_ACCENT,
    "button_background_hover": "rgba(255, 255, 255, 0.10)",
    "button_background_active": "rgba(255, 255, 255, 0.16)",
    "toolbar_bottom_separator": "#070d1c",
    "toolbar_vertical_separator": "#2c3a5c",
    "toolbar_field": "#0b1328",
    "toolbar_field_text": "#ffffff",
    "toolbar_field_focus": "#0b1328",
    "toolbar_field_text_focus": "#ffffff",
    "toolbar_field_border_focus": DARK_ACCENT,
    "toolbar_field_highlight": DARK_ACCENT,
    "toolbar_field_highlight_text": "#070d1a",
    "popup": "#18243f",
    "popup_text": "#ffffff",
    "popup_border": "#2c3a5c",
    "popup_highlight": DARK_ACCENT,
    "popup_highlight_text": "#070d1a",
    "sidebar": "#0e1830",
    "sidebar_text": "#ffffff",
    "sidebar_border": "#2c3a5c",
    "sidebar_highlight": DARK_ACCENT,
    "sidebar_highlight_text": "#070d1a",
    "ntp_background": "#0e1830",
    "ntp_card_background": "#18243f",
    "ntp_text": "#ffffff",
}

# COSMIC's light theme: background #d3d8e0, primary #e6ebf3, secondary #fafcff
LIGHT = {
    "frame": "#d3d8e0",
    "frame_inactive": "#d3d8e0",
    "tab_background_text": "#2b313b",
    "tab_selected": "#fafcff",
    "tab_text": "#0d1118",
    "tab_line": LIGHT_ACCENT,
    "tab_loading": LIGHT_ACCENT,
    # About #e6e9ee over the frame, with the orbits showing through
    "toolbar": "rgba(255, 255, 255, 0.45)",
    "toolbar_text": "#1b212b",
    "bookmark_text": "#1b212b",
    "icons": "#1b212b",
    "icons_attention": LIGHT_ACCENT,
    "button_background_hover": "rgba(0, 0, 0, 0.07)",
    "button_background_active": "rgba(0, 0, 0, 0.12)",
    "toolbar_bottom_separator": "#c4c9d1",
    "toolbar_vertical_separator": "#b8bcc3",
    "toolbar_field": "#d6dbe3",
    "toolbar_field_text": "#0d1118",
    "toolbar_field_focus": "#fafcff",
    "toolbar_field_text_focus": "#0d1118",
    "toolbar_field_border_focus": LIGHT_ACCENT,
    "toolbar_field_highlight": LIGHT_ACCENT,
    "toolbar_field_highlight_text": "#f0f5ff",
    "popup": "#fafcff",
    "popup_text": "#0d1118",
    "popup_border": "#b8bcc3",
    "popup_highlight": LIGHT_ACCENT,
    "popup_highlight_text": "#f0f5ff",
    "sidebar": "#e6ebf3",
    "sidebar_text": "#0d1118",
    "sidebar_border": "#b8bcc3",
    "sidebar_highlight": LIGHT_ACCENT,
    "sidebar_highlight_text": "#f0f5ff",
    "ntp_background": "#e6ebf3",
    "ntp_card_background": "#fafcff",
    "ntp_text": "#0d1118",
}

# The header: tab strip (44 px), toolbar (40 px) and bookmarks toolbar (32 px)
HEADER = 120


def svg(width, height, body):
    return (f'<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" '
            f'viewBox="0 0 {width} {height}">\n{body}</svg>\n').encode()


def stars():
    """A strip of small, faint stars, a few of them a little brighter. Fixed
    seed: the same strip on every build."""
    width = 1200
    rng = random.Random(5)
    colors = ("#ffffff", "#dfe8ff", "#c3d6ff")
    sizes = (0.5, 0.55, 0.6, 0.7, 0.75, 0.85, 1.0, 1.25)
    dots = []
    for _ in range(70):
        x = rng.uniform(0, width)
        y = rng.uniform(2, HEADER - 2)
        r = sizes[int(rng.random() * len(sizes))]
        opacity = rng.uniform(0.18, 0.45) if r < 0.9 else rng.uniform(0.4, 0.7)
        color = colors[int(rng.random() * len(colors))]
        dots.append(f'<circle cx="{x:.1f}" cy="{y:.1f}" r="{r}" fill="{color}" '
                    f'fill-opacity="{opacity:.2f}"/>\n')
    return svg(width, HEADER, "".join(dots))


# The logo mark riding on the inner orbit: its radius in pixels, and its gaps
# (logo units), a little wider than the full-size mark's so they stay open at
# this size
MARK_RADIUS = 6.5
MARK_GAP = 8.0


def orbit(color, inner, outer, mark_colors):
    """Two thin, tilted orbits and the logo mark on the inner one; inner and
    outer are the lines' opacities."""
    width = 760
    cx, cy, rx, ry, tilt = 420, 44, 330, 40, -7
    rotate = f'transform="rotate({tilt} {cx} {cy})"'
    lines = (
        f'<ellipse cx="{cx}" cy="{cy}" rx="{rx + 46}" ry="{ry + 16}" {rotate} fill="none" '
        f'stroke="{color}" stroke-opacity="{outer}" stroke-width="1.2"/>\n'
        f'<ellipse cx="{cx}" cy="{cy}" rx="{rx}" ry="{ry}" {rotate} fill="none" '
        f'stroke="{color}" stroke-opacity="{inner}" stroke-width="1.4"/>\n'
    )
    # The mark, on the far side of the inner orbit: in the tab strip, left of
    # the window buttons
    t, a = math.radians(-110), math.radians(tilt)
    px, py = rx * math.cos(t), ry * math.sin(t)
    x = cx + px * math.cos(a) - py * math.sin(a)
    y = cy + px * math.sin(a) + py * math.cos(a)
    planet = (f'<g transform="translate({x:.1f} {y:.1f}) scale({MARK_RADIUS / mark.R:.4f})">'
              f'{mark.svg(mark_colors, MARK_GAP)}</g>\n')
    return svg(width, HEADER, lines + planet)


def files():
    """The theme's files, by path inside the add-on."""
    manifest = {
        "manifest_version": 2,
        "name": "Sterenn",
        "version": VERSION,
        "description": "The colors of Sterenn OS, in light and dark mode.",
        "browser_specific_settings": {
            "gecko": {"id": ID, "strict_min_version": "128.0"},
        },
        "theme": {
            "colors": LIGHT,
            "images": {"additional_backgrounds": ["orbit-light.svg"]},
            "properties": {
                "additional_backgrounds_alignment": ["right top"],
                "additional_backgrounds_tiling": ["no-repeat"],
            },
        },
        "dark_theme": {
            "colors": DARK,
            "images": {"additional_backgrounds": ["orbit-dark.svg", "stars.svg"]},
            "properties": {
                "additional_backgrounds_alignment": ["right top", "left top"],
                "additional_backgrounds_tiling": ["no-repeat", "repeat-x"],
            },
        },
    }
    return {
        # Without a final newline: the signed file has none
        "manifest.json": json.dumps(manifest, indent=2).encode(),
        "orbit-dark.svg": orbit(DARK_ACCENT, 0.6, 0.28, mark.COLORS),
        "orbit-light.svg": orbit(LIGHT_ACCENT, 0.5, 0.22, mark.COLORS_LIGHT),
        "stars.svg": stars(),
    }


def check(xpi):
    """Fail unless xpi is signed and holds exactly the theme's files."""
    wanted = files()
    with zipfile.ZipFile(xpi) as archive:
        names = set(archive.namelist())
        signature = {n for n in names if n.startswith("META-INF/")}
        problems = []
        if not {"META-INF/cose.sig", "META-INF/mozilla.rsa"} & signature:
            problems.append("not signed by Mozilla (no META-INF/cose.sig or mozilla.rsa)")
        content = names - signature
        if content != set(wanted):
            problems.append(f"holds {sorted(content)}, the theme is {sorted(wanted)}")
        for name in sorted(content & set(wanted)):
            if archive.read(name) != wanted[name]:
                problems.append(f"{name} differs from build.py's")
    if problems:
        sys.exit(f"{xpi}: " + "; ".join(problems)
                 + ". Sign the theme again: see .github/workflows/sign-firefox-theme.yml")
    print(f"{xpi}: signed, version {VERSION}, same files as build.py")


def main():
    if len(sys.argv) == 3 and sys.argv[1] == "--check":
        check(sys.argv[2])
    elif len(sys.argv) == 2 and not sys.argv[1].startswith("-"):
        out = pathlib.Path(sys.argv[1])
        out.mkdir(parents=True, exist_ok=True)
        for name, data in files().items():
            (out / name).write_bytes(data)
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main()
