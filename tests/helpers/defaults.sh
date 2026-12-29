#!/usr/bin/bash
# Checks of sterenn-migrate-defaults, which brings each account to the image's
# new defaults at startup, with build_files/migrate-defaults-test.sh, which
# runs in the image too (tests/check-helpers.sh)
# shellcheck source=tests/helpers/common.sh
source "$(dirname "$0")/common.sh"

# The homes, the image's files and its lists of defaults are in ${T}
copy sterenn-migrate-defaults -e "s|/usr/share/|${T}/share/|g" -e "s| == /home/| == ${T}/home/|" \
    -e "s| == /var/home/| == ${T}/var-home/|"
unset XDG_CONFIG_HOME XDG_STATE_HOME XDG_DATA_HOME
export HOME="${T}/home/marie"
CONFIG="${HOME}/.config/cosmic"
STATE="${HOME}/.local/state/sterenn"
mkdir -p "${T}/share/sterenn" "${T}/share/cosmic" "${T}/share/icons"
# GTK's settings: the image's defaults, those of the account from $ICONS and
# $CURSOR
export DEFAULT_ICONS=sterenn
stub gsettings 'case "$*" in
    "get org.gnome.desktop.interface icon-theme") echo "${DEFAULT_ICONS}" ;;
    "get org.gnome.desktop.interface cursor-theme") echo Cursors ;;
esac'
stub dconf 'case "$*" in
    "read /org/gnome/desktop/interface/icon-theme") echo "${ICONS:-}" ;;
    "read /org/gnome/desktop/interface/cursor-theme") [[ -n "${CURSOR:-}" ]] || exit 1; echo "${CURSOR}" ;;
esac'
stub dbus-run-session '[[ " ${FAILING:-} " != *" bus "* ]] || exit 1; exec "${@:2}"'
put() { # file, what it holds
    mkdir -p "${1%/*}"
    printf '%s' "$2" > "$1"
}
put "${HOME}/.config/dconf/user" ""
image() { put "${T}/share/cosmic/$1" "$2"; } # setting, value
account() { put "${CONFIG}/$1" "$2"; }
manifest() {
    run sterenn-migrate-defaults --manifest
    echo "${output}" > "${T}/share/sterenn/defaults.list"
}
# What a run says, in any order
migrated() { # what, the lines expected
    run sterenn-migrate-defaults --user
    [[ "${status}" == 0 && "$(sort <<<"${output}")" == "$(sort <<<"${2:-}")" ]] \
        && ok || fail "defaults, $1: ${status}, ${output}"
}
kept() { # setting, value
    [[ "$(cat "${CONFIG}/$1")" == "$2" ]] && ok || fail "defaults, $1: $(cat "${CONFIG}/$1")"
}
gone() { [[ ! -e "${CONFIG}/$1" ]] && ok || fail "defaults, $1 is still there"; }
hash_of() { printf '%s' "$1" | sha256sum | cut -d' ' -f1; }

FONT=com.system76.CosmicTk/v1/interface_font
XKB=com.system76.CosmicComp/v1/xkb_config
LACCENT=com.system76.CosmicTheme.Light.Builder/v2/accent
LBG=com.system76.CosmicTheme.Light.Builder/v2/bg_color
DACCENT=com.system76.CosmicTheme.Dark.Builder/v2/accent
DOCK=com.system76.CosmicAppList/v1/favorites
WP=com.system76.CosmicBackground/v1/all
icons="gsettings/org.gnome.desktop.interface/icon-theme"
cursor="gsettings/org.gnome.desktop.interface/cursor-theme"

# --- What the image build asks ------------------------------------------------
run sterenn-migrate-defaults --help
{ [[ "${status}" == 0 ]] && says "at boot: every account" && says "--hash-tree DIR"; } && ok || fail "defaults --help: ${output}"
run sterenn-migrate-defaults --all
{ [[ "${status}" == 1 ]] && says "Usage: "; } && ok || fail "defaults --all: ${status}, ${output}"
image "${FONT}" $'// The font\n"Open Sans",\n'
image "${LACCENT}" old
image "${LBG}" None
image "${DACCENT}" old
image "${XKB}" us
manifest
want="$(hash_of None) ${LBG}
$(hash_of old) ${LACCENT}
$(hash_of old) ${DACCENT}
$(hash_of '"OpenSans",') ${FONT}
$(hash_of sterenn) ${icons}
$(hash_of Cursors) ${cursor}"
[[ "${status}" == 0 && "$(sort <<<"${output}")" == "$(sort <<<"${want}")" ]] && ok || fail "defaults --manifest: ${output}"
run sterenn-migrate-defaults --hash-tree "${T}/share/cosmic/com.system76.CosmicComp"
[[ "${output}" == "$(hash_of us) v1/xkb_config" ]] && ok || fail "defaults --hash-tree: ${output}"

# --- An account ---------------------------------------------------------------
# Nothing of its own: no word, and the image's defaults are noted
migrated "a new account"
[[ "$(cat "${STATE}/defaults.list")" == "manifest $(sha256sum < "${T}/share/sterenn/defaults.list" | cut -d' ' -f1)
$(cat "${T}/share/sterenn/defaults.list")" ]] && ok || fail "defaults noted: $(cat "${STATE}/defaults.list")"
# The next start with the same ones reads and writes nothing
noted="$(/usr/bin/stat -c %i "${STATE}/defaults.list")"
ICONS=sterenn migrated "the same image"
{ [[ "$(/usr/bin/stat -c %i "${STATE}/defaults.list")" == "${noted}" ]] && ! grep -q "^dconf" "${LOG}"; } \
    && ok || fail "defaults, the same image: looked at again"
# New defaults: what the account holds of the earlier ones goes, folders left
# empty too. A theme with one value of its own stays whole, a link as it is
image "${FONT}" Inter
image "${LACCENT}" new
image "${LBG}" new
image "${DACCENT}" new
export DEFAULT_ICONS=orbits
manifest
account "${FONT}" $'"Open Sans",'
account "${LBG}" mine
account "${XKB}" fr
mkdir -p "${CONFIG}/${DACCENT%/*}"
echo old > "${T}/linked"
ln -s "${T}/linked" "${CONFIG}/${DACCENT}"
rm "${STATE}/defaults.list"
printf '%s\n' "$(hash_of '"OpenSans",') ${FONT}" "$(hash_of sterenn) ${icons}" "$(hash_of Old) ${cursor}" \
    > "${T}/share/sterenn/previous-defaults.list"
ICONS=sterenn CURSOR=Old migrated "a new image" "Following the new image default: ${FONT}
Following the new image default: ${icons}
Following the new image default: ${cursor}
Keeping the Light theme: it has the user's own colors"
gone "${FONT%/*/*}"
kept "${LBG}" mine
kept "${XKB}" fr
[[ -L "${CONFIG}/${DACCENT}" ]] && ok || fail "defaults: a link is gone"
{ logged "gsettings reset org.gnome.desktop.interface icon-theme" \
    && logged "gsettings reset org.gnome.desktop.interface cursor-theme"; } && ok || fail "defaults, GTK: $(cat "${LOG}")"
# GTK's settings of its own stay, or those that cannot be written
rm "${STATE}/defaults.list"
ICONS=Papirus migrated "GTK icons of its own" "Keeping the Light theme: it has the user's own colors"
! grep -q "^dbus\|^gsettings reset" "${LOG}" && ok || fail "defaults, GTK icons of its own: $(cat "${LOG}")"
rm "${STATE}/defaults.list" "${CONFIG}/${LBG}"
FAILING=bus ICONS=orbits migrated "GTK without a bus" "Following the new image default: ${icons}
Could not reset the GSettings keys"
[[ -e "${STATE}/defaults.list" ]] && ok || fail "defaults not noted without a bus"

# --- What the image no longer has ---------------------------------------------
# Wallpapers and icon themes that are gone move to their replacement. One that
# is still there, or that the person installed, stays, and so does a link
backgrounds="${T}/share/backgrounds/sterenn"
put "${backgrounds}/sterenn-galaxy.jpg" ""
account "${WP}" "\"${backgrounds}/sterenn-galaxy.jpg\" \"${backgrounds}/sterenn-arcs.jpg\""
account "${WP%all}other" "\"${backgrounds}/sterenn-galaxy.jpg\""
echo "\"${backgrounds}/sterenn-arcs.jpg\"" > "${T}/linked"
ln -s "${T}/linked" "${CONFIG}/${WP%all}link"
migrated "a wallpaper gone" \
    "Wallpaper sterenn-arcs.jpg is gone, using sterenn-supernova.jpg: .config/cosmic/${WP}"
kept "${WP}" "\"${backgrounds}/sterenn-galaxy.jpg\" \"${backgrounds}/sterenn-supernova.jpg\""
kept "${WP%all}other" "\"${backgrounds}/sterenn-galaxy.jpg\""
[[ -L "${CONFIG}/${WP%all}link" ]] && ok || fail "defaults: a link to a wallpaper is replaced"
TK=com.system76.CosmicTk/v1/icon_theme
mkdir -p "${HOME}/.local/share/icons/Universe - Green" "${T}/share/icons/Universe - Orange"
account "${TK}" '"Universe - Green" "Universe - Orange" "Universe - Red"'
echo '"Universe - Red"' > "${T}/linked"
ln -s "${T}/linked" "${CONFIG}/${TK}_link"
migrated "an icon theme gone" "Icon theme Universe - Red is gone, using Universe - Blue: .config/cosmic/${TK}"
kept "${TK}" '"Universe - Green" "Universe - Orange" "Universe - Blue"'
[[ -L "${CONFIG}/${TK}_link" ]] && ok || fail "defaults: a link to an icon theme is replaced"
rm -r "${CONFIG}"

# --- The app moved in the dock -------------------------------------------------
tools=io.github.sterenn_os.Tools
moved="Dock: ${tools} moved to its place in the image's dock"
dock() { # what, the dock, the one after, what is said
    rm -f "${STATE}/moved-favorites"
    account "${DOCK}" "$2"
    migrated "dock, $1" "${4:-}"
    kept "${DOCK}" "$3"
    [[ "$(cat "${STATE}/moved-favorites")" == "${tools} 0" ]] && ok || fail "defaults, dock, $1: not noted"
}
dock "at the end" $'[\n    "a",\n    "'"${tools}"$'"\n]\n' $'[\n    "'"${tools}"$'",\n    "a",\n]' "${moved}"
for same in $'[\n    "'"${tools}"$'",\n    "a",\n]' $'[\n    "a",\n]' $'[\n    "c",\n    "a", "b",\n    "'"${tools}"$'",\n]' \
    $'(\n    "a",\n    "'"${tools}"$'",\n]' $'[\n    "a",\n    "'"${tools}"$'",\n)' "[" ""; do
    dock "left as it is" "${same}" "${same}"
done
rm "${STATE}/moved-favorites" "${CONFIG}/${DOCK}"
migrated "dock, the image's"
printf '[\n    "a",\n    "%s",\n]' "${tools}" > "${T}/linked"
ln -s "${T}/linked" "${CONFIG}/${DOCK}"
rm "${STATE}/moved-favorites"
migrated "dock, a link"
[[ -L "${CONFIG}/${DOCK}" ]] && ok || fail "defaults: a link to a dock is replaced"

# --- At startup, every account of a person, with its own rights ---------------
homes=(home/marie var-home/paul home/gone home/tom home/zoe elsewhere)
stub getent "printf '%s\n' 'root:x:0:0:root:/root:/bin/bash' 'marie:x:1000:1000:Marie:${T}/home/marie:/bin/bash' \
    'paul:x:59999:59999:Paul:${T}/var-home/paul:/bin/bash' 'gone:x:1002:1002::${T}/home/gone:/bin/bash' \
    'tom:x:999:999::${T}/home/tom:/bin/bash' 'zoe:x:60000:60000::${T}/home/zoe:/bin/bash' \
    'away:x:1003:1003::${T}/elsewhere:/bin/bash'"
# As runuser does: -u account -- command
stub runuser '[[ "$2" != "${REFUSED:-}" ]] || exit 1; shift 3; exec "$@"'
for home in "${homes[@]}"; do
    [[ "${home}" == home/gone ]] || put "${T}/${home}/.config/cosmic/${WP}" "\"${backgrounds}/sterenn-arcs.jpg\""
done
changed="Wallpaper sterenn-arcs.jpg is gone, using sterenn-supernova.jpg: .config/cosmic/${WP}"
rm "${T}/linked" && rm -f "${CONFIG}/${DOCK}"
REFUSED=marie run sterenn-migrate-defaults
[[ "${status}" == 0 && "${output}" == "Account marie:
Account marie: could not apply the new defaults
Account paul:
${changed}" ]] && ok || fail "defaults, every account, one refused: ${output}"
run sterenn-migrate-defaults
[[ "${status}" == 0 && "${output}" == "Account marie:
${changed}
Account paul:" ]] && ok || fail "defaults, every account: ${output}"

# An account cannot keep the login screen waiting: not with a pipe in place of
# a file that is read or written, nor for ever in another way. One whose files
# are only slow to read has its turn
move_dock() {
    put "${CONFIG}/${DOCK}" $'[\n    "org.mozilla.firefox",\n    "io.github.sterenn_os.Tools",\n]'
    rm -rf "${STATE}/moved-favorites" "${CONFIG}/${DOCK}.tmp" "${STATE}/defaults.list" "${STATE}/defaults.list.tmp"
}
for pipe in "${STATE}/moved-favorites" "${CONFIG}/${DOCK}.tmp" "${STATE}/defaults.list" "${STATE}/defaults.list.tmp"; do
    move_dock
    mkfifo "${pipe}"
    status=0
    output="$(timeout 5 "${T}/sterenn-migrate-defaults" --user 2>&1)" || status=$?
    [[ "${status}" == 0 && "$(sed -n 2p "${CONFIG}/${DOCK}")" == *Tools* && -f "${STATE}/moved-favorites" && -f "${STATE}/defaults.list" ]] \
        && ok || fail "defaults, a pipe in place of ${pipe##*/}: ${status}, ${output}"
done
# (its own settings of GTK are in a pipe: none are read)
rm "${STATE}/defaults.list" "${HOME}/.config/dconf/user"
mkfifo "${HOME}/.config/dconf/user"
ICONS=Adwaita run sterenn-migrate-defaults --user
{ [[ "${status}" == 0 ]] && ! grep -q "^dconf" "${LOG}"; } && ok || fail "defaults, a pipe in place of GTK's settings: ${output}"
stub runuser 'sleep "$([[ "$2" == "${WAITS}" ]] && echo "${SECONDS_LONG}" || echo 0)"; shift 3; exec "$@"'
sed -i 's/timeout 30 /timeout 2 /' "${T}/sterenn-migrate-defaults"
WAITS=marie SECONDS_LONG=60 run sterenn-migrate-defaults
[[ "${status}" == 0 && "${output}" == "Account marie:
Account marie: could not apply the new defaults
Account paul:" ]] && ok || fail "defaults, an account that never ends: ${output}"
WAITS=marie SECONDS_LONG=1 run sterenn-migrate-defaults
[[ "${status}" == 0 && "${output}" == "Account marie:
Account paul:" ]] && ok || fail "defaults, a slow account: ${output}"

finish
