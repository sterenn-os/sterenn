#!/usr/bin/bash
# Runs a command up to 3 times, 30 seconds apart: a registry or mirror that
# fails once must not cost a whole run.
#
# Usage: retry.sh <command> [arguments...]
set -uo pipefail

for try in 1 2 3; do
    "$@" && exit 0
    status=$?
    if (( try < 3 )); then
        echo "::warning::Try ${try} of 3 failed (exit ${status}), next one in 30 s: $*"
        sleep 30
    fi
done
echo "::error::Failed 3 times: $*"
exit "${status}"
