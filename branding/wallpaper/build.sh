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

# The logo scene: the website's header image, not in the image
py sky.py
py foreground.py
node render.js
py compose.py dark sterenn-logo-scene.jpg

# Line wallpapers: fine lines (concept.py) over a field of their own
# (field.py), the shooting stars with a sky of fine small stars behind them,
# fading toward the horizon (night_sky.py, its chart and options after the
# name). The star trails are the stars themselves, turning around the place
# of the release wallpapers' star.
lines() {
    py concept.py "$1" concept.svg
    node render.js concept.svg concept.png
    py field.py "$1" field.png
    [[ $# -le 1 ]] || py night_sky.py field.png "${@:2}"
    py compose.py lines "${out}/sterenn-$1.jpg" field.png concept.png
}
lines shooting-stars 48 58 150 1.93 -1.102 .68 --to 7.8 --size .66 --gain .85 --fade -.36 .15
lines star-trails
rm -f field.png

# Painted wallpapers (painted.py): big simple shapes modeled by light, each
# in its own single hue (the file names set the order in COSMIC Settings)
for name in aurora comet crescent ringed-planet solar-eclipse supernova; do
    py painted.py "${name}" "${out}/sterenn-${name}.jpg"
done

# The default: the wallpaper of each release, its star and constellation on a
# sky chart (release.py), up to the image's Fedora release
py release.py "${out}"
# The same constellations, which the first steps tour draws when it opens
py release.py --figures >../../build_files/first_steps/res/release-figures.json

rm -f sky.png foreground.svg foreground.png concept.svg concept.png
