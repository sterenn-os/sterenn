#!/usr/bin/bash
# The zbus 6 versions before 6.9.0 (RUSTSEC-2026-0724) in a Cargo.lock, one
# per line. Fails when there is none: zbus.patch is no longer needed.
# Usage: old-zbus.sh <Cargo.lock>
set -euo pipefail

awk '/^name = "zbus"$/ { getline; if ($1 == "version") { gsub(/"/, "", $3); print $3 } }' "$1" \
    | grep -E '^6\.[0-8]\.'
