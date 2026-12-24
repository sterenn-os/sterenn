#!/usr/bin/bash
# Reads the digest or a label of a published image. Prints nothing when the
# registry says that the tag does not exist, and fails when it does not
# answer: the two must not look the same, or a channel could move back to an
# older build.
#
# Usage: read-image.sh <image:tag or image@digest> <digest, or a label's name>
# Environment: REGISTRY_CREDS (user:password, without it as anyone).
set -euo pipefail

ref="$1" field="$2"
options=(--no-tags --retry-times 3)
[[ -z "${REGISTRY_CREDS:-}" ]] || options+=(--creds "${REGISTRY_CREDS}")
errors="$(mktemp)"
trap 'rm -f "${errors}"' EXIT

for wait in 10 30 0; do
    if image="$(skopeo inspect "${options[@]}" "docker://${ref}" 2> "${errors}")"; then
        jq -r --arg field "${field}" \
            'if $field == "digest" then .Digest else .Labels[$field] // empty end' <<< "${image}"
        exit 0
    fi
    # The registry's words for a tag, or an image, that it does not have
    if grep -qiE 'manifest unknown|name unknown|repository name not known' "${errors}"; then
        exit 0
    fi
    (( wait == 0 )) || sleep "${wait}"
done
echo "::error::The registry does not answer for ${ref}: $(tail -n 1 "${errors}")" >&2
exit 1
