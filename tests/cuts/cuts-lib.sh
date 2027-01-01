# shellcheck shell=bash
# Power cuts at any moment, for the parts of tests/vm-system-test.sh that need
# them (tests/system/cuts-*.sh): the system is installed on a disk cut in
# partitions as the installer does, each write of the disk is noted from a
# given moment on (writes.py), and the disk is put back as a cut at any of
# these moments leaves it. One machine for each of these disks then starts.

CUTS="${TESTS_DIR}/cuts"
USER_ID="$(id -u):$(id -g)"

# A file system whose copies take no room nor time (reflink), for the disks
fast_disks() {
    command -v mkfs.xfs grub-mount >/dev/null && python3 -c '' || fail "xfsprogs and grub-common are needed"
    truncate -s 150G "${WORK}/fast.img"
    mkfs.xfs -q -m reflink=1 "${WORK}/fast.img"
    mkdir "${WORK}/fast"
    sudo mount -o loop "${WORK}/fast.img" "${WORK}/fast"
    sudo chown "${USER_ID}" "${WORK}/fast"
    WORK+=/fast
}

# As vm_install, with the partitions of the installer: an EFI partition, /boot
# in ext4, which GRUB reads without its journal, and the rest in btrfs. (the
# last one is for the start of older PCs: bootc installs both here)
vm_install() {
    local image="$1" target="$2" loop top="${WORK}/target" deploy
    fast_disks
    top="${WORK}/target"
    ssh-keygen -q -t ed25519 -N '' -f "${WORK}/id_ed25519"
    truncate -s 40G "${WORK}/disk.raw"
    printf '%s\n' 'label: gpt' 'size=600M, type=uefi, name=EFI' 'size=2G, type=linux' \
        'size=37G, type=linux' 'size=1M, type=21686148-6449-6E6F-744E-656564454649' \
        | sfdisk -q "${WORK}/disk.raw"
    loop="$(sudo losetup -fP --show "${WORK}/disk.raw")"
    sudo udevadm settle
    sudo mkfs.vfat -F32 "${loop}p1" >/dev/null
    sudo mkfs.ext4 -q "${loop}p2"
    sudo mkfs.btrfs -q -f "${loop}p3"
    mkdir "${top}"
    sudo mount "${loop}p3" "${top}"
    sudo btrfs -q subvolume create "${top}/root"
    sudo umount "${top}"
    sudo mount -o subvol=root,compress=zstd:1 "${loop}p3" "${top}"
    sudo mkdir "${top}/boot"
    sudo mount "${loop}p2" "${top}/boot"
    sudo mkdir "${top}/boot/efi"
    sudo mount "${loop}p1" "${top}/boot/efi"
    log "Installing ${image} to a virtual disk, with the installer's partitions"
    sudo podman run --rm --privileged --pid=host --security-opt label=type:unconfined_t \
        -v /var/lib/containers:/var/lib/containers -v /dev:/dev -v "${WORK}/id_ed25519.pub:/key.pub:ro" \
        -v "${top}:/target:rslave" "${image}" \
        bootc install to-filesystem --generic-image --target-imgref "${target}" \
            --root-ssh-authorized-keys /key.pub \
            --karg rw --karg console=tty0 --karg console=ttyS0,115200 --karg systemd.wants=sshd.service \
            /target
    sudo mount -o remount,rw "${top}" || true
    deploy="$(sudo sh -c "ls -d '${top}'/ostree/deploy/default/deploy/*.0")"
    printf '%s\n' "UUID=$(sudo blkid -s UUID -o value "${loop}p2") /boot ext4 defaults 1 2" \
        "UUID=$(sudo blkid -s UUID -o value "${loop}p1") /boot/efi vfat umask=0077,shortname=winnt 0 2" \
        | sudo tee -a "${deploy}/etc/fstab"
    sudo python3 -c 'import os, sys; os.setxattr(sys.argv[1], "security.selinux", b"system_u:object_r:etc_t:s0\0")' \
        "${deploy}/etc/fstab"
    sudo umount -R "${top}"
    sudo losetup -d "${loop}"
    sudo chown "${USER_ID}" "${WORK}/disk.raw"
}

# The system's disk has names, for the writes to be noted while it runs. (one
# write at a time: several put together can be too many pieces for the log)
NAMED='-blockdev driver=file,filename="${disk}",node-name=sysfile -blockdev driver=raw,file=sysfile,node-name=sys -device virtio-blk-pci,drive=sys,id=sysdisk,request-merging=off'
eval "$(declare -f vm_start | sed "s|-drive file=\"\${disk}\",format=\"\${format}\",if=virtio|${NAMED}|")"
declare -f vm_start | grep -q id=sysdisk || fail "vm_start has changed"

# From now on, each write of the disk is noted. The disk as it is now is kept
writes_noted() {
    vm sync
    qmp '{"execute":"stop"}'
    cp --reflink=always "${WORK}/disk.raw" "${WORK}/base.raw"
    cp "${WORK}/vars.fd" "${WORK}/base-vars.fd"
    : > "${WORK}/writes.log"
    qmp '{"execute":"blockdev-add","arguments":{"driver":"file","filename":"'"${WORK}/writes.log"'","node-name":"log"}}'
    qmp '{"execute":"blockdev-add","arguments":{"driver":"blklogwrites","node-name":"noted","file":"sys","log":"log","log-sector-size":512}}'
    qmp '{"execute":"qom-set","arguments":{"path":"/machine/peripheral/sysdisk","property":"drive","value":"noted"}}'
    python3 -I "${CUTS}/ticks.py" "${WORK}/writes.log" "${WORK}/ticks" &
    TICKS=$!
    qmp '{"execute":"cont"}'
    : > "${WORK}/moments"
    moment start
}

# Usage: moment <name>: where the writes are now
moment() { echo "$1 $(stat -c %s "${WORK}/writes.log") $(date +%s.%N)" | tee -a "${WORK}/moments"; }

# Waits for words on the serial console, in what comes after the last ones
# found. Usage: console_says <seconds> <words>
console_says() {
    local i
    for (( i = 0; i < $1 * 5; i++ )); do
        tail -c +"$(( ${console_at:-0} + 1 ))" "${OUT}/${VM_SERIAL:-serial.log}" | grep -aqE "$2" && return
        sleep 0.2
    done
    return 1
}

# The machine off, its writes all noted
machine_off() {
    local pid
    pid="$(cat "${WORK}/qemu.pid")"
    qmp '{"execute":"quit"}' || true
    for (( i = 0; i < 100; i++ )); do kill -0 "${pid}" 2>/dev/null || return 0; sleep 0.2; done
    kill -KILL "${pid}"
}

# Whether the log holds every write
writes_whole() {
    kill "${TICKS}"
    python3 -I "${CUTS}/writes.py" whole "${WORK}/writes.log" || fail "The log of the writes is not whole"
    cat "${WORK}/moments"
    df -h "${WORK}" / | sed 's/^/room: /'
}

# One machine on the disk as the cut left it. Usage: after_cut <name> <entry> <seed or none> <commands>
#   <commands> is a function, called once the machine answers, in a shell of
#   its own: several run side by side. What it prints goes in the log
after_cut() (
    local name="$1" home="${WORK}" started
    trap - EXIT ERR
    set +e
    WORK="${home}/after-${name}"
    mkdir -p "${WORK}" "${OUT}/${name}"
    cp --reflink=always "${home}/base.raw" "${WORK}/disk.raw"
    cp "${home}/base-vars.fd" "${WORK}/vars.fd"
    cp "${home}/id_ed25519" "${WORK}/"
    OUT="${OUT}/${name}"
    # shellcheck disable=SC2086 # no seed: no argument
    python3 -I "${CUTS}/writes.py" put "${home}/writes.log" "${WORK}/disk.raw" 0 "$2" ${3/none/} > "${OUT}/put"
    VM_CPUS=2 VM_SERIAL=serial.log vm_start >/dev/null
    started=${SECONDS}
    until vm true 2>/dev/null; do
        if (( SECONDS - started > 300 )); then
            echo "== ${name} (cut at $2, seed $3): DOES NOT START"
            tail -c 1500 "${OUT}/serial.log" | tr -cd '[:print:]\n' | tail -n 15
            monitor "screendump ${OUT}/screen.png -f png"
            sleep 2
            tesseract "${OUT}/screen.png" - 2>/dev/null | grep . | head -n 12 | sed 's/^/screen: /'
            machine_off
            boot_opened "${name}"
            exit 0
        fi
        sleep 3
    done
    { echo "== ${name} (cut at $2, seed $3): up in $(( SECONDS - started )) s"; "$4"; } > "${OUT}/said" 2>&1
    cat "${OUT}/said"
    machine_off
    rm -rf "${WORK}"
)

# The same disk once Linux opened /boot, as a start from the installation USB
# stick does when the partition is opened in Files: its journal is read there
boot_opened() {
    local loop
    loop="$(sudo losetup -fP --show "${WORK}/disk.raw")"
    sudo udevadm settle
    mkdir -p "${WORK}/open"
    sudo mount "${loop}p2" "${WORK}/open" && ls -l "${WORK}/open" | grep loader
    sudo umount "${WORK}/open"
    sudo losetup -d "${loop}"
    vm_start >/dev/null
    wait_ssh_quietly && echo "$1: starts once /boot was opened by Linux, $(vm_status | jq -r '.status.booted.image.version')" \
        || echo "$1: does not start once /boot was opened by Linux either"
    machine_off
}

# The parents' machine lives in vm-lib.sh's variables: the cuts side by side,
# so many at a time. Usage: after_cuts <how many> <function> < lines "<name> <entry> <seed or none>"
after_cuts() {
    local name entry seed
    while read -r name entry seed; do
        while (( $(jobs -rp | wc -l) >= $1 )); do wait -n || true; done
        # (each with a port of its own)
        SSH_PORT=$(( SSH_PORT + 1 ))
        after_cut "${name}" "${entry}" "${seed}" "$2" < /dev/null &
    done
    wait
}
