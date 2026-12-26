#!/usr/bin/bash
# Fails when a pull request changes screens of our apps that its description
# does not name (tests/app-screens.py). The list comes from the "Screens of
# our apps" job of the image build, which is over by now: this runs after
# all-checks.sh.
#
# Usage: changed-screens.sh <commit>
# Needs GH_TOKEN (actions: read), GITHUB_REPOSITORY, GITHUB_EVENT_PATH and
# RUNNER_TEMP.
set -euo pipefail

sha="$1"
scripts="$(dirname "$0")"

run="$("${scripts}/retry.sh" gh api \
    "repos/${GITHUB_REPOSITORY}/actions/workflows/build.yml/runs?head_sha=${sha}&event=pull_request&per_page=100" \
    --jq '[.workflow_runs[] | select(.conclusion == "success")] | max_by([.created_at, .id]) | .id // empty')"
if [[ -z "${run}" ]]; then
    echo "No image build for ${sha}: nothing in the image changes"
    exit 0
fi
dir="${RUNNER_TEMP}/changed-screens"
rm -rf "${dir}"
if ! "${scripts}/retry.sh" gh run download "${run}" -R "${GITHUB_REPOSITORY}" -n changed-screens -D "${dir}"; then
    echo "::error::No list of changed screens in the image build ${run}: run it again"
    exit 1
fi
python3 -I "${scripts}/../../tests/app-screens.py" named "${dir}/changed.txt"
