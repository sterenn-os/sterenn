#!/usr/bin/bash
# Puts a tested live ISO online for the website: the ISO and its signed
# checksum on Cloudflare R2, under fixed names, so each upload replaces the
# previous one. Run by build-live-iso.yml (ISOs rebuilt by hand) and
# promote-stable.yml (the ISOs it tested, once stable has moved).
#
# Usage: .github/scripts/upload-iso.sh <directory> <ISO name, no .iso>
# Environment: AWS_ACCESS_KEY_ID, AWS_SECRET_ACCESS_KEY, R2_ACCOUNT_ID,
# R2_BUCKET (nothing is uploaded without them), COSIGN_PRIVATE_KEY and
# COSIGN_PASSWORD (the image key), GH_TOKEN (issues), R2_LIMIT_BYTES and
# R2_WARN_BYTES.
set -euo pipefail

dir="$1"
ISO_NAME="$2"
R2_LIMIT_BYTES="${R2_LIMIT_BYTES:-10000000000}"
R2_WARN_BYTES="${R2_WARN_BYTES:-9500000000}"

# Opens an issue with this title, or comments on the open one, so the
# maintainer is notified
notify() {
    local title="$1" body number
    body="$2

Run: ${GITHUB_SERVER_URL}/${GITHUB_REPOSITORY}/actions/runs/${GITHUB_RUN_ID}"
    number=$(gh issue list --repo "${GITHUB_REPOSITORY}" --state open --search "\"${title}\" in:title" --json number --jq '.[0].number // empty')
    if [[ -n "${number}" ]]; then
        gh issue comment "${number}" --repo "${GITHUB_REPOSITORY}" --body "${body}"
    else
        gh issue create --repo "${GITHUB_REPOSITORY}" --title "${title}" --body "${body}"
    fi
}

if [[ -z "${AWS_ACCESS_KEY_ID:-}" || -z "${AWS_SECRET_ACCESS_KEY:-}" || -z "${R2_ACCOUNT_ID:-}" || -z "${R2_BUCKET:-}" ]]; then
    echo "::notice::R2 secrets or R2_BUCKET variable not set, skipping the public upload"
    exit 0
fi
cd "${dir}"
endpoint="https://${R2_ACCOUNT_ID}.r2.cloudflarestorage.com"

# Stay within the free tier: everything else in the bucket plus this
# ISO (which replaces its previous version) must fit in 10 GB.
# Otherwise keep the current download, open an issue and fail the
# job so the maintainer can review. Over 9.5 GB, the ISO still goes
# online and an issue warns that the bucket is nearly full.
size=$(stat -c %s "${ISO_NAME}.iso")
others=$(aws s3api list-objects-v2 --endpoint-url "${endpoint}" \
    --bucket "${R2_BUCKET}" --output json \
    | jq --arg own "${ISO_NAME}.iso" \
        '[.Contents[]? | select(.Key as $key | [$own, $own + ".sha256", $own + ".sha256.sigstore.json"] | index($key) | not) | .Size] | add // 0')
total=$(( size + others ))
total_gb=$(awk -v s="${total}" 'BEGIN { printf "%.2f", s / 1e9 }')
echo "R2 bucket after upload: ${total_gb} GB"
if (( total > R2_LIMIT_BYTES )); then
    message="Not uploaded to R2: with ${ISO_NAME}.iso the bucket would hold ${total_gb} GB, over the 10 GB free tier. The previous ISO stays online."
    echo "::error::${message}"
    notify "Live ISO not published: R2 bucket over 10 GB" "${message}"
    exit 1
elif (( total > R2_WARN_BYTES )); then
    message="With ${ISO_NAME}.iso the R2 bucket holds ${total_gb} GB, close to the 10 GB free tier: past it, new ISOs are not published. Find what grew."
    echo "::warning::${message}"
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
cosign sign-blob -y --key env://COSIGN_PRIVATE_KEY \
    --bundle "${ISO_NAME}.iso.sha256.sigstore.json" "${ISO_NAME}.iso.sha256"
cosign verify-blob --key "${GITHUB_WORKSPACE}/cosign.pub" \
    --bundle "${ISO_NAME}.iso.sha256.sigstore.json" "${ISO_NAME}.iso.sha256"
# ISO first, then its signed checksum
aws s3 cp --endpoint-url "${endpoint}" --no-progress \
    "${ISO_NAME}.iso" "s3://${R2_BUCKET}/${ISO_NAME}.iso"
aws s3 cp --endpoint-url "${endpoint}" --no-progress \
    "${ISO_NAME}.iso.sha256.sigstore.json" "s3://${R2_BUCKET}/${ISO_NAME}.iso.sha256.sigstore.json"
aws s3 cp --endpoint-url "${endpoint}" --no-progress \
    "${ISO_NAME}.iso.sha256" "s3://${R2_BUCKET}/${ISO_NAME}.iso.sha256"
echo "${ISO_NAME}.iso is online"
