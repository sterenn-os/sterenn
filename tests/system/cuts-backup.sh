# shellcheck shell=bash
# The power goes while the family backup copies,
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
    local since folder uid id round
    drive_set_up || return 0
    # (long enough for the format's own notes to be on the drive)
    for round in 50 75 35; do
        log "${FORMAT}: the power goes ${round} s into a copy"
        copy_starts 4200 100
        sleep "${round}"
        echo "before the cut: $(drive_say)"
        since="$(vm 'date +%s')"
        all_off
        starts_again
        drive_after "power cut ${round} s into a copy" "${since}" || drive_repaired
    done

    for round in 0.4 3; do
        log "${FORMAT}: the power goes ${round} s after the clean-up started"
        vm "rm -f ${BACKUP_DIR}/pruned"
        copy_starts 600 50
        vm "until pgrep -f '[r]estic .*forget .*--prune' >/dev/null; do sleep 0.1; done; sleep ${round}; pgrep -a '^restic' | grep -oE 'forget.*' | cut -c1-90" || echo "no clean-up was seen"
        all_off
        since="$(date +%s)"
        starts_again
        drive_after "power cut ${round} s into the clean-up" "${since}" || drive_repaired
    done

    log "${FORMAT}: the power goes while a file is brought back from a copy"
    uid="$(vm "id -u ${DEMO_USER}")"
    id="$(vm "PKEXEC_UID=${uid} ${BACKUP} dates ${DEMO_USER}" | awk 'NR == 1 { print $2 }')" || true
    folder="$(vm "PKEXEC_UID=${uid} ${BACKUP} open ${DEMO_USER} ${id:-none}")" || echo "no copy opens"
    vm "systemd-run --quiet --uid=${DEMO_USER} sh -c 'cp -r \"${folder}/Documents\" ~/Back'; sleep 40; ls -la /home/${DEMO_USER}/Back" || true
    all_off
    since="$(date +%s)"
    starts_again
    vm "ls -la /home/${DEMO_USER}/Back; ls /run/media/${DEMO_USER} 2>/dev/null" || true
    drive_after "power cut while a copy is open" "${since}" || drive_repaired
}

part_run() {
    one_format
    exit "${errors}"
}
