# shellcheck shell=bash
# What a machine says of itself after a cut in an update, for
# tests/system/cuts-update.sh and cuts-stop.sh

# Files written long before the cut, and a minute before it
files_written() {
    vm "runuser -u ${DEMO_USER} -- sh -c 'echo long-before > ~/long-before'; sync"
}

facts() {
    local status state
    status="$(vm_status)"
    jq -r '.status | "version: \(.booted.image.version), waiting: \(.staged.image.version // "none"), other: \(.rollback.image.version // "none"), goes back next: \(.rollbackQueued)"' \
        <<< "${status}" || echo "bootc says nothing"
    state="$(vm 'timeout 200 systemctl is-system-running --wait')" || true
    echo "state: ${state}, failed: $(vm_failed_units | awk '{print $1}' | xargs || true)"
    vm 'for entry in $(ls -rv /boot/loader/entries/ostree-*.conf); do sed -n "s/^title /menu: /p" "${entry}"; done
        echo "boot: $(ls /boot/ostree | wc -l) kernels, $(df --output=pcent /boot | tail -n 1 | tr -d " ") used, EFI $(find /boot/efi -type f | wc -l) files, leftovers: $(ls -A /boot/loader/entries /boot/efi/EFI 2>/dev/null | grep -E "new|tmp|staged|^\." | xargs)"
        echo "bootupd: $(bootupctl status 2>&1 | grep -iE "update|error|installed" | xargs)"
        echo "files: $(cat /home/*/long-before 2>&1)"
        journalctl -b -k -o cat --no-pager | grep -iE "btrfs (error|warning)|btrfs.*corrupt|EXT4-fs (error|warning|\(vda2\): recovery)|FAT-fs|not properly unmounted" | head -n 5
        journalctl -b -o cat --no-pager -u sterenn-boot-names.service -u bootloader-update.service -u sterenn-start-watch.service -u sterenn-migrate-defaults.service -p notice | tail -n 6' || true
}

# The same, then the update made again and started
facts_and_update() {
    local wanted
    facts
    vm "timeout 900 bootc switch ${UPDATE_TO}" > "${OUT}/again" 2>&1 \
        || vm "timeout 900 bootc upgrade" >> "${OUT}/again" 2>&1 || tail -n 3 "${OUT}/again"
    wanted="$(vm_status | jq -r '.status.staged.image.version // "nothing waits"')"
    echo "made again: ${wanted}"
    [[ "${wanted}" != "nothing waits" ]] || return
    console_at="$(stat -c %s "${OUT}/serial.log")"
    vm 'systemctl reboot' || true
    console_says 300 'BdsDxe|Linux version' || echo "made again: no restart"
    wait_ssh_quietly || { echo "made again: DOES NOT START"; return; }
    echo "after it: $(vm_status | jq -r '.status.booted.image.version')"
}

wait_ssh_quietly() {
    local i
    for (( i = 0; i < 80; i++ )); do vm true 2>/dev/null && return; sleep 3; done
    return 1
}

# Usage: restarts <name>: the machine restarts, the moments of it are noted
restarts() {
    console_at="$(stat -c %s "${OUT}/serial.log")"
    moment "$1-asked"
    vm 'systemctl reboot' || true
    console_says 300 'BdsDxe|Linux version' || problem "no restart ($1)"
    moment "$1-stopped"
    wait_ssh_quietly || fail "No start after the restart ($1)"
    moment "$1-answers"
    vm 'timeout 300 systemctl is-system-running --wait' || true
    moment "$1-started"
    sleep 45
    moment "$1-settled"
    echo "Now: $(vm_status | jq -r '.status.booted.image.version')"
}

# Usage: entry_at <moment>: how many writes were on the disk then
entry_at() {
    python3 -I "${CUTS}/writes.py" until "${WORK}/writes.log" "$(awk -v name="$1" '$1 == name { print $2 }' "${WORK}/moments")"
}

# Usage: spread <name> <from> <to> <how many>: cuts at random between two
# moments, each with a part of the last writes lost
spread() {
    local i
    for (( i = 1; i <= $4; i++ )); do
        echo "$1-${i} $(( $2 + (RANDOM * 32768 + RANDOM) % ($3 - $2) )) ${RANDOM}"
    done
}
