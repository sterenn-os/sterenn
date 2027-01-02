#!/usr/bin/bash
# Fails unless this image is the current stable: an ISO that holds another
# version must not replace the one online.
#
# Usage: still-stable.sh <image@digest>
set -euo pipefail

ref="$1"
[[ "${ref}" == ?*@?* ]] || { echo "::error::No image to compare with stable"; exit 1; }
now="$(.github/scripts/read-image.sh "${ref%@*}:stable" digest)"
[[ "${now}" == "${ref#*@}" ]] \
    || { echo "::error::${ref%@*}:stable is no longer the image of this ISO (now ${now:-gone}): not published"; exit 1; }
