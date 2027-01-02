#!/usr/bin/bash
# The services that start by themselves, next to the ones of Fedora's presets
set -euox pipefail

systemctl enable \
    brew-setup.service \
    sterenn-boot-names.service \
    sterenn-crypto-policies.service \
    sterenn-disk-room.service \
    sterenn-family-folder.path \
    sterenn-family-folder-rules.path \
    sterenn-family-folder.service \
    sterenn-flatpark-off.service \
    sterenn-login-pictures.path \
    sterenn-login-pictures.service \
    sterenn-manual-index.service \
    sterenn-migrate-defaults.service \
    sterenn-parental-controls.service \
    sterenn-parental-rules-move.service \
    sterenn-user-defaults.service \
    sterenn-root-mount-options.service \
    sterenn-signed-updates.timer \
    sterenn-start-watch.service \
    sterenn-backup.timer \
    flatpak-nuke-fedora.service \
    flatpak-preinstall.service \
    input-remapper.service \
    rpm-ostree-countme.service \
    tailscaled.service \
    ublue-system-setup.service \
    uupd.timer

# Power management, enabled by Fedora's presets. Enabled here too so a change
# there cannot silently drop it.
# tuned-ppd is Fedora's power-profiles-daemon replacement: COSMIC's battery
# applet and Settings > Power use its D-Bus API to switch between power saver,
# balanced and performance, and on battery "balanced" uses tuned's
# balanced-battery profile (see /etc/tuned/ppd.conf). thermald (Intel CPUs
# only) keeps temperatures in check before the firmware throttles. It does not
# start in virtual machines.
systemctl enable \
    thermald.service \
    tuned.service \
    tuned-ppd.service

# Printing and scanning, enabled by Fedora's presets. Enabled here too, like
# power management. Avahi finds the network
# printers and scanners (driverless IPP, eSCL) that CUPS and sane-airscan use.
systemctl enable \
    avahi-daemon.service \
    cups.socket

# Firmware: fwupd's list of updates from the LVFS, fetched again once a day
# (fwupd-refresh.timer, which checks hourly), so that Control Center can
# say when a device has one. Fedora turns it on for its server editions only:
# on Workstation, GNOME Software does it.
systemctl enable fwupd-refresh.timer
# Passim, fwupd's cache for the computers of the same network, listens on
# every network the computer joins (port 27500, announced over mDNS) once
# fwupd has started it. The firmware lists still come from the LVFS.
systemctl mask passim.service
# Asks one of the Internet's root servers each day for the key that a DNS
# server of our own would check answers with. There is none here
systemctl disable unbound-anchor.timer

# podman.socket: rootless Docker-compatible API, used by the docker CLI through
# the "podman" context (user-setup hook 30-docker-podman.sh)
systemctl --global enable \
    podman-auto-update.timer \
    podman.socket \
    ublue-user-setup.service

# Speech for the screen reader (Orca): Fedora's presets do not enable
# speech-dispatcher's socket yet (rhbz#2284507, change pending in
# redhat-systemd-presets), so Orca can come up silent. Aurora enables it too.
# Goes once Fedora's presets enable it.
systemctl --global enable speech-dispatcher.socket

# AppImages added with Gear Lever update by themselves once a day, like the
# system and flatpaks (and stop when `ujust toggle-updates` turns uupd off)
systemctl --global enable sterenn-appimage-update.timer

# Files trashed more than 30 days ago go, and a notification warns when the
# disk is almost full (Control Center turns both off)
systemctl --global enable sterenn-housekeeping.timer

# A parent's session tells at once when a copy of the family backup found
# its drive full
systemctl --global enable sterenn-backup-notice.path

# Downloads: each account's engine starts when its window or a browser
# connects, and at sign-in only when a download is still to come. Each
# browser reaches it through its relay and its socket (src/downloads_gate.rs,
# the same ids as src/downloads_browser_list.rs).
DOWNLOADS_BROWSERS=(org.mozilla.firefox com.google.Chrome com.brave.Browser
    org.chromium.Chromium com.microsoft.Edge com.vivaldi.Vivaldi app.zen_browser.zen
    io.gitlab.librewolf-community net.waterfox.waterfox one.ablaze.floorp)
systemctl --global enable sterenn-downloads.socket sterenn-downloads-resume.service \
    sterenn-downloads-browsers.service
for browser in "${DOWNLOADS_BROWSERS[@]}"; do
    systemctl --global enable "sterenn-downloads-browser@${browser}.socket"
done
# Its video tool, fetched by a system service the first time someone saves
# the video of a web page (src/downloads_tool.rs)
systemctl enable sterenn-video-tool.socket
# Its torrents: the gate that starts an account's torrent service when its
# engine asks (src/downloads_torrent_gate.rs). Fedora's own service for
# Transmission, with its web interface, can never start.
systemctl enable sterenn-torrent-gate.socket
systemctl mask transmission-daemon.service

# A Games folder in each home, in the user's language, like Documents or
# Projects (/usr/libexec/sterenn-games-folder)
systemctl --global enable sterenn-games-folder.service

# OpenTabletDriver's daemon in every session, once Control Center or `ujust
# install-opentabletdriver` installed it for everyone (it starts nothing
# before)
systemctl --global enable sterenn-opentabletdriver.service

# A notification says which app closed when the computer ran out of memory,
# when a USB stick can be unplugged, and that a note arrived on the family
# board. What is saved to a stick is written within seconds (sterenn-tools
# --session-watch, run under its own name so that a process list does not
# show Control Center as always open)
ln -sf sterenn-tools /usr/libexec/sterenn-session-watch
systemctl --global enable sterenn-session-watch.service
# The notifications whose words the other accounts must not read
ln -sf sterenn-tools /usr/libexec/sterenn-notify

# The Family folder in Files' sidebar once the computer has two accounts,
# and its files kept writable by the family (/usr/libexec/sterenn-family-folder)
systemctl --global enable sterenn-family-folder-session.service

# Input Remapper's udev rule starts a program for each keyboard, mouse or
# button that appears, to ask its service for the keys to change. During the
# start the service is not there yet: a dozen programs then failed, when
# everything else starts. The login asks for all the devices by itself
# (/etc/xdg/autostart/input-remapper-autoload.desktop).
sed -i 's|, RUN+=|, TEST=="/sys/fs/cgroup/system.slice/input-remapper.service", RUN+=|' \
    /usr/lib/udev/rules.d/99-input-remapper.rules

# The passwords of an account that comes from a system where oo7 keeps them
# (/usr/libexec/sterenn-keyring-import)
systemctl --global enable sterenn-keyring-import.service

# LocalSend (a first-boot app, the tour's "Send without a cable") finds
# phones on the same network and receives their files on port 53317, which
# the default zone (public) closes. The port only answers while LocalSend is
# open, and LocalSend asks before it accepts files. Our service definition,
# unless firewalld ships its own. Computers keep the copy that they have in
# /etc (tmpfiles.d/sterenn-firewall.conf): a new port must reach it too.
if [[ ! -e /usr/lib/firewalld/services/localsend.xml ]]; then
    install -m 0644 /usr/share/sterenn/firewalld/localsend.xml /usr/lib/firewalld/services/localsend.xml
fi
firewall-offline-cmd --zone=public --add-service=localsend
# KDE Connect (Control Center > Your phone) finds Android phones and talks
# to them on ports 1714-1764, also closed by the public zone. They only
# answer while its daemon runs: from login for an account that linked a
# phone, or while Your phone looks for one. A phone gets linked only once
# both screens showed the same code.
firewall-offline-cmd --zone=public --add-service=kdeconnect
sed -i 's@^Exec=.*@Exec=/usr/libexec/sterenn-phone-daemon@' \
    /etc/xdg/autostart/org.kde.kdeconnect.daemon.desktop
sed -i 's@^Exec=.*@Exec=/usr/libexec/sterenn-phone-daemon --activated@' \
    /usr/share/dbus-1/services/org.kde.kdeconnect.service
# Its own launchers stay out of the App Library: Your phone links the phone
# and opens KDE Connect for its other options. Still there for links that
# open them (kdeconnect://, Share).
for app in app daemon handler nonplasma sms; do
    sed -i -e '/^NoDisplay=/d' -e 's@^\[Desktop Entry\]$@[Desktop Entry]\nNoDisplay=true@' \
        "/usr/share/applications/org.kde.kdeconnect.${app}.desktop"
done
# No remote login from whatever network the computer is on (a café's
# Wi-Fi): sshd is off, and if someone turns it on, it only answers in a zone
# chosen for it (firewalld's "home" zone has ssh).
firewall-offline-cmd --zone=public --remove-service-from-zone=ssh

# No systemd-gpt-auto-generator: it turns on every swap partition of the disk
# it starts from, another system's included. Nothing that it does is needed:
# bootc sets root= on the kernel command line, bootupd mounts the EFI system
# partition itself, and there is no /home or /srv partition to discover. And
# where /boot is a directory (bootc install to-disk, disk images), it puts an
# automount over it, which made ostree before 2026.7 drop the update that
# waited for the restart (bootc-dev/bootc#2402).
mkdir -p /etc/systemd/system-generators
ln -sf /dev/null /etc/systemd/system-generators/systemd-gpt-auto-generator

# Flathub and the COSMIC flatpak repository (COSMIC applets and apps from
# System76) instead of the Fedora flatpak remote, both shown in COSMIC Store.
# Files in /usr/share/flatpak/remotes.d are added by flatpak itself the first
# time it opens the system installation, on a system already installed
# too. The remotes are also added now for new installs.
mkdir -p /usr/share/flatpak/remotes.d
curl --fail --retry 5 --retry-delay 10 --retry-all-errors -sSL -o /usr/share/flatpak/remotes.d/flathub.flatpakrepo \
    https://dl.flathub.org/repo/flathub.flatpakrepo
curl --fail --retry 5 --retry-delay 10 --retry-all-errors -sSL -o /usr/share/flatpak/remotes.d/cosmic.flatpakrepo \
    https://apt.pop-os.org/cosmic/cosmic.flatpakrepo
for remote in flathub cosmic; do
    flatpak remote-add --system --if-not-exists "${remote}" \
        "/usr/share/flatpak/remotes.d/${remote}.flatpakrepo"
done
# NVIDIA's repository for GeForce NOW (not on Flathub): kept aside, Sterenn
# OS Tools adds it only with the app (flatpaks.rs)
install -d /usr/share/sterenn/flatpak
curl --fail --retry 5 --retry-delay 10 --retry-all-errors -sSL -o /usr/share/sterenn/flatpak/geforcenow.flatpakrepo \
    https://international.download.nvidia.com/GFNLinux/flatpak/geforcenow.flatpakrepo
systemctl disable flatpak-add-fedora-repos.service || true
rm -f /usr/lib/systemd/system/flatpak-add-fedora-repos.service

# The app catalog of these remotes (appstream data), which COSMIC Store lists:
# downloaded at the first boot before the first-boot apps, then refreshed 2
# minutes after each boot (not on metered connections). Its preset is not enough:
# without this line, COSMIC Store has no catalog after the first boot.
systemctl enable \
    sterenn-flatpak-catalog.service \
    flatpak-appstream-refresh.timer

# Hide a few useless menu entries
for app in fish htop nvtop; do
    if [[ -f "/usr/share/applications/${app}.desktop" ]]; then
        sed -i 's@\[Desktop Entry\]@[Desktop Entry]\nHidden=true@g' "/usr/share/applications/${app}.desktop"
    fi
done

# The presets say of each unit what this image does, also where Fedora's or a
# package's say something else (Homebrew's timers: uupd updates Homebrew)
for manager in system global; do
    systemctl "--${manager}" list-unit-files --no-legend --no-pager \
        | awk '$2 ~ /^(enabled|disabled)$/ && $2 != $3 { sub(/d$/, "", $2); print $2, $1 }' \
        > "/usr/lib/systemd/${manager/global/user}-preset/00-sterenn.preset"
done
# (a template has no state of its own: the sockets of Downloads, by browser)
echo "enable sterenn-downloads-browser@.socket ${DOWNLOADS_BROWSERS[*]}" \
    >> /usr/lib/systemd/user-preset/00-sterenn.preset
