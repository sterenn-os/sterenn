#!/usr/bin/bash
# Prints true when a pull request changes what the image holds: build.yml
# then runs the longer tests on that image (journeys.yml, the update from
# stable), beside its boot test. The unit tests, their measures and the
# checks of the build are not in the image. Without the list of files, or
# outside a pull request, it prints the safe answer: true.
#
# Usage: changes-image.sh <pull request number>
# Needs GH_TOKEN (pull-requests: read) and GITHUB_REPOSITORY.
set -euo pipefail

if ! files="$("$(dirname "$0")/retry.sh" gh pr diff "$1" --repo "${GITHUB_REPOSITORY}" --name-only)"; then
    echo "::warning::No list of the files of pull request $1: the image counts as changed" >&2
    echo true
    exit 0
fi
image='^(Containerfile|Containerfile\.helpers|build_files/.*|system_files/.*)$'
apart='^build_files/(99-tests\.sh|image-diff/.*)$|_tests\.rs$|/src/((closer|fits|people|press|use|waits)_check|use_hands|text_width|parental_turn_days)\.rs$|/\.cargo/mutants\.toml$|\.md$'
# (not grep -q: it stops at the first match, and pipefail then counts the
# other grep as failed)
if grep -E "${image}" <<< "${files}" | grep -vE "${apart}" > /dev/null; then
    echo true
else
    echo false
fi
