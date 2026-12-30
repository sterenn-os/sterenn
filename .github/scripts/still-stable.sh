#!/usr/bin/bash
# Fails when an image is no longer the stable one. Failed jobs can be started
# again days later: an ISO or a release of the version of that day must not
# take the place of a newer one.
#
# Usage: still-stable.sh <image@digest>
set -euo pipefail

[[ "$1" == ?*@sha256:?* ]] || { echo "::error::No image to compare with stable: $1" >&2; exit 1; }
now="$("$(dirname "$0")/read-image.sh" "${1%@*}:stable" digest)"
if [[ "${now}" != "${1#*@}" ]]; then
    echo "::error::${1%@*}:stable has moved since (now ${now:-gone}): start a new run, not the jobs of this one" >&2
    exit 1
fi
