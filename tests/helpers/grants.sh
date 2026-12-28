#!/usr/bin/bash
# Checks of what a child's own session can start: sterenn-parental-extend,
# sterenn-parental-extend-code and sterenn-parental-ask (tests/check-helpers.sh)
# shellcheck source=tests/helpers/common.sh
source "$(dirname "$0")/common.sh"

# Anything else is refused before any change
refused sterenn-parental-ask
refused sterenn-parental-ask bob site
refused sterenn-parental-ask bob web scratch.mit.edu
refused sterenn-parental-ask bob site scratch.mit.edu now
refused sterenn-parental-extend
refused sterenn-parental-extend bob
refused sterenn-parental-extend bob 4
refused sterenn-parental-extend bob 241
refused sterenn-parental-extend bob 05
refused sterenn-parental-extend bob 10 forever
refused sterenn-parental-extend bob day late
refused sterenn-parental-extend bob allow web scratch.mit.edu
refused sterenn-parental-extend bob allow site

# --- sterenn-parental-extend -------------------------------------------------
# bob is a child, whose parents chose the code 2468
mkdir -p "${T}/state" "${T}/rules"
echo '{}' > "${T}/rules/bob.json"
echo 2468 > "${T}/rules/code.hash"
now="$(date +%s)"
# Three days old, an hour old, and given while the clock was a month ahead:
# it could be behind now, only what is old goes
printf '%s 30 bedtime\n%s 0\n%s 0\n' "$((now - 3 * 86400))" "$((now - 3600))" "$((now + 30 * 86400))" \
    > "${T}/state/bob.extra"
run sterenn-parental-extend bob 30 late
mapfile -t lines < "${T}/state/bob.extra"
{ [[ "${status}" == 0 && "${#lines[@]}" == 3 && "${lines[0]}" == "$((now - 3600)) 0" \
    && "${lines[1]}" == "$((now + 30 * 86400)) 0" \
    && "${lines[2]}" =~ ^[0-9]+\ 30\ late\ $(date +%F)$ && "${output}" == "bob: 30 more minutes." ]] \
    && logged "sterenn-parental-daemon answer bob time 30-late today here" && ! grep -q "^held" "${LOG}"; } \
    && ok || fail "extend bob 30 late: ${output} ${lines[*]}"
{ [[ "$(stat -c %a "${T}/state/bob.extra")" == 640 ]] && ! grep -q "^chgrp" "${LOG}" && logged "chown root:wheel ${T}/state/bob.extra.tmp" \
    && logged "setfacl -m u:bob:r ${T}/state/bob.extra.tmp"; } && ok || fail "rights of bob's grants: $(cat "${LOG}")"
# Two at the same moment: both count
both "sterenn-parental-extend bob 15" "sterenn-parental-extend bob 45"
{ [[ "${status}" == 0 && "$(tail -n 2 "${T}/state/bob.extra" | cut -d ' ' -f 2 | sort | xargs)" == "15 45" \
    && "$(/usr/bin/stat -c %a "${T}/locks/parental-requests-bob.lock")" == 600 ]]; } \
    && ok || fail "two at once: ${output} $(cat "${T}/state/bob.extra")"
# No lock can be made (/run is full): given all the same
mv "${T}/locks" "${T}/locks.kept"
touch "${T}/locks"
run sterenn-parental-extend bob 20
{ [[ "${status}" == 0 && "$(tail -n 1 "${T}/state/bob.extra" | cut -d ' ' -f 2)" == 20 ]]; } \
    && ok || fail "extend without a lock: ${output}"
rm "${T}/locks"
mv "${T}/locks.kept" "${T}/locks"
exec {held}>"${T}/locks/parental-requests-bob.lock"
flock "${held}"
run sterenn-parental-extend bob 25
exec {held}>&-
{ [[ "${status}" == 0 && "$(tail -n 1 "${T}/state/bob.extra" | cut -d ' ' -f 2)" == 25 ]] \
    && says "bob: more time given without the lock"; } && ok || fail "extend while the lock is held: ${output}"
run sterenn-parental-extend bob day
{ [[ "$(tail -n 1 "${T}/state/bob.extra")" =~ ^[0-9]+\ 0\ $(date +%F)$ && "${output}" == "bob: no limit today." ]] \
    && logged "sterenn-parental-daemon answer bob time day today here"; } && ok || fail "extend bob day: ${output}"
# The least and the most, the first ones of all, from an account that lets
# nobody read what it writes
mv "${T}/state" "${T}/state.kept"
rm "${T}/named"
umask 077
for minutes in 5 240; do
    run sterenn-parental-extend bob "${minutes}"
    { [[ "${status}" == 0 && "${output}" == "bob: ${minutes} more minutes." ]] \
        && logged "sterenn-parental-daemon answer bob time ${minutes} today here" \
        && [[ "$(/usr/bin/stat -c %a "${T}/state" "${T}/named" | xargs)" == "755 644" ]]; } \
        && ok || fail "extend bob ${minutes}: ${output}"
done
umask 022
rm -r "${T}/state"
mv "${T}/state.kept" "${T}/state"
# Without ACLs, read through bob's own group, when it can be. The time is
# given even when the service does not answer the request
for failing in setfacl "setfacl chgrp answer"; do
    FAILING="${failing}" run sterenn-parental-extend bob 30
    { [[ "${status}" == 0 && "${output}" == "bob: 30 more minutes." ]] \
        && logged "chgrp bob ${T}/state/bob.extra.tmp" && [[ "$(stat -c %a "${T}/state/bob.extra")" == 640 ]]; } \
        && ok || fail "extend, failing ${failing}: ${output}"
done
# What the child asked for, allowed until midnight with a parent's password
run sterenn-parental-extend bob allow app com.discordapp.Discord
{ [[ "${status}" == 0 ]] && logged "sterenn-parental-daemon answer bob app com.discordapp.Discord today here"; } \
    && ok || fail "extend bob allow: ${output}"
for user in lea ../bob; do
    run sterenn-parental-extend "${user}" 30
    { [[ "${status}" == 1 ]] && [[ ! -e "${T}/state/${user}.extra" ]]; } && ok || fail "extend ${user}: ${output}"
done

# --- sterenn-parental-extend-code --------------------------------------------
# Only for the account that runs it, through pkexec, then the code decides
export NAME_1001=bob
printf '2468\n' > "${T}/input"
INPUT="${T}/input" run sterenn-parental-extend-code bob 30
{ [[ "${status}" == 1 ]] && ! grep -q parental "${LOG}"; } && ok || fail "extend-code without pkexec: ${output}"
PKEXEC_UID=1001 INPUT="${T}/input" run sterenn-parental-extend-code lea 30
{ [[ "${status}" == 1 ]] && ! grep -q parental "${LOG}"; } && ok || fail "extend-code for another account: ${output}"
lines_before="$(wc -l < "${T}/state/bob.extra")"
PKEXEC_UID=1001 INPUT="${T}/input" run sterenn-parental-extend-code bob 30
{ [[ "${status}" == 0 && "$(wc -l < "${T}/state/bob.extra")" == $((lines_before + 1)) ]] \
    && logged "sterenn-parental-daemon code-check bob"; } && ok || fail "extend-code with the code: ${output}"
printf '1357\n' > "${T}/input"
PKEXEC_UID=1001 INPUT="${T}/input" run sterenn-parental-extend-code bob 30
{ [[ "${status}" == 10 && "${output}" == 2 && "$(wc -l < "${T}/state/bob.extra")" == $((lines_before + 1)) ]]; } \
    && ok || fail "extend-code with a wrong code: ${status} ${output}"
# Or a parent's password, the parent chosen in the window
printf 'secret\n' > "${T}/input"
PKEXEC_UID=1001 INPUT="${T}/input" run sterenn-parental-extend-code --parent marie bob 30
{ [[ "${status}" == 0 && "$(wc -l < "${T}/state/bob.extra")" == $((lines_before + 2)) ]] \
    && logged "sterenn-parental-daemon password-check bob marie"; } && ok || fail "extend-code with a password: ${output}"
PKEXEC_UID=1001 INPUT="${T}/input" run sterenn-parental-extend-code --parent alex bob 30
{ [[ "${status}" == 10 && "$(wc -l < "${T}/state/bob.extra")" == $((lines_before + 2)) ]]; } \
    && ok || fail "extend-code with another parent's password: ${status} ${output}"
PKEXEC_UID=1001 INPUT="${T}/input" run sterenn-parental-extend-code --parent marie lea 30
{ [[ "${status}" == 1 ]] && ! grep -q parental "${LOG}"; } && ok || fail "extend-code with a password for another account: ${output}"
# A site the child asked for, allowed until midnight on its own screen
printf '2468\n' > "${T}/input"
PKEXEC_UID=1001 INPUT="${T}/input" run sterenn-parental-extend-code bob allow site scratch.mit.edu
{ [[ "${status}" == 0 ]] && logged "sterenn-parental-daemon code-check bob" \
    && logged "sterenn-parental-daemon answer bob site scratch.mit.edu today here"; } \
    && ok || fail "extend-code allow: ${output}"
# ... its name on the line before the code
printf 'scratch.mit.edu\n2468\n' > "${T}/input"
PKEXEC_UID=1001 INPUT="${T}/input" run sterenn-parental-extend-code bob allow site -
{ [[ "${status}" == 0 ]] && logged "sterenn-parental-daemon code-check bob" \
    && logged "sterenn-parental-daemon answer bob site - today here" && named scratch.mit.edu; } \
    && ok || fail "extend-code allow, the name on the input: ${output}"
printf 'scratch.mit.edu\n1357\n' > "${T}/input"
PKEXEC_UID=1001 INPUT="${T}/input" run sterenn-parental-extend-code bob allow site -
{ [[ "${status}" == 10 ]] && ! grep -q "answer" "${LOG}"; } \
    && ok || fail "extend-code allow with a wrong code, the name on the input: ${output}"
printf '1357\n' > "${T}/input"
PKEXEC_UID=1001 INPUT="${T}/input" run sterenn-parental-extend-code bob allow site scratch.mit.edu
{ [[ "${status}" == 10 ]] && ! grep -q "answer" "${LOG}"; } && ok || fail "extend-code allow with a wrong code: ${output}"
# When a code, and a password, can be typed again: for that account alone,
# and nothing given
run sterenn-parental-extend-code --waits bob
{ [[ "${status}" == 1 ]] && ! grep -q parental "${LOG}"; } && ok || fail "extend-code --waits without pkexec: ${output}"
PKEXEC_UID=1001 run sterenn-parental-extend-code --waits lea
{ [[ "${status}" == 1 ]] && ! grep -q parental "${LOG}"; } && ok || fail "extend-code --waits for another account: ${output}"
lines_before="$(wc -l < "${T}/state/bob.extra")"
PKEXEC_UID=1001 run sterenn-parental-extend-code --waits bob
{ [[ "${status}" == 0 && "${output}" == "0 1700000000" && "$(wc -l < "${T}/state/bob.extra")" == "${lines_before}" ]] \
    && logged "sterenn-parental-daemon code-waits" && ! grep -q "code-check\|answer" "${LOG}"; } \
    && ok || fail "extend-code --waits: ${status} ${output}"

# --- sterenn-parental-ask ----------------------------------------------------
# Only for the account that runs it, through pkexec. The service decides
run sterenn-parental-ask bob site scratch.mit.edu
{ [[ "${status}" == 1 ]] && ! grep -q parental "${LOG}"; } && ok || fail "ask without pkexec: ${output}"
PKEXEC_UID=1001 run sterenn-parental-ask lea site scratch.mit.edu
{ [[ "${status}" == 1 ]] && ! grep -q parental "${LOG}"; } && ok || fail "ask for another account: ${output}"
PKEXEC_UID=1001 run sterenn-parental-ask bob app com.discordapp.Discord
{ [[ "${status}" == 0 ]] && logged "sterenn-parental-daemon ask bob app com.discordapp.Discord"; } \
    && ok || fail "ask: ${output}"

finish
