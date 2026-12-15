#!/usr/bin/bash
# Installs Ubuntu packages on a GitHub runner, retrying when a mirror fails.
# Arguments go to `apt-get install -y` (packages, --no-install-recommends).
#
# Usage: apt-install.sh [apt-get install options] <package>...
set -euo pipefail

here="$(dirname "$(readlink -f "$0")")"

# The runner's Microsoft repository (PowerShell, Azure CLI...) holds nothing
# we install, and one error from it (a 403 once) fails the whole update
{ grep -lrs 'packages\.microsoft\.com' /etc/apt/sources.list.d/ || true; } \
    | xargs -r sudo rm -f --

# apt retries each file too, for the job's later apt calls as well
# (playwright install --with-deps)
echo 'Acquire::Retries "3";' | sudo tee /etc/apt/apt.conf.d/80-retries >/dev/null

"${here}/retry.sh" sudo apt-get update -q
"${here}/retry.sh" sudo apt-get install -y -q "$@"
