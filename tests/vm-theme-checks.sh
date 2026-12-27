#!/usr/bin/bash
# The theme changed back and forth in an open session, run as the test user
# by tests/vm-boot-test.sh, with the session's environment (COSMIC keeps
# GTK's settings in a database of its own, DCONF_PROFILE): GTK is told the
# new theme at each change, and never the old one again, which could come
# last and leave an open window with it. `ujust toggle-dark-mode` writes the
# setting as the apps do (write_whole in system.rs). Prints one
# "FAIL <reason>" line per problem.
set -uo pipefail

told="$(mktemp)" || { echo "FAIL no temporary file"; exit 0; }
gsettings monitor org.gnome.desktop.interface color-scheme >>"${told}" &
trap 'kill %1; rm -f "${told}"' EXIT
sleep 1

again=0
silent=0
for _ in {1..8}; do
    for theme in light dark; do
        : >"${told}"
        output="$(ujust toggle-dark-mode "${theme}" </dev/null 2>&1)" \
            || { echo "FAIL ujust toggle-dark-mode ${theme}: ${output}"; exit 0; }
        for _ in {1..50}; do
            grep -q "prefer-${theme}" "${told}" && break
            sleep 0.2
        done
        # The old theme can come after the new one
        sleep 1
        grep -q "prefer-${theme}" "${told}" || silent=$((silent + 1))
        if grep -v "prefer-${theme}" "${told}"; then again=$((again + 1)); fi
    done
done
((silent == 0)) || echo "FAIL GTK was not told the new theme at ${silent} of 16 changes"
((again == 0)) || echo "FAIL GTK was told the old theme again at ${again} of 16 changes"
echo "16 changes of theme: ${silent} not told, ${again} with the old theme again"
