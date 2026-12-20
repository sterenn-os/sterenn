#!/usr/bin/bash
# Live session only, run as root through pkexec by the language screen
# (polkit rule 50-sterenn-live.rules): starts the trial session again, in
# the language just chosen. greetd runs its first session once per run
# file, so the file goes before greetd restarts. The work runs in a unit of
# its own, as ending the session also ends this script's process.
set -euo pipefail

user="${PKEXEC_UID:?run through pkexec}"
exec systemd-run --quiet --collect --no-block --unit=sterenn-live-restart \
    /usr/bin/bash -c "loginctl terminate-user ${user}; sleep 1; rm -f /run/greetd.run; systemctl restart greetd.service"
