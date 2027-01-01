# shellcheck shell=bash
# The drive of the family backup is pulled out in the middle of a copy, and
# plugged in again at once, or not. Then a computer that should sleep while a
# file is brought back. For tests/vm-system-test.sh.

# shellcheck source=tests/cuts/backup-drive.sh
source "${TESTS_DIR}/cuts/backup-drive.sh"

before_start() { drive_new "${DRIVE_FORMAT:-exfat}"; }
plug_out() { qmp '{"execute":"device_del","arguments":{"id":"backup"}}'; }
plug_in() { qmp '{"execute":"device_add","arguments":{"driver":"usb-storage","id":"backup","bus":"xhci.0","drive":"backup","removable":true}}'; }

part_run() {
    local since uid id folder
    drive_set_up || fail "No backup"

    log "Pulled out, then plugged in again 10 s later"
    copy_starts 4200 400
    since="$(vm 'date +%s')"
    plug_out
    sleep 10
    plug_in
    drive_after "pulled out for 10 s" "${since}" 2700 || true
    if drive_state | jq -e '.problem != null' >/dev/null; then
        drive_watched "$(vm 'date +%s')" 420 || echo "no other copy by itself in the 7 minutes that follow"
    fi
    vm 'journalctl -b -o short-precise --no-pager -u sterenn-backup.service | grep -vE "retrying|snapshot" | cut -c1-200 | tail -n 15
        journalctl -b -o cat --no-pager -u sterenn-backup.service | grep -c retrying' || true

    log "Pulled out for good, then \"Stop\""
    copy_starts 4200 400
    since="$(vm 'date +%s')"
    plug_out
    drive_watched "${since}" 240 || true
    uid="$(vm "id -u ${DEMO_USER}")"
    vm "time PKEXEC_UID=${uid} timeout 120 ${BACKUP} stop" || true
    echo "once stopped: $(drive_say), $(vm 'systemctl is-active sterenn-backup.service' || true)"
    plug_in
    drive_after "plugged in again after Stop" "${since}" 300 || true

    log "Asleep while a file is brought back"
    id="$(vm "PKEXEC_UID=${uid} ${BACKUP} dates ${DEMO_USER}" | awk 'NR == 1 { print $2 }')"
    folder="$(vm "PKEXEC_UID=${uid} ${BACKUP} open ${DEMO_USER} ${id:-none}")" || problem "no copy opens"
    vm "systemd-run --quiet --unit=bring-back --uid=${DEMO_USER} sh -c 'while :; do cat \"${folder}\"/Documents/* > /dev/null; done'"
    sleep 3
    monitor "sendkey shift"
    vm "systemd-run --quiet --on-active=2 --timer-property=AccuracySec=1 systemctl suspend"
    # (nothing wakes it: it sleeps, or it does not)
    sleep 75
    if vm true; then echo "75 s later, the computer does not sleep"; else echo "75 s later, the computer sleeps"; fi
    monitor "sendkey shift"
    for _ in $(seq 20); do vm true && break; sleep 3; done
    vm "journalctl -b -o short-precise --no-pager | grep -iE 'suspend|freez|refusing' | cut -c1-170 | tail -n 16"
    exit "${errors}"
}
