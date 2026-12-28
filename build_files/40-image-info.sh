#!/usr/bin/bash
# Image identity: image-info.json (used by ujust, uupd...) and os-release.
set -euox pipefail

IMAGE_PRETTY_NAME="Sterenn OS"
# One repository for all the images (sterenn-nvidia included)
HOME_URL="https://github.com/${IMAGE_VENDOR}/sterenn"
GUIDE_URL="https://sterenn-os.org/docs/"
VERSION="${VERSION:-${FEDORA_MAJOR_VERSION}.$(date +%Y%m%d)}"
# The version as people read it: F (Fedora) before the release number, so
# that it does not read as a string of digits: F45.20261130.1. The machine
# identifiers keep the number alone:
# IMAGE_VERSION (lower case only, as os-release asks), the image tags and
# its version label (bootc status, rpm-ostree status, the CI's comparisons).
# Control Center and the boot menu (versions.rs, shown_version), the bug
# report's details (sterenn-system-info) and the release notes
# (release-notes.yml) add the same F.
SHOWN_VERSION="F${VERSION}"
# The name of the image's Fedora release (build_files/release-names): Sterenn
# OS Polaris, then the version: Polaris (F45.20261130.1)
RELEASE_NAME="$(awk -v fedora="${FEDORA_MAJOR_VERSION}" '$1 == fedora { print $2 }' /ctx/build_files/release-names)"
[[ -n "${RELEASE_NAME}" ]] || { echo "No release name for Fedora ${FEDORA_MAJOR_VERSION} in build_files/release-names" >&2; exit 1; }

# The image is verified with cosign.pub (see 10-system-files.sh). Without it,
# bootc cannot verify the signature and the image is referenced as "unverified".
if [[ -f /etc/pki/containers/sterenn.pub ]]; then
    IMAGE_REF="ostree-image-signed:docker://ghcr.io/${IMAGE_VENDOR}/${IMAGE_NAME}"
else
    IMAGE_REF="ostree-unverified-registry:ghcr.io/${IMAGE_VENDOR}/${IMAGE_NAME}"
fi

# "nvidia-open" for the NVIDIA image (read by ujust recipes)
IMAGE_FLAVOR="main"
if [[ "${IMAGE_NAME}" == *-nvidia ]]; then
    IMAGE_FLAVOR="nvidia-open"
fi

mkdir -p /usr/share/ublue-os
cat > /usr/share/ublue-os/image-info.json <<JSON
{
  "image-name": "${IMAGE_NAME}",
  "image-flavor": "${IMAGE_FLAVOR}",
  "image-vendor": "${IMAGE_VENDOR}",
  "image-ref": "${IMAGE_REF}",
  "image-tag": "${UBLUE_IMAGE_TAG}",
  "base-image-name": "base",
  "fedora-version": "${FEDORA_MAJOR_VERSION}"
}
JSON

# Keep ID=fedora (avoids EFI/GRUB path issues), only change the displayed name.
sed -i "s|^NAME=.*|NAME=\"${IMAGE_PRETTY_NAME}\"|" /usr/lib/os-release
# PRETTY_NAME: COSMIC Settings (About), fastfetch, the boot menu's entries
# until boot_names.rs names them.
# VERSION: the live session's readiness report (tour). VERSION_CODENAME:
# Control Center (What's inside)
sed -i "s|^PRETTY_NAME=.*|PRETTY_NAME=\"${IMAGE_PRETTY_NAME} ${RELEASE_NAME} (${SHOWN_VERSION})\"|" /usr/lib/os-release
sed -i "/^VERSION=/d; /^VERSION_CODENAME=/d" /usr/lib/os-release
echo "VERSION=\"${RELEASE_NAME} (${SHOWN_VERSION})\"" >> /usr/lib/os-release
echo "VERSION_CODENAME=${RELEASE_NAME,,}" >> /usr/lib/os-release
# Fedora's base os-release has no VARIANT_ID line to replace: add it. The
# live ISO's installer finds its Sterenn OS profile with it.
sed -i "/^VARIANT_ID=/d" /usr/lib/os-release
echo "VARIANT_ID=${IMAGE_NAME}" >> /usr/lib/os-release
sed -i "s|^HOME_URL=.*|HOME_URL=\"${HOME_URL}\"|" /usr/lib/os-release
sed -i "s|^SUPPORT_URL=.*|SUPPORT_URL=\"${HOME_URL}/issues\"|" /usr/lib/os-release
sed -i "s|^BUG_REPORT_URL=.*|BUG_REPORT_URL=\"${HOME_URL}/issues\"|" /usr/lib/os-release
# The guide and its privacy page, in place of Fedora's
sed -i "/^DOCUMENTATION_URL=/d; /^PRIVACY_POLICY_URL=/d" /usr/lib/os-release
echo "DOCUMENTATION_URL=\"${GUIDE_URL}\"" >> /usr/lib/os-release
echo "PRIVACY_POLICY_URL=\"${GUIDE_URL}privacy/\"" >> /usr/lib/os-release
# Logo shown by COSMIC Settings (About) and fetch tools: an icon name
sed -i "/^LOGO=/d" /usr/lib/os-release
echo "LOGO=sterenn-logo" >> /usr/lib/os-release
# The computer's name until the person picks another one in COSMIC Settings
# (System & Accounts, About, Device name): "sterenn" instead of Fedora's
# "fedora". The installer does not ask for it (its network screen is hidden,
# see iso_files/configure_live_iso.sh), and NetworkManager keeps it
# (system_files/usr/lib/NetworkManager/conf.d/sterenn-hostname.conf).
sed -i "/^DEFAULT_HOSTNAME=/d" /usr/lib/os-release
echo 'DEFAULT_HOSTNAME="sterenn"' >> /usr/lib/os-release
sed -i "/^IMAGE_ID=/d; /^IMAGE_VERSION=/d" /usr/lib/os-release
echo "IMAGE_ID=\"${IMAGE_NAME}\"" >> /usr/lib/os-release
echo "IMAGE_VERSION=\"${VERSION}\"" >> /usr/lib/os-release
