#!/usr/bin/bash
# Tests of sterenn-start-watch, which goes back to the earlier version of
# the system when a new one never shows the login screen. It runs from a copy
# whose paths point into a temporary folder, with bootc, loginctl and
# systemctl replaced by stubs: nothing here touches the machine. By lint.sh.
set -euo pipefail
cd "$(dirname "$0")/.."

T="$(mktemp -d)"
trap 'rm -rf "${T}"' EXIT
LOG="${T}/log"
export LOG
mkdir -p "${T}/stubs"
stub() { # name [body]
    printf '#!/usr/bin/bash\necho "%s $*" >> "${LOG}"\n%s\n' "$1" "${2:-}" > "${T}/stubs/$1"
    chmod +x "${T}/stubs/$1"
}
# $BUSY: another program holds the lock on the versions, which bootc says
# first. $BROKEN: how many times it fails before its answer
stub bootc '[[ -z "${BROKEN:-}" ]] || (($(grep -c "^bootc" "${LOG}") > BROKEN)) || { echo "error: no lock" >&2; exit 1; }
[[ -z "${BUSY:-}" ]] || echo "${BUSY}"
printf "%s\n" "${BOOTC_STATUS}"'
# $SESSION: the class and the PAM service of what is on screen (none: black)
stub loginctl 'read -r class service <<<"${SESSION:-}"
case "$1" in
    show-seat) [[ -z "${class}" ]] || echo c1 ;;
    show-session) printf "Service=%s\nClass=%s\n" "${service}" "${class}" ;;
esac'
stub systemctl
stub grub2-set-bootflag
stub mount
stub sleep 'exec /usr/bin/sleep 0.05'
# "Go back", which sets the version running aside
stub helper '[[ "${FAILING:-}" != helper ]] || exit 1
echo "sha256:new 45.20261127" > "${HOLD}"'

export HOLD="${T}/update-hold"
sed -e "s|^STATE=/var/lib/sterenn/starts$|STATE=${T}/starts|" \
    -e "s|^HOLD=/var/lib/sterenn/update-hold$|HOLD=${HOLD}|" \
    -e "s|^HELPER=/usr/libexec/sterenn-updates-helper$|HELPER=${T}/stubs/helper|" \
    -e "s|^STEADY=15$|STEADY=1|" -e "s|^ENOUGH=1800$|ENOUGH=\${LEFT:-1800}|" -e "s|^FIRST_MINUTE=60$|FIRST_MINUTE=\${EARLY:-0}|" \
    system_files/usr/libexec/sterenn-start-watch > "${T}/watch"
chmod +x "${T}/watch"
if grep -nE '(^|[ ="])/(var|usr/libexec)/' "${T}/watch" | grep -v '^[0-9]*:#'; then
    echo "check-start-watch.sh: a system path is left in the copy (above)" >&2
    exit 1
fi

failures=0
pass=0
check() { # what, then the condition's command
    if "${@:2}"; then
        pass=$((pass + 1))
    else
        echo "FAIL: $1: exit ${status}, ${output:-no output}, tried $(cat "${T}/starts/tried" 2>&1)" >&2
        failures=$((failures + 1))
    fi
}
status_json() { # running, earlier [the earlier one starts next: true]
    jq -n --arg running "$1" --arg earlier "$2" --argjson queued "${3:-false}" '{status: {
        booted: {image: {imageDigest: $running, version: "45.20261127"}}, staged: null,
        rollback: (if $earlier == "" then null else {image: {imageDigest: $earlier, version: "45.20261126"}} end),
        rollbackQueued: $queued}}'
}
# A start of the system, turned off after 1.5 seconds unless it ends first
start() {
    : > "${LOG}"
    status=0
    output="$(PATH="${T}/stubs:${PATH}" timeout --preserve-status 1.5 "${T}/watch" 2>&1)" || status=$?
}
logged() { grep -qxF -- "$1" "${LOG}"; }
tried() { [[ "$(cat "${T}/starts/tried" 2>/dev/null)" == "$1" ]]; }
good() { [[ "$(tr '\n' ' ' < "${T}/starts/good")" == "$1 " ]]; }
stays() { ! logged "helper rollback" && ! logged "systemctl reboot"; }

# The version running shows its login screen, then a desktop: noted once
BOOTC_STATUS="$(status_json sha256:old "")"
export BOOTC_STATUS
SESSION="greeter greetd" start
check "the login screen is a start that went well" good "sha256:old"
check "the boot menu stays hidden" logged "grub2-set-bootflag boot_success"
check "/boot is made writable for it" logged "mount -o remount,rw /boot"
check "nothing left on the count" test ! -e "${T}/starts/tried"
SESSION="user greetd" start
check "noted once" good "sha256:old"

# A new version stays on a black screen: the third start goes back
BOOTC_STATUS="$(status_json sha256:new sha256:old)"
start
check "a failed start" tried "sha256:new 1"
check "the boot menu shows after it" stays
SESSION="user login" start
check "a text console is no login screen" tried "sha256:new 2"
start
check "the third start goes back" logged "helper rollback"
check "and restarts" logged "systemctl reboot"
check "the Update page can say why" grep -qx "sha256:new 45.20261127 by-itself" "${HOLD}"
check "the count starts again" test ! -e "${T}/starts/tried"

# Another program looks at the versions during a start, or bootc fails
rm -f "${HOLD}"
export BUSY BROKEN
BUSY="Waiting for sysroot lock..." start
check "counted when bootc waits first" tried "sha256:new 1"
check "what bootc waits for is in the journal" grep -q "Waiting for sysroot lock" <<<"${output}"
BROKEN=2 start
check "asked again when bootc fails" tried "sha256:new 2"
echo "sha256:new 1" > "${T}/starts/tried"
BROKEN=99 start
check "nothing changes without an answer" tried "sha256:new 1"
check "and the journal says so" grep -q "not counted" <<<"${output}"
rm -f "${T}/starts/tried"

# Someone works in a text console: it ends by itself, and the start counts
LEFT=1 SESSION="user login" start
check "not looked for all day" test "${status}" == 0
check "that start still counts" tried "sha256:new 1"
rm -f "${T}/starts/tried"

# A start turned off in its first minute does not count
rm -f "${HOLD}"
EARLY=60 start
check "turned off at once" tried "sha256:new 0"
# A login screen after one failed start: the version stays
start
SESSION="greeter greetd" start
check "a new version that went well" good "sha256:old sha256:new"
start
check "it is not counted any more" test ! -e "${T}/starts/tried"
# Its good start could not be noted (a full disk): nothing left on the count
echo "sha256:old" > "${T}/starts/good"
mkdir "${T}/starts/good.new"
SESSION="greeter greetd" start
check "a good start not noted" test ! -e "${T}/starts/tried"
rmdir "${T}/starts/good.new"

# Never to a version that did not go well here, that was set aside, that
# starts next anyway, or that is not there
echo "sha256:other" > "${T}/starts/good"
echo "sha256:new 2" > "${T}/starts/tried"
start
check "the earlier version never went well" stays
echo "sha256:old" > "${T}/starts/good"
echo "sha256:old 45.20261126" > "${HOLD}"
start
check "the earlier version was set aside" stays
rm -f "${HOLD}"
BOOTC_STATUS="$(status_json sha256:new sha256:old true)" start
check "the earlier version starts next" stays
BOOTC_STATUS="$(status_json sha256:new "")" start
check "no earlier version" stays
# Noted by a newer version, with a word more
echo "sha256:new 1 word" > "${T}/starts/tried"
start
check "a newer version's note" tried "sha256:new 2"
# Going back fails: the start goes on, and counts
echo "sha256:new 2" > "${T}/starts/tried"
FAILING=helper start
check "going back was tried" logged "helper rollback"
check "no restart when it failed" test -z "$(grep "systemctl reboot" "${LOG}")"
check "that start counts" tried "sha256:new 3"

echo "start watch: ${pass} checks passed, ${failures} failed"
((failures == 0))
