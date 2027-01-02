#!/usr/bin/bash
# Simple checks: if one fails, the build fails.
set -euox pipefail
# The checks leave the image as it is: no Python bytecode written into /usr
export PYTHONDONTWRITEBYTECODE=1

# Framework laptops with an Intel processor keep hid_sensor_hub: without it
# they turn off when the charger is unplugged
test -x /usr/share/ublue-os/system-setup.hooks.d/10-framework.sh
! grep -rE 'append.*hid_sensor_hub' /usr/share/ublue-os/system-setup.hooks.d || exit 1
! grep -rE '^[^#]*hid_sensor_hub' /usr/lib/bootc/kargs.d || exit 1
# The first start takes away the installer's "Basic Graphics Mode"
test -x /usr/share/ublue-os/system-setup.hooks.d/05-basic-graphics.sh
# No setup hook writes the version that runs a second time, as `rpm-ostree
# kargs` does: the earlier one would leave the disk, and "Go back" with it
! grep -rnE '^[^#]*\b(rpm-ostree|bootc|ostree)\b' /usr/share/ublue-os/*-setup.hooks.d || exit 1
grep -q '^function version-script-check()' /usr/lib/ublue/setup-services/libsetup.sh
grep -q '^function version-script-commit()' /usr/lib/ublue/setup-services/libsetup.sh

# Universal Blue's images are checked: the NVIDIA modules come from them, and
# a computer that was switched from one of them can go back to it
jq -e '.transports.docker."ghcr.io/ublue-os"' /etc/containers/policy.json >/dev/null
# Every key that the policy of container images names is here: an image whose
# key is missing is refused
for key in $(jq -r '.. | objects | .keyPath?, .keyPaths[]?, .rekorPublicKeyPath? | values' /etc/containers/policy.json); do
    test -s "${key}" || { echo "/etc/containers/policy.json: no key ${key}"; exit 1; }
done
# (without a rule for one of its entries, nothing can read the policy)
jq -e 'all(.transports[][]; length > 0)' /etc/containers/policy.json >/dev/null
# Profile pictures: the 22 Sterenn OS avatars only (512x512 PNG), and the
# picture COSMIC Settings uses for accounts without one (pop-robot.png, a
# Pop!_OS file) is the planet avatar
faces=/usr/share/pixmaps/faces
test "$(find "${faces}" -maxdepth 1 -type f -name '*.png' | wc -l)" -eq 22
test "$(find "${faces}" -mindepth 1 -maxdepth 1 ! -name '*.png' | wc -l)" -eq 0
test "$(readlink -f "${faces}/pop-robot.png")" = "${faces}/planet.png"
for face in "${faces}"/*.png; do
    # PNG signature, then the IHDR width and height (bytes 16-23)
    test "$(od -An -tx1 -N8 "${face}" | tr -d ' ')" = 89504e470d0a1a0a
    test "$(od -An -tu1 -j16 -N8 "${face}" | tr -s ' ')" = " 0 0 2 0 0 0 2 0"
done
# Sterenn OS wallpapers: the wallpaper of the image's release (its star, named
# in os-release, branding/wallpaper/release.py) is the COSMIC default, the
# others are extras.
bg=/usr/share/backgrounds/sterenn
default="${bg}/sterenn-$(. /usr/lib/os-release && echo "${VERSION_ID}-${VERSION_CODENAME}").jpg"
test -s "${default}"
for name in aurora comet crescent ringed-planet shooting-stars solar-eclipse star-trails supernova; do
    test -s "${bg}/sterenn-${name}.jpg"
done
# Wallpapers taken out of the image are gone, and the ones that replace them
# for the accounts that had picked them are there (sterenn-migrate-defaults)
while read -r old new; do
    test ! -e "${old}"
    test -s "${new}"
done < <(/usr/libexec/sterenn-migrate-defaults --replaced-wallpapers)
grep -q "Path(\"${default}\")" \
    /usr/share/cosmic/com.system76.CosmicBackground/v1/all
# Per-theme defaults (used by COSMIC releases after 1.11): the same wallpaper
# for both themes
grep -q "Path(\"${default}\")" \
    /usr/share/cosmic/com.system76.CosmicBackground.Dark/v1/all
grep -q "Path(\"${default}\")" \
    /usr/share/cosmic/com.system76.CosmicBackground.Light/v1/all
# Constellations (COSMIC theme bundles) Sterenn Dark and Sterenn Light: the
# default themes and wallpaper under their names, so that COSMIC Settings
# lists them and does not save the default look as an extra theme
for mode in Dark Light; do
    bundle="/usr/share/cosmic/com.system76.CosmicThemeBundle.sterenn-${mode,,}"
    grep -qx "\"Sterenn ${mode}\"" "/usr/share/cosmic/com.system76.CosmicTheme.${mode}/v2/name"
    grep -q "^    name: \"Sterenn ${mode}\",$" "${bundle}.Theme/v2/base"
    grep -q "^    icon_theme: \"sterenn\",$" "${bundle}.Theme/v2/base"
    grep -q "name: \"Sterenn ${mode}\"," "${bundle}.Builder/v2/base"
    cmp "/usr/share/cosmic/com.system76.CosmicBackground.${mode}/v1/all" "${bundle}.Background/v1/base"
    grep -qx "\"com.system76.CosmicThemeBundle.sterenn-${mode,,}\"" "${bundle}.Package/v1/package_id"
done
# COSMIC's own constellations (cosmic-theme-bundles, see 20-cosmic.sh) next to
# ours, each with its wallpaper. Universe only in blue.
test "$(find /usr/share/cosmic -maxdepth 1 -name 'com.system76.CosmicThemeBundle.*.Theme' | wc -l)" -ge 12
for slug in cosmic dunes mirror-grove still-peaks universe-blue; do
    for mode in dark light; do
        background="/usr/share/cosmic/com.system76.CosmicThemeBundle.${slug}-${mode}.Background/v1/base"
        test -s "$(sed -n 's|^ *source: Path("\(.*\)"),$|\1|p' "${background}")"
    done
done
test -s "/usr/share/icons/Universe - Blue/index.theme"
for color in green orange red; do
    test -z "$(find /usr/share/cosmic -maxdepth 1 -name "com.system76.CosmicThemeBundle.universe-${color}-*")"
done
# Icon themes taken out of the image are gone, and the ones that replace them
# for the accounts that used them are there (sterenn-migrate-defaults)
while IFS='|' read -r old new; do
    test ! -e "/usr/share/icons/${old}"
    test -s "/usr/share/icons/${new}/index.theme"
done < <(/usr/libexec/sterenn-migrate-defaults --replaced-icon-themes)
test -s /usr/share/icons/hicolor/scalable/apps/sterenn-logo.svg
# fastfetch: the logo, a valid config, keys in the accent color, and Nerd Font
# symbols for its icons
test -s /usr/share/ublue-os/fastfetch/sterenn-dark.txt
test -s /usr/share/ublue-os/fastfetch/sterenn-light.txt
grep -qF 'sterenn-$(ublue-bling-fastfetch --mode).txt' /usr/bin/ublue-fastfetch
# The report, counted without a logo to center the logo beside it
test "$(HOME=/tmp/fastfetch-test fastfetch --config /usr/share/ublue-os/fastfetch.jsonc \
    --logo none --pipe true | wc -l)" -gt 5
sed '/^ *\/\//d' /usr/share/ublue-os/fastfetch.jsonc | jq empty
test "$(HOME=/tmp/fastfetch-test ublue-bling-fastfetch)" = "38;2;79;141;255"
test "$(HOME=/tmp/fastfetch-test ublue-bling-fastfetch --mode)" = dark
HOME=/tmp/fastfetch-test fastfetch --config /usr/share/ublue-os/fastfetch.jsonc \
    --pipe true --structure os:kernel | grep 'Sterenn OS'
# (no grep -q: it would end fc-list with SIGPIPE, exit 141 under pipefail)
fc-list : family | grep 'Symbols Nerd Font' >/dev/null
# Monospace is still an ordinary font, not the symbols-only one
fc-match monospace family | grep -v 'Symbols Nerd Font' >/dev/null
# Logo art: only background colors and upper half blocks (gapless in
# COSMIC Terminal), and the ff alias
if LC_ALL=C.UTF-8 grep -q '[▁▂▃▄▅▆▇█▏▎▍▌▋▊▉▐▖▗▘▝▚▞▙▛▜▟]' /usr/share/ublue-os/fastfetch/sterenn-*.txt; then
    echo "fastfetch logo uses glyphs that leave gaps in COSMIC Terminal"; exit 1
fi
grep -q "alias ff='ublue-fastfetch'" /etc/profile.d/sterenn-fastfetch.sh
# The terminal's welcome message, in each shell and in the language of the
# session (its texts and options: tests/check-welcome.py). Its guard is only
# set in interactive shells, not in the shell that starts the desktop session,
# whose environment every terminal inherits
install -d -o nobody /tmp/greeted
install -o nobody /dev/null /tmp/greeted/.zshrc  # (or zsh asks for its settings)
for start in "bash -lic exit" "zsh -ic exit" "fish -c fish_greeting"; do
    greeting="$(timeout 60 env HOME=/tmp/greeted LANG=fr_FR.UTF-8 TERM=xterm setpriv --reuid=nobody --clear-groups \
        python3 -Ic 'import pty, sys; pty.spawn(sys.argv[1:])' ${start} < /dev/null)"
    [[ "${greeting}" == *"Bienvenue dans Sterenn OS"*"Astuce"* ]] \
        || { echo "No welcome message with ${start}: ${greeting}"; exit 1; }
done
rm -r /tmp/greeted
grep -qx 'case \$- in' /etc/profile.d/sterenn-welcome.sh
grep -q '^Exec=/usr/bin/sterenn-docs$' /usr/share/applications/documentation.desktop
grep -qx 'Icon=sterenn-docs' /usr/share/applications/documentation.desktop
test -s /usr/share/icons/hicolor/scalable/apps/sterenn-docs.svg
# The guide's copy, in each language that sterenn-docs opens, whole
for folder in en $(sed -n 's/.*folder="\([a-z-]*\)\/".*/\1/p' /usr/bin/sterenn-docs); do
    grep -q '^</html>$' "/usr/share/sterenn/guide/${folder}.html"
    grep -q '^<article id="troubleshooting">$' "/usr/share/sterenn/guide/${folder}.html"
done
# Dark theme by default (COSMIC and GTK)
grep -qx true /usr/share/cosmic/com.system76.CosmicTheme.Mode/v1/is_dark
# The settings the tour and Tools write (build_files/first_steps/src/system.rs,
# more.rs) are in version 1 of COSMIC's config: a COSMIC that moves one of
# them to a version 2 fails here, so that the apps are adapted with it
for id in com.system76.CosmicTheme.Mode com.system76.CosmicBackground \
    com.system76.CosmicPanel.Dock com.system76.CosmicComp; do
    if compgen -G "/usr/share/cosmic/${id}/v[2-9]*" >/dev/null; then
        echo "COSMIC has a new config version for ${id}: adapt the tour and Tools"; exit 1
    fi
done
test "$(GSETTINGS_BACKEND=memory gsettings get org.gnome.desktop.interface color-scheme)" = "'prefer-dark'"
# Dock: Control Center first (the launcher is in the panel). Firefox is a
# flatpak (COSMIC's default lists the Firefox RPM id "firefox"). Every pinned app is either a first-boot flatpak (its icon in
# the theme's style: check_app_icons.py below) or in the image, with an icon
# in the Sterenn OS icon theme (its layer, Tela and their aliases) or one of
# our own (hicolor, as Tools' sterenn-tools). The live ISO brings the pinned
# flatpaks. Elsewhere the first boot often installs them after the first
# login: sterenn-dock-refresh then shows their icons in the dock, which reads
# the launchers only when it starts.
APP_LIST=/usr/share/cosmic/com.system76.CosmicAppList/v1/favorites
test "$(grep -o '"[^"]*"' "${APP_LIST}" | head -n 1)" = '"io.github.sterenn_os.Tools"'
grep -q '"org.mozilla.firefox"' "${APP_LIST}"
dock_apps="$(grep -o '"[^"]*"' "${APP_LIST}" | tr -d '"')"
[[ -n "${dock_apps}" ]]
for app in ${dock_apps}; do
    grep -q "^\[Flatpak Preinstall ${app}\]" /usr/share/flatpak/preinstall.d/sterenn.preinstall && continue
    launcher="/usr/share/applications/${app}.desktop"
    [[ -e "${launcher}" ]] || { echo "Dock: ${app} is not installed, nor a first-boot app" >&2; exit 1; }
    icon="$(sed -n 's/^Icon=//p' "${launcher}" | head -n 1)"
    [[ -n "${icon}" && -n "$(find /usr/share/icons/sterenn /usr/share/icons/Tela-circle-4f8dff-dark \
        /usr/share/icons/Tela-circle-4f8dff /usr/share/icons/hicolor -name "${icon}.svg" -print -quit)" ]] \
        || { echo "Dock: no icon '${icon}' for ${app} in the Sterenn OS icon theme" >&2; exit 1; }
done
test -x /usr/libexec/sterenn-dock-refresh
grep -qx 'Exec=/usr/libexec/sterenn-dock-refresh' /etc/xdg/autostart/io.github.sterenn_os.DockRefresh.desktop
# App Library: our own apps in a "Sterenn OS" group (and not in COSMIC's
# System/Utilities groups). That every launcher of ours that shows is there,
# and only there, is checked by the apps' unit tests (webapp_folder.rs)
APP_GROUPS=/usr/share/cosmic/com.system76.CosmicAppLibrary/v1/groups
grep -q 'name: "Sterenn OS"' "${APP_GROUPS}"
test -s /usr/share/icons/hicolor/symbolic/apps/sterenn-logo-symbolic.svg
for desktop in /usr/share/applications/io.github.sterenn_os.*.desktop \
    /usr/share/applications/documentation.desktop; do
    # Each wears one of our own icons (branding/icons/build.py): a theme's
    # icon would not look like the others of the group
    icon="$(sed -n 's/^Icon=//p' "${desktop}" | head -n 1)"
    [[ "${icon}" == sterenn-* && -s "/usr/share/icons/hicolor/scalable/apps/${icon}.svg" ]] \
        || { echo "${desktop}: its icon '${icon}' is not one of ours" >&2; exit 1; }
done
# Extra shortcuts (custom, so they show and can be changed in COSMIC Settings)
# next to COSMIC's own defaults, without taking one of their key combinations
SHORTCUTS=/usr/share/cosmic/com.system76.CosmicSettings.Shortcuts/v1
test -s "${SHORTCUTS}/defaults"
grep -q 'System(Terminal)' "${SHORTCUTS}/custom"
for combo in '\[Ctrl, Alt\], key: "t"' '\[Super\], key: "e"' \
             '\[Super, Shift\], key: "s"' '\[Ctrl, Shift\], key: "Escape"' \
             '\[Super\], key: "F1"' '\[Super, Alt\], key: "space"'; do
    grep -q "${combo}" "${SHORTCUTS}/custom"
    if grep -q "${combo}" "${SHORTCUTS}/defaults"; then exit 1; fi
done
# The keyboard shortcuts sheet (Super + F1) only shows shortcuts COSMIC has
/usr/libexec/sterenn-tour --check-shortcuts "${SHORTCUTS}/defaults" "${SHORTCUTS}/custom"
# Each program a custom shortcut starts is installed
for program in $(grep -o 'Spawn("[^" ]*' "${SHORTCUTS}/custom" | cut -d'"' -f2); do
    command -v "${program}"
done
# Floating top panel (gap from the screen edge, as COSMIC Settings' "Gap"
# toggle sets it), not extended to the screen edges, second step of the
# "Size" slider (S, COSMIC's default is XS, the first step), hidden when a
# window overlaps it, as the "Automatically hide panel" toggle sets it: both
# keys, since a panel that keeps its exclusive zone (COSMIC's default) keeps
# windows off it and so never hides
PANEL=/usr/share/cosmic/com.system76.CosmicPanel.Panel/v1
grep -qx true "${PANEL}/anchor_gap"
grep -qx 4 "${PANEL}/margin"
grep -qx false "${PANEL}/expand_to_edges"
grep -qx S "${PANEL}/size"
grep -qx OnOverlap "${PANEL}/autohide"
grep -qx false "${PANEL}/exclusive_zone"
# Dock hidden when a window overlaps it, as COSMIC Settings' "Automatically
# hide dock" toggle sets it (both keys, as for the top panel)
grep -qx OnOverlap /usr/share/cosmic/com.system76.CosmicPanel.Dock/v1/autohide
grep -qx false /usr/share/cosmic/com.system76.CosmicPanel.Dock/v1/exclusive_zone
# Dock applets: the apps and the minimized windows only. The app library,
# the launcher (search) and the workspaces buttons are on the left of the
# top panel, in that order (20-cosmic.sh, COSMIC's dock has them too)
DOCK_APPLETS=/usr/share/cosmic/com.system76.CosmicPanel.Dock/v1/plugins_center
grep -q '"com.system76.CosmicAppList"' "${DOCK_APPLETS}"
if grep -qE 'CosmicPanel(Workspaces|App|Launcher)Button' "${DOCK_APPLETS}"; then
    echo "the app library, launcher and workspaces buttons belong to the top panel, not the dock" >&2
    exit 1
fi
# On the right, first, a child's time left (parental_panel.rs)
tr -d '[:space:]' <"${PANEL}/plugins_wings" | grep -q \
    '^Some((\["com.system76.CosmicPanelAppButton","com.system76.CosmicPanelLauncherButton","com.system76.CosmicPanelWorkspacesButton"\],\["io.github.sterenn_os.ParentalControls.Panel",'
# Larger dock: the step below the largest of COSMIC Settings' dock "Size"
# slider (L, 48 px app icons, COSMIC's default is M, the middle step)
grep -qx L /usr/share/cosmic/com.system76.CosmicPanel.Dock/v1/size
# Workspaces overview as a strip at the top: the "Horizontal" orientation
# (COSMIC's default is Vertical, a column on the left)
grep -q 'workspace_layout: Horizontal' /usr/share/cosmic/com.system76.CosmicComp/v1/workspaces
# Files opens folders as a grid of icons (COSMIC's default is a list)
grep -qx '    view: Grid,' /usr/share/cosmic/com.system76.CosmicFiles/v1/tab
# Firefox defaults (policies), copied into the flatpak's systemconfig
# extension at boot
FIREFOX_POLICIES=/usr/share/sterenn/firefox/policies/policies.json
jq -e '.policies.DisableTelemetry and .policies.DisableAppUpdate
    and .policies.HttpsOnlyMode == "enabled"
    and .policies.ShowHomeButton == true' \
    "${FIREFOX_POLICIES}" >/dev/null
# uBlock Origin, the Sterenn theme and the Sterenn Download Manager extension:
# Firefox installs the list once, then each can be removed like any add-on
# (a changed list installs all three again, even where removed). The theme
# and the extension come from the systemconfig extension (/app/etc/firefox
# in the flatpak). Lint checks that they are signed and match their source.
# The theme's first id is removed. A changed Uninstall list also runs the
# Install list again, once.
jq -e '.policies.Extensions.Install == [
        "https://addons.mozilla.org/firefox/downloads/latest/ublock-origin/latest.xpi",
        "file:///app/etc/firefox/sterenn-theme.xpi",
        "file:///app/etc/firefox/sterenn-downloads.xpi"]
    and .policies.Extensions.Uninstall == ["theme@sterenn-os.github.io"]
    and ([.policies.ExtensionSettings[] | select(has("installation_mode"))] == [])' \
    "${FIREFOX_POLICIES}" >/dev/null
test -s /usr/share/sterenn/firefox/sterenn-theme.xpi
test -s /usr/share/sterenn/firefox/sterenn-downloads.xpi
# uBlock also works in private windows. The person allows ours there (a
# policy would lock that switch)
jq -e '.policies.ExtensionSettings
    | keys == ["uBlock0@raymondhill.net"]
      and ."uBlock0@raymondhill.net".private_browsing == true' \
    "${FIREFOX_POLICIES}" >/dev/null
# Extensions start their programs from the browser's own folder (the
# Downloads relay), never through a portal Firefox might pick one day
jq -e '.policies.Preferences."widget.use-xdg-desktop-portal.native-messaging-proxy".Value == 0' \
    "${FIREFOX_POLICIES}" >/dev/null
# Each boot copies them there: on a new system, over the link of earlier
# images, and over a copy that is out of date
SYSTEMCONFIG=/tmp/tmpfiles-root/var/lib/flatpak/extension/org.mozilla.firefox.systemconfig/x86_64/stable
mkdir -p /tmp/tmpfiles-root/usr/share/sterenn
cp -a /usr/share/sterenn/firefox /tmp/tmpfiles-root/usr/share/sterenn/
for before in nothing link copy; do
    case "${before}" in
        link) rm -r "${SYSTEMCONFIG}"; ln -s /usr/share/sterenn/firefox "${SYSTEMCONFIG}" ;;
        copy) echo '{}' >"${SYSTEMCONFIG}/policies/policies.json"; touch "${SYSTEMCONFIG}/gone" ;;
    esac
    SYSTEMD_LOG_LEVEL=warning systemd-tmpfiles --create --remove --boot --root=/tmp/tmpfiles-root - \
        </usr/lib/tmpfiles.d/sterenn-firefox.conf
    test ! -L "${SYSTEMCONFIG}"
    diff -r /usr/share/sterenn/firefox "${SYSTEMCONFIG}"
done
# What is left of the children's rules of the browsers made from Chromium goes
# at each boot, in the folders the service writes them in, and nothing else
grep -o '^r! .*' /usr/lib/tmpfiles.d/sterenn-browser-rules.conf | while read -r _ rules; do
    grep -qaF "${rules%/*}" /usr/libexec/sterenn-parental-daemon
    mkdir -p "/tmp/tmpfiles-root${rules%/*}"
    touch "/tmp/tmpfiles-root${rules//\*/1001}" "/tmp/tmpfiles-root${rules%/*}/other.json"
done
SYSTEMD_LOG_LEVEL=warning systemd-tmpfiles --create --remove --boot --root=/tmp/tmpfiles-root - \
    </usr/lib/tmpfiles.d/sterenn-browser-rules.conf
test "$(find /tmp/tmpfiles-root -name 'zz-sterenn-child-*')" = ""
test "$(find /tmp/tmpfiles-root -name other.json | wc -l)" = 3
rm -rf /tmp/tmpfiles-root
# Terminal: the Sterenn OS color schemes are the defaults, dark and light
TERM_CONFIG=/usr/share/cosmic/com.system76.CosmicTerm/v1
for kind in dark light; do
    grep -qx '"Sterenn"' "${TERM_CONFIG}/syntax_theme_${kind}"
    grep -q 'name: "Sterenn"' "${TERM_CONFIG}/color_schemes_${kind}"
done
# Shell prompt: the Sterenn OS Starship config is valid and renders a path
# segment (Starship prints a warning for each config error)
mkdir -p /tmp/starship-test
PROMPT_OUT="$(cd /tmp && HOME=/tmp/starship-test \
    STARSHIP_CONFIG=/usr/share/sterenn/starship.toml starship prompt --status=1 2>&1)"
printf '%s\n' "${PROMPT_OUT}" | cat -v
if printf '%s' "${PROMPT_OUT}" | grep -qiE 'warn|error'; then exit 1; fi
printf '%s' "${PROMPT_OUT}" | grep -q '/tmp'
grep -q 'STARSHIP_CONFIG="${STERENN_STARSHIP}"' /etc/profile.d/90-starship.sh
# The prompt's arrows, logo and icons, and the fastfetch logo's cells, come
# from the Sterenn Prompt font
for cp in 10cb00 10cb01 10cb02 10cb03 10cb04 10cc00; do
    fc-list --format '%{file}\n' ":charset=${cp}" | grep -F /sterenn-prompt.ttf >/dev/null
done
if grep -q 'Fedora\|\\ue0b0' /usr/share/sterenn/starship.toml; then exit 1; fi
# The system monitor is COSMIC Monitor (rpm)
rpm -q cosmic-monitor
# COSMIC Settings offers only Sterenn OS's wallpapers and the constellations'
# (20-cosmic.sh)
while IFS= read -r -d '' file; do
    [[ "${file}" == /usr/share/backgrounds/sterenn/* ]] && continue
    grep -qF "source: Path(\"${file}\")," /usr/share/cosmic/com.system76.CosmicThemeBundle.*.Background/v1/base
done < <(find /usr/share/backgrounds -mindepth 1 ! -type d -print0)
test ! -e /usr/share/wallpapers/Next
test ! -e /usr/share/backgrounds/fedora-workstation
test ! -e "/usr/share/backgrounds/f${FEDORA_MAJOR_VERSION}"
# Each wallpaper is listed once in COSMIC Settings: no aliases, no copies
test -z "$(find /usr/share/backgrounds -type l)"
# Sterenn OS's wallpapers come first in COSMIC Settings (folder order)
test "$(find /usr/share/backgrounds -mindepth 1 -maxdepth 1 -printf '%f\n' | LC_ALL=C sort | head -n1)" = sterenn
test ! -e /usr/share/backgrounds/cosmic
test -z "$(find /usr/share/backgrounds -type f -exec sha256sum {} + | cut -d' ' -f1 | sort | uniq -d)"
grep -q '^LOGO=sterenn-logo$' /usr/lib/os-release
# Sterenn OS's logo, not Fedora's, behind the logo files programs ask for.
# Fedora's license only allows its logos in what the Fedora Project approves
! rpm -q fedora-logos || exit 1
for logo in fedora-gdm-logo fedora-logo-icon fedora-logo-small fedora-logo-sprite \
    fedora-logo fedora_logo_med fedora_whitelogo_med system-logo-white; do
    cmp "/ctx/system_files/sterenn/usr/share/pixmaps/${logo}.png" "/usr/share/pixmaps/${logo}.png"
done
# The release's name and the version as people read it, with F for Fedora
# (Sterenn OS Polaris, F45.20261130.1). The machine identifiers keep the
# numbers alone (40-image-info.sh)
grep -qE '^PRETTY_NAME="Sterenn OS [A-Z][a-z]+ \(F[0-9]+\.[0-9]{8}' /usr/lib/os-release
grep -qE '^VERSION="[A-Z][a-z]+ \(F[0-9]+\.[0-9]{8}' /usr/lib/os-release
grep -qE '^VERSION_CODENAME=[a-z]+$' /usr/lib/os-release
grep -qE '^IMAGE_VERSION="[0-9]+\.[0-9]{8}' /usr/lib/os-release
grep -qE '^VERSION_ID="?[0-9]+"?$' /usr/lib/os-release
# The day Fedora's fixes end, for the Update page's "This version no longer
# gets security fixes" (updates_checked.rs)
grep -qE '^SUPPORT_END="?[0-9]{4}-[0-9]{2}-[0-9]{2}"?$' /usr/lib/os-release
# Links to the repository, also from sterenn-nvidia
grep -qx 'HOME_URL="https://github.com/sterenn-os/sterenn"' /usr/lib/os-release
grep -qx 'BUG_REPORT_URL="https://github.com/sterenn-os/sterenn/issues"' /usr/lib/os-release
# The guide and its privacy page
grep -qx 'DOCUMENTATION_URL="https://sterenn-os.org/docs/"' /usr/lib/os-release
grep -qx 'PRIVACY_POLICY_URL="https://sterenn-os.org/docs/privacy/"' /usr/lib/os-release
# The live ISO installer matches its profile on VARIANT_ID
grep -qE '^VARIANT_ID=sterenn(-nvidia)?$' /usr/lib/os-release
# The computer's name until the person picks one, which NetworkManager
# does not replace with a name from the network
grep -qx 'DEFAULT_HOSTNAME="sterenn"' /usr/lib/os-release
nm_config="$(NetworkManager --print-config 2>/dev/null)"
grep -qx 'hostname-mode=none' <<< "${nm_config}"
# Boot screen (Plymouth): Sterenn OS theme by default, with our logo images,
# the blue spinner and Fedora's other images, and included in the initramfs
test "$(plymouth-set-default-theme)" = sterenn
PLYMOUTH_THEME=/usr/share/plymouth/themes/sterenn
grep -qx "ImageDir=${PLYMOUTH_THEME}" "${PLYMOUTH_THEME}/sterenn.plymouth"
grep -qx 'ModuleName=two-step' "${PLYMOUTH_THEME}/sterenn.plymouth"
grep -qx 'UseFirmwareBackground=true' "${PLYMOUTH_THEME}/sterenn.plymouth"
for image in watermark.png bgrt-fallback.png; do
    cmp "/ctx/system_files/sterenn/usr/share/plymouth/themes/sterenn/${image}" "${PLYMOUTH_THEME}/${image}"
done
compgen -G "${PLYMOUTH_THEME}/throbber-*.png" >/dev/null
test -e "${PLYMOUTH_THEME}/lock.png"
test -e "${PLYMOUTH_THEME}/entry.png"
# Clean graphical boot: systemd status lines hidden, GRUB menu hidden after a
# good boot (needs bootupd's static GRUB configuration and Fedora's
# boot-success flag)
grep -q '"systemd.show_status=error"' /usr/lib/bootc/kargs.d/10-sterenn-quiet-boot.toml
grep -q '"rd.systemd.show_status=error"' /usr/lib/bootc/kargs.d/10-sterenn-quiet-boot.toml
test -f /usr/lib/bootupd/grub2-static/grub-static-pre.cfg
test -f /usr/lib/bootupd/grub2-static/configs.d/12_sterenn-menu-auto-hide.cfg
test -x /usr/sbin/grub2-set-bootflag
test -f /usr/lib/systemd/user/grub-boot-success.timer
systemctl --global is-enabled grub-boot-success.timer
# Back to the earlier version when a new one does not reach the login screen
test -x /usr/libexec/sterenn-start-watch
systemd-analyze verify sterenn-start-watch.service
systemctl is-enabled sterenn-start-watch.service
# The versions' names in the boot menu, after libostree has written its own:
# the update goes on the disk at the end of the stop, in that service
test -x /usr/libexec/sterenn-boot-names
if ldd /usr/libexec/sterenn-boot-names | grep 'not found'; then
    echo "sterenn-boot-names: missing libraries"; exit 1
fi
systemd-analyze verify sterenn-boot-names.service
# systemd's service for the accounts of containers does not hold the start
# (10-sterenn-on-demand.conf): its socket keeps all its links, but the one of
# the account lookups
socket=/usr/lib/systemd/system/systemd-nsresourced.socket
links() { sed -n 's/^Symlinks=//p' "$1" | tr ' ' '\n' | grep .; }
grep -qx /run/systemd/userdb/io.systemd.NamespaceResource < <(links "${socket}")
diff <(links "${socket}" | grep -v '^/run/systemd/userdb/') <(links "${socket}.d/10-sterenn-on-demand.conf")
# The buttons of Bluetooth headsets do not hold a power off (10-sterenn-stop.conf)
grep -qx 'ExecStart=/usr/bin/mpris-proxy' /usr/lib/systemd/user/mpris-proxy.service
systemctl is-enabled sterenn-boot-names.service
grep -q '^ExecStop=.*finalize-staged' /usr/lib/systemd/system/ostree-finalize-staged.service
grep -qx 'Before=basic.target final.target' /usr/lib/systemd/system/ostree-finalize-staged.service
KVER="$(rpm -q --qf '%{VERSION}-%{RELEASE}.%{ARCH}\n' kernel-core | head -n1)"
# One kernel, whole (06-kernel.sh), and nothing left of the base image's:
# bootc starts the only one it finds
[[ "$(ls /usr/lib/modules)" == "${KVER}" ]] || { echo "Not one kernel: $(ls /usr/lib/modules)"; exit 1; }
for package in kernel kernel-core kernel-modules kernel-modules-core kernel-modules-extra; do
    [[ "$(rpm -q --qf '%{VERSION}-%{RELEASE}.%{ARCH}\n' "${package}")" == "${KVER}" ]] \
        || { echo "Not the kernel ${KVER}: $(rpm -q "${package}")"; exit 1; }
done
test -s "/usr/lib/modules/${KVER}/vmlinuz"
test -s "/usr/lib/modules/${KVER}/modules.dep"
test ! -e /etc/kernel/install.d/00-image-build.install
if find /boot -maxdepth 1 -type f | grep .; then
    echo "Files left in /boot"; exit 1
fi
lsinitrd "/usr/lib/modules/${KVER}/initramfs.img" > /tmp/initramfs.txt
# The large firmware of NVIDIA's cards (60-initramfs.sh): for each chip that
# nouveau lists, the newest of its versions that is packaged, in the initramfs
# too with the files that go with it, and none that no chip takes
broken="$(find /usr/lib/firmware/nvidia -xtype l)"
[[ -z "${broken}" ]] || { echo "Firmware links to nothing: ${broken}"; exit 1; }
asked="$(modinfo -k "${KVER}" -F firmware nouveau)"
listed="$(grep -E '^nvidia/[^/]+/gsp/gsp-[0-9.]+\.bin$' <<< "${asked}" | sort -V)"
packaged="$(rpm -ql nvidia-gpu-firmware)"
unpacked="$(mktemp -d)"
(cd "${unpacked}" && lsinitrd --unpack "/usr/lib/modules/${KVER}/initramfs.img" 'usr/lib/firmware/nvidia/*')
wanted=()
for chip in $(cut -d/ -f2 <<< "${listed}" | sort -u); do
    kept=""
    while IFS= read -r file; do
        # Some chips' folders are links, which the package lists once
        path="$(realpath -m "/usr/lib/firmware/${file%/*}")/${file##*/}.xz"
        ! grep -qxF "${path}" <<< "${packaged}" || kept="${path}"
    done < <(grep "^nvidia/${chip}/" <<< "${listed}")
    [[ -s "${kept}" ]] || { echo "No GSP firmware for ${chip}: ${kept}"; exit 1; }
    version="$(basename "${kept#*/gsp/gsp-}" .bin.xz)"
    while IFS= read -r file; do
        [[ -s "${unpacked}/usr/lib/firmware/${file}.xz" ]] \
            || { echo "Not in the initramfs: ${file}"; exit 1; }
    done < <(grep "^nvidia/${chip}/gsp/.*-${version}\.bin$" <<< "${asked}")
    wanted+=("$(realpath "${kept}")")
done
diff <(printf '%s\n' "${wanted[@]}" | sort -u) \
    <(find /usr/lib/firmware/nvidia -path '*/gsp/gsp-*.bin.xz' -type f | sort)
diff <(printf '%s\n' "${wanted[@]}" | sort -u) \
    <(cd "${unpacked}" && find usr/lib/firmware/nvidia -path '*/gsp/gsp-*.bin.xz' -type f -printf '/%p\n' | sort)
rm -r "${unpacked}"
grep -q 'plymouth/themes/sterenn/bgrt-fallback.png' /tmp/initramfs.txt
grep -q 'plymouth/themes/sterenn/sterenn.plymouth' /tmp/initramfs.txt
# TPM2 disk unlock (`ujust toggle-tpm2`): the recipe, our checks, the script
# that they run next, and TPM2 support in the initramfs (systemd-cryptsetup token)
grep -q '^toggle-tpm2:' /usr/share/ublue-os/just/shared.just
grep -q '/usr/bin/luks-tpm2-autounlock' /usr/share/ublue-os/just/shared.just
cmp /ctx/system_files/sterenn/usr/bin/luks-tpm2-autounlock /usr/bin/luks-tpm2-autounlock
test -x /usr/libexec/ublue-luks-tpm2-autounlock
grep -q '^get_luks_uuid()' /usr/libexec/ublue-luks-tpm2-autounlock
grep -q 'BASH_SOURCE' /usr/libexec/ublue-luks-tpm2-autounlock
for cmd in systemd-cryptenroll cryptsetup gum mokutil; do command -v "${cmd}"; done
grep -q 'libcryptsetup-token-systemd-tpm2.so' /tmp/initramfs.txt
grep -q 'libtss2-esys' /tmp/initramfs.txt

# Sterenn OS signing key and policy, and the signed image reference
test -s /etc/pki/containers/sterenn.pub
jq -e '.transports.docker."ghcr.io/sterenn-os"[0].keyPath == "/etc/pki/containers/sterenn.pub"' \
    /etc/containers/policy.json >/dev/null
grep -q 'ghcr.io/sterenn-os:' /etc/containers/registries.d/sterenn.yaml
grep -q 'use-sigstore-attachments: true' /etc/containers/registries.d/sterenn.yaml
jq -e '."image-ref" | startswith("ostree-image-signed:")' /usr/share/ublue-os/image-info.json >/dev/null

# ujust and its recipes
for f in bin/ujust share/ublue-os/just/00-entry.just share/ublue-os/just/apps.just \
         share/ublue-os/just/default.just share/ublue-os/just/update.just; do
    test -e "/usr/${f}"
done
# Sterenn OS recipes (60-custom.just) parse and are listed by ujust, and so
# are the inherited ones the guide names
recipes="$(just --justfile /usr/share/ublue-os/just/00-entry.just --summary | tr ' ' '\n')"
for recipe in toggle-dark-mode reset-cosmic-theme reset-cosmic-config export-cosmic-config \
              install-microsoft-fonts install-cli-tools install-dev-tools report-bug \
              enroll-secure-boot-key switch-channel check-update install-gaming clean-system \
              toggle-battery-limit toggle-flatpark toggle-tpm2 toggle-updates update update-firmware; do
    grep -qx -- "${recipe}" <<<"${recipes}" || { echo "ujust has no recipe ${recipe}"; exit 1; }
done
# and so is every command Control Center shows on hover (tools_details.rs)
shown="$(grep -ohE '"ujust [a-z0-9-]+( [a-z]+)?"' /ctx/build_files/first_steps/src/*.rs \
    | sed -E 's/^"ujust ([a-z0-9-]+).*/\1/' | sort -u)"
[[ -n "${shown}" ]]
for recipe in ${shown}; do
    grep -qx -- "${recipe}" <<<"${recipes}" || { echo "Control Center shows ujust ${recipe}, which ujust does not list"; exit 1; }
done

# `ujust report-bug`: the system details script runs anywhere (here without
# deployments) and prints the image name
test -x /usr/libexec/sterenn-system-info
/usr/libexec/sterenn-system-info | grep "^Image: ${IMAGE_NAME} " >/dev/null

# FlatPark (a second Flatpak remote) is offered but off: not in
# remotes.d nor in the image's installation, its descriptor and filter (apps
# also on Flathub only come from Flathub) ready for `ujust toggle-flatpark`
test ! -e /usr/share/flatpak/remotes.d/flatpark.flatpakrepo
if flatpak remotes --system --columns=name | grep -qx flatpark; then echo "FlatPark is on"; exit 1; fi
FLATPARK=/usr/share/sterenn/flatpak/flatpark.flatpakrepo
grep -q '^\[Flatpak Repo\]' "${FLATPARK}"
filter="$(sed -n 's/^Filter=//p' "${FLATPARK}")"
test "${filter}" = /usr/share/flatpak/flatpark.filter
grep -q '^deny ' "${filter}"
grep -qw toggle-flatpark <<<"${recipes}"
# GeForce NOW's repository (NVIDIA's): signed, kept aside until the app is
# installed, its filter letting only that app come from it
GFN=/usr/share/sterenn/flatpak/geforcenow.flatpakrepo
grep -q '^\[Flatpak Repo\]' "${GFN}"
grep -q '^GPGKey=.' "${GFN}"
grep -qx 'allow app/com.nvidia.geforcenow' /usr/share/sterenn/flatpak/geforcenow.filter
grep -qx 'deny \*' /usr/share/sterenn/flatpak/geforcenow.filter
if flatpak remotes --system --columns=name | grep -qx GeForceNOW; then echo "GeForce NOW's repository is on"; exit 1; fi
grep -q "${GFN}" /usr/libexec/sterenn-tools
if grep -q '^enable flatpark' /usr/lib/systemd/system-preset/*.preset; then exit 1; fi
systemctl is-enabled --quiet sterenn-flatpark-off.service
# Every listed command reads verb-object, and every install-<thing> has its
# remove-<thing>. The other names and the _setup-* installers still run, unlisted
grep -q '"Antigravity|cask|antigravity-ide-linux"' /usr/share/ublue-os/just/60-custom.just
for recipe in $(tr ' ' '\n' <<<"${recipes}" | grep '^install-'); do
    tr ' ' '\n' <<<"${recipes}" | grep -qx -- "remove-${recipe#install-}" \
        || { echo "ujust ${recipe} has no remove-${recipe#install-}"; exit 1; }
done
odd="$(tr ' ' '\n' <<<"${recipes}" \
    | grep -vE '^(install|remove|toggle|reset|export|switch|report|enroll|check|show|run|reboot|clean|update)(-|$)' || true)"
if [[ -n "${odd}" ]]; then echo "ujust commands not named verb-object:" ${odd}; exit 1; fi
for recipe in install-dev-tools install-vms install-lima reset-default-apps install-asus \
              install-jetbrains-toolbox install-opentabletdriver reboot-to-bios show-bios-info \
              show-logs show-previous-logs run-benchmark check-secure-boot reset-system report-bug; do
    tr ' ' '\n' <<<"${recipes}" | grep -qx -- "${recipe}"
done
for recipe in devmode toggle-devmode bug-report setup-vms setup-lima install-system-flatpaks \
              bios bios-info logs-this-boot logs-last-boot benchmark check-sb-key powerwash \
              jetbrains-toolbox toggle-user-motd device-info toggle-vms _setup-vms \
              _setup-lima _setup-jetbrains-toolbox; do
    if tr ' ' '\n' <<<"${recipes}" | grep -qx -- "${recipe}"; then echo "ujust ${recipe} still listed"; exit 1; fi
    just --justfile /usr/share/ublue-os/just/00-entry.just --show "${recipe}" >/dev/null
done
if grep -q '^export LC_' /etc/zsh/zprofile; then exit 1; fi
# Default applications: ours, and each one names an app the system has: a
# launcher of the image, or a first-boot flatpak (whose launcher only exists
# after the first boot)
grep -q CosmicStore /etc/xdg/mimeapps.list
grep -qx 'application/vnd.appimage=it.mijorus.gearlever.desktop' /etc/xdg/mimeapps.list
while IFS='=' read -r type apps; do
    app="${apps%%;*}"
    if [[ ! -f "/usr/share/applications/${app}" ]] \
        && ! grep -qx "\[Flatpak Preinstall ${app%.desktop}\]" \
            /usr/share/flatpak/preinstall.d/sterenn.preinstall; then
        echo "mimeapps.list: ${type} opens in ${app}, which is not installed"; exit 1
    fi
done < <(sed -n '/^\[Default Applications\]/,/^\[/{/^[a-z].*=/p}' /etc/xdg/mimeapps.list)
test -s /usr/share/icons/hicolor/scalable/apps/sterenn-update.svg
test -s /usr/share/icons/hicolor/scalable/apps/sterenn-tour-store.svg
test -s /usr/share/icons/sterenn/layer/apps/system-software-update.svg
for icon in help-browser org.gnome.Terminal cs-tiling; do
    test -s "/usr/share/icons/sterenn/layer/apps/${icon}.svg"
done
for remote in flathub cosmic; do
    grep -q '^\[Flatpak Repo\]' "/usr/share/flatpak/remotes.d/${remote}.flatpakrepo"
    flatpak remotes --system --columns=name | grep -qx "${remote}"
done
# Their app catalog (COSMIC Store's Explore page): downloaded at the first
# boot before the first-boot apps, refreshed after each boot
systemctl is-enabled sterenn-flatpak-catalog.service
systemctl is-enabled flatpak-appstream-refresh.timer
grep -qx 'Before=flatpak-preinstall.service' /usr/lib/systemd/system/sterenn-flatpak-catalog.service
grep -q '^ExecStart=/usr/bin/flatpak update --appstream --system' /usr/lib/systemd/system/flatpak-appstream-refresh.service
test -f /usr/share/flatpak/preinstall.d/sterenn.preinstall
# ... and no other first-boot list
[[ "$(ls /usr/share/flatpak/preinstall.d)" == sterenn.preinstall ]]
# First-boot flatpaks and `ujust reset-default-apps` install the same apps
diff <(sed -n 's/^\[Flatpak Preinstall \(.*\)\]$/\1/p' /usr/share/flatpak/preinstall.d/sterenn.preinstall | sort) \
     <(sed -n 's/^flatpak "\(.*\)"$/\1/p' /usr/share/ublue-os/homebrew/system-flatpaks.Brewfile | sort)
# No flatpak that duplicates a COSMIC app (Mission Center: COSMIC Monitor) or
# needs GNOME
for app in io.github.flattool.Ignition org.gnome.FileRoller org.gnome.Showtime \
           org.gnome.Decibels page.tesk.Refine org.gnome.Calendar org.gnome.Contacts \
           io.missioncenter.MissionCenter; do
    if grep -q "${app}" /usr/share/flatpak/preinstall.d/sterenn.preinstall; then exit 1; fi
done
test ! -e /usr/lib/systemd/system/flatpak-add-fedora-repos.service
# AppImages: Gear Lever on first boot, and the host can run both AppImage
# runtimes (older ones load libfuse.so.2, newer static ones need fusermount3)
grep -q '^\[Flatpak Preinstall it.mijorus.gearlever\]' /usr/share/flatpak/preinstall.d/sterenn.preinstall
test -e /usr/lib64/libfuse.so.2
command -v fusermount >/dev/null
command -v fusermount3 >/dev/null
systemctl --global is-enabled sterenn-appimage-update.timer
systemctl --global is-enabled sterenn-housekeeping.timer
systemctl --global is-enabled sterenn-backup-notice.path
# The family board: its window at sign-in, its launcher (its notifications:
# the session's watch)
# At sign-in, one entry starts the board, the missions, the sky and the
# capsule, once notifications show
grep -qx 'Exec=/usr/libexec/sterenn-sign-in-notices' \
    /etc/xdg/autostart/io.github.sterenn_os.SignInNotices.desktop
for notice in 'sterenn-tools --board-login' 'sterenn-tour --missions-login' \
    'sterenn-sky --notice' 'sterenn-capsule --notice'; do
    grep -qx "/usr/libexec/${notice} &" /usr/libexec/sterenn-sign-in-notices
done
command -v gdbus >/dev/null
grep -qx 'Exec=/usr/libexec/sterenn-tools --board' \
    /usr/share/applications/io.github.sterenn_os.Board.desktop
# Tonight's sky: its launcher, the time zones it finds the town from, its
# texts and its sky data
grep -qx 'Exec=/usr/libexec/sterenn-sky' /usr/share/applications/io.github.sterenn_os.Sky.desktop
test -s /usr/share/zoneinfo/zone1970.tab
if ldd /usr/libexec/sterenn-sky | grep 'not found'; then
    echo "sterenn-sky: missing libraries"; exit 1
fi
/usr/libexec/sterenn-sky --check
# Capsule of the day: its launcher, its texts, its sixty pictures with their
# small copies, and their credits
grep -qx 'Exec=/usr/libexec/sterenn-capsule' \
    /usr/share/applications/io.github.sterenn_os.Capsule.desktop
if ldd /usr/libexec/sterenn-capsule | grep 'not found'; then
    echo "sterenn-capsule: missing libraries"; exit 1
fi
/usr/libexec/sterenn-capsule --check
/usr/libexec/sterenn-capsule --check-pictures
test -s /usr/share/licenses/sterenn-capsule/CREDITS
# Downloads: its launcher, its texts, its engine on the system's libcurl,
# started by its socket and at sign-in when a download is still to come,
# and the browsers' way to it. A magnet link or a .torrent opens in it,
# from Firefox too (without asking)
grep -qx 'Exec=/usr/libexec/sterenn-downloads %u' \
    /usr/share/applications/io.github.sterenn_os.Downloads.desktop
grep -qx 'MimeType=x-scheme-handler/magnet;application/x-bittorrent;' \
    /usr/share/applications/io.github.sterenn_os.Downloads.desktop
for type in x-scheme-handler/magnet application/x-bittorrent; do
    grep -qx "${type}=io.github.sterenn_os.Downloads.desktop" /etc/xdg/mimeapps.list
done
jq -e '.policies.Handlers
    | .schemes.magnet == {"action": "useSystemDefault", "ask": false}
      and .mimeTypes."application/x-bittorrent" == {"action": "useSystemDefault", "ask": false}
      and .extensions.torrent == {"action": "useSystemDefault", "ask": false}' \
    "${FIREFOX_POLICIES}" >/dev/null
for program in sterenn-downloads sterenn-downloads-engine; do
    if ldd "/usr/libexec/${program}" | grep 'not found'; then
        echo "${program}: missing libraries"; exit 1
    fi
done
ldd /usr/libexec/sterenn-downloads-engine | grep 'libcurl\.so\.4' >/dev/null
/usr/libexec/sterenn-downloads --check
systemctl --global is-enabled sterenn-downloads.socket
systemctl --global is-enabled sterenn-downloads-resume.service
systemctl --global is-enabled sterenn-downloads-browsers.service
# One socket per browser of src/downloads_browser_list.rs
for browser in org.mozilla.firefox com.google.Chrome com.brave.Browser org.chromium.Chromium \
    com.microsoft.Edge com.vivaldi.Vivaldi app.zen_browser.zen io.gitlab.librewolf-community \
    net.waterfox.waterfox one.ablaze.floorp; do
    systemctl --global is-enabled "sterenn-downloads-browser@${browser}.socket"
done
# The relay runs in a browser's Flatpak runtime: static, no library of ours
ldd /usr/libexec/sterenn-downloads-relay 2>&1 | grep -qE 'statically linked|not a dynamic executable'
# The videos of web pages: the service that fetches the tool, its account
# and folder, yt-dlp's key (its fingerprint, as the engine checks it), and
# what the tool needs in the image: Python 3.11 or later, ffmpeg (picture
# and sound put together), bubblewrap (its sandbox), gpgv (the signature)
systemctl is-enabled sterenn-video-tool.socket
grep -q '^u sterenn-video-tool ' /usr/lib/sysusers.d/sterenn-video-tool.conf
grep -q '^d /var/lib/sterenn-video-tool 0755 sterenn-video-tool ' \
    /usr/lib/tmpfiles.d/sterenn-video-tool.conf
gpg_home="$(mktemp -d)"
gpg --homedir "${gpg_home}" --with-colons --show-keys /usr/share/sterenn/video-tool/yt-dlp.asc |
    grep -x 'fpr:::::::::AC0CBBE6848D6A873464AF4E57CF65933B5A7581:' >/dev/null
rm -rf "${gpg_home}"
python3 -c 'import sys; sys.exit(sys.version_info < (3, 11))'
for program in ffmpeg gpgv bwrap systemd-run; do
    command -v "${program}" >/dev/null
done
# Torrents: Fedora's Transmission, 4.1 or later (the names of its settings
# and of its JSON-RPC), that only sterenn-torrent@.service may run: closed
# to all but a group whose id nothing else in the image takes. Fedora's own
# service masked, the gate's socket, and our settings as Transmission reads
# them: nothing sent, no port opened on the router, no local discovery, no
# scripts, no watch folder, a private socket
transmission_version="$(/usr/bin/transmission-daemon --version 2>&1 | sed -nE 's/^transmission-daemon ([0-9]+\.[0-9]+).*/\1/p')"
[[ "$(printf '4.1\n%s\n' "${transmission_version}" | sort -V | head -n 1)" == 4.1 ]]
[[ "$(stat -c '%u %g %a' /usr/bin/transmission-daemon)" == "0 60600 750" ]]
grep -qx 'g sterenn-torrent 60600' /usr/lib/sysusers.d/sterenn-torrent.conf
if getent group 60600 | grep -v '^sterenn-torrent:'; then
    echo "group id 60600 is taken"; exit 1
fi
[[ "$(systemctl is-enabled transmission-daemon.service 2>&1 || true)" == masked ]]
systemctl is-enabled sterenn-torrent-gate.socket
# The services every account can ask have a limit by account
sockets="$(grep -lx 'SocketMode=0666' /usr/lib/systemd/system/sterenn-*.socket)"
for socket in ${sockets}; do
    grep -q '^MaxConnectionsPerSource=' "${socket}" || { echo "${socket##*/}: no limit by account"; exit 1; }
done
test -x /usr/libexec/sterenn-torrent-gate
torrent_home="$(mktemp -d -p /var/tmp)"
cp /usr/share/sterenn/torrent/settings.json "${torrent_home}/"
# A copy of it, out of the build's /tmp (which may forbid running
# programs): the build machine's AppArmor keeps
# /usr/bin/transmission-daemon to its usual folders
install -m 0700 /usr/bin/transmission-daemon "${torrent_home}/transmission-daemon"
HOME="${torrent_home}" "${torrent_home}/transmission-daemon" --dump-settings --config-dir "${torrent_home}" |
    python3 -I -c '
import json, sys
# Its log lines may come first, on the same output
lines = sys.stdin.read().splitlines()
start = next((at for at, line in enumerate(lines) if line.startswith("{")), len(lines))
print("\n".join(lines[:start]), file=sys.stderr)
read = json.JSONDecoder().raw_decode("\n".join(lines[start:]))[0]
wanted = {"speed_limit_up_enabled": True, "speed_limit_up": 0, "ratio_limit_enabled": True,
          "ratio_limit": 0, "port_forwarding_enabled": False, "lpd_enabled": False,
          "script_torrent_added_enabled": False, "script_torrent_done_enabled": False,
          "script_torrent_done_seeding_enabled": False, "watch_dir_enabled": False,
          "rpc_socket_mode": "0600", "encryption": "preferred", "peer_limit_global": 60,
          "peer_limit_per_torrent": 40, "umask": "077", "start_added_torrents": False}
wrong = {key: read.get(key) for key, value in wanted.items() if read.get(key) != value}
sys.exit(f"Transmission reads these settings otherwise: {wrong}" if wrong else 0)'
rm -rf "${torrent_home}"
# Explorer's missions: their launcher, hidden but for a child (the visible
# copy is written in the child's session at sign-in)
grep -qx 'Exec=/usr/libexec/sterenn-tour --missions' \
    /usr/share/applications/io.github.sterenn_os.Missions.desktop
grep -qx 'NoDisplay=true' /usr/share/applications/io.github.sterenn_os.Missions.desktop
# The Games folder, made at login, and the icons Files shows for it and for
# Projects (the patched Files reads both from user-dirs.dirs)
test -x /usr/libexec/sterenn-games-folder
systemctl --global is-enabled sterenn-games-folder.service
# Saved passwords: gnome-keyring keeps them, and the ones of an account that
# comes from a system where oo7 did are copied at its first sign-in. Nothing
# here writes oo7's keyrings, where that copy looks: its daemon only runs
# for the copy.
grep -q '^Exec=/usr/bin/gnome-keyring-daemon ' \
    /usr/share/dbus-1/services/org.freedesktop.secrets.service
if grep -q '^SystemdService=' /usr/share/dbus-1/services/org.freedesktop.secrets.service; then exit 1; fi
if systemctl --global is-enabled oo7-daemon.service; then exit 1; fi
systemctl --global is-enabled sterenn-keyring-import.service
XDG_RUNTIME_DIR=/tmp systemd-analyze --user --recursive-errors=no verify sterenn-keyring-import.service
/ctx/build_files/keyring-import-test.sh
# OpenTabletDriver's daemon in every session, once installed for everyone
systemctl --global is-enabled sterenn-opentabletdriver.service
# .7z and .rar in Files: the official 7-Zip for its helper only (not on
# PATH), and the patched Files that runs `sterenn-tools --extract`
/usr/libexec/sterenn-7zip/7zz | grep -q '^7-Zip (z) '
# (a build without the RAR code reads no .rar: its formats list says it)
grep -qw 'Rar5' <<< "$(/usr/libexec/sterenn-7zip/7zz i)"
if command -v 7zz >/dev/null; then echo "7zz is on PATH"; exit 1; fi
grep -q 'application/x-7z-compressed' /usr/bin/cosmic-files
grep -q 'application/vnd.rar' /usr/bin/cosmic-files
grep -q -- '--extract' /usr/bin/cosmic-files
command -v bwrap >/dev/null
# The session's watch: which app closed for lack of memory ("Open again"
# relaunches it with gio), and USB sticks written within seconds, whose
# udev rule asks its helper how much they may keep in memory
systemctl --global is-enabled sterenn-session-watch.service
test "$(readlink /usr/libexec/sterenn-session-watch)" = sterenn-tools
test "$(readlink /usr/libexec/sterenn-notify)" = sterenn-tools
test -x /usr/bin/gio
test -x /usr/libexec/sterenn-usb-cache
command -v lsblk >/dev/null
# The AI assistant's model server: enabled by an account that sets it up,
# never for everyone
test -s /usr/lib/systemd/user/sterenn-llmman.service
if systemctl --global is-enabled sterenn-llmman.service; then exit 1; fi
test -s /usr/share/icons/sterenn/layer/places/folder-projects.svg
test -e /usr/share/icons/sterenn/layer/places/folder-games.svg
grep -q XDG_GAMES_DIR /usr/bin/cosmic-files
# The Family folder shared by the accounts: its group, the service that
# makes it and sets who may write there, its part in each session, and its
# icons and name in Files (patch.py)
grep -qx 'g sterenn-family -' /usr/lib/sysusers.d/sterenn-family.conf
test -x /usr/libexec/sterenn-family-folder
if ldd /usr/libexec/sterenn-family-folder | grep 'not found'; then
    echo "sterenn-family-folder: missing libraries"; exit 1
fi
systemctl is-enabled sterenn-family-folder.service
systemctl is-enabled sterenn-family-folder.path
systemctl is-enabled sterenn-family-folder-rules.path
systemctl --global is-enabled sterenn-family-folder-session.service
test -s /usr/share/icons/sterenn/layer/places/folder-family.svg
test -s /usr/share/icons/sterenn/layer/places/folder-family-symbolic.svg
grep -q /var/home/Family /usr/bin/cosmic-files
# Its warning and the Maintenance page's "Empty" (gio trash --empty)
command -v notify-send >/dev/null
command -v gio >/dev/null
# LocalSend: first-boot app, its port open, the tour's QR code
grep -q '^\[Flatpak Preinstall org.localsend.localsend_app\]' /usr/share/flatpak/preinstall.d/sterenn.preinstall
firewall-offline-cmd --zone=public --query-service=localsend >/dev/null
# Your phone: KDE Connect, its daemon only for an account that linked a
# phone, its launchers hidden. Phones and cameras plugged in show in Files
test -x /usr/bin/kdeconnectd
grep -qx 'Exec=/usr/libexec/sterenn-phone-daemon' /etc/xdg/autostart/org.kde.kdeconnect.daemon.desktop
grep -qx 'Exec=/usr/libexec/sterenn-phone-daemon --activated' /usr/share/dbus-1/services/org.kde.kdeconnect.service
if grep -q '^SystemdService=' /usr/share/dbus-1/services/org.kde.kdeconnect.service; then
    echo "KDE Connect is started by a systemd unit, not sterenn-phone-daemon" >&2; exit 1
fi
test -x /usr/libexec/sterenn-phone-daemon
for app in app daemon handler nonplasma sms; do
    grep -qx 'NoDisplay=true' "/usr/share/applications/org.kde.kdeconnect.${app}.desktop" \
        || { echo "KDE Connect launcher ${app} shows in the App Library" >&2; exit 1; }
done
for plugin in battery findmyphone notifications sftp share; do
    test -s "/usr/lib64/qt6/plugins/kdeconnect/kdeconnect_${plugin}.so"
done
command -v sshfs >/dev/null
for backend in mtp afc gphoto2; do
    test -x "/usr/libexec/gvfsd-${backend}"
    test -s "/usr/share/gvfs/mounts/${backend}.mount"
done
# Nothing else answers from the network by default: no SSH server, and the
# firewall on, in its public zone, with no port opened by hand and only
# these services (not even ssh)
for unit in sshd.service sshd.socket; do
    if systemctl is-enabled --quiet "${unit}" 2>/dev/null; then
        echo "${unit} is enabled"; exit 1
    fi
done
systemctl is-enabled firewalld.service
test "$(firewall-offline-cmd --get-default-zone)" = public
test -z "$(firewall-offline-cmd --zone=public --list-ports)"
test "$(firewall-offline-cmd --zone=public --list-services | tr ' ' '\n' | sort | paste -sd ' ')" = "dhcpv6-client kdeconnect localsend mdns"
test -s /usr/share/sterenn/localsend-qr.svg
test -s /usr/share/sterenn/kdeconnect-qr.svg

IMPORTANT_PACKAGES=(
    cosmic-session
    cosmic-greeter
    cosmic-comp
    cosmic-store
    cosmic-files
    cosmic-term
    distrobox
    fish
    flatpak
    pipewire
    systemd
    tailscale
    wireplumber
    zsh
)
for package in "${IMPORTANT_PACKAGES[@]}"; do
    rpm -q "${package}" >/dev/null || { echo "Missing package: ${package}"; exit 1; }
done
# uupd is built in Containerfile.helpers, not installed from a package
uupd --version >/dev/null
# Its lock, for root alone from the start
grep -qx 'f /run/uupd.lock 0600 root root -' /usr/lib/tmpfiles.d/sterenn-state.conf
grep -aqF /run/uupd.lock "$(command -v uupd)"

# The license texts of what is built or downloaded here, not by a package:
# ours, the crates built into our programs (with the GPL-3.0 of COSMIC's
# panel crates, see docs/architecture.md), uupd's and Starship's
licenses=/usr/share/licenses
grep -q "Apache License" "${licenses}/sterenn-os/LICENSE"
grep -q "^  cosmic-panel-config " "${licenses}/sterenn-os/THIRD-PARTY.txt"
# (the GPL-3.0 text right after the panel crate's name, as licenses.py writes it)
awk '/^Shipped by: / { head = 1; panel = 0 }
    head && /cosmic-panel-config / { panel = 1 }
    head && /^=+$/ { head = 0; at = NR }
    panel && !head && NR <= at + 6 && /Version 3, 29 June 2007/ { ok = 1 }
    END { exit !ok }' "${licenses}/sterenn-os/THIRD-PARTY.txt"
grep -q "source" "${licenses}/sterenn-os/README"
# Each program built here is named there and in THIRD-PARTY.txt. The relay,
# static, with glibc's license
for program in /usr/libexec/sterenn-* /usr/lib64/security/pam_sterenn_parental.so; do
    # A link (each app, sterenn-updates, sterenn-notify...) is another
    # name of the apps' program
    [[ -f "${program}" && ! -L "${program}" && "$(head -c 4 "${program}")" == $'\x7fELF' ]] || continue
    grep -qE -- "${program##*/}[, ]" "${licenses}/sterenn-os/README"
    grep -qE -- "${program##*/}[, ]" "${licenses}/sterenn-os/THIRD-PARTY.txt"
done
grep -q "GNU LESSER GENERAL PUBLIC LICENSE" "${licenses}/glibc/COPYING.LIB"
# The COSMIC programs rebuilt with our changes are said to be modified, each
# with the GPL-3.0 of its package
for program in cosmic-comp cosmic-greeter cosmic-greeter-daemon cosmic-applets cosmic-files cosmic-files-applet cosmic-osd cosmic-store; do
    grep -qE -- "${program}[, ]" "${licenses}/sterenn-os/README"
    package="$(rpm -qf --qf '%{NAME}\n' "/usr/bin/${program}")"
    grep -rqs "GNU GENERAL PUBLIC LICENSE" "${licenses}/${package}" \
        || { echo "/usr/bin/${program}: no GPL text in ${licenses}/${package}"; exit 1; }
done
test -n "$(find "${licenses}/uupd" -maxdepth 1 -type f)"
grep -q "^ISC License" "${licenses}/starship/LICENSE"
grep -q "unRAR" "${licenses}/sterenn-7zip/License.txt"
grep -q "GNU LESSER GENERAL PUBLIC LICENSE" "${licenses}/sterenn-7zip/COPYING.LIB"
# What comes from other repositories than Fedora's: a package has its license,
# or one built with it, or we add it
declare -A licensed=()
while read -r package source; do
    # (some don't say which of their files are licenses)
    licensed["${source}"]+="$({ rpm -q --licensefiles "${package}"
        rpm -ql "${package}" | grep "^${licenses}/"
        find "${licenses}/${package}"; } 2>/dev/null | tr '\n' '\0' \
        | find -L -files0-from - -maxdepth 0 -type f -size +0 -print -quit 2>/dev/null || true)"
done < <(rpm -qa --qf '%{NAME} %{SOURCERPM} %{VENDOR}\n' | awk '$3 != "Fedora" && $1 != "gpg-pubkey" { print $1, $2 }')
(( ${#licensed[@]} > 0 ))
for source in "${!licensed[@]}"; do
    [[ -n "${licensed[${source}]}" ]] || { echo "${source}: no license in ${licenses}"; exit 1; }
done
# The Nerd Font symbols, the COSMIC theme bundles (wallpapers) and the cursors
test -s "${licenses}/nerd-fonts-symbols/LICENSE"
test -n "$(find "${licenses}/cosmic-theme-bundles" -maxdepth 1 -type f -size +0)"
test -s /usr/share/icons/Bibata-Modern-sterenn/LICENSE

# Everyday pieces: printing, scanning, codecs, fonts, disks, file previews
rpm -q cups cups-pk-helper foomatic-db-ppds system-config-printer hplip \
    gutenprint-cups \
    ptouch-driver printer-driver-brlaser foo2zjs nss-mdns \
    sane-backends sane-backends-drivers-scanners sane-airscan ipp-usb \
    fwupd upower \
    ffmpeg gstreamer1-plugin-libav gstreamer1-plugins-good \
    liberation-sans-fonts google-carlito-fonts google-crosextra-caladea-fonts \
    gnome-disk-utility papers-thumbnailer gnome-epub-thumbnailer cabextract
# Cisco alone may give its openh264. Without this stand-in, dnf brings it with
# another package, and the live ISO's installer cannot be added
rpm -q noopenh264
if rpm -q openh264 || grep -h excludepkgs /etc/dnf/repos.override.d/*; then exit 1; fi
# Chinese, Japanese and Korean: one set of fonts, regular and bold
for language in ja ko zh-cn zh-hk zh-tw; do
    for font in sans-serif sans-serif:bold monospace monospace:bold serif serif:bold; do
        weight=80
        [[ "${font}" != *:bold ]] || weight=200
        [[ "$(fc-match -f '%{file} %{weight}' "${font}:lang=${language}")" == *CJK-VF*" ${weight}" ]] \
            || { echo "${language}: no ${font} font"; exit 1; }
    done
done
! rpm -q google-noto-sans-cjk-fonts || exit 1
systemctl is-enabled cups.socket
systemctl is-enabled fwupd-refresh.timer
[[ "$(systemctl is-enabled passim.service || true)" == masked ]]
systemctl is-enabled avahi-daemon.service
# Printers are added without the terminal: Print Settings
# (system-config-printer, through cups-pk-helper) is in the app list
grep -q '^Exec=system-config-printer' /usr/share/applications/system-config-printer.desktop
! grep -qE '^(NoDisplay=true|OnlyShowIn=)' /usr/share/applications/system-config-printer.desktop \
    || { echo "Print Settings is hidden from the app list"; exit 1; }
rpm -ql papers-thumbnailer | grep '^/usr/share/thumbnailers/.*\.thumbnailer$' >/dev/null
# Game controllers work for every app (Steam, Heroic, emulators, Flatpak or
# not) without installing anything: the game-devices-udev rules
rules=/usr/lib/udev/rules.d
for vendor in valve sony microsoft nintendo 8bitdo; do
    test -s "${rules}/71-${vendor}-gdu.rules" \
        || { echo "Missing game controller rules: 71-${vendor}-gdu.rules"; exit 1; }
done
test -s "${rules}/71-uinput-dev-early-creation.rules"
grep -qi '28de' "${rules}/71-valve-gdu.rules"
grep -qi '054c' "${rules}/71-sony-gdu.rules"
# Our udev rules, and those we copied: right for this udev, with groups and
# programs that exist. None opens all the devices of a maker to every account.
mapfile -t our_rules < <(find "/ctx/system_files/sterenn${rules}" -name '*.rules' -printf "${rules}/%f\n")
udevadm verify --no-style "${our_rules[@]}"
for program in $(grep -hv '^ *#' "${our_rules[@]}" \
    | grep -oE '(RUN|PROGRAM|IMPORT)(\{program\})? *[+:=]+ *"[^" ]+' | sed 's/.*"//' | sort -u); do
    # (udev looks for a name alone in its own folder)
    [[ "${program}" == /* ]] || program="/usr/lib/udev/${program}"
    test -x "${program}" || { echo "A udev rule runs ${program}, which is not here"; exit 1; }
done
if grep -E '^[^#]*MODE *:?= *"[0-7]*[1-7]"' "${our_rules[@]}" | grep -v idProduct; then
    echo "A udev rule opens more than one device to every account"; exit 1
fi
# Input Remapper is asked about a device only while its service runs, and
# still at each login (50-services.sh)
[[ "$(grep -c '^[^#]*RUN+=' "${rules}/99-input-remapper.rules")" == 1 ]]
grep -q '^ACTION=="add", .*, TEST=="/sys/fs/cgroup/system.slice/input-remapper.service", RUN+="/bin/input-remapper-control ' \
    "${rules}/99-input-remapper.rules"
udevadm verify --no-style "${rules}/99-input-remapper.rules"
grep -q '^Exec=.*input-remapper-control --command autoload' /etc/xdg/autostart/input-remapper-autoload.desktop
# Arduino, ESP32 and similar boards (70-sterenn-boards.rules): the kernel's
# drivers of their serial ports
for driver in cdc_acm ch341 cp210x ftdi_sio pl2303; do
    modinfo -k "${KVER}" "${driver}" >/dev/null \
        || { echo "Missing driver for Arduino and ESP32 boards: ${driver}"; exit 1; }
done
# Microsoft core fonts are never shipped in the image (their license forbids
# redistribution): users fetch them with `ujust install-microsoft-fonts`
test -z "$(find /usr/share/fonts -iname 'arial*.ttf' -o -iname 'verdana*.ttf')"

# No GNOME Shell package may end up in the image
for package in gnome-shell gdm mutter; do
    if rpm -q "${package}" >/dev/null; then
        echo "Unexpected GNOME package: ${package}"; exit 1
    fi
done

# COSMIC must come from Fedora packages (not a COPR)
for package in cosmic-session cosmic-comp; do
    vendor="$(rpm -q --qf '%{VENDOR}' "${package}")"
    [[ "${vendor}" == "Fedora Project" ]] || { echo "${package} does not come from Fedora (${vendor})"; exit 1; }
done

systemctl is-enabled cosmic-greeter.service
# docker CLI works through the rootless Podman socket (ujust install-dev-tools installs docker)
systemctl --global is-enabled podman.socket
test -x /usr/share/ublue-os/user-setup.hooks.d/30-docker-podman.sh
# VS Code's development containers call Podman itself
test -x /usr/share/ublue-os/user-setup.hooks.d/40-dev-containers.sh
test -x /usr/libexec/sterenn-dev-containers
test "$(systemctl get-default)" = graphical.target

# Power profiles for laptops: tuned-ppd answers COSMIC's power profile
# requests, with battery detection. Power-profiles-daemon conflicts with it
rpm -q tuned tuned-ppd thermald upower
if rpm -q power-profiles-daemon; then
    echo "power-profiles-daemon conflicts with tuned-ppd"; exit 1
fi
systemctl is-enabled tuned.service tuned-ppd.service thermald.service
test -f /usr/share/dbus-1/system-services/net.hadess.PowerProfiles.service
test -f /usr/share/dbus-1/system-services/org.freedesktop.UPower.PowerProfiles.service
grep -qx 'battery_detection=true' /etc/tuned/ppd.conf
grep -qx 'balanced=balanced-battery' /etc/tuned/ppd.conf
test -f /usr/lib/tuned/profiles/balanced-battery/tuned.conf ||
    test -f /usr/lib/tuned/balanced-battery/tuned.conf

# The avatar a user picks shows on the login screen too
test -x /usr/libexec/sterenn-login-pictures
systemctl is-enabled sterenn-login-pictures.path sterenn-login-pictures.service
# (started at each change, with no start limit that would stop the path unit)
grep -qx 'StartLimitIntervalSec=0' /usr/lib/systemd/system/sterenn-login-pictures.service

# Installer keyboard layout and clock format copied to COSMIC user settings
test -x /usr/libexec/sterenn-user-defaults
systemctl is-enabled sterenn-user-defaults.service
# Our tour for an account that comes from another system, once, and never
# again for an account of ours: one made here, or one that took the tour
account="$(mktemp -d)"
tour="${account}/.config/sterenn/first-steps-pending"
user_defaults() { HOME="${account}" /usr/libexec/sterenn-user-defaults --user; }
mkdir -p "${account}/.config/dconf"
user_defaults
test -f "${account}/.config/cosmic-initial-setup-done"
test -f "${tour}"
rm "${tour}"
user_defaults
test ! -e "${tour}"
rm -r "${account}/.config/sterenn" "${account}/.config/cosmic-initial-setup-done"
mkdir -p "${account}/.local/state/sterenn"
user_defaults
test ! -e "${tour}"
test ! -e "${account}/.config/cosmic-initial-setup-done"
rm -r "${account:?}"

# COSMIC's first-run assistant is skipped for new accounts (our tour opens
# instead, with its welcome illustration)
test -f /etc/skel/.config/cosmic-initial-setup-done
test -f /usr/share/sterenn/tour-welcome.svg

# COSMIC's settings service starts through sterenn-settings-daemon, which keeps
# SIGHUP from it (build_files/20-cosmic.sh)
[[ "$(realpath /usr/bin/cosmic-settings-daemon)" == /usr/libexec/sterenn-settings-daemon ]]
test -x /usr/libexec/sterenn-settings-daemon
/usr/bin/env --block-signal=HUP grep -q '^SigBlk:.*[13579bdf]$' /proc/self/status
[[ "$(head -c 4 /usr/libexec/cosmic-settings-daemon)" == $'\x7fELF' ]]

# Virtual machines: guest agents, and the screen follows the window size
# (tests/vm-boot-test.sh resizes the test virtual machine)
rpm -q spice-vdagent qemu-guest-agent wlr-randr
test -x /usr/libexec/sterenn-vm-display
grep -qx 'Exec=/usr/libexec/sterenn-vm-display' \
    /etc/xdg/autostart/io.github.sterenn_os.VmDisplay.desktop
# and the login screen's (build_files/23-greeter.sh)
test -x /usr/libexec/sterenn-greeter-session
grep -q 'cosmic-comp /usr/libexec/sterenn-greeter-session' "$(command -v cosmic-greeter-start)"
command -v setpriv spice-vdagent

# Backups (Déjà Dup, build_files/30-packages.sh): the package starts its
# monitor at login in every desktop, which runs the automatic backups
rpm -q deja-dup
monitor_desktop=/etc/xdg/autostart/org.gnome.DejaDup.Monitor.desktop
grep -q '^Exec=.*deja-dup-monitor' "${monitor_desktop}"
if grep -qE '^(OnlyShowIn|NotShowIn|Hidden)=' "${monitor_desktop}"; then
    echo "${monitor_desktop} is limited to some desktops" >&2; exit 1
fi
# Déjà Dup and Input Remapper in Sterenn OS's languages (32-app-translations.sh):
# texts of their main screens, looked up as the apps do, for languages with
# and without a country of their own translation
python3 -I - <<'PY'
import gettext

APPS = {
    "deja-dup": ("/usr/share/locale", [
        "Create Your First _Backup…", "_Restore From a Previous Backup…",
        "Bro_wse Backups", "Storage _Location"]),
    "input-remapper": ("/usr/share/input-remapper/lang", ["Presets", "Stop", "Devices"]),
}
for locale in ["fr_FR", "fr_CH", "de_DE", "de_CH", "es_ES", "it_IT", "nl_NL", "nl_BE", "pl_PL", "pt_BR"]:
    for domain, (localedir, texts) in APPS.items():
        catalog = gettext.translation(domain, localedir, languages=[locale])
        for text in texts:
            if catalog.gettext(text) == text:
                raise SystemExit(f"{domain}: {text!r} is not translated for {locale}")
PY
grep -qx 'Name\[fr\]=Sauvegardes Déjà Dup' /usr/share/applications/org.gnome.DejaDup.desktop

# The six apps with a window: one program, each app a link to it
# (10-system-files.sh)
test -x /usr/libexec/sterenn-apps
for app in sterenn-tour sterenn-tools sterenn-parental-controls sterenn-sky sterenn-capsule \
    sterenn-downloads; do
    test "$(readlink "/usr/libexec/${app}")" = sterenn-apps \
        || { echo "/usr/libexec/${app} is not a link to sterenn-apps" >&2; exit 1; }
done

# First steps tour: opened once for new accounts, at the first login.
# It runs and every text has its French translation
test -f /etc/skel/.config/sterenn/first-steps-pending
test -x /usr/libexec/sterenn-tour
test -x /usr/libexec/sterenn-first-steps-autostart
grep -qx 'Exec=/usr/libexec/sterenn-first-steps-autostart' \
    /etc/xdg/autostart/io.github.sterenn_os.FirstSteps.desktop
test -f /usr/share/applications/io.github.sterenn_os.FirstSteps.desktop
test -f /usr/share/icons/hicolor/scalable/apps/sterenn-welcome.svg
# Icons of the tour pages (build_files/first_steps/src/main.rs): the apps'
# own, in color, and the symbols of a child's rules drawn for Sterenn OS,
# found in the Sterenn OS icon theme (its layer, Tela) or hicolor
for icon in sterenn-welcome \
    sterenn-update sterenn-parental-controls sterenn-tools com.system76.CosmicStore \
    webapp-manager org.mozilla.firefox steam cs-tiling org.gnome.Terminal \
    sterenn-time-left-symbolic sterenn-more-time-symbolic sterenn-web-filter-symbolic; do
    [[ -n "$(find /usr/share/icons/sterenn /usr/share/icons/Tela-circle-4f8dff \
        /usr/share/icons/hicolor -name "${icon}.svg" -print -quit)" ]] \
        || { echo "Tour icon ${icon} not found" >&2; exit 1; }
done
# Wallpaper choice: each wallpaper has its small thumbnail (branding/tour/thumbnails.py)
for wallpaper in /usr/share/backgrounds/sterenn/*.jpg; do
    test -s "/usr/share/sterenn/wallpapers/${wallpaper##*/}" \
        || { echo "No tour thumbnail for ${wallpaper##*/}" >&2; exit 1; }
done
# Keyboard shortcuts sheet, and the dialog that explains Windows and other
# distributions' packages, opened by default for them
grep -qx 'Exec=/usr/libexec/sterenn-tour --shortcuts' \
    /usr/share/applications/io.github.sterenn_os.Shortcuts.desktop
grep -qx 'Exec=/usr/libexec/sterenn-tour --open %f' \
    /usr/share/applications/io.github.sterenn_os.OpenPackage.desktop
grep -qx 'Exec=/usr/libexec/sterenn-tools --tool phone' \
    /usr/share/applications/io.github.sterenn_os.Phone.desktop
grep -qx 'Exec=/usr/libexec/sterenn-tour --belongings' \
    /usr/share/applications/io.github.sterenn_os.Belongings.desktop
for type in application/x-ms-dos-executable application/x-msi application/vnd.debian.binary-package \
    application/x-rpm; do
    grep -qx "${type}=io.github.sterenn_os.OpenPackage.desktop" /etc/xdg/mimeapps.list \
        || { echo "${type} does not open the package dialog" >&2; exit 1; }
done
# (libcosmic binary: its libraries resolve, and the check needs no display)
if ldd /usr/libexec/sterenn-tour | grep 'not found'; then
    echo "sterenn-tour: missing libraries"; exit 1
fi
/usr/libexec/sterenn-tour --check
# The welcome page's Display row (Normal or Large) sets the screens' scale
# with cosmic-randr (src/display_size.rs)
command -v cosmic-randr >/dev/null

# Control Center: its launchers (the Updates one opens its Updates page,
# so does /usr/libexec/sterenn-updates), its translations, the root helpers
# it runs with pkexec (polkit actions, limited to those programs), the
# scripts it shares with `ujust clean-system` and `ujust report-bug`, and
# uupd going through the bootc wrapper that keeps a version left behind from
# coming back
grep -qx 'Exec=/usr/libexec/sterenn-tools' \
    /usr/share/applications/io.github.sterenn_os.Tools.desktop
grep -qx 'Icon=sterenn-tools' /usr/share/applications/io.github.sterenn_os.Tools.desktop
test -s /usr/share/icons/hicolor/scalable/apps/sterenn-tools.svg
# The Change computers tool's own symbol (branding/icons/build.py)
test -s /usr/share/icons/hicolor/scalable/apps/sterenn-tools-transfer-symbolic.svg
grep -qx 'Exec=/usr/libexec/sterenn-tools --updates' \
    /usr/share/applications/io.github.sterenn_os.Updates.desktop
grep -qx 'Icon=sterenn-update' /usr/share/applications/io.github.sterenn_os.Updates.desktop
test "$(readlink /usr/libexec/sterenn-updates)" = sterenn-tools
if ldd /usr/libexec/sterenn-tools | grep 'not found'; then
    echo "sterenn-tools: missing libraries"; exit 1
fi
/usr/libexec/sterenn-tools --check
# The pages of COSMIC Settings that the apps open are in the image's one:
# it does not start with a page that it does not know
calls="$(find /ctx/build_files/first_steps/src -name '*.rs' ! -name '*_tests.rs' ! -name '*_check.rs' \
    -exec cat {} + | tr -s ' \n' ' ' \
    | grep -oE '"cosmic-settings", (&\[)?"[a-z-]+"|OpenSettings\( ?"[a-z-]+"')"
pages="$({
    echo "${calls}"
    sed -n '/^const COSMIC_PAGES/,/^\];/p' /ctx/build_files/first_steps/src/overview_search.rs
    sed -n '/ SETTINGS_PAGES: /,/^\];/p' /ctx/build_files/first_steps/src/tools_menu.rs
} | grep -oE '"[a-z-]+"[,)]*$' | tr -d '",)' | grep -v -- '-symbolic$' | sort -u)"
(($(wc -l <<<"${calls}") >= 8 && $(wc -l <<<"${pages}") >= 15)) \
    || { echo "Few pages of COSMIC Settings found in the apps: ${pages}"; exit 1; }
for page in ${pages}; do
    cosmic-settings "${page}" --help >/dev/null \
        || { echo "COSMIC Settings has no page ${page}"; exit 1; }
done
grep -qx 'Exec=/usr/libexec/sterenn-tools --quick' \
    /usr/share/applications/io.github.sterenn_os.QuickMenu.desktop
# Web apps (webapps.rs): the programs that make them and open them
for program in curl gio update-desktop-database tar sha256sum; do
    command -v "${program}"
done
for script in sterenn-clean sterenn-tools-helper sterenn-report-bug sterenn-ai-assistant; do
    test -x "/usr/libexec/${script}"
done
grep -q '<annotate key="org.freedesktop.policykit.exec.path">/usr/libexec/sterenn-tools-helper</annotate>' \
    /usr/share/polkit-1/actions/io.github.sterenn_os.tools.policy
# One polkit action per change, picked by pkexec from the helper's first
# argument: the password prompt says what it is for
for mode in clean disks driver-key hostname tablet-driver asus; do
    grep -qx "    <annotate key=\"org.freedesktop.policykit.exec.argv1\">${mode}</annotate>" \
        /usr/share/polkit-1/actions/io.github.sterenn_os.tools.policy
done
if /usr/libexec/sterenn-tools-helper clean everything 2>/dev/null; then
    echo "sterenn-tools-helper accepted unknown arguments"; exit 1
fi
# The family backup (Protect your files): its service as root, started by
# its drive's udev rule and a timer, restic and fusermount3 for the copies
# opened in Files, one polkit action per argument of the service
test -x /usr/libexec/sterenn-backup
command -v restic fusermount3 >/dev/null
systemd-analyze verify sterenn-backup.service sterenn-backup-daily.service sterenn-backup.timer
systemctl is-enabled sterenn-backup.timer
grep -q 'TEST=="/var/lib/sterenn/backup/disks/$env{ID_FS_UUID}"' /usr/lib/udev/rules.d/90-sterenn-backup.rules
grep -q '<annotate key="org.freedesktop.policykit.exec.path">/usr/libexec/sterenn-backup</annotate>' \
    /usr/share/polkit-1/actions/io.github.sterenn_os.backup.policy
for mode in sizes set-up who password now stop renew dates open close; do
    grep -qx "    <annotate key=\"org.freedesktop.policykit.exec.argv1\">${mode}</annotate>" \
        /usr/share/polkit-1/actions/io.github.sterenn_os.backup.policy
done
# Wrong arguments are refused before anything runs. Without a backup set
# up, a copy does nothing
for args in "set-up ../sda1 password family" "set-up 1234-ABCD maybe family" \
    "set-up 1234-ABCD password family -x" "who family ../root" "open lea --help" "open lea 12;34567"; do
    # shellcheck disable=SC2086 # each case is split into its arguments
    if /usr/libexec/sterenn-backup ${args} 2>/dev/null; then
        echo "sterenn-backup accepted: ${args}"; exit 1
    fi
done
/usr/libexec/sterenn-backup run
# What it writes is for root alone to change, also when the account that
# asks has a wider umask (pkexec keeps it)
rm -rf /run/sterenn-backup
(umask 000; /usr/libexec/sterenn-backup stop 2>/dev/null) || true
[[ "$(find /run/sterenn-backup ! -type l -printf '%m ' )" == "755 644 " ]]
rm -rf /run/sterenn-backup
if /usr/libexec/sterenn-backup due; then
    echo "sterenn-backup is due without being set up"; exit 1
fi
# Other disks (Tools, Other disks): only "UUID=on|off" changes. The computer's
# name (What's inside): only a hostname, without dots. NTFS disks are opened
# with the kernel's ntfs3 driver, exFAT with its exfat driver
for args in "disks" "disks /dev/sda1=on" "disks 1234-ABCD=maybe" "disks 1234-ABCD=on;reboot" \
    "hostname" "hostname -x" "hostname a.b" "hostname a;reboot" "hostname a b" \
    "tablet-driver" "tablet-driver yes" "asus" "asus on now"; do
    # shellcheck disable=SC2086 # each case is split into its arguments
    if /usr/libexec/sterenn-tools-helper ${args} 2>/dev/null; then
        echo "sterenn-tools-helper accepted: ${args}"; exit 1
    fi
done
for module in ntfs3 exfat; do
    find "/usr/lib/modules/${KVER}/kernel/fs" -name "${module}.ko*" | grep -q . \
        || { echo "Kernel module ${module} missing (Other disks in Tools)"; exit 1; }
done
grep -q '/usr/libexec/sterenn-clean' /usr/share/ublue-os/just/60-custom.just
grep -q '/usr/libexec/sterenn-report-bug open' /usr/share/ublue-os/just/60-custom.just
/usr/libexec/sterenn-report-bug url | grep -q '^https://github.com/sterenn-os/sterenn/issues/new?template=bug_report.yml&system-info=Image'
test -x /usr/libexec/sterenn-updates-helper
test -x /usr/libexec/sterenn-bootc
grep -q '<annotate key="org.freedesktop.policykit.exec.path">/usr/libexec/sterenn-updates-helper</annotate>' \
    /usr/share/polkit-1/actions/io.github.sterenn_os.updates.policy
command -v pkexec >/dev/null
# "Download" starts uupd-manual.service
test -f /usr/lib/systemd/system/uupd-manual.service
for unit in uupd.service uupd-manual.service; do
    systemctl cat "${unit}" | grep -qx 'Environment=UUPD_BOOTC_BINARY=/usr/libexec/sterenn-bootc' \
        || { echo "${unit} does not run bootc through sterenn-bootc"; exit 1; }
done
# "Check now" only looks for a new version, through
# sterenn-update-check.service, which any account may start too
grep -qx 'ExecStart=/usr/libexec/sterenn-bootc upgrade --check' \
    /usr/lib/systemd/system/sterenn-update-check.service
systemd-analyze verify sterenn-update-check.service
# Any account may start both, and nothing more: uupd's own rule is left out
test ! -e /usr/share/polkit-1/rules.d/uupd.rules
# ... as every rule says in polkit's own JavaScript engine, which lacks parts
# of the language. Once a rule fails there, polkit refuses all it is asked
DUKTAPE="$(ldd /usr/lib/polkit-1/polkitd | awk '/duktape/ { print $3 }')"
test -f "${DUKTAPE}" || { echo "polkit no longer runs its rules in Duktape"; exit 1; }
python3 -I - "${DUKTAPE}" <<'PY'
import ctypes
import json
import re
import sys
from pathlib import Path

engine = ctypes.CDLL(sys.argv[1])
engine.duk_create_heap.restype = ctypes.c_void_p
engine.duk_create_heap.argtypes = [ctypes.c_void_p] * 5
engine.duk_eval_raw.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_size_t, ctypes.c_uint]
engine.duk_safe_to_lstring.restype = ctypes.c_char_p
engine.duk_safe_to_lstring.argtypes = [ctypes.c_void_p, ctypes.c_int, ctypes.c_void_p]
heap = ctypes.c_void_p(engine.duk_create_heap(*[None] * 5))


def run(what, code):
    # The flags of duk_peval_lstring: evaluate, catch what fails, no copy, no file name
    failed = engine.duk_eval_raw(heap, code.encode(), len(code.encode()), 1 << 3 | 1 << 7 | 1 << 9 | 1 << 11)
    said = engine.duk_safe_to_lstring(heap, -1, None).decode()
    if failed:
        raise SystemExit(f"polkit cannot run {what}: {said}")
    return said


run("the test", """var rules = [];
var polkit = { Result: { NO: "no", YES: "yes", AUTH_SELF: "auth_self", AUTH_SELF_KEEP: "auth_self_keep",
        AUTH_ADMIN: "auth_admin", AUTH_ADMIN_KEEP: "auth_admin_keep", NOT_HANDLED: null },
    addRule: function (rule) { rules.push(rule); }, addAdminRule: function () {}, log: function () {},
    spawn: function () { return ""; } };
function answer(id, details, group, here) {
    var action = { id: id, lookup: function (key) { return details[key]; } };
    var subject = { user: "lea", groups: [group], local: here, active: here, seat: "", session: "", pid: 1,
        isInGroup: function (name) { return name === group; }, isInNetGroup: function () { return false; } };
    for (var i = 0; i < rules.length; i++) {
        var said = rules[i](action, subject);
        if (said) return said;
    }
    return "";
}""")
files = [path for folder in ("/etc", "/usr/share") for path in Path(folder, "polkit-1/rules.d").glob("*.rules")]
for path in sorted(files, key=lambda path: path.name):
    run(path, path.read_text())
UNITS = "org.freedesktop.systemd1.manage-units"
actions = {UNITS, *re.findall(r'"([a-z0-9-]+(?:\.[A-Za-z0-9_-]+){2,})"', " ".join(path.read_text() for path in files))}
for group in ("", "wheel", "sterenn-children"):
    for here in ("true", "false"):
        for action in sorted(actions):
            # (what pkexec gives)
            details = '{"program": "/usr/bin/true", "command_line": "/usr/bin/true"}' if action.endswith(".exec") else "{}"
            run(f"the rules for {action}", f'answer("{action}", {details}, "{group}", {here})')
        for unit, verb in (("sterenn-update-check", "start"), ("uupd-manual", "start"), ("uupd-manual", "stop"),
                           ("uupd", "start"), ("uupd", "stop"), ("sshd", "start")):
            details = json.dumps({"unit": f"{unit}.service", "verb": verb})
            said = run(f"the rules for {unit}", f'answer("{UNITS}", {details}, "{group}", {here})')
            allowed = here == "true" and verb == "start" and unit in ("sterenn-update-check", "uupd-manual")
            if (said == "yes") != allowed:
                raise SystemExit(f"polkit: {verb} {unit} by {group or 'anyone'}, at the computer {here}: {said}")
PY
# Wrong arguments are refused before anything runs
if /usr/libexec/sterenn-updates-helper channel next 2>/dev/null; then
    echo "sterenn-updates-helper accepted an unknown channel"; exit 1
fi
if /usr/libexec/sterenn-updates-helper edition amd 2>/dev/null; then
    echo "sterenn-updates-helper accepted an unknown edition"; exit 1
fi

# Parental controls: the app (launcher, translations, warnings agent), its
# root helpers run with pkexec (polkit actions limited to those programs, more
# time asked every time), the service and its web filter, and the login check
# (PAM), which lets in accounts without rules
grep -qx 'Exec=/usr/libexec/sterenn-parental-controls' \
    /usr/share/applications/io.github.sterenn_os.ParentalControls.desktop
test -s /usr/share/icons/hicolor/scalable/apps/sterenn-parental-controls.svg
grep -qx 'Exec=/usr/libexec/sterenn-parental-controls --agent' \
    /etc/xdg/autostart/io.github.sterenn_os.ParentalControlsAgent.desktop
# The time left in a child's panel: an applet COSMIC's panel finds
PANEL_APPLET=/usr/share/applications/io.github.sterenn_os.ParentalControls.Panel.desktop
grep -qx 'Exec=/usr/libexec/sterenn-parental-controls --panel' "${PANEL_APPLET}"
grep -qx 'X-CosmicApplet=true' "${PANEL_APPLET}"
grep -qx 'X-HostWaylandDisplay=true' "${PANEL_APPLET}"
for program in sterenn-parental-controls sterenn-parental-daemon; do
    if ldd "/usr/libexec/${program}" | grep 'not found'; then
        echo "${program}: missing libraries"; exit 1
    fi
done
/usr/libexec/sterenn-parental-controls --check
for helper in sterenn-parental-helper sterenn-parental-extend sterenn-parental-extend-code \
        sterenn-parental-ask; do
    test -x "/usr/libexec/${helper}"
    grep -q "<annotate key=\"org.freedesktop.policykit.exec.path\">/usr/libexec/${helper}</annotate>" \
        /usr/share/polkit-1/actions/io.github.sterenn_os.parental.policy
done
grep -q '<allow_active>auth_admin</allow_active>' /usr/share/polkit-1/actions/io.github.sterenn_os.parental.policy
# With the parental code, and a child's request: no password, and only in
# the session at the screen
python3 - <<'PY'
import xml.etree.ElementTree as ET
root = ET.parse("/usr/share/polkit-1/actions/io.github.sterenn_os.parental.policy").getroot()
for name in ("extend-code", "ask"):
    action = root.find(f"action[@id='io.github.sterenn_os.parental.{name}']")
    defaults = {key: action.findtext(f"defaults/{key}") for key in ("allow_any", "allow_inactive", "allow_active")}
    assert defaults == {"allow_any": "no", "allow_inactive": "no", "allow_active": "yes"}, (name, defaults)
PY
systemctl is-enabled sterenn-parental-controls.service sterenn-parental-rules-move.service
# Linked computers: the keys (root) and the link service (its own account),
# off with their port closed until a parent links a computer
for program in sterenn-family-keys sterenn-family-link; do
    test -x "/usr/libexec/${program}"
    if ldd "/usr/libexec/${program}" | grep 'not found'; then
        echo "${program}: missing libraries"; exit 1
    fi
done
for unit in sterenn-family-link.service sterenn-family-link-apply.path; do
    if systemctl is-enabled --quiet "${unit}" 2>/dev/null; then
        echo "${unit} is on before a computer is linked"; exit 1
    fi
done
grep -qx 'u sterenn-link - "Sterenn OS link between computers" /var/lib/sterenn/family-link/service /usr/sbin/nologin' \
    /usr/lib/sysusers.d/sterenn-family-link.conf
firewall-offline-cmd --info-service=sterenn-family-link | grep -qE '^ +ports: 48621/tcp$'
# On an image without our services, the zones that name them still load: a
# start copies the services to /etc
LINK_ROOT=/tmp/link-root
mkdir -p "${LINK_ROOT}/usr/lib" "${LINK_ROOT}"/etc/firewalld/{services,zones}
cp -a /usr/lib/firewalld "${LINK_ROOT}/usr/lib/"
cp /etc/firewalld/firewalld.conf "${LINK_ROOT}/etc/firewalld/"
cp /etc/firewalld/zones/*.xml "${LINK_ROOT}/etc/firewalld/zones/"
echo "out of date" > "${LINK_ROOT}/etc/firewalld/services/sterenn-family-link.xml"
link_root_start() {
    SYSTEMD_LOG_LEVEL=warning systemd-tmpfiles --create --remove --boot --root="${LINK_ROOT}" - \
        < /usr/lib/tmpfiles.d/sterenn-firewall.conf
}
link_root_start
# (LocalSend's ports, changed by an administrator, stay)
sed -i 's/port="53317"/port="53318"/' "${LINK_ROOT}/etc/firewalld/services/localsend.xml"
link_root_start
grep -q 'port="53318"' "${LINK_ROOT}/etc/firewalld/services/localsend.xml"
rm "${LINK_ROOT}"/usr/lib/firewalld/services/{localsend,sterenn-family-link}.xml
link_root_firewall() {
    firewall-offline-cmd --default-config "${LINK_ROOT}/usr/lib/firewalld" \
        --system-config "${LINK_ROOT}/etc/firewalld" "$@"
}
link_root_firewall --zone=public --add-service=sterenn-family-link
link_root_firewall --zone=public --query-service=localsend
link_root_firewall --check-config
rm -rf "${LINK_ROOT}"
if /usr/libexec/sterenn-family-keys answer 2>/dev/null; then
    echo "sterenn-family-keys signed an answer without its arguments"; exit 1
fi
command -v dnsmasq nft setfacl notify-send >/dev/null
# Each child's web filter: "Only allowed sites" needs dnsmasq's nftset option
dnsmasq --version | grep -qw nftset || { echo "dnsmasq has no nftset support"; exit 1; }
# ... and SELinux lets it fill the sets (build_files/26-parental-controls.sh)
semodule -l | grep -qx sterenn_parental_dns \
    || { echo "The SELinux module for the web filter's nftables sets is missing"; exit 1; }
# ... and, of the programs that log in, the login screen, the text consoles
# and SSH read the children's rules, no other
readers="$(python3 -c '
import glob, setools
policy = setools.SELinuxPolicy(glob.glob("/etc/selinux/targeted/policy/policy.*")[0])
rules = setools.TERuleQuery(policy, ruletype=["allow"], target="var_lib_t", tclass=["file"], perms=["read"])
readers = {str(kind) for rule in rules.results() for kind in rule.source.expand()}
print(*sorted(readers & {str(kind) for kind in policy.lookup_typeattr("login_pgm").expand()}))')"
[[ "${readers}" == "local_login_t sshd_session_t xdm_t" ]] \
    || { echo "SELinux lets these login programs read the rules: ${readers}"; exit 1; }
test -f /usr/lib/systemd/system/sterenn-family-dns@.service
test ! -e /usr/lib/systemd/system/sterenn-family-dns.service
for service in cosmic-greeter greetd; do
    grep -qE '^account +required +pam_sterenn_parental\.so$' \
        "/etc/pam.d/${service}"
done
# (before the other account lines, which could let the login in)
for service in login sshd; do
    grep -m1 '^account' "/etc/pam.d/${service}" \
        | grep -qF '[success=ok perm_denied=die default=ignore] pam_sterenn_parental.so' \
        || { echo "${service} does not check the parental controls"; exit 1; }
done
# The boot menu's lock (parental_boot.rs): bootupd's configuration reads
# the password, and the command the guide gives to choose one is there
grep -rq 'user.cfg' /usr/lib/bootupd/grub2-static
command -v grub2-setpassword >/dev/null
systemd-analyze verify sterenn-boot-menu@lock.service sterenn-boot-menu@unlock.service
# The login screen's PAM module loads, also in a program that keeps libpam to
# itself, as systemd does: a module that does not load refuses every login
python3 -c "import ctypes, os; ctypes.CDLL('/usr/lib64/security/pam_sterenn_parental.so', mode=os.RTLD_NOW).pam_sm_acct_mgmt" \
    || { echo "pam_sterenn_parental.so does not load"; exit 1; }
/usr/libexec/sterenn-parental-daemon refusal | grep -q .
PAM_USER=root /usr/libexec/sterenn-parental-daemon login-check \
    || { echo "The parental controls login check refuses root"; exit 1; }
# Wrong arguments are refused before anything runs
if /usr/libexec/sterenn-parental-helper set root </dev/null 2>/dev/null; then
    echo "sterenn-parental-helper gave rules to root"; exit 1
fi
if /usr/libexec/sterenn-parental-extend root 600 2>/dev/null; then
    echo "sterenn-parental-extend accepted 600 minutes"; exit 1
fi
if /usr/libexec/sterenn-parental-extend-code root 30 </dev/null 2>/dev/null; then
    echo "sterenn-parental-extend-code gave time without pkexec"; exit 1
fi
if /usr/libexec/sterenn-parental-ask root site example.org 2>/dev/null; then
    echo "sterenn-parental-ask sent a request without pkexec"; exit 1
fi
if /usr/libexec/sterenn-parental-daemon ask root site example.org 2>/dev/null; then
    echo "sterenn-parental-daemon took a request for an account without rules"; exit 1
fi
if echo 1234 | /usr/libexec/sterenn-parental-daemon code-check root 2>/dev/null; then
    echo "sterenn-parental-daemon accepted a code without one chosen"; exit 1
fi
# No wrong code or password typed yet: both can be typed now
[[ "$(/usr/libexec/sterenn-parental-daemon code-waits)" == "0 0" ]]
test ! -e /etc/sterenn/parental-controls
test ! -e /var/lib/sterenn/parental-rules
# The child accounts' group and what it restricts: polkit (no VPN of their
# own, no time zone change) and D-Bus (no lookups around the filter)
grep -qx 'g sterenn-children -' /usr/lib/sysusers.d/sterenn-parental.conf
grep -q 'isInGroup("sterenn-children")' /usr/share/polkit-1/rules.d/10-sterenn-parental.rules
# ... and a parent's password typed in a child's session asked again for each
# change (55-parental-polkit.sh): the actions remembered a few minutes, not
# the one "Switch user" and "Check now" need
rules=/usr/share/polkit-1/rules.d/11-sterenn-parental-ask-again.rules
grep -q 'isInGroup("sterenn-children")' "${rules}"
for action in io.github.sterenn_os.parental.manage io.github.sterenn_os.tools.manage \
        org.freedesktop.Flatpak.app-install org.freedesktop.accounts.user-administration; do
    grep -qF "\"${action}\"" "${rules}" || { echo "${action} missing from ${rules}"; exit 1; }
done
# ... nor to power off, restart or suspend, at the computer
sed -n '/var elsewhere = /,/\];/p' "${rules}" > /tmp/polkit-elsewhere
for action in power-off reboot suspend; do
    grep -qF "\"org.freedesktop.login1.${action}\"" /tmp/polkit-elsewhere \
        || { echo "${rules} would ask a child for a password to ${action}"; exit 1; }
done
if grep -F 'org.freedesktop.login1.set-reboot-' /tmp/polkit-elsewhere; then
    echo "${rules} would let a child start in the firmware settings"; exit 1
fi
rm /tmp/polkit-elsewhere
if grep -qF '"org.freedesktop.systemd1.manage-units"' "${rules}"; then
    echo "${rules} would ask a child for a password to switch user"; exit 1
fi
python3 -c "import xml.dom.minidom, sys; xml.dom.minidom.parse(sys.argv[1])" \
    /usr/share/dbus-1/system.d/sterenn-parental.conf

# Login and lock screens: our rebuild, with the Sterenn OS wallpaper as the
# background shown before a user has a saved one, and their service
cmp /ctx/greeter/cosmic-greeter /usr/bin/cosmic-greeter
cmp /ctx/greeter/cosmic-greeter-daemon /usr/bin/cosmic-greeter-daemon

# "Switch user": the program of the power menu and the lock screen, the root
# side that shows a login screen on another console (started by anyone at
# the computer, per polkit), those login screens' greetd and configuration
# (23-greeter.sh), the login screen allowed to unlock the session it checked
# the password of, and not to power off while a session is open (a child
# needs a parent's password)
for program in sterenn-switch-user sterenn-login-screen sterenn-other-login-screen; do
    test -x "/usr/libexec/${program}"
    bash -n "/usr/libexec/${program}"
done
grep -q '/usr/libexec/sterenn-switch-user' /usr/bin/cosmic-greeter
# Its keyboard shortcut, Super + Ctrl + Escape, beside Super + Escape (lock)
# and Super + Shift + Escape (log out). COSMIC's own binding there is a
# debug view that Fedora's build leaves out
grep -qF '(modifiers: [Super, Ctrl], key: "Escape", description: Some("Switch user")): Spawn("/usr/libexec/sterenn-switch-user"),' \
    /usr/share/cosmic/com.system76.CosmicSettings.Shortcuts/v1/custom
grep -qx 'ExecStart=/usr/libexec/sterenn-login-screen' /usr/lib/systemd/system/sterenn-switch-user.service
grep -qx 'ExecStart=/usr/bin/greetd --config /usr/share/sterenn/greetd/switch-user.toml --vt %i' \
    /usr/lib/systemd/system/sterenn-login-screen@.service
systemd-analyze verify sterenn-switch-user.service sterenn-login-screen@7.service
grep -qx 'service = "cosmic-greeter"' /usr/share/sterenn/greetd/switch-user.toml
grep -qx 'switch = false' /usr/share/sterenn/greetd/switch-user.toml
getent passwd cosmic-greeter >/dev/null
rules=/usr/share/polkit-1/rules.d/20-sterenn-switch-user.rules
grep -q '"sterenn-switch-user.service"' "${rules}"
grep -q 'subject.user !== "cosmic-greeter"' "${rules}"
grep -q '"org.freedesktop.login1.lock-sessions"' "${rules}"
grep -q '"org.freedesktop.login1.power-off-multiple-sessions"' "${rules}"
grep -q '"org.freedesktop.login1.power-off-multiple-sessions"' \
    /usr/share/polkit-1/rules.d/10-sterenn-parental.rules

# The login screen takes over from the boot screen without waiting for it to
# quit and clear the screen (20-cosmic.sh, cosmic-greeter.service.d)
if grep -q 'plymouth-quit-wait' /usr/lib/systemd/system/cosmic-greeter.service; then exit 1; fi
grep -q '^After=' /usr/lib/systemd/system/cosmic-greeter.service
grep -qx 'ExecStartPost=-/usr/bin/plymouth quit --retain-splash' \
    /usr/lib/systemd/system/cosmic-greeter.service.d/10-sterenn-boot-screen.conf

# Panel applets: our rebuild, with "Switch user" in the power menu
# (build_files/applets/build.sh). Every applet is a link to that one program
cmp /ctx/applets/cosmic-applets /usr/bin/cosmic-applets
cmp "$(readlink -f /usr/bin/cosmic-applet-power)" /ctx/applets/cosmic-applets
grep -q '/usr/libexec/sterenn-switch-user' /usr/bin/cosmic-applets

# Password dialog: our rebuild, in the language of the session
# (build_files/osd/build.sh)
cmp /ctx/osd/cosmic-osd /usr/bin/cosmic-osd

# COSMIC compositor: our rebuild, black until the wallpaper is drawn and
# steady without a graphics card (build_files/compositor/patch.py)
cmp /ctx/compositor/cosmic-comp /usr/bin/cosmic-comp

# COSMIC Store: our rebuild, with FlatPark as a recommended source (off) read
# from the descriptor that `ujust toggle-flatpark` uses too
cmp /ctx/store/cosmic-store /usr/bin/cosmic-store
grep -q /usr/share/sterenn/flatpak/flatpark.flatpakrepo /usr/bin/cosmic-store

# COSMIC Files: our rebuild, which gives the user folders their own icons
# under /var/home (build_files/filemanager/patch.py)
for bin in /ctx/filemanager/bin/*; do
    cmp "${bin}" "/usr/bin/$(basename "${bin}")"
done

# The rebuilt programs carry no debug data (stripped in their helper stage),
# which would add about 0.1 GB each to the image and the ISO
for bin in /usr/bin/cosmic-greeter /usr/bin/cosmic-greeter-daemon /usr/bin/cosmic-comp /usr/bin/cosmic-store \
    /usr/bin/cosmic-applets /usr/bin/cosmic-osd /ctx/filemanager/bin/*; do
    sections="$(readelf -S --wide "${bin}")"
    # (.debug_gdb_scripts, Rust's debugger helpers, is loaded data and stays)
    if grep -q ' \.debug_info ' <<<"${sections}"; then
        echo "${bin} is not stripped"; exit 1
    fi
done
# Ours too, by their release profile (build_files/first_steps/Cargo.toml):
# without it they are about 39 MB bigger
for bin in /usr/libexec/sterenn-apps /usr/libexec/sterenn-parental-daemon \
    /usr/libexec/sterenn-boot-names /usr/libexec/sterenn-family-folder /usr/lib64/security/pam_sterenn_parental.so; do
    if readelf -S --wide "${bin}" | grep -qE ' \.(symtab|debug_info) '; then
        echo "${bin} is not stripped"; exit 1
    fi
done

# Every file belongs to an account of the image. One that kept its owner of
# the machine that built it (the output of a helper stage) would belong to
# whoever gets that number on an installed computer, and Parental controls
# take a program that is not root's for a downloaded one.
if find /usr /etc -xdev \( -nouser -o -nogroup \) -printf '%U:%G %p\n' -quit | grep .; then
    echo "a file of no account of the image"; exit 1
fi

# Frosted glass on by default, in the theme apps read and in the builder
for theme in Dark Light; do
    grep -qx true "/usr/share/cosmic/com.system76.CosmicTheme.${theme}/v2/frosted_windows"
    grep -qx true "/usr/share/cosmic/com.system76.CosmicTheme.${theme}.Builder/v2/frosted_panel"
    # Thin frosted glass (Thickness Low) so the wallpaper shows through
    grep -qx Low "/usr/share/cosmic/com.system76.CosmicTheme.${theme}.Builder/v2/frosted"
    # COSMIC's own "Round" style (160 px radius_xl: pill-shaped panel and dock)
    for dir in "${theme}" "${theme}.Builder"; do
        grep -q '160' "/usr/share/cosmic/com.system76.CosmicTheme.${dir}/v2/corner_radii"
        # Our icon theme, which apps read from the theme since COSMIC 1.12
        grep -qx '"sterenn"' "/usr/share/cosmic/com.system76.CosmicTheme.${dir}/v2/icon_theme"
    done
done
# Lighter links in the dark theme, also in its constellation (only the
# computed theme holds them)
grep -qx 'Some("#8AB4FFFF")' /usr/share/cosmic/com.system76.CosmicTheme.Dark/v2/accent_text
grep -q '^    accent_text: Some("#8AB4FFFF"),$' \
    /usr/share/cosmic/com.system76.CosmicThemeBundle.sterenn-dark.Theme/v2/base

# Icon theme: Tela circle dark (+ COSMIC symbolic icons it lacks), default for COSMIC and GTK
test -s /usr/share/icons/Tela-circle-4f8dff-dark/index.theme
test -s /usr/share/icons/Tela-circle-4f8dff/scalable/places/default-folder.svg
grep -q '4f8dff' /usr/share/icons/Tela-circle-4f8dff/scalable/places/default-folder.svg
test -s /usr/share/icons/sterenn/index.theme
grep -qx 'Inherits=Tela-circle-4f8dff-dark,Cosmic,Pop,Adwaita,hicolor' /usr/share/icons/sterenn/index.theme
grep -qx '"sterenn"' /usr/share/cosmic/com.system76.CosmicTk/v1/icon_theme
test "$(GSETTINGS_BACKEND=memory gsettings get org.gnome.desktop.interface icon-theme)" = "'sterenn'"
test -n "$(find /usr/share/icons/sterenn/tela/symbolic -name 'audio-volume-high-symbolic.svg' -print -quit)"
test -n "$(find /usr/share/icons/sterenn/cosmic -name '*-symbolic.svg' -print -quit)"
# The COSMIC apps take a Tela icon (COSMIC_APPS in compose.py)
for app in CosmicEdit CosmicMonitor CosmicPlayer CosmicScreenshot CosmicTerm; do
    test -n "$(find /usr/share/icons/sterenn/tela -name "com.system76.${app}.svg" -print -quit)"
done
# ... and GeForce NOW Tela's NVIDIA icon (OFFERED_APPS)
test -n "$(find /usr/share/icons/sterenn/tela -name com.nvidia.geforcenow.svg -print -quit)"
# Sterenn OS layer (branding/icons/build.py) in front of Tela, with Tela's aliases
grep -q '^\[layer/places\]' /usr/share/icons/sterenn/index.theme
grep -q '^\[layer/mimetypes\]' /usr/share/icons/sterenn/index.theme
grep -q '^\[layer/apps\]' /usr/share/icons/sterenn/index.theme
for icon in apps/com.system76.CosmicPanelAppButton apps/com.system76.CosmicPanelWorkspacesButton \
    apps/com.system76.CosmicPanelLauncherButton apps/com.system76.CosmicAppLibrary \
    apps/com.system76.CosmicStore apps/com.system76.CosmicSettings apps/com.system76.CosmicFiles \
    apps/org.mozilla.firefox apps/org.mozilla.thunderbird \
    places/default-folder places/folder places/folder-download places/inode-directory \
    places/user-home places/user-trash mimetypes/text-plain mimetypes/image-jpeg mimetypes/application-zip; do
    test -s "/usr/share/icons/sterenn/layer/${icon}.svg"
done
# Every app the tour and Tools offer has an icon in the theme's style
python3 /ctx/build_files/icon_theme/check_app_icons.py \
    /ctx/build_files/first_steps/src /usr/share/flatpak/preinstall.d/sterenn.preinstall \
    /usr/share/icons/sterenn /usr/share/icons/Tela-circle-4f8dff-dark /usr/share/icons/Tela-circle-4f8dff
test -s /usr/share/icons/sterenn/layer/apps/org.kde.kalzium.svg
# Every link of the theme points to an existing icon
broken="$(find /usr/share/icons/sterenn -xtype l)"
[[ -z "${broken}" ]] || { echo "Broken icon links:"; echo "${broken}"; exit 1; }
# Cursor theme: Bibata Modern in the Sterenn OS colors, the system default
# (COSMIC, login screen, X11 apps) and the GTK setting
CURSORS=/usr/share/icons/Bibata-Modern-sterenn
grep -qx 'Name=Bibata Modern Sterenn' "${CURSORS}/index.theme"
for cursor in default pointer text wait progress grabbing not-allowed nwse-resize; do
    test -s "${CURSORS}/cursors/${cursor}"
done
test -z "$(find "${CURSORS}" -xtype l)"
grep -qx 'Inherits=Bibata-Modern-sterenn' /usr/share/icons/default/index.theme
test "$(GSETTINGS_BACKEND=memory gsettings get org.gnome.desktop.interface cursor-theme)" = "'Bibata-Modern-sterenn'"

# Theme colors built around the logo blue (see build_files/theme/src/main.rs).
# Prints the first color of a COSMIC config file as #rrggbb
# (colors are stored as hex strings, e.g. Some("#4F8DFFFF")).
first_color() {
    grep -oiE '#[0-9a-f]{6}' "$1" | head -n 1 | tr 'A-F' 'a-f'
}
check_color() {
    local file="$1" expected="$2" actual
    cat "${file}"
    actual="$(first_color "${file}")"
    [[ "${actual}" == "${expected}" ]] || { echo "${file}: ${actual}, expected ${expected}"; exit 1; }
}
builder=/usr/share/cosmic/com.system76.CosmicTheme
check_color "${builder}.Dark.Builder/v2/accent" '#4f8dff'
check_color "${builder}.Light.Builder/v2/accent" '#1d47c4'
check_color "${builder}.Dark.Builder/v2/bg_color" '#141c2a'
check_color "${builder}.Light.Builder/v2/bg_color" '#d3d8e0'
# The active window outline follows the accent
grep -qx None "${builder}.Dark.Builder/v2/window_hint"
grep -qx None "${builder}.Light.Builder/v2/window_hint"

# New image defaults reach existing accounts (sterenn-migrate-defaults):
# the list of defaults covers COSMIC and GSettings, earlier defaults are known
# (Fedora's packaged ones, COSMIC's teal theme, COSMIC's icon theme), and the
# migration keeps the users' own choices
DEFAULTS_LIST=/usr/share/sterenn/defaults.list
PREVIOUS_LIST=/usr/share/sterenn/previous-defaults.list
MIGRATE=/usr/libexec/sterenn-migrate-defaults
grep -q ' com.system76.CosmicTk/v1/icon_theme$' "${DEFAULTS_LIST}"
grep -q ' com.system76.CosmicTheme.Dark.Builder/v2/accent$' "${DEFAULTS_LIST}"
grep -q ' gsettings/org.gnome.desktop.interface/icon-theme$' "${DEFAULTS_LIST}"
if grep -q 'xkb_config$' "${DEFAULTS_LIST}"; then exit 1; fi
cmp <("${MIGRATE}" --manifest) "${DEFAULTS_LIST}"
for variant in /ctx/previous_defaults/theme/stock/cosmic /ctx/previous_defaults/theme/frosted/cosmic \
    /ctx/previous_defaults/theme/warning-ffa37d/cosmic \
    /ctx/build_files/previous_defaults/upstream; do
    "${MIGRATE}" --hash-tree "${variant}" | grep ' com.system76.CosmicT' >/dev/null
    missing="$(comm -23 <("${MIGRATE}" --hash-tree "${variant}" | sort) <(sort "${PREVIOUS_LIST}"))"
    [[ -z "${missing}" ]] || { echo "Not in ${PREVIOUS_LIST}:"; echo "${missing}"; exit 1; }
done
test -L /etc/systemd/system/multi-user.target.wants/sterenn-migrate-defaults.service
/ctx/build_files/migrate-defaults-test.sh "${MIGRATE}"
# A new account keeps what it chooses before the next start, even when that was
# a default once (the dock that never hides) or moves an app of the dock
new_account="$(mktemp -d)"
cp -a /etc/skel/. "${new_account}/"
dock="${new_account}/.config/cosmic/com.system76.CosmicPanel.Dock/v1/autohide"
dock_apps="${new_account}/.config/cosmic/com.system76.CosmicAppList/v1/favorites"
chosen_apps=$'[\n    "org.mozilla.firefox",\n    "io.github.sterenn_os.Tools",\n]'
mkdir -p "$(dirname "${dock}")" "$(dirname "${dock_apps}")"
echo Never > "${dock}"
echo "${chosen_apps}" > "${dock_apps}"
HOME="${new_account}" "${MIGRATE}" --user
[[ "$(cat "${dock}")" == Never && "$(cat "${dock_apps}")" == "${chosen_apps}" ]] \
    || { echo "The dock a new account chose was undone"; exit 1; }
rm -rf "${new_account}"

# Secure Boot: the Universal Blue akmods key (enrolled with
# `ujust enroll-secure-boot-key`) is in every image, so it can be enrolled
# before switching to sterenn-nvidia
AKMODS_CERT=/etc/pki/akmods/certs/akmods-ublue.der
test -s "${AKMODS_CERT}"
grep -q '^enroll-secure-boot-key:' /usr/share/ublue-os/just/60-custom.just
if grep -rqw universalblue /usr/share/ublue-os/just; then
    echo "ujust still uses the Universal Blue enrollment password"; exit 1
fi
command -v mokutil
# (PKCS#7 module signatures name the key by its certificate serial number)
akmods_key="$(openssl x509 -inform der -in "${AKMODS_CERT}" -noout -serial \
    | cut -d = -f 2 | tr -d ': \n' | tr 'a-f' 'A-F')"

# Secure Boot works with nothing to do on the standard image: Fedora's signed
# shim, GRUB and kernel, and every kernel module added to Fedora's (outside
# kernel/) signed by Fedora's key too. Only the NVIDIA image's driver is
# signed with the akmods key, enrolled by the person at the first boot.
fedora_module="$(find "/usr/lib/modules/${KVER}/kernel" -name '*.ko*' -print -quit)"
fedora_signer="$(modinfo -F signer "${fedora_module}")"
[[ -n "${fedora_signer}" ]] || { echo "${fedora_module} is not signed"; exit 1; }
while IFS= read -r -d '' module; do
    signer="$(modinfo -F signer "${module}")"
    echo "Added kernel module: ${module#"/usr/lib/modules/${KVER}/"} (signer: ${signer:-none})"
    [[ "${signer}" == "${fedora_signer}" ]] && continue
    if [[ "${IMAGE_NAME}" == *-nvidia && "${module##*/}" == nvidia* ]] \
        && [[ "$(modinfo -F sig_key "${module}" | tr -d ': \n' | tr 'a-f' 'A-F')" == "${akmods_key}" ]]; then
        continue
    fi
    echo "${module} is not signed by Fedora's key: it would not load with Secure Boot on"
    exit 1
done < <(find "/usr/lib/modules/${KVER}" -path "/usr/lib/modules/${KVER}/kernel" -prune -o -name '*.ko*' -print0)

if [[ "${IMAGE_NAME}" == *-nvidia ]]; then
    jq -e '."image-flavor" == "nvidia-open"' /usr/share/ublue-os/image-info.json >/dev/null
    # Driver and modules of the same version, for the image's kernel
    rpm -q kmod-nvidia nvidia-driver egl-wayland libva-nvidia-driver nvidia-container-toolkit
    test "$(rpm -q --qf '%{VERSION}' kmod-nvidia)" = "$(rpm -q --qf '%{VERSION}' nvidia-driver)"
    modinfo -k "${KVER}" nvidia nvidia-drm nvidia-modeset nvidia-uvm >/dev/null
    # Open modules, signed with the akmods key: Secure Boot accepts them once
    # that key is enrolled
    modinfo -k "${KVER}" -F license nvidia | grep -q 'Dual MIT/GPL'
    module_key="$(modinfo -k "${KVER}" -F sig_key nvidia | tr -d ': \n' | tr 'a-f' 'A-F')"
    [[ -n "${module_key}" && "${module_key}" == "${akmods_key}" ]] \
        || { echo "nvidia.ko is signed by ${module_key:-nothing}, not the akmods key ${akmods_key}"; exit 1; }
    # Its service keeps its time to start, and has less to stop (10-sterenn-stop.conf)
    grep -qx 'TimeoutSec=300' /usr/lib/systemd/system/nvidia-persistenced.service
    # nvidia modules in the initramfs (black screen on boot otherwise), and
    # nouveau kept away
    grep -q 'nvidia-drm' /tmp/initramfs.txt
    grep -q 'nvidia-drm.modeset=1' /usr/lib/bootc/kargs.d/00-nvidia.toml
    grep -q 'modprobe.blacklist=nouveau' /usr/lib/bootc/kargs.d/00-nvidia.toml
    # ... until a card is left without a driver (35-nvidia.sh)
    udevadm verify --no-style /usr/lib/udev/rules.d/85-sterenn-nouveau.rules
    grep -q 'usr/lib/udev/rules.d/85-sterenn-nouveau.rules' /tmp/initramfs.txt
    grep -q '/nouveau.ko' /tmp/initramfs.txt
    # (its Vulkan driver, which also does the OpenGL of the newer cards)
    test -s /usr/share/vulkan/icd.d/nouveau_icd.x86_64.json
    # The oldest card that is offered this edition (edition.rs) is the oldest
    # of NVIDIA's list, and those that left the list are all older
    oldest="$(cat /usr/share/sterenn/nvidia-oldest-card)"
    jq -e --arg oldest "${oldest}" '[.chips[] | {id: (.devid | ascii_downcase), left: has("legacybranch")}]
        | ([.[] | select(.left | not).id] | min) == $oldest and all(.[] | select(.left); .id < $oldest)' \
        /usr/share/doc/nvidia-driver/supported-gpus.json \
        || { echo "NVIDIA's driver does not start at the card ${oldest} (nvidia-oldest-card)"; exit 1; }
    systemctl is-enabled sterenn-nvidia-flatpak-gl.service
    # The NVIDIA repositories used for the install are disabled again
    if dnf5 repolist --enabled | grep -i nvidia; then
        echo "NVIDIA repositories left enabled"; exit 1
    fi
elif rpm -q kmod-nvidia; then
    echo "kmod-nvidia in a non-NVIDIA image"; exit 1
fi

# Only Fedora's repositories stay enabled: a third-party repository left on
# would feed `dnf` and `rpm-ostree install` on installed systems.
# fedora-multimedia (negativo17), where the video formats and the graphics
# drivers come from (02-desktop-base.sh), stays on for dnf alone.
allowed_repos='^(fedora|updates|updates-archive|fedora-multimedia)$'
enabled_repos="$(dnf5 repolist --enabled | awk 'NR > 1 { print $1 }')"
if unexpected="$(grep -vE "${allowed_repos}" <<<"${enabled_repos}")"; then
    echo "Unexpected enabled repositories:"; echo "${unexpected}"; exit 1
fi
# In the files too: rpm-ostree does not read what `dnf5 config-manager` sets
for file in /etc/yum.repos.d/*.repo /usr/share/dnf5/repos.d/*.repo; do
    case "${file##*/}" in
        fedora.repo | fedora-updates.repo | fedora-updates-archive.repo) continue ;;
    esac
    if [[ "$(grep -c '^\[' "${file}")" != "$(grep -cE '^enabled *= *(0|false)$' "${file}")" ]]; then
        echo "A repository is on in ${file}"; exit 1
    fi
done

# The presets alone turn on what the image does, and nothing else
# (50-services.sh). Tried on a copy, where no unit is on. (default.target is
# the one of /usr/lib/systemd)
presets="$(mktemp -d)"
cp -a --parents /etc/systemd /usr/lib/systemd/{system,user}{,-preset} "${presets}"
find "${presets}/etc/systemd" -type l ! -lname /dev/null -delete
for manager in system global; do
    systemctl --quiet --root="${presets}" "--${manager}" preset-all
done
diff -r --no-dereference -x default.target /etc/systemd "${presets}/etc/systemd" \
    || { echo "The presets turn on something else (above)"; exit 1; }
rm -r "${presets}"
grep -qx 'disable brew-update.timer' /usr/lib/systemd/system-preset/00-sterenn.preset

# No swap of another system, no automount over /boot (50-services.sh)
[[ "$(readlink /etc/systemd/system-generators/systemd-gpt-auto-generator)" == /dev/null ]]

# The base (02-desktop-base.sh), made from Fedora's image for servers
# - none of its server tools: disks unlocked from the network, crash dumps,
#   a root partition that grows at each start, updates that go around ours
readarray -t server < <(sed -n '/^server=($/,/^)$/{//!p}' /ctx/build_files/02-desktop-base.sh | tr -d ' ')
[[ " ${server[*]} " == *" clevis "* ]] || { echo "The server tools of 02-desktop-base.sh were not read"; exit 1; }
back="$(rpm -qa --qf '%{NAME} ' "${server[@]}")"
[[ -z "${back}" ]] || { echo "Server tools are back in the image: ${back}"; exit 1; }
test ! -e /usr/lib/systemd/system/bootc-generic-growpart.service
if grep -qE '(^|/)clevis' /tmp/initramfs.txt; then echo "Clevis in the initramfs"; exit 1; fi
# - the system accounts have the numbers of build_files/system-ids, which an
#   installed computer already gave files to. A package that brings a new
#   account gets a line there, with the number of this message.
ids=(/ctx/build_files/system-ids/etc.conf)
[[ "${IMAGE_NAME}" != *-nvidia ]] || ids+=(/ctx/build_files/system-ids/etc-nvidia.conf)
for table in passwd group; do
    diff -u <(cut -d : -f 1,3 "/ctx/build_files/system-ids/${table}" | sort) \
        <(cut -d : -f 1,3 "/usr/lib/${table}" | sort) \
        || { echo "::error::/usr/lib/${table} differs from build_files/system-ids/${table}"; exit 1; }
    kind=u
    [[ "${table}" == passwd ]] || kind=g
    diff -u <({ echo root:0; [[ "${kind}" == u ]] || echo wheel:10
            awk -v kind="${kind}" '$1 == kind { sub(/:.*/, "", $3); print $2 ":" $3 }' "${ids[@]}"; } | sort) \
        <(cut -d : -f 1,3 "/etc/${table}" | sort) \
        || { echo "::error::/etc/${table} differs from ${ids[*]#/ctx/}"; exit 1; }
    test -z "$(cut -d : -f 1,3 "/usr/lib/${table}" "/etc/${table}" | sort -u | cut -d : -f 2 | sort | uniq -d)" \
        || { echo "::error::Two entries of ${table} have the same number"; exit 1; }
done
test -z "$(find /usr /etc -xdev \( -nouser -o -nogroup \) -print -quit)"
# - no account has a password
if grep -vE '^[^:]+:[!*]' /etc/shadow; then echo "An account has a password, or none asked"; exit 1; fi
# - /opt and /usr/local are writable, and packages find their folders in /var
[[ "$(readlink /opt)" == var/opt && "$(readlink /usr/local)" == ../var/usrlocal ]]
grep -qx 'd /var/lib/AccountsService 0775 root root - -' /usr/lib/tmpfiles.d/sterenn-var.conf
grep -qx 'd /var/cache/cups 0770 root lp - -' /usr/lib/tmpfiles.d/sterenn-var.conf
[[ "$(stat -c '%a %U:%G' /etc/polkit-1/rules.d)" == "750 root:polkitd" ]]
# - an installed computer gets GRUB's and shim's fixes on its boot partition:
#   bootupd compares it with these versions, and copies these files
for part in grub2:grub2-efi-x64 shim:shim-x64; do
    evr="$(rpm -q --qf '%|EPOCH?{%{EPOCH}:}|%{VERSION}-%{RELEASE}' "${part#*:}")"
    jq -e --arg name "${part%:*}" --arg evr "${evr}" \
        '[.versions[] | select(.name == $name) | .evr] == [$evr]' \
        /usr/lib/bootupd/updates/EFI.json
    [[ "$(find "/usr/lib/efi/${part%:*}" -mindepth 1 -maxdepth 1 | wc -l)" == 1 ]]
done
test -s /usr/lib/efi/grub2/*/EFI/fedora/grubx64.efi
test -s /usr/lib/efi/shim/*/EFI/BOOT/BOOTX64.EFI
# - the menu's counters of good starts, which Fedora's image leaves out
systemctl --global is-enabled grub-boot-success.timer
# - a shell in the rescue mode, where root has no password to type
test -x /usr/lib/systemd/system-generators/sterenn-rescue-shell

# Signature check turned on for systems switched to Sterenn OS without it
test -x /usr/libexec/sterenn-signed-updates
systemctl is-enabled sterenn-signed-updates.timer

# Repair of the bootc aleph of early installs (bootloader-update.service)
test -x /usr/libexec/sterenn-fix-aleph
grep -q sterenn-fix-aleph /usr/lib/systemd/system/bootloader-update.service.d/10-sterenn-aleph.conf
# ISO installs: no systemd-remount-fs on the composefs root (fstab "/" line)
grep -q "ConditionPathExists=!/run/ostree-booted" /usr/lib/systemd/system/systemd-remount-fs.service.d/10-sterenn-ostree.conf
# ...whose btrfs options (compression) are applied to the root btrfs
test -x /usr/libexec/sterenn-root-mount-options
systemctl is-enabled sterenn-root-mount-options.service
# ...and which gets the room of deleted files back (tests/system/faults.sh)
systemctl is-enabled sterenn-disk-room.service
rpm -q btrfs-progs

# System tuning (most of it comes from Fedora, tests/vm-lib.sh
# vm_check_tuning checks that it is active on a booted system)
# - weekly TRIM of the mounted filesystems, not of the fstab "/" line
systemctl is-enabled fstrim.timer
systemctl cat fstrim.service | grep -q -- '--listed-in /proc/self/mountinfo '
# - compressed RAM swap and the out-of-memory killer (Fedora defaults)
rpm -q zram-generator-defaults systemd-oomd-defaults
# - zram-aware swapping, a bounded write cache, more inotify instances: our
#   values must be the last ones systemd-sysctl applies
sysctl_config="$(/usr/lib/systemd/systemd-sysctl --cat-config)"
for setting in vm.swappiness=180 vm.page-cluster=0 vm.dirty_bytes=268435456 \
               vm.dirty_background_bytes=134217728 fs.inotify.max_user_instances=8192; do
    key="${setting%%=*}"
    last="$(sed -nE "s/^[[:space:]]*${key//./\\.}[[:space:]]*=[[:space:]]*//p" <<<"${sysctl_config}" | tail -n 1)"
    [[ "${key}=${last}" == "${setting}" ]] || { echo "sysctl ${key} is '${last}', expected ${setting#*=}"; exit 1; }
done
# - CA certificates and crypto policies regenerated after each update,
#   coredumps kept 5 days instead of 14
systemctl is-enabled atomic-update-ca-trust.service sterenn-crypto-policies.service
grep -q '^d /var/lib/systemd/coredump .* 5d$' /usr/lib/tmpfiles.d/coredump.conf
# - zstd-compressed initramfs, with FIDO2 and PKCS#11 unlocking (passkeys,
#   smart cards) next to TPM2 (90-passkeys-tpm.conf)
[[ "$(/usr/lib/dracut/skipcpio "/usr/lib/modules/${KVER}/initramfs.img" | head -c 4 | od -An -tx1 | tr -d ' \n')" == 28b52ffd ]]
grep -q 'libcryptsetup-token-systemd-fido2.so' /tmp/initramfs.txt
# - the screen reader and its speech
rpm -q orca
systemctl --global is-enabled speech-dispatcher.socket

# Homebrew sends no usage statistics
grep -qx 'HOMEBREW_NO_ANALYTICS=1' /etc/homebrew/brew.env
# The list of its commands is whole. In each shell, a missing command that it
# has gets the way to add it. Another one, or a script, gets the shell's own
# message (the choices and texts: tests/check-command-not-found.py)
commands=/usr/share/sterenn/homebrew-commands.txt
if (( $(wc -l < "${commands}") < 15000 )) || ! grep -qx 'ncdu ncdu' "${commands}" \
    || grep -vE '^[A-Za-z0-9][A-Za-z0-9._+-]*( [a-z0-9][a-z0-9@._+-]*){1,3}$' "${commands}"; then
    echo "${commands} is not the list of Homebrew's commands"; exit 1
fi
install -d -o nobody /tmp/typed
install -o nobody /dev/null /tmp/typed/.zshrc  # (or zsh asks for its settings)
install -D /dev/null /tmp/typed/brew/bin/brew
for start in "bash -lic" "zsh -ic" "fish -ic" "bash -lc" "zsh -lc" "fish -c"; do
    for missing in ncdu sterenn-none; do
        said="$(timeout 60 env HOME=/tmp/typed LANG=C.UTF-8 TERM=xterm STERENN_BREW_PREFIX=/tmp/typed/brew \
            setpriv --reuid=nobody --clear-groups python3 -Ic 'import os, pty, sys
print("status", os.waitstatus_to_exitcode(pty.spawn(sys.argv[1:])))' ${start} "${missing}" < /dev/null)"
        right="brew install ${missing}"
        [[ "${start} ${missing}" == *"ic ncdu" ]] || right="not found|Unknown command"
        [[ "${said}" =~ (${right}) && "${said}" == *"status 127" ]] \
            || { echo "The message about ${missing} is not right with ${start}: ${said}"; exit 1; }
    done
done
# zsh finds its functions once /etc/zshrc has left Homebrew's out, in either way
# of counting in arrays
for option in +o -o; do
    timeout 60 env HOME=/tmp/typed setpriv --reuid=nobody --clear-groups \
        zsh "${option}" ksharrays -ic 'autoload +X zmv' < /dev/null
done
rm -r /tmp/typed

# How exposed our system services are (systemd-analyze security, from 0.0,
# the most confined, to 10.0): none may get worse than its score below, so
# a confinement line cannot go unnoticed (a better score is written in, and
# a new unit gets its line). Template units through one instance. "user/": a
# service of the session. Checked after the list below.
worse=""
scored=" "
while read -r unit most; do
    path="${unit/@*./@.}" manager=system
    [[ "${unit}" == user/* ]] && manager=user || path="system/${path}"
    [[ -e "/usr/lib/systemd/${path}" ]] || continue
    scored+="${path} "
    score="$(XDG_RUNTIME_DIR=/tmp systemd-analyze security "--${manager}" --offline=true --no-pager "${unit#user/}" 2>&1 \
        | sed -nE 's/.*Overall exposure level for [^:]+: ([0-9.]+).*/\1/p')"
    echo "Exposure of ${unit}: ${score:-?} (at most ${most})"
    if [[ -z "${score}" ]] || awk -v s="${score}" -v m="${most}" 'BEGIN { exit !(s > m) }'; then
        worse+=" ${unit}"
    fi
done <<'UNITS'
sterenn-video-tool@0.service 1.5
sterenn-torrent@1000.service 1.5
sterenn-torrent-gate@0.service 0.9
sterenn-family-link.service 1.4
sterenn-boot-menu@lock.service 2.1
sterenn-boot-names.service 2.1
sterenn-backup.service 2.5
sterenn-parental-controls.service 3.1
sterenn-family-dns@lea.service 3.2
sterenn-parental-rules-move.service 5.9
sterenn-switch-user.service 6.9
sterenn-family-link-apply.service 7.4
sterenn-disk-room.service 7.5
flatpak-nuke-fedora.service 7.7
sterenn-flatpak-catalog.service 7.7
sterenn-flatpark-off.service 7.7
sterenn-login-pictures.service 7.7
sterenn-migrate-defaults.service 7.7
sterenn-nvidia-flatpak-gl.service 7.7
sterenn-user-defaults.service 7.7
sterenn-start-watch.service 7.9
sterenn-update-check.service 7.9
sterenn-family-folder.service 8.0
sterenn-signed-updates.service 8.1
sterenn-root-mount-options.service 8.3
sterenn-manual-index.service 8.4
sterenn-backup-daily.service 9.4
sterenn-crypto-policies.service 9.4
sterenn-login-screen@tty2.service 9.6
user/sterenn-downloads-browser@0.service 7.3
user/sterenn-keyring-import.service 7.3
user/sterenn-downloads.service 7.6
user/sterenn-appimage-update.service 9.2
user/sterenn-backup-notice.service 9.2
user/sterenn-downloads-browsers.service 9.2
user/sterenn-downloads-resume.service 9.2
user/sterenn-family-folder-session.service 9.2
user/sterenn-games-folder.service 9.2
user/sterenn-housekeeping.service 9.2
user/sterenn-llmman.service 9.2
user/sterenn-opentabletdriver.service 9.2
user/sterenn-session-watch.service 9.2
UNITS
for unit in /usr/lib/systemd/{system,user}/sterenn-*.service; do
    [[ "${scored}" == *" ${unit#/usr/lib/systemd/} "* ]] || worse+=" ${unit#/usr/lib/systemd/} (no score)"
done
# One that runs once has no limit unless it gives one ("infinity" and "0" are
# none either): what waits for it would wait for ever
for unit in $(grep -lx 'Type=oneshot' /usr/lib/systemd/system/{sterenn-*,flatpak-nuke-fedora}.service); do
    [[ "$(sed -n 's/^TimeoutStartSec=//p' "${unit}" | tail -n 1)" == *[1-9]* ]] \
        || { echo "${unit##*/}: no TimeoutStartSec"; exit 1; }
done

# The base (02-desktop-base.sh): what it starts by itself and gives rights
# to, against image-diff/base.txt. Not its packages' names: Fedora moves them
# from one to another.
base_expected=/ctx/build_files/image-diff/base.txt
if ! diff -u <(grep -v '^#' "${base_expected}" | sed -E 's/[[:space:]]+# .*$//' | LC_ALL=C sort) \
        <(grep -v '^package ' /tmp/image-state/base); then
    echo "::error::The base starts, or gives rights to, other things than ${base_expected#/ctx/} says (diff above)."
    exit 1
fi

# What the build changed in its base, and the files of Homebrew's image
# (02-desktop-base.sh, 10-system-files.sh): a change shows here and fails the
# build until it has had a look and image-diff/<image>.txt says so. The lines
# to write there are printed below. With PACKAGE_DRIFT=warn (testing builds of
# main), a change of package names alone only warns: the workflow lists it in
# an issue and publishes the image. Units, rights, keys and Homebrew's files
# still fail.
/ctx/build_files/image-state.sh > /tmp/image-state/now
expected="/ctx/build_files/image-diff/${IMAGE_NAME}.txt"
{
    LC_ALL=C comm -13 /tmp/image-state/base /tmp/image-state/now | sed 's/^/+ /'
    LC_ALL=C comm -23 /tmp/image-state/base /tmp/image-state/now | sed 's/^/- /'
    cat /tmp/image-state/brew
} > /tmp/image-state/changes
# (" # " and what follows on a line is the reason it is there, "? " before a
# line: it may be missing, so the comparison leaves it out on both sides)
grep -v '^#' "${expected}" | sed -E 's/[[:space:]]+# .*$//' | grep . > /tmp/image-state/expected
sed -n 's/^? //p' /tmp/image-state/expected > /tmp/image-state/optional
grep -v '^? ' /tmp/image-state/expected > /tmp/image-state/required
grep -vxF -f /tmp/image-state/optional /tmp/image-state/changes > /tmp/image-state/found
if ! diff -u /tmp/image-state/required /tmp/image-state/found; then
    set +x
    LC_ALL=C sort /tmp/image-state/required > /tmp/image-state/required.sorted
    LC_ALL=C sort /tmp/image-state/found > /tmp/image-state/found.sorted
    # The lines on one side only
    drift="$(LC_ALL=C comm -3 /tmp/image-state/required.sorted /tmp/image-state/found.sorted | sed 's/^\t//')"
    packages_only=false
    if [[ "${PACKAGE_DRIFT:-fail}" == warn && -n "${drift}" ]] \
            && ! grep -qvE '^[+-] package [^ ]+$' <<< "${drift}"; then
        packages_only=true
    fi
    if [[ "${packages_only}" == true ]]; then
        echo "::warning::Package names differ from ${expected#/ctx/} (diff above): the image is published, an issue lists them."
        echo "PACKAGE-DRIFT-BEGIN"
        LC_ALL=C comm -13 /tmp/image-state/required.sorted /tmp/image-state/found.sorted \
            | sed 's/^/In the image, not in the list: /'
        LC_ALL=C comm -23 /tmp/image-state/required.sorted /tmp/image-state/found.sorted \
            | sed 's/^/In the list, not in the image: /'
        echo "PACKAGE-DRIFT-END"
    else
        echo "::error::The image changes its base or Homebrew's files otherwise than ${expected#/ctx/} says (diff above)."
    fi
    echo "Once checked, this is the list to write there:"
    cat /tmp/image-state/changes
    [[ "${packages_only}" == true ]] || exit 1
    set -x
fi
if [[ -n "${worse}" ]]; then
    echo "::error::More exposed than their score in 99-tests.sh:${worse}"
    exit 1
fi

# Directories keep the fixed time 95-layers.sh gives them, and the files
# every build writes again keep their own component (smaller updates)
mapfile -t newer < <(find /usr /etc -xdev -type d -newermt @0)
if (( ${#newer[@]} )); then
    printf '::error::%s is newer than the time 95-layers.sh gives directories\n' "${newer[@]}"
    exit 1
fi
python3 -I -c 'import os, sys; sys.exit(os.getxattr(sys.argv[1], "user.component") != b"sterenn-rebuilt")' \
    /usr/lib/os-release
