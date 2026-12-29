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
# $BUSY: a line before its answer. $BROKEN: how many times it fails before
# its answer. $SILENT: how many times it never ends. $LEAVES: it answers and
# leaves a program behind, which keeps its output open
stub bootc '(($(grep -c "^bootc" "${LOG}") > ${SILENT:-0})) || exec /usr/bin/sleep 30
[[ -z "${LEAVES:-}" ]] || /usr/bin/sleep 5 &
[[ -z "${BROKEN:-}" ]] || (($(grep -c "^bootc" "${LOG}") > BROKEN)) || { echo "error: no lock" >&2; exit 1; }
[[ -z "${BUSY:-}" ]] || echo "${BUSY}"
printf "%s\n" "${BOOTC_STATUS}"'
# $SESSION: the class and the PAM service of what is on screen (none: black,
# where asking for no session in particular gives the one asking). $CHANGES:
# another session at each look. $BRIEF: from the third look on, and gone after
# that many
stub loginctl 'read -r class service <<<"${SESSION:-}"
look="$(grep -c "show-seat" "${LOG}")"
[[ -z "${BRIEF:-}" ]] || ((look >= 3 && look < 3 + BRIEF)) || class=""
case "$1" in
    show-seat) [[ -z "${class}" ]] || echo "c${CHANGES:+${look}}" ;;
    show-session) [[ -n "$2" ]] || class=user
        printf "Service=%s\nClass=%s\n" "${service}" "${class}" ;;
esac'
stub systemctl
stub grub2-set-bootflag '[[ "${FAILING:-}" != menu ]]'
stub mount '[[ "${FAILING:-}" != menu ]]'
stub logger 'echo "$*" >&2'
# ($NAP: how long the pause between two looks at the screen lasts)
stub sleep 'exec /usr/bin/sleep "${NAP:-0.05}"'
# "Go back", which sets the version running aside
# ($FAILING: helper, unknown when nothing says whether it went back, or full
# when the note finds no room)
stub helper '[[ "${FAILING:-}" != helper ]] || exit 1
[[ "${FAILING:-}" == full ]] || echo "sha256:new 45.20261127${2:+ $2}" > "${HOLD}"
[[ "${FAILING:-}" != unknown ]] || exit 1'

export HOLD="${T}/update-hold"
# (tries of 0.2 seconds)
sed -e "s|^BOOTC=/usr/bin/bootc$|BOOTC=${T}/stubs/bootc|" -e "s|^STATUS_SECONDS=30$|STATUS_SECONDS=0.2|" \
    system_files/usr/libexec/sterenn-bootc > "${T}/sterenn-bootc"
chmod +x "${T}/sterenn-bootc"
# (with $STAYS, the clock is the count of the looks, 5 seconds each)
looks='[[ -z "${STAYS:-}" ]] || { echo "$((5 * $(grep -c show-seat "${LOG}")))"; return; };'
looks="${looks//|/\\|}"
sed -e "s|^STATE=/var/lib/sterenn/starts$|STATE=${T}/starts|" \
    -e "s|^HOLD=/var/lib/sterenn/update-hold$|HOLD=${HOLD}|" \
    -e "s|^HELPER=/usr/libexec/sterenn-updates-helper$|HELPER=${T}/stubs/helper|" \
    -e "s|^BOOTC=/usr/libexec/sterenn-bootc$|BOOTC=${T}/sterenn-bootc|" \
    -e "s|^uptime() { |&[[ ! -e '${T}/closing' ]] \|\| /usr/bin/sleep 0.6; ${looks} |" \
    -e "s|^STEADY=15$|STEADY=\${STAYS:-1}|" -e "s|^ENOUGH=360$|ENOUGH=\${LEFT:-360}|" -e "s|^FIRST_MINUTE=60$|FIRST_MINUTE=\${EARLY:-0}|" \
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
stays() { ! logged "helper rollback by-itself" && ! logged "systemctl reboot"; }
says() { [[ "${output}" == *"$1"* ]]; }
quiet() { [[ "${status}" == 0 && -z "${output}" ]]; }

# The version running shows its login screen, then a desktop: noted once
BOOTC_STATUS="$(status_json sha256:old "")"
export BOOTC_STATUS
SESSION="greeter greetd" start
check "the login screen is a start that went well" good "sha256:old"
check "the boot menu stays hidden" logged "grub2-set-bootflag boot_success"
check "/boot is made writable for it" logged "mount -o remount,rw /boot"
check "nothing left on the count" test ! -e "${T}/starts/tried"
check "without a word" quiet
SESSION="user greetd" start
check "noted once" good "sha256:old"
# The clock is put right during the watch, an hour back: only the time that
# passes counts
cc -shared -fPIC -o "${T}/clock.so" -x c - <<'C'
#include <stddef.h>
#include <stdlib.h>
#include <sys/syscall.h>
#include <sys/time.h>
#include <time.h>
#include <unistd.h>
int clock_gettime(clockid_t clock, struct timespec *now)
{
    int failed = (int)syscall(SYS_clock_gettime, clock, now);
    const char *back = getenv("CLOCK_BACK");
    if ((clock == CLOCK_REALTIME || clock == CLOCK_REALTIME_COARSE) && back && now->tv_sec >= atoll(back))
        now->tv_sec -= 3600;
    return failed;
}
int gettimeofday(struct timeval *restrict now, void *restrict zone)
{
    struct timespec precise;
    (void)zone;
    clock_gettime(CLOCK_REALTIME, &precise);
    now->tv_sec = precise.tv_sec;
    now->tv_usec = precise.tv_nsec / 1000;
    return 0;
}
time_t time(time_t *now)
{
    struct timespec precise;
    clock_gettime(CLOCK_REALTIME, &precise);
    if (now)
        *now = precise.tv_sec;
    return precise.tv_sec;
}
C
back_soon() { echo "$(($(date +%s) + 1))"; }
test_clock() { LD_PRELOAD="${T}/clock.so" CLOCK_BACK="$1" bash -c 'echo "$(date +%s) ${EPOCHSECONDS}"'; }
read -r by_date by_bash <<<"$(test_clock 0)"
check "the clock of the test is an hour late" \
    test "$(($(date +%s) - by_date > 3500 && $(date +%s) - by_bash > 3500))" == 1
rm "${T}/starts/good"
LD_PRELOAD="${T}/clock.so" CLOCK_BACK="$(back_soon)" SESSION="greeter greetd" start
check "a start that went well while the clock went back" good "sha256:old"

# A new version stays on a black screen: the third start goes back
BOOTC_STATUS="$(status_json sha256:new sha256:old)"
start
check "a failed start" tried "sha256:new 1"
check "turned off, without a word" quiet
check "the boot menu shows after it" stays
SESSION="user login" start
check "a text console is no login screen" tried "sha256:new 2"
start
check "the third start goes back" logged "helper rollback by-itself"
check "and restarts" logged "systemctl reboot"
check "and says why" says "This version did not reach the login screen 2 times"
check "with nothing wrong" test "${status}" == 0
check "the Update page can say why" grep -qx "sha256:new 45.20261127 by-itself" "${HOLD}"
never_shown() { [[ "$(tr '\n' ' ' < "${T}/starts/never-shown")" == "$1 " ]]; }
check "Go back does not return to it" never_shown "sha256:new 45.20261127"
check "the count starts again" test ! -e "${T}/starts/tried"

# Turned off before that was noted (a power cut), or no room for it: the next
# start notes it, in the version it went back to. Not after a start or two
# only, nor when the version left still starts next (the boot menu)
back="$(status_json sha256:old sha256:new)"
missed() { rm -f "${T}/starts/never-shown"; echo "sha256:new ${1:-2}" > "${T}/starts/tried"; }
missed
BOOTC_STATUS="${back}" start
check "noted at the next start" never_shown "sha256:new 45.20261126"
check "once" test ! -e "${T}/starts/tried"
missed 1
BOOTC_STATUS="${back}" start
check "one failed start is not enough" test ! -e "${T}/starts/never-shown"
missed
BOOTC_STATUS="$(status_json sha256:old sha256:new true)" start
check "chosen in the boot menu" test ! -e "${T}/starts/never-shown"
check "the count stays" tried "sha256:new 2"
mkdir "${T}/starts/never-shown.new"
start
check "goes back with no room for the note" logged "systemctl reboot"
check "and says so" says "The version left could not be noted."
check "the count stays then" tried "sha256:new 2"
rmdir "${T}/starts/never-shown.new"
BOOTC_STATUS="${back}" start
check "noted once there is room" never_shown "sha256:new 45.20261126"
missed
BOOTC_STATUS="$(status_json sha256:old "")" start
check "a version that is gone is not noted" test ! -e "${T}/starts/never-shown"
missed
printf 'sha256:old\nsha256:new\n' > "${T}/starts/good"
BOOTC_STATUS="${back}" start
check "a version that went well in the end is not noted" test ! -e "${T}/starts/never-shown"
echo "sha256:old" > "${T}/starts/good"
missed
rm -f "${HOLD}"
FAILING=full BOOTC_STATUS="$(status_json sha256:new sha256:old)" start
check "noted when it could not be set aside" never_shown "sha256:new 45.20261127"

# Noted as long as it is on the disk, the next one left by itself too
echo "sha256:gone 45.20261120" >> "${T}/starts/never-shown"
three="$(jq '.status.otherDeployments = [{image: {imageDigest: "sha256:third"}}]' <<<"${BOOTC_STATUS}")"
echo "sha256:third 45.20261125" >> "${T}/starts/never-shown"
echo "sha256:new 2" > "${T}/starts/tried"
BOOTC_STATUS="${three}" start
check "the versions left by themselves" never_shown "sha256:third 45.20261125 sha256:new 45.20261127"
rm -f "${HOLD}"
cp "${T}/starts/never-shown" "${T}/never-shown"
mkdir "${T}/starts/never-shown.new"
SESSION="greeter greetd" BOOTC_STATUS="${three}" start
check "a list that cannot be written" test "${status}" == 0
rmdir "${T}/starts/never-shown.new"
cp "${T}/never-shown" "${T}/starts/never-shown"
echo "sha256:old" > "${T}/starts/good"
SESSION="greeter greetd" BOOTC_STATUS="${three}" start
check "one of them went well since" never_shown "sha256:third 45.20261125"
echo "sha256:new 45.20261127" >> "${T}/starts/never-shown"
SESSION="greeter greetd" BOOTC_STATUS="${three}" start
check "turned off between the two notes" never_shown "sha256:third 45.20261125"
check "and noted once" good "sha256:old sha256:new"
echo "sha256:old" > "${T}/starts/good"
SESSION="greeter greetd" start
check "none is on the disk any more" test ! -e "${T}/starts/never-shown"
echo "sha256:old" > "${T}/starts/good"

# bootc writes another line first, leaves a program behind, never ends or fails
rm -f "${HOLD}"
export BUSY BROKEN SILENT LEAVES
BUSY="Waiting for sysroot lock..." start
check "counted when bootc waits first" tried "sha256:new 1"
rm -f "${T}/starts/tried"
LEAVES=1 start
check "counted when bootc leaves a program behind" tried "sha256:new 1"
SILENT=2 start
check "asked again when bootc never ends" tried "sha256:new 2"
check "and the journal says so" grep -q "try 2: no answer (exit 124)" <<<"${output}"
SILENT=1 start
check "goes back all the same" logged "systemctl reboot"
rm -f "${HOLD}"
echo "sha256:new 1" > "${T}/starts/tried"
BROKEN=2 start
check "asked again when bootc fails" tried "sha256:new 2"
echo "sha256:new 1" > "${T}/starts/tried"
BROKEN=99 start
check "nothing changes without an answer" tried "sha256:new 1"
check "and the journal says so" grep -q "not counted" <<<"${output}"
SESSION="greeter greetd" BOOTC_STATUS='{"status": {"booted": null}}' start
check "nor with an answer without a version" tried "sha256:new 1"
check "which the journal says too" says "not counted"
check "no version is noted then" good "sha256:old"
EARLY=60 BOOTC_STATUS='{"status": {"booted": null}}' start
check "turned off then" test "${status}" == 0
check "nothing is taken off the count" tried "sha256:new 1"
rm -f "${T}/starts/tried"
# The count of another version, or one that is no number
for note in "sha256:other 5" "sha256:new x"; do
    echo "${note}" > "${T}/starts/tried"
    start
    check "a first start after \"${note}\"" tried "sha256:new 1"
    check "which stays" stays
done
rm -f "${T}/starts/tried"
# A screen that never stays the same
CHANGES=1 SESSION="user greetd" start
check "sessions that end at once" tried "sha256:new 1"
check "none went well" good "sha256:old"
rm -f "${T}/starts/tried"
# The login screen for 10 seconds, then for 15
STAYS=15 BRIEF=3 SESSION="greeter greetd" start
check "a login screen that goes away" tried "sha256:new 1"
check "is not a start that went well" good "sha256:old"
rm -f "${T}/starts/tried"
STAYS=15 BRIEF=4 SESSION="greeter greetd" start
check "a login screen that stays" good "sha256:old sha256:new"
echo "sha256:old" > "${T}/starts/good"
NAP=5 start
check "a pause between two looks" test "$(grep -c show-seat "${LOG}")" == 1
rm -f "${T}/starts/tried"
# A start that cannot be counted, wholly or not at all
mkdir -p "${T}/starts/tried.new"
start
check "a start not counted" test ! -e "${T}/starts/tried"
check "which the journal says" says "This start could not be counted."
rmdir "${T}/starts/tried.new"
stub mv '[[ "$*" != *starts/tried ]] || exit 1; exec /usr/bin/mv "$@"'
start
check "nothing left of a count that failed" test ! -e "${T}/starts/tried.new"
# ... nor is it taken off, even when it could be written again
stub mv '[[ "$*" != *starts/tried ]] || (($(grep -c "^mv.*starts/tried$" "${LOG}") > 1)) || exit 1
exec /usr/bin/mv "$@"'
EARLY=60 start
check "turned off after a start not counted" test ! -e "${T}/starts/tried"
rm "${T}/stubs/mv"

# Someone works in a text console: it ends by itself, and the start counts
LEFT=1 SESSION="user login" start
check "not looked for all day" test "${status}" == 0
check "but once" test "$(grep -c show-seat "${LOG}")" == 1
check "that start still counts" tried "sha256:new 1"
NAP=none LEFT=3 SESSION="user login" start
check "pauses that fail" test "${status} $(grep -c show-seat "${LOG}")" == "0 3"
check "nor is that one taken off" tried "sha256:new 2"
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
# (nor when a power cut kept its count)
echo "sha256:new 1" > "${T}/starts/tried"
start
check "a count left behind" test ! -e "${T}/starts/tried"
# Its good start could not be noted (a full disk): nothing left on the count
echo "sha256:old" > "${T}/starts/good"
mkdir "${T}/starts/good.new"
SESSION="greeter greetd" start
check "a good start not noted" test ! -e "${T}/starts/tried"
check "the journal says so" says "This start could not be noted."
rmdir "${T}/starts/good.new"
FAILING=menu SESSION="greeter greetd" start
check "the boot menu not hidden" says "The boot menu shows at the next start."
check "the start went well all the same" good "sha256:old sha256:new"

# Never to a version that did not go well here, that was set aside, that
# starts next anyway, or that is not there
echo "sha256:other" > "${T}/starts/good"
echo "sha256:new 2" > "${T}/starts/tried"
start
check "the earlier version never went well" stays
check "that start counts" tried "sha256:new 3"
echo "sha256:old" > "${T}/starts/good"
echo "sha256:old 45.20261126" > "${HOLD}"
start
check "the earlier version was set aside" stays
check "that start counts too" tried "sha256:new 4"
# (left to use this one again, it was not set aside)
echo "sha256:old 45.20261126 again" > "${HOLD}"
start
check "the earlier version left for this one" logged "helper rollback by-itself"
echo "sha256:new 4" > "${T}/starts/tried"
rm -f "${HOLD}" "${T}/starts/never-shown"
BOOTC_STATUS="$(status_json sha256:new sha256:old true)" start
check "the earlier version starts next" stays
check "that one also" tried "sha256:new 5"
# (an empty line in the note is no version)
echo >> "${T}/starts/good"
BOOTC_STATUS="$(status_json sha256:new "")" start
check "no earlier version" stays
echo "sha256:old" > "${T}/starts/good"
# Noted by a newer version, with a word more
echo "sha256:new 1 word" > "${T}/starts/tried"
start
check "a newer version's note" tried "sha256:new 2"
# Going back fails: the start goes on, and counts
echo "sha256:new 2" > "${T}/starts/tried"
FAILING=helper start
check "going back was tried" logged "helper rollback by-itself"
check "no restart when it failed" test -z "$(grep "systemctl reboot" "${LOG}")"
check "that start counts" tried "sha256:new 3"
rm -f "${HOLD}"
FAILING=unknown start
check "the Update page can say why, should it go back" grep -qx "sha256:new 45.20261127 by-itself" "${HOLD}"
check "and that start counts" tried "sha256:new 4"
rm -f "${HOLD}"

# Turned off as systemd does it: a signal to the program, then one to all it
# started since. "closing" makes what it starts then last long enough. It is
# turned off during a pause, as on a computer: bash can fail to run a trap
# while it reads "$(...)", and short pauses would make that happen
turned_off() {
    local pid
    echo "sha256:new 1" > "${T}/starts/tried"
    rm -f "${HOLD}"
    rm -f "${T}/closing"
    NAP=5 PATH="${T}/stubs:${PATH}" "${T}/watch" > /dev/null 2>&1 &
    pid=$!
    for ((i = 0; i < 50; i++)); do
        ! tried "sha256:new 2" || break
        sleep 0.1
    done
    sleep 0.5
    touch "${T}/closing"
    kill -TERM "${pid}"
    sleep 0.3
    pkill -TERM -P "${pid}" || true
    wait "${pid}" || true
    rm -f "${T}/closing"
}
EARLY=0 turned_off
check "a start of more than a minute counts" tried "sha256:new 2"
EARLY=60 turned_off
check "one turned off in its first minute does not" tried "sha256:new 1"
# Turned off just after the count is written
cat > "${T}/stubs/mv" <<'STUB'
#!/usr/bin/bash
/usr/bin/mv "$@"
if [[ "$*" == *starts/tried && ! -e "$0.done" ]]; then
    touch "$0.done"
    kill -TERM "${PPID}"
fi
STUB
chmod +x "${T}/stubs/mv"
echo "sha256:new 1" > "${T}/starts/tried"
EARLY=60 start
check "nor one turned off as it is counted" tried "sha256:new 1"
rm -f "${T}/stubs/mv"

echo "start watch: ${pass} checks passed, ${failures} failed"
((failures == 0))
