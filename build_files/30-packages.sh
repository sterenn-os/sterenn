#!/usr/bin/bash
# What Sterenn OS adds to its base (02-desktop-base.sh) and to COSMIC.
# Left out: krb5-workstation and davfs2, whose setuid-root programs (ksu,
# mount.davfs) serve company Kerberos logins and WebDAV mounts in fstab. COSMIC
# Files reaches WebDAV shares through gvfs.
set -euox pipefail

FEDORA_PACKAGES=(
    adcli
    adwaita-fonts-all
    autofs
    bash-color-prompt
    bcache-tools
    borgbackup
    containerd
    cryfs
    ddcutil
    evtest
    fastfetch
    firewall-config
    fish
    foo2zjs
    fuse-encfs
    fuse-libs  # libfuse.so.2: runs AppImages (Gear Lever)
    gcc
    gcc-c++
    git-credential-libsecret
    glow
    gnupg2-scdaemon
    gum
    ibus-mozc
    ifuse
    igt-gpu-tools
    input-remapper
    iwd
    jetbrains-mono-fonts-all
    just
    libappindicator-gtk3
    libayatana-appindicator-gtk3
    libimobiledevice
    libxcrypt-compat
    lm_sensors
    make
    mesa-libGLU
    mokutil  # ujust enroll-secure-boot-key (Secure Boot keys)
    mozc
    oddjob-mkhomedir
    opendyslexic-fonts
    openssh-askpass
    openssl
    powerstat
    powertop
    pulseaudio-utils
    python3-pip
    python3-pygit2
    rclone
    restic
    rsync
    samba
    samba-dcerpc
    samba-ldb-ldap-modules
    samba-winbind-clients
    samba-winbind-modules
    setools-console
    sssd-nfs-idmap
    switcheroo-control
    tmux
    usbip
    waypipe
    wl-clipboard
    xdg-terminal-exec
    xprop
    zenity
    zsh
)
dnf5 -y install "${FEDORA_PACKAGES[@]}"

# Everyday pieces of Fedora Workstation. Codecs, CUPS, SANE, Liberation and
# the default Fedora fonts already come with the base and the COSMIC group,
# and so do the Gutenprint (older Canon, Epson...), Brother label printer
# (ptouch-driver) and USB scanner (sane-backends-drivers-scanners) drivers.
# 99-tests.sh checks them. Most recent printers and scanners need no driver
# (IPP Everywhere, eSCL). Fedora has no Epson ESC/P-R driver package.
EVERYDAY_PACKAGES=(
    # Printing: rootless printer setup through polkit (system-config-printer),
    # and the PPD drivers Fedora Workstation ships for older printers
    cups-pk-helper
    foomatic
    foomatic-db-ppds
    # Fonts metric-compatible with Calibri and Cambria, so Office documents
    # keep their layout (Liberation already covers Arial, Times and Courier)
    google-carlito-fonts
    google-crosextra-caladea-fonts
    # Disks: format USB drives, partitions, disk images, SMART data.
    # COSMIC has no disk tool and GNOME Disks is not on Flathub.
    gnome-disk-utility
    # PDF and e-book previews in COSMIC Files (videos already have
    # ffmpegthumbnailer)
    papers-thumbnailer
    gnome-epub-thumbnailer
    # Extracts the Microsoft core fonts for `ujust install-microsoft-fonts`
    cabextract
    # Backups (Déjà Dup) as a package, not the Flatpak: its automatic backups
    # need its monitor running in the session. The package starts it at login
    # (/etc/xdg/autostart). The Flatpak asks the Background portal for that,
    # and COSMIC has none yet (pop-os/xdg-desktop-portal-cosmic#49), so they
    # never ran. Going back to the Flatpak once COSMIC has it means moving the
    # settings too (dconf /org/gnome/deja-dup/ -> the Flatpak's keyfile).
    deja-dup
    # The family backup (Control Center > Protect your files) copies with
    # restic (above). Fusermount3 opens one of its copies in Files (restic
    # mount)
    fuse3
    # Phones and cameras plugged in, in COSMIC Files: Android (MTP), iPhone
    # and iPad (AFC, through usbmuxd and libimobiledevice above) and cameras
    # (PTP, also an iPhone's photos)
    gvfs-mtp
    gvfs-afc
    gvfs-gphoto2
    # An Android phone over Wi-Fi (Control Center > Your phone): its
    # photos, files both ways, its notifications. Its daemon only runs for an
    # account that linked a phone (50-services.sh)
    kde-connect
)
dnf5 -y install "${EVERYDAY_PACKAGES[@]}"

# Torrents in Downloads: Transmission's daemon, only ever run by
# sterenn-torrent@.service, for the account whose engine asked
# (docs/architecture.md, "Downloads"). Nobody may run it by hand: only its
# group, which that unit alone gives (sysusers.d/sterenn-torrent.conf, a
# fixed id, as the file's group is set here). Its own service stays off
# (50-services.sh).
dnf5 -y install transmission-daemon
chgrp 60600 /usr/bin/transmission-daemon
chmod 0750 /usr/bin/transmission-daemon

# Tailscale (official Tailscale repo, disabled after use)
dnf5 config-manager addrepo --from-repofile=https://pkgs.tailscale.com/stable/fedora/tailscale.repo
dnf5 config-manager setopt tailscale-stable.enabled=0
dnf5 -y install --enablerepo=tailscale-stable tailscale

# uupd (Universal Blue's update tool), built from its source at a pinned
# release in Containerfile.helpers, "uupd" stage (see build_files/uupd/build.sh),
# rather than from the ublue-os/packages COPR: the build does not depend on
# the COPR servers being up. Its units are enabled in 50-services.sh.
cp -a /ctx/uupd/. /

# uwelcome (the terminal's welcome banner), built the same way in the "uwelcome"
# stage
cp -a /ctx/uwelcome/. /

# Nerd Font symbols (icons of fastfetch and Starship), the official
# "Symbols Only" release (updated by Renovate) checked against the SHA-256
# list published with that release, rather than from the che/nerd-fonts COPR.
# Downloads retry on any error: GitHub release downloads sometimes answer 618
NERD_FONTS_REPO="https://github.com/ryanoasis/nerd-fonts"
NERD_FONTS_VERSION="v3.5.1"
NERD_FONTS_ASSET="NerdFontsSymbolsOnly.tar.xz"
NERD_FONTS_URL="${NERD_FONTS_REPO}/releases/download/${NERD_FONTS_VERSION}"
curl -fsSL --retry 5 --retry-delay 10 --retry-all-errors -o "/tmp/${NERD_FONTS_ASSET}" "${NERD_FONTS_URL}/${NERD_FONTS_ASSET}"
curl -fsSL --retry 5 --retry-delay 10 --retry-all-errors -o /tmp/nerd-fonts.sha256 "${NERD_FONTS_URL}/SHA-256.txt"
(cd /tmp && grep -E "  ${NERD_FONTS_ASSET}\$" nerd-fonts.sha256 | sha256sum -c -)
mkdir -p /tmp/nerd-fonts
tar -xJf "/tmp/${NERD_FONTS_ASSET}" -C /tmp/nerd-fonts
install -Dpm 0644 -t /usr/share/fonts/nerd-fonts-symbols \
    /tmp/nerd-fonts/SymbolsNerdFont-Regular.ttf /tmp/nerd-fonts/SymbolsNerdFontMono-Regular.ttf
install -Dpm 0644 -t /usr/share/licenses/nerd-fonts-symbols /tmp/nerd-fonts/LICENSE
# Fonts only: the release's fontconfig rule (10-nerd-font-symbols.conf) is
# left out, as it puts the symbols font first for "monospace", which some
# apps would then pick as their whole font. Fontconfig already falls back to
# it for the symbols other fonts lack.
rm -rf "/tmp/${NERD_FONTS_ASSET}" /tmp/nerd-fonts.sha256 /tmp/nerd-fonts

# Starship (shell prompt), official binary of a pinned release (updated by
# Renovate), checked against the SHA-256 published with that release
STARSHIP_REPO="https://github.com/starship/starship"
STARSHIP_VERSION="v1.28.1"
STARSHIP_ASSET="starship-x86_64-unknown-linux-gnu.tar.gz"
STARSHIP_URL="${STARSHIP_REPO}/releases/download/${STARSHIP_VERSION}/${STARSHIP_ASSET}"
curl -fsSL --retry 5 --retry-delay 10 --retry-all-errors -o "/tmp/${STARSHIP_ASSET}" "${STARSHIP_URL}"
curl -fsSL --retry 5 --retry-delay 10 --retry-all-errors -o "/tmp/${STARSHIP_ASSET}.sha256" "${STARSHIP_URL}.sha256"
echo "$(tr -d '[:space:]' <"/tmp/${STARSHIP_ASSET}.sha256")  /tmp/${STARSHIP_ASSET}" | sha256sum -c -
tar -xzf "/tmp/${STARSHIP_ASSET}" -C /tmp starship
install -m 0755 /tmp/starship /usr/bin/starship
# Its license, from the same release (the archive holds the binary only)
curl -fsSL --retry 5 --retry-delay 10 --retry-all-errors -o /tmp/starship-LICENSE \
    "https://raw.githubusercontent.com/starship/starship/${STARSHIP_VERSION}/LICENSE"
install -Dpm 0644 /tmp/starship-LICENSE /usr/share/licenses/starship/LICENSE
rm -f "/tmp/${STARSHIP_ASSET}" "/tmp/${STARSHIP_ASSET}.sha256" /tmp/starship /tmp/starship-LICENSE
starship --version | grep -Fx "starship ${STARSHIP_VERSION#v}"

# 7-Zip, the official build (updated by Renovate), for the .7z and .rar
# archives Files extracts (sterenn-tools --extract, in a sandbox). Fedora's
# 7zip package cannot read RAR: the official one can, under the unRAR
# license restriction (License.txt). Not on PATH: Files' helper is its only
# user. The release publishes no checksum list: the SHA-256 is the one of
# the archive checked when the version changed, so a new version (Renovate)
# needs its new SHA-256 here too.
SEVEN_ZIP_REPO="https://github.com/ip7z/7zip"
SEVEN_ZIP_VERSION="26.06"
SEVEN_ZIP_SHA256="2b539cf067b2ad48e1baa5093dbaa8818b73542d1222a0ffde9dc5f2922ea62e"
SEVEN_ZIP_ASSET="7z${SEVEN_ZIP_VERSION//./}-linux-x64.tar.xz"
curl -fsSL --retry 5 --retry-delay 10 --retry-all-errors -o "/tmp/${SEVEN_ZIP_ASSET}" \
    "${SEVEN_ZIP_REPO}/releases/download/${SEVEN_ZIP_VERSION}/${SEVEN_ZIP_ASSET}"
echo "${SEVEN_ZIP_SHA256}  /tmp/${SEVEN_ZIP_ASSET}" | sha256sum -c -
mkdir -p /tmp/7zip
tar -xJf "/tmp/${SEVEN_ZIP_ASSET}" -C /tmp/7zip 7zz License.txt readme.txt
install -Dm 0755 /tmp/7zip/7zz /usr/libexec/sterenn-7zip/7zz
install -Dpm 0644 -t /usr/share/licenses/sterenn-7zip /tmp/7zip/License.txt /tmp/7zip/readme.txt
# (License.txt names the GNU LGPL 2.1 without its text: glibc's copy of it)
install -pm 0644 /usr/share/licenses/glibc/COPYING.LIB /usr/share/licenses/sterenn-7zip/COPYING.LIB
rm -rf "/tmp/${SEVEN_ZIP_ASSET}" /tmp/7zip
/usr/libexec/sterenn-7zip/7zz | grep -F "7-Zip (z) ${SEVEN_ZIP_VERSION} "

# The commands that Homebrew has, for the terminal's message about a missing one
# (sterenn-command-not-found): Homebrew's list of the day
curl -fsSL --compressed --retry 5 --retry-delay 10 --retry-all-errors -o /tmp/homebrew-formulas.json \
    https://formulae.brew.sh/api/formula.json
python3 -I /ctx/build_files/homebrew_commands.py < /tmp/homebrew-formulas.json \
    > /usr/share/sterenn/homebrew-commands.txt
rm /tmp/homebrew-formulas.json

# Removed packages (Firefox comes as a flatpak)
EXCLUDED_PACKAGES=(
    fedora-bookmarks
    fedora-chromium-config
    firefox
    firefox-langpacks
    podman-docker
)
readarray -t INSTALLED < <(rpm -qa --qf '%{NAME}\n' "${EXCLUDED_PACKAGES[@]}")
if [[ "${#INSTALLED[@]}" -gt 0 ]]; then
    dnf5 -y remove "${INSTALLED[@]}"
fi
