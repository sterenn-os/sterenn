#!/usr/bin/bash
# The installer keeps `nomodeset`, from the ISO's "Basic Graphics Mode", for
# the installed system, which would then never use the graphics card. Takes it
# away and restarts, at the first start only: later, someone wants it there.
set -euo pipefail

# shellcheck source=/dev/null
source /usr/lib/ublue/setup-services/libsetup.sh

version-script-check basic-graphics system 1 || exit 0
# (version 2 of 10-framework.sh did it too: computers that had it are done)
restart=false
if version-script-check framework system 2; then
    options="$(rpm-ostree kargs)"
    if [[ " ${options} " == *" nomodeset "* ]]; then
        plymouth display-message --text="Finishing the installation" || true
        rpm-ostree kargs --delete-if-present=nomodeset
        restart=true
    fi
fi
# (recorded before the restart: with the option still there, for whatever
# reason, it would restart at every start)
version-script-commit basic-graphics system 1
[[ "${restart}" == false ]] || systemctl reboot
