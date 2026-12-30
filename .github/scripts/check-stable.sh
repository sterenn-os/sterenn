#!/usr/bin/bash
# The published stable, checked from outside as its users can: both images
# and both live ISOs signed with our key, built by our workflows from one
# commit of the default branch, of the same version as the latest release and
# the README.
#
# Usage: check-stable.sh <image>... (without a tag: ghcr.io/sterenn-os/sterenn)
#   Prints one "::error::" line per problem, returns 1 if there is one.
# Environment: GH_TOKEN, GH_REPO, DEFAULT_BRANCH, ISO_BASE_URL (where the
# ISOs are), README (default: README.md).
set -euo pipefail

retry=.github/scripts/retry.sh
workflows="${GH_REPO}/.github/workflows"
work="$(mktemp -d)"
trap 'rm -rf "${work}"' EXIT
errors=0
problem() { echo "::error::$*"; errors=1; }
# <what failed> <command>: tried 3 times. The problem ends with the command's
# own words, which tell a missing signature from a server that does not answer
try() {
    local what="$1" status=0
    shift
    "${retry}" "$@" >/dev/null 2> "${work}/errors" || status=1
    cat "${work}/errors" >&2
    (( status == 0 )) || problem "${what}: $(grep -vE '^(::|[[:space:]]*$)' "${work}/errors" | tail -n 1)"
    return "${status}"
}

versions=()
for image in "$@"; do
    digest="$(.github/scripts/read-image.sh "${image}:stable" digest)"
    [[ -n "${digest}" ]] || { problem "${image} has no stable"; continue; }
    ref="${image}@${digest}"
    version="$(.github/scripts/read-image.sh "${ref}" org.opencontainers.image.version)"
    revision="$(.github/scripts/read-image.sh "${ref}" org.opencontainers.image.revision)"
    versions+=("${version}")
    echo "${image}:stable is ${version}, ${revision:0:7}, ${digest}"
    try "Our signature of ${ref} could not be verified" cosign verify --key cosign.pub "${ref}" || true
    try "The build provenance of ${ref} could not be verified" \
        gh attestation verify "oci://${ref}" --repo "${GH_REPO}" \
        --signer-workflow "${workflows}/build-image.yml" --source-ref "refs/heads/${DEFAULT_BRANCH}" \
        --source-digest "${revision}" --deny-self-hosted-runners || true
done
(( ${#versions[@]} > 0 )) || exit 1
[[ "$(printf '%s\n' "${versions[@]}" | sort -u | wc -l)" == 1 ]] \
    || problem "The stable images have different versions: ${versions[*]}"

# (GitHub's latest release is stable's, named after its day)
"${retry}" gh api "repos/${GH_REPO}/releases/latest" > "${work}/release.json"
release="$(jq -r .tag_name "${work}/release.json")"
grep -qF "F${versions[0]})" "${README:-README.md}" \
    || problem "The README does not name the version of stable, F${versions[0]}"
jq -e --arg version "F${versions[0]}" '[.name, .body] | any(contains($version))' "${work}/release.json" >/dev/null \
    || problem "The latest release, ${release}, does not name the version of stable, F${versions[0]}"

builder="https://github.com/${workflows}/build-live-iso.yml@refs/heads/${DEFAULT_BRANCH}"
for image in "$@"; do
    iso="${image##*/}-live-amd64.iso"
    try "The checksum of ${iso} could not be downloaded" \
        curl -fsS -o "${work}/${iso}.sha256" "${ISO_BASE_URL}/${iso}.sha256" || continue
    digest="$(cut -d ' ' -f 1 "${work}/${iso}.sha256")"
    # The provenance, as the release gives it for the ISO that is online
    try "The provenance of ${iso} could not be downloaded from ${release}" \
        gh release download "${release}" -R "${GH_REPO}" -D "${work}" --clobber -p "${iso}.intoto.jsonl" || continue
    try "The provenance in ${release} could not be verified for the ${iso} online" \
        cosign verify-blob-attestation --bundle "${work}/${iso}.intoto.jsonl" \
        --digest "${digest}" --digestAlg sha256 --type slsaprovenance1 \
        --certificate-identity "${builder}" \
        --certificate-oidc-issuer https://token.actions.githubusercontent.com || true
    echo "${iso}: ${digest}, provenance of ${release}"
done
exit "${errors}"
