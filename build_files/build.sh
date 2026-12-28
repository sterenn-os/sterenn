#!/usr/bin/bash
# Sterenn OS build entry point. Each step is a separate script.
set -euox pipefail

: "${IMAGE_NAME:=sterenn}"
: "${IMAGE_VENDOR:=sterenn-os}"
: "${UBLUE_IMAGE_TAG:=latest}"
: "${VERSION:=}"
export IMAGE_NAME IMAGE_VENDOR UBLUE_IMAGE_TAG VERSION
FEDORA_MAJOR_VERSION="$(rpm -E %fedora)"
export FEDORA_MAJOR_VERSION

# The base image as it comes, for 99-tests.sh
mkdir -p /tmp/image-state
/ctx/build_files/image-state.sh > /tmp/image-state/base

for step in \
    05-fedora-fixes.sh \
    06-kernel.sh \
    10-system-files.sh \
    20-cosmic.sh \
    23-greeter.sh \
    23-compositor.sh \
    24-store.sh \
    24-filemanager.sh \
    24-applets.sh \
    24-osd.sh \
    25-icon-theme.sh \
    26-parental-controls.sh \
    30-packages.sh \
    32-app-translations.sh \
    35-nvidia.sh \
    40-image-info.sh \
    50-services.sh \
    55-parental-polkit.sh \
    60-initramfs.sh \
    85-defaults-manifest.sh \
    90-cleanup.sh \
    95-layers.sh \
    99-tests.sh; do
    echo "::group:: ===${step}==="
    "/ctx/build_files/${step}"
    echo "::endgroup::"
done
