#!/usr/bin/bash
# Checks sterenn-migrate-defaults on a made-up account and image defaults.
# Run by 99-tests.sh. Also runs outside the image:
#   build_files/migrate-defaults-test.sh system_files/usr/libexec/sterenn-migrate-defaults
set -euo pipefail

SCRIPT="$(realpath "${1:-/usr/libexec/sterenn-migrate-defaults}")"
WORK="$(mktemp -d)"
trap 'rm -rf "${WORK}"' EXIT
export STERENN_DEFAULTS_DIR="${WORK}/defaults"
export STERENN_MANIFEST="${WORK}/defaults.list"
export STERENN_PREVIOUS="${WORK}/previous.list"
export HOME="${WORK}/home"
unset XDG_CONFIG_HOME XDG_STATE_HOME
CONFIG="${HOME}/.config/cosmic"
# GSettings keys are not part of this test
mkdir -p "${WORK}/bin"
printf '#!/bin/sh\necho "\x27default\x27"\n' >"${WORK}/bin/gsettings"
chmod +x "${WORK}/bin/gsettings"
export PATH="${WORK}/bin:${PATH}"

fail() { echo "migrate-defaults-test: $*" >&2; exit 1; }
put() { # file value
    mkdir -p "$(dirname "$1")"
    printf '%s' "$2" >"$1"
}
image() { # path value: an image default
    put "${STERENN_DEFAULTS_DIR}/$1" "$2"
}
account() { # path value: the account's own copy
    put "${CONFIG}/$1" "$2"
}
manifest() {
    "${SCRIPT}" --manifest >"${STERENN_MANIFEST}"
}
migrate() { "${SCRIPT}" --user; }
kept() { [[ "$(cat "${CONFIG}/$1")" == "$2" ]] || fail "$1 should be kept as $2"; }
gone() { [[ ! -e "${CONFIG}/$1" ]] || fail "$1 should follow the image default"; }

ICONS=com.system76.CosmicTk/v1/icon_theme
FONT=com.system76.CosmicTk/v1/interface_font
DOCK=com.system76.CosmicAppList/v1/favorites
ACCENT=com.system76.CosmicTheme.Dark.Builder/v2/accent
BG=com.system76.CosmicTheme.Dark.Builder/v2/bg_color
LACCENT=com.system76.CosmicTheme.Light.Builder/v2/accent
LBG=com.system76.CosmicTheme.Light.Builder/v2/bg_color
XKB=com.system76.CosmicComp/v1/xkb_config

# An image from before: COSMIC's default icons, teal theme, a dock
image "${ICONS}" '"sterenn"'
image "${FONT}" '"Open Sans"'
image "${DOCK}" '["firefox"]'
image "${ACCENT}" 'Some("#63D0DF")'
image "${BG}" 'None'
image "${LACCENT}" 'Some("#00525A")'
image "${LBG}" 'None'
image "${XKB}" '(layout: "us")'
# Fedora's packaged icon theme default, and a built-in one
mkdir -p "${WORK}/previous/com.system76.CosmicTk/v1"
printf '"Cosmic"' >"${WORK}/previous/${ICONS}"
"${SCRIPT}" --hash-tree "${WORK}/previous" >"${STERENN_PREVIOUS}"
manifest

# The account: icons from the old built-in default (no choice), a font of the
# user's own, a dock equal to the default written in another format, the
# dark theme copied by the first-run assistant, a light theme with the
# user's own accent, and the installer keyboard layout
account "${ICONS}" '"Cosmic"'
account "${FONT}" '"Fira Sans"'
account "${DOCK}" $'[\n    "firefox",\n]'
account "${ACCENT}" 'Some("#63D0DF")'
account "${BG}" 'None'
account "${LACCENT}" 'Some("#FF00FF")'
account "${LBG}" 'None'
account "${XKB}" '(layout: "us")'

migrate
gone "${ICONS}"      # previous default
kept "${FONT}" '"Fira Sans"'
gone "${DOCK}"       # current default, other format
gone "${ACCENT}"     # whole dark theme was a default
gone "${BG}"
[[ ! -d "${CONFIG}/com.system76.CosmicTheme.Dark.Builder" ]] || fail "empty theme directory left"
kept "${LACCENT}" 'Some("#FF00FF")'  # light theme: user's own accent, kept as a whole
kept "${LBG}" 'None'
kept "${XKB}" '(layout: "us")'       # set from the installer, never touched
grep -q '^manifest ' "${HOME}/.local/state/sterenn/defaults.list" || fail "no state written"

# The user then picks values equal to defaults again: with no image change,
# nothing is looked at
account "${ICONS}" '"Cosmic"'
account "${DOCK}" '["firefox"]'
migrate
kept "${ICONS}" '"Cosmic"'
kept "${DOCK}" '["firefox"]'

# An update changes the dock and the dark accent: the dock copy equal to the
# default the account had is reset, the icons (default unchanged) are kept
image "${DOCK}" '["org.mozilla.firefox"]'
image "${ACCENT}" 'Some("#4F8DFF")'
manifest
account "${ACCENT}" 'Some("#63D0DF")'
account "${BG}" 'None'
migrate
gone "${DOCK}"
kept "${ICONS}" '"Cosmic"'
gone "${ACCENT}"
gone "${BG}"

# A dock of the user's own survives the next change
account "${DOCK}" '["org.mozilla.firefox", "org.gnome.Calculator"]'
image "${DOCK}" '["org.mozilla.firefox", "com.system76.CosmicTerm"]'
manifest
migrate
kept "${DOCK}" '["org.mozilla.firefox", "org.gnome.Calculator"]'

# A wallpaper taken out of the image: the account moves to its replacement,
# in the settings of both themes, in a theme COSMIC Settings keeps for it and
# in cosmic-bg's state. Another wallpaper is left alone.
read -r OLD_WP NEW_WP < <("${SCRIPT}" --replaced-wallpapers | head -n 1)
[[ -n "${NEW_WP}" && ! -e "${OLD_WP}" ]] || fail "no replaced wallpaper to test"
WP=com.system76.CosmicBackground/v1/all
WP_DARK=com.system76.CosmicBackground.Dark/v1/all
WP_OUTPUT=com.system76.CosmicBackground/v1/output.Virtual-1
WP_KEPT=com.system76.CosmicThemeBundle.custom-dark.Background/v1/base
WP_STATE="${HOME}/.local/state/cosmic/com.system76.CosmicBackground/v1/wallpapers"
account "${WP}" "(output: \"all\", source: Path(\"${OLD_WP}\"))"
account "${WP_DARK}" "(output: \"all\", source: Path(\"${OLD_WP}\"))"
account "${WP_OUTPUT}" '(output: "Virtual-1", source: Path("/home/me/Pictures/cat.jpg"))'
account "${WP_KEPT}" "(output: \"all\", source: Path(\"${OLD_WP}\"))"
put "${WP_STATE}" "[(\"Virtual-1\", Path(\"${OLD_WP}\"))]"
migrate
kept "${WP}" "(output: \"all\", source: Path(\"${NEW_WP}\"))"
kept "${WP_DARK}" "(output: \"all\", source: Path(\"${NEW_WP}\"))"
kept "${WP_OUTPUT}" '(output: "Virtual-1", source: Path("/home/me/Pictures/cat.jpg"))'
kept "${WP_KEPT}" "(output: \"all\", source: Path(\"${NEW_WP}\"))"
[[ "$(cat "${WP_STATE}")" == "[(\"Virtual-1\", Path(\"${NEW_WP}\"))]" ]] || fail "wallpaper state not moved"

# An icon theme taken out of the image: the account's theme, its builder and
# a theme COSMIC Settings keeps for it move to the replacement. Another icon
# theme is left alone, and so is one the user installed under that name.
IFS='|' read -r OLD_IT NEW_IT < <("${SCRIPT}" --replaced-icon-themes | head -n 1)
[[ -n "${NEW_IT}" && ! -e "/usr/share/icons/${OLD_IT}" ]] || fail "no replaced icon theme to test"
IT_DARK=com.system76.CosmicTheme.Dark/v2/icon_theme
IT_BUILDER=com.system76.CosmicTheme.Dark.Builder/v2/icon_theme
IT_KEPT=com.system76.CosmicThemeBundle.universe-green-dark.Theme/v2/base
IT_LIGHT=com.system76.CosmicTheme.Light/v2/icon_theme
account "${IT_DARK}" "\"${OLD_IT}\""
account "${IT_BUILDER}" "\"${OLD_IT}\""
account "${IT_KEPT}" "(name: \"Universe Green Dark\", icon_theme: \"${OLD_IT}\")"
account "${IT_LIGHT}" '"Papirus"'
migrate
kept "${IT_DARK}" "\"${NEW_IT}\""
kept "${IT_BUILDER}" "\"${NEW_IT}\""
kept "${IT_KEPT}" "(name: \"Universe Green Dark\", icon_theme: \"${NEW_IT}\")"
kept "${IT_LIGHT}" '"Papirus"'
mkdir -p "${HOME}/.local/share/icons/${OLD_IT}"
account "${IT_DARK}" "\"${OLD_IT}\""
migrate
kept "${IT_DARK}" "\"${OLD_IT}\""
rm -r "${HOME}/.local/share/icons/${OLD_IT}"

# An app the image moved in the dock (MOVED_FAVORITES): in a dock of the
# user's own where it was pinned at the end, it moves to the image's place,
# once. Moved back by the user, it stays there
rm -f "${HOME}/.local/state/sterenn/moved-favorites"
account "${DOCK}" $'[\n    "org.mozilla.firefox",\n    "org.gnome.Calculator",\n    "io.github.sterenn_os.Tools",\n]'
migrate
kept "${DOCK}" $'[\n    "io.github.sterenn_os.Tools",\n    "org.mozilla.firefox",\n    "org.gnome.Calculator",\n]'
account "${DOCK}" $'[\n    "org.mozilla.firefox",\n    "io.github.sterenn_os.Tools",\n]'
migrate
kept "${DOCK}" $'[\n    "org.mozilla.firefox",\n    "io.github.sterenn_os.Tools",\n]'
# A dock in another format is left as it is
rm -f "${HOME}/.local/state/sterenn/moved-favorites"
account "${DOCK}" '["org.mozilla.firefox", "io.github.sterenn_os.Tools"]'
migrate
kept "${DOCK}" '["org.mozilla.firefox", "io.github.sterenn_os.Tools"]'

echo "migrate-defaults-test: OK"
