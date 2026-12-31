#!/usr/bin/bash
# Shared helpers of the virtual machine tests (vm-boot-test.sh,
# vm-update-test.sh, vm-iso-install-test.sh): install an image to a virtual disk with `bootc install`,
# boot it in QEMU (UEFI with Secure Boot, KVM), run commands over SSH, check the system,
# reboot, take screenshots and log in to the desktop.
#
# Source it after setting OUT (output directory). It sets WORK (scratch
# directory, removed on exit).
# Needs: podman, qemu-system-x86_64, OVMF, socat, openssh-client, jq, KVM.

TESTS_DIR="$(dirname "$(realpath "${BASH_SOURCE[0]}")")"
WORK="$(mktemp -d -p "${RUNNER_TEMP:-/var/tmp}" sterenn-vm.XXXXXX)"
SSH_PORT=2222
mkdir -p "${OUT}"

log() { echo "::notice::$*"; }
fail() { echo "::error::$*"; exit 1; }
# Something to look at that does not fail the test: also listed in the run
# summary (.github/actions/vm-test-results), as the log is thousands of lines
warning() {
    echo "::warning::$*"
    echo "$*" >> "${OUT}/warnings.txt"
}

cleanup() {
    if [[ -f "${WORK}/qemu.pid" ]]; then
        sudo kill "$(cat "${WORK}/qemu.pid")" 2>/dev/null || true
    fi
    sudo rm -rf "${WORK}"
}
trap cleanup EXIT

# Installs an image to a raw disk, as a user would with a bootc installer.
# Usage: vm_install <image in the root podman storage> <target image ref>
# console=ttyS0: boot messages go to the serial log.
# systemd.wants=sshd.service: SSH for the checks, only in these tests (bootc
# keeps the kernel arguments across updates).
vm_install() {
    local image="$1" target="$2"
    ssh-keygen -q -t ed25519 -N '' -f "${WORK}/id_ed25519"
    truncate -s 40G "${WORK}/disk.raw"
    log "Installing ${image} to a virtual disk"
    sudo podman run --rm --privileged --pid=host \
        --security-opt label=type:unconfined_t \
        -v /var/lib/containers:/var/lib/containers \
        -v /dev:/dev \
        -v "${WORK}:/output" \
        "${image}" \
        bootc install to-disk --via-loopback --generic-image --wipe \
            --target-imgref "${target}" \
            --root-ssh-authorized-keys /output/id_ed25519.pub \
            --karg console=tty0 --karg console=ttyS0,115200 \
            --karg systemd.wants=sshd.service \
            /output/disk.raw
    sudo chown "$(id -u):$(id -g)" "${WORK}/disk.raw"
}

# Boots the disk (UEFI, like most PCs and GNOME Boxes), with Secure Boot on
# and Microsoft's keys enrolled, as PCs come from the shop. The UEFI variables
# (boot entries) are kept from one start to the next, as on a real PC.
# Optional settings, as environment variables:
#   VM_MEMORY (MiB, default 4096: a modest PC), VM_CPUS (default: the
#   machine's processors, at most 4, CI runners have 4, so the tests run
#   faster without testing anything less)
#   VM_CDROM: an ISO in the CD drive
#   VM_SERIAL: serial log file name in OUT (default serial.log)
#   VM_EXTRA_ARGS: array of more QEMU arguments
#   VM_TIME_ZONE: the system's time zone (default: the image's, UTC)
#   VM_KEEPS_STATES: its disks can keep states of the whole machine (savevm)
vm_start() {
    local f ovmf_code="" ovmf_vars="" format=raw disk="${WORK}/disk.raw" vars="${WORK}/vars.fd"
    # Debian/Ubuntu (CI runners), then Fedora
    for f in /usr/share/OVMF/OVMF_CODE_4M.secboot.fd /usr/share/edk2/ovmf/OVMF_CODE.secboot.fd; do
        if [[ -f "${f}" ]]; then ovmf_code="${f}"; break; fi
    done
    for f in /usr/share/OVMF/OVMF_VARS_4M.ms.fd /usr/share/edk2/ovmf/OVMF_VARS.secboot.fd; do
        if [[ -f "${f}" ]]; then ovmf_vars="${f}"; break; fi
    done
    [[ -n "${ovmf_code}" && -n "${ovmf_vars}" ]] || fail "OVMF Secure Boot firmware not found"
    [[ -f "${WORK}/vars.fd" ]] || cp "${ovmf_vars}" "${WORK}/vars.fd"
    if [[ -n "${VM_KEEPS_STATES:-}" ]]; then
        for f in "${disk}" "${vars}"; do
            [[ -f "${f}.qcow2" ]] || qemu-img create -q -f qcow2 -F raw -b "${f}" "${f}.qcow2"
        done
        format=qcow2 disk+=.qcow2 vars+=.qcow2
    fi

    local extra=()
    if [[ -n "${VM_CDROM:-}" ]]; then
        # shellcheck disable=SC2054 # QEMU options are comma-separated
        extra+=(-drive file="${VM_CDROM}",media=cdrom,readonly=on)
    fi
    extra+=(${VM_EXTRA_ARGS[@]+"${VM_EXTRA_ARGS[@]}"})
    # Networks go in the public zone, where the image closes ssh: a zone of
    # the tests' own lets QEMU's gateway (the host) in, written at boot by
    # systemd-tmpfiles from a credential
    local zone='<?xml version="1.0" encoding="utf-8"?><zone><short>Tests</short><source address="10.0.2.2"/><service name="ssh"/></zone>'
    local tmpfiles
    tmpfiles="$(printf 'f /etc/firewalld/zones/sterenn-tests.xml 0644 root root - %s' "${zone}")"
    if [[ -n "${VM_TIME_ZONE:-}" ]]; then
        tmpfiles+=$'\n'"L+ /etc/localtime - - - - ../usr/share/zoneinfo/${VM_TIME_ZONE}"
    fi
    extra+=(-smbios "type=11,value=io.systemd.credential.binary:tmpfiles.extra=$(
        printf '%s\n' "${tmpfiles}" | base64 -w0)")

    log "Booting the virtual machine"
    # VM_GPU, VM_DISPLAY: another graphics card, and QEMU's display for it
    # smm=on and a secure flash: the firmware keeps the Secure Boot keys
    # out of reach of the system it starts
    qemu-system-x86_64 \
        -machine q35,smm=on,accel=kvm -cpu host -smp "${VM_CPUS:-$(( $(nproc) < 4 ? $(nproc) : 4 ))}" -m "${VM_MEMORY:-4096}" \
        -global driver=cfi.pflash01,property=secure,value=on \
        -global ICH9-LPC.disable_s3=1 \
        -drive if=pflash,format=raw,readonly=on,file="${ovmf_code}" \
        -drive if=pflash,format="${format}",file="${vars}" \
        -drive file="${disk}",format="${format}",if=virtio \
        -netdev user,id=net0,hostfwd=tcp:127.0.0.1:${SSH_PORT}-:22 \
        -device virtio-net-pci,netdev=net0 \
        -device "${VM_GPU:-virtio-vga},xres=1920,yres=1080" \
        -display "${VM_DISPLAY:-none}" \
        -serial file:"${OUT}/${VM_SERIAL:-serial.log}" \
        -monitor unix:"${WORK}/monitor.sock",server,nowait \
        -qmp unix:"${WORK}/qmp.sock",server,nowait \
        -pidfile "${WORK}/qemu.pid" -daemonize \
        "${extra[@]}"
}

# A time zone where it is 16:00 now (else 15:00 or 17:00): a city for each
# hour from UTC-10 to UTC+13, in winter and in summer alike, Europe first
afternoon_time_zone() {
    local hour zone
    for hour in 16 15 17; do
        for zone in Europe/Paris Europe/London Atlantic/Reykjavik Europe/Athens Europe/Istanbul \
                Asia/Dubai Asia/Karachi Asia/Dhaka Asia/Bangkok Asia/Singapore Asia/Tokyo \
                Australia/Brisbane Australia/Sydney Pacific/Fiji Pacific/Auckland Pacific/Honolulu \
                America/Anchorage America/Los_Angeles America/Denver America/Chicago \
                America/New_York America/Caracas America/Sao_Paulo America/Noronha Atlantic/Cape_Verde; do
            if [[ "$(TZ="${zone}" date +%H)" == "${hour}" ]]; then
                echo "${zone}"
                return
            fi
        done
    done
    echo UTC
}

# Checks that the system started with Secure Boot on, and that no kernel
# module was refused for its signature. Usage: vm_check_secure_boot <label>
#   Returns 1 if a check failed. NVIDIA image: its driver is signed with a key
#   the person enrolls at the first boot, which the virtual machine does not
#   do, so refused NVIDIA modules are expected there (it has no NVIDIA GPU).
vm_check_secure_boot() {
    local label="$1" level="${CHECK_LEVEL:-error}" state rejected
    state="$(vm 'mokutil --sb-state' 2>&1 || true)"
    echo "${label}: ${state}"
    if ! grep -q 'SecureBoot enabled' <<< "${state}"; then
        echo "::${level}::${label}: Secure Boot is not on (${state})"
        return 1
    fi
    rejected="$(vm 'journalctl -k -b --no-pager -o cat' \
        | grep -iE 'module verification failed|Key was rejected|unsigned module|Lockdown: .*module' || true)"
    [[ -z "${rejected}" ]] && return 0
    echo "${rejected}"
    if vm_status | jq -e '.status.booted.image.image.image | test("-nvidia[:@]")' >/dev/null; then
        echo "::notice::${label}: kernel modules refused with Secure Boot on (expected for the NVIDIA driver until its key is enrolled)"
        return 0
    fi
    echo "::${level}::${label}: kernel modules were refused with Secure Boot on"
    return 1
}

# True while the virtual machine is running
vm_running() {
    [[ -f "${WORK}/qemu.pid" ]] && kill -0 "$(cat "${WORK}/qemu.pid")" 2>/dev/null
}

vm() {
    ssh -q -i "${WORK}/id_ed25519" -p "${SSH_PORT}" \
        -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null \
        -o ConnectTimeout=5 -o BatchMode=yes root@127.0.0.1 "$@"
}
# Usage: in_image <file of ours>
#   Whether the image has it (an older one may not). Without it, what needs
#   it is not tested, and the log says so.
in_image() {
    vm "test -e $1" || { log "Not tested: $1 is not in this image"; return 1; }
}
monitor() {
    echo "$*" | socat - UNIX-CONNECT:"${WORK}/monitor.sock" >/dev/null
}
# QEMU's machine protocol, for what the monitor has no command for. The
# connection stays open a moment: QEMU drops the commands it has not run yet
# when it closes.
qmp() {
    { printf '%s\n' '{"execute":"qmp_capabilities"}' "$1"; sleep 0.5; } \
        | socat -t 1 - UNIX-CONNECT:"${WORK}/qmp.sock" | { grep '"error"' >&2 || true; }
}
# Usage: pointer <x> <y> [click]
#   Moves the pointer to a point of the 1920 x 1080 screen, and clicks there.
#   Needs a tablet (-device virtio-tablet-pci in VM_EXTRA_ARGS), whose
#   positions go from 0 to 32767: the virtual mouse only moves by steps that
#   the desktop speeds up.
pointer() {
    local x=$(( $1 * 32767 / 1919 )) y=$(( $2 * 32767 / 1079 )) down
    qmp '{"execute":"input-send-event","arguments":{"events":[{"type":"abs","data":{"axis":"x","value":'"${x}"'}},{"type":"abs","data":{"axis":"y","value":'"${y}"'}}]}}'
    [[ "${3:-}" == click ]] || return 0
    sleep 0.5
    for down in true false; do
        qmp '{"execute":"input-send-event","arguments":{"events":[{"type":"btn","data":{"down":'"${down}"',"button":"left"}}]}}'
    done
}

# Usage: park_pointer
#   The pointer in the bottom-right corner, out of the screenshots but for
#   its tip (the dock is centered)
park_pointer() { pointer 1919 1079; }

# power_button_x <screenshot>
#   The x of the middle of the panel's last button (the power menu). The
#   panel is centered at the top, as wide as its applets: going right from
#   the middle of the screen, it ends where the wallpaper (bluer than the
#   panel, and not an icon) shows for 10 pixels.
power_button_x() {
    python3 -I - "$1" <<'EOF_PANEL'
import sys
from collections import Counter
from PIL import Image

image = Image.open(sys.argv[1]).convert("RGB")
width = image.width
row = [image.getpixel((x, 24)) for x in range(width)]
# The panel's color: the most common one around the middle of the screen
middle = row[width // 2 - 200:width // 2 + 200]
quantized = Counter((r // 8, g // 8, b // 8) for r, g, b in middle).most_common(1)[0][0]
panel_red, _, panel_blue = (c * 8 + 4 for c in quantized)
run = 0
for x in range(width // 2, width):
    red, _, blue = row[x]
    run = run + 1 if blue >= panel_blue + 25 and red <= panel_red + 25 else 0
    if run == 10:
        # The button's middle, 22 pixels left of the panel's end
        print(x - 9 - 22)
        sys.exit(0)
sys.exit(1)
EOF_PANEL
}

# time_left_x <screenshot>: the x of a child's time left in the panel, red in its last 10 minutes
time_left_x() {
    python3 -I - "$1" <<'EOF_TIME_LEFT'
import sys
from PIL import Image

image = Image.open(sys.argv[1]).convert("RGB")
found = []
for x in range(image.width // 4, image.width * 3 // 4):
    for y in range(12, 38, 2):
        red, green, blue = image.getpixel((x, y))
        if red >= 170 and green >= 90 and blue <= red - 90:
            found.append(x)
            break
if not found:
    sys.exit(1)
print((min(found) + max(found)) // 2)
EOF_TIME_LEFT
}

# Usage: screenshot <name>
#   The screen as ${OUT}/<name>.png. QEMU may still be writing the file when
#   the monitor answers: waits until it is whole (a PNG ends with its IEND
#   chunk), 2 seconds at most, rather than 2 seconds every time (a boot test
#   takes about 45 screenshots).
screenshot() {
    local name="$1" i
    rm -f "${OUT}/${name}.png"
    echo "screendump ${OUT}/${name}.png -f png" | socat - UNIX-CONNECT:"${WORK}/monitor.sock" >/dev/null || true
    for (( i = 0; i < 20; i++ )); do
        [[ "$(tail -c 8 "${OUT}/${name}.png" 2>/dev/null | od -An -tx1 | tr -d ' \n')" == 49454e44ae426082 ]] \
            && return 0
        sleep 0.1
    done
    if [[ ! -s "${OUT}/${name}.png" ]]; then
        echo "screendump ${OUT}/${name}.ppm" | socat - UNIX-CONNECT:"${WORK}/monitor.sock" >/dev/null || true
        sleep 2
    fi
}

# Usage: login_frames <name> <seconds> <most moves> <click:x,y|key:code>
#   The login screen, as fast as QEMU takes screenshots, from just before the
#   action and for that long (tests/login-frames.py): its panel must not move
#   more times than that. The password field went away a moment when another
#   account was picked or a password checked, so the panel moved, then came
#   back. Keeps the panel in each place and in the last frame, side by side,
#   in ${SHOTS}/<name>.png. An action that changed nothing (a click that
#   missed) is said too. Warnings only.
login_frames() {
    local output moves
    if ! output="$(python3 -I "${TESTS_DIR}/login-frames.py" "${WORK}/qmp.sock" \
            "${WORK}/frames" "${OUT}/${SHOTS}/$1.png" "$2" "$4" 2>&1)"; then
        warning "Login screen ($1): no screenshots: ${output}"
        return 0
    fi
    echo "${output}"
    moves="$(sed -n 's/^moves //p' <<<"${output}")"
    if (( ${moves:-0} > $3 )); then
        warning "Login screen ($1): the panel moved ${moves} times, at most $3 expected"
    fi
    if [[ "$(sed -n 's/^changed //p' <<<"${output}")" == no ]]; then
        warning "Login screen ($1): the action changed nothing on the screen"
    fi
}

# Usage: window_frames <name> <seconds> <command>
#   Opens a window as the test user while QEMU takes screenshots as fast as
#   it can, from just before and for that long (tests/window-frames.py):
#   once shown, the window must not change after standing still a moment.
#   Tools said one thing, then another, in its rows as it read them.
#   Keeps the window in each state it took, side by side, in
#   ${SHOTS}/<name>.png. Warnings only.
window_frames() {
    local capture output late
    python3 -I "${TESTS_DIR}/window-frames.py" "${WORK}/qmp.sock" "${WORK}/frames" \
        "${OUT}/${SHOTS}/$1.png" "$2" >"${WORK}/window-frames.log" 2>&1 &
    capture=$!
    # (the screen without the window first)
    sleep 1
    # shellcheck disable=SC2086 # the program and its arguments
    demo_start $3 || warn "could not start $3"
    if ! wait "${capture}"; then
        warn "$1: no screenshots: $(cat "${WORK}/window-frames.log")"
        return 0
    fi
    output="$(cat "${WORK}/window-frames.log")"
    echo "${output}"
    if grep -qx "shown none" <<<"${output}"; then
        if ours_or_cosmic "${3%% *}"; then
            app_problem "$1: the window did not show"
        else
            warn "$1: the window did not show"
        fi
    fi
    late="$(sed -n 's/^late changes //p' <<<"${output}")"
    if (( ${late:-0} > 0 )); then
        warn "$1: the window changed ${late} times after it showed"
    fi
}

# Waits for SSH (a boot can take a few minutes)
# Usage: vm_wait_ssh [name of the screenshot taken on timeout]
vm_wait_ssh() {
    local deadline=$((SECONDS + 600))
    until vm true 2>/dev/null; do
        if (( SECONDS > deadline )); then
            screenshot "${1:-no-ssh}"
            tail -n 50 "${OUT}/${VM_SERIAL:-serial.log}" || true
            fail "The virtual machine did not answer over SSH within 10 minutes"
        fi
        sleep 10
    done
    log "The virtual machine is up"
}

# Digest of the image the system booted
# The versions on the disk, in JSON: without the line that bootc writes first,
# on the same output, while another program looks at them too
vm_status() { vm 'timeout 60 bootc status --json' | sed -n '/^{/,$p'; }
vm_booted_digest() { vm_status | jq -r '.status.booted.image.imageDigest'; }

# The SELinux refusals on the input ("avc: denied …"), each as its kind: the
# program, what it was refused, on what
selinux_kinds() {
    sed -nE 's/.*denied +(\{[^}]*\}).* comm="([^"]*)".* tclass=([^ ]*).*/\2 \1 \3/p'
}

# Those on the input that tests/selinux-refusals.txt gives no reason for. What
# a permissive domain does is noted (permissive=1), not refused.
selinux_unknown() {
    local refusal kind known
    known="$(sed -n 's/^\([^#].*\) # .*/\1/p' "${TESTS_DIR}/selinux-refusals.txt")"
    while IFS= read -r refusal; do
        [[ "${refusal}" == *denied* && "${refusal}" != *" permissive=1"* ]] || continue
        kind="$(selinux_kinds <<< "${refusal}")"
        grep -qxF -- "${kind:-no program}" <<< "${known}" || echo "${refusal}"
    done
}

# The units that failed, without those that fail because of the CI machine:
# - EXTRA_IGNORED_UNITS (e.g. "nvidia-persistenced|nvidia-cdi-refresh"): units
#   that need hardware the virtual machine lacks, such as an NVIDIA GPU
#   (nvidia-cdi-refresh.path fails with its service)
# - mcelog on AMD's processors, in an image published without its drop-in
#   (goes once stable has it)
# Returns 1 if the machine does not answer.
vm_failed_units() {
    local failed ignored="${EXTRA_IGNORED_UNITS:-none}"
    failed="$(vm 'systemctl --failed --no-legend --plain')" || return 1
    vm 'test -e /usr/lib/systemd/system/mcelog.service.d/10-sterenn-virtual.conf' || ignored+="|mcelog"
    grep -vE "^((${ignored})\\.(service|path) |$)" <<< "${failed}" || true
}

# Checks that the system started cleanly and the login screen is up.
# Usage: vm_check_system <label>
#   Logs go to OUT with the label in their name. Returns 1 if a check failed.
#   Prints the problems as GitHub errors, or as warnings when
#   CHECK_LEVEL=warning.
vm_check_system() {
    local label="$1" level="${CHECK_LEVEL:-error}" errors=0
    local state all_failed failed unit deadline rc=0

    # The first boot's apps (flatpak-preinstall.service) keep the startup
    # going for 3 to 5 minutes in CI: up to 10, as the boot test allows them
    state="$(vm 'timeout 600 systemctl is-system-running --wait' 2> "${OUT}/system-state-${label}.err")" || rc=$?
    if [[ -z "${state}" ]]; then
        # 255: SSH itself failed, 124: still starting after 10 minutes
        warning "${label}: no system state, exit code ${rc}: $(tr '\n' ' ' < "${OUT}/system-state-${label}.err")"
    fi
    if (( rc == 124 )); then
        # A slow runner or a stuck unit: what is still queued tells them apart
        vm 'systemctl list-jobs --no-pager; systemd-analyze blame --no-pager | head -n 15' || true
    fi
    vm 'journalctl -b --no-pager' > "${OUT}/journal-${label}.log" || true
    vm 'bootc status' > "${OUT}/bootc-status-${label}.txt" || true
    cat "${OUT}/bootc-status-${label}.txt"

    all_failed="$(vm 'systemctl --failed --no-legend --plain' || true)"
    failed="$(vm_failed_units)" \
        || { echo "::${level}::${label}: no list of the failed units"; errors=1; }
    if [[ -n "${all_failed}" ]]; then
        echo "Failed units (including the ignored ones):"
        echo "${all_failed}"
    fi
    if [[ "${state}" != running && "${state}" != degraded ]] || [[ -n "${failed}" ]]; then
        echo "::${level}::${label}: system state is '${state}'. Failed units: $(awk '{print $1}' <<< "${failed}" | xargs)"
        for unit in $(awk '{print $1}' <<< "${failed}"); do
            vm "journalctl -b -u ${unit} --no-pager -n 30" || true
        done
        errors=1
    fi

    # NVIDIA image: bootc applied its kernel arguments (usr/lib/bootc/kargs.d)
    if vm_status | jq -e '.status.booted.image.image.image | test("-nvidia[:@]")' >/dev/null; then
        vm 'grep -q nvidia-drm.modeset=1 /proc/cmdline && grep -q modprobe.blacklist=nouveau /proc/cmdline' \
            || { echo "::${level}::${label}: the NVIDIA kernel arguments are missing"; vm 'cat /proc/cmdline' || true; errors=1; }
    fi

    vm_check_secure_boot "${label}" || errors=1

    # SELinux as Fedora sets it, and what it refused since the start
    local selinux denials unknown
    selinux="$(vm 'getenforce')" || selinux=""
    [[ "${selinux}" == Enforcing ]] \
        || { echo "::${level}::${label}: SELinux is '${selinux}', not Enforcing"; errors=1; }
    denials="$(vm "journalctl -b -q --no-pager -o cat -g 'avc: +denied'" || true)"
    log "${label}: SELinux ${selinux:-unknown}, $(grep -c . <<< "${denials}" || true) refusals since the start"
    selinux_kinds <<< "${denials}" | sort | uniq -c | sort -rn
    unknown="$(selinux_unknown <<< "${denials}")"
    if [[ -n "${unknown}" ]]; then
        echo "::${level}::${label}: SELinux refused what tests/selinux-refusals.txt does not explain:"
        echo "${unknown}"
        errors=1
    fi

    vm 'systemctl is-active cosmic-greeter.service' \
        || { echo "::${level}::${label}: cosmic-greeter.service is not active"; errors=1; }

    # The login screen starts through a login shell as its own user: anything
    # /etc/profile.d prints there shows on the screen before it appears
    # (a "brew: Permission denied", for one). Checked on the text
    # console the login screen started on (what the user sees) and by running
    # that login shell again as the login screen's user.
    local profile_output greeter_output
    profile_output="$(vm 'stat -c "%A %U %C %n" /home/linuxbrew/.linuxbrew /home/linuxbrew/.linuxbrew/bin/brew 2>&1;
        journalctl -b _TRANSPORT=audit --no-pager 2>/dev/null | grep -i "avc.*brew" | tail -n 5;
        echo ---; { tr -s " " < /dev/vcs1; } 2>/dev/null | grep -o "[^ ]*profile\.d[^|]*" | cut -c1-300;
        runuser -u cosmic-greeter -- sh -l -c true 2>&1')" || true
    echo "Homebrew files, and login shell messages of the login screen user:"
    echo "${profile_output}"
    greeter_output="$(sed '1,/^---$/d' <<< "${profile_output}")"
    if [[ -n "${greeter_output}" ]]; then
        echo "::${level}::${label}: the login screen's login shell prints messages: ${greeter_output}"
        errors=1
    fi

    # The login screen runs its own compositor
    deadline=$((SECONDS + 120))
    until vm 'pgrep -x cosmic-comp' >/dev/null; do
        if (( SECONDS > deadline )); then
            echo "::${level}::${label}: the login screen compositor (cosmic-comp) is not running"
            vm 'journalctl -b -u cosmic-greeter.service --no-pager -n 80' || true
            errors=1
            break
        fi
        sleep 5
    done
    vm 'journalctl -b -p warning --no-pager' > "${OUT}/journal-warnings-${label}.log" || true
    return "${errors}"
}

# NVIDIA image: a card that NVIDIA's driver does not take (older than those it
# supports, or its key not allowed yet with Secure Boot on) still gets a
# picture. The kernel's own driver, kept away for NVIDIA's, takes it
# (35-nvidia.sh). QEMU has no NVIDIA card: its standard one stands in, its
# driver kept away the same way, with the image's rule written for it, added to
# the initramfs (the kernel reads an archive that is not compressed only from a
# multiple of 4 bytes). Restarts the virtual machine. Returns 1 if the login
# screen does not show.
no_nvidia_driver_checks() {
    log "A graphics card that NVIDIA's driver does not take"
    vm 'mount -o remount,rw /boot && cd "$(mktemp -d)" && mkdir -p usr/lib/udev/rules.d \
        && sed "s/0x10de/0x1234/; s/nouveau/bochs/" /usr/lib/udev/rules.d/85-sterenn-nouveau.rules \
            > usr/lib/udev/rules.d/85-stand-in.rules \
        && for initramfs in /boot/ostree/*/initramfs-*.img; do
            truncate -s %4 "${initramfs}"
            find usr | cpio --quiet -o -H newc >> "${initramfs}"
        done
        sed -i "/^options /s/$/ rd.driver.blacklist=bochs modprobe.blacklist=bochs/" /boot/loader/entries/*.conf
        systemctl poweroff' || true
    for _ in $(seq 60); do vm_running || break; sleep 2; done
    VM_GPU=VGA VM_SERIAL=serial-no-nvidia-driver.log vm_start
    vm_wait_ssh no-nvidia-driver
    if ! wait_for 120 'grep -q modprobe.blacklist=bochs /proc/cmdline && pgrep -x cosmic-greeter'; then
        echo "::error::No login screen with a graphics card that NVIDIA's driver does not take"
        vm 'cat /proc/cmdline; ls /dev/dri; journalctl -b --no-pager -u cosmic-greeter.service | tail -n 20' || true
        screenshot no-nvidia-driver
        return 1
    fi
    sleep 5
    screenshot no-nvidia-driver
}

# Usage: boot_screen_shows <passphrase|star> <name>
#   Waits for it, 2 minutes at most: the gray field of a passphrase, or the
#   release's star, both on black. The star has its wallpaper 2 seconds later,
#   so the screen is read again and again. Keeps the screenshot. Returns 1
#   without it.
boot_screen_shows() {
    local deadline=$((SECONDS + 120))
    while (( SECONDS < deadline )); do
        screenshot "$2"
        python3 -I - "$1" "${OUT}/$2.png" \
            "${TESTS_DIR}/../system_files/usr/share/plymouth/themes/sterenn" <<'EOF_BOOT' && return
import re
import sys
from pathlib import Path
from PIL import Image

what, shot, theme = sys.argv[1], Image.open(sys.argv[2]).convert("RGB"), Path(sys.argv[3])
if shot.size != (1920, 1080) or max(shot.getpixel((1800, 1000))) > 16:
    sys.exit(1)
if what == "passphrase":
    sys.exit(not all(45 < channel < 75 for channel in shot.getpixel((1000, 416))))
# (its place is for a 2560x1440 screen, branding/plymouth/build.py)
left, top = map(int, re.search(r"star\[0\]\.x = (\d+); star\[0\]\.y = (\d+);", (theme / "sterenn.script").read_text()).groups())
half = Image.open(theme / "star0.png").width / 2
sys.exit(min(shot.getpixel((int((left + half) * .75), int((top + half) * .75)))) < 200)
EOF_BOOT
    done
    echo "::error::The boot screen did not show the $1 ($2)"
    return 1
}

# The boot screen, as on an installed computer. The installer adds "rhgb quiet"
# there, not when it runs on a serial console, as in vm-iso-install-test.sh.
# Without "rhgb", or with a serial console, Plymouth writes text. The passphrase
# of an encrypted disk, refused then right, then the release's star. The disk is
# one more, made for this. Restarts the virtual machine. Returns 1 if the screen
# did not show one of them.
boot_screen_checks() {
    log "The boot screen, with the passphrase of an encrypted disk"
    local uuid=11111111-2222-3333-4444-555555555555
    truncate -s 32M "${WORK}/locked.raw"
    printf sterenn2026 | sudo podman run --rm -i --security-opt label=type:unconfined_t \
        -v "${WORK}:/output" "${IMAGE}" cryptsetup luksFormat -q --uuid "${uuid}" \
        --pbkdf pbkdf2 --pbkdf-force-iterations 1000 /output/locked.raw - \
        || { echo "::error::Could not make an encrypted disk"; return 1; }
    vm "mount -o remount,rw /boot \
        && sed -i '/^options /s/\$/ rd.luks.uuid=${uuid} rhgb quiet plymouth.ignore-serial-consoles/' /boot/loader/entries/*.conf
        systemctl poweroff" || true
    for _ in $(seq 60); do vm_running || break; sleep 2; done
    # shellcheck disable=SC2054 # QEMU options are comma-separated
    VM_EXTRA_ARGS+=(-drive file="${WORK}/locked.raw",format=raw,if=virtio)
    VM_SERIAL=serial-boot-screen.log vm_start
    boot_screen_shows passphrase boot-screen-passphrase || return 1
    type_text wrong
    monitor "sendkey ret"
    sleep 3
    boot_screen_shows passphrase boot-screen-refused || return 1
    ! cmp -s "${OUT}/boot-screen-passphrase.png" "${OUT}/boot-screen-refused.png" \
        || { echo "::error::The boot screen does not say that a passphrase is refused"; return 1; }
    type_text sterenn2026
    monitor "sendkey ret"
    boot_screen_shows star boot-screen-star || return 1
    vm_wait_ssh no-ssh-boot-screen
    wait_for 120 "test -e /dev/mapper/luks-${uuid} && pgrep -x cosmic-greeter" \
        || { echo "::error::No login screen after the boot screen"; return 1; }
}

# Usage: vm_check_tuning <label>
#   System tuning that only shows on a booted system (see the "System tuning"
#   checks of build_files/99-tests.sh for what is in the image). Returns 1 if
#   a check failed. Called once per way of installing (bootc install, ISO).
vm_check_tuning() {
    local label="$1" errors=0 unit
    local -a problems=()

    vm 'swapon --show=NAME --noheadings | grep -q zram' \
        || problems+=("no compressed RAM swap (zram)")
    for unit in systemd-oomd.service fstrim.timer tuned.service uupd.timer; do
        vm "systemctl is-active --quiet ${unit}" || problems+=("${unit} is not active")
    done
    # Of the images on Fedora's base only (99-tests.sh: every new one has them).
    # They run at the first start of a new system, which may not be this one
    for unit in atomic-update-ca-trust.service sterenn-crypto-policies.service; do
        ! in_image "/usr/lib/systemd/system/${unit}" \
            || vm "journalctl -u ${unit} -g '^Finished '" >/dev/null || problems+=("${unit} never finished")
    done
    # TRIM now rather than waiting a week: it must succeed and go through the
    # mount table, not the "/" line that the installer writes to fstab
    if vm 'systemctl start fstrim.service'; then
        vm 'journalctl -b -u fstrim.service --no-pager -o cat | tail -n 8' || true
    else
        problems+=("fstrim.service failed")
        vm 'journalctl -b -u fstrim.service --no-pager -n 20' || true
    fi
    # Kernel settings of /usr/lib/sysctl.d/60-sterenn.conf, as applied
    local setting
    for setting in vm.swappiness=180 vm.page-cluster=0 vm.dirty_bytes=268435456 \
                   vm.dirty_background_bytes=134217728 fs.inotify.max_user_instances=8192; do
        vm "[ \"\$(sysctl -n ${setting%%=*})\" = ${setting#*=} ]" \
            || problems+=("sysctl ${setting%%=*} is not ${setting#*=}")
    done
    vm 'swapon --show; oomctl | head -n 20' || true

    for problem in "${problems[@]}"; do
        echo "::error::${label}: ${problem}"
        errors=1
    done
    return "${errors}"
}

# The locks of the system's programs are for root alone. Returns 1 if not.
vm_check_locks() {
    local errors=0 locks
    if ! vm '[ "$(stat -c "%a %U" /run/uupd.lock)" = "600 root" ]'; then
        echo "::error::/run/uupd.lock is missing or open to others"
        errors=1
    fi
    locks="$(vm "find /run/sterenn* /var/lib/sterenn* -type f \( -name '*.lock' -o -name lock \) -perm /077")" || true
    if [[ -n "${locks}" ]]; then
        echo "::error::Locks open to others: ${locks//$'\n'/ }"
        errors=1
    fi
    return "${errors}"
}

# Sound: the test user's session plays to the virtual machine's sound card
# (vm-boot-test.sh adds one) through PipeWire and WirePlumber, not to a
# dummy output. Returns 1 if not.
sound_checks() {
    local sink
    sink="$(vm "runuser -u ${DEMO_USER} -- env ${DEMO_ENV} wpctl inspect @DEFAULT_AUDIO_SINK@" 2>&1)" || sink=""
    if grep -q 'node.name = "alsa_output\.' <<<"${sink}"; then
        log "Sound: $(grep -E 'node\.(name|description) =' <<<"${sink}" | tr -s ' ' | tr '\n' ' ')"
        return 0
    fi
    echo "::error::Sound: the session does not play to the sound card ($(tr '\n' ' ' <<<"${sink}" | cut -c1-300))"
    vm "cat /proc/asound/cards; runuser -u ${DEMO_USER} -- env ${DEMO_ENV} wpctl status" 2>&1 | head -n 40 || true
    return 1
}

# Homebrew, which the command line and developer tools recipes use
# (60-custom.just): the test user's terminal finds it, and it installs, runs
# and removes a small formula from its prebuilt bottles. Before that, a
# terminal says how to add this missing command, and to another account, who
# can. zsh asks that other account nothing about Homebrew's completions
# (from its second terminal on). Returns 1 if not.
brew_checks() {
    local output typed="timeout 60 python3 -Ic 'import pty, sys; pty.spawn(sys.argv[1:])'"
    output="$(vm "cd / && for user in ${DEMO_USER} nobody; do
        runuser -u \$user -- ${typed} bash -lic hello < /dev/null
    done" 2>&1)"
    if [[ "${output}" != *"brew install hello"*Alex*"brew install hello"* ]]; then
        echo "::error::A missing command: the terminal does not say how to add it: $(tr '\n' ';' <<<"${output}" | cut -c1-1500)"
        return 1
    fi
    output="$(vm "install -d -o nobody /tmp/zsh && install -o nobody /etc/skel/.zshrc /tmp/zsh && cd / && for terminal in 1 2; do
        runuser -u nobody -- env HOME=/tmp/zsh ${typed} zsh -ic 'echo zsh-ready' < /dev/null
    done" 2>&1)"
    if [[ "${output}" != *zsh-ready*zsh-ready* || "${output}" == *insecure* ]]; then
        echo "::error::zsh, for an account without Homebrew: $(tr '\n' ';' <<<"${output}" | cut -c1-1500)"
        return 1
    fi
    output="$(vm "runuser -u ${DEMO_USER} -- env HOMEBREW_NO_AUTO_UPDATE=1 HOMEBREW_NO_ENV_HINTS=1 \
        bash -lic 'cd && command -v brew && brew install --quiet hello && hello && brew uninstall --quiet hello'" 2>&1)" \
        && grep -qx 'Hello, world!' <<<"${output}" && return 0
    echo "::error::Homebrew: the test user could not install and run a formula: $(tail -n 15 <<<"${output}" | tr '\n' ';' | cut -c1-1500)"
    return 1
}

# The passwords of an account that comes from a system where oo7 keeps them,
# copied by the session's service. Returns 1 if they are not.
saved_passwords_checks() {
    local output
    output="$(vm "runuser -u ${DEMO_USER} -- env ${DEMO_ENV} bash -s -- ${DEMO_PASSWORD}" \
        < "${TESTS_DIR}/vm-saved-passwords-checks.sh" 2>&1)" && return 0
    echo "::error::Saved passwords: $(tail -n 25 <<<"${output}" | tr '\n' ';' | cut -c1-1500)"
    return 1
}

# Desktop screenshots, to check the look without a PC: logs a test user in
# through the login screen, then opens a few views and apps. Only a login that
# does not give a COSMIC session is a failure (desktop_tour returns 1). A
# missing screenshot or app is a warning: it doesn't keep a working image from
# shipping.
# Files are numbered in the order they are taken (tests/screenshot-sheet.py).
DEMO_USER=demo
DEMO_PASSWORD=sterennos  # letters only: typed as US QWERTY key codes below
SHOTS=screenshots
# The parental warnings' notifications carry Parental controls' icon
PARENTAL_ICON=sterenn-parental-controls

type_text() {
    local i key
    for (( i = 0; i < ${#1}; i++ )); do
        key="${1:i:1}"
        case "${key}" in
            .) key="dot" ;;
            /) key="slash" ;;
        esac
        monitor "sendkey ${key}"
        sleep 0.15
    done
}
# Usage: console_login <account>: types its name and DEMO_PASSWORD on the
#   third text console, left on screen. Returns 1 when no prompt came.
#   kmscon draws the consoles and starts login, whose terminal is not tty3.
#   login gives 60 seconds, then another one asks for a name again: the one
#   that waits is ended, or it could stop between the name and the password.
console_login() {
    local waiting
    vm 'chvt 3' && wait_for 30 'pgrep -x login' || return 1
    waiting="$(vm 'pgrep -x login; pkill -x login')"
    wait_for 30 "pgrep -x login | grep -vxF '${waiting}'" || return 1
    sleep 4
    type_text "$1"
    monitor "sendkey ret"
    sleep 4
    type_text "${DEMO_PASSWORD}"
    monitor "sendkey ret"
}
wait_for() {
    local seconds="$1"; shift
    local deadline=$((SECONDS + seconds))
    until vm "$@" >/dev/null 2>&1; do
        (( SECONDS > deadline )) && return 1
        sleep 1
    done
}
# Until the apps of the first start are installed. (its service is "inactive"
# before the network is there, and "active" once done)
first_apps_installed() {
    wait_for 900 "systemctl is-active --quiet flatpak-preinstall.service" \
        || warning "The apps of the first start are not installed after 15 minutes"
}
warn() { warning "Desktop screenshots: $*"; }
# Usage: still_watch, <start a program>, still_wait
#   The wait between starting a program and its screenshot: until its window
#   has opened and the screen stands still (tests/wait-still.py, which says
#   what it waited for), 4 seconds at least and 12 at most after the start.
#   A page that fills late after standing still (from the network, or from a
#   service that has to start) gets a fixed wait of 12 seconds instead.
#   still_cancel: when the program did not start.
still_watch() {
    python3 -I "${TESTS_DIR}/wait-still.py" "${WORK}/qmp.sock" "${WORK}/frames" 5 3 13 \
        > "${WORK}/still.log" 2>&1 &
    STILL_PID=$!
    # (its first frame is the screen without the window)
    sleep 1
}
still_wait() {
    if wait "${STILL_PID}"; then
        cat "${WORK}/still.log"
    else
        echo "no frames ($(tr '\n' ' ' < "${WORK}/still.log")): waiting 12 s"
        sleep 12
    fi
}
still_cancel() {
    kill "${STILL_PID}" 2>/dev/null || true
    wait "${STILL_PID}" 2>/dev/null || true
}
# Usage: close_app <pattern of the whole command line, as pkill -f reads it>
#   Stops a program of the test user, waits until it is gone (3 seconds at
#   most), then a moment for its window to leave the screen.
close_app() {
    vm "pkill -u ${DEMO_USER} -f '$1'
        for i in \$(seq 30); do pgrep -u ${DEMO_USER} -f '$1' >/dev/null || break; sleep 0.1; done" || true
    sleep 1
}
# A problem the boot test fails on but the update test only warns about (its
# account was made by the previous image): what a new account gets at its
# first login (COSMIC's first-run assistant, Sterenn OS's tour), what starts
# with the session and what a terminal shows. Kept in DESKTOP_PROBLEMS for
# the boot test.
DESKTOP_PROBLEMS=()
desktop_problem() { warn "$*"; DESKTOP_PROBLEMS+=("$*"); }

# A COSMIC or Sterenn OS app that closed by itself or showed no window, in
# both tests: vm_check_crashes fails on it
APP_PROBLEMS=()
app_problem() { echo "::error::Desktop screenshots: $*"; APP_PROBLEMS+=("$*"); }
ours_or_cosmic() { [[ "${1##*/}" == sterenn* || "${1##*/}" == cosmic* ]]; }

# Usage: demo_start [VARIABLE=value...] <program> [arguments...]
#   Starts a program as the test user, in its session, with its output in the
#   journal under the program's name: a panic shows there (vm_check_crashes).
demo_start() {
    local settings=""
    while [[ "$1" == *=* ]]; do settings+=" $1"; shift; done
    vm "runuser -u ${DEMO_USER} -- env ${DEMO_ENV}${settings} \
        setsid -f systemd-cat -t ${1##*/} $* >/dev/null 2>&1 </dev/null"
}

# Usage: window_open [VARIABLE=value...] <program> [arguments...]
#   demo_start, then the wait for its window (still_watch). Returns 1 when
#   the program did not start.
window_open() {
    still_watch
    demo_start "$@" || { still_cancel; return 1; }
    still_wait
}

# Usage: app_shown <program> [watched]
#   After the wait for the window of a program the tour started: the program
#   must still run and, when still_watch watched the screen, its window must
#   have shown. Otherwise its last output goes to the log, as an app problem
#   for a COSMIC or Sterenn OS program, a warning for any other.
app_shown() {
    local program="$1" problem=""
    if ! vm "pgrep -u ${DEMO_USER} -f '^(/usr/bin/)?${program}( |\$)'" >/dev/null; then
        problem="closed by itself"
    elif [[ "${2:-}" == watched ]] && grep -q '^no window' "${WORK}/still.log"; then
        problem="showed no window"
    fi
    [[ -n "${problem}" ]] || return 0
    log "${program##*/}, its last output: $(vm "journalctl -b --no-pager -o cat -t ${program##*/} | tail -n 15" \
        2>/dev/null | tr '\n' ';' | cut -c1-2000)"
    if ours_or_cosmic "${program}"; then
        app_problem "${program##*/} ${problem}"
    else
        warn "${program##*/} ${problem}"
    fi
}

# Gives an account one of the system's pictures, as a family would choose
# it: each person keeps theirs in every screenshot. The login screen shows
# it once sterenn-login-pictures has copied it.
# Usage: account_picture <user> <name of a picture in /usr/share/pixmaps/faces>
account_picture() {
    local face="/usr/share/pixmaps/faces/$2.png"
    vm "busctl --system call org.freedesktop.Accounts /org/freedesktop/Accounts \
            org.freedesktop.Accounts FindUserByName s $1 >/dev/null \
        && busctl --system call org.freedesktop.Accounts /org/freedesktop/Accounts/User\$(id -u $1) \
            org.freedesktop.Accounts.User SetIconFile s ${face}" \
        && wait_for 15 "cmp -s ${face} /var/lib/AccountsService/icons/$1" \
        || warning "Could not give $1 its picture"
}

# Creates the test user if needed and shows it on the login screen (the
# login screen reads the accounts when it starts)
demo_user() {
    if ! vm "id ${DEMO_USER}" >/dev/null 2>&1; then
        vm "useradd -m -c Alex ${DEMO_USER} && echo ${DEMO_USER}:${DEMO_PASSWORD} | chpasswd" \
            || { warn "could not create the test user"; return 1; }
        account_picture "${DEMO_USER}" astronaut
    fi
    # The computer's name, shown in the terminal screenshot: Sterenn OS's
    # default, "sterenn" (DEFAULT_HOSTNAME in os-release, which
    # NetworkManager keeps). Images published before it (the update test's
    # first boot, the ISO install test) can take a name from the runner's
    # network (ip-10-0-2-15), which changes from one run to the next: they
    # get "sterenn" set.
    local name
    name="$(vm 'cat /proc/sys/kernel/hostname' || true)"
    if [[ "${name}" != sterenn ]]; then
        desktop_problem "the computer is named '${name}', not sterenn"
        vm 'hostnamectl hostname sterenn' || warn "could not set the computer name"
    fi
    # Not while it starts: a stop can then last until its limit, which counts
    # as a failure and starts plymouth-quit.service (OnFailure=), and that
    # cancels the restart (Conflicts=)
    wait_for 120 'pgrep -x cosmic-greeter' || { warn "the login screen did not start"; return 1; }
    sleep 10
    vm 'systemctl restart cosmic-greeter.service' \
        || { warn "could not restart the login screen"
             vm 'journalctl -b -u cosmic-greeter.service -u plymouth-quit.service --no-pager -n 60' || true
             return 1; }
    wait_for 120 'pgrep -x cosmic-greeter' || { warn "the login screen did not come back"; return 1; }
    sleep 20
}

# While an account has rules, editing an entry of the boot menu asks for a
# password (parental_boot.rs), and /boot stays read-only for the programs
# that do not set it. Returns 1 if not.
boot_menu_locked() {
    wait_for 60 "grep -q '^GRUB2_PASSWORD=' /boot/grub2/user.cfg" \
        && ! vm 'touch /boot/grub2/test 2>/dev/null' && return
    vm 'findmnt -n -T /boot/grub2; ls -lZ /boot/grub2; journalctl -b --no-pager -n 40 \
        -u "sterenn-boot-menu@*.service" -u sterenn-parental-controls.service' || true
    return 1
}

# The versions' names in the boot menu (boot_names.rs), in the order of the
# menu: the one that starts by itself, then whether each other one came
# before or after it, with its number. In English, or with the words given
# for the current, previous, newer and older ones. Returns 1 if not.
boot_names_right() {
    local words=("${1:-current version of}" "${2:-previous version of}" "${3:-newer version of}" "${4:-older version of}")
    local titles versions word latest i earlier=0 wrong=0
    # (this start writes them when an older system wrote the versions)
    wait_for 60 'test ! -e /usr/lib/systemd/system/sterenn-boot-names.service \
        || systemctl is-active -q sterenn-boot-names.service' || wrong=1
    mapfile -t titles < <(vm 'for entry in $(ls -rv /boot/loader/entries/ostree-*.conf); do sed -n "s/^title //p" "${entry}"; done')
    mapfile -t versions < <(vm 'rpm-ostree status --json' | jq -r '.deployments[] | select(.staged | not) | .version')
    echo "Boot menu:"
    printf '  %s\n' "${titles[@]}"
    (( ${#versions[@]} > 0 && ${#titles[@]} == ${#versions[@]} )) || wrong=1
    for i in "${!versions[@]}"; do
        latest="$(printf '%s\n' "${versions[0]%%-*}" "${versions[i]%%-*}" | sort -V | tail -n 1)"
        if (( i == 0 )); then
            word="${words[0]}"
        elif [[ "${latest}" != "${versions[0]%%-*}" ]]; then
            word="${words[2]}"
        else
            word="${words[1]}"
            # (a third one, kept by hand)
            (( ++earlier == 1 )) || word="${words[3]}"
        fi
        [[ "${titles[i]:-}" == "Sterenn OS, ${word} "*" (F${versions[i]})" ]] || wrong=1
    done
    (( wrong == 0 )) && return
    vm 'cat /etc/locale.conf; grep -H . /boot/loader/entries/*; findmnt -n -T /boot; ls -lZ /boot/loader/entries/
        journalctl --no-pager -o short-precise -n 60 -u sterenn-boot-names.service -u ostree-finalize-staged.service' || true
    return 1
}

# Another version of the system on the disk, which is this one again: it is
# written as an update is, while the computer stops. names_after_a_stop then
# checks, at the next start, that its name came with it, and not from that
# start. Returns 1 if not.
stage_same_version() {
    vm 'rpm-ostree kargs --append-if-missing=sterenn.names-test=1' && return
    vm 'journalctl -b --no-pager -n 40 -u rpm-ostreed.service' || true
    return 1
}
names_after_a_stop() {
    local written wrong=0
    vm 'grep -qw sterenn.names-test=1 /proc/cmdline' \
        || { echo "The version written during the stop did not start"; wrong=1; }
    boot_names_right "$@" || wrong=1
    written="$(vm 'journalctl -b --no-pager -o cat -u sterenn-boot-names.service')" \
        || { echo "The journal could not be read"; wrong=1; }
    if grep '^Named ' <<<"${written}"; then
        echo "The names above were written by this start, not by the stop before it"
        vm 'journalctl -b -1 --no-pager -o short-precise -u sterenn-boot-names.service -u ostree-finalize-staged.service' || true
        wrong=1
    fi
    return "${wrong}"
}

# Logs the test user in with the keyboard, as a person would, and sets
# DEMO_ENV to the environment of its session, its language included (the
# apps the tests open speak it, as the ones a person opens). The password is
# typed a second time if the first try gives no session (a key lost by the
# virtual keyboard is not a broken image).
# Usage: demo_login <name of the screenshot taken if it fails>
demo_login() {
    mkdir -p "${OUT}/${SHOTS}"
    local try
    for try in 1 2; do
        if (( try == 2 )); then
            screenshot "${SHOTS}/$1"
            warn "no COSMIC session after the first try, typing the password again"
            monitor "sendkey ctrl-a"
            monitor "sendkey backspace"
            sleep 1
        fi
        type_text "${DEMO_PASSWORD}"
        monitor "sendkey ret"
        local typed="${SECONDS}"
        if wait_for 120 "pgrep -u ${DEMO_USER} -x cosmic-panel"; then
            # To follow over time (to within a second or two: SSH checks)
            log "Session: the panel ran $((SECONDS - typed)) s after the password"
            break
        fi
        if (( try == 2 )); then
            screenshot "${SHOTS}/$1"
            warn "the test user did not get a COSMIC session"
            vm 'journalctl -b --no-pager -n 80 _UID=$(id -u cosmic-greeter) + _SYSTEMD_UNIT=cosmic-greeter.service
                ps -eo user,etime,wchan:24,args | grep -iE "greet|pam|polkit"' || true
            return 1
        fi
    done
    local uid run_dir wayland from_panel
    uid="$(vm "id -u ${DEMO_USER}")"
    run_dir="/run/user/${uid}"
    wayland="$(vm "ls ${run_dir} | grep -E '^wayland-[0-9]+\$' | head -n 1")"
    [[ -n "${wayland}" ]] || { warn "no Wayland socket in ${run_dir}"; return 1; }
    # The session's language settings, from its panel, in place of SSH's, the
    # database its programs keep GTK's settings in (COSMIC has its own), and
    # what tells them where to draw (without it some apps only try X11)
    from_panel="$(vm "tr '\\0' '\\n' < /proc/\$(pgrep -u ${DEMO_USER} -x cosmic-panel | head -n 1)/environ" \
        | grep -E '^(LANG|LANGUAGE|LC_ALL|LC_MESSAGES|DCONF_PROFILE|DISPLAY|XDG_SESSION_TYPE|XDG_CURRENT_DESKTOP)=' | tr '\n' ' ' || true)"
    DEMO_ENV="-u LANG -u LANGUAGE -u LC_ALL -u LC_MESSAGES ${from_panel}XDG_RUNTIME_DIR=${run_dir} WAYLAND_DISPLAY=${wayland} DBUS_SESSION_BUS_ADDRESS=unix:path=${run_dir}/bus"
}

# The start of the tour only: the test user logs in at the login screen and
# gets a COSMIC session, with a screenshot of each. For an image the whole
# tour does not run on (vm-boot-test.sh, BOOT_TEST=short). Returns 1 without
# a session.
desktop_login() {
    mkdir -p "${OUT}/${SHOTS}"
    demo_user || return 1
    screenshot "${SHOTS}/01-login-screen"
    demo_login 02-login-failed || return 1
    # The session starts its programs, and the tour opens (a new account)
    sleep 30
    screenshot "${SHOTS}/02-first-login"
}

# What's inside, Advanced and the terminal as a computer on the
# stable channel shows them: this image's version without the test build's
# own suffix, from a made-up os-release and rpm-ostree status
# (STERENN_OS_RELEASE, STERENN_UPDATES_STATUS_JSON). Prints the settings to
# put before the command, or nothing.
STABLE_IMAGE="ostree-image-signed:docker://ghcr.io/sterenn-os/sterenn:stable"
stable_preview() {
    local booted version
    booted="$(vm 'rpm-ostree status --json' \
        | jq -r '.deployments[] | select(.booted) | .version' 2>/dev/null || true)"
    [[ "${booted}" =~ ^([0-9]+\.[0-9]{8}) ]] \
        || { warn "the test build's own version is shown (${booted:-not known})" >&2; return 0; }
    version="${BASH_REMATCH[1]}"
    vm "mkdir -p /run/sterenn && sed -E 's/^IMAGE_VERSION=.*/IMAGE_VERSION=\"${version}\"/; s/\(F${version}[^)]*\)/(F${version})/' \
            /usr/lib/os-release > /run/sterenn/preview-os-release" || return 0
    jq -n --arg version "${version}" --arg image "${STABLE_IMAGE}" \
        '{deployments: [{version: $version, "container-image-reference": $image, booted: true, staged: false}]}' \
        | vm "cat > /run/sterenn/preview-status.json && chmod 644 /run/sterenn/preview-*" || return 0
    echo "STERENN_OS_RELEASE=/run/sterenn/preview-os-release STERENN_UPDATES_STATUS_JSON=/run/sterenn/preview-status.json "
}

# COSMIC's first-run assistant (cosmic-initial-setup) must not open: new
# accounts skip it (build_files/20-cosmic.sh)
no_first_run() {
    vm "pgrep -u ${DEMO_USER} -f cosmic-initial-setup" >/dev/null || return 0
    screenshot "${SHOTS}/02-first-run"
    desktop_problem "COSMIC's first-run assistant opened at the login"
    vm "pkill -u ${DEMO_USER} -f cosmic-initial-setup" || true
    sleep 8
}

# What starts with the session, apart from the desktop itself
login_services() {
    local started
    # Backups (Déjà Dup): its package starts the monitor that runs the
    # automatic backups at login (a Flatpak could not, see 30-packages.sh)
    wait_for 30 "pgrep -u ${DEMO_USER} -f deja-dup-monitor" \
        || desktop_problem "the Déjà Dup backup monitor did not start at login"
    # COSMIC's settings service runs without SIGHUP, the first bit of the
    # signals it blocks (/usr/libexec/sterenn-settings-daemon)
    vm "grep -q '^SigBlk:.*[13579bdf]\$' /proc/\$(pgrep -u ${DEMO_USER} -f '^/usr/libexec/cosmic-settings-daemon' | head -n 1)/status" \
        || desktop_problem "COSMIC's settings service does not run, or gets SIGHUP"
    # (what it starts would not get SIGHUP either: nothing known today)
    started="$(vm "ps -o args= --ppid \$(pgrep -u ${DEMO_USER} -f '^/usr/libexec/cosmic-settings-daemon' | head -n 1)" || true)"
    [[ -z "${started}" ]] || warning "COSMIC's settings service started, without SIGHUP: ${started}"
    # The Games folder (sterenn-games-folder.service), next to the folders of
    # xdg-user-dirs. English here, the test system has no language set
    wait_for 30 "grep -qx 'XDG_GAMES_DIR=\"\$HOME/Games\"' /home/${DEMO_USER}/.config/user-dirs.dirs \
            && test -d /home/${DEMO_USER}/Games" \
        || desktop_problem "the Games folder was not made at login"
}

# The whole tour: login screen, first login, desktop, App Library, a few apps
# and the lock screen
desktop_tour() {
    mkdir -p "${OUT}/${SHOTS}"
    demo_user || return 1
    # New accounts get the first steps tour
    local first_steps=false
    vm "test -e ~${DEMO_USER}/.config/sterenn/first-steps-pending" && first_steps=true
    screenshot "${SHOTS}/01-login-screen"
    demo_login 02-login-failed || return 1
    # The website shows these screenshots in every language: in English, the
    # test system's (none set). Dark: tests/check-site-shots.py
    local setting
    for setting in ${DEMO_ENV}; do
        [[ "${setting}" =~ ^(LANG|LANGUAGE|LC_ALL|LC_MESSAGES)=(.*)$ ]] || continue
        [[ "${BASH_REMATCH[2]}" =~ ^((C|POSIX|en)([._@:].*)?)?$ ]] \
            || desktop_problem "the session is not in English (${setting}), as the website's screenshots must be"
    done

    # First login: our tour opens
    sleep 30
    no_first_run
    # The top of the screen starts with a band of dots, as high as the
    # panel, that stays until the desktop is drawn again (this VM draws
    # without a GPU): the light theme and back draw it again, once the apps
    # that open at login are there. One still starting during the switch can
    # miss the way back and stay light.
    if [[ "${first_steps}" == true ]]; then
        wait_for 60 "pgrep -u ${DEMO_USER} -f 'sterenn-tour --first-login\$'" || true
    fi
    wait_for 30 "pgrep -u ${DEMO_USER} -f cosmic-app-library" || true
    sleep 5
    redraw_desktop || warn "could not draw the desktop again before the screenshots"
    park_pointer
    if [[ "${first_steps}" == true ]]; then
        first_steps_shots || true
    fi
    login_services

    screenshot "${SHOTS}/03-desktop"
    dock_checks

    # App Library (Super+A): the application icons
    monitor "sendkey meta_l-a"
    sleep 5
    screenshot "${SHOTS}/04-app-library"
    monitor "sendkey esc"
    sleep 3
    workspaces_shot

    # Files (the folder icons: the test user's home, in grid view), Settings
    # (accent, theme), COSMIC Store (our rebuild, which no other step starts:
    # a crash fails vm_check_crashes), Control Center (its home, tools, the
    # computer's name being changed, a failure card, the developer tools
    # and games lists, Change computers, Web apps
    # without its sites' logos for the screenshot comparison, then with the
    # logos that came in the usual wait, which shows they come quickly),
    # Backups, Keyboard shortcuts, Tonight's sky and Capsule of the day
    # (Sterenn OS's own apps, images before them skip them). A command may
    # start with VARIABLE=value settings.
    local entry name cmd program settings fixed stable
    stable="$(stable_preview)"
    for entry in "05-files|cosmic-files /home/${DEMO_USER}" "06-settings|cosmic-settings appearance" \
        "06-settings-accessibility|cosmic-settings accessibility" "06-store|cosmic-store" \
        "06-tools-overview|/usr/libexec/sterenn-tools" \
        "06-tools-tiles|STERENN_TOOLS_PREVIEW=tiles /usr/libexec/sterenn-tools" \
        "06-tools-space|/usr/libexec/sterenn-tools --tool space" \
        "06-tools-inside|${stable}/usr/libexec/sterenn-tools --tool inside" \
        "06-tools-rename|${stable}STERENN_TOOLS_PREVIEW=rename /usr/libexec/sterenn-tools" \
        "06-tools-software|/usr/libexec/sterenn-tools --tool apps" \
        "06-tools-look|/usr/libexec/sterenn-tools --tool look" \
        "06-tools-repair|/usr/libexec/sterenn-tools --tool repair" \
        "06-tools-advanced|${stable}/usr/libexec/sterenn-tools --tool advanced" \
        "06-tools-help|/usr/libexec/sterenn-tools --tool help" \
        "06-tools-remote-help|/usr/libexec/sterenn-tools --tool remote-help" \
        "06-tools-failure|STERENN_TOOLS_PREVIEW=failure /usr/libexec/sterenn-tools --tool space" \
        "06-tools-developer|STERENN_TOOLS_PREVIEW=developer-tools /usr/libexec/sterenn-tools --tool apps" \
        "06-tools-games|STERENN_TOOLS_PREVIEW=games /usr/libexec/sterenn-tools --tool apps" \
        "06-tools-disks|/usr/libexec/sterenn-tools --tool disks" \
        "06-tools-transfer|/usr/libexec/sterenn-tools --tool transfer" \
        "06-tools-backup|STERENN_TOOLS_PREVIEW=backup /usr/libexec/sterenn-tools --tool backup" \
        "06-tools-print|/usr/libexec/sterenn-tools --tool print" \
        "06-tools-phone|STERENN_TOOLS_PREVIEW=phone /usr/libexec/sterenn-tools --tool phone" \
        "06-backups|deja-dup" \
        "06-tools-web-apps|STERENN_TOOLS_PREVIEW=offline /usr/libexec/sterenn-tools --tool web-apps" \
        "06-tools-web-apps-logos|/usr/libexec/sterenn-tools --tool web-apps" \
        "06-quick-menu|/usr/libexec/sterenn-tools --quick" \
        "06-shortcuts|/usr/libexec/sterenn-tour --shortcuts" \
        "06-sky|/usr/libexec/sterenn-sky" "06-capsule|/usr/libexec/sterenn-capsule"; do
        name="${entry%%|*}"
        cmd="${entry#*|}"
        settings=""
        while [[ "${cmd%% *}" == *=* ]]; do
            settings+=" ${cmd%% *}"
            cmd="${cmd#* }"
        done
        program="${cmd%% *}"
        [[ "${program}" != /* ]] || in_image "${program}" || continue
        # The screenshot once the window is there and filled (still_watch).
        # A fixed wait for the pages that fill late after standing still:
        # COSMIC Store (it reads the app catalogs), Tools opened for the first
        # time (its rows wait for rpm-ostree, flatpak and fwupd, which has to
        # start) and the Web apps logos (from the network).
        fixed=false
        case "${name}" in
            06-store|06-tools-overview|06-tools-web-apps-logos) fixed=true ;;
        esac
        [[ "${fixed}" == true ]] || still_watch
        # shellcheck disable=SC2086 # settings and arguments, one word each
        if ! demo_start ${settings} ${cmd}; then
            warn "could not start ${cmd}"
            [[ "${fixed}" == true ]] || still_cancel
            continue
        fi
        if [[ "${fixed}" == true ]]; then
            sleep 12
            # The website shows the Web apps with their logos: all of the
            # built-in sites' (webapps.rs), each one a picture of its own
            # (.png or .svg, .none: the site gave none)
            if [[ "${name}" == 06-tools-web-apps-logos ]]; then
                local sites
                sites="$(sed -n '/^pub const SITES/,/^];/p' "${TESTS_DIR}/../build_files/first_steps/src/webapps.rs" \
                    | grep -c '"https://')"
                if wait_for 40 "test \"\$(ls /home/${DEMO_USER}/.cache/sterenn/site-icons \
                        | grep -cE '\\.(png|svg)\$')\" -ge ${sites}"; then
                    sleep 3
                else
                    warn "the Web apps page is missing some of the ${sites} sites' logos"
                    vm "ls -l /home/${DEMO_USER}/.cache/sterenn/site-icons" || true
                fi
            fi
        else
            # (not in a subshell, which could not wait for the watcher)
            echo -n "${name}: "
            still_wait
        fi
        app_shown "${program}" "$([[ "${fixed}" == true ]] || echo watched)"
        # (Files opens in list view: Ctrl+2 shows the folders as a grid of
        # big icons. Files keeps the choice for this account)
        if [[ "${name}" == 05-files ]]; then
            monitor "sendkey ctrl-2"
            sleep 3
        fi
        screenshot "${SHOTS}/${name}"
        # Its list changes with each letter (a crash fails vm_check_crashes)
        if [[ "${name}" == 06-quick-menu ]]; then
            type_text wifi
            sleep 2
        fi
        # COSMIC Store's software sources, from its gear button (the window
        # is centered): Flathub and COSMIC Flatpak, system-wide, are shown
        # as included, FlatPark can be added (build_files/store/patch.py)
        if [[ "${name}" == 06-store ]]; then
            pointer 1327 158 click
            park_pointer
            sleep 3
            screenshot "${SHOTS}/06-store-sources"
        fi
        # The workspaces overview again, with a window in it: on a screen
        # drawn by the processor, as in this VM, window captures need the
        # compositor change in build_files/compositor/patch.py
        if [[ "${name}" == 05-files ]]; then
            workspaces_shot 05-workspaces-window
        fi
        # The whole program name: "cosmic-settings" alone would also stop
        # cosmic-settings-daemon (COSMIC 1.12's session does not start it again,
        # and every app then misses setting changes), "cosmic-files" the
        # Files applet
        close_app "^(/usr/bin/)?${program}( |\$)"
    done
    vm "rm -f /run/sterenn/preview-*" || true

    # Tools opened again: from its first frame, its rows say what they said
    # when it was last read in full (opened above), so nothing changes as it
    # reads them again
    if in_image /usr/libexec/sterenn-tools; then
        window_frames 06-tools-overview-frames 8 /usr/libexec/sterenn-tools
        close_app '^/usr/libexec/sterenn-tools'
    fi

    # Web apps: an address typed or pasted in Another site
    web_apps_address_checks

    # Updates while a new version downloads: its progress bar, from a
    # progress file like the one bootc's download writes (update_progress.rs).
    # This one and the next are taken before the light theme step: with
    # COSMIC 1.12, the Updates windows opened after it were not the active
    # window (no accent border)
    local progress=/run/sterenn/update-progress.jsonl
    if in_image /usr/libexec/sterenn-updates \
        && vm "mkdir -p /run/sterenn && printf '%s\\n' \
            '{\"type\":\"ProgressBytes\",\"task\":\"pulling\",\"bytes\":1288490188,\"bytesTotal\":2147483648}' \
            > ${progress}"; then
        if window_open /usr/libexec/sterenn-updates; then
            app_shown /usr/libexec/sterenn-updates watched
            screenshot "${SHOTS}/06-updates-progress"
            close_app '^/usr/libexec/sterenn-updates'
        fi
        vm "rm -f ${progress}" || true
    fi

    # Updates with a new version ready for the next restart, as a computer
    # on the stable channel shows it once the weekly update has downloaded:
    # the website shows this one (06-updates-light shows the test system's
    # own state). The test system has no such update, so the page reads a
    # made-up rpm-ostree status (STERENN_UPDATES_STATUS_JSON, updates_status.rs):
    # this image's version as the update, the stable versions of one and two
    # weeks before as the current and previous ones. Nothing found by a check
    # either: the test system's own finds the CI's latest test build.
    local booted ready=/run/sterenn/updates-ready.json none="STERENN_UPDATES_FOUND_JSON=/dev/null"
    booted="$(vm 'rpm-ostree status --json' \
        | jq -r '.deployments[] | select(.booted) | .version' 2>/dev/null || true)"
    if [[ "${booted}" =~ ^([0-9]+)\.([0-9]{8}) ]] && in_image /usr/libexec/sterenn-updates; then
        local major="${BASH_REMATCH[1]}" day="${BASH_REMATCH[2]}" status
        status="$(jq -n --arg ready "${major}.${day}" \
            --arg current "${major}.$(date -u -d "${day} -7 days" +%Y%m%d)" \
            --arg previous "${major}.$(date -u -d "${day} -14 days" +%Y%m%d)" \
            --arg image "${STABLE_IMAGE}" \
            '{deployments: [
                {version: $ready, "container-image-reference": $image, booted: false, staged: true},
                {version: $current, "container-image-reference": $image, booted: true, staged: false},
                {version: $previous, "container-image-reference": $image, booted: false, staged: false}]}')"
        if vm "mkdir -p /run/sterenn && cat > ${ready} && chmod 644 ${ready}" <<< "${status}" \
            && window_open "${none}" "STERENN_UPDATES_STATUS_JSON=${ready}" /usr/libexec/sterenn-updates; then
            app_shown /usr/libexec/sterenn-updates watched
            screenshot "${SHOTS}/06-updates"
            close_app '^/usr/libexec/sterenn-updates'
        fi
        # Go back, in Control Center: the same computer once that update
        # is installed, the version before it still there
        if vm "cat > ${ready}" <<< "$(jq '.deployments |= .[1:]' <<< "${status}")" \
            && window_open "${none}" "STERENN_UPDATES_STATUS_JSON=${ready}" /usr/libexec/sterenn-tools --tool rollback; then
            screenshot "${SHOTS}/06-tools-rollback"
            close_app '^/usr/libexec/sterenn-tools'
        fi
        # Go back once the version before the update was chosen in the boot
        # menu: the update still starts at the next restart, unless kept
        if vm "cat > ${ready}" <<< "$(jq '.deployments |= [(.[0] | .staged = false), .[1]]' <<< "${status}")" \
            && window_open "${none}" "STERENN_UPDATES_STATUS_JSON=${ready}" /usr/libexec/sterenn-tools --tool rollback; then
            screenshot "${SHOTS}/06-tools-keep"
            close_app '^/usr/libexec/sterenn-tools'
        fi
        vm "rm -f ${ready}" || true
    else
        warn "no Updates screenshot with an update ready (booted version: ${booted:-unknown})"
    fi

    # Updates once more with the light theme: its symbols and accent must
    # read on both (COSMIC apps follow the setting as it changes)
    if in_image /usr/libexec/sterenn-updates && demo_dark_theme false; then
        if window_open /usr/libexec/sterenn-updates; then
            app_shown /usr/libexec/sterenn-updates watched
            screenshot "${SHOTS}/06-updates-light"
            close_app '^/usr/libexec/sterenn-updates'
        fi
        demo_dark_theme true || warn "could not switch back to the dark theme"
    fi

    # Firefox, a first-boot flatpak in the dock, with the Sterenn OS
    # policies it reads from its systemconfig extension (mounted at
    # /app/etc/firefox in its sandbox, see sterenn-firefox.conf)
    firefox_shot

    # Terminal: prompt and fastfetch
    terminal_shot

    # The volume and the power dialog
    osd_shots

    # Lock screen
    if vm 'loginctl lock-sessions'; then
        sleep 8
        screenshot "${SHOTS}/08-lock-screen"
    else
        warn "could not lock the session"
    fi
}

# Usage: screens_differ <screenshot> <another one> <middle|bottom>
#   Whether something came to that third of the screen, or left it: one pixel
#   in a thousand
screens_differ() {
    python3 -I - "${OUT}/$1.png" "${OUT}/$2.png" "$3" <<'EOF_DIFFER'
import sys
from PIL import Image, ImageChops

one, other = (Image.open(name).convert("RGB") for name in sys.argv[1:3])
top = {"middle": 1, "bottom": 2}[sys.argv[3]]
place = (0, one.height * top // 3, one.width, one.height * (top + 1) // 3)
changed = ImageChops.difference(one.crop(place), other.crop(place)).convert("L")
pixels = sum(changed.histogram()[24:])
sys.exit(pixels * 1000 < changed.width * changed.height)
EOF_DIFFER
}

# What cosmic-osd (rebuilt, build_files/osd) shows over the desktop: the
# volume as its key is pressed, then the power dialog, which Escape closes
# before its countdown ends. A key can be lost: pressed three times at most
osd_shots() {
    local try state=""
    screenshot osd-before
    # (a computer without a sound card has no volume)
    if vm "test -e /proc/asound/card0"; then
        for try in 1 2 3; do
            monitor "sendkey volumedown"
            sleep 1
            screenshot "${SHOTS}/07-volume"
            screens_differ osd-before "${SHOTS}/07-volume" bottom && break
            [[ "${try}" != 3 ]] || warn "the volume key showed nothing"
        done
        # (the volume leaves the screen after 3 seconds)
        sleep 4
    fi

    demo_start /usr/bin/cosmic-osd shutdown || warn "could not ask for the power dialog"
    for try in {1..15}; do
        sleep 1
        screenshot "${SHOTS}/07-power"
        screens_differ osd-before "${SHOTS}/07-power" middle && state=shown && break
    done
    for try in 1 2 3; do
        [[ "${state}" == shown ]] || break
        monitor "sendkey esc"
        sleep 2
        screenshot osd-after
        screens_differ osd-before osd-after middle || state=closed
    done
    if [[ "${state}" != closed ]]; then
        app_problem "the power dialog $([[ -n "${state}" ]] && echo "did not close with Escape" || echo "did not show")"
        # (its countdown would power the computer off)
        vm "pkill -u ${DEMO_USER} -x cosmic-osd" || true
    fi
}

# The workspaces overview, opened from the panel's Workspaces button (its
# third on the left) as a person would, then closed (Escape). The overview
# is drawn by the cosmic-workspaces that the session starts (cosmic-session,
# with the compositor's privileged protocols): the button runs the program
# again, which only asks the running one to show it. The screen below the
# panel must change (the overview's strip of workspaces). If it does not,
# says which copies of cosmic-workspaces run, who owns its D-Bus name and
# what it logged.
# Usage: workspaces_shot [screenshot name, 04-workspaces by default]
workspaces_shot() {
    local name="${1:-04-workspaces}" running x shot before change
    running="ps -o pid=,ppid=,etimes=,args= -u ${DEMO_USER} | grep '[c]osmic-workspaces' || true"
    vm "${running}" | grep -q . \
        || desktop_problem "cosmic-workspaces, which draws the workspaces overview, was not running in the session"
    pointer 960 0
    sleep 1
    screenshot panel
    before=""
    for shot in "${OUT}/panel.png" "${OUT}/panel.ppm"; do
        [[ -s "${shot}" ]] && before="${shot}" && break
    done
    # The panel is centered: it starts where its end mirrors. Its left
    # buttons are 48 pixels apart, the first one 24 pixels in.
    if [[ -z "${before}" ]] || ! x="$(power_button_x "${before}")"; then
        x=1248
        warn "the panel's end was not found, power button taken at ${x}"
    fi
    x=$(( 1920 - (x + 22) + 24 + 2 * 48 ))
    pointer "${x}" 24 click
    sleep 4
    screenshot "${SHOTS}/${name}"
    for shot in "${OUT}/${SHOTS}/${name}.png" "${OUT}/${SHOTS}/${name}.ppm"; do
        [[ -s "${shot}" ]] && break
    done
    # The mean change of the screen below the panel, from 0 to 255: about 3
    # with the overview's strip, 0 without
    change="$(python3 -I - "${before}" "${shot}" <<'EOF_CHANGE' || true
import sys
from PIL import Image, ImageChops, ImageStat

before, after = (Image.open(path).convert("L").crop((0, 60, 1920, 1080)) for path in sys.argv[1:3])
print(round(ImageStat.Stat(ImageChops.difference(before, after)).mean[0], 2))
EOF_CHANGE
)"
    rm -f "${OUT}/panel.png" "${OUT}/panel.ppm"
    if [[ -z "${change}" ]]; then
        warn "the workspaces overview could not be compared with the desktop"
    elif ! python3 -c "import sys; sys.exit(float(sys.argv[1]) < 1)" "${change}"; then
        desktop_problem "the panel's Workspaces button (at x ${x}) did not open the workspaces overview (screen change ${change})"
        log "Workspaces overview: $(vm "${running}" | tr '\n' ' ')"
        log "Workspaces overview, D-Bus name: $(vm "runuser -u ${DEMO_USER} -- env ${DEMO_ENV} \
            busctl --user status com.system76.CosmicWorkspaces 2>&1 | grep -E '^(PID|Comm|CommandLine|Failed)' | tr '\n' ' '" || true)"
        log "Workspaces overview, its log: $(vm "journalctl -b _UID=\$(id -u ${DEMO_USER}) --no-pager -o cat \
            | grep -iE 'workspaces|panel-button' | tail -n 20 | tr '\n' ' '" || true)"
    fi
    monitor "sendkey esc"
    sleep 2
    park_pointer
}

# Usage: journal_end
#   Where the journal is now, for stop_times
journal_end() { vm "journalctl -b -n 1 -o cat --show-cursor" | sed -n 's/^-- cursor: //p'; }
# Usage: stop_times <boot, as journalctl counts them> <what stopped it> [<journal_end before it>]
#   Logs how long the services took to stop (tests/stop-times.py): a person
#   waits for the slowest one at a log out or a restart. One that had to be
#   killed at the end of its time limit is an error.
stop_times() {
    local times status=0
    times="$(vm "journalctl -b $1 ${3:+--after-cursor='$3'} -o json --output-fields=MESSAGE,MESSAGE_ID,UNIT,USER_UNIT,_UID _COMM=systemd" \
        | python3 -I "${TESTS_DIR}/stop-times.py")" || status=$?
    log "Time to stop, $2: ${times//$'\n'/, }"
    case "${status}" in
        0) ;;
        3) echo "::error::$2: a service had to be killed (${times//$'\n'/, })"; return 1 ;;
        *) echo "::error::$2: the time to stop could not be read"; return 1 ;;
    esac
}
# Usage: vm_check_crashes <label>
#   Programs that crashed since the system started (systemd-coredump), or
#   since its first start with CRASHES_SINCE=all. A crash
#   of a COSMIC or Sterenn OS program is an error (returns 1), any other one
#   a warning. So is a COSMIC app that crashes in wl_proxy_destroy, as they do
#   once their window is closed, when nobody sees it (our apps leave before,
#   with quit in build_files/first_steps/src). Errors too: a panic in the
#   session of a person and the app problems of the tour. Run after desktop_tour,
#   which starts the session and some apps.
vm_check_crashes() {
    local label="$1" since="${CRASHES_SINCE:-0}" errors=0 crashes closing line name panics
    vm true || { echo "::error::${label}: the system does not answer any more"; return 1; }
    # One "Process <pid> (<name>) of user <uid> dumped core." line per crash,
    # followed by its stack trace
    crashes="$(vm "journalctl -b ${since} --no-pager -o cat MESSAGE_ID=fc2e22bc6ee647b6b90729ab34a250b1" || true)"
    # (the crashed thread's stack is the first one, and cosmic-settings-daemon
    # has the same cut name as cosmic-settings)
    closing=" $(awk 'function ends() { if (pid && found) print pid }
        /^Process [0-9]+ \(/ { ends(); pid = found = threads = 0 }
        /^Process [0-9]+ \(cosmic-(edit|files|player|settings|store|term)\)/ { pid = $2 }
        /Stack trace of thread/ { threads++ }
        threads == 1 && /^ *#[0-3] .* wl_proxy_destroy / { found = 1 }
        /\(cosmic-settings-daemon / { pid = 0 }
        END { ends() }' <<< "${crashes}" | tr '\n' ' ')"
    while IFS= read -r line; do
        [[ "${line}" =~ ^Process\ ([0-9]+)\ \((.*)\)\ of\ user ]] || continue
        name="${BASH_REMATCH[2]}"
        # (names are cut to 15 characters: sterenn-tou)
        if [[ "${closing}" == *" ${BASH_REMATCH[1]} "* ]]; then
            warning "${label}: ${name} crashed in wl_proxy_destroy, as when its window closes (${line})"
        elif ours_or_cosmic "${name}"; then
            echo "::error::${label}: ${name} crashed (${line})"
            errors=1
        else
            warning "${label}: ${name} crashed (${line})"
        fi
    done <<< "${crashes}"
    if [[ -n "${crashes}" ]]; then
        printf '%s\n' "${crashes}" > "${OUT}/crashes-${label}.log"
        # When each program crashed and with which signal, then the top of
        # each crashed thread's stack (the first one listed), in the run's
        # annotations: the artifacts are not always at hand
        log "${label}: crashes: $(vm 'coredumpctl list --no-pager --no-legend' 2>/dev/null | tr -s ' ' | tr '\n' ';')"
        awk '/^Process [0-9]+ \(/ { if (out) print out; out = $2 " " $3 ":"; frames = -1; next }
            /Stack trace of thread/ { frames = (frames == -1) ? 0 : 99; next }
            frames >= 0 && frames < 12 && /^ *#[0-9]+ / { sub(/^ +/, ""); out = out " " $0 " |"; frames++ }
            END { if (out) print out }' <<< "${crashes}" | while IFS= read -r line; do
            log "${label}: stack of ${line:0:1800}"
        done
        # A Rust program says why it panicked before it aborts
        log "${label}: panics: $(vm "journalctl -b ${since} --no-pager -o short-precise | grep -A3 'panicked at' | head -n 24" 2>/dev/null | tr '\n' ';' | cut -c1-3000)"
    fi
    # Our apps, as most Rust programs, unwind on a panic: they close without
    # a core dump, and only their output says why. The session's programs and
    # the apps the tests open (demo_start) write it to the journal.
    panics="$(vm "journalctl -b ${since} --no-pager -o short-precise \
            \$(awk -F: '\$3 >= 1000 && \$3 < 60000 { print \"_UID=\" \$3 }' /etc/passwd) \
        | grep -A2 'panicked at' | head -n 30" 2>/dev/null)" || panics=""
    if [[ -n "${panics}" ]]; then
        echo "::error::${label}: a program of a person's session panicked: $(tr '\n' ';' <<<"${panics}" | cut -c1-3000)"
        errors=1
    fi
    # The login screen's own, and its compositor's: one thread that stops
    # leaves the screen black
    panics="$(vm "journalctl -b ${since} --no-pager -o short-precise _UID=\$(id -u cosmic-greeter) \
        | grep -A2 'panicked at' | head -n 30" 2>/dev/null)" || panics=""
    [[ -z "${panics}" ]] || warning "${label}: the login screen panicked: $(tr '\n' ';' <<<"${panics}" | cut -c1-3000)"
    if (( ${#APP_PROBLEMS[@]} > 0 )); then
        echo "::error::${label}: apps that closed by themselves or showed no window: $(printf '%s; ' "${APP_PROBLEMS[@]}")"
        errors=1
    fi
    return "${errors}"
}

# How long the login screen waits for the password field after an account is
# picked: it asks greetd to start that account's login, and greetd answers
# with the first question of the login's PAM modules. Timed here on greetd's
# socket, as the login screen does it, for an account picked after a pause
# (a service that PAM wakes up may have stopped again: fprintd stops 30 s
# after its last use) and for one picked right after. Only reported (a
# warning above 2 s): timings in a busy virtual machine vary. The login screen
# is restarted after, as its own login request was replaced.
# Usage: greeter_switch_timing <account> <another account> <a third one>
greeter_switch_timing() {
    local timings user took rest
    vm "authselect current 2>&1 | head -n 4; grep -hE '^-?auth' /etc/pam.d/cosmic-greeter /etc/pam.d/system-auth" || true
    sleep 35
    # Third account: with fprintd masked, when the login uses it (to see what
    # waking it up costs)
    local masked=""
    if vm "grep -qE '^auth.*pam_fprintd' /etc/pam.d/system-auth"; then
        masked="$3"
    fi
    timings="$(vm "python3 - $1 $2${masked:+ mask:${masked}}" <<'PY'
import json
import socket
import struct
import subprocess
import sys
import time

pid = subprocess.run(["pgrep", "-x", "cosmic-greeter"], capture_output=True,
                     text=True, check=True).stdout.split()[0]
with open(f"/proc/{pid}/environ", "rb") as environ:
    path = next(item.split(b"=", 1)[1].decode() for item in environ.read().split(b"\0")
                if item.startswith(b"GREETD_SOCK="))


def read(sock, size):
    data = b""
    while len(data) < size:
        chunk = sock.recv(size - len(data))
        if not chunk:
            sys.exit("greetd closed the connection")
        data += chunk
    return data


def request(sock, message):
    data = json.dumps(message).encode()
    sock.sendall(struct.pack("=I", len(data)) + data)
    return json.loads(read(sock, struct.unpack("=I", read(sock, 4))[0]))


for user in sys.argv[1:]:
    if user.startswith("mask:"):
        user = user[5:]
        subprocess.run(["systemctl", "mask", "--runtime", "--now", "fprintd.service"],
                       check=True, capture_output=True)
        time.sleep(1)
    with socket.socket(socket.AF_UNIX) as sock:
        sock.connect(path)
        request(sock, {"type": "cancel_session"})
        start = time.monotonic()
        answer = request(sock, {"type": "create_session", "username": user})
        took = time.monotonic() - start
        request(sock, {"type": "cancel_session"})
    print(f"{user} {took:.2f} {answer.get('auth_message_type', answer.get('type'))}:"
          f" {answer.get('auth_message', answer.get('description', ''))}")
PY
)" || warning "Login screen: could not time the password prompt: ${timings}"
    while read -r user took rest; do
        [[ -n "${user}" ]] || continue
        echo "::notice::Login screen: the password prompt for ${user} came after ${took} s (${rest})"
        if awk -v t="${took}" 'BEGIN { exit !(t > 2) }'; then
            warning "Login screen: ${took} s before the password prompt for ${user}"
        fi
    done <<<"${timings}"
    vm 'journalctl -b --no-pager -u fprintd.service | tail -n 6; systemctl unmask --runtime fprintd.service' || true
    vm 'systemctl restart cosmic-greeter.service' || true
    wait_for 120 'pgrep -x cosmic-greeter' || warning "Login screen: it did not come back"
}

# Writes one of the test user's COSMIC settings the way COSMIC does: a new
# file renamed over the old one, never read half written
# Usage: demo_cosmic_write <component/vN/key> <value>
demo_cosmic_write() {
    local file="~${DEMO_USER}/.config/cosmic/$1"
    # (above the setting's folder, as write_whole in system.rs)
    local tmp="${file%/*/*}/.${file##*/}.tmp"
    printf '%s' "$2" \
        | vm "runuser -u ${DEMO_USER} -- sh -c 'mkdir -p ${file%/*} && cat > ${tmp} && mv -f ${tmp} ${file}'"
}

# Usage: demo_dark_theme <true|false>
#   Turns the test user's dark theme on or off. COSMIC 1.12's compositor
#   only takes a theme that differs from the one it started with: back to
#   the dark theme, the outline of the active window would keep the light
#   theme's blue until the next login. Under another name (shown nowhere),
#   the dark theme differs, the time for the compositor to take it.
demo_dark_theme() {
    local name=com.system76.CosmicTheme.Dark/v2/name
    if [[ "$1" == true ]]; then
        demo_cosmic_write "${name}" '"Sterenn Dark (test)"' || return 1
    fi
    demo_cosmic_write com.system76.CosmicTheme.Mode/v1/is_dark "$1" || return 1
    sleep 5
    if [[ "$1" == true ]]; then
        vm "rm -f ~${DEMO_USER}/.config/cosmic/${name}" || return 1
        sleep 2
    fi
}

# Draws the whole desktop again: the light theme, then the dark one back.
# Once more if a window in the middle of the screen (the tour) stayed light.
redraw_desktop() {
    demo_dark_theme false && demo_dark_theme true || return 1
    screen_light || return 0
    warn "a window stayed light after the dark theme came back: once more"
    demo_dark_theme false && demo_dark_theme true || return 1
    ! screen_light
}

# Succeeds when the middle of the screen is light, as a light window makes it
# (the measure of tests/check-site-shots.py)
screen_light() {
    local shot light
    screenshot theme-check
    for shot in "${OUT}/theme-check.png" "${OUT}/theme-check.ppm"; do
        [[ -s "${shot}" ]] && break
    done
    light="$(python3 -I - "${TESTS_DIR}/check-site-shots.py" "${shot}" <<'EOF_LIGHT' || true
import importlib.util
import sys

spec = importlib.util.spec_from_file_location("site_shots", sys.argv[1])
shots = importlib.util.module_from_spec(spec)
spec.loader.exec_module(shots)
print("light" if shots.light_share(sys.argv[2]) > shots.LIGHT_SHARE else "dark")
EOF_LIGHT
)"
    rm -f "${OUT}/theme-check.png" "${OUT}/theme-check.ppm"
    [[ "${light}" == light ]]
}

# Sterenn OS's first steps tour, which opens at the first login of a new
# account: one screenshot per page (Alt+Right turns the page), then closed.
# Nobody picks where they come from, so the pages are those of the general path.
FIRST_STEPS_PAGES=6

first_steps_shots() {
    local page
    if ! wait_for 60 "pgrep -u ${DEMO_USER} -f 'sterenn-tour --first-login\$'"; then
        desktop_problem "the first steps tour did not open at the first login"
        return 1
    fi
    sleep 8
    for (( page = 1; page <= FIRST_STEPS_PAGES; page++ )); do
        screenshot "${SHOTS}/02-first-steps-${page}"
        monitor "sendkey alt-right"
        sleep 3
    done
    vm "pkill -u ${DEMO_USER} -f 'sterenn-tour --first-login\$'" || true
    sleep 3
    vm "test ! -e ~${DEMO_USER}/.config/sterenn/first-steps-pending" \
        || desktop_problem "the first steps tour would open again at the next login"
}

# The terminal as the test user sees it: the Sterenn OS prompt (Starship) and
# fastfetch. Text checks first, as the user's login shell runs them,
# then COSMIC Terminal opened in a small git project, so the prompt shows its
# path and git segments, with `fastfetch` typed in it.
# The screenshot sheet adds a full-size crop of the window
# (tests/screenshot-sheet.py).
TERMINAL_PROJECT=projects/hello

# The welcome message as a terminal of user $1's desktop prints it
# (tests/vm-banner-check.sh): its log, with "FAIL <reason>" lines
banner_check() {
    local log
    log="$(vm "bash -s -- $1" < "${TESTS_DIR}/vm-banner-check.sh" 2>&1)" \
        || log="FAIL could not check the welcome message: ${log}"
    echo "${log}"
}

terminal_checks() {
    local result line banner
    result="$(vm "runuser -u ${DEMO_USER} -- bash -l -s -- ${TERMINAL_PROJECT}" \
        < "${TESTS_DIR}/vm-terminal-checks.sh" 2>&1)" \
        || result="FAIL could not run the checks as ${DEMO_USER}: ${result}"
    # Terminals opened from the desktop inherit the session's environment:
    # the welcome message's guard must not be in it, or no terminal greets
    if vm "tr '\\0' '\\n' < /proc/\$(pgrep -u ${DEMO_USER} -x cosmic-panel | head -n 1)/environ" \
            | grep -q '^STERENN_WELCOME_SHOWN='; then
        result+=$'\nFAIL the desktop session exports STERENN_WELCOME_SHOWN, so terminals show no welcome message'
    fi
    banner="$(banner_check "${DEMO_USER}")"
    echo "${banner}"
    result+=$'\n'"${banner}"
    while IFS= read -r line; do
        [[ "${line}" != "FAIL "* ]] || desktop_problem "terminal: ${line#FAIL }"
    done <<< "${result}"
    [[ "${result}" != *"FAIL "* ]]
}

terminal_shot() {
    terminal_checks || true
    if ! vm "runuser -u ${DEMO_USER} -- env ${DEMO_ENV} \
            sh -c 'cd ~${DEMO_USER}/${TERMINAL_PROJECT} || cd; exec setsid -f cosmic-term' \
            >/dev/null 2>&1 </dev/null"; then
        warn "could not start cosmic-term"
        return 1
    fi
    sleep 12
    # fastfetch names the version as on a stable computer, like What's inside
    # (stable_preview), not the test build's
    local preview=""
    if [[ -n "$(stable_preview)" ]] \
        && vm "mount --bind /run/sterenn/preview-os-release /usr/lib/os-release"; then
        preview=1
    fi
    type_text fastfetch
    monitor "sendkey ret"
    sleep 6
    screenshot "${SHOTS}/07-terminal"
    [[ -z "${preview}" ]] || vm "umount /usr/lib/os-release" || warn "could not put os-release back"
    vm "rm -f /run/sterenn/preview-*" || true
    vm "pkill -u ${DEMO_USER} -f '^(/usr/bin/)?cosmic-term'" || true
    sleep 3
}

FIREFOX=org.mozilla.firefox
firefox_shot() {
    local policies
    policies="$(vm "runuser -u ${DEMO_USER} -- env ${DEMO_ENV} flatpak run --command=cat ${FIREFOX} \
        /app/etc/firefox/policies/policies.json" 2>&1)" || policies=""
    jq -e '.policies.DisableTelemetry' <<<"${policies}" >/dev/null 2>&1 \
        || desktop_problem "Firefox does not see the Sterenn OS policies: $(head -c 300 <<<"${policies}")"
    if ! vm "runuser -u ${DEMO_USER} -- env ${DEMO_ENV} \
            setsid -f flatpak run ${FIREFOX} >/dev/null 2>&1 </dev/null"; then
        warn "could not start Firefox"
        return 1
    fi
    sleep 20
    screenshot "${SHOTS}/06-web-browser"
    # The policies installed the Sterenn theme and turned it on (Firefox keeps
    # its add-ons in the profile's extensions.json)
    local addons
    addons="$(vm "find /home/${DEMO_USER}/.var/app/${FIREFOX} -name extensions.json \
        -exec cat {} +" 2>/dev/null)" || addons=""
    if [[ -z "${addons}" ]]; then
        desktop_problem "Firefox wrote no extensions.json: the Sterenn theme could not be checked"
    elif ! jq -se 'any(.[].addons[]; .id == "firefox-theme@sterenn-os.github.io" and .active)' \
            <<<"${addons}" >/dev/null 2>&1; then
        desktop_problem "Firefox did not turn on the Sterenn theme"
    fi
    # and the Sterenn Download Manager extension, once the image ships it
    if [[ -n "${addons}" ]] && vm "test -s /usr/share/sterenn/firefox/sterenn-downloads.xpi" \
            && ! jq -se 'any(.[].addons[]; .id == "downloads@sterenn-os.github.io" and .active)' \
            <<<"${addons}" >/dev/null 2>&1; then
        desktop_problem "Firefox did not turn on the Sterenn Download Manager extension"
    fi
    # The Home button, right after Reload (the ShowHomeButton policy).
    # Firefox keeps the toolbar layout in the profile's prefs.js, as a JSON
    # string in browser.uiCustomization.state.
    local prefs navbar
    prefs="$(vm "find /home/${DEMO_USER}/.var/app/${FIREFOX} -name prefs.js \
        -exec cat {} +" 2>/dev/null)" || prefs=""
    navbar="$(sed -n 's/^user_pref("browser\.uiCustomization\.state", \(".*"\));$/\1/p' \
        <<<"${prefs}" | jq -rs 'first // empty' 2>/dev/null \
        | jq -c '.placements."nav-bar"' 2>/dev/null)" || navbar=""
    if [[ -z "${navbar}" || "${navbar}" == null ]]; then
        desktop_problem "Firefox wrote no toolbar layout: the Home button could not be checked"
    elif ! jq -e 'index("stop-reload-button") as $reload
            | $reload != null and .[$reload + 1] == "home-button"' \
            <<<"${navbar}" >/dev/null 2>&1; then
        desktop_problem "Firefox's Home button is not right after Reload: ${navbar}"
    fi
    # The guide without the internet: the copy that comes with the system, on
    # the part asked. Firefox's history keeps the file's name.
    vm "runuser -u ${DEMO_USER} -- env ${DEMO_ENV} systemd-run --user --quiet --collect \
        --setenv=https_proxy=http://127.0.0.1:9 sterenn-docs 'docs/kids/#for-you'" || true
    if wait_for 30 "grep -rqaF /guide.html /home/${DEMO_USER}/.var/app/${FIREFOX}"; then
        sleep 3
        screenshot "${SHOTS}/06-guide-copy"
    else
        desktop_problem "Firefox did not open the guide's copy without the internet"
    fi
    vm "runuser -u ${DEMO_USER} -- env ${DEMO_ENV} flatpak kill ${FIREFOX}" || true
    sleep 3
}

# The dock reads the launchers only when it starts: a pinned app installed
# after that (a first-boot flatpak, while the first session opens) would keep
# a blank icon that opens nothing. sterenn-dock-refresh, started at login,
# ends at once when every pinned app is installed (as here: the first boot
# installed them before the login), and otherwise starts the dock's app list
# again when one comes. Shown here with Firefox's launcher, put aside while
# it starts, then back.
DOCK_REFRESH=/usr/libexec/sterenn-dock-refresh
dock_checks() {
    local before after log=/tmp/sterenn-dock-refresh.log
    local launcher=/var/lib/flatpak/exports/share/applications/org.mozilla.firefox.desktop
    if vm "pgrep -u ${DEMO_USER} -f ${DOCK_REFRESH}" >/dev/null; then
        desktop_problem "sterenn-dock-refresh still runs, although every app of the dock is installed"
    fi
    before="$(vm "pgrep -o -u ${DEMO_USER} -x cosmic-app-list")" \
        || { desktop_problem "the dock's app list (cosmic-app-list) does not run"; return 0; }
    vm "mv ${launcher} /var/tmp/" || { warn "could not put Firefox's launcher aside"; return 0; }
    vm "runuser -u ${DEMO_USER} -- env ${DEMO_ENV} setsid -f ${DOCK_REFRESH} >${log} 2>&1 </dev/null" \
        || desktop_problem "could not start sterenn-dock-refresh"
    sleep 5
    vm "mv /var/tmp/${launcher##*/} ${launcher%/*}/" \
        || { desktop_problem "could not put Firefox's launcher back"; return 0; }
    wait_for 60 "! pgrep -u ${DEMO_USER} -f ${DOCK_REFRESH}" \
        || desktop_problem "sterenn-dock-refresh still waits for Firefox, installed again"
    after="$(vm "pgrep -o -u ${DEMO_USER} -x cosmic-app-list")" || after=""
    if [[ -z "${after}" || "${after}" == "${before}" ]]; then
        desktop_problem "the dock's app list did not start again for Firefox ($(vm "cat ${log}" 2>&1 | tr '\n' ' '))"
    fi
    vm "pkill -u ${DEMO_USER} -f ${DOCK_REFRESH}" || true
    sleep 3
}

# The screen follows the size of the virtual machine's window, in GNOME
# Boxes and virt-manager (vm-boot-test.sh gives the virtual machine their
# SPICE channel, and a VNC server). After the desktop tour, with the test
# user's session open: spice-vdagent, which brings the window size from SPICE
# clients, runs and opened the SPICE channel, then the "window" is resized
# (tests/vm-window-size.py: QEMU hands the size to the virtual graphics card
# exactly as it does for SPICE clients) and the screen must take each size,
# through sterenn-vm-display. Without it first, to tell when COSMIC follows on
# its own. Returns 1 when something is wrong. Ends at the starting size, for
# the screenshots that follow.
WINDOW_SIZE=1920x1080  # virtio-vga's xres and yres in vm_start
screen_size() {
    rm -f "${WORK}/size.png"
    monitor "screendump ${WORK}/size.png -f png"
    sleep 1
    python3 -c 'import struct, sys
print("%dx%d" % struct.unpack(">II", open(sys.argv[1], "rb").read(24)[16:24]))' "${WORK}/size.png" 2>/dev/null
}
# Usage: resize_window <WxH> <seconds to wait for the screen to take it>
#   Returns 1 if the screen is not at that size in time. Prints the size it
#   is at then (QEMU's answer goes to stderr)
resize_window() {
    local size="$1" deadline=$((SECONDS + $2)) now
    python3 "${TESTS_DIR}/vm-window-size.py" "${WORK}/vnc.sock" "${size%x*}" "${size#*x}" >&2 \
        || { echo "its old size (QEMU did not resize the window)"; return 1; }
    until now="$(screen_size)" && [[ "${now}" == "${size}" ]]; do
        if (( SECONDS > deadline )); then
            echo "${now:-unknown}"
            return 1
        fi
        sleep 2
    done
}
# Display "Large" (Tools and the tour, display_size.rs), in the test user's
# session: the scale goes one step up, once (asked twice, as a second click
# on "Large"), and Normal takes it back. Returns 1 when something is wrong.
display_checks() {
    local failed=0 output
    problem() { echo "::error::Display: $*"; failed=1; }
    scale() {
        vm "runuser -u ${DEMO_USER} -- env ${DEMO_ENV} cosmic-randr list --kdl" 2>/dev/null \
            | awk '$1 == "scale" { printf "%.2f", $2; exit }'
    }
    display() { # large|normal
        output="$(vm "runuser -u ${DEMO_USER} -- env ${DEMO_ENV} /usr/libexec/sterenn-tools --display $1" 2>&1)" \
            || problem "sterenn-tools --display $1 failed: ${output}"
        sleep 3
    }
    output="$(scale)"
    [[ "${output}" == 1.00 ]] || { problem "the scale is ${output:-unknown} at first, not 1.00"; return 1; }
    display large
    display large
    output="$(scale)"
    [[ "${output}" == 1.25 ]] || problem "the scale is ${output:-unknown} with Large, not 1.25"
    screenshot display-large
    display normal
    output="$(scale)"
    [[ "${output}" == 1.00 ]] || problem "the scale is ${output:-unknown} back to Normal, not 1.00"
    return "${failed}"
}

# The SPICE agent of a session runs, connected through its system daemon,
# which then opens the SPICE channel: SPICE clients only send the window size
# to a virtual machine whose agent is connected.
# Usage: spice_agent_check <user> <whose session, for the errors>
#   Returns 1 (with an error) when not
spice_agent_check() {
    local user="$1" whose="$2" agent port
    wait_for 30 "pgrep -u ${user} -x spice-vdagent" \
        || { echo "::error::Window size: spice-vdagent does not run in ${whose}"; return 1; }
    port="$(vm 'readlink -f /dev/virtio-ports/com.redhat.spice.0')" || port=""
    agent="$(vm 'pgrep -o -x spice-vdagentd')" || agent=""
    if [[ -z "${port}" || -z "${agent}" ]] \
        || ! wait_for 30 "ls -l /proc/${agent}/fd | grep -q ' ${port}\$'"; then
        echo "::error::Window size: spice-vdagentd did not open the SPICE channel (${port:-no port}) for ${whose}, so SPICE clients would not send the window size"
        vm 'journalctl -b --no-pager -o cat -u spice-vdagentd; journalctl -b --no-pager -o cat -t spice-vdagent' || true
        return 1
    fi
}

window_size_checks() {
    local failed=0 now
    problem() { echo "::error::Window size: $*"; failed=1; }
    spice_agent_check "${DEMO_USER}" "the test user's session" || failed=1
    vm "pgrep -u ${DEMO_USER} -f '/usr/libexec/sterenn-vm-display\$'" >/dev/null \
        || problem "sterenn-vm-display does not run in the test user's session"
    now="$(screen_size)"
    [[ "${now}" == "${WINDOW_SIZE}" ]] || problem "the screen is at ${now:-an unknown size} after login, not ${WINDOW_SIZE}"

    # COSMIC alone (information only)
    vm "pkill -u ${DEMO_USER} -f '/usr/libexec/sterenn-vm-display\$'" || true
    sleep 2
    if now="$(resize_window 1440x810 15)"; then
        echo "::notice::Window size: COSMIC followed the window on its own: sterenn-vm-display may no longer be needed"
    else
        echo "Window size: COSMIC alone stays at ${now} when the window is 1440x810 (as with COSMIC 1.12, why sterenn-vm-display exists)"
    fi

    # With sterenn-vm-display, started as at login
    vm "runuser -u ${DEMO_USER} -- env ${DEMO_ENV} setsid -f /usr/libexec/sterenn-vm-display \
            >/tmp/sterenn-vm-display.log 2>&1 </dev/null" \
        || problem "could not start sterenn-vm-display"
    sleep 3
    now="$(resize_window 1600x900 20)" \
        || problem "the screen stays at ${now} when the window is 1600x900"
    screenshot window-resized
    now="$(resize_window "${WINDOW_SIZE}" 20)" \
        || problem "the screen stays at ${now} when the window is back to ${WINDOW_SIZE}"
    if (( failed )); then
        vm 'cat /tmp/sterenn-vm-display.log; ls -l /sys/class/drm; head -n 3 /sys/class/drm/card*-Virtual-*/modes' || true
        vm "runuser -u ${DEMO_USER} -- env ${DEMO_ENV} wlr-randr" || true
    fi
    return "${failed}"
}

# panel_seen: whether the top panel is drawn, looked for up to four times
# (its program can run without anything on the screen)
panel_seen() {
    local try shot seen
    for try in 1 2 3 4; do
        (( try == 1 )) || sleep 4
        pointer 960 0
        sleep 1
        screenshot panel
        for shot in "${OUT}/panel.png" "${OUT}/panel.ppm"; do
            [[ -s "${shot}" ]] && break
        done
        seen=0
        power_button_x "${shot}" >/dev/null && seen=1
        rm -f "${OUT}/panel.png" "${OUT}/panel.ppm"
        if (( seen )); then
            park_pointer
            return 0
        fi
    done
    return 1
}

# The panel after the resizes. One that is gone is started again, as
# cosmic-session does once it stops, for the checks and the pictures to come.
# Returns 1 when even a new one does not show.
panel_after_sizes_checks() {
    panel_seen && return 0
    warning "Window size: the panel is no longer drawn once the screen changed its size (cosmic-panel is started again)"
    screenshot panel-gone
    vm "pkill -u ${DEMO_USER} -x cosmic-panel" || true
    wait_for 30 "pgrep -u ${DEMO_USER} -x cosmic-panel" && panel_seen && return 0
    echo "::error::Window size: the panel does not show, even started again"
    vm "journalctl -b --no-pager -o cat _UID=\$(id -u ${DEMO_USER}) | grep -i panel | tail -n 20" || true
    return 1
}

# The login screen follows the window too: its session runs the SPICE agent
# and sterenn-vm-display (sterenn-greeter-session). The window is resized,
# then the screen is given another mode, as the login screen does with the
# size the picked account last had: it must come back to the window's size.
# Returns 1 when something is wrong. Ends at the starting size.
login_screen_size_checks() {
    local failed=0 greeter env screen other now
    problem() { echo "::error::Login screen size: $*"; failed=1; }
    spice_agent_check cosmic-greeter "the login screen's session" || failed=1
    # The login screen's environment, to run programs in its session
    greeter="$(vm 'pgrep -o -u cosmic-greeter -x cosmic-greeter')" || greeter=""
    env="$(vm "tr '\\0' '\\n' < /proc/${greeter:-0}/environ \
        | grep -E '^(HOME|WAYLAND_DISPLAY|XDG_RUNTIME_DIR|XDG_SESSION_ID|XDG_VTNR)=' | tr '\\n' ' '")" || env=""
    screen="$(vm "ls /sys/class/drm | sed -n 's/^card[0-9]*-\\(Virtual-[0-9]*\\)\$/\\1/p' | head -n 1")" || screen=""
    if ! vm "pgrep -u cosmic-greeter -f '/usr/libexec/sterenn-vm-display --login-screen\$'" >/dev/null; then
        problem "sterenn-vm-display does not run in the login screen's session (${env:-no environment})"
        # Why: the login screen's programs, and the agent run there for a moment
        vm "ps -o pid,ppid,etime,args -u cosmic-greeter" || true
        vm "runuser -u cosmic-greeter -- env ${env} timeout 6 bash -x /usr/libexec/sterenn-vm-display --login-screen 2>&1 | tail -n 40" || true
        return 1
    fi
    now="$(resize_window 1600x900 20)" \
        || problem "the login screen stays at ${now} when the window is 1600x900"
    screenshot login-screen-resized
    now="$(resize_window "${WINDOW_SIZE}" 20)" \
        || problem "the login screen stays at ${now} when the window is back to ${WINDOW_SIZE}"

    # Another mode of the screen's list, smaller than the window, set in the
    # login screen's session (COSMIC refuses a size not in the list) and
    # read back. sterenn-vm-display, which puts the window's size back every
    # 2 seconds, is paused meanwhile, so that it cannot do it before the
    # reading, then it must put it back.
    other="$(vm "cat /sys/class/drm/card*-${screen:-none}/modes" | grep -xE '[0-9]+x[0-9]+' \
        | awk -F x -v w="${WINDOW_SIZE%x*}" -v h="${WINDOW_SIZE#*x}" '$1 < w && $2 < h { print; exit }')" || other=""
    local keeper="pkill -u cosmic-greeter -f '/usr/libexec/sterenn-vm-display --login-screen\$'"
    now="$(vm "${keeper/pkill/pkill -STOP}; runuser -u cosmic-greeter -- env ${env} sh -c 'wlr-randr --output ${screen:-none} --mode ${other:-none} \
        && wlr-randr --json' | jq -r --arg screen ${screen:-none} '.[] | select(.name == \$screen) \
        | .modes[] | select(.current) | \"\\(.width)x\\(.height)\"'; ${keeper/pkill/pkill -CONT}")" || now=""
    if [[ -z "${other}" || "${now}" != "${other}" ]]; then
        problem "could not give the login screen another size (${screen:-no screen} at ${other:-no smaller mode}: ${now:-no answer})"
    else
        sleep 5
        now="$(screen_size)"
        [[ "${now}" == "${WINDOW_SIZE}" ]] \
            || problem "the login screen stays at ${now:-an unknown size} when given ${other} in a ${WINDOW_SIZE} window"
    fi
    if (( failed )); then
        vm 'ls -l /sys/class/drm; head -n 3 /sys/class/drm/card*-Virtual-*/modes' || true
        vm "runuser -u cosmic-greeter -- env ${env} wlr-randr" || true
    fi
    return "${failed}"
}

# The mean color of a few pixels of a screenshot, as "R G B"
# Usage: color_at <screenshot> <x> <y>
color_at() {
    python3 -I - "$@" <<'EOF_COLOR'
import sys
from PIL import Image

image = Image.open(sys.argv[1]).convert("RGB")
x, y = int(sys.argv[2]), int(sys.argv[3])
pixels = [image.getpixel((x + dx, y + dy)) for dx in range(-2, 3) for dy in range(-2, 3)]
print(*(sum(p[c] for p in pixels) // len(pixels) for c in range(3)))
EOF_COLOR
}

# Web apps' Another site, as a person fills it in: an address typed into its
# box, then one copied in another app (wl-copy) and pasted with Ctrl+V, then
# with the box's right-click menu, then copied from the box itself and
# pasted back, then typed again. Each time it must show there and turn Add
# on (in a virtual machine, an address typed or pasted there once vanished,
# Add stayed off, and the box took no more keys). The box and Add are found
# from the top left corner of the Tools window (active_window_corner). The
# menu opens at the pointer, Paste third.
WEB_APPS_FIELD=(768 560)
WEB_APPS_ADD=(893 556)
WEB_APPS_MENU_PASTE=(35 91)

# active_window_corner <screenshot>
#   The top left corner of the active window, as "x y": where its accent
#   border (COSMIC's active hint, 3 pixels) starts on the left and at the top.
active_window_corner() {
    python3 -I - "$1" <<'EOF_CORNER'
import sys
from PIL import Image

image = Image.open(sys.argv[1]).convert("RGB")
pixels = image.load()
accent = (79, 141, 255)


def first_line(count, length, at):
    # The first line holding 300 accent pixels in a row (the rounded
    # corners and the panel's accent buttons are shorter)
    for line in range(count):
        run = 0
        for i in range(length):
            run = run + 1 if at(line, i) == accent else 0
            if run == 300:
                return line
    sys.exit(1)


left = first_line(image.width, image.height, lambda x, y: pixels[x, y])
top = first_line(image.height, image.width, lambda y, x: pixels[x, y])
print(left, top)
EOF_CORNER
}

web_apps_address_checks() {
    local shot before after
    in_image /usr/libexec/sterenn-tools || return 0
    # The color of Add in a screenshot taken now
    wa_add_color() {
        screenshot "$1"
        for shot in "${OUT}/$1.png" "${OUT}/$1.ppm"; do
            [[ -s "${shot}" ]] && break
        done
        color_at "${shot}" "${add[@]}" 2>/dev/null || echo "0 0 0"
    }
    # Whether Add is on: brighter than while the box was empty
    wa_lit() {
        local r g b r0 g0 b0
        read -r r g b <<< "$1"
        read -r r0 g0 b0 <<< "${before}"
        (( r + g + b > r0 + g0 + b0 + 60 ))
    }
    # Empties the box
    wa_clear_box() {
        monitor "sendkey ctrl-a"
        sleep 0.5
        monitor "sendkey backspace"
        sleep 1
    }
    # Usage: wa_check <screenshot> <how the address got there>
    wa_check() {
        sleep 2
        after="$(wa_add_color "${SHOTS}/$1")"
        wa_lit "${after}" || desktop_problem "Web apps: Add stays off once an address is $2 in Another site (Add's color: ${before} empty, ${after} then)"
    }

    # The address to paste, copied in another app: wl-copy keeps it in the
    # clipboard until something else is copied
    local copied=0
    if vm "runuser -u ${DEMO_USER} -- env ${DEMO_ENV} \
            setsid -f wl-copy https://www.laposte.fr/ >/dev/null 2>&1 </dev/null"; then
        copied=1
    else
        warn "Web apps: wl-copy could not put an address in the clipboard"
    fi

    if ! window_open STERENN_TOOLS_PREVIEW=offline /usr/libexec/sterenn-tools --tool web-apps; then
        desktop_problem "Web apps: could not open the page"
        return 0
    fi
    local corner x y field add
    screenshot web-apps-window
    for shot in "${OUT}/web-apps-window.png" "${OUT}/web-apps-window.ppm"; do
        [[ -s "${shot}" ]] && break
    done
    if ! corner="$(active_window_corner "${shot}")"; then
        mv "${shot}" "${OUT}/${SHOTS}/06-tools-web-apps-not-found.${shot##*.}" || true
        desktop_problem "Web apps: the Tools window was not found on the screen"
        vm "pkill -u ${DEMO_USER} -f '^/usr/libexec/sterenn-tools( |\$)'" || true
        return 0
    fi
    rm -f "${OUT}"/web-apps-window.*
    read -r x y <<< "${corner}"
    field=($((x + WEB_APPS_FIELD[0])) $((y + WEB_APPS_FIELD[1])))
    add=($((x + WEB_APPS_ADD[0])) $((y + WEB_APPS_ADD[1])))
    pointer "${field[@]}" click
    sleep 1
    before="$(wa_add_color web-apps-empty)"
    rm -f "${OUT}"/web-apps-empty.*
    type_text laposte.fr
    wa_check 06-tools-web-apps-typed typed

    if (( copied )); then
        wa_clear_box
        monitor "sendkey ctrl-v"
        wa_check 06-tools-web-apps-pasted "pasted with Ctrl+V"
        wa_clear_box
        pointer "${field[@]}"
        sleep 0.5
        qmp '{"execute":"input-send-event","arguments":{"events":[{"type":"btn","data":{"down":true,"button":"right"}}]}}'
        qmp '{"execute":"input-send-event","arguments":{"events":[{"type":"btn","data":{"down":false,"button":"right"}}]}}'
        sleep 2
        screenshot "${SHOTS}/06-tools-web-apps-menu"
        pointer $((field[0] + WEB_APPS_MENU_PASTE[0])) $((field[1] + WEB_APPS_MENU_PASTE[1])) click
        sleep 1
        pointer "${field[@]}"
        wa_check 06-tools-web-apps-pasted-menu "pasted from its right-click menu"
    fi
    # Copied from the box itself, then pasted back
    wa_clear_box
    type_text laposte.fr
    sleep 1
    monitor "sendkey ctrl-a"
    sleep 0.5
    monitor "sendkey ctrl-c"
    sleep 1
    monitor "sendkey backspace"
    sleep 1
    monitor "sendkey ctrl-v"
    wa_check 06-tools-web-apps-pasted-own "copied from the box and pasted back with Ctrl+V"
    # And typed again, after the pastes
    wa_clear_box
    type_text lemonde.fr
    wa_check 06-tools-web-apps-typed-again "typed again after pasting"

    vm "pkill -u ${DEMO_USER} -f '^/usr/libexec/sterenn-tools( |\$)'" || true
    vm "pkill -u ${DEMO_USER} -x wl-copy" || true
    park_pointer
    sleep 3
}

# Saves the journal of the test user's session
demo_journal() {
    vm "journalctl -b _UID=\$(id -u ${DEMO_USER}) --no-pager" > "${OUT}/journal-${DEMO_USER}${1:+-$1}.log" 2>/dev/null || true
}

# What the image holds (tests/image-facts.sh), beside the screenshots: a
# review reads there the files that come from Homebrew's image, whose text is
# not in the repository. A warning when it does not work
image_facts() {
    mkdir -p "${OUT}/facts"
    sed -n 's/^brew \([^ ]*\) .*/\1/p' "${TESTS_DIR}/../build_files/image-diff/sterenn.txt" \
        | vm "bash -c $(printf '%q' "$(cat "${TESTS_DIR}/image-facts.sh")")" \
        | tar -C "${OUT}/facts" --no-same-owner --no-same-permissions -xf - \
        && [[ -s "${OUT}/facts/files.txt" && -d "${OUT}/facts/inherited/etc" ]] \
        || warning "The image's facts could not be read"
}

# Other disks (Tools, Other disks): a second, empty virtual disk (vdb, added by
# vm-boot-test.sh) gets an ext4 partition labeled "My Games" before the
# desktop tour (Tools then lists it), then the helper opens it at startup and
# stops doing so, as Apply does. Returns 1 when something is wrong.
DATA_DISK_LABEL="My Games"
disks_prepare() {
    vm "printf 'label: gpt\n,,0FC63DAF-8483-4772-8E79-3D69D8477DE4\n' | sfdisk -q /dev/vdb \
        && udevadm settle && mkfs.ext4 -q -L '${DATA_DISK_LABEL}' /dev/vdb1 && udevadm settle" \
        || { echo "::error::Other disks: could not prepare the test disk"; return 1; }
}
disks_checks() {
    local failed=0 uuid uid mp=/var/mnt/My-Games output system
    problem() { echo "::error::Other disks: $*"; failed=1; }
    uuid="$(vm 'blkid -s UUID -o value /dev/vdb1')" || { problem "no test disk"; return 1; }
    uid="$(vm "id -u ${DEMO_USER}")"
    output="$(vm "PKEXEC_UID=${uid} /usr/libexec/sterenn-tools-helper disks ${uuid}=on" 2>&1)" \
        || problem "the helper did not open the disk: ${output}"
    vm "findmnt -no SOURCE ${mp}" | grep -q '^/dev/vdb1$' || problem "the disk is not open at ${mp}"
    vm "grep -qE '^UUID=${uuid} ${mp} ext4 [^ ]*nofail[^ ]*x-sterenn-disk 0 2\$' /etc/fstab" \
        || problem "no fstab line for it: $(vm 'cat /etc/fstab')"
    [[ "$(vm "stat -c %u ${mp}")" == "${uid}" ]] || problem "the new, empty disk is not the user's"
    vm "runuser -u ${DEMO_USER} -- touch /mnt/My-Games/steam-library-test" \
        || problem "the user cannot write to it at /mnt/My-Games"
    vm "grep -q '^filesystems=.*${mp};' /var/lib/flatpak/overrides/com.valvesoftware.Steam" \
        || problem "Steam (Flatpak) was not given ${mp}"
    # Again: nothing changes, no second line
    vm "PKEXEC_UID=${uid} /usr/libexec/sterenn-tools-helper disks ${uuid}=on" >/dev/null 2>&1 \
        || problem "turning it on twice failed"
    [[ "$(vm "grep -c 'UUID=${uuid}' /etc/fstab")" == 1 ]] || problem "two fstab lines for it"
    # Off: closed, line and folder gone, its files kept
    output="$(vm "/usr/libexec/sterenn-tools-helper disks ${uuid}=off" 2>&1)" \
        || problem "the helper did not close the disk: ${output}"
    vm "mountpoint -q ${mp}" && problem "still open after off"
    vm "grep -q 'UUID=${uuid}' /etc/fstab" && problem "its fstab line is still there"
    vm "test -e ${mp}" && problem "its folder is still there"
    vm "grep -q '${mp}' /var/lib/flatpak/overrides/com.valvesoftware.Steam" \
        && problem "Steam (Flatpak) still has ${mp}"
    vm 'd="$(mktemp -d)" && mount /dev/vdb1 "$d" && { test -e "$d/steam-library-test"; s=$?; umount "$d"; rmdir "$d"; exit "$s"; }' \
        || problem "its files were not kept"
    # The system's own partition is refused (in use, or in fstab)
    system="$(vm 'findmnt -nvo UUID /sysroot')"
    output="$(vm "/usr/libexec/sterenn-tools-helper disks ${system}=on" 2>&1)" \
        && problem "the system partition was accepted"
    [[ "${output}" == "${system} system" || "${output}" == "${system} in-fstab" ]] \
        || problem "the system partition: ${output}"
    return "${failed}"
}

# The session's watch (sterenn-session-watch.service, session_watch.rs), in
# the test user's session. An app the computer closes for lack of memory
# (a unit of the session's systemd named as COSMIC names the apps it opens,
# with 64 MB at most) gets its notification. A USB stick plugged in (QEMU's,
# on the xhci controller) keeps only a few seconds of writes in memory
# (60-sterenn-usb-cache.rules), gets "You can unplug" after Eject (unmount,
# then power off, as Files does) and "unplugged too early" when pulled out
# just after a save. The notifications are read on the session bus (busctl
# monitor), whatever the screen shows. Returns 1 when something is wrong.
session_watch_checks() {
    local watch_failed=0 monitor=/tmp/sterenn-watch-notices.json disk mp
    local app=app-com.system76.CosmicFiles@sterenntest.service
    problem() { echo "::error::Session watch: $*"; watch_failed=1; }
    as_user() { vm "runuser -u ${DEMO_USER} -- env ${DEMO_ENV} $*"; }
    # In the session's systemd, as polkit lets the session's own programs
    # open and eject disks (SSH's session could not)
    in_session() { as_user "systemd-run --user --quiet --wait --pipe $*"; }
    titles() {
        vm "cat ${monitor}" 2>/dev/null \
            | jq -r 'select(.member == "Notify") | .payload.data[3]' 2>/dev/null || true
    }
    # Usage: said <title> <seconds>: until a notification with this title
    said() {
        local deadline=$((SECONDS + $2))
        until titles | grep -qxF -- "$1"; do
            (( SECONDS > deadline )) && return 1
            sleep 1
        done
    }
    # The stick's disk, once the system sees it
    stick_disk() {
        local i
        for (( i = 0; i < 30; i++ )); do
            disk="$(vm "lsblk -dnro NAME,TRAN | awk '\$2 == \"usb\" { print \$1; exit }'" 2>/dev/null || true)"
            [[ -n "${disk}" ]] && return 0
            sleep 1
        done
        return 1
    }
    stick_in() {
        qmp '{"execute":"device_add","arguments":{"driver":"usb-storage","id":"stick","bus":"xhci.0","drive":"stick","removable":true}}'
        stick_disk || { problem "the USB stick did not show up"; return 1; }
        vm "udevadm settle"
    }
    stick_out() { qmp '{"execute":"device_del","arguments":{"id":"stick"}}'; sleep 3; }
    open_stick() {
        mp="$(in_session "udisksctl mount --no-user-interaction -b /dev/${disk}" 2>&1 \
            | sed -n 's/^Mounted .* at \(.*\)$/\1/p')"
        [[ "${mp}" == "/run/media/${DEMO_USER}/"* ]] \
            || { problem "the test user could not open the stick (${mp:-not mounted})"; return 1; }
    }

    if ! as_user "systemctl --user is-active -q sterenn-session-watch.service"; then
        problem "it does not run in the test user's session"
        as_user "systemctl --user status --no-pager sterenn-session-watch.service" || true
        return 1
    fi
    vm "rm -f ${monitor}"
    as_user "setsid -f timeout 900 stdbuf -oL busctl --user monitor --json=short \
        --match \"type='method_call',interface='org.freedesktop.Notifications',member='Notify'\" \
        >${monitor} 2>/dev/null </dev/null" || problem "could not read the notifications"
    sleep 2

    # COSMIC Files, as COSMIC opens it, runs out of memory (its launcher's name)
    as_user "systemd-run --user --quiet --unit=${app} -p MemoryMax=64M -p MemorySwapMax=0 tail /dev/zero" \
        || problem "could not start an app in a unit of its own"
    if ! said "COSMIC Files was closed" 30; then
        problem "no notification for an app closed for lack of memory (its unit's result: \
$(as_user "systemctl --user show -P Result ${app}" 2>&1))"
        as_user "journalctl --user --no-pager -n 20 -u sterenn-session-watch.service" || true
    fi
    as_user "systemctl --user reset-failed ${app}" 2>/dev/null || true

    # A USB stick: a small write cache, then opened as Files would
    truncate -s 256M "${WORK}/stick.raw"
    qmp '{"execute":"blockdev-add","arguments":{"driver":"raw","node-name":"stick","file":{"driver":"file","filename":"'"${WORK}/stick.raw"'"}}}'
    if stick_in; then
        local strict limit
        strict="$(vm "cat /sys/class/block/${disk}/bdi/strict_limit" 2>/dev/null)" || strict=""
        limit="$(vm "cat /sys/class/block/${disk}/bdi/max_bytes" 2>/dev/null)" || limit=""
        log "USB stick ${disk}: strict_limit ${strict:-?}, max_bytes ${limit:-?}"
        [[ "${strict}" == 1 && "${limit:-0}" -gt 0 && "${limit:-0}" -le $((96 * 1024 * 1024)) ]] \
            || problem "the stick keeps the usual write cache (strict_limit ${strict:-?}, max_bytes ${limit:-?})"
        vm "mkfs.vfat -n STICK /dev/${disk} >/dev/null && udevadm settle" \
            || problem "could not format the stick"
        # Saved to, then Eject
        if open_stick; then
            vm "head -c 8M /dev/urandom > '${mp}/copy.bin'" || problem "could not write to the stick"
            sleep 3
            in_session "sh -c 'udisksctl unmount --no-user-interaction -b /dev/${disk} \
                && udisksctl power-off --no-user-interaction -b /dev/${disk}'" >/dev/null \
                || problem "the test user could not eject the stick"
            said 'You can unplug “STICK”' 15 || problem "no \"You can unplug\" after Eject"
            ! titles | grep -qF 'unplugged too early' \
                || problem "\"unplugged too early\" for a stick ejected first"
        fi
        stick_out
        # Plugged in again, saved to, pulled out at once
        if stick_in && open_stick; then
            vm "head -c 8M /dev/urandom > '${mp}/copy2.bin'" || problem "could not write to the stick"
            sleep 2
            stick_out
            said '“STICK” was unplugged too early' 20 \
                || problem "no \"unplugged too early\" for a stick pulled out just after a save"
        fi
    fi
    log "Session watch, its notifications: $(titles | tr '\n' ';')"
    vm "pkill -u ${DEMO_USER} -f '^busctl --user monitor'" || true
    return "${watch_failed}"
}

# An Arduino or ESP32 board (70-sterenn-boards.rules): the test user, who is
# not in the dialout group, may use the serial port of a board plugged in
# (QEMU's USB to serial adapter, an FT232 as many boards have). Returns 1
# when something is wrong.
board_checks() {
    local board_failed=0 port=/dev/ttyUSB0
    problem() { echo "::error::Arduino and ESP32 boards: $*"; board_failed=1; }
    qmp '{"execute":"chardev-add","arguments":{"id":"board","backend":{"type":"null","data":{}}}}'
    qmp '{"execute":"device_add","arguments":{"driver":"usb-serial","id":"board","bus":"xhci.0","chardev":"board","always-plugged":true}}'
    if vm "timeout 30 sh -c 'until test -c ${port}; do sleep 1; done' && udevadm settle"; then
        ! vm "id -nG ${DEMO_USER}" | grep -qw dialout \
            || problem "the test user is in the dialout group, so this proves nothing"
        vm "runuser -u ${DEMO_USER} -- sh -c 'test -r ${port} && test -w ${port}'" \
            || problem "the test user may not use the board ($(vm "getfacl -cp ${port}" 2>&1 | tr '\n' ' '))"
    else
        problem "the board did not show up as ${port}"
    fi
    qmp '{"execute":"device_del","arguments":{"id":"board"}}'
    return "${board_failed}"
}

# .7z and .rar archives in Files: `sterenn-tools --extract` as Files runs it
# (its patch), as the test user, with 7-Zip in its sandbox (bubblewrap): an
# archive made here, then one whose names and data are encrypted, with a
# wrong password (exit 2, which opens Files' password dialog, nothing left
# behind) and with the right one, then a .rar. Returns 1 when something is
# wrong.
archive_checks() {
    local archive_failed=0 dir="/home/${DEMO_USER}/archive-test" out code
    problem() { echo "::error::7z and rar archives: $*"; archive_failed=1; }
    as_test_user() { vm "runuser -u ${DEMO_USER} -- sh -c \"cd ${dir} && $1\""; }
    vm "runuser -u ${DEMO_USER} -- sh -c 'rm -rf ${dir} && mkdir -p ${dir}/src/sub \
        && echo homework > ${dir}/src/sub/notes.txt && cd ${dir}/src \
        && /usr/libexec/sterenn-7zip/7zz a -bso0 -bsp0 ../plain.7z . \
        && /usr/libexec/sterenn-7zip/7zz a -bso0 -bsp0 -psecret -mhe=on ../secret.7z .'" \
        || { problem "could not make the test archives"; return 1; }
    out="$(as_test_user "echo | /usr/libexec/sterenn-tools --extract plain.7z plain" 2>&1)" \
        || problem "a plain archive was not extracted: ${out}"
    as_test_user "grep -qx homework plain/sub/notes.txt" || problem "a plain archive's file is missing"
    code=0
    out="$(as_test_user "echo wrong | /usr/libexec/sterenn-tools --extract secret.7z wrong" 2>&1)" || code=$?
    [[ "${code}" == 2 ]] || problem "a wrong password did not ask for the password again (exit ${code}: ${out})"
    as_test_user "test ! -e wrong" || problem "a wrong password left a folder behind"
    out="$(as_test_user "echo secret | /usr/libexec/sterenn-tools --extract secret.7z right" 2>&1)" \
        || problem "an encrypted archive was not extracted with its password: ${out}"
    as_test_user "grep -qx homework right/sub/notes.txt" || problem "an encrypted archive's file is missing"
    # A .rar (tests/homework.rar: sub/notes.txt, stored, as 7-Zip's RAR
    # reader sees any other)
    if vm "runuser -u ${DEMO_USER} -- sh -c 'cat > ${dir}/homework.rar'" < "${TESTS_DIR}/homework.rar"; then
        out="$(as_test_user "echo | /usr/libexec/sterenn-tools --extract homework.rar rar" 2>&1)" \
            || problem "a .rar archive was not extracted: ${out}"
        as_test_user "grep -qx homework rar/sub/notes.txt" || problem "a .rar archive's file is missing"
    else
        problem "could not copy the test .rar"
    fi
    vm "rm -rf ${dir}" || true
    return "${archive_failed}"
}

# Plugs the drive of backup_set_up in: its name in disk. Returns 1 when it
# does not show up
backup_plug() {
    local i
    qmp '{"execute":"device_add","arguments":{"driver":"usb-storage","id":"backup","bus":"xhci.0","drive":"backup","removable":true}}'
    for (( i = 0; i < 30; i++ )); do
        disk="$(vm "lsblk -dnro NAME,TRAN | awk '\$2 == \"usb\" { print \$1; exit }'" 2>/dev/null || true)"
        [[ -n "${disk}" ]] && return
        sleep 1
    done
    problem "the drive did not show up"
    return 1
}

# Waits for a copy that starts by itself and goes through, since that moment
# Usage: backup_copied <seconds since 1970>
backup_copied() {
    wait_for 600 "jq -e '.last >= $1 and .problem == null and (.copying | not)' /var/lib/sterenn/backup/state.json" \
        && return
    vm "cat /var/lib/sterenn/backup/state.json; journalctl -b -u sterenn-backup.service --no-pager -n 30" || true
    return 1
}

# The family backup, set up as a parent does in Control Center on a new USB
# drive, with its first copy. The caller has a function "problem" for what is
# wrong, and gets the drive in its variables disk and uuid. Needs a USB
# controller named xhci. Returns 1 when there is no drive.
# Usage: backup_set_up <user id of the parent>
backup_set_up() {
    local uid="$1" i state dir=/var/lib/sterenn/backup
    truncate -s 4G "${WORK}/backup.raw"
    qmp '{"execute":"blockdev-add","arguments":{"driver":"raw","node-name":"backup","file":{"driver":"file","filename":"'"${WORK}/backup.raw"'"}}}'
    backup_plug || return 1
    vm "mkfs.exfat -L FAMILY /dev/${disk} >/dev/null && udevadm settle" \
        || { problem "could not format the drive"; return 1; }
    uuid="$(vm "blkid -s UUID -o value /dev/${disk}")"

    # Set up as Control Center asks through pkexec, the password typed on
    # the standard input. The first copy starts by itself
    vm "printf sterenn-test | PKEXEC_UID=${uid} /usr/libexec/sterenn-backup set-up ${uuid} password family" \
        || problem "the set-up was refused"
    for (( i = 0; i < 300; i++ )); do
        jq -e '.tried != null' <<< "$(vm "cat ${dir}/state.json" 2>/dev/null)" >/dev/null 2>&1 && break
        sleep 3
    done
    state="$(vm "cat ${dir}/state.json" 2>/dev/null)" || state="{}"
    if ! jq -e '.last != null and .problem == null' <<< "${state}" >/dev/null 2>&1; then
        problem "the first copy did not go through: ${state}"
        vm "journalctl -b -u sterenn-backup.service --no-pager -n 30" || true
    fi
    return 0
}

# The family backup (backup.rs, Protect your files in Control Center) on a
# USB drive, as a parent sets it up: its service makes the first copy, a
# file deleted since is found in the copy opened as Files opens it, with the
# saves of the games and not the games, the system's own drive is refused,
# and a drive with the same filesystem id that does not hold these copies
# (none, or another computer's) gets none. Plugged in again, then a day
# later, a copy starts by itself. Logs the service's confinement score.
# Before it ends, the drive goes and the backup is no longer set up. Returns
# 1 when something is wrong.
backup_checks() {
    local backup_failed=0 disk="" uuid uid id shown state system output saves tried before password last
    local backup=/usr/libexec/sterenn-backup dir=/var/lib/sterenn/backup
    problem() { echo "::error::Family backup: $*"; backup_failed=1; }
    state() { vm "cat ${dir}/state.json" 2>/dev/null || echo '{}'; }
    # The drive opened elsewhere, for what is on it: <command run in it>
    on_drive() { vm "mp=\$(mktemp -d) && mount /dev/${disk} \${mp} && (cd \${mp} && $1); r=\$?; umount \${mp}; exit \${r}"; }
    # Whether their latest copy holds that line in a file: <whose> <file> <line>
    backup_holds() {
        local newest folder held=0
        newest="$(vm "PKEXEC_UID=${uid} ${backup} dates $1" | awk 'NR == 1 { print $2 }')"
        folder="$(vm "PKEXEC_UID=${uid} ${backup} open $1 ${newest:-none}")" \
            && vm "grep -qx '$3' '${folder}/$2'" || held=1
        vm "PKEXEC_UID=${uid} ${backup} close" || true
        return "${held}"
    }
    uid="$(vm "id -u ${DEMO_USER}")" || { problem "no test user"; return 1; }
    vm "runuser -u ${DEMO_USER} -- sh -c 'mkdir -p ~/Documents && echo backup-check > ~/Documents/backup-check.txt'" \
        || problem "could not write the test file"
    # A save where each launcher keeps it, with a game beside, and a folder
    # Games in the Family folder, which is copied whole
    vm "runuser -u ${DEMO_USER} -- bash -s" <<'GAMES' || problem "could not write the games and their saves"
set -e
cd
put() { mkdir -p "$(dirname "$1")" && echo backup-check > "$1"; }
for prefix in Games/Heroic/Prefixes/default/backup-check/pfx Games/backup-check Games/umu/backup-check \
    .var/app/com.usebottles.bottles/data/bottles/bottles/backup-check; do
    put "${prefix}/drive_c/users/steamuser/Documents/backup-check.sav"
    put "${prefix}/drive_c/game/backup-check.exe"
done
put .local/share/Steam/steamapps/compatdata/backup-check/pfx/drive_c/users/steamuser/Documents/backup-check.sav
put .local/share/Steam/steamapps/common/backup-check/backup-check.exe
put Games/Heroic/backup-check/backup-check.exe
put /var/home/Family/Games/backup-check/backup-check.exe
GAMES
    backup_set_up "${uid}" || return 1
    [[ "$(vm "stat -c %a ${dir}/repository" 2>/dev/null)" == 600 ]] \
        || problem "the copies' id is not kept, root's alone"
    on_drive "test -f 'Sterenn backup/config' && test -f 'Sterenn backup - read me.txt'" \
        || problem "no copies or note on the drive"

    # A file deleted since, found in the copy opened as Files opens it
    vm "rm -f /home/${DEMO_USER}/Documents/backup-check.txt"
    id="$(vm "PKEXEC_UID=${uid} ${backup} dates ${DEMO_USER}" 2>/dev/null | awk 'NR == 1 { print $2 }')"
    if [[ -z "${id}" ]]; then
        problem "no copy of the test user listed"
    else
        shown="$(vm "PKEXEC_UID=${uid} ${backup} open ${DEMO_USER} ${id} 2>/run/backup-open.log")" \
            || problem "the copy did not open: $(vm "cat /run/backup-open.log" 2>/dev/null)"
        vm "runuser -u ${DEMO_USER} -- grep -qx backup-check '${shown}/Documents/backup-check.txt'" \
            || problem "the deleted file is not in the opened copy (${shown})"
        saves="$(vm "cd '${shown}' && find . -name backup-check.sav | wc -l")" || saves=0
        [[ "${saves}" == 5 ]] || problem "the saves of ${saves} game launchers out of 5 are in the copy"
        output="$(vm "cd '${shown}' && find . -name backup-check.exe")" || output="not looked at"
        [[ -z "${output}" ]] || problem "games in the copy: ${output//$'\n'/, }"
        # Its folder is root's: they put no link there, others see nothing
        vm "! runuser -u ${DEMO_USER} -- ln -s /etc /run/sterenn-backup/open/${uid}/link 2>/dev/null \
                && ! runuser -u nobody -- ls /run/sterenn-backup/open/${uid} >/dev/null 2>&1" \
            || problem "the opened copy's folder is not closed: $(vm "getfacl -p /run/sterenn-backup/open/${uid}" 2>&1)"
        # Another one takes its place while it is open, with one of its files
        # open in a program. Closed, the drive is let go
        vm "systemd-run --quiet --collect --unit=sterenn-test-reader \
            tail -f '${shown}/Documents/backup-check.txt'" || true
        wait_for 10 "ls -l /proc/\$(systemctl show -P MainPID sterenn-test-reader)/fd | grep -q backup-check.txt" \
            || problem "could not keep a file of the copy open"
        shown="$(vm "PKEXEC_UID=${uid} ${backup} open ${DEMO_USER} ${id} 2>/run/backup-open.log")" \
            || problem "a second copy did not open: $(vm "cat /run/backup-open.log" 2>/dev/null)"
        vm "runuser -u ${DEMO_USER} -- grep -qx backup-check '${shown}/Documents/backup-check.txt'" \
            || problem "the deleted file is not in the second copy (${shown})"
        vm "PKEXEC_UID=${uid} ${backup} close" || true
        vm "! mountpoint -q /run/sterenn-backup/disk" || problem "the drive stays in use once the copy is closed"
        vm "systemctl stop sterenn-test-reader.service" 2>/dev/null || true
    fi
    backup_holds family-folder Games/backup-check/backup-check.exe backup-check \
        || problem "a folder Games of the Family folder is not in its copy"
    vm "cd /home/${DEMO_USER} && find . /var/home/Family -name backup-check -type d -prune -exec rm -r {} + \
        && find Games/{Heroic,umu} .local/share/Steam .var/app/com.usebottles.bottles /var/home/Family/Games -depth -type d -empty -delete" \
        || problem "could not remove the games of the test"

    # The system's own drive offered instead: refused, the backup stays on
    # its drive
    system="$(vm 'findmnt -nvo UUID /sysroot')"
    output="$(vm "printf sterenn-test | PKEXEC_UID=${uid} ${backup} set-up ${system} password family" 2>&1)" \
        && problem "the system's drive was accepted"
    [[ "${output}" == *"system's"* ]] || problem "the system's drive: ${output}"
    jq -e --arg disk "${uuid}" '.disk == $disk' <<< "$(vm "cat ${dir}/config.json")" >/dev/null 2>&1 \
        || problem "the backup left its drive for the system's"

    # Another drive with the same filesystem id, without these copies: none
    # made on it, and the backup says so
    on_drive "mv 'Sterenn backup' kept" || problem "could not take the copies away"
    vm "systemctl start sterenn-backup.service" 2>/dev/null || true
    state="$(state)"
    jq -e '.problem == "other"' <<< "${state}" >/dev/null 2>&1 \
        || problem "a drive without the copies: ${state}"
    on_drive "test ! -e 'Sterenn backup'" || problem "copies were started on a drive without them"
    # Then holding another computer's copies, under the same password or
    # another: they stay as they are, and the backup says so
    for password in sterenn-test another; do
        tried="$(jq '.tried' <<< "$(state)" 2>/dev/null)" || tried=null
        on_drive "RESTIC_PASSWORD=${password} restic init -q --repo 'Sterenn backup' >/dev/null" \
            || { problem "could not make other copies on the drive"; break; }
        before="$(on_drive "ls -lR --time-style=full-iso 'Sterenn backup' | sha256sum")"
        vm "systemctl start sterenn-backup.service" 2>/dev/null || true
        state="$(state)"
        jq -e --argjson tried "${tried:-null}" '.tried != $tried and .problem == "other"' <<< "${state}" >/dev/null 2>&1 \
            || problem "a drive with other copies (password ${password}): ${state}"
        [[ "$(on_drive "ls -lR --time-style=full-iso 'Sterenn backup' | sha256sum")" == "${before}" ]] \
            || problem "the other copies were changed (password ${password})"
        on_drive "rm -rf 'Sterenn backup'" || true
    done

    # Its own copies again, plugged in: a copy starts, with what changed since
    # (90-sterenn-backup.rules)
    on_drive "mv kept 'Sterenn backup'" || problem "could not put the copies back"
    qmp '{"execute":"device_del","arguments":{"id":"backup"}}'
    wait_for 30 "! test -e /dev/disk/by-uuid/${uuid}" || problem "the drive did not go"
    vm "runuser -u ${DEMO_USER} -- sh -c 'echo plugged-in > ~/Documents/backup-check.txt'" \
        || problem "could not write the test file again"
    last="$(vm 'date +%s')" || last=0
    backup_plug || return 1
    backup_copied "${last}" || problem "no copy once the drive is plugged in"
    backup_holds "${DEMO_USER}" Documents/backup-check.txt plugged-in \
        || problem "the copy made once the drive is plugged in lacks what changed"
    # The drive still in, the timer's look of every hour: no copy that day,
    # one the day after
    vm "systemctl is-active --quiet sterenn-backup.timer" \
        || problem "nothing looks every hour whether a copy is due"
    before="$(jq -c '[.tried, .copying]' <<< "$(state)")" || before=unknown
    vm "systemctl start sterenn-backup-daily.service; sleep 3" || true
    [[ "$(jq -c '[.tried, .copying]' <<< "$(state)")" == "${before}" ]] || problem "a second copy started that day"
    # (cat: the file keeps its owner and its label)
    vm "runuser -u ${DEMO_USER} -- sh -c 'echo a-day-later > ~/Documents/backup-check.txt' \
        && aged=\$(jq '.last -= 86400 | .tried -= 86400' ${dir}/state.json) && cat <<< \"\${aged}\" > ${dir}/state.json" \
        || problem "could not make the last copy a day old"
    last="$(vm 'date +%s')" || last=0
    vm "systemctl start sterenn-backup-daily.service" || problem "the look of every hour failed"
    backup_copied "${last}" || problem "no copy a day after the last one"
    backup_holds "${DEMO_USER}" Documents/backup-check.txt a-day-later \
        || problem "the copy of the next day lacks what changed"

    log "Family backup's service: $(vm "systemd-analyze security --no-pager sterenn-backup.service" 2>/dev/null | tail -n 1)"
    qmp '{"execute":"device_del","arguments":{"id":"backup"}}'
    vm "rm -rf ${dir}; systemctl reset-failed sterenn-backup.service" || true
    return "${backup_failed}"
}

# "Switch user", after the desktop tour (the test user's session is open,
# locked by the tour's last step) and before the parental checks. With a
# second account: the entry of the power menu and the button of the lock
# screen, then the program behind them, run as from the panel. The session
# stays locked and a login screen shows on console 7, where the test user
# gets its own session back with its password (no second session). Again
# from the unlocked session, with the keyboard shortcut: the same login
# screen comes back. It stays on console 7, in the background, while the
# parental checks use the boot console's (two login screens at once).
# Returns 1 when something is wrong. A missing screenshot is a warning.
# The login screen lists the accounts by full name: the second account's
# ("Tom") must sort after the test user's ("Alex"), which stays first.
SWITCH_USER=tom
SWITCH_PASSWORD=sterenntom  # letters only, as DEMO_PASSWORD
switch_user_checks() {
    local switch_failed=0 session uid
    problem() { echo "::error::Switch user: $*"; switch_failed=1; }
    session="$(vm "loginctl show-user ${DEMO_USER} -p Display --value")" || session=""
    [[ -n "${session}" ]] || { problem "the test user has no graphical session"; return 1; }
    switch_user_steps
    # The test user's session on screen and unlocked, without the second
    # account, for the parental checks
    if ! vm 'grep -qx tty1 /sys/class/tty/tty0/active'; then
        vm "loginctl activate ${session} && loginctl unlock-session ${session}" || true
    fi
    uid="$(vm "id -u ${SWITCH_USER}")" || uid=""
    vm "userdel -r ${SWITCH_USER}" || true
    # AccountsService forgets a deleted account half a second after
    # /etc/passwd changes. The child account of the parental checks gets the
    # same user number: created before that, AccountsService would give it
    # the deleted account's object, and its avatar would go to that one.
    if [[ -n "${uid}" ]] && ! wait_for 15 "! busctl --system get-property org.freedesktop.Accounts \
            /org/freedesktop/Accounts/User${uid} org.freedesktop.Accounts.User UserName 2>/dev/null \
            | grep -qx 's \"${SWITCH_USER}\"'"; then
        warning "Switch user: AccountsService still knows the deleted account"
    fi
    return "${switch_failed}"
}
switch_user_steps() {
    locked_hint() { # yes|no: waits until the session's LockedHint is that
        wait_for 20 "loginctl show-session ${session} -p LockedHint --value | grep -qx $1"
    }
    on_screen() { # <console>: waits until that console is on screen
        wait_for 60 "grep -qx tty$1 /sys/class/tty/tty0/active"
    }
    # The program of the panel and the lock screen, run outside any login
    # session as the panel's applets are (in the user's own service manager),
    # where polkit must let it start sterenn-switch-user.service
    switch_user() {
        local output
        output="$(vm "timeout 90 runuser -u ${DEMO_USER} -- env ${DEMO_ENV} \
            systemd-run --user --wait --pipe --quiet /usr/libexec/sterenn-switch-user" 2>&1)" \
            || { problem "sterenn-switch-user failed: ${output}"; return 1; }
    }
    # Back to the test user's session from the login screen of console 7,
    # with its password
    resume() {
        type_text "${DEMO_PASSWORD}"
        monitor "sendkey ret"
        if ! on_screen 1 || ! locked_hint no; then
            screenshot "${SHOTS}/08-switch-user-not-resumed"
            problem "the login screen did not give the test user its session back ($1)"
            vm 'journalctl -b --no-pager -u sterenn-login-screen@7.service -n 40' || true
            return 1
        fi
        # (its other sessions are those of runuser, still open while a
        # program started through it runs)
        local others
        others="$(vm "for id in \$(loginctl show-user ${DEMO_USER} -p Sessions --value); do
            [ \"\$id\" = ${session} ] || loginctl show-session \"\$id\" -p Type --value; done")" || true
        if grep -qE '^(wayland|x11)$' <<<"${others}"; then
            problem "the test user got a second graphical session ($1)"
            vm 'loginctl list-sessions' || true
        fi
    }

    # The lock screen tells logind, which parental controls read too
    locked_hint yes || problem "the lock screen did not set the session's LockedHint"
    vm "useradd -m -c Tom ${SWITCH_USER} && echo ${SWITCH_USER}:${SWITCH_PASSWORD} | chpasswd" \
        || { problem "could not add a second account"; return 1; }
    account_picture "${SWITCH_USER}" telescope
    vm "loginctl unlock-session ${session}" || true
    locked_hint no || problem "the session's LockedHint stays on once it is unlocked"

    # The power menu: its button is the panel's last one (the panel is
    # shown at the top edge when it hides behind a window)
    sleep 3
    pointer 960 0
    sleep 1
    local shot x
    screenshot panel
    for shot in "${OUT}/panel.png" "${OUT}/panel.ppm"; do
        [[ -s "${shot}" ]] && break
    done
    if ! x="$(power_button_x "${shot}")"; then
        x=1248
        warning "Switch user: the panel's end was not found, power button taken at ${x}"
    fi
    rm -f "${OUT}/panel.png" "${OUT}/panel.ppm"
    pointer "${x}" 24 click
    sleep 3
    screenshot "${SHOTS}/08-switch-user-1-menu"
    pointer 1700 700 click
    park_pointer
    sleep 2

    # The lock screen, which counts the accounts again at each lock
    vm "loginctl lock-session ${session}" || problem "could not lock the session"
    locked_hint yes || problem "the lock screen did not set the session's LockedHint"
    sleep 5
    screenshot "${SHOTS}/08-switch-user-2-lock-screen"
    # A wrong password leaves it locked, the account's own opens it
    local typed
    if ! typed="$(vm 'date +%s')"; then
        problem "the time before the wrong password could not be read"
        # (no earlier refusal counts)
        typed="$(date +%s)"
    fi
    type_text wrongpassword
    monitor "sendkey ret"
    wait_for 30 "journalctl -b -q --no-pager --since @${typed} \
            -g 'password check failed|authentication (failure|error)' | grep -q ." \
        || problem "the lock screen did not check the wrong password"
    sleep 5
    locked_hint yes || problem "the lock screen opened with a wrong password"
    type_text "${DEMO_PASSWORD}"
    monitor "sendkey ret"
    locked_hint no || problem "the lock screen did not open with the account's password"
    vm "loginctl lock-session ${session}" || problem "could not lock the session again"
    locked_hint yes || problem "the session was not locked again"
    sleep 5

    # A login screen on console 7, the test user's account marked as open
    switch_user || return 1
    if ! on_screen 7 || ! vm 'systemctl -q is-active sterenn-login-screen@7.service'; then
        screenshot "${SHOTS}/08-switch-user-no-login-screen"
        problem "no login screen on console 7"
        vm 'journalctl -b --no-pager -u sterenn-switch-user.service -u sterenn-login-screen@7.service -n 40' || true
        return 1
    fi
    wait_for 60 'pgrep -u cosmic-greeter -x cosmic-greeter' \
        || problem "the login screen of console 7 did not start"
    vm 'systemctl -q is-active cosmic-greeter-daemon.service' \
        || problem "the login screen's service is not running"
    sleep 15
    screenshot "${SHOTS}/08-switch-user-3-login"
    # Another account picked, then the test user's again (the middle of the
    # small avatar of a login screen with two accounts, the test user's on
    # the left, the chosen one is wider, so they sit apart): the panel stays
    # in place
    login_frames 08-switch-user-4-pick-frames 3 0 click:1232,268
    login_frames 08-switch-user-5-pick-back-frames 3 0 click:1104,268
    park_pointer
    resume "first time" || return 1
    vm 'systemctl -q is-active sterenn-login-screen@7.service' \
        || problem "the login screen of console 7 ended when the session was resumed"

    # From the unlocked session, with its keyboard shortcut (Super + Ctrl +
    # Escape): locked first, then the same login screen
    monitor "sendkey meta_l-ctrl-esc"
    locked_hint yes || problem "Super + Ctrl + Escape did not lock the session"
    on_screen 7 || problem "the login screen of console 7 did not come back"
    [[ "$(vm 'systemctl list-units --no-legend "sterenn-login-screen@*.service" | wc -l')" == 1 ]] \
        || problem "a second login screen was started instead of showing the first one again"
    sleep 5
    resume "second time"
}

# The computer's name (Control Center, top of Your computer): the helper
# renames it as Save does (static and running name, no pretty name left, as
# COSMIC Settings does), refuses a name Control Center did not make a
# hostname of, then gives it back Sterenn OS's own name. Returns 1 when
# something is wrong.
name_checks() {
    local failed=0 output name
    problem() { echo "::error::Computer name: $*"; failed=1; }
    output="$(vm '/usr/libexec/sterenn-tools-helper hostname Leas-laptop' 2>&1)" \
        || problem "the helper did not rename it: ${output}"
    name="$(vm 'hostnamectl hostname --static' || true)"
    [[ "${name}" == Leas-laptop ]] || problem "its saved name is '${name}'"
    name="$(vm 'cat /proc/sys/kernel/hostname' || true)"
    [[ "${name}" == Leas-laptop ]] || problem "the running system is still named '${name}'"
    name="$(vm 'hostnamectl hostname --pretty' || true)"
    [[ -z "${name}" ]] || problem "a pretty name is left: '${name}'"
    vm "/usr/libexec/sterenn-tools-helper hostname 'Léa laptop'" >/dev/null 2>&1 \
        && problem "a name with a space and an accent was accepted"
    vm '/usr/libexec/sterenn-tools-helper hostname sterenn' >/dev/null 2>&1 \
        || problem "could not give it back its name"
    return "${failed}"
}

# A real download as the test user, still an adult here: the engine starts
# from its socket and brings a file from a small web server of the machine
# into Downloads, whole and not runnable, then the file and its line go.
# Its notification leaves the screen within 5 s (COSMIC's longest for a
# normal one), before the next screenshots. Returns 1 when something is wrong.
downloads_checks() {
    local answer
    vm "install -d -m 0755 ${PROBES} && cat > ${PROBES}/download.py" <<'PROBE' || true
import functools, http.server, json, os, socket, sys, tempfile, threading, time

def ask(path, request):
    with socket.socket(socket.AF_UNIX) as s:
        s.settimeout(30)
        s.connect(path)
        s.sendall((json.dumps(request) + "\n").encode())
        return json.loads(s.makefile().readline())

class Quiet(http.server.SimpleHTTPRequestHandler):
    def log_message(self, *args):
        pass

class Server(http.server.ThreadingHTTPServer):
    # The engine's first look cuts the connection on purpose
    def handle_error(self, *args):
        pass

app = os.path.join(os.environ["XDG_RUNTIME_DIR"], "sterenn-downloads", "app.sock")
if not os.path.exists(app):
    sys.exit("no socket at " + app)
folder = tempfile.mkdtemp()
data = os.urandom(30_000_000)
with open(os.path.join(folder, "sterenn-download-check.bin"), "wb") as f:
    f.write(data)
server = Server(("127.0.0.1", 0), functools.partial(Quiet, directory=folder))
threading.Thread(target=server.serve_forever, daemon=True).start()
link = "http://127.0.0.1:%d/sterenn-download-check.bin" % server.server_address[1]
ids = ask(app, {"do": "add", "links": [link]}).get("ids") or []
if not ids:
    sys.exit("the engine did not take the link")
deadline = time.time() + 120
item = None
with socket.socket(socket.AF_UNIX) as s:
    s.settimeout(30)
    s.connect(app)
    s.sendall(b'{"do": "watch"}\n')
    for line in s.makefile():
        item = next((i for i in json.loads(line).get("items", []) if i.get("id") == ids[0]), None)
        if not item or item["state"] in ("done", "failed", "expired", "full") or time.time() > deadline:
            break
if not item or item["state"] != "done":
    sys.exit("the file did not arrive: %s" % item)
path = os.path.join(item["folder"], item["name"])
with open(path, "rb") as f:
    same = f.read() == data
runnable = os.stat(path).st_mode & 0o111
os.remove(path)
ask(app, {"do": "forget", "id": ids[0]})
print("arrived" if same and not runnable else "not the server's file" if not same else "runnable")
PROBE
    answer="$(vm "runuser -u ${DEMO_USER} -- env ${DEMO_ENV:-} python3 ${PROBES}/download.py" 2>&1)" || true
    sleep 8
    [[ "${answer}" == arrived ]] && return 0
    echo "::error::Downloads: ${answer:-no answer}"
    return 1
}

# The video of a web page (downloads_video.rs), as the test user: the engine
# asks first, the system service fetches yt-dlp and Deno from GitHub, then
# the page's video comes through yt-dlp in its sandbox, with its picture and
# its sound. A VM without the network only warns. Returns 1 when something
# is wrong.
video_checks() {
    local answer
    vm "install -d -m 0755 ${PROBES} && cat > ${PROBES}/video.py" <<'PROBE' || true
import functools, http.server, json, os, socket, subprocess, sys, tempfile, threading, time

def ask(path, request, wait=30):
    with socket.socket(socket.AF_UNIX) as s:
        s.settimeout(wait)
        s.connect(path)
        s.sendall((json.dumps(request) + "\n").encode())
        return json.loads(s.makefile().readline())

class Quiet(http.server.SimpleHTTPRequestHandler):
    def log_message(self, *args):
        pass

app = os.path.join(os.environ["XDG_RUNTIME_DIR"], "sterenn-downloads", "app.sock")
folder = tempfile.mkdtemp()
os.mkdir(os.path.join(folder, "page"))
with open(os.path.join(folder, "page", "index.html"), "w") as f:
    f.write('<!DOCTYPE html><html><head><title>Sterenn video check</title></head>'
            '<body><video controls src="../clip.mp4"></video></body></html>')
subprocess.run(["ffmpeg", "-v", "error", "-f", "lavfi", "-i", "testsrc=duration=3:size=320x240:rate=25",
                "-f", "lavfi", "-i", "sine=frequency=440:duration=3", "-c:v", "mpeg4", "-c:a", "aac",
                "-shortest", os.path.join(folder, "clip.mp4")], check=True)
server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), functools.partial(Quiet, directory=folder))
threading.Thread(target=server.serve_forever, daemon=True).start()
link = "http://127.0.0.1:%d/page/" % server.server_address[1]
if not ask(app, {"do": "video", "links": [link]}).get("ask"):
    sys.exit("the engine did not ask before saving videos")
ask(app, {"do": "set", "videos": True})
answer = ask(app, {"do": "tool", "why": "get"}, 900)
if not answer.get("ok"):
    print("no tool: %s" % answer.get("error"))
    sys.exit(0)
looked = (ask(app, {"do": "video", "links": [link]}, 120).get("videos") or [{}])[0]
if looked.get("problem") or not looked.get("title"):
    sys.exit("the page's video was not found: %s" % looked)
ids = ask(app, {"do": "add_video", "link": link, "whole": False, "quality": "best", "sound": False}).get("ids") or []
if not ids:
    sys.exit("the engine did not take the video")
deadline = time.time() + 180
item = None
told = False
with socket.socket(socket.AF_UNIX) as s:
    s.settimeout(30)
    s.connect(app)
    s.sendall(b'{"do": "watch"}\n')
    for line in s.makefile():
        item = next((i for i in json.loads(line).get("items", []) if i.get("id") == ids[0]), None)
        # (every account can read the arguments of the programs)
        told = told or b"Sterenn video check" in subprocess.run(["ps", "-eww", "-o", "args"], capture_output=True).stdout
        if not item or item["state"] in ("done", "failed", "expired", "full") or time.time() > deadline:
            break
if not item or item["state"] != "done":
    sys.exit("the video did not arrive: %s" % item)
if told:
    sys.exit("the video's title is an argument of a program")
path = os.path.join(item["folder"], item["name"])
streams = subprocess.run(["ffprobe", "-v", "error", "-show_entries", "stream=codec_type", "-of", "csv=p=0", path],
                         capture_output=True, text=True).stdout.split()
runnable = os.stat(path).st_mode & 0o111
os.remove(path)
ask(app, {"do": "forget", "id": ids[0]})
print("arrived" if sorted(streams) == ["audio", "video"] and not runnable else "streams %s, mode %o" % (streams, runnable))
PROBE
    answer="$(vm "runuser -u ${DEMO_USER} -- env ${DEMO_ENV:-} python3 ${PROBES}/video.py" 2>&1)" || true
    sleep 8
    if vm "journalctl -b -q --no-pager -o cat | grep -E 'http://127[.]0[.]0[.]1:[0-9]+/page/'"; then
        echo "::error::Downloads, the video of a web page: its address is in the journal"
        return 1
    fi
    [[ "${answer}" == arrived ]] && return 0
    if [[ "${answer}" == "no tool: offline" ]]; then
        warning "Downloads: the video tool could not be fetched (no network?)"
        return 0
    fi
    echo "::error::Downloads, the video of a web page: ${answer:-no answer}"
    vm "journalctl -b -q --no-pager -o cat -u 'sterenn-video-tool@*' | tail -n 10; \
        journalctl -b -q --no-pager -o cat _UID=\$(id -u ${DEMO_USER}) -g 'Video|yt-dlp|sandbox' | tail -n 20; \
        journalctl -b -q --no-pager -g 'avc: +denied' | tail -n 5" || true
    return 1
}

# A torrent as the test user (downloads_torrent*.rs): a tracker and a
# seeder on this computer, at its own address, which the account's torrent
# service may reach for this test only (its walls keep out this computer
# and the home network). The engine asks first, then the two files come
# through the service, whole, into Downloads, and nothing is sent back.
# No web interface listens meanwhile. Returns 1 when something is wrong.
torrent_checks() {
    local answer address uid unit dir=/var/tmp/sterenn-torrent-check
    uid="$(vm "id -u ${DEMO_USER}")" || uid=""
    address="$(vm "ip -4 -o route get 1.1.1.1 | sed -nE 's/.* src ([0-9.]+).*/\1/p'")" || address=""
    if [[ -z "${uid}" || -z "${address}" ]]; then
        echo "::error::Downloads, torrents: no uid (${uid}) or no address (${address})"
        return 1
    fi
    unit="sterenn-torrent@${uid}.service"
    vm "install -d -m 0755 ${PROBES} && cat > ${PROBES}/torrent-seed.py" <<'PROBE' || true
# The test's torrent: two files, a .torrent (v1) announced to this computer's
# tracker, and the seeder's settings, which adds it from its watch folder
import hashlib, json, os, sys

def bencode(v):
    if isinstance(v, int):
        return b"i%de" % v
    if isinstance(v, str):
        v = v.encode()
    if isinstance(v, bytes):
        return b"%d:%s" % (len(v), v)
    if isinstance(v, list):
        return b"l" + b"".join(bencode(x) for x in v) + b"e"
    return b"d" + b"".join(bencode(k) + bencode(v[k]) for k in sorted(v)) + b"e"

address, top = sys.argv[1], sys.argv[2]
seed = os.path.join(top, "seed", "Holiday")
os.makedirs(seed)
os.makedirs(os.path.join(top, "seeder", "watch"))
files = [("a.bin", os.urandom(6_000_000)), ("b.txt", b"A torrent of Sterenn's boot test.\n" * 900)]
for name, data in files:
    with open(os.path.join(seed, name), "wb") as f:
        f.write(data)
piece = 262144
blob = b"".join(data for _, data in files)
info = {"name": "Holiday", "piece length": piece,
        "pieces": b"".join(hashlib.sha1(blob[i:i + piece]).digest() for i in range(0, len(blob), piece)),
        "files": [{"length": len(data), "path": [name]} for name, data in files]}
torrent = bencode({"announce": "http://%s:6969/announce" % address, "info": info})
for path in (os.path.join(top, "holiday.torrent"), os.path.join(top, "seeder", "watch", "holiday.torrent")):
    with open(path, "wb") as f:
        f.write(torrent)
settings = {
    "rpc_enabled": False, "dht_enabled": False, "pex_enabled": False, "lpd_enabled": False,
    "port_forwarding_enabled": False, "peer_port": 51499, "peer_port_random_on_start": False,
    "download_dir": os.path.join(top, "seed"), "incomplete_dir_enabled": False,
    "watch_dir_enabled": True, "watch_dir": os.path.join(top, "seeder", "watch"),
    "start_added_torrents": True, "ratio_limit_enabled": False, "speed_limit_up_enabled": False,
    "encryption": "preferred", "message_level": 3,
}
with open(os.path.join(top, "seeder", "settings.json"), "w") as f:
    json.dump(settings, f)
PROBE
    vm "cat > ${PROBES}/torrent-tracker.py" <<'PROBE' || true
# A tiny HTTP tracker: every peer of a torrent at this computer's address.
# A seeder gets none (on one address, its own connections would cross)
import http.server, socket, struct, sys, urllib.parse

peers = {}

class Tracker(http.server.BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        args = dict(urllib.parse.parse_qsl(urllib.parse.urlparse(self.path).query, encoding="latin-1"))
        known = peers.setdefault(args.get("info_hash", ""), set())
        who = (sys.argv[2], int(args.get("port", 0)))
        if args.get("event") == "stopped":
            known.discard(who)
        else:
            known.add(who)
        others = [] if args.get("left") == "0" else [p for p in known if p != who]
        blob = b"".join(socket.inet_aton(ip) + struct.pack(">H", port) for ip, port in others)
        body = b"d8:intervali10e5:peers%d:%se" % (len(blob), blob)
        self.send_response(200)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)
        print(args.get("event", "-"), "left", args.get("left"), "uploaded", args.get("uploaded"), flush=True)

http.server.ThreadingHTTPServer((sys.argv[2], int(sys.argv[1])), Tracker).serve_forever()
PROBE
    vm "cat > ${PROBES}/torrent.py" <<'PROBE' || true
import json, os, shutil, socket, sys, time

def ask(request, wait=60):
    app = os.path.join(os.environ["XDG_RUNTIME_DIR"], "sterenn-downloads", "app.sock")
    with socket.socket(socket.AF_UNIX) as s:
        s.settimeout(wait)
        s.connect(app)
        s.sendall((json.dumps(request) + "\n").encode())
        return json.loads(s.makefile().readline())

torrent, seed = sys.argv[1], sys.argv[2]
if not ask({"do": "torrent", "files": [torrent]}).get("ask"):
    sys.exit("the engine did not ask before the first torrent")
ask({"do": "set", "torrents": True})
answer = ask({"do": "torrent", "files": [torrent]}, 120)
looked = (answer.get("torrents") or [{}])[0]
found = looked.get("torrent") or {}
if looked.get("problem") or found.get("count") != 2:
    sys.exit("the torrent was not read: %s" % answer)
ids = ask({"do": "add_torrent", "hash": found["hash"]}).get("ids") or []
if not ids:
    sys.exit("the engine did not take the torrent")
deadline = time.time() + 240
item = None
with socket.socket(socket.AF_UNIX) as s:
    s.settimeout(30)
    s.connect(os.path.join(os.environ["XDG_RUNTIME_DIR"], "sterenn-downloads", "app.sock"))
    s.sendall(b'{"do": "watch"}\n')
    for line in s.makefile():
        item = next((i for i in json.loads(line).get("items", []) if i.get("id") == ids[0]), None)
        if not item or item["state"] in ("done", "failed", "expired", "full") or time.time() > deadline:
            break
if not item or item["state"] != "done":
    sys.exit("the torrent did not arrive: %s" % item)
folder = os.path.join(item["folder"], item["name"])
same = all(open(os.path.join(folder, name), "rb").read() == open(os.path.join(seed, name), "rb").read()
           for name in ("a.bin", "b.txt"))
runnable = any(os.stat(os.path.join(folder, name)).st_mode & 0o111 for name in os.listdir(folder))
sent = (item.get("torrent") or {}).get("sent")
shutil.rmtree(folder)
ask({"do": "forget", "id": ids[0]})
print("arrived" if same and not runnable and sent == 0
      else "files %s, runnable %s, sent %s" % ("same" if same else "different", bool(runnable), sent))
PROBE
    # The test's address, for this account's service only
    vm "rm -rf ${dir} && install -d -m 0755 ${dir} && python3 -I ${PROBES}/torrent-seed.py ${address} ${dir} \
        && chmod -R a+rX ${dir} \
        && systemctl set-property --runtime ${unit} 'IPAddressAllow=127.0.0.53 127.0.0.54 ${address}' \
        && systemd-run --quiet --collect --unit=sterenn-torrent-check-tracker python3 -I ${PROBES}/torrent-tracker.py 6969 ${address} \
        && systemd-run --quiet --collect --unit=sterenn-torrent-check-seeder \
            --property=BindReadOnlyPaths=/usr/share/sterenn/torrent/hosts:/etc/hosts \
            /usr/bin/transmission-daemon --foreground --config-dir ${dir}/seeder" \
        || { echo "::error::Downloads, torrents: the test's tracker or seeder did not start"; return 1; }
    sleep 5
    answer="$(vm "runuser -u ${DEMO_USER} -- env ${DEMO_ENV:-} python3 ${PROBES}/torrent.py ${dir}/holiday.torrent ${dir}/seed/Holiday" 2>&1)" || true
    local web
    web="$(vm "ss -H -tln | grep -E ':9091 '" 2>&1)" || web=""
    vm "journalctl -b -q --no-pager -o cat -u sterenn-torrent-check-tracker" | tail -n 4 || true
    if [[ "${answer}" != arrived ]]; then
        vm "journalctl -b -q --no-pager -o cat -u ${unit} -u sterenn-torrent-check-seeder | tail -n 15; \
            journalctl -b -q --no-pager -o cat _UID=${uid} -g 'Torrent' | tail -n 15; \
            journalctl -b -q --no-pager -o cat -g 'Torrents:' | tail -n 5; \
            journalctl -b -q --no-pager -g 'avc: +denied' | tail -n 5" || true
    fi
    vm "systemctl stop sterenn-torrent-check-seeder sterenn-torrent-check-tracker ${unit}; \
        systemctl revert ${unit} >/dev/null; rm -rf ${dir}" || true
    sleep 5
    [[ -z "${web}" ]] || { echo "::error::Downloads, torrents: a web interface listens (${web})"; return 1; }
    [[ "${answer}" == arrived ]] && return 0
    echo "::error::Downloads, torrents: ${answer:-no answer}"
    return 1
}

# Downloads in Firefox (tests/vm-downloads-browser.py): with the Sterenn
# Download Manager extension, Firefox's own downloads show in the list
# through the relay in its sandbox, one cut on the way is resumed, a large
# file is taken over by the engine, and a private window's download leaves
# no trace. The extension is the signed one the image ships, which Firefox's
# policies install, removable as the theme and uBlock (Lint checks that it
# holds the sources). Without it, the sources packed, as Firefox installs
# an unsigned one for a session. After firefox_shot (Firefox has run once).
# Its notifications leave the screen before the next screenshots. Returns 1
# when something is wrong.
browser_checks() {
    local answer packed extension=installed
    vm "install -d -m 0755 ${PROBES}" || true
    if ! vm "test -s /usr/share/sterenn/firefox/sterenn-downloads.xpi"; then
        packed="$(mktemp --suffix=.xpi)"
        if ! python3 -I "${TESTS_DIR}/../build_files/downloads_extension/build.py" pack "${packed}"; then
            rm -f "${packed}"
            echo "::error::Downloads in Firefox: could not pack the extension"
            return 1
        fi
        vm "cat > ${PROBES}/extension.xpi" < "${packed}" || true
        rm -f "${packed}"
        extension="${PROBES}/extension.xpi"
    fi
    vm "cat > ${PROBES}/browser.py" < "${TESTS_DIR}/vm-downloads-browser.py" || true
    answer="$(vm "runuser -u ${DEMO_USER} -- env ${DEMO_ENV:-} \
        python3 -I ${PROBES}/browser.py ${extension}" 2>&1)" || true
    sleep 8
    [[ "${answer}" == "all arrived" ]] && return 0
    echo "::error::Downloads in Firefox: ${answer:-no answer}"
    vm "journalctl -b -q --no-pager -o cat _UID=\$(id -u ${DEMO_USER}) -g 'Downloads' | tail -n 20" || true
    return 1
}

# The Downloads window with files that arrived (the website shows it): the
# engine stops, its list (downloads_list.rs) gets five files of the last
# days, from public sites, and the Downloads folder empty files of their
# size. The window shows them. Then the test user's list and folder are as
# they were. A missing screenshot is a warning.
downloads_shot() {
    in_image /usr/libexec/sterenn-downloads || return 0
    vm "install -d -m 0755 ${PROBES} && cat > ${PROBES}/downloads-shot.py" <<'PROBE' || true
import json, os, subprocess, sys, time

state = os.path.join(os.environ.get("XDG_STATE_HOME") or os.path.expanduser("~/.local/state"),
                     "sterenn-downloads")
folder = subprocess.run(["xdg-user-dir", "DOWNLOAD"], capture_output=True, text=True).stdout.strip()
folder = folder or os.path.expanduser("~/Downloads")
now = int(time.time())
files = [
    ("https://download.blender.org/peach/bigbuckbunny_movies/big_buck_bunny_1080p_h264.mov",
     "Big Buck Bunny.mov", "video/quicktime", 725_106_140, 3_600),
    ("https://www.gutenberg.org/ebooks/11.epub3.images",
     "Alice's Adventures in Wonderland.epub", "application/epub+zip", 2_104_877, 5_400),
    ("https://upload.wikimedia.org/wikipedia/commons/e/eb/Moonlight_Sonata.ogg",
     "Moonlight Sonata.ogg", "audio/ogg", 9_481_552, 90_000),
    ("https://images-assets.nasa.gov/image/GSFC_20171208_Archive_e000071/GSFC_20171208_Archive_e000071~orig.jpg",
     "Andromeda galaxy.jpg", "image/jpeg", 14_312_005, 92_000),
    ("https://download.kde.org/stable/gcompris/qt/src/gcompris-qt-25.1.tar.xz",
     "gcompris-qt-25.1.tar.xz", "application/x-xz", 498_102_660, 180_000),
]
journal = os.path.join(state, "list.json")
if sys.argv[1] == "show":
    os.makedirs(folder, exist_ok=True)
    os.makedirs(state, exist_ok=True)
    if os.path.exists(journal):
        os.replace(journal, journal + ".kept")
    items = []
    for n, (link, name, mime, size, ago) in enumerate(files, 1):
        with open(os.path.join(folder, name), "xb") as f:
            f.truncate(size)
        items.append({"id": n, "link": link, "url": link, "name": name, "folder": folder,
                      "size": size, "got": size, "state": "done", "problem": "", "mime": mime,
                      "added": now - ago - 60, "ended": now - ago, "order": n,
                      "resumable": True, "validator": "", "parts": []})
    with open(journal, "w") as f:
        json.dump({"version": 1, "next": len(items) + 1, "items": items}, f)
else:
    for _, name, _, _, _ in files:
        try:
            os.remove(os.path.join(folder, name))
        except FileNotFoundError:
            pass
    if os.path.exists(journal + ".kept"):
        os.replace(journal + ".kept", journal)
    else:
        os.remove(journal)
PROBE
    local user="runuser -u ${DEMO_USER} -- env ${DEMO_ENV:-}"
    vm "${user} systemctl --user stop sterenn-downloads.service" || true
    if ! vm "${user} python3 -I ${PROBES}/downloads-shot.py show"; then
        warn "could not give the Downloads window its files"
        vm "${user} python3 -I ${PROBES}/downloads-shot.py clean" || true
        return 0
    fi
    if window_open /usr/libexec/sterenn-downloads; then
        app_shown /usr/libexec/sterenn-downloads watched
        screenshot "${SHOTS}/06-downloads"
        close_app '^/usr/libexec/sterenn-downloads( |$)'
    else
        warn "could not open Downloads"
    fi
    vm "${user} systemctl --user stop sterenn-downloads.service" || true
    vm "${user} python3 -I ${PROBES}/downloads-shot.py clean" || warn "the Downloads window's files stayed"
}

PARENTAL_CHILD=lea
# A game Flathub rates 13+ (OARS), for the ages in the list of applications
RATED_APP=org.openttd.OpenTTD
# Python scripts of the system that the checks run as the child
PROBES=/usr/local/share/sterenn-tests
# A child's session that only says it is locked (logind's LockedHint, which
# the session's owner can set: busctl ... SetLockedHint) is locked for real by
# the service, also when it says so again right after an unlock, and its time
# still counts while its lock screen does not run (stopped), then is locked
# for real again once it runs again. Part of parental_checks (problem), with
# the test user as a child on screen. Leaves its session unlocked.
fake_lock_checks() {
    local session object used before logged
    session="$(vm "loginctl show-user ${DEMO_USER} -p Display --value")" || session=""
    [[ -n "${session}" ]] || { problem "the test user has no graphical session"; return; }
    object="$(vm "busctl call org.freedesktop.login1 /org/freedesktop/login1 \
        org.freedesktop.login1.Manager GetSession s ${session}" | awk '{print $2}' | tr -d '"')" || object=""
    hint() { # true|false: the LockedHint, set by the test user's own program
        vm "runuser -u ${DEMO_USER} -- busctl call org.freedesktop.login1 ${object} \
            org.freedesktop.login1.Session SetLockedHint b $1"
    }
    used() {
        vm '/usr/libexec/sterenn-parental-daemon status' 2>/dev/null \
            | sed -n "s/^${DEMO_USER}: used \([0-9]*\)s.*/\1/p"
    }
    unlocked() {
        vm "loginctl unlock-session ${session}" || true
        wait_for 20 "loginctl show-session ${session} -p LockedHint --value | grep -qx no" \
            || problem "the test user's session stays locked"
    }
    locks() { # the service's "locking it" lines for this session
        vm "journalctl -b -q --no-pager -o cat -u sterenn-parental-controls.service \
            -g '${DEMO_USER}: session ${session} says it is locked: locking it' | wc -l"
    }
    hint true || { problem "the test user could not set its session's LockedHint"; return; }
    if wait_for 40 "journalctl -b --no-pager -u sterenn-parental-controls.service \
            -g '${DEMO_USER}: session ${session} says it is locked: locking it'"; then
        sleep 5
        screenshot "${SHOTS}/09-parental-fake-lock"
    else
        problem "the service did not lock a session that said it was locked"
    fi
    unlocked
    # Said locked again at once, before the service looks: its lock screen
    # still comes up within a tick (else the LockedHint the test user set
    # stays, as nothing unlocks it)
    hint true || problem "the test user could not set its session's LockedHint after unlocking"
    sleep 35
    unlocked
    # The lock screen stopped: the session says it is locked, the time counts
    vm "pkill -STOP -u ${DEMO_USER} -x cosmic-greeter" \
        || problem "no lock screen runs in the test user's session"
    hint true || problem "the test user could not set its session's LockedHint again"
    before="$(used)" || before=""
    sleep 35
    used="$(used)" || used=""
    echo "Screen time with a LockedHint and a stopped lock screen: ${before:-?} s, then ${used:-?} s"
    ((${used:-0} >= ${before:-0} + 15)) \
        || problem "the time stops counting when the session only says it is locked (${before:-?} s, then ${used:-?} s)"
    # The lock screen running again: the session is locked for real again
    logged="$(locks)" || logged=0
    vm "pkill -CONT -u ${DEMO_USER} -x cosmic-greeter" || true
    if wait_for 40 "[ \"\$(journalctl -b -q --no-pager -o cat -u sterenn-parental-controls.service \
            -g '${DEMO_USER}: session ${session} says it is locked: locking it' | wc -l)\" -gt ${logged} ]"; then
        sleep 5
        screenshot "${SHOTS}/09-parental-fake-lock-again"
    else
        problem "the service did not lock the session again once its lock screen ran again"
    fi
    unlocked
}

# Sites a parent blocks or allows, with the child's own filter (each change
# starts it again, within a tick of the service): a blocked site and the
# social networks get "no such name". With "Only allowed sites", every other
# name too, every address but those of the allowed sites is refused, and the
# sites refused are kept for the parents. A parent's answer to a request
# allows a site for today, until taken back. The names answered "no such
# name" are the filter's own answers: no internet needed. Uses
# parental_checks's rules, problem and probes.
sites_checks() {
    local env="/run/sterenn/parental-dns/${child_uid}.conf" answer online=false
    set_sites() { # <"sites" JSON> <text the filter's options then hold>
        vm "printf '%s\n' '${rules%\}},\"sites\":$1}' | /usr/libexec/sterenn-parental-helper set ${PARENTAL_CHILD}" \
            || { problem "sterenn-parental-helper set failed for the sites ($1)"; return 1; }
        wait_for 40 "grep -qF -- '$2' ${env} && systemctl is-active sterenn-family-dns@${child_uid}.service" \
            || { problem "the child's filter did not start again with its sites ($1)"; vm "cat ${env}" || true; return 1; }
        sleep 2
    }
    resolves() { # <name> <expected: resolved or noname> <what>
        answer="$(vm "runuser -u ${PARENTAL_CHILD} -- python3 ${PROBES}/resolve.py $1" 2>&1)" || true
        echo "$3 ($1) for the child: ${answer}"
        [[ "${answer}" == "$2" ]]
    }
    if set_sites '{"blocked":["example.org"],"exceptions":["example.net"],"social":true}' '/example.org/'; then
        resolves example.org noname "A blocked site" || problem "a blocked site is not blocked"
        resolves www.tiktok.com noname "A social network" || problem "the social networks are not blocked"
        vm "grep -qF -- 'server=/example.net/' ${env}" \
            || problem "an exception to the family filter still goes through it"
        answer="$(vm "stat -c %a ${env}")" || answer=""
        [[ "${answer}" == 600 ]] || problem "the child's filter options are readable by others (${answer})"
        # (dnsmasq's SELinux domain reads only its own files in /run)
        answer="$(vm "stat -c %C ${env}")" || answer=""
        [[ "${answer}" == *:dnsmasq_var_run_t:* ]] || problem "dnsmasq cannot read the child's filter options (${answer})"
        # What the check-up reads: the service runs, the filter's rules are
        # in place, the boot menu is locked and the time used is saved
        answer="$(vm "cat /run/sterenn/parental-alive")" || answer=""
        [[ "${answer}" == *" 1 1 1" ]] || problem "the service does not tell the check-up that the filter works, the boot menu is locked and the time is saved (${answer})"
        vm "pgrep -a dnsmasq" | grep -qF example.org \
            && problem "the child's blocked sites are on dnsmasq's command line"
    fi
    if set_sites '{"allowed":["example.com"],"only_allowed":true}' 'address=/#/'; then
        resolves example.net noname "A site not allowed" || problem "a site not allowed answers with Only allowed sites"
        answer="$(vm "runuser -u ${PARENTAL_CHILD} -- python3 ${PROBES}/connect.py 192.0.2.1 443" 2>&1)" || true
        echo "An address of no allowed site, for the child: ${answer}"
        [[ "${answer}" == refused ]] || problem "an address of no allowed site is not refused (${answer})"
        if resolves example.com resolved "An allowed site"; then
            online=true
            vm "nft list set inet sterenn_parental allowed4_${child_uid}" | grep -q elements \
                || problem "the filter did not give the allowed site's addresses to nftables (dnsmasq nftset)"
            answer="$(vm "runuser -u ${PARENTAL_CHILD} -- python3 ${PROBES}/connect.py example.com 443" 2>&1)" || true
            echo "An allowed site, port 443, for the child: ${answer}"
            [[ "${answer}" == open ]] || problem "an allowed site cannot be reached with Only allowed sites (${answer})"
        else
            warning "Parental controls: the allowed site does not resolve (no internet?)"
        fi
        if wait_for 40 "grep -q example.net /var/lib/sterenn/parental-controls/${PARENTAL_CHILD}.refused"; then
            answer="$(vm "stat -c '%a %G' /var/lib/sterenn/parental-controls/${PARENTAL_CHILD}.refused")" || answer=""
            [[ "${answer}" == "640 wheel" ]] || problem "the sites refused to the child are readable by others (${answer})"
            # The names asked, which tell the child a site was refused
            answer="$(vm "stat -c %a /run/sterenn/parental-dns/${child_uid}.log")" || answer=""
            [[ "${answer}" == *0 ]] || problem "the names the child's account asks are readable by others (${answer})"
        else
            problem "the sites refused with Only allowed sites are not kept for the parents"
            vm "ls -l /run/sterenn/parental-dns; tail -n 5 /run/sterenn/parental-dns/${child_uid}.log" || true
        fi
        # While a request of the child is being written, the service goes on
        # with its rules, and another request ends with an error
        local lock="/run/sterenn/parental-requests-${PARENTAL_CHILD}.lock"
        if vm "systemd-run --quiet --collect --property=UMask=0077 --unit=sterenn-test-lock flock ${lock} sleep 300" \
            && wait_for 10 "! flock --nonblock ${lock} true"; then
            resolves example.edu noname "A site not allowed" || problem "a site not allowed answers with Only allowed sites"
            wait_for 40 "grep -q example.edu /var/lib/sterenn/parental-controls/${PARENTAL_CHILD}.refused \
                && grep -q example.edu /var/lib/sterenn/parental-controls/${PARENTAL_CHILD}.blocked" \
                || problem "the filter does not keep a refused site while a request is written"
            answer="$(vm "timeout 30 /usr/libexec/sterenn-parental-daemon ask ${PARENTAL_CHILD} site example.edu \
                >/dev/null 2>&1; echo \$?")" || answer=""
            [[ "${answer}" == 1 ]] || problem "a request does not end while another is being written (exit ${answer})"
        else
            problem "the lock of the child's requests could not be held"
        fi
        vm "systemctl stop sterenn-test-lock.service" || true
        # A parent's answer to the child's request (Ask a parent): for today,
        # the site joins the allowed ones until midnight. "undo" takes back a
        # refusal just given, and nothing else. On the child's screen
        # ("here"), only "today" is taken.
        answer="$(vm "/usr/libexec/sterenn-parental-daemon answer ${PARENTAL_CHILD} site example.net always here \
            >/dev/null 2>&1; echo \$?")" || answer=""
        [[ "${answer}" == 1 ]] || problem "an answer for good was taken from the child's screen (exit ${answer})"
        if vm "/usr/libexec/sterenn-parental-helper answer ${PARENTAL_CHILD} site example.net today" >/dev/null; then
            if wait_for 40 "grep -qF -- '/example.net/' ${env}"; then
                sleep 2
                if ! resolves example.net resolved "A site allowed today"; then
                    if [[ "${online}" == true ]]; then
                        problem "a site a parent allowed for today does not answer for the child"
                    else
                        warning "Parental controls: the site allowed today does not resolve (no internet?)"
                    fi
                fi
            else
                problem "a site a parent allowed for today did not reach the child's filter"
                vm "cat ${env}" || true
            fi
            { vm "/usr/libexec/sterenn-parental-helper answer ${PARENTAL_CHILD} site example.net no" >/dev/null \
                && vm "/usr/libexec/sterenn-parental-helper answer ${PARENTAL_CHILD} site example.net undo" >/dev/null; } \
                || problem "a parent could not undo a refusal"
            answer="$(vm "/usr/libexec/sterenn-parental-helper answer ${PARENTAL_CHILD} site example.net undo \
                >/dev/null 2>&1; echo \$?")" || answer=""
            [[ "${answer}" == 1 ]] || problem "undo with no refusal to take back did not say so (exit ${answer})"
        else
            problem "a parent's answer for today was refused"
        fi
        # The answers gone, the day's site leaves the filter at the daemon's
        # next round
        vm "rm -f /var/lib/sterenn/parental-controls/${PARENTAL_CHILD}.requests" || true
        wait_for 40 "! grep -qF -- '/example.net/' ${env}" \
            || problem "a site allowed for today stayed in the child's filter once the answers were gone"
    fi
    # (-q: nothing refused prints nothing, not "-- No entries --")
    local denial
    while IFS= read -r denial; do
        warning "Parental controls: SELinux: ${denial}"
    done < <(vm "journalctl -b -q --no-pager -g 'avc: +denied.*dnsmasq'" | tail -n 5)
    # The rules of the other checks again
    vm "printf '%s\n' '${rules}' | /usr/libexec/sterenn-parental-helper set ${PARENTAL_CHILD}" \
        || problem "sterenn-parental-helper set failed"
    wait_for 40 "! grep -q 'address=/#/' ${env}" \
        || problem "the child's filter kept Only allowed sites"
}

# The Family folder (family_folder.rs): root's, in its group and setgid. A
# file an adult adds there, even one it keeps to itself (umask 077), is
# opened to the family by the adult's session. A child changes it, and only
# reads it once a parent turned "Family folder" off. Uses parental_checks's
# rules and problem.
family_folder_checks() {
    local folder=/var/home/Family file answer
    local in_group="id -nG ${PARENTAL_CHILD} | tr ' ' '\n' | grep -qx sterenn-family"
    file="${folder}/shopping-list.txt"
    answer="$(vm "stat -c '%U %G %a' ${folder}")" || answer=""
    [[ "${answer}" == "root sterenn-family 2775" ]] \
        || problem "the Family folder is ${answer:-missing}: not root's, in its group and setgid"
    wait_for 20 "${in_group}" || problem "a new child account is not in the Family folder's group"
    # The test user logged in a moment after its account was made: its
    # session had the group by then, and looks after its files in the folder
    vm "pgrep -u ${DEMO_USER} -f '^/usr/libexec/sterenn-family-folder session'" >/dev/null || {
        problem "the test user's session does not keep its files of the Family folder writable"
        vm "id ${DEMO_USER}; journalctl -b --no-pager -o short-precise -u sterenn-family-folder.service \
                | grep -v ' audit' | tail -n 20; journalctl -b --no-pager -o short-precise \
                _UID=\$(id -u ${DEMO_USER}) -g sterenn-family-folder | tail -n 6" || true
    }
    vm "runuser -u ${DEMO_USER} -- sh -c 'umask 077; echo milk > ${file}'" \
        || problem "an adult cannot add a file to the Family folder"
    wait_for 15 "[ \"\$(stat -c '%G %a' ${file})\" = 'sterenn-family 664' ]" \
        || problem "a file added to the Family folder stays closed to the family ($(vm "stat -c '%G %a' ${file}" 2>&1))"
    vm "runuser -u ${PARENTAL_CHILD} -- sh -c 'echo bread >> ${file}'" \
        || problem "a child cannot change a file of the Family folder"
    vm "printf '%s\n' '${rules%\}},\"family_folder\":false}' | /usr/libexec/sterenn-parental-helper set ${PARENTAL_CHILD}" \
        || problem "sterenn-parental-helper set failed for the Family folder"
    wait_for 20 "! ${in_group}" || problem "a child with the Family folder off stays in its group"
    answer="$(vm "runuser -u ${PARENTAL_CHILD} -- cat ${file}" 2>&1 | tr '\n' ' ')" || true
    [[ "${answer}" == "milk bread " ]] \
        || problem "a child with the Family folder off cannot open its files (${answer})"
    vm "runuser -u ${PARENTAL_CHILD} -- sh -c 'echo sweets >> ${file}'" 2>/dev/null \
        && problem "a child with the Family folder off still changes its files"
    vm "rm -f ${file}; printf '%s\n' '${rules}' | /usr/libexec/sterenn-parental-helper set ${PARENTAL_CHILD}" \
        || problem "sterenn-parental-helper set failed"
}

# The folder of Downloads' video tool, shared by every account, is closed
# to a child until a parent turns on "Save videos from web pages", then
# opens to them within a tick of the service (parental_video_tool.rs).
# Uses parental_checks's rules and problem.
video_tool_checks() {
    local folder=/var/lib/sterenn-video-tool answer
    local reads="runuser -u ${PARENTAL_CHILD} -- ls ${folder} >/dev/null 2>&1"
    vm "runuser -u ${DEMO_USER} -- ls ${folder} >/dev/null 2>&1" \
        || problem "an adult cannot open the video tool's folder"
    wait_for 40 "! ${reads}" || {
        problem "a child not allowed to save videos opens the video tool's folder"
        vm "getfacl -p ${folder}; journalctl -b -q --no-pager -o cat -u sterenn-parental-controls.service -g 'video tool'" || true
    }
    vm "printf '%s\n' '${rules%\}},\"videos\":true}' | /usr/libexec/sterenn-parental-helper set ${PARENTAL_CHILD}" \
        || problem "sterenn-parental-helper set failed for the videos"
    wait_for 40 "${reads}" || problem "a child allowed to save videos cannot open the video tool's folder"
    answer="$(vm "stat -c '%U %a' ${folder}")" || answer=""
    [[ "${answer}" == "sterenn-video-tool 755" ]] || problem "the video tool's folder is ${answer:-missing}"
    vm "printf '%s\n' '${rules}' | /usr/libexec/sterenn-parental-helper set ${PARENTAL_CHILD}" \
        || problem "sterenn-parental-helper set failed"
}

# A child's torrents (downloads_torrent_gate.rs, parental_torrents.rs): its
# torrent service may start only once a parent allowed torrents and
# Downloads, never with Only allowed sites, and the parental service stops
# it as soon as that right goes. Uses parental_checks's rules and problem.
torrent_rule_checks() {
    local uid unit allowed with
    uid="$(vm "id -u ${PARENTAL_CHILD}")" || { problem "no uid for ${PARENTAL_CHILD}"; return; }
    unit="sterenn-torrent@${uid}.service"
    allowed="/usr/libexec/sterenn-torrent-gate --allowed ${uid}"
    with="jq -c '.apps.allowed += [\"io.github.sterenn_os.Downloads\"] | .torrents = true'"
    vm "${allowed}" && problem "a child not allowed torrents may start the torrent service"
    vm "printf '%s\n' '${rules%\}},\"torrents\":true}' | /usr/libexec/sterenn-parental-helper set ${PARENTAL_CHILD}" \
        || problem "sterenn-parental-helper set failed for the torrents"
    vm "${allowed}" && problem "a child allowed torrents but not Downloads may start the torrent service"
    vm "printf '%s\n' '${rules}' | ${with} | jq -c '.sites.only_allowed = true' \
            | /usr/libexec/sterenn-parental-helper set ${PARENTAL_CHILD}" \
        || problem "sterenn-parental-helper set failed for the torrents with only allowed sites"
    vm "${allowed}" && problem "a child with only allowed sites may start the torrent service"
    vm "printf '%s\n' '${rules}' | ${with} | /usr/libexec/sterenn-parental-helper set ${PARENTAL_CHILD}" \
        || problem "sterenn-parental-helper set failed for the torrents and Downloads"
    vm "${allowed}" || problem "a child allowed torrents and Downloads may not start the torrent service"
    # Started as the gate would (the child has no session here), then the
    # right goes
    if vm "systemctl start user@${uid}.service && systemctl start ${unit} && systemctl is-active --quiet ${unit}"; then
        vm "printf '%s\n' '${rules}' | /usr/libexec/sterenn-parental-helper set ${PARENTAL_CHILD}" \
            || problem "sterenn-parental-helper set failed"
        wait_for 40 "! systemctl is-active --quiet ${unit}" \
            || problem "a child's torrent service goes on once torrents are no longer allowed"
    else
        problem "the torrent service did not start for a child allowed torrents"
        vm "journalctl -b -q --no-pager -o cat -u ${unit} | tail -n 10" || true
    fi
    vm "systemctl stop ${unit} user@${uid}.service; printf '%s\n' '${rules}' \
        | /usr/libexec/sterenn-parental-helper set ${PARENTAL_CHILD}" || problem "sterenn-parental-helper set failed"
}

# panel_report <screenshot> <name>: what the panel showed when the time left
# was not found in it, for the logs: the most orange pixel near the top, the
# panel's colors along its middle line, the screen and the school one in
# 120 px squares (windows are darker than the wallpaper), what runs in the
# session, the COSMIC settings changed lately and the screen's mode. The
# screenshot is kept as <name>-missed.
panel_report() {
    cp "$1" "${SHOTS}/$2-missed.${1##*.}" 2>/dev/null || true
    python3 -I - "$1" "${SHOTS}/09-parental-school.png" <<'EOF_PANEL_REPORT' || true
import os
import sys
from PIL import Image

image = Image.open(sys.argv[1]).convert("RGB")
best = max(((r - b, x, y, (r, g, b)) for x in range(image.width) for y in range(0, 48, 2)
            for r, g, b in [image.getpixel((x, y))]), default=None)
print(f"Most orange near the top: {best[3]} at {best[1]},{best[2]}")
line = []
for x in range(448, 1472, 32):
    box = image.crop((x, 12, x + 32, 36)).resize((1, 1), Image.Resampling.BOX).getpixel((0, 0))
    line.append("%02x%02x%02x" % box)
print("Panel from x 448, 32 px a step:", " ".join(line))
for path in sys.argv[1:]:
    if not os.path.exists(path):
        continue
    shot = Image.open(path).convert("RGB")
    print(f"{os.path.basename(path)} in 120 px squares:")
    for y in range(0, shot.height, 120):
        print(" ", " ".join("%02x%02x%02x" % shot.crop((x, y, x + 120, y + 120)).resize(
            (1, 1), Image.Resampling.BOX).getpixel((0, 0)) for x in range(0, shot.width, 120)))
EOF_PANEL_REPORT
    vm "ps -u ${DEMO_USER} -o pid=,etimes=,args=" | cut -c1-150 || true
    vm "find ~${DEMO_USER}/.config/cosmic -type f -mmin -20 -printf '%TT %p: ' -exec head -c 120 {} \\; -printf '\\n'; \
        head -n 3 ~${DEMO_USER}/.config/cosmic/com.system76.CosmicPanel.*/v1/autohide \
            ~${DEMO_USER}/.config/cosmic/com.system76.CosmicComp/v1/autotile* 2>&1" | cut -c1-200 || true
    vm "runuser -u ${DEMO_USER} -- env ${DEMO_ENV} cosmic-randr list --kdl" 2>/dev/null \
        | grep -E 'current|scale|position' | head -n 4 || true
}

# The time left in the test user's panel, open as a child opens it: a click
# on its disc, then another to close it. Part of parental_checks. A missing
# screenshot is a warning.
time_left_shot() { # [screenshot name]
    local shot x try name="${1:-09-parental-time-left}"
    for try in 1 2; do
        pointer 960 0
        sleep 1
        screenshot panel
        for shot in "${OUT}/panel.png" "${OUT}/panel.ppm"; do
            [[ -s "${shot}" ]] && break
        done
        x="$(time_left_x "${shot}")" || x=""
        [[ -n "${x}" ]] && break
        (( try == 2 )) && panel_report "${shot}" "${name}"
        rm -f "${OUT}/panel.png" "${OUT}/panel.ppm"
        sleep 5
    done
    rm -f "${OUT}/panel.png" "${OUT}/panel.ppm"
    if [[ -z "${x}" ]]; then
        warn "the time left was not found in the panel"
        return 0
    fi
    pointer "${x}" 24 click
    sleep 3
    park_pointer
    sleep 1
    screenshot "${SHOTS}/${name}"
    pointer "${x}" 24 click
    sleep 1
    park_pointer
    sleep 2
}

# Only a warning (Rules::warn_only): the session stays open past the limit,
# and the time over it is counted for the parent's history. Part of
# parental_checks (the test user is a child with more time given): its
# screenshot is the website's, so it comes before the window size checks.
time_over_checks() {
    vm "echo '{\"limit\":{\"enabled\":true,\"weekdays\":10,\"weekend\":10,\"warn_only\":true},\"bedtime\":{\"enabled\":false,\"start\":0,\"end\":0},\"web_filter\":false}' \
        | /usr/libexec/sterenn-parental-helper set ${DEMO_USER}" \
        || { problem "sterenn-parental-helper set failed for only a warning"; return; }
    set_used 1600
    if ! wait_for 45 "journalctl -b --no-pager -u sterenn-parental-controls.service \
            -g '${DEMO_USER}: screen time used up, the session stays open'"; then
        problem "the service did not keep the session open with only a warning"
        vm '/usr/libexec/sterenn-parental-daemon status' || true
        return
    fi
    wait_for 40 "jq -e '.today.over > 0' /var/lib/sterenn/parental-controls/${DEMO_USER}.json" \
        || problem "the time past the limit is not counted with only a warning"
    vm "pgrep -u ${DEMO_USER} -x cosmic-panel" >/dev/null \
        || problem "the session was closed although the rules only warn"
    # As the website shows it: 2 h a day, 25 min over (with the more time
    # given before)
    vm "echo '{\"limit\":{\"enabled\":true,\"weekdays\":120,\"weekend\":120,\"warn_only\":true},\"bedtime\":{\"enabled\":false,\"start\":0,\"end\":0},\"web_filter\":false}' \
        | /usr/libexec/sterenn-parental-helper set ${DEMO_USER}" \
        || problem "sterenn-parental-helper set failed for a usual day with only a warning"
    local allowed
    allowed="$(vm '/usr/libexec/sterenn-parental-daemon status' 2>/dev/null \
        | sed -n "s/^${DEMO_USER}: .*allowed \([0-9]*\)s.*/\1/p")" || allowed=""
    if [[ -n "${allowed}" ]]; then
        set_used $((allowed + 1500))
        # (the applet reads it every 10 s)
        sleep 12
        time_left_shot 09-parental-time-over
    else
        warn "the time allowed was not found for the screenshot of the time over"
    fi
    # Back under the limit (a rule that closes the session comes next): the
    # warning goes
    set_used 2700
    wait_for 30 "! pgrep -u ${DEMO_USER} -f -- '^/usr/libexec/sterenn-notify .*--icon ${PARENTAL_ICON}'" \
        || problem "the warning of the time over stays on screen once the time is back under the limit"
}

# The child's tour (tour_child.rs), with the test user as a child on screen:
# three pages, where Enter turns the page and closes the last one (the
# adults' tour has five). Part of parental_checks (problem).
child_tour_checks() {
    local page
    demo_start /usr/libexec/sterenn-tour || { problem "could not open the tour as a child"; return; }
    sleep 10
    for page in 1 2 3; do
        screenshot "${SHOTS}/09-parental-tour-${page}"
        vm "pgrep -u ${DEMO_USER} -f sterenn-tour\$" >/dev/null \
            || { problem "the child's tour closed before its page ${page}"; return; }
        monitor "sendkey ret"
        sleep 3
    done
    if ! wait_for 10 "! pgrep -u ${DEMO_USER} -f sterenn-tour\$"; then
        problem "the tour of a child's account has more than three pages"
        vm "pkill -u ${DEMO_USER} -f sterenn-tour\$" || true
    fi
}

# Explorer's missions, as the child, with its first three stars lit (the
# child's own file, missions_progress.rs), then the file as it was. A
# missing screenshot is a warning.
missions_shot() {
    local file="/home/${DEMO_USER}/.local/state/sterenn/missions.json" now
    in_image /usr/libexec/sterenn-tour || return 0
    now="$(date +%s)"
    printf '{"v":1,"opened":true,"done":{"polaris-1":%d,"polaris-2":%d,"polaris-3":%d},"marks":{}}' \
            "$(( now - 90000 ))" "$(( now - 86000 ))" "$(( now - 3000 ))" \
        | vm "runuser -u ${DEMO_USER} -- sh -c 'mkdir -p ${file%/*} \
            && { test ! -e ${file} || mv ${file} ${file}.kept; } && cat > ${file}'" \
        || warn "could not light the missions' first stars"
    if demo_start /usr/libexec/sterenn-tour --missions; then
        sleep 10
        app_shown /usr/libexec/sterenn-tour
        screenshot "${SHOTS}/09-missions"
        close_app '^/usr/libexec/sterenn-tour --missions'
    else
        warn "could not open Explorer's missions"
    fi
    vm "runuser -u ${DEMO_USER} -- sh -c 'rm -f ${file} && { test ! -e ${file}.kept || mv ${file}.kept ${file}; }'" || true
}

# Parental controls, after the desktop tour (the test user's session is
# open, locked by the tour's last step): a child account created with the
# app's helper (rules, service, web filter, Family folder), screenshots of
# the app, then the test user itself as a child: the warning before its time
# is up, the time left in its panel, the more time window, more time given
# and its tour, then (parental_time_up_checks) its applications for school,
# its session closed when the time is up, and the login refused. Returns 1
# when a rule is not applied. A missing screenshot or an unreachable family
# filter is a warning.
parental_checks() {
    local parental_failed=0 rules state day json who code
    problem() { echo "::error::Parental controls: $*"; parental_failed=1; }
    # (3 h on Wednesday and at the weekend, bedtime later on Friday and
    # Saturday: the child's page shows a time for each day)
    rules='{"limit":{"enabled":true,"weekdays":120,"weekend":180,"days":[120,120,180,120,120,180,180]},"bedtime":{"enabled":true,"start":1230,"start_weekend":1290,"end":420},"web_filter":true,"apps":{"enabled":true,"allowed":["org.mozilla.firefox","org.mozilla.thunderbird","'"${RATED_APP}"'"]}}'
    vm "printf '%s\n%s\n' ${DEMO_PASSWORD} '${rules}' \
            | /usr/libexec/sterenn-parental-helper add-child ${PARENTAL_CHILD} 'Léa' /usr/share/pixmaps/faces/rocket.png" \
        || { problem "sterenn-parental-helper could not create a child account"; return 1; }
    vm "id -nG ${PARENTAL_CHILD} | grep -qw wheel" && problem "the child account is an administrator"
    boot_menu_locked || problem "the boot menu is not locked, or /boot can be written (above)"
    # Its folder is its own: another account cannot open it (the guide says so)
    vm "home=\$(getent passwd ${PARENTAL_CHILD} | cut -d: -f6) \
            && [ \"\$(stat -c %a \"\${home}\")\" = 700 ] \
            && ! runuser -u ${DEMO_USER} -- ls \"\${home}\" >/dev/null 2>&1" \
        || problem "another account can open the child's folder"
    # The family backup's copies are none of a child's to open, a parent's
    # or the Family folder's (refused before any drive is looked for)
    for who in "${DEMO_USER}" family-folder; do
        code=0
        vm "PKEXEC_UID=\$(id -u ${PARENTAL_CHILD}) /usr/libexec/sterenn-backup open ${who} 0123abcd" \
            >/dev/null 2>&1 || code=$?
        [[ "${code}" == 31 ]] || problem "the child opened the backup's copies of ${who} (${code})"
    done
    # A game from Flathub, allowed to Léa: her list of applications shows the
    # age it declares (screenshot below). It downloads during the checks
    vm "rm -f /var/tmp/rated-app.done; setsid -f sh -c 'timeout 900 flatpak install --system \
            --noninteractive -y flathub ${RATED_APP} >/var/tmp/rated-app.log 2>&1; \
            touch /var/tmp/rated-app.done' </dev/null >/dev/null 2>&1" \
        || warn "could not start installing ${RATED_APP}"
    # Its avatar, one of the system's own, is copied where the login screen
    # reads it (sterenn-login-pictures.path)
    if ! wait_for 15 "cmp -s /usr/share/pixmaps/faces/rocket.png /var/lib/AccountsService/icons/${PARENTAL_CHILD}"; then
        problem "the child's avatar is not where the login screen reads it"
        vm "grep -H '^Icon=' /var/lib/AccountsService/users/*; ls -l /var/lib/AccountsService/icons; \
            systemctl status --no-pager -n 5 sterenn-login-pictures.path sterenn-login-pictures.service; \
            journalctl -b --no-pager -u accounts-daemon.service -n 15" || true
    fi
    wait_for 30 'systemctl is-active sterenn-parental-controls.service' \
        || problem "sterenn-parental-controls.service did not start"
    # It tells systemd that it turns, every 15 s (parental_alive.rs)
    wait_for 40 'told="$(systemctl show -P WatchdogTimestampMonotonic sterenn-parental-controls.service)"; \
        started="$(systemctl show -P ExecMainStartTimestampMonotonic sterenn-parental-controls.service)"; \
        ((told > started + 5000000))' \
        || problem "sterenn-parental-controls.service does not tell systemd that it runs"
    # A week of screen time for the chart, and the apps used (half Firefox,
    # a fifth Pinta, a tenth Files)
    apps() {
        echo '"apps":{"org.mozilla.firefox":'$(( $1 / 2 ))',"com.github.PintaProject.Pinta":'$(( $1 / 5 ))',"com.system76.CosmicFiles":'$(( $1 / 10 ))'}'
    }
    json='{"today":{"date":"'"$(vm 'date +%F')"'","weekday":'"$(vm 'date +%u')"',"seconds":4800},"history":['
    for day in 6 5 4 3 2 1; do
        json+='{"date":"'"$(vm "date -d -${day}day +%F")"'","weekday":'"$(vm "date -d -${day}day +%u")"',"seconds":'$(( (day * 1931) % 7200 + 1500 ))','"$(apps $(( (day * 1931) % 7200 + 1500 )))"'}'
        (( day > 1 )) && json+=','
    done
    json+=']}'
    vm "echo '${json}' > /var/lib/sterenn/parental-controls/${PARENTAL_CHILD}.json"
    # Two weeks before it in the history (one file a month, as the service
    # keeps it), with the hours too: the History tab's last week, whatever
    # the day of the build (screenshot below)
    local history="/var/lib/sterenn/parental-controls/${PARENTAL_CHILD}.history"
    local -A months=()
    local date weekday seconds hours hour month
    while read -r day date weekday; do
        seconds=$(( (day * 1931) % 7200 + 1500 ))
        hours=""
        for hour in $(seq 0 23); do
            case "${hour}" in
                16) hours+="$(( seconds * 3 / 10 ))" ;;
                17) hours+="$(( seconds * 4 / 10 ))" ;;
                18) hours+="$(( seconds - seconds * 3 / 10 - seconds * 4 / 10 ))" ;;
                *) hours+="0" ;;
            esac
            (( hour < 23 )) && hours+=','
        done
        month="${date:0:7}"
        months[${month}]+="${months[${month}]:+,}"'{"date":"'"${date}"'","weekday":'"${weekday}"',"seconds":'"${seconds}"','"$(apps "${seconds}")"',"hours":['"${hours}"']}'
    done < <(vm 'for d in $(seq 7 20); do echo "$d $(date -d -${d}day "+%F %u")"; done')
    vm "install -d -m 0755 ${history}"
    for month in "${!months[@]}"; do
        vm "echo '[${months[${month}]}]' > ${history}/${month}.json"
    done

    # Web filter: the child's DNS queries go to its own filter
    local child_uid
    child_uid="$(vm "id -u ${PARENTAL_CHILD}")" || child_uid=""
    wait_for 30 'nft list table inet sterenn_parental' \
        || problem "no nftables rules for the web filter"
    wait_for 30 "systemctl is-active sterenn-family-dns@${child_uid}.service" \
        || problem "sterenn-family-dns@${child_uid}.service did not start"
    # The probes below are Python scripts of the system (root's, outside the
    # child's folders): the child may run those, not its own (Applications
    # validated by a parent, below)
    vm "install -d -m 0755 ${PROBES} && cat > ${PROBES}/resolve.py" <<'PROBE'
import socket
import sys
try:
    socket.getaddrinfo(sys.argv[1], 443)
    print("resolved")
except socket.gaierror as error:
    print("noname" if error.errno == socket.EAI_NONAME else error)
PROBE
    vm "cat > ${PROBES}/connect.py" <<'PROBE'
import socket
import sys
s = socket.socket()
s.settimeout(10)
try:
    s.connect((sys.argv[1], int(sys.argv[2])))
    print("open")
except ConnectionRefusedError:
    print("refused")
except OSError as error:
    print(error)
PROBE
    # The filter answers this name itself (Firefox's DNS-over-HTTPS canary):
    # "no such name" for the child shows that its queries reach the filter,
    # without needing the family DNS servers on the internet
    local child_answer root_answer canary
    canary="$(vm "runuser -u ${PARENTAL_CHILD} -- python3 ${PROBES}/resolve.py use-application-dns.net" 2>&1)" || true
    [[ -n "${canary}" ]] || problem "a Python script of the system does not run on the child's account"
    echo "DNS-over-HTTPS canary for the child: ${canary}"
    [[ "${canary}" == noname ]] \
        || problem "the child's DNS queries do not reach the family filter (${canary})"
    child_answer="$(vm "runuser -u ${PARENTAL_CHILD} -- getent ahostsv4 example.com" 2>&1 | head -n 1)" || true
    if [[ -z "${child_answer}" ]]; then
        warning "Parental controls: the child account resolves nothing (family filter unreachable?)"
    else
        child_answer="$(vm "runuser -u ${PARENTAL_CHILD} -- getent ahostsv4 pornhub.com" 2>&1 | head -n 1)" || true
        root_answer="$(vm 'getent ahostsv4 pornhub.com' 2>&1 | head -n 1)" || true
        echo "Adult site for the child: ${child_answer:-none}, for root: ${root_answer:-none}"
        [[ "${child_answer}" != "${root_answer}" ]] \
            || problem "the web filter does not change what the child account resolves"
        # The other kinds of sites the guide says it blocks: those partly
        # for adults, and those that get around filters
        local site
        for site in www.reddit.com nordvpn.com; do
            child_answer="$(vm "runuser -u ${PARENTAL_CHILD} -- getent ahostsv4 ${site}" 2>&1 | head -n 1)" || true
            root_answer="$(vm "getent ahostsv4 ${site}" 2>&1 | head -n 1)" || true
            echo "${site} for the child: ${child_answer:-none}, for root: ${root_answer:-none}"
            [[ -z "${root_answer}" || "${child_answer}" != "${root_answer}" ]] \
                || warning "Parental controls: the family filter lets ${site} through, the guide says it does not"
        done
        echo "Google for the child: $(vm "runuser -u ${PARENTAL_CHILD} -- getent ahostsv4 www.google.com" 2>&1 | head -n 1)"
    fi

    # Apps validated by a parent: a program the child downloaded or
    # copied is stopped at once
    vm "install -o ${PARENTAL_CHILD} -m 0755 /usr/bin/sleep /home/${PARENTAL_CHILD}/game \
        && runuser -u ${PARENTAL_CHILD} -- setsid -f /home/${PARENTAL_CHILD}/game 300 >/dev/null 2>&1 </dev/null" \
        || problem "could not start a program as the child"
    sleep 6
    if vm "pgrep -u ${PARENTAL_CHILD} -x game" >/dev/null; then
        problem "a downloaded program still runs on the child's account"
        vm "pkill -u ${PARENTAL_CHILD} -x game" || true
    fi
    vm "journalctl -b --no-pager -u sterenn-parental-controls.service -g 'stopped .*home/${PARENTAL_CHILD}/game'" >/dev/null \
        || warning "Parental controls: the service did not log the downloaded program it stopped"
    # ... and so are its scripts, code it types, a program it starts through
    # the system's loader, and a program file of its own outside its folders
    # (as a container's programs are: /usr/bin/... in the container), each as
    # it starts
    vm "printf '#!/usr/bin/bash\nsleep 300\n' > /home/${PARENTAL_CHILD}/game.sh \
        && printf 'import time\ntime.sleep(300)\n' > /home/${PARENTAL_CHILD}/game.py \
        && printf 'BEGIN { while (1); }\n' > /home/${PARENTAL_CHILD}/game.awk \
        && chown ${PARENTAL_CHILD}: /home/${PARENTAL_CHILD}/game.{sh,py,awk} \
        && chmod 0755 /home/${PARENTAL_CHILD}/game.sh \
        && install -o ${PARENTAL_CHILD} -m 0755 /usr/bin/sleep ${PROBES}/nap" \
        || problem "could not write the child's scripts"
    local loader
    loader="$(vm 'ls /lib64/ld-linux-*.so.* /lib/ld-linux-*.so.* 2>/dev/null | head -n 1')" || loader=""
    stopped() { # <what> <pgrep -f pattern> <command, run as the child>
        vm "runuser -u ${PARENTAL_CHILD} -- setsid -f $3 >/dev/null 2>&1 </dev/null" \
            || { problem "could not start $1 as the child"; return; }
        sleep 3
        if vm "pgrep -u ${PARENTAL_CHILD} -f -- '$2'" >/dev/null; then
            problem "$1 still runs on the child's account"
            vm "pkill -KILL -u ${PARENTAL_CHILD} -f -- '$2'" || true
        fi
    }
    stopped "a shell script of the child" 'game\.sh' "/home/${PARENTAL_CHILD}/game.sh"
    stopped "a Python script of the child" 'game\.py' "python3 /home/${PARENTAL_CHILD}/game.py"
    stopped "a script of the child given to Python to read" 'dev/stdin' \
        "sh -c 'python3 /dev/stdin < /home/${PARENTAL_CHILD}/game.py'"
    stopped "an awk script of the child" 'game\.awk' "awk -f /home/${PARENTAL_CHILD}/game.awk"
    stopped "Python code the child typed" 'time\.sleep' "python3 -c 'import time; time.sleep(300)'"
    stopped "a program the child owns, outside its folders" 'nap 300' "${PROBES}/nap 300"
    if [[ -n "${loader}" ]]; then
        stopped "a downloaded program started through the loader" 'game 301' "${loader} /home/${PARENTAL_CHILD}/game 301"
    else
        problem "no dynamic loader found in /lib64 or /lib"
    fi
    vm "journalctl -b --no-pager -u sterenn-parental-controls.service -g 'stopped .*, at its start\\)'" >/dev/null \
        || problem "the service stopped nothing as it started (the kernel's exec events)"
    vm "journalctl -b --no-pager -u sterenn-parental-controls.service -g 'stopped '" | tail -n 8 || true
    vm "rm -f /home/${PARENTAL_CHILD}/game.{sh,py,awk} ${PROBES}/nap" || true
    # It tells the child what it stopped through runuser (parental_watch.rs),
    # which must still work within the service's limits (its [Service] lines)
    vm "mapfile -t limits < <(sed -n '/^\\[Service\\]/,/^\\[/p' /usr/lib/systemd/system/sterenn-parental-controls.service \
            | grep -E '^[A-Z][A-Za-z]*=' | grep -vE '^(ExecStart|Restart|RestartSec|WatchdogSec)=') \
        && systemd-run --quiet --wait --pipe --collect \"\${limits[@]/#/--property=}\" \
            timeout 5 runuser -u ${PARENTAL_CHILD} -- env LANG=C true" \
        || problem "runuser fails within the service's limits: a child would not be told what it stopped"

    # What would go around the filter is refused to the child: DNS to another
    # server, DNS over HTTPS to a public resolver, a VPN port, and
    # systemd-resolved's D-Bus lookups. A refusal answers at once (nftables
    # reject), unlike a network that is down.
    local probe target host port
    for target in "8.8.8.8 53 DNS to another server" "1.1.1.1 443 DNS over HTTPS" "9.9.9.9 1194 OpenVPN"; do
        read -r host port _ <<<"${target}"
        probe="$(vm "runuser -u ${PARENTAL_CHILD} -- python3 ${PROBES}/connect.py ${host} ${port}" 2>&1)" || true
        echo "${target#* * } for the child: ${probe}"
        [[ "${probe}" == refused ]] || problem "${target#* * } is not refused to the child (${probe})"
    done
    vm "id -nG ${PARENTAL_CHILD}" | grep -qw sterenn-children \
        || problem "the child account is not in the sterenn-children group"
    probe="$(vm "runuser -u ${PARENTAL_CHILD} -- busctl call org.freedesktop.resolve1 /org/freedesktop/resolve1 \
        org.freedesktop.resolve1.Manager ResolveHostname isit 0 example.com 0 0" 2>&1)" && probe="answered: ${probe}"
    echo "systemd-resolved over D-Bus for the child: ${probe}"
    grep -qi 'access denied' <<<"${probe}" \
        || problem "systemd-resolved answers the child over D-Bus (${probe})"
    if vm "journalctl -b --no-pager -u polkit -g 'sterenn-parental'" | grep -qi error; then
        problem "polkit could not load 10-sterenn-parental.rules"
    fi
    sites_checks
    family_folder_checks
    video_tool_checks
    torrent_rule_checks

    vm "loginctl show-user ${DEMO_USER} -p Sessions --value | xargs -n1 loginctl show-session -p Type --value | grep -qx wayland" \
        || problem "no session says it is a desktop: time would count behind the lock screen"

    # Unlock the test user's session (locked by the tour)
    vm 'loginctl unlock-sessions' || true
    sleep 5
    if vm "loginctl show-user ${DEMO_USER} -p Sessions --value | xargs -n1 loginctl show-session -p LockedHint --value | grep -qx yes"; then
        type_text "${DEMO_PASSWORD}"
        monitor "sendkey ret"
        sleep 8
    fi

    # The Family folder in Files, with what a family keeps there. Files'
    # sidebar shows it once the computer has two accounts: from the next
    # login, or here when the session's service starts again
    local family=/var/home/Family
    vm "runuser -u ${DEMO_USER} -- env ${DEMO_ENV} \
            systemctl --user restart sterenn-family-folder-session.service" \
        || problem "could not start the Family folder's service of the session again"
    wait_for 20 "grep -qF '${family}' /home/${DEMO_USER}/.config/cosmic/com.system76.CosmicFiles/v1/favorites" \
        || problem "Files' sidebar does not show the Family folder once the computer has two accounts"
    if vm "runuser -u ${DEMO_USER} -- sh -c 'mkdir -p ${family}/Holidays ${family}/Recipes \
                && echo milk > \"${family}/Shopping list.txt\"'" \
        && vm "runuser -u ${DEMO_USER} -- env ${DEMO_ENV} \
                setsid -f cosmic-files ${family} >/dev/null 2>&1 </dev/null"; then
        sleep 10
        screenshot "${SHOTS}/09-family-folder"
        close_app '^(/usr/bin/)?cosmic-files( |$)'
    else
        warn "could not show the Family folder in Files"
    fi
    vm "rm -rf ${family}/Holidays ${family}/Recipes \"${family}/Shopping list.txt\"" || true

    # The family board, with a note the child left for the test user: a
    # note is a file of its author in the box of the one it is for
    # (family_board.rs). The board shows it, then it is read
    local note
    note="/var/lib/sterenn/board/${DEMO_USER}/$(vm "od -An -tx1 -N16 /dev/urandom | tr -d ' \n'").note"
    if in_image /usr/libexec/sterenn-tools && vm "test -d ${note%/*}" \
        && vm "runuser -u ${PARENTAL_CHILD} -- sh -c 'umask 022 && cat > ${note}'" <<'NOTE'
{"v": 1, "all": false, "text": "Can we look at the Moon tonight? Saturn is right next to it!"}
NOTE
    then
        # The session is on screen: its watch tells about the note, then
        # says so in the box of its author ("Received" on their board)
        note="${note##*/}"
        wait_for 30 "test -f /var/lib/sterenn/board/${PARENTAL_CHILD}/${note%.note}.seen" \
            || problem "the session did not tell about a note left on the family board"
        if window_open /usr/libexec/sterenn-tools --board; then
            app_shown /usr/libexec/sterenn-tools watched
            screenshot "${SHOTS}/09-family-board"
            close_app '^/usr/libexec/sterenn-tools --board'
        else
            warn "could not open the family board"
        fi
    else
        warn "could not leave a note on the family board"
    fi

    # The app: home, the child's page (its screen time, each day), its
    # applications and their list, its sites, its history (last week),
    # adding a child, "Who uses this computer?" (from the tour) and the
    # family check-up
    wait_for 600 'test -e /var/tmp/rated-app.done' || true
    if ! vm "flatpak info --system ${RATED_APP}" >/dev/null 2>&1; then
        warn "${RATED_APP} was not installed: no age in the list of applications"
        vm 'tail -n 5 /var/tmp/rated-app.log' || true
    fi
    # On a standard account, an adult's or a child's, the app opens locked
    # until a parent's password (parental_access.rs): a child's rules are
    # for the parents and that child only
    local entry rules_file="/var/lib/sterenn/parental-rules/${PARENTAL_CHILD}.json"
    vm "runuser -u ${DEMO_USER} -- test -r ${rules_file}" \
        && problem "a child's rules are readable by an adult who is not a parent"
    local rights
    rights="$(vm "stat -c '%a %U %G' ${rules_file}")" || rights=""
    [[ "${rights}" == "640 root wheel" ]] \
        || problem "a child's rules file is not root's, for the parents and that child to read (${rights})"
    if window_open /usr/libexec/sterenn-parental-controls; then
        screenshot "${SHOTS}/09-parental-locked"
        close_app '^/usr/libexec/sterenn-parental-controls$'
    else
        warn "could not open Parental controls"
    fi
    # The pages as a parent sees them: the test user is an administrator for
    # them (a process started from now on has the group), then no longer
    vm "usermod -aG wheel ${DEMO_USER}" || problem "could not make the test user an administrator"
    vm "runuser -u ${DEMO_USER} -- test -r ${rules_file}" \
        || problem "a parent cannot read a child's rules: the app would show no limits"
    for entry in "09-parental-controls|" "09-parental-controls-child|--user ${PARENTAL_CHILD}" \
        "09-parental-apps|--user ${PARENTAL_CHILD} --tab apps" \
        "09-parental-apps-list|--user ${PARENTAL_CHILD} --tab apps --apps" \
        "09-parental-internet|--user ${PARENTAL_CHILD} --tab internet" \
        "09-parental-history|--user ${PARENTAL_CHILD} --tab history" \
        "09-parental-add-child|--add" "09-parental-family|--family" \
        "09-parental-checkup|--checkup"; do
        # shellcheck disable=SC2086 # the arguments, one word each
        if window_open /usr/libexec/sterenn-parental-controls ${entry#*|}; then
            if [[ "${entry%%|*}" == 09-parental-add-child ]]; then
                # With the keyboard: the name field has it at first, Tab
                # goes to the password, Enter to the rules the account
                # starts with (Next). The guide's pictures of both steps
                # say what each must show (website/guide/shows.txt)
                monitor "sendkey shift-t"
                type_text om
                monitor "sendkey tab"
                type_text "${DEMO_PASSWORD}"
                sleep 1
                screenshot "${SHOTS}/09-parental-add-child"
                monitor "sendkey ret"
                sleep 3
                screenshot "${SHOTS}/09-parental-add-child-rules"
            else
                screenshot "${SHOTS}/${entry%%|*}"
            fi
            close_app '^/usr/libexec/sterenn-parental-controls( --user| --add| --family| --checkup|$)'
        else
            warn "could not open Parental controls"
        fi
    done
    # A child's request on the parents' home (parental_answer.rs). The
    # service takes it only for what it refused lately: a site, here
    local refused="/var/lib/sterenn/parental-controls/${PARENTAL_CHILD}"
    if vm "echo '[{\"kind\":\"site\",\"name\":\"scratch.mit.edu\",\"unix\":'\$(date +%s)'}]' > ${refused}.blocked \
            && /usr/libexec/sterenn-parental-daemon ask ${PARENTAL_CHILD} site scratch.mit.edu >/dev/null"; then
        # The sessions' agents wait on this folder (parental_news.rs)
        [[ "$(vm 'stat -c %a /run/sterenn/parental-news' 2>/dev/null)" == 755 ]] \
            || problem "the requests' news folder is missing, or the sessions cannot watch it"
        if window_open /usr/libexec/sterenn-parental-controls; then
            screenshot "${SHOTS}/09-parental-requests"
            close_app '^/usr/libexec/sterenn-parental-controls$'
        else
            warn "could not open Parental controls"
        fi
    else
        problem "the service did not take a child's request for a site it refused"
    fi
    vm "rm -f ${refused}.blocked ${refused}.requests" || true
    vm "gpasswd -d ${DEMO_USER} wheel >/dev/null" || problem "the test user is still an administrator"

    # What polkit answers the test user's session for installing an app from
    # the Store: an administrator's password, remembered a few minutes
    # (auth_admin_keep), until it becomes a child, below
    remembered() {
        local panel
        panel="$(vm "pgrep -u ${DEMO_USER} -x cosmic-panel | head -n 1")" || panel=""
        vm "pkcheck --action-id org.freedesktop.Flatpak.app-install --process ${panel}" 2>&1 || true
    }
    local before_child
    before_child="$(remembered)"
    echo "polkit for the test user, not a child: ${before_child}"

    # The time left in the panel (parental_panel.rs): COSMIC's panel starts
    # it in every session. In an adult's it only waits (one thread, no window)
    local applet="pgrep -u ${DEMO_USER} -f -- '^/usr/libexec/sterenn-parental-controls --panel' | head -n 1"
    local threads="ls /proc/\$(${applet})/task 2>/dev/null | wc -l"
    case "$(vm "${threads}")" in
        1) ;;
        0) problem "COSMIC's panel did not start the time left in the session" ;;
        *) problem "the time left does more than wait in an adult's session" ;;
    esac

    # The test user becomes a child with 10 minutes a day, 4 min 40 s left:
    # the agent of its session warns. From here on it is Tom, the family's
    # second child (the screenshots show one family: Alex, Léa and Tom)
    vm "usermod -c Tom ${DEMO_USER}" || warn "could not rename the test user Tom"
    account_picture "${DEMO_USER}" telescope
    # The time zone: a child's session asks a parent (polkit's answer for a
    # program of the graphical session, the panel). An adult's gets "yes",
    # or the session user's own password where polkit does not count the
    # session as active (auth_admin_keep): a child's is "auth_admin", from
    # 10-sterenn-parental.rules, in both cases
    local zone="pkcheck --action-id org.freedesktop.timedate1.set-timezone \
        --process \$(pgrep -u ${DEMO_USER} -x cosmic-panel | head -n 1)"
    local zone_answer
    zone_answer="$(vm "${zone}" 2>&1)" || true
    echo "time zone for the test user, not a child: ${zone_answer:-yes}"
    local power="pkcheck --action-id org.freedesktop.login1.power-off \
        --process \$(pgrep -u ${DEMO_USER} -x cosmic-panel | head -n 1)"
    local power_before=0
    vm "${power}" > /dev/null 2>&1 || power_before=1
    demo_rules() { # <more rules, each after a comma>
        vm "echo '{\"limit\":{\"enabled\":true,\"weekdays\":10,\"weekend\":10},\"bedtime\":{\"enabled\":false,\"start\":0,\"end\":0},\"web_filter\":false$1}' \
            | /usr/libexec/sterenn-parental-helper set ${DEMO_USER}"
    }
    demo_rules "" || problem "sterenn-parental-helper set failed"
    if wait_for 30 "id -nG ${DEMO_USER} | grep -qw sterenn-children"; then
        if zone_answer="$(vm "${zone}" 2>&1)"; then
            problem "a child can change the time zone without a parent"
        elif ! grep -q 'result=auth_admin$' <<<"${zone_answer}"; then
            problem "a child's time zone change does not ask a parent: ${zone_answer}"
        fi
        # ... but it powers off the computer it is at, as any account
        if ((power_before == 0)); then
            vm "${power}" > /dev/null 2>&1 \
                || problem "a child cannot power off the computer it is at"
        else
            echo "Powering off as a child: not tested, the session is not on screen for polkit"
        fi
    else
        problem "the test user did not join sterenn-children"
    fi
    # The session tells its account so, in a notification that stays until
    # it is closed (parental_told.rs): closed here, as by the person. Its
    # words are not in the list of processes, which every account can read
    local told="pgrep -u ${DEMO_USER} -f -- '^/usr/libexec/sterenn-notify .*--icon ${PARENTAL_ICON} --urgency normal'"
    if wait_for 40 "${told}"; then
        vm "pgrep -a -f -- 'Parental controls are on for'" 2>/dev/null | grep -v pgrep \
            && problem "the words of a notification are in the list of processes"
        sleep 3
        screenshot "${SHOTS}/09-parental-told"
        vm "for id in \$(seq 1 60); do runuser -u ${DEMO_USER} -- env ${DEMO_ENV} busctl --user call \
            org.freedesktop.Notifications /org/freedesktop/Notifications org.freedesktop.Notifications \
            CloseNotification u \$id; done" > /dev/null 2>&1 || true
        wait_for 10 "! ${told}" \
            || problem "the notification about the parental controls does not close"
    else
        problem "the account is not told that parental controls are on"
    fi
    # Linking a phone off (sterenn-phone-daemon): KDE Connect's daemon is
    # not started, even when asked for over D-Bus
    if demo_rules ',"phone":false'; then
        local running=0
        vm "pgrep -u ${DEMO_USER} -x kdeconnectd >/dev/null" && running=1
        [[ "$(vm "timeout 10 runuser -u ${DEMO_USER} -- /usr/libexec/sterenn-phone-daemon --activated; echo \$?" \
            2>/dev/null | tail -n 1)" == 0 ]] \
            || problem "KDE Connect started for a child whose phone linking is off"
        if ((!running)) && vm "pgrep -u ${DEMO_USER} -x kdeconnectd >/dev/null"; then
            problem "KDE Connect runs for a child whose phone linking is off"
        fi
        demo_rules "" || problem "sterenn-parental-helper set failed"
    else
        problem "sterenn-parental-helper set failed for linking a phone off"
    fi
    # A child's own Flatpak sources (installing without a parent): the
    # session's agent takes them away. The apps installed for the child alone
    # are listed for the parents by the service.
    local demo_home as_demo
    demo_home="$(vm "getent passwd ${DEMO_USER} | cut -d: -f6" 2>/dev/null)"
    as_demo="runuser -u ${DEMO_USER} -- env HOME=${demo_home}"
    # (flatpak adds the source, then fails as it has nothing to offer)
    if vm "timeout 20 ${as_demo} flatpak remote-add --user --no-gpg-verify sterenn-test file:///var/empty; \
            grep -F 'sterenn-test' ${demo_home}/.local/share/flatpak/repo/config"; then
        wait_for 40 "! ${as_demo} flatpak remotes --user --columns=name | grep -qx sterenn-test" \
            || problem "a child's own Flatpak source stays"
    else
        problem "could not add a Flatpak source for the test user"
    fi
    if vm "${as_demo} mkdir -p ${demo_home}/.local/share/flatpak/app/org.example.Own"; then
        wait_for 40 "grep -q org.example.Own /var/lib/sterenn/parental-controls/${DEMO_USER}.own-flatpaks" \
            || problem "the apps installed for a child alone are not listed for the parents"
        vm "rm -rf ${demo_home}/.local/share/flatpak/app/org.example.Own" || true
    fi
    # A usual day for the screenshots the website shows: 2 h a day
    usual_rules() {
        vm "echo '{\"limit\":{\"enabled\":true,\"weekdays\":120,\"weekend\":120},\"bedtime\":{\"enabled\":false,\"start\":0,\"end\":0},\"web_filter\":false}' \
            | /usr/libexec/sterenn-parental-helper set ${DEMO_USER}"
    }
    # The service adds the time on screen to the same file every 15 s: when
    # it read the file just before this write, its own count lands after it
    # (and a busy VM may miss one ssh call), so the file is written again
    # until the service reports that much, give or take its last count
    set_used() {
        local try used=""
        for try in 1 2 3; do
            vm "echo '{\"today\":{\"date\":\"'\$(date +%F)'\",\"weekday\":'\$(date +%u)',\"seconds\":$1}}' \
                > /var/lib/sterenn/parental-controls/${DEMO_USER}.json" || true
            sleep 2
            used="$(vm '/usr/libexec/sterenn-parental-daemon status' 2>/dev/null \
                | sed -n "s/^${DEMO_USER}: used \([0-9]*\)s.*/\1/p")" || true
            ((${used:-0} >= $1 && ${used:-0} < $1 + 60)) && return 0
            log "Parental controls: the time used is ${used:-unknown} s after writing $1 s (try ${try})"
        done
        problem "the time used could not be set to $1 s (the service reports ${used:-nothing})"
    }
    # A parent's password typed in the child's session is asked again for
    # each change (11-sterenn-parental-ask-again.rules)
    local as_child
    as_child="$(remembered)"
    echo "polkit for the test user, a child: ${as_child}"
    if ! grep -q 'retains_authorization_after_challenge' <<<"${before_child}"; then
        problem "polkit did not say it remembers a password before the test user became a child: the check in a child's session cannot run"
    elif grep -q 'retains_authorization_after_challenge' <<<"${as_child}"; then
        problem "polkit remembers a parent's password for a few minutes in a child's session"
    fi
    set_used 320
    vm "pgrep -u ${DEMO_USER} -f -- 'sterenn-parental-controls --agent'" >/dev/null \
        || problem "the warnings agent does not run in the session"
    sleep 15
    screenshot "${SHOTS}/09-parental-warning"
    state="$(vm '/usr/libexec/sterenn-parental-daemon status' 2>&1)" || true
    echo "${state}"
    grep -q "^${DEMO_USER}: .*blocked no" <<<"${state}" || problem "the test user is blocked too early"
    # The time a child used, as the service writes it: for the child and the
    # parents (administrators) to read, not for the other children
    local used_file="/var/lib/sterenn/parental-controls/${DEMO_USER}.json" readers
    readers="$(vm "stat -c '%U %G' ${used_file}; \
        runuser -u ${DEMO_USER} -- cat ${used_file} >/dev/null 2>&1 && echo own; \
        runuser -u ${PARENTAL_CHILD} -- cat ${used_file} >/dev/null 2>&1 || echo closed" 2>&1)" || true
    [[ "${readers}" == $'root wheel\nown\nclosed' ]] \
        || problem "a child's screen time is not readable by that child alone among the children (${readers//$'\n'/, })"
    fake_lock_checks
    # (back to the time used before them)
    set_used 320
    # The time left shows by now: the applet looks for rules every minute
    # (its window's threads)
    wait_for 70 "[ \"\$(${threads})\" -gt 1 ]" \
        || problem "the time left does not show in the panel of an account that became a child's"
    # Open on a usual day, as the website shows it: 2 h, the last 5 min left
    usual_rules || problem "sterenn-parental-helper set failed for a usual day"
    # (the warnings agent first sees the time grow: it closes the warning
    # of the test's 10 minutes, with its older end, and warns again below)
    sleep 12
    # 5 min 20 s left, then the service counts down to 5 min itself: the
    # warning and the panel count from its last count (used_now), a time
    # written here between two would give them different ends
    set_used 6880
    wait_for 60 "/usr/libexec/sterenn-parental-daemon status \
            | grep -qE '^${DEMO_USER}: used (69[0-9]{2}|7[01][0-9]{2})s'" \
        || warn "the service did not count down to 5 min left for the screenshot of the time left"
    # (the warnings agent and the applet read it every 10 s)
    sleep 12
    time_left_shot
    # (back to the test's 10 minutes and the time used before, for the more
    # time window: the time first, so that it is never up)
    set_used 320
    demo_rules "" || problem "sterenn-parental-helper set failed"

    # The more time window, and more time given (as a parent would)
    if window_open /usr/libexec/sterenn-parental-controls --more-time; then
        screenshot "${SHOTS}/09-parental-more-time"
        vm "pkill -u ${DEMO_USER} -f -- 'sterenn-parental-controls --more-time'" || true
    fi
    vm "/usr/libexec/sterenn-parental-extend ${DEMO_USER} 15" || problem "sterenn-parental-extend failed"
    state="$(vm '/usr/libexec/sterenn-parental-daemon status' 2>&1)" || true
    grep -q "^${DEMO_USER}: .*allowed 1500s" <<<"${state}" || problem "more time was not added: ${state}"
    # The warning on screen said the old end: it goes (its program,
    # which waits on it, ends, other apps' notices, Tonight's sky on a
    # special evening, may still wait on theirs)
    wait_for 30 "! pgrep -u ${DEMO_USER} -f -- '^/usr/libexec/sterenn-notify .*--icon ${PARENTAL_ICON}'" \
        || problem "the warning of the last minutes stays on screen once more time is given"
    vm "/usr/libexec/sterenn-parental-extend ${DEMO_USER} 600" 2>/dev/null \
        && problem "sterenn-parental-extend accepted 600 minutes"
    # The parental code (parental_code_check.rs): saved through the helper,
    # its hash root's alone, checked by the service, a wrong one refused
    vm "echo 2468 | /usr/libexec/sterenn-parental-helper set-code" \
        || problem "sterenn-parental-helper set-code failed"
    [[ "$(vm 'stat -c %a /var/lib/sterenn/parental-rules/code.hash' 2>/dev/null)" == 600 ]] \
        || problem "the parental code's hash is not root's alone"
    vm "echo 2468 | /usr/libexec/sterenn-parental-daemon code-check ${DEMO_USER}" >/dev/null \
        || problem "the parental code was refused"
    [[ "$(vm "echo 1357 | /usr/libexec/sterenn-parental-daemon code-check ${DEMO_USER}; echo \$?" 2>/dev/null \
        | tail -n 1)" == 10 ]] || problem "a wrong parental code was not refused"
    [[ "$(vm 'stat -c "%a %U" /var/lib/sterenn/parental-controls/code-attempts.lock')" == "600 root" ]] \
        || problem "another account can hold the lock of the parental code"
    # Or a parent's password, the parent chosen in the window: checked by
    # the service against the account's own. A system account, so no list
    # or login screen shows it.
    vm "useradd -r -M -G wheel -s /sbin/nologin sterenn-parent-test \
            && echo sterenn-parent-test:${DEMO_PASSWORD} | chpasswd" \
        || problem "could not add a parent for the password check"
    vm "echo ${DEMO_PASSWORD} | /usr/libexec/sterenn-parental-daemon password-check ${DEMO_USER} sterenn-parent-test" \
        >/dev/null || problem "a parent's password was refused"
    [[ "$(vm "echo ${DEMO_PASSWORD} | /usr/libexec/sterenn-parental-daemon password-check ${DEMO_USER} ${PARENTAL_CHILD}; echo \$?" \
        2>/dev/null | tail -n 1)" == 13 ]] || problem "a child's password was taken for a parent's"
    vm "userdel sterenn-parent-test" || true
    # The more time window's step where a parent types the code
    if window_open STERENN_PARENTAL_PREVIEW=code /usr/libexec/sterenn-parental-controls --more-time; then
        screenshot "${SHOTS}/09-parental-code"
        vm "pkill -u ${DEMO_USER} -f -- 'sterenn-parental-controls --more-time'" || true
    fi
    # "Ask a parent" (parental_ask.rs): the window sends the request as it
    # opens, through pkexec, which polkit allows in the active session only.
    # So it starts from the session's user manager, not over SSH. The site
    # was refused two hours ago, before the session's agent started: the
    # agent tells only new refusals, and its notification would stay on
    # screen through the next checks and screenshots
    local asked="/var/lib/sterenn/parental-controls/${DEMO_USER}"
    vm "echo '[{\"kind\":\"site\",\"name\":\"scratch.mit.edu\",\"unix\":'\$((\$(date +%s) - 7200))'}]' > ${asked}.blocked" \
        || problem "could not note a refused site"
    if vm "runuser -u ${DEMO_USER} -- env ${DEMO_ENV} systemd-run --user --quiet --collect \
            -p SyslogIdentifier=sterenn-parental-controls -- env ${DEMO_ENV} \
            sh -c 'echo scratch.mit.edu | /usr/libexec/sterenn-parental-controls --ask site -'"; then
        sleep 10
        screenshot "${SHOTS}/09-parental-ask"
        vm "grep -q scratch.mit.edu ${asked}.requests" \
            || problem "a child's request did not reach the service (sterenn-parental-ask)"
        vm "pkill -u ${DEMO_USER} -f -- 'sterenn-parental-controls --ask'" || true
    else
        problem "could not open the child's Ask a parent window"
    fi
    vm "rm -f ${asked}.blocked ${asked}.requests" || true
    vm "/usr/libexec/sterenn-parental-helper remove-code" || problem "sterenn-parental-helper remove-code failed"
    time_over_checks
    # Its tour shows a usual limit, 2 h a day with 45 min used (the website
    # shows its rules). parental_time_up_checks goes back to 10 minutes
    usual_rules || problem "sterenn-parental-helper set failed for the tour's rules"
    set_used 2700
    child_tour_checks
    missions_shot
    return "${parental_failed}"
}

# The end of the parental checks, after parental_checks (the test user is a
# child with more time given, its session open): its time is up, only its
# applications for school stay, then the service closes the session and the
# login screen refuses it. Returns 1 when a rule is not applied.
parental_time_up_checks() {
    local parental_failed=0
    problem() { echo "::error::Parental controls: $*"; parental_failed=1; }
    # (set_used and demo_rules come from parental_checks, which made the
    # test user a child)
    declare -F set_used demo_rules >/dev/null || return 1

    # The applications for school (parental_school.rs): once the time is up,
    # the session stays open with them only. The others are asked to quit,
    # hidden and taken out of the dock (parental_dock.rs: pinned, a blank
    # icon). (After the window size checks: not a picture for the website.)
    local app dock="/home/${DEMO_USER}/.config/cosmic/com.system76.CosmicAppList/v1/favorites"
    for app in cosmic-edit cosmic-term; do
        vm "runuser -u ${DEMO_USER} -- env ${DEMO_ENV} setsid -f ${app} >/dev/null 2>&1 </dev/null" \
            || problem "could not open ${app} in the test user's session"
    done
    demo_rules ',"school":{"enabled":true,"apps":["com.system76.CosmicEdit"]}' \
        || problem "sterenn-parental-helper set failed for the applications for school"
    set_used 1600
    if wait_for 45 "journalctl -b --no-pager -u sterenn-parental-controls.service \
            -g '${DEMO_USER}: screen time used up, only the applications for school'"; then
        wait_for 30 "! pgrep -u ${DEMO_USER} -x cosmic-term" \
            || problem "an application that is not for school stays open once the time is up"
        vm "pgrep -u ${DEMO_USER} -x cosmic-edit" >/dev/null \
            || problem "an application for school was closed when the time was up"
        vm "pgrep -u ${DEMO_USER} -x cosmic-panel" >/dev/null \
            || problem "the session was closed although the applications for school stay"
        if ! vm "pgrep -u ${DEMO_USER} -f -- '^/usr/libexec/sterenn-parental-controls --panel'" >/dev/null; then
            problem "the time left was closed with the applications that are not for school"
            vm "journalctl -b --no-pager -u sterenn-parental-controls.service -g '${DEMO_USER}: stopped '" \
                | tail -n 6 || true
        fi
        if ! wait_for 30 "grep -qF '\"com.system76.CosmicEdit\"' ${dock} \
                && ! grep -qE '\"(org.mozilla.firefox|io.github.sterenn_os.Tools)\"' ${dock}"; then
            problem "the applications hidden once the time is up stay in the dock"
            vm "cat ${dock}" || true
        fi
        sleep 3
        screenshot "${SHOTS}/09-parental-school"
        # More time: they are back, at their places (Control Center first)
        set_used 320
        if ! wait_for 30 "sed -n 2p ${dock} | grep -qF '\"io.github.sterenn_os.Tools\"' \
                && grep -qF '\"org.mozilla.firefox\"' ${dock}"; then
            problem "the applications allowed again did not come back to the dock"
            vm "cat ${dock}" || true
        fi
    else
        problem "the service did not leave only the applications for school when the time was up"
        vm '/usr/libexec/sterenn-parental-daemon status' || true
    fi
    # Without them: the session closes, below
    demo_rules "" || problem "sterenn-parental-helper set failed"

    # Each account gets its own picture, as a family would choose them
    local extra family_users=(alex nina) more_users=(ana ben chloe david)
    local -A pictures=([alex]=astronaut [nina]=moon [ana]=alien [ben]=satellite
        [chloe]=comet [david]=rover)
    account_pictures() {
        local user
        for user in "$@"; do
            account_picture "${user}" "${pictures[${user}]}"
        done
    }
    # Two more accounts: a family of four, one row of avatars on the login
    # screen (the website and the README show it). Removed at the end
    for extra in "${family_users[@]}"; do
        vm "useradd -m -c '${extra^}' ${extra}" || problem "could not add the account ${extra}"
    done
    account_pictures "${family_users[@]}"
    # Time up: the service closes the session, the login screen refuses it
    set_used 1600
    if wait_for 60 "! pgrep -u ${DEMO_USER} -x cosmic-panel"; then
        log "Parental controls closed the session when its time was up"
    else
        problem "the session was not closed when its time was up"
        vm 'loginctl list-sessions; /usr/libexec/sterenn-parental-daemon status' || true
    fi
    sleep 20
    # Four accounts (the test user, the child and the two above), and the
    # refusal below in a light box (build_files/greeter/user-switch.patch)
    screenshot "${SHOTS}/09-login-family"
    type_text "${DEMO_PASSWORD}"
    # Checked, then refused: the message takes the room kept for it under
    # the password field, the panel does not move
    login_frames 09-parental-refused-frames 4 0 key:ret
    sleep 6
    screenshot "${SHOTS}/09-parental-refused"
    sleep 20
    vm "pgrep -u ${DEMO_USER} -x cosmic-panel" >/dev/null \
        && problem "the login screen let the test user in after its time was up"
    vm "env -i PAM_USER=${DEMO_USER} /usr/libexec/sterenn-parental-daemon login-check" \
        && problem "the login check lets the test user in after its time was up"
    if ! vm "journalctl -b --no-pager -g 'pam_sterenn_parental\\(cosmic-greeter:account\\): login refused for ${DEMO_USER}'" >/dev/null; then
        problem "the login screen did not run the login check"
        vm "grep -rs . /etc/greetd/ | grep -v '^#'; ls /etc/pam.d /usr/lib/pam.d | grep -i greet; \
            journalctl -b --no-pager -g 'pam_sterenn_parental|greetd' | tail -n 10; \
            ausearch -m avc -ts boot 2>/dev/null | grep -i parental | tail -n 10" || true
    fi
    # A text console refuses it too
    local terminal
    terminal="$(vm 'cat /sys/class/tty/tty0/active')"
    console_login "${DEMO_USER}" || problem "no text console to log in on"
    if ! wait_for 20 "journalctl -b --no-pager -g 'pam_sterenn_parental\\(login:account\\): login refused for ${DEMO_USER}'"; then
        problem "a text console does not check the parental controls"
        screenshot "${SHOTS}/09-parental-console"
        vm "ps -eo pid,user,tty,args | grep -E 'kmscon|login|getty'; journalctl -b --no-pager -t login -n 10; \
            ausearch -m avc -ts recent 2>/dev/null | tail -n 10" || true
    fi
    vm "chvt ${terminal#tty}" || true
    vm "journalctl -b --no-pager -u sterenn-parental-controls.service" | tail -n 20 || true
    vm "journalctl -b --no-pager -g pam_sterenn_parental" | tail -n 5 || true
    # Four more accounts: the login screen shows 4 of the 8 avatars, the
    # chosen account's among them, with arrows to the others. It reads the
    # accounts when it starts.
    for extra in "${more_users[@]}"; do
        vm "useradd -m -c '${extra^}' ${extra}" || problem "could not add the account ${extra}"
    done
    account_pictures "${more_users[@]}"
    # One of them is a child, deleted below as COSMIC Settings would
    local gone="${more_users[-1]}" gone_rules
    gone_rules="/var/lib/sterenn/parental-rules/${gone}.json"
    local some_rules='{"limit":{"enabled":true,"weekdays":60,"weekend":60},"bedtime":{"enabled":false,"start":0,"end":0},"web_filter":false}'
    vm "echo '${some_rules}' | /usr/libexec/sterenn-parental-helper set ${gone}" \
        || problem "sterenn-parental-helper set failed for ${gone}"
    vm 'systemctl restart cosmic-greeter.service' || true
    wait_for 120 'pgrep -x cosmic-greeter' || warning "Login screen: it did not come back"
    sleep 20
    screenshot "${SHOTS}/09-login-users"
    # The test user, last of the 8, opens the second page: the left arrow
    # (on the right half of the 866 px panel, in the middle of the avatars
    # that are not zoomed) shows the first 4, and the panel does not move
    login_frames 09-login-users-turn-frames 3 0 click:976,268
    # A child account deleted: the service erases its rules, which an
    # account made later with the same name must not get
    vm "userdel -r ${gone}" || problem "could not delete the account ${gone}"
    greeter_switch_timing ana ben chloe
    wait_for 45 "! test -e ${gone_rules}" \
        || problem "the rules of a deleted child account are kept"
    # The same when the name is taken again at once, sooner than the service
    # counts the account as gone (20 s: it has seen the first one)
    vm "useradd -m ${gone} && echo '${some_rules}' | /usr/libexec/sterenn-parental-helper set ${gone} \
        && sleep 20 && userdel -r ${gone} && sleep 5 && useradd -m ${gone}" \
        || problem "could not make the account ${gone} again"
    wait_for 45 "! test -e ${gone_rules}" \
        || problem "an account gets the rules of the last one with its name"
    # No longer a child: nothing is kept about the account, which stays
    # (with a month of history, as the service keeps it when a day ends)
    vm "install -d /var/lib/sterenn/parental-controls/${DEMO_USER}.history \
        && echo '[]' > /var/lib/sterenn/parental-controls/${DEMO_USER}.history/2026-11.json" || true
    vm "/usr/libexec/sterenn-parental-helper remove ${DEMO_USER}" \
        || problem "sterenn-parental-helper remove failed"
    local kept
    kept="$(vm "ls /var/lib/sterenn/parental-rules /var/lib/sterenn/parental-controls | grep -E '^${DEMO_USER}\\.' ; \
        id -nG ${DEMO_USER} | tr ' ' '\n' | grep -x sterenn-children; id -u ${DEMO_USER} >/dev/null || echo 'no account'" 2>&1)" || true
    [[ -z "${kept}" ]] || problem "an account that is no longer a child keeps ${kept//$'\n'/, }"
    # ... and the text consoles let it in, as any adult
    console_login "${DEMO_USER}" || problem "no text console to log in on"
    if ! wait_for 20 "pgrep -u ${DEMO_USER} -x bash"; then
        problem "a text console refuses an adult"
        screenshot "${SHOTS}/09-parental-console-adult"
        vm "ausearch -m avc -ts recent 2>/dev/null | tail -n 10; loginctl list-sessions" || true
    fi
    vm "loginctl terminate-user ${DEMO_USER}; chvt ${terminal#tty}" || true
    for extra in "${family_users[@]}" "${more_users[@]}"; do
        vm "userdel -r ${extra}" || true
    done
    return "${parental_failed}"
}
