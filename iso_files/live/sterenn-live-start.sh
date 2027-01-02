#!/usr/bin/bash
# Live session only: the live user's first session, which greetd starts by
# itself (configure_live_iso.sh). First the language screen, alone in a
# compositor of its own, then the desktop in the language chosen there.
# Without the screen, or when it fails, the desktop starts all the same, in
# the system's language. After a new language from the welcome tour
# (sterenn-live-restart), the choice is kept and the screen is skipped.
set -uo pipefail

# What the compositor writes goes to the journal: the console shows between
# the language screen and the desktop
exec &> >(systemd-cat --identifier=sterenn-live-start)

chosen="${XDG_CONFIG_HOME:-${HOME}/.config}/sterenn/live-language"
if [[ ! -s "${chosen}" && -x /usr/libexec/sterenn-tour ]]; then
    # The compositor stops after its program only when something else wakes
    # it, a key or the pointer: the program ends it instead. (with INT, which
    # bash does not report on the console)
    # shellcheck disable=SC2016 # the program's own PPID, the compositor
    cosmic-comp /usr/bin/bash -c '/usr/libexec/sterenn-tour --live-start \
        || echo "The language screen ended with an error: the desktop starts as it is" >&2
        kill -INT "${PPID}"'
fi

# The language kept by the screen (its LANG value), else the system's
lang="$(head -n 1 "${chosen}" 2>/dev/null || true)"
if [[ -z "${lang}" && -r /etc/locale.conf ]]; then
    lang="$(. /etc/locale.conf && echo "${LANG:-}")"
fi
export LANG="${lang:-en_US.UTF-8}"
unset LANGUAGE LC_ALL LC_MESSAGES
# The same for what systemd and D-Bus start: the portals, the apps, and the
# installer (liveinst takes the user's systemd environment back after pkexec)
systemctl --user unset-environment LANGUAGE LC_ALL LC_MESSAGES || true
systemctl --user set-environment "LANG=${LANG}" || true
dbus-update-activation-environment --systemd LANG || true
exec start-cosmic "$@"
