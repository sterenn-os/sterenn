#!/usr/bin/bash
# From ublue-os/bluefin, changed (build_files/copied-files.txt)

source /usr/lib/ublue/setup-services/libsetup.sh

version-script-check tailscale privileged 1 || exit 0

set -xeuo pipefail

tailscale set --operator="$(getent passwd "$PKEXEC_UID" | cut -d: -f1)"
# (tried again at the next login when it failed)
version-script-commit tailscale privileged 1
