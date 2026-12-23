#!/usr/bin/bash
# Development containers with Podman, in an account that installed VS Code or
# Antigravity before the install did this itself

source /usr/lib/ublue/setup-services/libsetup.sh

version-script-check dev-containers user 1 || exit 0

set -euxo pipefail

/usr/libexec/sterenn-dev-containers

version-script-commit dev-containers user 1
