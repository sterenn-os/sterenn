#!/usr/bin/bash
# System test: a published image installed in a virtual machine, and one part
# of what the boot test has no time for, each in tests/system/<part>.sh:
# who may do what and the web filter (accounts), a power cut, a full disk and
# a clock that jumps (faults), and so on (.github/workflows/test-system.yml).
#
# Usage: tests/vm-system-test.sh <image> <part> <output dir>
#   <image> is a registry reference, e.g. ghcr.io/sterenn-os/sterenn:testing,
#   or an image built on this machine, in root's podman: localhost/sterenn:dev
# Needs: podman, qemu-system-x86_64, OVMF, socat, openssh-client, jq, KVM,
# python3-pil.
set -eEuo pipefail
# (once: not in the $(...) that it happened in as well)
trap '(( BASH_SUBSHELL )) || echo "::error::Command failed, ${BASH_SOURCE[0]##*/}, line ${LINENO}: ${BASH_COMMAND}"' ERR

IMAGE="$1"
PART="$2"
OUT="$(realpath -m "$3")"
# shellcheck source=tests/vm-lib.sh
source "$(dirname "$0")/vm-lib.sh"
SYSTEM="${TESTS_DIR}/system"
# Read by vm_check_crashes, from the journeys too: some parts restart
export CRASHES_SINCE=all
errors=0
# A finding: the other checks of the part still run
problem() { echo "::error::${PART}: $*"; errors=1; }

# Usage: session_open <account> <terminal>
#   A session of the account on screen for logind, polkit and the screen time,
#   with a program that waits in it (session-<account>.service) in place of a
#   desktop. Its own PAM file: the login screen's asks SELinux for a desktop
session_open() {
    vm "printf '%s\n' 'account required pam_permit.so' 'session required pam_loginuid.so' \
            'session required pam_systemd.so' > /etc/pam.d/system-test
        systemctl stop session-$1.service; systemctl reset-failed session-$1.service" 2>/dev/null || true
    vm "systemd-run --quiet --unit=session-$1.service --property=User=$1 \
            --property=PAMName=system-test --property=TTYPath=/dev/tty$2 --property=StandardInput=tty-force \
            --setenv=XDG_SESSION_TYPE=wayland --setenv=XDG_SESSION_CLASS=user \
            --setenv=XDG_SEAT=seat0 --setenv=XDG_VTNR=$2 /usr/bin/sleep infinity && chvt $2" \
        && wait_for 15 "[ \"\$(loginctl show-user $1 -P State)\" = active ]" && return
    vm "loginctl; loginctl show-user $1; systemctl status --no-pager session-$1.service; cat /sys/class/tty/tty0/active" || true
    fail "No session on screen for $1"
}

# The desktop of the demo account, with the apps of the first start
desktop_ready() {
    demo_user || fail "No login screen"
    demo_login login-failed || fail "No desktop"
    first_apps_installed
}

# A graphics card for the machine, from its next start on: the host draws for
# it, on a device made up by Linux when there is no other. 1: there is none
graphics_card() {
    local node
    compgen -G '/dev/dri/renderD*' >/dev/null || sudo modprobe vgem || true
    node="$(compgen -G '/dev/dri/renderD*' | head -n 1)" || true
    [[ -n "${node}" ]] || return 1
    sudo chmod a+rw "${node}"
    # shellcheck disable=SC2034 # Read by vm_start
    VM_GPU=virtio-vga-gl VM_DISPLAY="egl-headless,rendernode=${node}"
}

# Usage: as_demo <command>: on that desktop
as_demo() { vm "runuser -u ${DEMO_USER} -- env ${DEMO_ENV} $*"; }

# Usage: window_of <seconds> <seconds more> <command>
#   Starts it on that desktop: what tests/system/windows.py says of its window
window_of() {
    # (a person is there: the screen stays on, and the computer awake)
    monitor "sendkey shift"
    as_demo python3 - "$@" < "${SYSTEM}/windows.py"
}

# Usage: window_stays <seconds> <seconds more> <command>
#   Whether it shows a window that is still there after the seconds more. What
#   windows.py says is left in WINDOW
window_stays() {
    WINDOW="$(window_of "$@")" || true
    echo "$3: ${WINDOW}"
    [[ "$(jq -r '.stays | length > 0' <<< "${WINDOW}" 2>/dev/null)" == true ]]
}

# Usage: portal_works <last app closed>
#   Every app of Flathub asks it for the theme before its window: without an
#   answer none opens any more. It starts again for the apps that follow
portal_works() {
    local version
    as_demo timeout 20 busctl --user call org.freedesktop.portal.Desktop /org/freedesktop/portal/desktop \
        org.freedesktop.portal.Settings ReadOne ss org.freedesktop.appearance color-scheme >/dev/null && return
    version="$(vm 'rpm -q --qf %{VERSION} xdg-desktop-portal')"
    # This version blocks when an app closes while the portal asks the person
    # a question for it (flatpak/xdg-desktop-portal issue 2261)
    if [[ "${version}" == 1.22.2 ]]; then
        warning "the desktop portal ${version} no longer answers once $1 is closed"
    else
        problem "no app opens any more once $1 is closed: the desktop portal does not answer"
    fi
    as_demo systemctl --user --no-pager status "'xdg-*portal*'" || true
    vm "for id in \$(pgrep -f xdg-.*portal); do
            for task in /proc/\${id}/task/*; do echo \"\$(cat \${task}/comm): \$(cat \${task}/wchan)\"; done
        done
        journalctl -b --no-pager --since -3min | grep -iE 'portal|geoclue|dbus' | tail -n 40" || true
    as_demo systemctl --user restart "'xdg-*portal*.service'" || true
}

# What a part may change before the machine starts (VM_MEMORY, VM_EXTRA_ARGS)
before_start() { :; }

# The machine with the image installed, and its first account
machine_start() {
    if [[ "${IMAGE}" != localhost/* ]]; then
        log "Pulling ${IMAGE}"
        sudo podman pull -q "${IMAGE}" >/dev/null
    fi
    vm_install "${IMAGE}" "${IMAGE}"
    before_start
    [[ "${IMAGE}" == localhost/* ]] || sudo podman rmi -f "${IMAGE}" >/dev/null || true
    # Away from bedtime, whatever the hour the test runs at
    VM_TIME_ZONE="$(afternoon_time_zone)"
    vm_start
    vm_wait_ssh
    # The parent, as the installer makes the first account: an administrator
    vm "useradd -m -c Alex -G wheel ${DEMO_USER} && echo ${DEMO_USER}:${DEMO_PASSWORD} | chpasswd"
}

# shellcheck disable=SC1090 # tests/system/<part>.sh, checked by itself
source "${SYSTEM}/${PART}.sh"
machine_start
part_run
vm 'journalctl -b --no-pager' > "${OUT}/journal.log" || true
vm_check_crashes "${PART}" || errors=1
exit "${errors}"
