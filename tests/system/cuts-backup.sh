# shellcheck shell=bash
# The power goes, or the drive is pulled out, while the family backup copies,
# makes room, or has a copy open, on a drive in exFAT (in NTFS: cuts-ntfs.sh).
# For tests/vm-system-test.sh.

# shellcheck source=tests/cuts/backup-drive.sh
source "${TESTS_DIR}/cuts/backup-drive.sh"

before_start() { drive_new "${DRIVE_FORMAT:-exfat}"; }

starts_again() {
    vm_start
    vm_wait_ssh
}

one_format() {
    local since folder uid id pid
    drive_set_up || return 0
    log "${FORMAT}: the power goes in the middle of a copy"
    copy_starts 2500 700
    since="$(vm 'date +%s')"
    all_off
    starts_again
    drive_after "power cut during a copy" "${since}" || drive_repaired

    log "${FORMAT}: the drive is pulled out in the middle of a copy"
    copy_starts 2500 700
    since="$(vm 'date +%s')"
    qmp '{"execute":"device_del","arguments":{"id":"backup"}}'
    wait_for 60 "jq -e '.copying | not' ${BACKUP_DIR}/state.json" >/dev/null || echo "still said to be copying"
    echo "pulled out: $(drive_say)"
    sleep 5
    since="$(vm 'date +%s')"
    qmp '{"execute":"device_add","arguments":{"driver":"usb-storage","id":"backup","bus":"xhci.0","drive":"backup","removable":true}}'
    drive_after "drive pulled out during a copy" "${since}" || drive_repaired

    log "${FORMAT}: the power goes while room is made"
    vm "rm -f ${BACKUP_DIR}/pruned"
    copy_starts 1200 100
    # (by hand: as soon as restic removes what no copy holds)
    for (( i = 0; i < 1200; i++ )); do vm "pgrep -f 'restic.*--prune'" >/dev/null && break; sleep 0.2; done
    vm 'sleep 1.5; pgrep -af "restic.*prune" | cut -c1-90'
    since="$(vm 'date +%s')"
    all_off
    starts_again
    drive_after "power cut while room is made" "${since}" || drive_repaired

    log "${FORMAT}: the power goes while a file is brought back from a copy"
    uid="$(vm "id -u ${DEMO_USER}")"
    id="$(vm "PKEXEC_UID=${uid} ${BACKUP} dates ${DEMO_USER}" | awk 'NR == 1 { print $2 }')"
    folder="$(vm "PKEXEC_UID=${uid} ${BACKUP} open ${DEMO_USER} ${id:-none}")" || echo "no copy opens"
    vm "systemd-run --quiet --uid=${DEMO_USER} sh -c 'cp -r \"${folder}/Documents\" ~/Back'; sleep 4; ls -la /home/${DEMO_USER}/Back"
    since="$(vm 'date +%s')"
    all_off
    starts_again
    vm "ls -la /home/${DEMO_USER}/Back; ls /run/media/${DEMO_USER} 2>/dev/null"
    drive_after "power cut while a copy is open" "${since}" || drive_repaired
}

part_run() {
    one_format
    exit "${errors}"
}
