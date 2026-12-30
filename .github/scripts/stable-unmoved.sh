#!/usr/bin/bash
# The failed jobs of a promotion can be started again days later, with what
# its first job read then. Stops them when stable has moved since: going on
# would put an older version back.
#
# Usage: stable-unmoved.sh <image> <digest>...
#   digest: what stable may be now, empty for an image without a stable
# Environment: REGISTRY_CREDS, as for read-image.sh.
set -euo pipefail

image="$1"
now="$("${BASH_SOURCE[0]%/*}/read-image.sh" "${image}:stable" digest)"
shift
for digest in "$@"; do
    [[ "${now}" != "${digest}" ]] || exit 0
done
echo "::error::${image}:stable has moved since this run looked at it (now ${now:-gone}): only a new run can move it again"
exit 1
