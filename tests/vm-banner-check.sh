#!/usr/bin/bash
# The terminal's welcome banner (uwelcome) as a terminal opened on the desktop
# of user $1 prints it: in the environment of that user's session, read from
# its panel. uwelcome colors commands and links with the accent color it asks
# the desktop portal for, and prints them in black when the portal gives no
# answer within 2 seconds.
# Run as root in the test virtual machine (vm-lib.sh, banner_check). Prints
# what the banner and the portal did, and one "FAIL <reason>" line per
# problem; always exits 0.
set -uo pipefail
user="$1"

pid="$(pgrep -u "${user}" -x cosmic-panel | head -n 1)"
if [[ -z "${pid}" ]]; then
    echo "FAIL ${user} has no COSMIC panel to take the session's environment from"
    exit 0
fi
mapfile -d '' session_env < "/proc/${pid}/environ"
as_user() { (cd / && runuser -u "${user}" -- env -i "${session_env[@]}" "$@"); }
ms() { echo $(( $(date +%s%N) / 1000000 )); }

start="$(ms)"
banner="$(as_user timeout 30 uwelcome 2>&1)"
echo "Banner printed in $(( $(ms) - start )) ms, text colors: $(grep -aoE '38;2;[0-9]+;[0-9]+;[0-9]+' <<< "${banner}" | sort | uniq -c | xargs)"
[[ -n "${banner}" ]] || echo "FAIL uwelcome printed nothing"
if grep -aq '38;2;0;0;0m' <<< "${banner}"; then
    echo "FAIL the welcome banner prints commands and links in black (no accent color from the desktop portal)"
fi

# The portal, as the session sees it
echo "Session bus: $(printf '%s\n' "${session_env[@]}" | grep -a '^DBUS_SESSION_BUS_ADDRESS=' || echo none)"
start="$(ms)"
accent="$(as_user timeout 10 busctl --user call org.freedesktop.portal.Desktop /org/freedesktop/portal/desktop \
    org.freedesktop.portal.Settings ReadOne ss org.freedesktop.appearance accent-color 2>&1)"
echo "Portal accent color: ${accent} ($(( $(ms) - start )) ms)"
as_user systemctl --user --no-pager --lines=0 status graphical-session.target \
    xdg-desktop-portal.service 2>&1 | grep -aE '●|×|Active:' || true
journalctl -b --no-pager -o short-monotonic -n 15 --user-unit 'xdg-desktop-portal*' 2>&1 \
    | grep -av '^-- ' || true
exit 0
