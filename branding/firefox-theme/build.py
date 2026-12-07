#!/usr/bin/env python3
"""Build the Sterenn theme for Firefox: a static theme (colors and pictures).

One theme holds both looks; Firefox picks "dark_theme" while COSMIC is dark.
The colors are those of the frosted Sterenn OS windows over the wallpaper,
and the tab strip carries what every release wallpaper shares: the star
with its four rays and its circles, seen in perspective, on a sky of small
stars. Nothing in it belongs to one release, so it needs no new version when
the wallpaper changes. The drawing stays in the tab strip, clear of the
address bar and the buttons (the toolbars are nearly opaque). Made for Firefox 157 and later
(the "Nova" look: no shadow under the selected tab, backgrounds_area).

Firefox installs only add-ons signed by Mozilla: sign-firefox-theme.yml has
this output signed into system_files/usr/share/sterenn/firefox/
sterenn-theme.xpi. Each change needs a new VERSION (Mozilla signs each once),
and Firefox turns a new version on even for users who picked another theme.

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

ID = "theme@sterenn-os.github.io"
VERSION = "2.0"

DARK = {
    # The glass of Sterenn OS windows over the wallpaper
    "frame": "#142c68",
    "frame_inactive": "#1a2b57",
    "tab_background_text": "#c9d6f5",
    # Lighter than the frame and ringed with the logo's cyan: Firefox draws
    # no shadow under the selected tab
    "tab_selected": "#2b4689",
    "tab_text": "#ffffff",
    "tab_line": "rgba(127, 224, 255, 0.55)",
    "tab_loading": "#7fe0ff",
    # About #1c3577 over the frame: the drawing only shows through faintly
    "toolbar": "rgba(29, 55, 122, 0.86)",
    "toolbar_text": "#eef3ff",
    "bookmark_text": "#eef3ff",
    "icons": "#eef3ff",
    "icons_attention": "#7fe0ff",
    "button_background_hover": "rgba(255, 255, 255, 0.10)",
    "button_background_active": "rgba(255, 255, 255, 0.17)",
    "toolbar_bottom_separator": "rgba(4, 12, 40, 0.55)",
    "toolbar_vertical_separator": "rgba(160, 200, 255, 0.20)",
    "toolbar_field": "#10245a",
    "toolbar_field_border": "rgba(160, 200, 255, 0.20)",
    "toolbar_field_text": "#ffffff",
    "toolbar_field_focus": "#0e2054",
    "toolbar_field_text_focus": "#ffffff",
    "toolbar_field_border_focus": "#4f8dff",
    "toolbar_field_highlight": "rgba(79, 141, 255, 0.60)",
    "toolbar_field_highlight_text": "#ffffff",
    "popup": "#18326f",
    "popup_text": "#ffffff",
    "popup_border": "rgba(160, 200, 255, 0.20)",
    "popup_highlight": "#2b4689",
    "popup_highlight_text": "#ffffff",
    "sidebar": "#1b3576",
    "sidebar_text": "#ffffff",
    "sidebar_border": "rgba(4, 12, 40, 0.55)",
    "ntp_background": "#132a63",
    "ntp_card_background": "#213d80",
    "ntp_text": "#ffffff",
}

# The light glass of Sterenn OS windows, the drawing in blue ink
LIGHT = {
    "frame": "#c6d0e4",
    "frame_inactive": "#ccd2de",
    "tab_background_text": "#1f2a44",
    "tab_selected": "#f6f8fd",
    "tab_text": "#0b1530",
    "tab_line": "rgba(29, 71, 196, 0.35)",
    "tab_loading": "#1d47c4",
    # About #e4eaf6 over the frame
    "toolbar": "rgba(236, 241, 250, 0.80)",
    "toolbar_text": "#16213b",
    "bookmark_text": "#16213b",
    "icons": "#16213b",
    "icons_attention": "#1d47c4",
    "button_background_hover": "rgba(13, 30, 80, 0.08)",
    "button_background_active": "rgba(13, 30, 80, 0.14)",
    "toolbar_bottom_separator": "rgba(29, 63, 168, 0.16)",
    "toolbar_vertical_separator": "rgba(29, 63, 168, 0.20)",
    "toolbar_field": "#fbfcff",
    "toolbar_field_border": "rgba(29, 63, 168, 0.20)",
    "toolbar_field_text": "#0b1530",
    "toolbar_field_focus": "#ffffff",
    "toolbar_field_text_focus": "#0b1530",
    "toolbar_field_border_focus": "#1d47c4",
    "toolbar_field_highlight": "rgba(29, 71, 196, 0.25)",
    "toolbar_field_highlight_text": "#0b1530",
    "popup": "#f8faff",
    "popup_text": "#0b1530",
    "popup_border": "rgba(29, 63, 168, 0.18)",
    "popup_highlight": "#dbe5f8",
    "popup_highlight_text": "#0b1530",
    "sidebar": "#e4eaf5",
    "sidebar_text": "#0b1530",
    "sidebar_border": "rgba(29, 63, 168, 0.16)",
    "ntp_background": "#e9eef8",
    "ntp_card_background": "#ffffff",
    "ntp_text": "#0b1530",
}

# The top toolbars of Firefox 157: tab strip, navigation and bookmarks
TAB_STRIP, HEADER = 42, 118
# The drawing, anchored to the window's top right corner
WIDTH, HEIGHT = 900, 160
# The star: left of "List all tabs" and the window buttons, in the middle of
# the tab strip
STAR = (WIDTH - 262, 21)
# Its circles seen in perspective: half axes and line opacity, nearest first
RINGS = ((132, 13, .56), (262, 27, .42), (410, 43, .29), (580, 60, .18))


def svg(body, width=WIDTH, height=HEIGHT, defs=""):
    return (f'<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" '
            f'viewBox="0 0 {width} {height}">\n<defs>{defs}</defs>\n{body}</svg>\n').encode()


def rgb(color):
    return [int(color[i:i + 2], 16) for i in (1, 3, 5)]


def mix(a, b, t):
    return "#" + "".join(f"{round(x + (y - x) * t):02x}" for x, y in zip(rgb(a), rgb(b)))


def tint(bv):
    """A star's color from its B-V, blue-white to gold (as the wallpaper's
    night_sky.tint)."""
    knots = (-.3, 0., .4, .8, 1.2, 1.6)
    channels = ((.78, .86, .98, 1., 1., 1.), (.86, .91, .97, .96, .92, .88), (1., 1., 1., .92, .84, .76))
    bv = min(max(bv, knots[0]), knots[-1])
    i = next(i for i in range(1, len(knots)) if bv <= knots[i])
    t = (bv - knots[i - 1]) / (knots[i] - knots[i - 1])
    return "#" + "".join(f"{round((c[i - 1] + (c[i] - c[i - 1]) * t) * 255):02x}" for c in channels)


def dust(seed, count, width, dark, faint=False, keep=()):
    """Small stars, most of them faint as in the real sky, sized and lit by
    magnitude, none within keep's circles (x, y, radius). Fixed seed: the
    same sky on every build."""
    rng = random.Random(seed)
    dots = []
    for _ in range(count):
        x, y = rng.uniform(0, width), rng.uniform(2, HEADER - 2)
        mag = 8.2 - 5.2 * (1 - rng.random() ** .35)
        warm = rng.random()
        if any(math.hypot(x - kx, y - ky) < kr for kx, ky, kr in keep):
            continue
        shine = min(max((7.6 - mag) / 4.6, 0.), 1.) * (.5 if faint else 1.)
        r = .38 + .78 * shine ** 1.4
        if dark:
            color = tint(.2 + warm) if warm < .35 else "#eef3ff"
            alpha = .16 + .62 * shine
        else:
            color = "#2f6bff" if warm < .3 else "#1d3fa8"
            alpha = .10 + .40 * shine
        dots.append(f'<circle cx="{x:.1f}" cy="{y:.1f}" r="{r:.2f}" fill="{color}" fill-opacity="{alpha:.2f}"/>\n')
    return "".join(dots)


def star(dark):
    """The star of the release wallpapers: a bright heart, four rays as thin
    as a hair fading out, a soft breath of light. In light mode, a crisp ink
    star on a pale halo."""
    x, y = STAR
    across, up = 118, 48      # half lengths of the rays
    if dark:
        core, ray, halo, glow, halo_a, glow_a = "#ffffff", "#eef3ff", "#eef3ff", mix("#4f8dff", "#cfe0ff", .45), .55, .16
        heart = 2.1
    else:
        # without a glow to carry it, a larger heart
        core, ray, halo, glow, halo_a, glow_a = "#1d3fa8", "#2f6bff", "#ffffff", "#7fb3ff", .85, .22
        heart = 2.4

    def fade(name, vertical):
        end = 'x2="0" y2="1"' if vertical else ""
        edge = (.40, .60) if vertical else (.42, .58)
        return (f'<linearGradient id="{name}" {end}><stop offset="0" stop-color="{ray}" stop-opacity="0"/>'
                f'<stop offset="{edge[0]}" stop-color="{ray}" stop-opacity=".3"/>'
                f'<stop offset=".5" stop-color="{ray}" stop-opacity=".95"/>'
                f'<stop offset="{edge[1]}" stop-color="{ray}" stop-opacity=".3"/>'
                f'<stop offset="1" stop-color="{ray}" stop-opacity="0"/></linearGradient>')

    defs = (f'<radialGradient id="glow"><stop offset="0" stop-color="{glow}" stop-opacity="{glow_a}"/>'
            f'<stop offset="1" stop-color="{glow}" stop-opacity="0"/></radialGradient>'
            f'<radialGradient id="halo"><stop offset="0" stop-color="{halo}" stop-opacity="{halo_a}"/>'
            f'<stop offset=".35" stop-color="{halo}" stop-opacity="{halo_a / 4:.3f}"/>'
            f'<stop offset="1" stop-color="{halo}" stop-opacity="0"/></radialGradient>'
            + fade("across", False) + fade("up", True))
    body = (f'<circle cx="{x}" cy="{y}" r="70" fill="url(#glow)"/>\n'
            f'<circle cx="{x}" cy="{y}" r="16" fill="url(#halo)"/>\n'
            f'<rect x="{x - across}" y="{y - .4}" width="{2 * across}" height=".8" fill="url(#across)"/>\n'
            f'<rect x="{x - .4}" y="{y - up}" width=".8" height="{2 * up}" fill="url(#up)"/>\n'
            f'<circle cx="{x}" cy="{y}" r="{heart}" fill="{core}"/>\n')
    return defs, body


def rings(dark):
    """The wallpaper's circles around the star, laid down to fit the strip:
    hair-thin, cyan on the far side to blue on the near side, fading out.
    The near side of the larger ones passes behind the toolbars."""
    x, y = STAR
    top, bottom, weight = ("#5fe3ff", "#4f8dff", 1.) if dark else ("#3ea6ec", "#1d47c4", .85)
    defs, body = "", ""
    for i, (rx, ry, alpha) in enumerate(RINGS, 1):
        defs += (f'<linearGradient id="ring{i}" gradientUnits="userSpaceOnUse" x1="0" y1="{y - ry}" x2="0" '
                 f'y2="{y + ry}"><stop offset="0" stop-color="{top}"/><stop offset="1" stop-color="{bottom}"/>'
                 f'</linearGradient>')
        body += (f'<ellipse cx="{x}" cy="{y}" rx="{rx}" ry="{ry}" transform="rotate(-4 {x} {y})" fill="none" '
                 f'stroke="url(#ring{i})" stroke-opacity="{alpha * weight:.2f}" stroke-width="1"/>\n')
    return defs, body


def drawing(dark):
    """The star and its circles on a few brighter small stars."""
    ring_defs, circles = rings(dark)
    star_defs, bright = star(dark)
    sky_near = dust(7, 26, WIDTH, dark, keep=[(STAR[0], STAR[1], 22)])
    return svg(sky_near + circles + bright, defs=ring_defs + star_defs)


def sky(dark):
    """Faint small stars across the whole header, tiled sideways."""
    return svg(dust(45 if dark else 46, 60, 1600, dark, faint=True), width=1600)


def files():
    """The theme's files, by path inside the add-on."""
    def look(colors, mode):
        return {
            "colors": colors,
            "images": {"additional_backgrounds": [f"star-{mode}.svg", f"sky-{mode}.svg"]},
            "properties": {
                "additional_backgrounds_alignment": ["right top", "left top"],
                "additional_backgrounds_tiling": ["no-repeat", "repeat-x"],
                # Not behind the sidebar and vertical tabs, which take the
                # frame color
                "backgrounds_area": "top_toolbars",
            },
        }

    manifest = {
        "manifest_version": 2,
        "name": "Sterenn",
        "version": VERSION,
        "description": "The colors of Sterenn OS, in light and dark mode.",
        "browser_specific_settings": {
            "gecko": {"id": ID, "strict_min_version": "157.0"},
        },
        "theme": look(LIGHT, "light"),
        "dark_theme": look(DARK, "dark"),
    }
    return {
        # Without a final newline: the signed file has none
        "manifest.json": json.dumps(manifest, indent=2).encode(),
        "star-dark.svg": drawing(True),
        "star-light.svg": drawing(False),
        "sky-dark.svg": sky(True),
        "sky-light.svg": sky(False),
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
