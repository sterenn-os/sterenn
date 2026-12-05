#!/usr/bin/bash
# Rebuild the Sterenn OS wallpapers from their sources.
# Needs python3 with numpy, pillow and scipy, and node with playwright.
set -euo pipefail
cd "$(dirname "$0")"
out=../../system_files/usr/share/backgrounds/sterenn

# The logo scene: the website's header image, not in the image (kept for later)
python3 sky.py
python3 foreground.py
node render.js
python3 compose.py dark sterenn-logo-scene.jpg

# Line wallpapers: fine lines (concept.py) over the night-blue field of the
# arcs wallpaper, lighter around GLOW (shaders/field.frag), with a sky of
# small stars behind them (night_sky.py, its chart after the two arguments).
# The star trails are the stars themselves, turning around the place of the
# release wallpapers' star.
lines() {
    python3 concept.py "$1" concept.svg
    node render.js concept.svg concept.png
    SHADER_DEFINES="$2" node shaders/render.js field field.png
    [[ $# -le 2 ]] || python3 night_sky.py field.png "${@:3}"
    python3 compose.py lines "${out}/sterenn-$1.jpg" field.png concept.png
}
lines waves '' 262 38 40 1.75 0 0
lines shooting-stars '#define GLOW vec2(.05, 0.)' 48 58 150 1.93 -1.102 .68
lines star-trails '#define GLOW vec2(-.3, .1)'
rm -f field.png

# Shader wallpapers (GLSL, rendered with headless Chromium): a comet, a
# crescent planet and its moon, the Milky Way above a planet and a ringed
# planet (the file names set the order in COSMIC Settings)
for name in comet crescent milky-way ringed-planet; do
    node shaders/render.js "${name}" "${name}.png"
    python3 -c 'import sys; from PIL import Image; Image.open(sys.argv[1]).convert("RGB").save(sys.argv[2], quality=90, optimize=True)' \
        "${name}.png" "${out}/sterenn-${name}.jpg"
    rm -f "${name}.png"
done
# The logo mark, its orbit echoing outwards (the default until Sterenn OS
# Polaris)
SHADER_DEFINES="$(python3 logo_mark.py --defines)" node shaders/render.js echoes echoes.png
python3 logo_mark.py echoes.png "${out}/sterenn-arcs.jpg"
rm -f echoes.png

# The default: the wallpaper of each release, its star and constellation on a
# sky chart (release.py), up to the image's Fedora release
python3 release.py "${out}"

rm -f sky.png foreground.svg foreground.png concept.svg concept.png
