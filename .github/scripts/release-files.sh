#!/usr/bin/bash
# Attaches to a release the files that check its live ISOs: each ISO's
# checksum, the checksum's signature, the ISO's build provenance and its SBOM
# (the file, and the attestation it comes from). Run by promote-stable.yml
# and build-live-iso.yml once the ISOs are online.
#
# Usage: release-files.sh <directory of the signed checksums and attested
#                          SBOMs> [release tag]
# Without a tag: the latest release, that of the current stable. Each ISO
# comes with the image it holds (<ISO name>.image), which must still be stable.
# Environment: GH_TOKEN, GH_REPO, DEFAULT_BRANCH.
set -euo pipefail

dir="$1"
tag="${2:-}"
retry=.github/scripts/retry.sh
# Who signs the attestations: the workflow that builds the ISOs, on main
builder="https://github.com/${GH_REPO}/.github/workflows/build-live-iso.yml@refs/heads/${DEFAULT_BRANCH}"

# Stops unless that workflow attested this of the ISO:
# attested <attestation> <SHA-256 of the ISO> <type>
attested() {
    "${retry}" cosign verify-blob-attestation --bundle "$1" \
        --digest "$2" --digestAlg sha256 --type "$3" \
        --certificate-identity "${builder}" \
        --certificate-oidc-issuer https://token.actions.githubusercontent.com
}

shopt -s nullglob
checksums=("${dir}"/*.iso.sha256)
if (( ${#checksums[@]} == 0 )); then
    echo "::notice::No ISO was published, nothing to attach"
    exit 0
fi

files=()
for checksum in "${checksums[@]}"; do
    .github/scripts/still-stable.sh "$(< "${checksum%.iso.sha256}.image")"
    signature="${checksum}.sigstore.json"
    provenance="${checksum%.sha256}.intoto.jsonl"
    sbom="${checksum%.sha256}.spdx.json"
    signed_sbom="${checksum%.sha256}.spdx.intoto.jsonl"
    digest="$(cut -d ' ' -f 1 "${checksum}")"
    "${retry}" cosign verify-blob --key cosign.pub --bundle "${signature}" "${checksum}"
    "${retry}" gh api "repos/${GH_REPO}/attestations/sha256:${digest}?predicate_type=provenance" \
        --jq '.attestations[0].bundle' > "${provenance}"
    attested "${provenance}" "${digest}" slsaprovenance1
    attested "${signed_sbom}" "${digest}" https://spdx.dev/Document/v2.3
    jq -c '.dsseEnvelope.payload | @base64d | fromjson | .predicate' "${signed_sbom}" > "${sbom}"
    files+=("${checksum}" "${signature}" "${provenance}" "${sbom}" "${signed_sbom}")
done

[[ -n "${tag}" ]] || tag="$("${retry}" gh release view --json tagName --jq .tagName)"
"${retry}" gh release upload "${tag}" "${files[@]}" --clobber
echo "Attached to ${tag}: ${files[*]##*/}"
