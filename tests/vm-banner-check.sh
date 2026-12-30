#!/usr/bin/bash
# The terminal's welcome message as a terminal opened on the desktop of user
# $1 prints it: in the environment of that user's session, read from its
# panel. And the desktop portal of that session, which gives applications the
# accent color, and does not answer in a session started without COSMIC's.
# Run as root in the test virtual machine (vm-lib.sh, banner_check). Prints
# what both did, and one "FAIL <reason>" line per problem. Always exits 0.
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

# An image older than the message does not have it
if [[ -x /usr/bin/sterenn-welcome ]]; then
    start="$(ms)"
    message="$(as_user timeout 30 sterenn-welcome 2>&1)"
    echo "Welcome message printed in $(( $(ms) - start )) ms"
    [[ "${message}" == *sterenn-os.org/*"ujust --choose"* ]] || echo "FAIL the terminal's welcome message is not right: ${message}"
else
    echo "sterenn-welcome: not in this image"
fi

echo "Session: $(printf '%s\n' "${session_env[@]}" | grep -aE '^(XDG_CURRENT_DESKTOP|DBUS_SESSION_BUS_ADDRESS)=' | xargs)"
start="$(ms)"
accent="$(as_user timeout 10 busctl --user call org.freedesktop.portal.Desktop /org/freedesktop/portal/desktop \
    org.freedesktop.portal.Settings ReadOne ss org.freedesktop.appearance accent-color 2>&1)"
echo "Portal accent color: ${accent} ($(( $(ms) - start )) ms)"
[[ "${accent}" == "v (ddd) "* ]] || echo "FAIL the desktop portal gives no accent color"
as_user systemctl --user --no-pager --lines=0 status graphical-session.target \
    xdg-desktop-portal.service 2>&1 | grep -aE '●|×|Active:' || true
exit 0
