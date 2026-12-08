#!/usr/bin/bash
# Rebuild the Sterenn OS wallpapers from their sources.
# Needs uv (or python3 with numpy, pillow and scipy), and node with playwright.
set -euo pipefail
cd "$(dirname "$0")"
out=../../system_files/usr/share/backgrounds/sterenn

# With uv, each script runs with the library versions of its header (PEP
# 723), the ones that drew the wallpapers of the repository
py() {
    if command -v uv >/dev/null; then
        uv run --no-project --quiet "$@"
    else
        python3 "$@"
    fi
}

# The logo scene: the website's header image, not in the image (kept for later)
py sky.py
py foreground.py
node render.js
py compose.py dark sterenn-logo-scene.jpg

# Line wallpapers: fine lines (concept.py) over a field of their own
# (field.py), the shooting stars with a sky of fine small stars behind them,
# fading towards the horizon (night_sky.py, its chart and options after the
# name). The waves have no stars, the star trails are the stars themselves,
# turning around the place of the release wallpapers' star.
lines() {
    py concept.py "$1" concept.svg
    node render.js concept.svg concept.png
    py field.py "$1" field.png
    [[ $# -le 1 ]] || py night_sky.py field.png "${@:2}"
    py compose.py lines "${out}/sterenn-$1.jpg" field.png concept.png
}
lines waves
lines shooting-stars 48 58 150 1.93 -1.102 .68 --to 7.8 --size .66 --gain .85 --fade -.36 .15
lines star-trails
rm -f field.png

# Shader wallpapers (GLSL, rendered with headless Chromium): a comet, a
# crescent planet and its moon, the Milky Way above a planet and a ringed
# planet, each in its own colours (shaders/NAME.palette.glsl; the file names
# set the order in COSMIC Settings)
for name in comet crescent milky-way ringed-planet; do
    node shaders/render.js "${name}" "${name}.png"
    py compose.py jpeg "${out}/sterenn-${name}.jpg" "${name}.png"
    rm -f "${name}.png"
done
# The logo mark, its orbit echoing outwards, on a slate-blue field
# (shaders/echoes.palette.glsl; the default until Sterenn OS Polaris)
SHADER_DEFINES="$(py logo_mark.py --defines)" node shaders/render.js echoes echoes.png
py logo_mark.py echoes.png "${out}/sterenn-arcs.jpg"
rm -f echoes.png

# The default: the wallpaper of each release, its star and constellation on a
# sky chart (release.py), up to the image's Fedora release
py release.py "${out}"

rm -f sky.png foreground.svg foreground.png concept.svg concept.png
