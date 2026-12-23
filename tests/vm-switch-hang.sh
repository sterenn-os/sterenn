#!/usr/bin/bash
# Why COSMIC's settings service sometimes outlives its session: restarts with
# an open session until the time is up, and when the service is still there
# after 4 seconds, what each of its threads waits for.
# Usage: tests/vm-switch-hang.sh <disk dir> <image> <output dir> [seconds]
set -euo pipefail
trap 'echo "::error::Command failed at line ${LINENO}: ${BASH_COMMAND}"' ERR
DISK="$(realpath "$1")"
IMAGE="$2"
# shellcheck disable=SC2034 # read by vm-lib.sh
OUT="$(realpath -m "$3")"
LIMIT="${4:-2400}"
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
vm "bootc switch ${IMAGE} 2>&1 | tail -n 3"
vm_reboot switched
echo "Booted: $(booted_image)"
# The stack reader, from Fedora's own package
vm 'mkdir -p /var/lib/hang && podman run --rm -v /var/lib/hang:/out:Z quay.io/fedora/fedora:45 sh -c "dnf -y -q install elfutils >/dev/null 2>&1; cp /usr/bin/eu-stack /out/" && chcon -t bin_t /var/lib/hang/eu-stack && /var/lib/hang/eu-stack --version | head -n 1'
vm 'cat > /var/lib/hang/watch.sh' <<'WATCH'
#!/usr/bin/bash
until systemctl list-jobs --no-legend | grep -q 'reboot.target'; do sleep 0.5; done
start="$(cut -d' ' -f1 /proc/uptime)"
for after in 4 8 20; do
    sleep "${after}"
    pid="$(pgrep -x cosmic-settings | head -n 1)" || break
    {
        echo "HANG: ${after} s more after ${start}, now $(cut -d' ' -f1 /proc/uptime), process ${pid}"
        ps -eo pid,ppid,user,stat,wchan:24,args --user demo | grep -vE '\[|ps -eo' | cut -c1-140 | head -n 40
        grep -E '^(State|Threads|SigPnd|ShdPnd|SigBlk|SigCgt)' "/proc/${pid}/status"
        for task in "/proc/${pid}/task/"*; do
            echo "thread ${task##*/} $(cat "${task}/comm") wchan=$(cat "${task}/wchan") syscall=$(cut -d' ' -f1-4 "${task}/syscall")"
        done
        ls -l "/proc/${pid}/fd" | awk '{print $9, $10, $11}' | tr '\n' ';'; echo
        [[ "${after}" == 8 ]] || timeout 30 /var/lib/hang/eu-stack -p "${pid}" 2>&1 | head -n 160
    } >> /var/lib/hang/found.txt
    sync
done
WATCH
vm 'grep -v "^#" /etc/greetd/cosmic-greeter.toml
    printf "\n[initial_session]\ncommand = \"start-cosmic\"\nuser = \"demo\"\n" >> /etc/greetd/cosmic-greeter.toml'
runs=0 slow=0
while (( SECONDS < LIMIT )); do
    vm_reboot "run-${runs}"
    wait_for 90 'pgrep -u demo -x cosmic-panel' || { screenshot "no-session-${runs}"; echo "No session"; break; }
    sleep 14
    runs=$((runs + 1))
    if [[ "$(vm 'journalctl -b -1 --no-pager -o cat | grep -c "scope: Stopping timed out"')" != 0 ]]; then
        slow=$((slow + 1))
        echo "::group::SLOW restart ${runs}"
        vm 'journalctl -b -1 --no-pager -o short-monotonic | sed -n "/ystem .*reboot/,\$p" | cut -c1-220 | head -n 260; cat /var/lib/hang/found.txt; rm -f /var/lib/hang/found.txt'
        echo '::endgroup::'
    fi
    vm 'rm -f /var/lib/hang/found.txt; systemd-run --quiet --unit=hang-watch -p DefaultDependencies=no -p KillMode=none -p SendSIGKILL=no /usr/bin/bash /var/lib/hang/watch.sh'
done
echo "RESULT ${IMAGE##*:}: ${slow} slow of ${runs} restarts"
