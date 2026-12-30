#!/usr/bin/bash
# Runs a command up to 3 times, 30 seconds apart: a registry or mirror that
# fails once must not cost a whole run.
#
# Usage: retry.sh <command> [arguments...]
# The command's output comes once it worked, and can be kept with $(...): what
# a failed try printed, such as GitHub's answer, goes to standard error with
# this script's own messages.
set -uo pipefail

said="$(mktemp)"
trap 'rm -f "${said}"' EXIT
for try in 1 2 3; do
    "$@" > "${said}" && { cat "${said}"; exit 0; }
    status=$?
    cat "${said}" >&2
    if (( try < 3 )); then
        echo "::warning::Try ${try} of 3 failed (exit ${status}), next one in 30 s: $*" >&2
        sleep 30
    fi
done
echo "::error::Failed 3 times: $*" >&2
exit "${status}"
