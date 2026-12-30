#!/usr/bin/bash
# From Fedora's bootable image, which is made for servers, to the base of a
# desktop computer: hardware support, printing, sound, video, networks, fonts
# and languages, then without the server tools. The later steps put COSMIC
# and Sterenn OS on top.
set -euox pipefail

# Python's compiled files that the making of Fedora's image wrote again, the
# only programs in it that verify-base.py cannot check: out before anything
# runs Python, then the ones of the packages
readarray -t compiled < <(find /usr/lib64/python3.* /usr/share/crypto-policies/python -name '*.pyc')
readarray -t python < <(rpm -qf --qf '%{NAME}\n' "${compiled[@]}" | sort -u)
rm -f "${compiled[@]}"
dnf5 -y reinstall "${python[@]}"

# Server and cloud tools: a disk unlocked by a server on the network, crash
# dumps, cloud providers, company directories (adcli and SSSD's own part stay,
# for the network accounts of 30-packages.sh), a firewall next to firewalld
server=(
    NetworkManager-cloud-setup
    NetworkManager-tui
    WALinuxAgent-udev
    chunkah
    clevis
    clevis-dracut
    clevis-luks
    clevis-pin-tpm2
    clevis-systemd
    cloud-utils-growpart
    console-login-helper-messages
    console-login-helper-messages-issuegen
    console-login-helper-messages-profile
    dracut-network
    dracut-squash
    iproute-tc
    iptables-services
    iptables-utils
    irqbalance
    jose
    kdump-utils
    kexec-tools
    libipa_hbac
    libjose
    libluksmeta
    luksmeta
    makedumpfile
    newt
    polkit-pkla-compat
    python3-rpm
    sg3_utils
    sg3_utils-libs
    socat
    sssd-ad
    sssd-common-pac
    sssd-ipa
    sssd-krb5
    sssd-ldap
    stalld
    wcurl
)
# (of the processors that QEMU imitates for containers, ARM's stays)
readarray -t server < <(rpm -qa --qf '%{NAME}\n' "${server[@]}" 'qemu-user-static*' \
    | grep -vx qemu-user-static-aarch64)
# (rpm refuses when another package needs one of them, dnf would take it away)
rpm --erase "${server[@]}"
# What the image adds outside its packages for servers: a root partition that
# grows, restarts for updates at any time (uupd and sterenn-tools update a
# Sterenn OS computer), FIPS and Clevis in the initramfs, and the tool and
# the notes that build the image
rm -rf /usr/lib/systemd/system/local-fs.target.wants/bootc-generic-growpart.service \
    /usr/lib/systemd/system/bootc-generic-growpart.service \
    /usr/libexec/bootc-generic-growpart \
    /usr/lib/systemd/system-preset/86-bootc-standard.preset \
    /usr/lib/dracut/dracut.conf.d/30-bootc-standard.conf \
    /usr/lib/dracut/dracut.conf.d/50-bootc-clevis.conf \
    /usr/lib/tmpfiles.d/konflux-buildinfo-contentsets.conf \
    /usr/libexec/bootc-base-imagectl /usr/share/doc/bootc-base-imagectl

# The numbers of the system accounts, before any package asks for one. An
# installed computer keeps its own /etc/passwd and /etc/group, and gets these
# two files with every update: a number that changed here would give the files
# of one service to another one. 99-tests.sh checks them.
install -m 0644 /ctx/build_files/system-ids/passwd /usr/lib/passwd
install -m 0644 /ctx/build_files/system-ids/group /usr/lib/group
# These are for the accounts that live in /etc, where usermod can add members
sed -i -n -E '/^(root|wheel):/p' /etc/group /etc/gshadow
systemd-sysusers /ctx/build_files/system-ids/etc.conf
if [[ "${IMAGE_NAME}" == *-nvidia ]]; then
    systemd-sysusers /ctx/build_files/system-ids/etc-nvidia.conf
fi

# People and third-party programs install in /opt and /usr/local, which have to
# stay writable
rmdir /opt
ln -s var/opt /opt
# (empty folders, that systemd-tmpfiles makes in /var)
find /usr/local -depth -type d -empty -delete
ln -sT ../var/usrlocal /usr/local
# The certificates that programs trust, from the package's
update-ca-trust
# Rights of folders that Fedora's image lost: rules of polkit for its service
# alone, parts of the SSH server and of the firewall for root alone
chown root:polkitd /etc/polkit-1/rules.d
chmod 0750 /etc/polkit-1/rules.d
chmod 0700 /etc/grub.d /etc/nftables /etc/nftables/osf /etc/ssh/sshd_config.d
chmod 0755 /var/lib
# Fedora's copy of its own packages for `rpm-ostree compose`, twice the image
rm -rf /sysroot/ostree

# Cisco alone may give its openh264. Without its repository, dnf takes Fedora's
# stand-in, noopenh264: ffmpeg has its own encoder and decoder
sed -i 's/^enabled=1$/enabled=0/' /usr/share/dnf5/repos.d/fedora-cisco-openh264.repo
# Video formats (H.264, H.265, AAC...) and the graphics drivers that decode
# them, which Fedora leaves out for patent reasons: negativo17.org builds them.
# A lower number goes first: its packages win over Fedora's of the same name.
dnf5 -y install dnf5-plugins # (config-manager)
dnf5 config-manager addrepo --from-repofile=https://negativo17.org/repos/fedora-multimedia.repo \
    --save-filename=negativo17-fedora-multimedia.repo
# GStreamer's plugins stay Fedora's: its libav one brings these formats. Out
# of reach, dnf would take Fedora's packages without a word (90-cleanup.sh ends
# both).
dnf5 config-manager setopt fedora-multimedia.enabled=1 fedora-multimedia.priority=90 \
    'fedora-multimedia.excludepkgs=gstreamer1*,openh264' fedora-multimedia.skip_if_unavailable=False

packages=(
    # Presets and rights of Fedora's desktops of this kind
    fedora-release-ostree-desktop
    # Fedora's previous versions of a package (06-kernel.sh, and to go back to
    # one with rpm-ostree)
    fedora-repos-archive
)
# Hardware: firmware, processors, disks, devices, security keys
packages+=(
    alsa-firmware
    alsa-sof-firmware
    b43-fwcutter
    b43-openfwwf
    brltty
    compsize
    fwupd
    grub2-efi-ia32 # (firmware of 32 bits on a processor of 64)
    grub2-tools-extra
    hfsplus-tools
    intel-lpmd
    intel-vsc-firmware
    iwlegacy-firmware
    iwlwifi-dvm-firmware
    iwlwifi-mvm-firmware
    libertas-firmware
    libimobiledevice-utils
    libratbag-ratbagd
    lshw
    mcelog
    openrgb-udev-rules
    opensc
    pam-u2f
    pam_yubico
    pamu2fcfg
    pciutils
    prefixdevname
    shim-ia32
    smartmontools
    solaar-udev
    squashfs-tools
    thermald
    usb_modeswitch
    usbmuxd
    usbutils
    yubikey-manager
)
# Sterenn OS in a virtual machine
packages+=(
    hyperv-daemons
    open-vm-tools-desktop
    qemu-guest-agent
    spice-vdagent
    spice-webdavd
    virtualbox-guest-additions
)
# Networks
packages+=(
    NetworkManager-adsl
    NetworkManager-bluetooth
    NetworkManager-config-connectivity-fedora
    NetworkManager-ppp
    NetworkManager-wifi
    NetworkManager-wwan
    cifs-utils
    cyrus-sasl-plain
    dnsmasq
    firewalld
    iptstate
    mobile-broadband-provider-info
    mtr
    net-tools
    nss-mdns
    pam_afs_session
    realmd
    samba-client
    sssd-kcm
    tcpdump
    traceroute
    wget2-wget
    whois
    wireguard-tools
    wpa_supplicant
)
# Printing
packages+=(
    bluez-cups
    c2esp
    cups
    cups-browsed
    cups-filters
    dymo-cups-drivers
    gutenprint
    gutenprint-cups
    hplip
    mpage
    paps
    printer-driver-brlaser
    ptouch-driver
    splix
    system-config-printer-udev
)
# Sound, video, cameras and graphics
packages+=(
    alsa-ucm
    alsa-utils
    colord
    ffmpeg
    ffmpeg-libs
    ffmpegthumbnailer
    gamemode
    gstreamer1-plugin-dav1d
    gstreamer1-plugin-libav
    gstreamer1-plugins-bad-free
    gstreamer1-plugins-good
    gstreamer1-plugins-ugly-free
    intel-mediasdk
    intel-vaapi-driver
    intel-vpl-gpu-rt
    libavcodec
    libcamera
    libcamera-gstreamer
    libcamera-ipa
    libcamera-tools
    libfdk-aac
    libglvnd-gles
    libheif
    libva-intel-media-driver
    libva-utils
    mesa-dri-drivers
    mesa-vulkan-drivers
    pipewire-alsa
    pipewire-config-raop
    pipewire-gstreamer
    pipewire-libs-extra
    pipewire-plugin-libcamera
    pipewire-pulseaudio
    pipewire-utils
    wireplumber
    xhost
    xorg-x11-server-Xwayland
    xorg-x11-xauth
)
# Languages: fonts, keyboards, spelling, speech
packages+=(
    default-fonts-cjk-mono
    default-fonts-cjk-sans
    default-fonts-cjk-serif
    default-fonts-core-emoji
    default-fonts-core-math
    default-fonts-core-mono
    default-fonts-core-sans
    default-fonts-core-serif
    default-fonts-other-mono
    default-fonts-other-sans
    default-fonts-other-serif
    glibc-all-langpacks
    google-noto-sans-balinese-fonts
    google-noto-sans-egyptian-hieroglyphs-fonts
    google-noto-sans-javanese-fonts
    google-noto-sans-sundanese-fonts
    hunspell
    ibus-anthy
    ibus-chewing
    ibus-gtk3
    ibus-gtk4
    ibus-hangul
    ibus-libpinyin
    ibus-m17n
    ibus-typing-booster
    langpacks-en
    orca
    speech-dispatcher
    speech-dispatcher-utils
    words
)
# The session, its apps and its start
packages+=(
    at-spi2-atk
    at-spi2-core
    flatpak
    flatpak-spawn
    fuse # (AppImages)
    generic-logos # (or Fedora's own come, licensed for Fedora's images alone)
    kmscon-freetype
    plymouth
    plymouth-system-theme
    systemd-oomd-defaults
    uresourced
    xdg-desktop-portal
    xdg-desktop-portal-gtk
    zram-generator-defaults
)
# Command line and containers
packages+=(
    audit
    bc
    default-editor
    distrobox
    fpaste
    fzf
    git-core
    git-core-doc
    htop
    lrzsz
    man-pages
    nvtop
    passwdqc
    pinfo
    policycoreutils-python-utils
    rootfiles
    symlinks
    systemd-container
    time
    toolbox
    tree
    vim-enhanced
    which
    zip
)
# (PackageKit: updates go through bootc)
dnf5 -y install --exclude=PackageKit-glib,qt5-qtbase,qemu-common "${packages[@]}"
# The license that the package of libxavs leaves out, which ffmpeg has too
install -Dpm 0644 -t /usr/share/licenses/libxavs /usr/share/licenses/ffmpeg-libs/COPYING.GPLv2

# The image for servers left out the part of GRUB that counts the starts that
# went well, which hides the boot menu (12_sterenn-menu-auto-hide.cfg)
dnf5 -y distro-sync 'grub2*'
dnf5 -y reinstall grub2-tools

# The services as Fedora's presets have them, without what the image for
# servers and the packages above turned on in between
rm -rf /etc/systemd/system/*.wants /etc/systemd/system/*.requires
systemctl preset-all
systemctl --global preset-all

# They change an account's shell without a check that it starts: one of
# Homebrew's keeps its person out of the computer once Homebrew is gone
rm -f /usr/bin/chsh /usr/bin/lchsh
# Programs of Homebrew run with sudo too, after the system's own
sed -i -E 's|^(Defaults +secure_path = .*)$|\1:/home/linuxbrew/.linuxbrew/bin|' /etc/sudoers
visudo --check --quiet
grep -q '^Defaults *secure_path = .*:/home/linuxbrew/.linuxbrew/bin$' /etc/sudoers

# What the base starts and gives rights to, for 99-tests.sh
mkdir -p /tmp/image-state
/ctx/build_files/image-state.sh > /tmp/image-state/base
