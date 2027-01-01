# shellcheck shell=bash
# The family backup on a USB drive of any format, for the parts that cut the
# power or put the computer to sleep while it is used (tests/system/cuts-*.sh)

BACKUP=/usr/libexec/sterenn-backup
BACKUP_DIR=/var/lib/sterenn/backup

# Usage: drive_new <format>: a new drive, plugged in from the next start on
drive_new() {
    FORMAT="$1"
    truncate -s 12G "${WORK}/drive-${FORMAT}.raw"
    drive_args
}
# shellcheck disable=SC2054 # QEMU options are comma-separated
drive_args() {
    VM_EXTRA_ARGS=(-device qemu-xhci,id=xhci
        -blockdev "driver=file,filename=${WORK}/drive-${FORMAT}.raw,node-name=backupfile"
        -blockdev driver=raw,file=backupfile,node-name=backup
        -device usb-storage,id=backup,bus=xhci.0,drive=backup,removable=true)
}
drive_name() { vm "lsblk -dnro NAME,TRAN | awk '\$2 == \"usb\" { print \$1; exit }'"; }
drive_state() { vm "cat ${BACKUP_DIR}/state.json" 2>/dev/null || echo '{}'; }
drive_say() { drive_state | jq -c '{copying, problem, last, tried, done, total, checking, unread}'; }
# The machine and its drive off at once
all_off() {
    local pid
    pid="$(cat "${WORK}/qemu.pid")"
    kill -KILL "${pid}"
    while kill -0 "${pid}" 2>/dev/null; do sleep 0.1; done
}

# The first copy on the drive, formatted as it is sold
drive_set_up() {
    local disk uuid uid
    disk="$(drive_name)"
    case "${FORMAT}" in
        ntfs) vm "mkfs.ntfs -Q -F -L FAMILY /dev/${disk}" >/dev/null 2>&1 ;;
        *) vm "mkfs.${FORMAT} -L FAMILY /dev/${disk}" >/dev/null ;;
    esac
    vm "udevadm trigger --settle /dev/${disk}"
    uuid="$(vm "blkid -s UUID -o value /dev/${disk}")"
    uid="$(vm "id -u ${DEMO_USER}")"
    vm "runuser -u ${DEMO_USER} -- sh -c 'mkdir -p ~/Documents && echo first > ~/Documents/first.txt
        head -c 300M /dev/urandom > ~/Documents/first.bin && sha256sum ~/Documents/first.bin > ~/first.sum'; sync"
    vm "printf sterenn-test | PKEXEC_UID=${uid} ${BACKUP} set-up ${uuid} password family" \
        || { problem "the set-up was refused on ${FORMAT}"; return 1; }
    wait_for 300 "jq -e '.last != null and .problem == null and (.copying | not)' ${BACKUP_DIR}/state.json" >/dev/null \
        || { problem "no first copy on ${FORMAT}: $(drive_say)"; return 1; }
    echo "${FORMAT}: first copy made, mounted as $(vm "blkid -s TYPE -o value /dev/${disk}")"
}

# Usage: copy_starts <MiB of new files> <MiB copied before this returns>
copy_starts() {
    vm "runuser -u ${DEMO_USER} -- sh -c 'rm -f ~/Documents/new-*; echo $1 > ~/Documents/second.txt
        head -c $1M /dev/urandom > ~/Documents/new-\$(date +%s)'; sync; systemctl reset-failed sterenn-backup.service 2>/dev/null
        systemctl start --no-block sterenn-backup.service"
    wait_for 120 "jq -e '.copying and .done > $(( $2 << 20 ))' ${BACKUP_DIR}/state.json" >/dev/null \
        || echo "the copy was not seen at work: $(drive_say)"
}

# What the next start, or the next time the drive is plugged in, does by
# itself. Usage: drive_after <what happened> <since when>
drive_after() {
    local since="$2" from=${SECONDS} disk mp kind
    echo "== ${FORMAT}, $1"
    for (( i = 0; i < 100; i++ )); do
        drive_state | jq -e --argjson since "${since}" '(.tried // 0) >= $since and (.copying | not)' >/dev/null && break
        sleep 5
    done
    echo "${FORMAT}: $(( SECONDS - from )) s later: $(drive_say)"
    vm "journalctl -b -o cat --no-pager -u sterenn-backup.service | grep -vE '^(Starting|Finished)' | cut -c1-220 | tail -n 12
        journalctl -b -k -o cat --no-pager | grep -iE 'ntfs|exfat|sd[a-z]' | grep -viE 'attached|write cache|Mode Sense|logical blocks|write protect' | cut -c1-160 | sort | uniq -c | tail -n 8"
    disk="$(drive_name)"
    drive_state | jq -e '.problem == null' >/dev/null && { drive_copies; return 0; }
    # What Files does with the same drive
    vm "udisksctl mount -b /dev/${disk}; findmnt -no FSTYPE,OPTIONS /dev/${disk} | cut -c1-120; udisksctl unmount -b /dev/${disk}" 2>&1 | sed 's/^/Files: /'
    drive_copies
    return 1
}

# The copies on the drive, as the family reaches them, then read whole
drive_copies() {
    local uid newest oldest folder disk
    uid="$(vm "id -u ${DEMO_USER}")"
    oldest="$(vm "PKEXEC_UID=${uid} timeout 120 ${BACKUP} dates ${DEMO_USER}" | awk 'END { print $2 }')"
    newest="$(vm "PKEXEC_UID=${uid} timeout 120 ${BACKUP} dates ${DEMO_USER}" | awk 'NR == 1 { print $2 }')"
    folder="$(vm "PKEXEC_UID=${uid} timeout 120 ${BACKUP} open ${DEMO_USER} ${oldest:-none}" 2>&1)" \
        && vm "cat '${folder}/Documents/first.txt' && cd '${folder}/Documents' && sha256sum first.bin | cut -c1-12 && cut -c1-12 /home/${DEMO_USER}/first.sum" | xargs echo "the oldest copy, ${oldest}, opens:" \
        || echo "${FORMAT}: THE OLDEST COPY DOES NOT OPEN (${oldest:-no dates}): ${folder}"
    vm "PKEXEC_UID=${uid} ${BACKUP} close" || true
    echo "newest: ${newest:-none}"
    disk="$(drive_name)"
    vm "mkdir -p /run/look && mount -o ro /dev/${disk} /run/look 2>&1 && RESTIC_PASSWORD_FILE=${BACKUP_DIR}/password \
            timeout 300 restic check --no-lock --read-data --repo \"\$(ls -d /run/look/*/config | head -n 1 | xargs -d '\n' dirname)\" 2>&1 | tail -n 4
        umount /run/look" | sed 's/^/check: /'
}

# The drive repaired, for the next cut (not done by the system)
drive_repaired() {
    [[ "${FORMAT}" == ntfs ]] || return 0
    vm "ntfsfix -d /dev/$(drive_name)" 2>&1 | tail -n 2
    vm "systemctl reset-failed sterenn-backup.service; systemctl start sterenn-backup.service"
    echo "once ntfsfix went over it: $(drive_say)"
}
