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
# shellcheck disable=SC2034,SC2054 # read by vm-lib.sh, QEMU's commas
VM_EXTRA_ARGS=(-audiodev none,id=sound -device ich9-intel-hda -device hda-output,audiodev=sound)
ssh_credential
vm_start
boot_wait first
if [[ -n "${FIXED:-}" ]]; then
    until [[ -s "${FIXED}" ]]; do sleep 5; done
    [[ "$(cat "${FIXED}")" == made ]] || { echo "::error::The image was not made"; exit 1; }
    IMAGE=10.0.2.2:5000/sterenn:fixed
    vm "printf '[[registry]]\nlocation = \"10.0.2.2:5000\"\ninsecure = true\n' > /etc/containers/registries.conf.d/99-test.conf"
fi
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
# What the settings service does in a session, and how it ends at a log out
scheme() { as_user demo 'gsettings get org.gnome.desktop.interface color-scheme' | tr -d "'\n"; }
volume() { as_user demo 'wpctl get-volume @DEFAULT_AUDIO_SINK@' | tr -d '\n'; }
session_checks() {
    local before pid
    pid="$(vm 'pgrep -u demo -x cosmic-settings | head -n 1')"
    vm "tr '\\0' ' ' < /proc/${pid}/cmdline; echo; grep SigBlk /proc/${pid}/status; ps -o label= -p ${pid}; ls -lZ /usr/bin/cosmic-settings-daemon /usr/libexec/*settings-daemon || true"
    check 'The service gets no SIGHUP' "$(vm "grep -c '^SigBlk:.*[13579bdf]\$' /proc/${pid}/status || true")" 1
    demo_cosmic_write com.system76.CosmicTk/v1/apply_theme_global true
    sleep 3
    demo_cosmic_write com.system76.CosmicTheme.Mode/v1/is_dark false
    sleep 5
    echo "FIRST light theme: $(scheme)"
    sleep 5
    echo "FIRST light theme, 5 s later: $(scheme)"
    demo_cosmic_write com.system76.CosmicTheme.Mode/v1/is_dark true
    sleep 5
    for _ in 1 2 3 4 5 6 7 8 9 10; do
        demo_cosmic_write com.system76.CosmicTheme.Mode/v1/is_dark false
        sleep 6
        echo "Light, try: $(scheme)"
        demo_cosmic_write com.system76.CosmicTheme.Mode/v1/is_dark true
        sleep 6
        echo "Dark, try: $(scheme)"
    done
    demo_cosmic_write com.system76.CosmicTheme.Mode/v1/is_dark false
    sleep 6
    check 'Light theme, passed on to the other apps' "$(scheme)" prefer-light
    demo_cosmic_write com.system76.CosmicTheme.Mode/v1/is_dark true
    sleep 6
    check 'Dark theme, passed on to the other apps' "$(scheme)" prefer-dark
    vm 'cat /proc/asound/cards; ls -l /dev/snd; loginctl --no-legend list-sessions' || true
    as_user demo 'wpctl status | head -n 40' || true
    if ! grep -q '^Volume' <<<"$(volume)"; then
        as_user demo 'pactl load-module module-null-sink sink_name=rehearsal; sleep 2; pactl set-default-sink rehearsal; sleep 2; wpctl status | grep -A6 Sinks' || true
    fi
    before="$(volume)"
    as_user demo 'for i in 1 2 3; do busctl --user call com.system76.CosmicSettingsDaemon /com/system76/CosmicSettingsDaemon com.system76.CosmicSettingsDaemon VolumeDown; done' || true
    sleep 2
    echo "Volume: ${before}, then $(volume)"
    check 'The volume keys' "$([[ "$(volume)" != "${before}" ]] && echo changed)" changed
    vm "kill -HUP ${pid}"
    sleep 3
    check 'SIGHUP changes nothing' "$(vm 'pgrep -u demo -x cosmic-settings | head -n 1')" "${pid}"
    as_user demo 'busctl --user call com.system76.CosmicSession /com/system76/CosmicSession com.system76.CosmicSession Exit' || true
    before="${SECONDS}"
    wait_for 80 '! pgrep -u demo -x cosmic-settings' || true
    check 'The service ends at a log out' "$(vm 'pgrep -u demo -x cosmic-settings >/dev/null && echo there || echo ended')" ended
    echo "Log out: $((SECONDS - before)) s"
    check 'The login screen is back' "$(wait_for 60 'pgrep -x cosmic-greeter' && echo yes)" yes
    sleep 5
    screenshot "logged-out"
    vm 'loginctl --no-legend list-sessions; journalctl -b --no-pager -o short-monotonic | grep -iE "avc: +denied|settings-daemon|session-[0-9]+.scope" | cut -c1-200 | tail -n 25' || true
}
runs=0 slow=0
while (( runs == 0 || SECONDS < LIMIT )); do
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
session_checks
finish
