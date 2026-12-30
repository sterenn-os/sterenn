#!/usr/bin/env bash
# Turns the Sterenn OS image into a live session with the Anaconda installer
# (iso_files/container/Containerfile). It runs in the live image only. The
# installed system is one of the two unmodified ghcr.io images in the ISO.
# /app: the iso_files folder. FOLLOW_TAG: the tag that installed systems
# follow. EMBEDDED_TAG: that of the images in the ISO, the same except when
# promote-stable.yml tests a version before stable moves to it.
# Adapted from projectbluefin/iso (iso_files/configure_iso_anaconda.sh).

set -eoux pipefail

IMAGE_INFO="$(cat /usr/share/ublue-os/image-info.json)"
IMAGE_REF="$(jq -c -r '."image-ref"' <<<"$IMAGE_INFO")"
IMAGE_REF="${IMAGE_REF##*:docker://}"
IMAGE_REF="${IMAGE_REF##ostree-unverified-registry:}"
IMAGE_NAME="$(jq -c -r '."image-name"' <<<"$IMAGE_INFO")"
: "${FOLLOW_TAG:?}" "${EMBEDDED_TAG:?}"

### Live session

# Services that make no sense in a live session (updates, first-boot setup,
# flatpak installs, VPN...).
for unit in \
    brew-setup.service \
    flatpak-nuke-fedora.service \
    flatpak-preinstall.service \
    rpm-ostree-countme.service \
    rpm-ostreed-automatic.timer \
    tailscaled.service \
    ublue-system-setup.service \
    uupd.timer; do
    systemctl disable "$unit" || true
done
for unit in podman-auto-update.timer ublue-user-setup.service; do
    systemctl --global disable "$unit" || true
done

# The ISO of a pull request, or one built by hand, takes a published image,
# which can be older than these scripts. An image whose tour has no language
# screen starts the desktop at once and leaves Control Center out, as it did.
if grep -qaF -- '--live-start' /usr/libexec/sterenn-tour; then
    live_start=/usr/libexec/sterenn-live-start
else
    echo "::warning::This image's tour has no language screen: the live session starts without it"
    live_start=start-cosmic
    rm -f /usr/share/applications/io.github.sterenn_os.Tools.desktop
fi

# livesys makes the live user at boot. /var/tmp in memory: bootc needs one
# that is not on the live session's overlay
sed -i 's/^livesys_session=.*/livesys_session=cosmic/' /etc/sysconfig/livesys
grep -qx 'livesys_session=cosmic' /etc/sysconfig/livesys
systemctl enable livesys.service livesys-late.service
install -D -m 0755 /app/live/livesys-session-extra.sh /var/lib/livesys/livesys-session-extra
rm -rf /var/tmp
ln -s ../tmp /var/tmp

# livesys logs the live user in with greetd's initial_session, whose command
# it sets to cosmic-session. sterenn-live-start (iso_files/live) shows the
# language screen first, then starts the desktop with start-cosmic, as the
# login screen does: it sets XDG_CURRENT_DESKTOP=COSMIC (COSMIC's portals,
# terminal and file manager follow from it) and hands the session's
# environment to systemd and D-Bus activation.
LIVESYS_COSMIC=/usr/libexec/livesys/sessions.d/livesys-cosmic
sed -i "s|^command = \"cosmic-session\"\$|command = \"${live_start}\"|" "${LIVESYS_COSMIC}"
grep -qx "command = \"${live_start}\"" "${LIVESYS_COSMIC}"
install -D -m 0755 /app/live/sterenn-live-start.sh /usr/libexec/sterenn-live-start
# Changing the language later restarts the trial session in it. The live
# user, who has no password, does that and sets the language, the keyboard
# and apps without a password prompt (live session only)
install -D -m 0755 /app/live/sterenn-live-restart.sh /usr/libexec/sterenn-live-restart
install -D -m 0644 /app/live/50-sterenn-live.rules /etc/polkit-1/rules.d/50-sterenn-live.rules

# The clock's time zone, from the network, and the country for the language
# screen's first guess
install -D -m 0755 /app/live/sterenn-live-timezone.sh /usr/libexec/sterenn-live-timezone
install -D -m 0644 /app/live/sterenn-live-timezone.service \
    /usr/lib/systemd/system/sterenn-live-timezone.service
systemctl enable sterenn-live-timezone.service

### Anaconda

# Anaconda mounts the target system at /mnt/sysroot and runs the live
# session's systemd-tmpfiles with --root=/mnt/sysroot. In the image /mnt is a
# symlink to var/mnt, so the root resolves to /var/mnt/sysroot while the
# paths stay under /mnt/sysroot: since Fedora 45, systemd-tmpfiles refuses to
# label them and fails (exit code 73), and the install stops at its end.
# A real directory in the live session only (the installed system keeps the
# symlink).
if [[ -L /mnt ]]; then
    rm /mnt
    mkdir -m 0755 /mnt
fi

# spice-vdagent: clipboard sharing when the live ISO runs in a VM (GNOME Boxes...).
dnf install -y \
    anaconda-live \
    spice-vdagent \
    libblockdev-btrfs \
    libblockdev-dm \
    libblockdev-lvm

# The flatpaks pinned to the dock (Firefox) come in the ISO, and the
# installer copies them to the disk (install-flatpaks.ks below): the dock
# shows them from the first login instead of blank icons, and they work
# offline. The other first-boot apps still come from Flathub at the first
# boot. The live session uses them too: Firefox is its browser, with the
# installed system's defaults (sterenn-firefox.conf links them at boot).
# Translations for the site's languages. Flatpak adds the system's own
# at the next update.
DOCK=/usr/share/cosmic/com.system76.CosmicAppList/v1/favorites
dock_flatpaks=()
for app in $(grep -o '"[^"]*"' "${DOCK}" | tr -d '"'); do
    if grep -qxF "[Flatpak Preinstall ${app}]" /usr/share/flatpak/preinstall.d/*.preinstall; then
        dock_flatpaks+=("${app}//stable")
    fi
done
(( ${#dock_flatpaks[@]} > 0 )) || { echo "No flatpak found in the dock (${DOCK})" >&2; exit 1; }
flatpak config --system --set languages 'en;fr;de;es;it;nl;pl;pt'
# Tried 3 times: Flathub failing once must not cost the whole ISO build
for try in 1 2 3; do
    flatpak install --system --noninteractive --assumeyes flathub "${dock_flatpaks[@]}" && break
    (( try < 3 )) || exit 1
    echo "Try ${try} of 3 failed: installing the dock's apps again in 30 s" >&2
    sleep 30
done
flatpak config --system --unset languages
for app in "${dock_flatpaks[@]}"; do
    flatpak info --system "${app%//*}" >/dev/null
done
flatpak list --system --columns=application,branch,size

# Profile matched on the live session's os-release (ID=fedora,
# VARIANT_ID=sterenn, the image name)
. /etc/os-release
mkdir -p /etc/anaconda/profile.d
tee /etc/anaconda/profile.d/sterenn.conf <<EOF
# Anaconda configuration file for Sterenn OS

[Profile]
profile_id = sterenn

[Profile Detection]
os_id = fedora
variant_id = ${IMAGE_NAME}

[Network]
default_on_boot = FIRST_WIRED_WITH_LINK

[Bootloader]
efi_dir = fedora
menu_auto_hide = True

[Storage]
default_scheme = BTRFS
btrfs_compression = zstd:1
# One btrfs volume with /, /home and /var
default_partitioning =
    /     (min 1 GiB, max 70 GiB)
    /home (min 500 MiB, free 50 GiB)
    /var  (btrfs)

[User Interface]
hidden_spokes =
    NetworkSpoke

[Localization]
# The installer's network lookup sets the time zone only, not the language
use_geolocation = False
EOF

echo "Sterenn OS release $VERSION_ID" >/etc/system-release
sed -i 's/ANACONDA_PRODUCTVERSION=.*/ANACONDA_PRODUCTVERSION=""/' /usr/{,s}bin/liveinst || true

# Installer shortcut: on the live user's desktop and first in the COSMIC dock,
# not started automatically. Its name is the one the guide and the tour give,
# in the tour's languages (Anaconda's own translations go).
sed -i -e 's/^Name=.*/Name=Install Sterenn OS/' -e '/^Name\[/d' \
    /usr/share/applications/liveinst.desktop
# Listed backwards: each goes right below Name=
installer_names=(
    "pt_BR=Instalar o Sterenn OS"
    "pl=Zainstaluj Sterenn OS"
    "nl=Sterenn OS installeren"
    "it=Installa Sterenn OS"
    "fr=Installer Sterenn OS"
    "es=Instalar Sterenn OS"
    "de=Sterenn OS installieren"
)
for entry in "${installer_names[@]}"; do
    sed -i "/^Name=Install Sterenn OS\$/a Name[${entry%%=*}]=${entry#*=}" \
        /usr/share/applications/liveinst.desktop
done
grep -qx 'Name\[fr\]=Installer Sterenn OS' /usr/share/applications/liveinst.desktop
# Sterenn OS icon (branding/icons/build.py) instead of Anaconda's
install -D -m 0644 /app/welcome/sterenn-installer.svg \
    /usr/share/icons/hicolor/scalable/apps/sterenn-installer.svg
sed -i 's/^Icon=.*/Icon=sterenn-installer/' /usr/share/applications/liveinst.desktop
grep -qx 'Icon=sterenn-installer' /usr/share/applications/liveinst.desktop
mkdir -p /etc/skel/Desktop
install -m 0755 /usr/share/applications/liveinst.desktop /etc/skel/Desktop/liveinst.desktop
# The live session's dock, with the installer first
dock=()
for app in liveinst io.github.sterenn_os.Tools org.mozilla.firefox com.system76.CosmicFiles \
    com.system76.CosmicTerm com.system76.CosmicEdit com.system76.CosmicStore; do
    for dir in /usr/share/applications /var/lib/flatpak/exports/share/applications; do
        if [[ -f "${dir}/${app}.desktop" ]]; then
            dock+=("\"${app}\"")
            break
        fi
    done
done
mkdir -p /usr/share/cosmic/com.system76.CosmicAppList/v1
(IFS=,; echo "[${dock[*]}]") >"${DOCK}"
cat "${DOCK}"
grep -q '"org.mozilla.firefox"' "${DOCK}"
if [[ "${live_start}" != start-cosmic ]]; then
    grep -q '"io.github.sterenn_os.Tools"' "${DOCK}"
fi

# Install one of the two images in the ISO (no download needed): the NVIDIA
# edition for a card that its driver supports, sterenn otherwise. A %pre
# writes the line, read by the include right after it.
install -D -m 0755 /app/live/sterenn-live-edition.sh /usr/libexec/sterenn-live-edition
mkdir -p /usr/share/anaconda/post-scripts
tee -a /usr/share/anaconda/interactive-defaults.ks <<EOF
%pre
edition="\$(/usr/libexec/sterenn-live-edition)" || edition=""
echo "ostreecontainer --url=$IMAGE_REF\${edition}:$EMBEDDED_TAG --transport=containers-storage --no-signature-verification" \\
    > /tmp/sterenn-installer-image.ks
%end
%include /tmp/sterenn-installer-image.ks
%include /usr/share/anaconda/post-scripts/install-configure-upgrade.ks
%include /usr/share/anaconda/post-scripts/disable-fedora-flatpak.ks
%include /usr/share/anaconda/post-scripts/install-flatpaks.ks
%include /usr/share/anaconda/post-scripts/secureboot-enroll-key.ks
EOF

# The installer starts with the keyboard chosen on the language screen: it
# reads a live session's layout from GNOME's settings only, so a %pre writes
# it as a kickstart line (sterenn-live-keyboard). Its language comes with
# the live user's environment (sterenn-live-start).
install -D -m 0755 /app/live/sterenn-live-keyboard.sh /usr/libexec/sterenn-live-keyboard

# The installer starts on the live session's time zone: the one
# sterenn-live-timezone found (above) or one chosen in COSMIC Settings. Still
# UTC means nothing is known, and the installer's own lookup decides. %pre
# runs before the rest of the file is read, so the include sees what it wrote.
# A time zone given there also says how the hardware clock counts, as the
# installer guesses it otherwise: in UTC, or in local time when Windows is
# on the computer (an NTFS or BitLocker partition of a fixed disk, not of a
# USB stick or drive), as Windows counts. Windows replaced by the install
# leaves no such partition: %post then sets the clock back to UTC.
tee -a /usr/share/anaconda/interactive-defaults.ks <<'EOF'
%pre
zone="$(timedatectl show --property=Timezone --value 2>/dev/null)" || zone=""
utc=" --utc"
if lsblk -nro HOTPLUG,RM,FSTYPE 2>/dev/null \
    | awk '$1 == 0 && $2 == 0 && tolower($3) ~ /^(ntfs|bitlocker)$/ { found = 1 } END { exit !found }'; then
    utc=""
fi
case "${zone}" in
    "" | UTC | Etc/UTC) : > /tmp/sterenn-installer-timezone.ks ;;
    *) echo "timezone ${zone}${utc}" > /tmp/sterenn-installer-timezone.ks ;;
esac
%end
%include /tmp/sterenn-installer-timezone.ks
%pre
/usr/libexec/sterenn-live-keyboard > /tmp/sterenn-installer-keyboard.ks 2>/dev/null \
    || : > /tmp/sterenn-installer-keyboard.ks
%end
%include /tmp/sterenn-installer-keyboard.ks
%post --nochroot
adjtime="${ANA_INSTALL_PATH:-/mnt/sysroot}/etc/adjtime"
if [ -f "${adjtime}" ] && grep -qx LOCAL "${adjtime}" \
    && ! lsblk -nro HOTPLUG,RM,FSTYPE 2>/dev/null \
        | awk '$1 == 0 && $2 == 0 && tolower($3) ~ /^(ntfs|bitlocker)$/ { found = 1 } END { exit !found }'; then
    sed -i 's/^LOCAL$/UTC/' "${adjtime}"
fi
%end
EOF

# The installed system then follows its image in the registry, so that
# `bootc upgrade` pulls updates from GHCR. It says itself which one it is.
tee /usr/share/anaconda/post-scripts/install-configure-upgrade.ks <<EOF
%post --erroronfail
set -eu
name="\$(jq -er '."image-name"' /usr/share/ublue-os/image-info.json)"
bootc switch --mutate-in-place --enforce-container-sigpolicy --transport registry "${IMAGE_REF%/*}/\${name}:$FOLLOW_TAG"
%end
EOF

tee /usr/share/anaconda/post-scripts/disable-fedora-flatpak.ks <<'EOF'
%post --erroronfail
systemctl disable flatpak-add-fedora-repos.service || true
%end
EOF

# The dock's flatpaks (above), copied with the ISO's whole Flatpak
# installation (remotes as in the image) to the installed system's /var,
# mounted under ANA_INSTALL_PATH. Hard links kept, then labeled for the
# installed system's SELinux policy.
tee /usr/share/anaconda/post-scripts/install-flatpaks.ks <<'EOF'
%post --erroronfail --nochroot
set -eu
target="${ANA_INSTALL_PATH:-/mnt/sysroot}"
mkdir -p "${target}/var/lib"
cp -a /var/lib/flatpak "${target}/var/lib/"
ls "${target}/var/lib/flatpak/app"
%end
%post
restorecon -R /var/lib/flatpak || :
%end
EOF

# NVIDIA edition: queue the Universal Blue akmods key (it signs the NVIDIA
# modules) for enrollment. With Secure Boot on, the firmware's MOK manager asks
# to confirm it on the first reboot (password "sterennos", the same as
# `ujust enroll-secure-boot-key`). With Secure Boot off, nothing is queued
# and no blue screen shows up. The password is not a secret: it only
# confirms, once, at the machine itself, that the key was queued on purpose.
tee /usr/share/anaconda/post-scripts/secureboot-enroll-key.ks <<'EOF'
%post --erroronfail --nochroot
set -eu
readonly ENROLLMENT_PASSWORD="sterennos"
readonly SECUREBOOT_KEY="/etc/pki/akmods/certs/akmods-ublue.der"
if ! grep -q '"image-name": "sterenn-nvidia"' "${ANA_INSTALL_PATH:-/mnt/sysroot}/usr/share/ublue-os/image-info.json"; then
    echo "Not the NVIDIA edition. Skipping key enrollment."
    exit 0
fi
if [[ ! -d /sys/firmware/efi ]]; then
    echo "EFI mode not detected. Skipping key enrollment."
    exit 0
fi
# Secure Boot off: the driver loads without the key, so do not show the
# blue screen for nothing (`ujust enroll-secure-boot-key` before turning
# Secure Boot on)
if ! mokutil --sb-state 2>/dev/null | grep -q 'SecureBoot enabled'; then
    echo "Secure Boot is off. Skipping key enrollment."
    exit 0
fi
if [[ ! -f "${SECUREBOOT_KEY}" ]]; then
    echo "Secure Boot key not found: ${SECUREBOOT_KEY}"
    exit 0
fi
mokutil --timeout -1 || :
echo -e "${ENROLLMENT_PASSWORD}\n${ENROLLMENT_PASSWORD}" | mokutil --import "${SECUREBOOT_KEY}" || :
%end
EOF

### Welcome tour

# A short tour that opens with the live session: the language and the
# display, whether the computer is ready, things to try, and a button for the
# installer. It is the image's libcosmic tour (/usr/libexec/sterenn-tour
# --live), like the installed system's first steps, so both look like
# COSMIC's own first-run assistant.
test -x /usr/libexec/sterenn-tour
for desktop in \
    /usr/share/applications/io.github.sterenn_os.Welcome.desktop \
    /etc/xdg/autostart/io.github.sterenn_os.Welcome.desktop; do
    install -D -m 0644 /app/welcome/io.github.sterenn_os.Welcome.desktop "${desktop}"
done
install -D -m 0644 /app/welcome/sterenn-welcome.svg \
    /usr/share/icons/hicolor/scalable/apps/sterenn-welcome.svg
# A new password for an installed system's account (the guide's "forgot your
# password", family.txt)
install -D -m 0755 /app/welcome/sterenn-reset-password /usr/bin/sterenn-reset-password
gtk-update-icon-cache --force /usr/share/icons/hicolor || :
# The installed system's first steps tour (updates, rollback, ujust...) is not
# for the live session either: the welcome tour above takes its place.
rm -f /etc/xdg/autostart/io.github.sterenn_os.FirstSteps.desktop \
    /usr/share/applications/io.github.sterenn_os.FirstSteps.desktop
rm -rf /etc/skel/.config/sterenn/first-steps-pending
# Nothing to update in a live session: no Updates launcher. Control Center
# stays, with only what works before installing (it knows the live session
# from the kernel's command line).
rm -f /usr/share/applications/io.github.sterenn_os.Updates.desktop
