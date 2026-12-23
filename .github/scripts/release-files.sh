#!/usr/bin/bash
# Attaches to a release the files that check its live ISOs: each ISO's
# checksum, the checksum's signature and the ISO's build provenance. Run by
# promote-stable.yml and build-live-iso.yml once the ISOs are online.
#
# Usage: release-files.sh <directory of the signed checksums> [release tag]
# Without a tag: the latest release, that of the current stable.
# Environment: GH_TOKEN, GH_REPO, DEFAULT_BRANCH.
set -euo pipefail

dir="$1"
tag="${2:-}"
retry=.github/scripts/retry.sh
# Who signs the provenance: the workflow that builds the ISOs, on main
builder="https://github.com/${GH_REPO}/.github/workflows/build-live-iso.yml@refs/heads/${DEFAULT_BRANCH}"

shopt -s nullglob
checksums=("${dir}"/*.iso.sha256)
if (( ${#checksums[@]} == 0 )); then
    echo "::notice::No ISO was published, nothing to attach"
    exit 0
fi

files=()
for checksum in "${checksums[@]}"; do
    signature="${checksum}.sigstore.json"
    provenance="${checksum%.sha256}.intoto.jsonl"
    digest="$(cut -d ' ' -f 1 "${checksum}")"
    "${retry}" cosign verify-blob --key cosign.pub --bundle "${signature}" "${checksum}"
    "${retry}" gh api "repos/${GH_REPO}/attestations/sha256:${digest}?predicate_type=provenance" \
        --jq '.attestations[0].bundle' | tail -n 1 > "${provenance}"
    "${retry}" cosign verify-blob-attestation --bundle "${provenance}" \
        --digest "${digest}" --digestAlg sha256 --type slsaprovenance1 \
        --certificate-identity "${builder}" \
        --certificate-oidc-issuer https://token.actions.githubusercontent.com
    files+=("${checksum}" "${signature}" "${provenance}")
done

[[ -n "${tag}" ]] || tag="$("${retry}" gh release view --json tagName --jq .tagName)"
"${retry}" gh release upload "${tag}" "${files[@]}" --clobber
echo "Attached to ${tag}: ${files[*]##*/}"
