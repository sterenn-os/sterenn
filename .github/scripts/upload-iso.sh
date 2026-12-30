#!/usr/bin/bash
# Puts a tested live ISO online for the website: the ISO and its signed
# checksum on Cloudflare R2, under fixed names, so each upload replaces the
# previous one. Run by build-live-iso.yml (ISOs rebuilt by hand) and
# promote-stable.yml (the ISOs it tested, once stable has moved).
#
# Usage: upload-iso.sh <directory> <ISO name, no .iso> [sizes directory]
#        upload-iso.sh --check <sizes directory>   only fails without room
# Sizes: a <ISO name>.size file (bytes) per ISO of the run, as the uploads
# run side by side. Environment: AWS_ACCESS_KEY_ID, AWS_SECRET_ACCESS_KEY,
# R2_ACCOUNT_ID, R2_BUCKET (nothing is uploaded without them),
# COSIGN_PRIVATE_KEY and COSIGN_PASSWORD (the image key), GH_TOKEN
# (issues), R2_LIMIT_BYTES and R2_WARN_BYTES.
set -euo pipefail

if [[ "$1" == --check ]]; then
    dir=. ISO_NAME="" sizes="$2"
else
    dir="$1" ISO_NAME="$2" sizes="${3:-}"
fi
R2_LIMIT_BYTES="${R2_LIMIT_BYTES:-10000000000}"
R2_WARN_BYTES="${R2_WARN_BYTES:-9500000000}"

# Opens an issue with this title, or comments on the open one, so the
# maintainer is notified
notify() {
    local body
    body="$(mktemp)"
    printf '%s\n\nRun: %s\n' "$2" "${GITHUB_SERVER_URL}/${GITHUB_REPOSITORY}/actions/runs/${GITHUB_RUN_ID}" > "${body}"
    "${GITHUB_WORKSPACE}/.github/actions/failure-issue/issue.sh" say "$1" "${body}"
}

if [[ -z "${AWS_ACCESS_KEY_ID:-}" || -z "${AWS_SECRET_ACCESS_KEY:-}" || -z "${R2_ACCOUNT_ID:-}" || -z "${R2_BUCKET:-}" ]]; then
    echo "::notice::R2 secrets or R2_BUCKET variable not set, skipping the public upload"
    exit 0
fi
# The sizes folder is read after the change of directory below
if [[ -n "${sizes}" ]]; then
    sizes="$(realpath -m -- "${sizes}")"
    [[ -z "${ISO_NAME}" || -e "${sizes}/${ISO_NAME}.size" ]] || { echo "::error::${sizes} holds no size for ${ISO_NAME}"; exit 1; }
fi
cd "${dir}"
endpoint="https://${R2_ACCOUNT_ID}.r2.cloudflarestorage.com"
retry="${GITHUB_WORKSPACE}/.github/scripts/retry.sh"

# Stay within the free tier: everything else in the bucket plus the ISOs
# of this run (each replaces its previous version) must fit in 10 GB.
# Otherwise keep the current downloads, open an issue and fail the job so
# the maintainer can review. Over 9.5 GB, the ISOs still go online and an
# issue warns that the bucket is nearly full.
new="{}"
if [[ -n "${sizes}" ]]; then
    for file in "${sizes}"/*.size; do
        [[ -e "${file}" ]] || continue
        bytes="$(< "${file}")"
        [[ "${bytes}" =~ ^[0-9]+$ ]] || { echo "::error::${file} holds no size"; exit 1; }
        new=$(jq --arg key "$(basename "${file}" .size).iso" --argjson bytes "${bytes}" '. + {($key): $bytes}' <<< "${new}")
    done
fi
if [[ -n "${ISO_NAME}" ]]; then
    new=$(jq --arg key "${ISO_NAME}.iso" --argjson bytes "$(stat -c %s "${ISO_NAME}.iso")" '. + {($key): $bytes}' <<< "${new}")
elif [[ "${new}" == "{}" ]]; then
    echo "::error::${sizes} holds no size"
    exit 1
fi
held="$("${retry}" aws s3api list-objects-v2 --endpoint-url "${endpoint}" --bucket "${R2_BUCKET}" --output json)"
total=$(jq --argjson new "${new}" \
    '[$new | keys[] | ., . + ".sha256", . + ".sha256.sigstore.json"] as $replaced
    | ([.Contents[]? | select(.Key as $key | $replaced | index($key) | not) | .Size] | add // 0)
    + ($new | add)' <<< "${held}")
total_gb=$(awk -v s="${total}" 'BEGIN { printf "%.2f", s / 1e9 }')
isos="$(jq -r 'keys | join(", ")' <<< "${new}")"
echo "R2 bucket after upload: ${total_gb} GB (with ${isos} at their new size)"
# One issue for the run: the other upload comments on it a little later
[[ -z "${ISO_NAME}" || "$(jq -r 'keys[0]' <<< "${new}")" == "${ISO_NAME}.iso" ]] || alert_wait=30
if (( total > R2_LIMIT_BYTES )); then
    message="Not uploaded to R2: with ${isos} the bucket would hold ${total_gb} GB, over the 10 GB free tier. The previous ISO stays online."
    [[ -n "${ISO_NAME}" ]] || message+=" stable stays where it is too."
    echo "::error::${message}"
    sleep "${alert_wait:-0}"
    notify "Live ISO not published: R2 bucket over 10 GB" "${message}"
    exit 1
elif [[ -z "${ISO_NAME}" ]]; then
    echo "There is room for them"
    exit 0
elif (( total > R2_WARN_BYTES )); then
    message="With ${isos} the R2 bucket holds ${total_gb} GB, close to the 10 GB free tier: past it, new ISOs are not published. Find what grew."
    echo "::warning::${message}"
    sleep "${alert_wait:-0}"
    notify "R2 bucket over 9.5 GB" "${message}"
fi

sha256sum "${ISO_NAME}.iso" > "${ISO_NAME}.iso.sha256"
# Signed checksum: cosign verify-blob --key cosign.pub
# --bundle ISO.iso.sha256.sigstore.json ISO.iso.sha256, then
# sha256sum -c ISO.iso.sha256
if [[ -z "${COSIGN_PRIVATE_KEY:-}" ]]; then
    echo "::error::The SIGNING_SECRET secret is missing: the ISO checksum cannot be signed"
    exit 1
fi
"${retry}" cosign sign-blob -y --key env://COSIGN_PRIVATE_KEY \
    --bundle "${ISO_NAME}.iso.sha256.sigstore.json" "${ISO_NAME}.iso.sha256"
cosign verify-blob --key "${GITHUB_WORKSPACE}/cosign.pub" \
    --bundle "${ISO_NAME}.iso.sha256.sigstore.json" "${ISO_NAME}.iso.sha256"
# ISO first, then its signed checksum, which browsers save instead of
# showing it. Each upload is tried again from the start: R2 can refuse to put
# the parts of an ISO together once they are all sent (InvalidPart)
"${retry}" aws s3 cp --endpoint-url "${endpoint}" --no-progress \
    "${ISO_NAME}.iso" "s3://${R2_BUCKET}/${ISO_NAME}.iso"
"${retry}" aws s3 cp --endpoint-url "${endpoint}" --no-progress \
    --content-type application/json --content-disposition attachment \
    "${ISO_NAME}.iso.sha256.sigstore.json" "s3://${R2_BUCKET}/${ISO_NAME}.iso.sha256.sigstore.json"
"${retry}" aws s3 cp --endpoint-url "${endpoint}" --no-progress \
    --content-type text/plain --content-disposition attachment \
    "${ISO_NAME}.iso.sha256" "s3://${R2_BUCKET}/${ISO_NAME}.iso.sha256"
echo "${ISO_NAME}.iso is online"
