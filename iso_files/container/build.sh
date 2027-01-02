#!/usr/bin/bash
# Builds the live ISO with image-builder: the live session, and the image that
# its installer installs.
#
# Usage (root): build.sh <image> <file.iso>
#   The image: by tag, already in podman's storage
# FOLLOW_TAG: the tag that installed systems follow
# IMAGE_BUILDER: image-builder's container image
set -euo pipefail

image="$1" iso="$(realpath -m "$2")"
files="$(dirname "$(readlink -f "$0")")/.."
work="$(mktemp -d /var/tmp/live-iso.XXXXXX)"
trap 'rm -rf "${work}"' EXIT
mkdir "${work}/store" "${work}/output"

podman build --cap-add all --device /dev/fuse \
    --security-opt label=disable --security-opt seccomp=unconfined \
    --build-arg "IMAGE=${image}" \
    --build-arg "FOLLOW_TAG=${FOLLOW_TAG:?}" --build-arg "EMBEDDED_TAG=${image##*:}" \
    -f "${files}/container/Containerfile" -t localhost/sterenn-live "${files}"

image_builder() {
    podman run --rm --privileged --security-opt label=disable \
        -v /var/lib/containers/storage:/var/lib/containers/storage \
        -v "${work}/store:/var/cache/image-builder/store" -v "${work}/output:/output" "$@"
}
image_builder "${IMAGE_BUILDER:?}" manifest --bootc-ref localhost/sterenn-live \
    --bootc-installer-payload-ref "${image}" --bootc-default-fs btrfs generic-iso > "${work}/stock.json"

# The package database stays in the live system, for the list of what the ISO
# holds (.github/scripts/iso-sbom.py)
jq '(.pipelines[].stages[]? | select(.type == "org.osbuild.squashfs").options.exclude_paths)
        |= map(select(test("rpm") | not))' "${work}/stock.json" > "${work}/output/manifest.json"

image_builder --entrypoint /usr/bin/osbuild "${IMAGE_BUILDER}" --store /var/cache/image-builder/store \
    --output-directory /output --export bootiso /output/manifest.json
mapfile -t made < <(find "${work}/output" -name '*.iso')
(( ${#made[@]} == 1 )) || { echo "image-builder made ${#made[@]} ISOs" >&2; exit 1; }
mkdir -p "${iso%/*}"
mv "${made[0]}" "${iso}"
