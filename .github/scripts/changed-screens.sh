#!/usr/bin/bash
# Fails when a pull request changes screens of our apps that its description
# does not name (tests/app-screens.py). The list comes from the "Screens of
# our apps" job of the image build, long before that build ends.
#
# Usage: changed-screens.sh <run of the image build>
# Exits with 3 when the run has no list yet, or GitHub does not give it.
# Needs GH_TOKEN (actions: read), GITHUB_REPOSITORY, GITHUB_EVENT_PATH and
# RUNNER_TEMP.
set -euo pipefail

dir="${RUNNER_TEMP}/changed-screens"
rm -rf "${dir}"
gh run download "$1" -R "${GITHUB_REPOSITORY}" -n changed-screens -D "${dir}" 2>/dev/null || exit 3
python3 -I "$(dirname "$0")/../../tests/app-screens.py" named "${dir}/changed.txt"
