# shellcheck shell=bash
# The computer goes to sleep in the middle of its work: a copy of the family
# backup, a file brought back, an update, apps being installed. Then the drive
# goes, or the power, while it sleeps. For tests/vm-system-test.sh.

# shellcheck source=tests/cuts/backup-drive.sh
source "${TESTS_DIR}/cuts/backup-drive.sh"
OTHER=ghcr.io/sterenn-os/sterenn:stable

before_start() { drive_new exfat; }

# Usage: falls_asleep <what it does>: 1 when it does not
falls_asleep() {
    local i
    monitor "sendkey shift"
    vm "systemd-run --quiet --on-active=2 --timer-property=AccuracySec=1 systemctl suspend"
    sleep 15
    for (( i = 0; i < 20; i++ )); do
        vm true || { echo "asleep: $1 ($(( 15 + i * 6 )) s at most)"; return 0; }
        sleep 3
    done
    problem "the computer does not go to sleep: $1"
    vm 'journalctl -b --no-pager -o short-monotonic --since -2min | grep -iE "suspend|freez|sleep" | cut -c1-200 | tail -n 15'
    return 1
}
wakes_up() {
    local i
    monitor "sendkey shift"
    for (( i = 0; i < 30; i++ )); do vm true && break; sleep 2; done
    vm true || { problem "the computer does not wake up: $1"; screenshot no-wake; tail -n 30 "${OUT}/serial.log"; fail "It does not wake up"; }
    vm 'journalctl -b -k --no-pager -o short-monotonic | grep -iE "PM: suspend|freez|hung|blocked for|I/O error" | cut -c1-160 | tail -n 5'
}

part_run() {
    local since folder uid id before digest
    vm 'timeout 900 systemctl is-system-running --wait' || true
    drive_set_up || fail "No backup"
    uid="$(vm "id -u ${DEMO_USER}")"

    log "Asleep in the middle of a copy"
    copy_starts 2500 500
    since="$(vm 'date +%s')"
    if falls_asleep "a copy of the family backup"; then
        sleep 40
        wakes_up "a copy of the family backup"
    fi
    drive_after "asleep during a copy" "${since}" || problem "the copy does not go through once awake"

    log "Asleep while a file is brought back"
    id="$(vm "PKEXEC_UID=${uid} ${BACKUP} dates ${DEMO_USER}" | awk 'NR == 1 { print $2 }')"
    folder="$(vm "PKEXEC_UID=${uid} ${BACKUP} open ${DEMO_USER} ${id:-none}")" || problem "no copy opens"
    vm "systemd-run --quiet --unit=bring-back --uid=${DEMO_USER} sh -c 'while :; do cat \"${folder}\"/Documents/* | sha256sum; done'"
    sleep 3
    if falls_asleep "files read from an open copy"; then
        sleep 20
        wakes_up "files read from an open copy"
    fi
    vm "systemctl is-active bring-back; journalctl -b -u bring-back -o cat --no-pager | tail -n 2; systemctl stop bring-back"
    vm "PKEXEC_UID=${uid} ${BACKUP} close" || problem "the copy does not close after a sleep"

    log "The drive is pulled out while it sleeps, in the middle of a copy"
    copy_starts 2500 500
    if falls_asleep "a copy, then the drive goes"; then
        qmp '{"execute":"device_del","arguments":{"id":"backup"}}'
        sleep 10
        wakes_up "the drive pulled out while it slept"
    fi
    wait_for 90 "jq -e '.copying | not' ${BACKUP_DIR}/state.json" >/dev/null || problem "a copy still said to be under way without its drive"
    echo "without the drive: $(drive_say)"
    vm 'lsblk -o NAME,TRAN,SIZE; grep sterenn-backup /proc/mounts' || true
    since="$(vm 'date +%s')"
    qmp '{"execute":"device_add","arguments":{"driver":"usb-storage","id":"backup","bus":"xhci.0","drive":"backup","removable":true}}'
    drive_after "drive pulled out while asleep" "${since}" || problem "no copy once the drive is back"

    log "Asleep in the middle of an update"
    before="$(vm_booted_digest)"
    vm "systemd-run --quiet --unit=update -p RuntimeMaxSec=1800 bootc switch ${OTHER}"
    sleep 45
    if falls_asleep "the download of an update"; then
        # (longer than a connection waits)
        sleep 150
        wakes_up "the download of an update"
    fi
    for (( i = 0; i < 120; i++ )); do vm 'systemctl is-active -q update' || break; sleep 10; done
    vm 'systemctl is-active update; journalctl -b -u update -o cat --no-pager | tail -n 4 | cut -c1-300'
    digest="$(vm_status | jq -r '.status.staged.image.version // "nothing waits"')"
    echo "after the sleep: ${digest}"
    if [[ "${digest}" == "nothing waits" ]]; then
        vm "timeout 1500 bootc switch ${OTHER}" 2>&1 | tail -n 2
        echo "asked again: $(vm_status | jq -r '.status.staged.image.version // "nothing waits"')"
    fi

    log "Asleep while an app is installed"
    vm "systemd-run --quiet --unit=app flatpak install --system --noninteractive -y flathub org.libreoffice.LibreOffice"
    sleep 15
    if falls_asleep "the installation of an app"; then
        sleep 60
        wakes_up "the installation of an app"
    fi
    for (( i = 0; i < 60; i++ )); do vm 'systemctl is-active -q app' || break; sleep 10; done
    vm 'journalctl -b -u app -o cat --no-pager | tail -n 3 | cut -c1-200; flatpak list --app --columns=application | grep -c .; flatpak info org.libreoffice.LibreOffice | grep -iE "^ *(ref|commit)"
        timeout 600 flatpak repair --system --dry-run 2>&1 | grep -viE "^\[|^Object|^Working|^Privil" | tail -n 5'

    log "The power goes while it sleeps, with an update ready"
    vm "runuser -u ${DEMO_USER} -- sh -c 'echo just-before > ~/just-before; head -c 200M /dev/urandom > ~/just-before.bin; sha256sum ~/just-before.bin > ~/just-before.sum'"
    vm "cat /home/${DEMO_USER}/just-before.sum" > "${WORK}/just-before.sum"
    if falls_asleep "files just written"; then
        sleep 5
    fi
    since="$(date +%s)"
    all_off
    vm_start
    vm_wait_ssh
    vm "cat /home/${DEMO_USER}/just-before; sha256sum -c /home/${DEMO_USER}/just-before.sum; stat -c '%n %s' /home/${DEMO_USER}/just-before*" \
        || problem "a file written just before the sleep is lost by a power cut in it"
    [[ "$(vm_booted_digest)" == "${before}" ]] && echo "the version is the same as before, $(vm_status | jq -r '.status.staged.image.version // "none"') waits"
    vm_check_system after-sleep-cut || problem "the system does not start well after a power cut in its sleep"
    drive_after "power cut while asleep" "${since}" || true
    exit "${errors}"
}
