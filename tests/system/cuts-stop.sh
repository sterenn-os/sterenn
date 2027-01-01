# shellcheck shell=bash
# The system under test writes another version while it stops: with no room
# left on /boot, then cut at any moment. For tests/vm-system-test.sh.

# shellcheck source=tests/cuts/cuts-lib.sh
source "${TESTS_DIR}/cuts/cuts-lib.sh"
# shellcheck source=tests/cuts/boot-facts.sh
source "${TESTS_DIR}/cuts/boot-facts.sh"
UPDATE_TO=ghcr.io/sterenn-os/sterenn:stable
RANDOM=20270102

part_run() {
    local before first stopped
    vm 'timeout 900 systemctl is-system-running --wait' || true
    files_written
    before="$(vm_status | jq -r '.status.booted.image.version')"
    vm "timeout 1500 bootc switch ${UPDATE_TO}" > "${OUT}/switch" 2>&1 || fail "No update: $(tail -n 3 "${OUT}/switch")"

    log "No room left on /boot"
    vm 'mount -o remount,rw /boot; free=$(df --output=avail -B1M /boot | tail -n 1)
        fallocate -l $(( free - 60 ))M /boot/full; df -h /boot; sync'
    console_at="$(stat -c %s "${OUT}/serial.log")"
    vm 'systemctl reboot' || true
    console_says 300 'BdsDxe|Linux version' || problem "no restart with /boot full"
    wait_ssh_quietly || fail "DOES NOT START once /boot was full at the stop"
    facts
    vm 'journalctl -b -1 -o cat --no-pager -u ostree-finalize-staged.service -u sterenn-boot-names.service | tail -n 12
        ls -la /boot/ostree /boot/loader/entries; systemctl status --no-pager ostree-boot-complete.service | head -n 12
        mount -o remount,rw /boot; rm -f /boot/full; sync'
    # The version as it was, and the update made again
    [[ "$(vm_status | jq -r '.status.booted.image.version')" == "${before}" ]] \
        || problem "another version started once /boot was full"
    vm "timeout 1500 bootc switch ${UPDATE_TO}" > "${OUT}/switch-again" 2>&1 || true
    vm_status | jq -e '.status.staged' >/dev/null || vm "bootc upgrade" || true
    vm_status | jq -r '"waiting after it: \(.status.staged.image.version // "none")"'

    writes_noted
    restarts update
    machine_off
    python3 -I "${CUTS}/writes.py" list "${WORK}/writes.log" | head -n 1
    cat "${WORK}/moments"
    first="$(entry_at update-asked)" stopped="$(entry_at update-stopped)"
    python3 -I "${CUTS}/sweep.py" "${WORK}/writes.log" "${WORK}/base.raw" "${WORK}" "${first}" "${stopped}" 4 \
        | tee "${OUT}/sweep" | grep -v '^start'
    {
        sed -n 's/^start //p' "${OUT}/sweep" | head -n 24
        spread stop "${first}" "${stopped}" 8
    } > "${WORK}/cuts"
    after_cuts 2 facts < "${WORK}/cuts"
    exit "${errors}"
}
