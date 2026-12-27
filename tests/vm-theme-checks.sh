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

# What a program opened now reads
scheme() { gsettings get org.gnome.desktop.interface color-scheme; }

again=0
wrong=0
for _ in {1..8}; do
    for theme in light dark; do
        : >"${told}"
        output="$(ujust toggle-dark-mode "${theme}" </dev/null 2>&1)" \
            || { echo "FAIL ujust toggle-dark-mode ${theme}: ${output}"; exit 0; }
        for _ in {1..50}; do
            [[ "$(scheme)" == "'prefer-${theme}'" ]] && break
            sleep 0.2
        done
        # The old theme can come after the new one
        sleep 1
        [[ "$(scheme)" == "'prefer-${theme}'" ]] || wrong=$((wrong + 1))
        if grep -v "prefer-${theme}" "${told}"; then again=$((again + 1)); fi
    done
done
((wrong == 0)) || echo "FAIL GTK does not have the new theme at ${wrong} of 16 changes"
((again == 0)) || echo "FAIL GTK was told the old theme again at ${again} of 16 changes"
echo "16 changes of theme: ${wrong} not followed, ${again} with the old theme again"
