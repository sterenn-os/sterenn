# shellcheck shell=bash
# The published ISO, from the USB stick to the first login, with the installer
# that a person uses (tests/journeys/installer.py) on the smallest computer the
# site names. The kickstart of tests/vm-iso-install-test.sh checks the
# system it installs at each release. For tests/vm-system-test.sh.

# shellcheck source=tests/journeys/run.sh
source "${TESTS_DIR}/journeys/run.sh"

ISO=https://download.sterenn-os.org/sterenn-live-amd64.iso

# In place of the image under test: a computer with an empty disk and the
# stick. The ISO starts as it is: SSH comes with the machine's credentials
machine_start() {
    local sum
    log "Downloading ${ISO##*/}"
    curl -fsSL --retry 5 --retry-delay 10 -o "${WORK}/live.iso" "${ISO}"
    sum="$(curl -fsSL --retry 5 "${ISO}.sha256" | cut -d ' ' -f 1)"
    sha256sum --check --quiet <<< "${sum}  ${WORK}/live.iso" || fail "The ISO is not the one its checksum tells"
    ssh-keygen -q -t ed25519 -N '' -f "${WORK}/id_ed25519"
    truncate -s 40G "${WORK}/disk.raw"
    # shellcheck disable=SC2034 # Read by vm_start
    VM_MEMORY=4096 VM_CPUS=2 VM_CDROM="${WORK}/live.iso"
    # shellcheck disable=SC2034,SC2054 # QEMU options are comma-separated
    VM_EXTRA_ARGS=(-device virtio-tablet-pci
        -smbios "type=11,value=io.systemd.credential:ssh.authorized_keys.root=$(< "${WORK}/id_ed25519.pub")"
        -smbios "type=11,value=io.systemd.credential.binary:systemd.unit-dropin.multi-user.target=$(
            printf '[Unit]\nWants=sshd.service\n' | base64 -w0)")
    vm_start
    vm_wait_ssh
}

part_run() {
    log "The live session and the installer"
    if ! with_journal "${TESTS_DIR}/journeys/installer.py" "${WORK}" "${OUT}" "${SSH_PORT}"; then
        vm 'tail -n 30 /tmp/anaconda.log /tmp/program.log 2>/dev/null; journalctl -b --no-pager -p warning | tail -n 30' || true
        problem "a person could not install from the ISO (above)"
        return 0
    fi
    # The smallest computer has room for it all
    vm "journalctl -b -k --no-pager -g 'Out of memory|oom-kill'" && problem "a program was stopped for lack of memory"
    vm "bootc status --json | jq -r '.status.booted.image | .image.image, .version'" || problem "no version to follow"
    return 0
}
