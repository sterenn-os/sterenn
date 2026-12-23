#!/usr/bin/bash
# How long an open session takes to stop, after 40 seconds and after three
# minutes: what runs in it before each restart, and what systemd had to wait
# for or kill.
# Usage: tests/vm-switch-restarts.sh <disk dir> <image> <output dir>
set -euo pipefail
trap 'echo "::error::Command failed at line ${LINENO}: ${BASH_COMMAND}"' ERR
DISK="$(realpath "$1")"
IMAGE="$2"
# shellcheck disable=SC2034 # read by vm-lib.sh
OUT="$(realpath -m "$3")"
TESTS_DIR="$(cd "$(dirname "$0")" && pwd)"
for lib in vm-lib vm-switch-lib vm-keyring-lib; do
    # shellcheck source=/dev/null
    source "${TESTS_DIR}/${lib}.sh"
done
trap cleanup EXIT
cp "${DISK}"/{vars.fd,id_ed25519,id_ed25519.pub} "${WORK}/"
chmod 600 "${WORK}/id_ed25519"
qemu-img convert -O raw -W -m 8 "${DISK}/disk.qcow2" "${WORK}/disk.raw"
rm -f "${DISK}/disk.qcow2"
export VM_MEMORY=8192 VM_CPUS=4
ssh_credential
vm_start
boot_wait first
tools_in_vm
vm "bootc switch ${IMAGE} 2>&1 | tail -n 3"
vm_reboot switched
echo "Booted: $(booted_image)"
for i in 1 2 3 4 5; do
    stay=170
    (( i > 1 )) || stay=40
    cosmic_login demo "${DEMO_PASSWORD}" "restart-$i" "${stay}"
    saved demo one || true
    as_user demo 'rpm-ostree status >/dev/null; uptime' || true
    echo "::group::Before restart $i"
    vm 'loginctl list-sessions --no-pager; systemd-cgls --no-pager -l /user.slice | cut -c1-170 | head -n 150'
    echo '::endgroup::'
    start="$(date +%s)"
    vm_reboot "restart-$i"
    echo "RESTART $i of ${IMAGE##*:}: $(( $(date +%s) - start )) s in all, after ${stay} s"
    vm "journalctl -b -1 --no-pager -o short-monotonic | sed -n '/ystem .*reboot/,\$p' > /tmp/stop.txt
        echo \"STOPPING $i: \$(head -n 1 /tmp/stop.txt | cut -c1-20) to \$(tail -n 1 /tmp/stop.txt | cut -c1-20)\"
        grep -E 'timed out|Killing|SIGKILL|session-[0-9]+[.]scope|user@|Failed with' /tmp/stop.txt | cut -c1-220 | tail -n 60"
done
