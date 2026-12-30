#!/usr/bin/bash
# Checks of the root helpers started twice at the same moment, by two people
# or two windows (tests/check-helpers.sh): what is on the disk afterwards is
# what one after the other gives, in either order, and no temporary file is
# left. ROUNDS: how many times, each with another start for the second one
# (.github/workflows/test-measures.yml, every week)
# shellcheck source=tests/helpers/common.sh
source "$(dirname "$0")/common.sh"

export UID_bob=1001 UID_lea=1002 GROUPS_marie=wheel PKEXEC_UID=1000
(( ${ROUNDS:-1} > 0 )) || { echo "twice: ${ROUNDS} rounds try nothing" >&2; exit 1; }
KEPT=(rules state hold icons pictures fstab bootc-state)
rules='{"limit":{"enabled":true,"weekdays":60,"weekend":60},"bedtime":{"enabled":false,"start":1260,"end":420},"web_filter":true}'

# The versions as bootc keeps them: each rollback turns their order round, one
# at a time. Slow enough for two that read the same state
stub bootc '[[ "$1" == rollback ]] || exit 0
exec {lock}>"${T}/sysroot"; flock "${lock}"; [[ -z "${SLOW:-}" ]] || sleep 0.2
[[ -s "${T}/bootc-state" ]] && : > "${T}/bootc-state" || echo turned > "${T}/bootc-state"'
stub sterenn-bootc '[[ "$1" == status ]] || exit 0
queued=false; [[ ! -s "${T}/bootc-state" ]] || queued=true
jq --argjson queued "${queued}" ".status.rollbackQueued = \$queued" <<<"${BOOTC_STATUS}"'
BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable sha256:previous)"
export BOOTC_STATUS

# What the helpers keep, as it is before each try
scene() {
    rm -rf "${KEPT[@]/#/${T}/}" "${T}/one-by-one"
    mkdir -p "${T}"/{rules,state,hold,icons,pictures}
    for child in bob lea; do echo "${rules}" > "${T}/rules/${child}.json"; done
    printf 'UUID=AAAA-BBBB / ext4 defaults 0 1\n' > "${T}/fstab"
    for disk in 1111-AAAA:Games 2222-BBBB:Films; do
        printf 'UUID=%s %s/mnt/%s ext4 nofail,x-sterenn-disk 0 0\n' "${disk%:*}" "${T}" "${disk#*:}" >> "${T}/fstab"
    done
    printf 'Icon=%s/faces/rocket.png\n' "${T}" > "${T}/accounts/lea"
    : > "${T}/bootc-state"
}
# Its files and what they hold, without the time a grant was given at
kept() {
    (cd "${T}" && find "${KEPT[@]}" -type f | LC_ALL=C sort | while IFS= read -r file; do
        printf '== %s %s\n' "${file}" "$(/usr/bin/stat -c %a "${file}")"
        sed -E 's/^1[0-9]{9} //' "${file}"
    done)
}
# Usage: twice "helper args" "helper args"
twice() {
    local round one other orders=() pair
    for pair in "$1|$2" "$2|$1"; do
        scene
        for one in "${pair%|*}" "${pair#*|}"; do
            # shellcheck disable=SC2086 # a helper and its arguments
            run ${one}
            [[ "${status}" == 0 ]] || fail "${one}, alone: ${output}"
        done
        orders+=("$(kept)")
    done
    for (( round = 0; round < ${ROUNDS:-1}; round++ )); do
        scene
        DELAY="0.$(( round * 37 % 60 / 10 ))$(( round * 37 % 10 ))" both "$1" "$2"
        other="$(kept)"
        if [[ "${status}" != 0 || ( "${other}" != "${orders[0]}" && "${other}" != "${orders[1]}" ) ]] || ! tidy; then
            fail "$1 and $2 at once (round ${round}): ${output}
$(diff <(printf '%s\n' "${orders[0]}") <(printf '%s\n' "${other}"))"
            return
        fi
    done
    ok
}

# (what "set" reads)
echo "${rules}" > "${T}/input"
INPUT="${T}/input"
twice "sterenn-updates-helper rollback" "sterenn-updates-helper rollback"
twice "sterenn-parental-helper allow bob site a.example" "sterenn-parental-helper allow bob site b.example"
twice "sterenn-parental-helper allow bob site a.example" "sterenn-parental-helper allow lea app org.gnome.Chess"
twice "sterenn-parental-helper allow bob site a.example" "sterenn-parental-helper set bob"
# (a window that read the rules before: both changes stay, in either order)
printf '%s\n' "${rules/60/90}" "${rules}" > "${T}/input"
twice "sterenn-parental-helper allow bob site a.example" "sterenn-parental-helper set bob"
jq -e '.sites.allowed == ["a.example"] and .limit.weekdays == 90' "${T}/rules/bob.json" >/dev/null \
    && ok || fail "a site allowed while a window saves: $(cat "${T}/rules/bob.json")"
twice "sterenn-parental-extend bob 15" "sterenn-parental-extend bob 45"
twice "sterenn-tools-helper disks 1111-AAAA=off" "sterenn-tools-helper disks 2222-BBBB=off"
twice "sterenn-tools-helper disks 1111-AAAA=off" "sterenn-tools-helper disks 1111-AAAA=off"

# Going back while an update is under way, at each of its steps: the earlier
# version starts next, and the update puts nothing before it. The versions as
# bootc keeps them, in a file, with the real sterenn-bootc under the helper
versions="${T}/versions"
stub bootc 'keep() { jq "$1" "${T}/versions" > "${T}/versions.new" && mv "${T}/versions.new" "${T}/versions"; }
exec {sysroot}>"${T}/sysroot"; flock "${sysroot}"
case "$*" in
    "status --json") cat "${T}/versions" ;;
    "upgrade --check") sleep 0.3
        printf "Update available for: ghcr.io/sterenn-os/sterenn:stable\n  Version: 45.20261129\n  Digest: sha256:newer\n" ;;
    upgrade*) echo "{\"task\":\"pulling\"}" >&3; sleep 0.4; echo "{\"task\":\"staging\"}" >&3; sleep 0.4
        keep ".status.staged = {image: {image: .status.booted.image.image, imageDigest: \"sha256:newer\", version: \"45.20261129\"}}"
        echo staged >> "${LOG}" ;;
    rollback) keep ".status.rollbackQueued |= not | .status.staged = null" ;;
esac'
stub systemctl '[[ "$1 $2" != "stop uupd.service" ]] || kill -- "-$(cat "${T}/update")"'
sed -i "s|${STUBS}/sterenn-bootc|${T}/sterenn-bootc|" "${T}/sterenn-updates-helper"
sed -i -e "s|${T}/bootc-hold|${T}/hold/update-hold|" -e "s|${T}/bootc-dropped|${T}/hold/update-dropped|" "${T}/sterenn-bootc"
for delay in 0 0.2 0.5 0.8 1.2 1.6 2; do
    rm -rf "${T}/hold"
    mkdir -p "${T}/hold"
    printf '%s\n' "${BOOTC_STATUS}" > "${versions}"
    : > "${LOG}"
    PATH="${STUBS}:${PATH}" setsid "${T}/sterenn-bootc" upgrade --quiet > /dev/null 2>&1 &
    update=$!
    echo "${update}" > "${T}/update"
    /usr/bin/sleep "${delay}"
    status=0
    output="$(PATH="${STUBS}:${PATH}" LOCK_WAIT=30 "${T}/sterenn-updates-helper" rollback 2>&1)" || status=$?
    wait "${update}" 2>/dev/null || true
    { [[ "${status}" == 0 && "$(cat "${T}/hold/update-hold")" == "sha256:booted 45.20261127" ]] \
        && jq -e '.status.rollbackQueued and .status.staged == null' "${versions}" > /dev/null \
        && if logged staged; then [[ "$(cat "${T}/hold/update-dropped")" == "sha256:newer 45.20261129" ]]; fi; } \
        && ok || fail "rollback ${delay} s after the start of an update: ${output} $(jq -c .status "${versions}") $(cat "${LOG}")"
done
# (an update stopped while it asked bootc leaves a file in /run until the restart)
rm -f "${T}/run"/*

twice "sterenn-login-pictures" "sterenn-login-pictures"

# The same child added twice: one account, and the second parent is told
stub useradd 'sleep "${SLOW:-0}"; echo "${@: -1}" >> "${T}/created"'
printf 'secret\n%s\n' "${rules}" > "${T}/input"
for (( round = 0; round < ${ROUNDS:-1}; round++ )); do
    scene
    rm -f "${T}/created" "${T}/rules/lea.json"
    UID_lea="" DELAY="0.$(( round * 37 % 60 / 10 ))$(( round * 37 % 10 ))" \
        both "sterenn-parental-helper add-child lea Lea" "sterenn-parental-helper add-child lea Lea"
    { [[ "${status}" == 1 && "$(grep -c '^useradd ' "${LOG}")" == 1 && -s "${T}/rules/lea.json" ]] \
        && says "Account lea created." && says "An account named lea exists already."; } \
        && ok || fail "a child added twice (round ${round}): ${output}"
done

finish
