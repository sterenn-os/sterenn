# shellcheck shell=bash
# A power cut, a full disk and a clock that jumps: the rules of a child and
# the time used hold, and so does the version that starts. And a first start
# without the internet: the apps come once it is there. For
# tests/vm-system-test.sh. The days themselves are counted by thousands in
# the unit tests (build_files/first_steps/src/parental_turn_days.rs).

RULES=/var/lib/sterenn/parental-rules
STATE=/var/lib/sterenn/parental-controls
STATUS="/usr/libexec/sterenn-parental-daemon status"
cuts=0

# shellcheck disable=SC2034 # Read by vm_start, for its first start
before_start() { VM_OFFLINE=1; }

# The Wi-Fi of a laptop is often chosen on the desktop, after its first start
first_start_offline() {
    local catalog=/var/lib/flatpak/appstream/flathub/x86_64/active
    log "A first start without the internet"
    wait_for 300 'systemctl is-active flatpak-preinstall.service' \
        || problem "a first start without the internet waits for the apps"
    vm "test ! -e ${catalog}" || problem "the machine already had the internet"
    cable_in
    # (an older image has no such script)
    in_image /usr/lib/NetworkManager/dispatcher.d/90-sterenn-first-apps || return 0
    wait_for 300 'flatpak list --system --app --columns=application | grep .' && vm "test -e ${catalog}" \
        || { problem "the apps of the first start and their catalog do not come with the internet"
             vm "nmcli general; journalctl -b --no-pager -n 40 -u NetworkManager-dispatcher.service \
                 -u sterenn-flatpak-catalog.service -u flatpak-preinstall.service" || true; }
}

# Usage: rules_of <minutes a day>
rules_of() {
    echo "{\"limit\":{\"enabled\":true,\"weekdays\":$1,\"weekend\":$1},\"bedtime\":{\"enabled\":false,\"start\":1230,\"end\":420},\"web_filter\":false}"
}
rules_set() { # <child> <minutes>
    vm "/usr/libexec/sterenn-parental-helper set $1 <<< '$(rules_of "$2")'"
}
limit_of() { vm "jq -r .limit.weekdays ${RULES}/$1.json" 2>/dev/null || echo unreadable; }
used_by() { vm "${STATUS}" | sed -n "s/^$1: used \([0-9]*\)s.*/\1/p"; }
blocked() { vm "${STATUS}" | grep -q "^$1: .*blocked $2"; }
use() { # <child> <seconds used today>
    vm "systemctl stop sterenn-parental-controls.service && jq -nc --arg date \"\$(date +%F)\" \
            --argjson weekday \"\$(date +%u)\" '{today: {date: \$date, weekday: \$weekday, seconds: $2}}' \
            > ${STATE}/$1.json && systemctl start sterenn-parental-controls.service"
}

# Usage: power_cut: the machine stops at once, as with its plug pulled: what
#   it had not written to its disk is lost. Then it starts again
power_cut() {
    local pid
    pid="$(cat "${WORK}/qemu.pid")"
    kill -KILL "${pid}"
    while kill -0 "${pid}" 2>/dev/null; do sleep 0.2; done
    cuts=$((cuts + 1))
    VM_SERIAL="serial-cut-${cuts}.log" vm_start
    vm_wait_ssh "cut-${cuts}"
    wait_for 60 'systemctl is-active sterenn-parental-controls.service' \
        || problem "the parental service does not start after a power cut"
}

# Usage: clock_moves <difference> <what it is> [least seconds used then]
clock_moves() {
    local used
    sleep 35
    used="$(used_by tom)"
    echo "The clock moved by $1, $2: ${used:-no answer} s used"
    (( ${used:-0} >= ${3:-0} )) || problem "the time used is lost once the clock moved by $1, $2 (${used:-none} s)"
}

clock_jumps() {
    local date
    log "The clock jumps while Tom is at the computer"
    use tom 5400
    session_open tom 9
    vm "timedatectl set-ntp false"
    # (the service counts at least every half minute)
    vm "date -s '+10 days' >/dev/null"
    clock_moves '+10 days' "another day"
    vm "date -s '-10 days' >/dev/null"
    clock_moves '-10 days' "by hand" 5400
    # A computer that starts with a flat clock battery, then with the right
    # date: the service only sees the date it starts with
    for date in '-400 days' '+400 days'; do
        vm "systemctl stop sterenn-parental-controls.service; date -s '${date}' >/dev/null
            systemctl start sterenn-parental-controls.service"
        clock_moves "${date}" "at start" 5400
    done
    use tom 7300
    wait_for 60 '[ "$(loginctl show-user tom -P State 2>/dev/null)" != active ]' \
        || problem "Tom's session stays open past his time"
    vm "date -s '-3 days' >/dev/null"
    sleep 35
    blocked tom limit || problem "a clock set back gives Tom his time again: $(vm "${STATUS}")"
    vm 'env -i PAM_USER=tom /usr/libexec/sterenn-parental-daemon login-check' >/dev/null 2>&1 \
        && problem "the login lets Tom in with the clock set back"
    vm "date -s '+3 days' >/dev/null; timedatectl set-ntp true"
}

full_disk() {
    local before after
    log "The disk is full"
    use tom 1000
    rules_set tom 120 >/dev/null || problem "Tom's rules could not be set"
    session_open tom 9
    vm 'for size in 20G 5G 1G 200M 20M 1M 64K 4K; do
            while fallocate -l "${size}" "/var/full-$((i += 1))" 2>/dev/null; do :; done
        done; dd if=/dev/zero of=/var/full-last bs=4k count=100000 status=none; sync; df -h /var' || true
    ! vm 'dd if=/dev/zero of=/var/full-more bs=1M count=20 conv=fsync status=none' 2>/dev/null \
        || problem "the test did not fill the disk"
    before="$(used_by tom)"
    if rules_set tom 60; then
        [[ "$(limit_of tom)" == 60 ]] || problem "rules said to be set are not, on a full disk"
    else
        echo "The rules are refused on a full disk, as they should"
    fi
    sleep 65
    after="$(used_by tom)"
    echo "Time used on a full disk: ${before} s, then ${after} s"
    (( ${after:-0} >= ${before:-0} + 30 )) || problem "the time used no longer counts on a full disk"
    [[ "$(limit_of tom)" == 120 || "$(limit_of tom)" == 60 ]] \
        || problem "the rules are damaged on a full disk: $(limit_of tom)"
    # A new start of the service with the disk still full: the time is kept
    vm 'systemctl restart sterenn-parental-controls.service' || problem "the service does not start on a full disk"
    sleep 5
    (( $(used_by tom) >= ${after:-0} )) || problem "the time used is lost by a restart on a full disk"
    vm 'rm -f /var/full-*; sync'
    rules_set tom 90 || problem "the rules cannot be set once there is room again"
    [[ "$(limit_of tom)" == 90 ]] || problem "the rules are not those set once there is room again"
    # A stop that soon after leaves the room taken (sterenn-disk-room.service)
    power_cut
    wait_for 60 "btrfs filesystem usage -b /var | grep -qE 'Device unallocated:\s+[0-9]{11}'" \
        || problem "the disk does not get its room back: $(vm 'btrfs filesystem usage /var' | grep unallocated:)
$(vm 'journalctl -b -u sterenn-disk-room.service -o cat --no-pager | tail -n 5')"
}

power_cuts() {
    local round used now known limit child
    log "The power goes while rules are written"
    rules_set tom 120 || fail "Tom's rules could not be set"
    use tom 1500
    for round in 1 2 3 4; do
        session_open tom 9
        sleep 20
        used="$(used_by tom)"
        # Rules changed again and again, and a new child just before the cut
        vm 'cat > /run/writes.sh; systemd-run --quiet --unit=writes bash /run/writes.sh' <<WRITES
while :; do
    /usr/libexec/sterenn-parental-helper set tom <<< '$(rules_of 90)'
    /usr/libexec/sterenn-parental-helper set tom <<< '$(rules_of 120)'
done
WRITES
        vm "printf '%s\n%s\n' ${DEMO_PASSWORD} '$(rules_of 45)' \
            | /usr/libexec/sterenn-parental-helper add-child kid${round} Kid" || problem "no new child (round ${round})"
        rules_set lea "$(( 30 + round ))" || problem "Léa's rules could not be set (round ${round})"
        sleep "0.$(( RANDOM % 10 ))"
        power_cut
        limit="$(limit_of tom)"
        [[ "${limit}" == 90 || "${limit}" == 120 ]] || problem "Tom's rules after power cut ${round}: ${limit}"
        limit="$(limit_of lea)"
        [[ "${limit}" == "$(( 30 + round ))" ]] \
            || problem "Léa's rules, set just before power cut ${round}, are lost: ${limit}"
        now="$(used_by tom)"
        echo "Power cut ${round}: ${used} s used before, ${now:-none} after"
        # (one turn of the service, and one not yet on the disk)
        (( ${now:-0} >= used - 60 )) || problem "the time used is lost by a power cut (${used} s, then ${now:-none})"
        child="kid${round}"
        # An account that can log in and has lost its rules has no limits
        if vm "passwd -S ${child} 2>/dev/null | grep -qE ' (PS|P) '"; then
            [[ "$(limit_of "${child}")" == 45 ]] \
                || problem "the new child of power cut ${round} can log in, with these rules: $(limit_of "${child}")"
        fi
        known="$(vm "ls ${RULES} ${STATE}" | grep -E 'damaged|unreadable' || true)"
        [[ -z "${known}" ]] || problem "files put aside as damaged after power cut ${round}: ${known//$'\n'/ }"
    done
}

update_cut() {
    local before after staged image=ghcr.io/sterenn-os/sterenn:stable
    [[ "${IMAGE}" != "${image}" ]] || image="${image%:*}:testing"
    log "The power goes in the middle of an update"
    before="$(vm_booted_digest)"
    vm "systemd-run --quiet --unit=update bootc switch ${image}"
    # Once it writes: a part of the layers is there
    sleep "$(( 60 + RANDOM % 60 ))"
    if ! vm 'systemctl is-active update.service'; then
        staged="$(vm_status | jq -r '.status.staged.image.imageDigest // empty')"
        # (the same image under both names, once testing is promoted)
        if [[ "${staged}" == "${before}" ]]; then
            warning "Nothing to download before the power cut: ${image} is the image under test"
        else
            problem "the update was over before the power cut: ${staged:-nothing is ready}"
        fi
    fi
    power_cut
    after="$(vm_booted_digest)"
    [[ -n "${after}" ]] || problem "bootc no longer says its versions after a power cut in an update"
    # (a version is ready at the next proper stop only)
    [[ "${after}" == "${before}" ]] || warning "Another version started after the power cut"
    vm_check_system after-cut || problem "the system does not start well after a power cut in an update"
    # And the update can be made again
    vm "timeout 1500 bootc switch ${image}" > "${OUT}/update-again.log" 2>&1 \
        || problem "the update cannot be made again after a power cut: $(tail -n 3 "${OUT}/update-again.log")"
    vm_status | jq -e '.status.staged != null or .status.booted.image.image.image == $image' --arg image "${image}" \
        >/dev/null || problem "the update made again is not there"
    log "The update made again: ${image}"
}

part_run() {
    local child
    first_start_offline
    for child in tom lea; do
        vm "printf '%s\n%s\n' ${DEMO_PASSWORD} '$(rules_of 120)' \
            | /usr/libexec/sterenn-parental-helper add-child ${child} ${child^}" || fail "No account for ${child}"
    done
    rules_set lea 30
    wait_for 60 'systemctl is-active sterenn-parental-controls.service' || problem "the parental service does not run"
    clock_jumps
    vm 'systemctl stop session-tom.service' 2>/dev/null || true
    full_disk
    vm 'systemctl stop session-tom.service' 2>/dev/null || true
    power_cuts
    update_cut
}
