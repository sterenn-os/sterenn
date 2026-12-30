#!/usr/bin/bash
# Builds the live ISO with image-builder: the live session, from the sterenn
# image, and both editions for the installer to choose from
# (iso_files/live/sterenn-live-edition.sh). They share most of their layers,
# which the ISO holds once.
#
# Usage (root): build.sh <sterenn image> <sterenn-nvidia image> <file.iso>
#   The images: by tag, already in podman's storage
# FOLLOW_TAG: the tag that installed systems follow
# IMAGE_BUILDER: image-builder's container image
set -euo pipefail

standard="$1" nvidia="$2" iso="$(realpath -m "$3")"
files="$(dirname "$(readlink -f "$0")")/.."
work="$(mktemp -d /var/tmp/live-iso.XXXXXX)"
trap 'rm -rf "${work}"' EXIT
mkdir "${work}/store" "${work}/output"

podman build --cap-add all --device /dev/fuse \
    --security-opt label=disable --security-opt seccomp=unconfined \
    --build-arg "IMAGE=${standard}" \
    --build-arg "FOLLOW_TAG=${FOLLOW_TAG:?}" --build-arg "EMBEDDED_TAG=${standard##*:}" \
    --build-context "repository=${files}/.." \
    -f "${files}/container/Containerfile" -t localhost/sterenn-live "${files}"

image_builder() {
    podman run --rm --privileged --security-opt label=disable \
        -v /var/lib/containers/storage:/var/lib/containers/storage \
        -v "${work}/store:/var/cache/image-builder/store" -v "${work}/output:/output" "$@"
}
image_builder "${IMAGE_BUILDER:?}" manifest --bootc-ref localhost/sterenn-live \
    --bootc-installer-payload-ref "${standard}" --bootc-default-fs btrfs generic-iso > "${work}/stock.json"

# image-builder takes one image for the installer: the second one is added to
# its manifest. The package database stays in the live system, for the list
# of what the ISO holds (.github/scripts/iso-sbom.py).
id="sha256:$(podman image inspect --format '{{.Id}}' "${nvidia}")"
jq --arg id "${id}" --arg name "${nvidia}" '
    .sources["org.osbuild.containers-storage"].items[$id] = {}
    | (.pipelines[].stages[]? | select(.type == "org.osbuild.skopeo").inputs.images.references[$id]) = {name: $name}
    | (.pipelines[].stages[]? | select(.type == "org.osbuild.squashfs").options.exclude_paths)
        |= map(select(test("rpm") | not))' \
    "${work}/stock.json" > "${work}/output/manifest.json"
jq -e '[.pipelines[].stages[]? | select(.type == "org.osbuild.skopeo").inputs.images.references | length] == [2]' \
    "${work}/output/manifest.json" > /dev/null \
    || { echo "image-builder's manifest is not the one this script knows: the ISO would not hold both editions" >&2; exit 1; }
jq -c '.pipelines[].stages[]? | select(.type == "org.osbuild.squashfs").options' "${work}/output/manifest.json"

image_builder --entrypoint /usr/bin/osbuild "${IMAGE_BUILDER}" --store /var/cache/image-builder/store \
    --output-directory /output --export bootiso /output/manifest.json
mapfile -t made < <(find "${work}/output" -name '*.iso')
(( ${#made[@]} == 1 )) || { echo "image-builder made ${#made[@]} ISOs" >&2; exit 1; }
mkdir -p "${iso%/*}"
mv "${made[0]}" "${iso}"
