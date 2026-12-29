#!/usr/bin/bash
# From projectbluefin/common, changed (build_files/copied-files.txt)
#
# Framework computers: the sound of the Framework Desktop, in each account,
# then Framework's own tool and wallpapers, from Universal Blue's Homebrew tap.

source /usr/lib/ublue/setup-services/libsetup.sh

set -euo pipefail

BREW=/home/linuxbrew/.linuxbrew
OEM=/usr/share/ublue-os/oem/Framework
dmi() { cat "/sys/devices/virtual/dmi/id/$1" 2>/dev/null || true; }

[[ "$(dmi chassis_vendor)" == Framework ]] || exit 0

if [[ "$(dmi product_name)" == "Framework Desktop" ]]; then
    install -D -m 0644 -t "${HOME}/.config/wireplumber/wireplumber.conf.d" "${OEM}/51-framework-desktop.conf"
fi

# Homebrew belongs to one account, which installs for all of them
[[ -w "${BREW}" && -x "${BREW}/bin/brew" ]] || exit 0
version-script-check oem-Framework user 2 || exit 0
eval "$("${BREW}/bin/brew" shellenv)"
brew bundle --file="${OEM}/packages.Brewfile"
version-script-commit oem-Framework user 2
