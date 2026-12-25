#!/usr/bin/bash
# Copy Bluefin's files (projectbluefin/common + ublue-os/brew), then ours,
# dropping everything that only matters for GNOME.
set -euox pipefail

# These base-main packages are replaced by projectbluefin/common files
# (see ublue-os/bluefin build_files/shared/build.sh).
readarray -t UBLUE_PKGS < <(rpm -qa --qf '%{NAME}\n' ublue-os-luks ublue-os-just ublue-os-udev-rules ublue-os-signing ublue-os-update-services)
if [[ "${#UBLUE_PKGS[@]}" -gt 0 ]]; then
    dnf5 -y remove "${UBLUE_PKGS[@]}"
fi

STAGE=/tmp/system_files
mkdir -p "${STAGE}"
cp -a /ctx/system_files/common/. "${STAGE}/"
cp -a /ctx/system_files/common-bluefin/. "${STAGE}/"
cp -a /ctx/system_files/brew/. "${STAGE}/"

# GNOME-specific files (or files for GNOME tools) and Bluefin branding we
# don't want in a COSMIC image.
GNOME_ONLY=(
    etc/dconf
    etc/gnome-initial-setup
    etc/environment                                    # GNOME_SHELL_SLOWDOWN_FACTOR
    etc/skel/.local/share/org.gnome.Ptyxis
    usr/lib/systemd/system/dconf-update.service
    usr/lib/systemd/user/bluefin-dynamic-wallpaper.service
    usr/lib/systemd/user/bluefin-dynamic-wallpaper.timer
    usr/libexec/bluefin-dynamic-wallpaper
    usr/lib/systemd/user/damask.service
    usr/lib/tmpfiles.d/damask-flatpak.conf
    usr/share/ublue-os/flatpak-overrides/app.drey.Damask
    usr/lib/systemd/user/compass.service
    usr/lib/systemd/user-preset/01-compass.preset
    usr/share/ublue-os/homebrew/preinstall.d/compass.Brewfile
    usr/share/glib-2.0/schemas/zz0-bluefin-modifications.gschema.override
    usr/share/xdg-terminal-exec/gnome-xdg-terminals.list
    usr/share/ublue-os/user-setup.hooks.d/10-theming.sh
    usr/share/ublue-os/user-setup.hooks.d/20-dynamic-wallpaper.sh
    usr/share/ublue-os/user-setup.hooks.d/25-damask-setup.sh
)
# Bluefin branding: wallpapers, the dinosaur boot (Plymouth) watermark and the
# Bluefin logos that replace Fedora's. Ours replace them instead
# (system_files/usr/share/pixmaps, made by branding/logo/build.py).
GNOME_ONLY+=(
    usr/share/backgrounds/bluefin
    usr/share/gnome-background-properties
    usr/share/plymouth
    usr/share/pixmaps/fedora-gdm-logo.png
    usr/share/pixmaps/fedora-logo-icon.png
    usr/share/pixmaps/fedora-logo-small.png
    usr/share/pixmaps/fedora-logo-sprite.png
    usr/share/pixmaps/fedora-logo.png
    usr/share/pixmaps/fedora_logo_med.png
    usr/share/pixmaps/fedora_whitelogo_med.png
    usr/share/pixmaps/system-logo-white.png
)
# Bluefin's profile pictures (photos): Sterenn OS ships its own avatars
# (system_files/usr/share/pixmaps/faces, made by branding/avatars).
GNOME_ONLY+=(
    usr/share/pixmaps/faces
)
# Bluefin's fastfetch logos (dinosaurs and a chicken), its global config and
# its Bluefin and Bazaar user counters: Sterenn OS ships its own fastfetch
# (system_files/usr/bin/ublue-fastfetch and usr/share/ublue-os/fastfetch*).
GNOME_ONLY+=(
    etc/ublue-os/fastfetch.json
    usr/share/ublue-os/bluefin-logos
    usr/share/ublue-os/fastfetch-user-count
    usr/share/ublue-os/bazaar-install-count
)
# Bazaar, Bluefin's Flathub store: COSMIC Store already covers it (Flathub and
# the COSMIC repository), and one store is enough.
GNOME_ONLY+=(
    usr/share/flatpak/preinstall.d/bazaar.preinstall
    usr/share/ublue-os/bazaar
)
# Bluefin's other first-boot lists (one file per app since
# projectbluefin/common #1797: GNOME's apps, its file manager's previewer,
# GTK3 themes...): ours (sterenn.preinstall) is the only list a new system
# reads, with the apps that suit COSMIC.
GNOME_ONLY+=(
    usr/share/flatpak/preinstall.d
)
# Bluefin's Firefox prefs force hardware video decoding past Firefox's GPU
# blocklist: Firefox's own defaults are safer. Our Firefox defaults are
# policies (usr/lib/tmpfiles.d/sterenn-firefox.conf).
GNOME_ONLY+=(
    usr/share/ublue-os/firefox-config
)
# More Bluefin leftovers that have no use on Sterenn OS:
# - the rest of Bazaar (background service, config, flatpak override),
# - projectbluefin-countme, a usage counter for other Bluefin images that
#   exits at once on Sterenn OS,
# - the AI agent notes about Bluefin's repositories,
# - get-geoclue-latitude, used only by Bluefin's GNOME dynamic wallpaper,
# - `ujust changelogs`, which shows Bluefin's release notes (Sterenn OS's
#   are on its GitHub releases page),
# - opt-in Brewfiles for GNOME apps and Bluefin wallpapers, offered by
#   ChairLift only: Bluefin's "full desktop" GNOME Circle list, Hidamari and
#   Damask (video wallpaper and wallpaper slideshow, GNOME only).
GNOME_ONLY+=(
    etc/bazaar
    usr/lib/systemd/user/bazaar.service
    usr/lib/tmpfiles.d/bazaar-flatpak.conf
    usr/share/ublue-os/flatpak-overrides/io.github.kolunmi.Bazaar
    usr/libexec/projectbluefin-countme
    usr/lib/systemd/system/projectbluefin-countme.service
    usr/lib/systemd/system/projectbluefin-countme.timer
    usr/lib/systemd/system/timers.target.wants/projectbluefin-countme.timer
    usr/lib/systemd/system-preset/03-projectbluefin-countme.preset
    usr/share/ublue-os/agent
    usr/libexec/get-geoclue-latitude
    usr/share/ublue-os/just/changelog.just
    usr/share/ublue-os/homebrew/full-desktop.Brewfile
    usr/share/ublue-os/homebrew/video-wallpaper.Brewfile
    usr/share/ublue-os/homebrew/wallpaper-slideshow.Brewfile
    usr/share/ublue-os/homebrew/artwork.Brewfile
)
# Bluefin's community and help launchers, and its Report a Problem app, which
# files issues in Bluefin's repositories. Sterenn OS's own Documentation
# launcher (system_files) opens the Sterenn OS guide instead. Bluefin's
# icons of these launchers and of System Update go too: ours have their own.
GNOME_ONLY+=(
    usr/share/applications/discourse.desktop
    usr/share/applications/bluefin-help.desktop
    usr/share/applications/io.projectbluefin.Report.desktop
    usr/share/icons/hicolor/scalable/apps/io.projectbluefin.Report.svg
    usr/share/icons/hicolor/scalable/places/ublue-discourse.svg
    usr/share/icons/hicolor/scalable/places/ublue-docs.svg
    usr/share/icons/hicolor/scalable/places/ublue-update.svg
    usr/share/ublue-os/just/60-report.just
    usr/share/ublue-os/homebrew/preinstall.d/bluefin-report.Brewfile
)
# ChairLift ("Control Center"), Bluefin's settings and update app, with
# Bluefin's links and branding: its Homebrew cask (uninstalled from existing
# accounts by brew-preinstall once the Brewfile is gone), its config, launcher
# and icons, and its privileged helpers and their polkit actions. COSMIC
# Settings and ujust cover the same ground.
GNOME_ONLY+=(
    usr/share/ublue-os/homebrew/preinstall.d/chairlift.Brewfile
    usr/share/chairlift
    usr/share/applications/io.projectbluefin.chairlift.desktop
    usr/share/icons/hicolor/scalable/apps/io.projectbluefin.chairlift.svg
    usr/share/icons/hicolor/symbolic/apps/io.projectbluefin.chairlift-symbolic.svg
    usr/bin/chairlift-helper
    usr/libexec/bootc-update-stage
    usr/share/polkit-1/actions/io.projectbluefin.chairlift.bootc.policy
    usr/share/polkit-1/actions/io.projectbluefin.chairlift.ublue.policy
    usr/share/glib-2.0/schemas/io.projectbluefin.chairlift.livery.gschema.xml
    usr/share/glib-2.0/schemas/io.projectbluefin.chairlift.updates.gschema.xml
    usr/share/glib-2.0/schemas/io.projectbluefin.chairlift.firstrun.gschema.xml
    usr/share/glib-2.0/schemas/io.projectbluefin.chairlift.printers.gschema.xml
)
# FlatPark, the second Flatpak remote of projectbluefin/common: how far its
# apps can be trusted is not established yet, so Sterenn OS offers it but
# leaves it off. Its descriptor moves out of remotes.d (which flatpak adds by
# itself) to where `ujust toggle-flatpark` finds it. Its filter, which hides
# the apps that are also on Flathub, stays in /usr/share/flatpak. The filter
# copy service is dropped: it only serves Bazaar's sandbox, and `flatpak
# remote-add --filter` keeps its own copy of the filter in the repository.
install -d "${STAGE}/usr/share/sterenn/flatpak"
mv "${STAGE}/usr/share/flatpak/remotes.d/flatpark.flatpakrepo" "${STAGE}/usr/share/sterenn/flatpak/"
GNOME_ONLY+=(
    usr/lib/systemd/system/flatpark-filter-copy.path
    usr/lib/systemd/system/flatpark-filter-copy.service
)
sed -i '/flatpark-filter-copy/d' "${STAGE}/usr/lib/systemd/system-preset/02-flatpak-appstream-refresh.preset"
for path in "${GNOME_ONLY[@]}"; do
    rm -rf "${STAGE:?}/${path}"
done

# projectbluefin/common no longer has many ujust recipes: they are in its
# ChairLift app, which is GNOME only. The ones Sterenn OS's commands and its
# Tools app run (Lima, CNCF, AI and JetBrains tools, tablets, ASUS,
# Flutter, toggle-updates, reset-system, device-info and
# install-system-flatpaks) come from our copies in build_files/bluefin-just,
# imported like Bluefin's own recipes (its imports are in 00-common.just).
# Fails if upstream ships these files again, to drop our copies then.
for file in apps flutter; do
    if [[ -e "${STAGE}/usr/share/ublue-os/just/${file}.just" ]]; then
        echo "projectbluefin/common ships ${file}.just again: remove build_files/bluefin-just/${file}.just" >&2
        exit 1
    fi
    install -m 0644 "/ctx/build_files/bluefin-just/${file}.just" "${STAGE}/usr/share/ublue-os/just/${file}.just"
done
python3 -I - "${STAGE}/usr/share/ublue-os/just/00-common.just" <<'PY'
import pathlib, sys
path = pathlib.Path(sys.argv[1])
text = path.read_text()
anchor = 'import? "/usr/share/ublue-os/just/changelog.just"\n'
if text.count(anchor) != 1 or "apps.just" in text or "flutter.just" in text:
    sys.exit(f"{path}: imports changed upstream")
text = text.replace(anchor, 'import? "/usr/share/ublue-os/just/apps.just"\n' + anchor)
text = text.replace('import? "/usr/share/ublue-os/just/update.just"\n',
                    'import? "/usr/share/ublue-os/just/update.just"\nimport? "/usr/share/ublue-os/just/flutter.just"\n')
if "flutter.just" not in text:
    sys.exit(f"{path}: update.just import not found")
path.write_text(text)
PY

# Bluefin-only ujust recipes: `bazaar-preview`, `bluefin-cli`, which
# `ujust install-cli-tools` replaces, the Secure Boot ones that run the
# helpers of Bluefin's Dakota and Utah editions, which this image does not
# have, and `confirm` and `verify`, which post on Bluefin's GitHub issues.
python3 -I /ctx/build_files/drop-just-recipes.py \
    "${STAGE}/usr/share/ublue-os/just/system.just" \
    bazaar-preview bluefin-cli secure-boot-status check-anticheat \
    reseal-tpm-unlock confirm verify
# Every listed ujust command reads verb-object, like Sterenn OS's own in
# 60-custom.just (install-, remove-, toggle-, reset-, check-, show-...).
# Bluefin's names that do not are renamed, regrouped (Apps installs things,
# System looks after the computer) or hidden when another command covers
# them. Its installers, which have no `remove`, become hidden _bluefin-*
# recipes run by 60-custom.just's install-* commands. 60-custom.just keeps
# every old name as a hidden alias. Fails if upstream renames a recipe.
#
# flutter.just's `flutter` shortcut goes: a recipe without `[no-cd]`, it
# would start the wizard in ujust's own folder, not in the one the command is
# typed in. The wizard prepares a folder for a Flutter app and is listed as
# what it does, `create-flutter-project`.
python3 -I /ctx/build_files/drop-just-recipes.py \
    "${STAGE}/usr/share/ublue-os/just/flutter.just" flutter
python3 -I /ctx/build_files/rename-just-recipes.py "${STAGE}"/usr/share/ublue-os/just/{apps,default,flutter,shared,system,update}.just -- \
    "install-flutter=create-flutter-project@Apps|Prepare a folder for a Flutter app (container, Antigravity editor)" \
    "setup-vms=_bluefin-vms>install-vms" \
    "setup-lima=_bluefin-lima>install-lima" \
    "cncf=_bluefin-cncf-tools>install-cncf-tools" \
    "install-ai-tools=_bluefin-ai-tools>install-ai-tools" \
    "install-jetbrains-toolbox=_bluefin-jetbrains-toolbox>install-jetbrains-toolbox" \
    "install-system-flatpaks=reset-default-apps@Apps|Reinstall the default apps" \
    "bios=reboot-to-bios@System|Restart into the firmware settings (BIOS/UEFI)" \
    "bios-info=show-bios-info@System|Show the motherboard and firmware version" \
    "logs-this-boot=show-logs@System|Show the system messages since startup" \
    "logs-last-boot=show-previous-logs@System|Show the system messages of the previous startup" \
    "benchmark=run-benchmark@System|Run a one minute processor benchmark" \
    "check-sb-key=check-secure-boot@System|Show the Secure Boot state and keys" \
    "powerwash=reset-system@System|Factory reset: erases everything (experimental)" \
    "check-local-overrides@System|List the system settings changed in /etc" \
    "check-idle-power-draw@System|Measure the power used while idle" \
    "update@System|Update the system, apps and Homebrew packages now" \
    "toggle-updates@System|Turn automatic updates on or off" \
    "toggle-tpm2|Turn on or off disk unlocking with the TPM2 chip (no password)" \
    -jetbrains-toolbox -toggle-user-motd -device-info -toggle-vms

# `ujust create-flutter-project` (projectbluefin/common flutter.just) gives
# the container the Wayland socket of GNOME, wayland-0. COSMIC's has another
# name (wayland-1 as a rule), and a container whose mount does not exist
# does not start: the container takes the socket of the session that opens
# it instead. Fails if upstream changes these lines.
python3 -I - "${STAGE}/usr/share/ublue-os/just/flutter.just" <<'PY'
import pathlib, sys
path = pathlib.Path(sys.argv[1])
text = path.read_text()
changes = {
    '/wayland-0,target=/run/user/" + $uid + "/wayland-0,type=bind"':
        '/${localEnv:WAYLAND_DISPLAY},target=/run/user/" + $uid + "/${localEnv:WAYLAND_DISPLAY},type=bind"',
    '"WAYLAND_DISPLAY": "wayland-0",':
        '"WAYLAND_DISPLAY": "${localEnv:WAYLAND_DISPLAY}",',
}
for old, new in changes.items():
    if text.count(old) != 1:
        sys.exit(f"{path}: {old!r} not found once")
    text = text.replace(old, new)
if "wayland-0" in text:
    sys.exit(f"{path}: wayland-0 is still named")
path.write_text(text)
PY

# `ujust install-cncf-tools` (projectbluefin/common cncf.Brewfile) installs
# OpenLens, which is end-of-life on Flathub (its open source version was
# retired): Headlamp, in the same list, is the Kubernetes UI it keeps.
# Fails if upstream changes it (tests/check-app-sources.sh warns about
# end-of-life apps every week).
python3 -I - "${STAGE}/usr/share/ublue-os/homebrew/cncf.Brewfile" <<'PY'
import pathlib, sys
path = pathlib.Path(sys.argv[1])
text = path.read_text()
old = '# OpenLens - Kubernetes IDE\nflatpak "dev.k8slens.OpenLens"\n'
if text.count(old) != 1 or 'flatpak "io.kinvolk.Headlamp"' not in text:
    sys.exit(f"{path}: OpenLens or Headlamp lines not found")
path.write_text(text.replace(old, "").replace("\n\n\n", "\n\n"))
PY

# `ujust enroll-secure-boot-key` (projectbluefin/common) queues the akmods key
# with Universal Blue's password: 60-custom.just has Sterenn OS's own, with
# the password "sterennos" that the ISO uses too. Its `ujust clean-system`
# asks question after question: 60-custom.just's runs the script of the
# "Clean up" button of Control Center (/usr/libexec/sterenn-clean). Bluefin
# no longer has one.
python3 -I /ctx/build_files/drop-just-recipes.py \
    "${STAGE}/usr/share/ublue-os/just/default.just" enroll-secure-boot-key

# Bluefin's zsh profile forces every LC_* variable (and LC_ALL) to en_US for
# zsh login shells, which overrides the language chosen at install time.
sed -i '/^export LC_[A-Z_]*=en_US/d' "${STAGE}/etc/zsh/zprofile"

# `ujust` with no recipe prints a link to Bluefin's documentation first:
# point it to the Sterenn OS guide.
sed -i 's|https://docs.projectbluefin.io/[^"]*|https://sterenn-os.org/docs/|' \
    "${STAGE}/usr/share/ublue-os/just/00-entry.just"

# `ujust toggle-tpm2` (projectbluefin/common) runs /usr/bin/luks-tpm2-autounlock:
# common's script moves aside, and ours (system_files/usr/bin) runs extra
# checks (no TPM2 chip, Secure Boot off) before calling it.
install -d "${STAGE}/usr/libexec"
mv "${STAGE}/usr/bin/luks-tpm2-autounlock" "${STAGE}/usr/libexec/ublue-luks-tpm2-autounlock"

# Bluefin's files that run, give rights or decide what a new system gets
# (units, setup hooks, polkit, sudoers, programs, udev, container policy,
# ujust recipes, preinstalled Flatpaks, new accounts' files, PAM, D-Bus,
# kernel and boot settings), each with the start of its hash: a new or
# changed one in a weekly update of these trees fails 99-tests.sh until it
# has had a look
set +x
(cd "${STAGE}" && find usr/lib/systemd usr/lib/udev usr/lib/tmpfiles.d usr/lib/sysusers.d \
    usr/share/ublue-os usr/share/polkit-1 usr/bin usr/sbin usr/libexec \
    etc/systemd etc/polkit-1 etc/sudoers.d etc/containers etc/udev etc/profile.d \
    usr/share/flatpak/preinstall.d etc/skel etc/xdg usr/share/dbus-1 usr/lib/dracut \
    usr/lib/bootc usr/lib/NetworkManager etc/pam.d usr/lib/sysctl.d usr/lib/modprobe.d \
    \( -type f -o -type l \) -print0 2>/dev/null || true) \
    | LC_ALL=C sort -z | while IFS= read -r -d '' file; do
        if [[ -L "${STAGE}/${file}" ]]; then
            echo "bluefin /${file} -> $(readlink "${STAGE}/${file}")"
        else
            echo "bluefin /${file} $(sha256sum < "${STAGE}/${file}" | cut -c1-12)"
        fi
    done > /tmp/image-state/bluefin
set -x

cp -a "${STAGE}/." /
# Only Sterenn OS's avatars in the profile picture folder
rm -rf /usr/share/pixmaps/faces
cp -a /ctx/system_files/sterenn/. /
# The six apps with a window are one program (built in
# Containerfile.helpers): each app is a link to it, whose name tells the
# program which app to run (build_files/first_steps/src/multicall.rs)
for app in sterenn-tour sterenn-tools sterenn-parental-controls sterenn-sky sterenn-capsule \
    sterenn-downloads; do
    ln -sf sterenn-apps "/usr/libexec/${app}"
done
# The wallpaper of the Sterenn Dark and Sterenn Light constellations (theme
# bundles written by build_files/theme): our per-theme default
for mode in Dark Light; do
    install -D -m 0644 "/usr/share/cosmic/com.system76.CosmicBackground.${mode}/v1/all" \
        "/usr/share/cosmic/com.system76.CosmicThemeBundle.sterenn-${mode,,}.Background/v1/base"
done

# The guide as it is now, one page per language, for a computer without
# internet (sterenn-docs)
python3 -I /ctx/website/guide/one_page.py /usr/share/sterenn/guide

# No Homebrew usage statistics (brew sends them unless told not to), for
# every shell: brew reads /etc/homebrew/brew.env itself. Appended, as the
# brew image may ship its own settings in that file.
install -d /etc/homebrew
grep -qsx 'HOMEBREW_NO_ANALYTICS=1' /etc/homebrew/brew.env \
    || echo 'HOMEBREW_NO_ANALYTICS=1' >>/etc/homebrew/brew.env

# Only accept key-signed Sterenn OS images (cosign.pub, signed by build.yml).
# The scope is the whole namespace, so that switching between sterenn and
# sterenn-nvidia is verified too.
IMAGE="ghcr.io/${IMAGE_VENDOR}"
jq --arg image "$IMAGE" 'del(.transports.docker[$image + "/sterenn"])
    | .transports.docker[$image] = [{
    "type": "sigstoreSigned",
    "keyPath": "/etc/pki/containers/sterenn.pub",
    "signedIdentity": {"type": "matchRepository"}
}]' /etc/containers/policy.json > /tmp/policy.json
mv /tmp/policy.json /etc/containers/policy.json
mkdir -p /etc/containers/registries.d
cat > /etc/containers/registries.d/sterenn.yaml <<EOF
docker:
  ${IMAGE}:
    use-sigstore-attachments: true
EOF

