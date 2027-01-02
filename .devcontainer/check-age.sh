#!/usr/bin/bash
# Says when the development container was made from other files than those of
# .devcontainer/ now: an editor does not build it again by itself, and its
# tools are then not those of CI. Only says so, as a branch may hold older
# files. By tests/lint.sh.
set -euo pipefail
cd "$(dirname "$0")"

# What the Containerfile keeps of this folder (a copy, for the tests)
made_from="${1:-/usr/local/share/sterenn-devcontainer}"
if [[ -d "${made_from}" ]] && ! diff -r "${made_from}" . >/dev/null; then
    echo "This container was made from other files than those of .devcontainer/ now: a check may miss a tool, or differ from CI's."
    echo "Build it again: \"Dev Containers: Rebuild Container\" in VS Code, or devcontainer up --remove-existing-container"
fi
