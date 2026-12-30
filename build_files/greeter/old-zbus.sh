#!/usr/bin/bash
# The zbus versions in a Cargo.lock still open to RUSTSEC-2026-0740 (and
# RUSTSEC-2026-0724 before it): zbus 6 before 6.10.0, and zbus 5 before
# 5.19.2, one per line. Fails when there is none: zbus.patch is no longer
# needed.
# Usage: old-zbus.sh <Cargo.lock>
set -euo pipefail

awk '
    /^name = "zbus"$/ {
        getline
        if ($1 != "version") next
        version = $3; gsub(/"/, "", version)
        split(version, part, ".")
        if ((part[1] == 6 && part[2] < 10) \
            || (part[1] == 5 && (part[2] < 19 || (part[2] == 19 && part[3] < 2))))
            print version
    }
' "$1" | grep .
