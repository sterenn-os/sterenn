#!/usr/bin/bash
# Tests of the scripts that run as root (system_files/usr/libexec). The
# helpers started through pkexec are the privilege boundary: whatever the
# calling user passes, one must only do the few changes it documents.
#
# One file per helper in tests/helpers, startup.sh for small services, all
# at once, each in its own temporary folder with stubs (common.sh). Run by
# tests/lint.sh. tests/shell-mutants.py measures what they notice.
set -euo pipefail
cd "$(dirname "$0")/.."

T="$(mktemp -d)"
trap 'rm -rf "${T}"' EXIT
failures=0
declare -A running
for file in tests/helpers/*.sh; do
    name="$(basename "${file}" .sh)"
    [[ "${name}" != common ]] || continue
    "${file}" > "${T}/${name}" 2>&1 &
    running["${name}"]=$!
done
for name in "${!running[@]}"; do
    wait "${running[${name}]}" || failures=$((failures + 1))
    cat "${T}/${name}"
done

((failures == 0)) || { echo "helpers: ${failures} failed" >&2; exit 1; }
