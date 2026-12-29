#!/usr/bin/bash
# Trial: builds the live ISO with image-builder, beside build-live-iso.yml,
# to compare the two. Nothing is published.
#
# Usage (root): try-iso.sh <image tag, in podman's storage> <stock|xz|titanoboa-new> <output directory>
#   stock: the ISO as image-builder makes it
#   xz: its live file system compressed with xz, which it has no option for:
#       its manifest is edited before osbuild runs it
#   titanoboa-new: titanoboa's version of 28 November 2026 (TITANOBOA_NEW),
#       which takes the same live image, as it is
#   both: as stock, with SECOND_IMAGE beside the first for the installer. It
#       takes one image: the second is added to its manifest
# TITANOBOA: a checkout of titanoboa at the commit that the current ISO uses
# BUILD_ARGS: more arguments for podman build
set -euo pipefail

image="$1" kind="$2" out="$(realpath -m "$3")"
here="$(dirname "$(readlink -f "$0")")"
# ghcr.io/osbuild/image-builder-cli:v93.0.0
builder="ghcr.io/osbuild/image-builder-cli@${BUILDER_DIGEST:?}"
work="$(mktemp -d "${WORK_DIR:-/var/tmp}/try-iso.XXXXXX")"
trap 'rm -rf "${work}"' EXIT
mkdir -p "${out}" "${work}/context/app" "${work}/store"
phase() { echo "== $1: $(( SECONDS - started )) s" | tee -a "${out}/times.txt"; started=${SECONDS}; }
started=${SECONDS}

cp "${here}/Containerfile" "${here}/iso.yaml" "${work}/context/"
cp "${here}/live-base.sh" "${here}/boot-files.sh" "${here}/../configure_live_iso.sh" "${work}/context/app/"
cp -r "${here}/../welcome" "${work}/context/app/sterenn-welcome"
cp -r "${here}/../live" "${work}/context/app/sterenn-live"
cp -r "${TITANOBOA:?}/src" "${work}/context/app/titanoboa"
echo "${FOLLOW_TAG:-${image##*:}}" > "${work}/context/app/sterenn-image-tag"
echo "${image##*:}" > "${work}/context/app/sterenn-embedded-tag"
# shellcheck disable=SC2086 # several arguments
podman build --cap-add all --device /dev/fuse \
    --security-opt label=disable --security-opt seccomp=unconfined \
    --build-arg "IMAGE=${image}" ${BUILD_ARGS:-} -t localhost/sterenn-live "${work}/context"
phase "Live image"

image_builder() {
    podman run --rm --privileged --security-opt label=disable \
        -v /var/lib/containers/storage:/var/lib/containers/storage \
        -v "${work}/store:/var/cache/image-builder/store" -v "${out}:/output" "$@"
}
arguments=(--bootc-ref localhost/sterenn-live --bootc-installer-payload-ref "${image}" --bootc-default-fs btrfs)
if [[ "${kind}" == stock ]]; then
    image_builder "${builder}" build "${arguments[@]}" \
        --output-dir /output --output-name sterenn-live --with-manifest --with-metrics generic-iso
elif [[ "${kind}" == titanoboa-new ]]; then
    # It does not put the image in the ISO by itself. Podman cannot keep its
    # images in a container's own layers, hence a plain folder.
    root="${work}/rootfs"
    mkdir "${root}"
    container="$(podman create localhost/sterenn-live /usr/bin/bash)"
    podman export "${container}" | tar --xattrs-include='*' -p -xf - -C "${root}"
    podman rm "${container}" > /dev/null
    podman run --rm --privileged --security-opt label=disable --tmpfs /tmp --tmpfs /run \
        -v /var/lib/containers/storage:/host-storage --rootfs "${root}" \
        skopeo copy "containers-storage:[overlay@/host-storage+/run/host-storage]${image}" "containers-storage:${image}"
    podman run --rm --privileged --security-opt label=disable -v "${TITANOBOA_NEW:?}/build_iso.sh:/src/build_iso.sh:ro" \
        -v "${root}:/rootfs:ro" -v "${out}:/output" quay.io/fedora/fedora:latest bash /src/build_iso.sh
elif [[ "${kind}" == both ]]; then
    image_builder "${builder}" manifest "${arguments[@]}" generic-iso > "${work}/manifest.json"
    second="sha256:$(podman image inspect --format '{{.Id}}' "${SECOND_IMAGE:?}")"
    jq --arg id "${second}" --arg name "${SECOND_IMAGE}" '
        .sources["org.osbuild.containers-storage"].items[$id] = {}
        | (.pipelines[].stages[]? | select(.type == "org.osbuild.skopeo").inputs.images.references[$id]) = {name: $name}' \
        "${work}/manifest.json" > "${out}/manifest.json"
    [[ "$(jq '[.pipelines[].stages[]? | select(.type == "org.osbuild.skopeo").inputs.images.references | length] | add' \
        "${out}/manifest.json")" == 2 ]]
    image_builder --entrypoint /usr/bin/osbuild "${builder}" --store /var/cache/image-builder/store \
        --output-directory /output --export bootiso /output/manifest.json
else
    image_builder "${builder}" manifest "${arguments[@]}" generic-iso > "${work}/manifest.json"
    # The package database stays for iso-sbom.py, as in the current ISO. The
    # live initramfs is beside the file system already.
    jq '(.pipelines[].stages[]? | select(.type == "org.osbuild.squashfs").options) |=
            (.compression = {method: "xz", options: {bcj: "x86"}}
             | .exclude_paths |= (map(select(test("rpm") | not)) + ["usr/lib/modules/.*/initramfs.img"]))' \
        "${work}/manifest.json" > "${out}/manifest.json"
    grep -q '"bcj"' "${out}/manifest.json"
    image_builder --entrypoint /usr/bin/osbuild "${builder}" --store /var/cache/image-builder/store \
        --output-directory /output --export bootiso /output/manifest.json
fi
phase "ISO"
find "${out}" -name '*.iso' -exec mv -v {} "${out}/sterenn-live.iso" \;
stat -c '%s bytes: %n' "${out}/sterenn-live.iso" | tee -a "${out}/times.txt"
