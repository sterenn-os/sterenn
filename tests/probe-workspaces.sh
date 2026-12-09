#!/usr/bin/bash
# Throwaway probe (not for main). Installs a published image, logs the test
# user in and opens the workspaces overview from the panel button, Super+W
# and D-Bus: first as is, then after the window is resized, after the
# display scale changes and after cosmic-workspaces is restarted.
# DISPLAY_MODE: plain (no 3D, as the boot test), virgl-egl (virtio-vga-gl,
# egl-headless on a vgem render node), virgl-gtk (virtio-vga-gl, GTK with
# OpenGL in Xvfb).
# Usage: tests/probe-workspaces.sh <image in root podman storage> <output dir>
set -uo pipefail

IMAGE="$1"
OUT="$(realpath -m "$2")"
MODE="${DISPLAY_MODE:-plain}"
# shellcheck source=tests/vm-lib.sh
source "$(dirname "$0")/vm-lib.sh"
set +e

section() { echo; echo "==================== PROBE $* ===================="; }

if [[ "${MODE}" == virgl-gtk ]]; then
    Xvfb :99 -screen 0 2560x1600x24 +extension GLX >/tmp/xvfb.log 2>&1 &
    export DISPLAY=:99 GDK_BACKEND=x11 LIBGL_ALWAYS_SOFTWARE=1
    sleep 3
    glxinfo -B 2>&1 | head -n 12 || true
    # The guest's screen, at the top left of the X screen
    screenshot() {
        rm -f "${OUT}/$1.png"
        import -display :99 -window root -crop 1920x1080+0+0 +repage "${OUT}/$1.png" 2>/dev/null || true
    }
fi
if [[ "${MODE}" == virgl-egl ]]; then
    export GBM_ALWAYS_SOFTWARE=1 LIBGL_ALWAYS_SOFTWARE=1
fi

probe_vm_start() {
    local ovmf_code="" ovmf_vars="" f display=() extra=()
    for f in /usr/share/OVMF/OVMF_CODE_4M.secboot.fd /usr/share/edk2/ovmf/OVMF_CODE.secboot.fd; do
        [[ -f "${f}" ]] && { ovmf_code="${f}"; break; }
    done
    for f in /usr/share/OVMF/OVMF_VARS_4M.ms.fd /usr/share/edk2/ovmf/OVMF_VARS.secboot.fd; do
        [[ -f "${f}" ]] && { ovmf_vars="${f}"; break; }
    done
    [[ -f "${WORK}/vars.fd" ]] || cp "${ovmf_vars}" "${WORK}/vars.fd"
    case "${MODE}" in
        plain) display=(-device virtio-vga,xres=1920,yres=1080 -display none) ;;
        virgl-egl) display=(-device virtio-vga-gl,xres=1920,yres=1080 -display egl-headless,rendernode=/dev/dri/renderD128) ;;
        virgl-gtk) display=(-device virtio-vga-gl,xres=1920,yres=1080 -display gtk,gl=on,show-menubar=off,zoom-to-fit=off) ;;
    esac
    # shellcheck disable=SC2054
    extra=(-device virtio-tablet-pci
        -device virtio-serial-pci
        -audiodev none,id=sound -device ich9-intel-hda -device hda-output,audiodev=sound)
    if [[ "$1" == full ]]; then
        # shellcheck disable=SC2054
        extra+=(-spice unix=on,addr="${WORK}/spice.sock",disable-ticketing=on
            -chardev spicevmc,id=vdagent,name=vdagent
            -device virtserialport,chardev=vdagent,name=com.redhat.spice.0
            -vnc unix:"${WORK}/vnc.sock")
    fi
    local zone='<?xml version="1.0" encoding="utf-8"?><zone><short>Tests</short><source address="10.0.2.2"/><service name="ssh"/></zone>'
    extra+=(-smbios "type=11,value=io.systemd.credential.binary:tmpfiles.extra=$(
        printf 'f /etc/firewalld/zones/sterenn-tests.xml 0644 root root - %s\n' "${zone}" | base64 -w0)")
    rm -f "${WORK}/qemu.pid"
    nohup qemu-system-x86_64 \
        -machine q35,smm=on,accel=kvm -cpu host -smp 4 -m 4096 \
        -global driver=cfi.pflash01,property=secure,value=on \
        -global ICH9-LPC.disable_s3=1 \
        -drive if=pflash,format=raw,readonly=on,file="${ovmf_code}" \
        -drive if=pflash,format=raw,file="${WORK}/vars.fd" \
        -drive file="${WORK}/disk.raw",format=raw,if=virtio \
        -netdev user,id=net0,hostfwd=tcp:127.0.0.1:${SSH_PORT}-:22 \
        -device virtio-net-pci,netdev=net0 \
        "${display[@]}" \
        -serial file:"${OUT}/serial.log" \
        -monitor unix:"${WORK}/monitor.sock",server,nowait \
        -qmp unix:"${WORK}/qmp.sock",server,nowait \
        -pidfile "${WORK}/qemu.pid" \
        "${extra[@]}" >"${OUT}/qemu.log" 2>&1 &
    sleep 8
    if ! vm_running; then
        echo "QEMU stopped ($1):"
        cat "${OUT}/qemu.log"
        return 1
    fi
    echo "QEMU runs ($1)"
}

# A small JPEG of a screenshot, in the log between markers
thumb() {
    local file="${OUT}/$1.png"
    [[ -s "${file}" ]] || { echo "no screenshot $1"; return; }
    echo "THUMB-BEGIN $1"
    python3 -I - "${file}" <<'EOF' | base64 -w 0
import io, sys
from PIL import Image
image = Image.open(sys.argv[1]).convert("RGB")
image.thumbnail((800, 450))
buffer = io.BytesIO()
image.save(buffer, "JPEG", quality=70)
sys.stdout.buffer.write(buffer.getvalue())
EOF
    echo
    echo "THUMB-END $1"
}

# The mean change of the screen below the panel between two screenshots
change() {
    python3 -I - "${OUT}/$1.png" "${OUT}/$2.png" <<'EOF' 2>&1
import sys
from PIL import Image, ImageChops, ImageStat
before, after = (Image.open(path).convert("L").crop((0, 60, 1920, 1080)) for path in sys.argv[1:3])
print(round(ImageStat.Stat(ImageChops.difference(before, after)).mean[0], 2))
EOF
}

as_user() { vm "runuser -u ${DEMO_USER} -- env ${DEMO_ENV} $*"; }

state() {
    echo "--- cosmic-workspaces processes:"
    vm "ps -o pid=,etimes=,args= -u ${DEMO_USER} | grep '[c]osmic-workspac'"
    echo "--- D-Bus owner:"
    as_user "busctl --user status com.system76.CosmicWorkspaces 2>&1 | grep -E '^(PID|Comm|CommandLine)'"
    echo "--- coredumps:"
    vm "coredumpctl list --no-pager 2>&1 | tail -n 8"
    echo "--- outputs (wlr-randr):"
    as_user "wlr-randr 2>&1 | head -n 8"
}

# Usage: try_overview <label>
try_overview() {
    local label="$1" x c
    section "${label}"
    state
    pointer 960 0
    sleep 1
    screenshot "${label}-0-before"
    if ! x="$(power_button_x "${OUT}/${label}-0-before.png")"; then
        x=1248
        echo "panel end not found, power button taken at ${x}"
    fi
    x=$(( 1920 - (x + 22) + 24 + 2 * 48 ))
    pointer "${x}" 24 click
    sleep 5
    screenshot "${label}-1-click"
    c="$(change "${label}-0-before" "${label}-1-click")"
    echo "RESULT ${MODE} ${label} button(x=${x}) change=${c}"
    thumb "${label}-1-click"
    monitor "sendkey esc"
    sleep 3
    park_pointer
    sleep 1
    screenshot "${label}-2-before"
    monitor "sendkey meta_l-w"
    sleep 5
    screenshot "${label}-3-superw"
    c="$(change "${label}-2-before" "${label}-3-superw")"
    echo "RESULT ${MODE} ${label} super+w change=${c}"
    monitor "sendkey esc"
    sleep 3
    screenshot "${label}-4-before"
    as_user "busctl --user call com.system76.CosmicWorkspaces /com/system76/CosmicWorkspaces com.system76.CosmicWorkspaces Show"
    sleep 5
    screenshot "${label}-5-dbus"
    c="$(change "${label}-4-before" "${label}-5-dbus")"
    echo "RESULT ${MODE} ${label} dbus-show change=${c}"
    as_user "busctl --user call com.system76.CosmicWorkspaces /com/system76/CosmicWorkspaces com.system76.CosmicWorkspaces Hide"
    sleep 3
    echo "--- journal (workspaces, panics) since the last step:"
    vm "journalctl -b _UID=\$(id -u ${DEMO_USER}) --no-pager -o short-monotonic --since '-90s' \
        | grep -iE 'workspac|panic|abort|output|egl|gbm|dmabuf|screencopy|capture' | tail -n 40"
}

section "install ${MODE}"
vm_install "${IMAGE}" "${IMAGE}"
if ! probe_vm_start full; then
    probe_vm_start small || exit 1
fi
vm_wait_ssh boot-no-ssh || { thumb boot-no-ssh; exit 1; }

if [[ -n "${PATCHED_COMP:-}" ]]; then
    section "patched cosmic-comp"
    vm 'bootc usr-overlay' || vm 'rpm-ostree usroverlay'
    vm 'cat > /usr/bin/cosmic-comp.new' < "${PATCHED_COMP}"
    vm 'chmod 755 /usr/bin/cosmic-comp.new && mv -f /usr/bin/cosmic-comp.new /usr/bin/cosmic-comp && ls -l /usr/bin/cosmic-comp && sha256sum /usr/bin/cosmic-comp'
    sha256sum "${PATCHED_COMP}"
fi
# Debug logs of the compositor and the overview, for the session
vm "echo 'RUST_LOG=warn,cosmic_comp::wayland::handlers=debug,smithay::backend::egl::display=trace,smithay::backend::renderer::gles=info,cosmic_workspaces=debug' >> /etc/environment"
vm 'cat /usr/bin/start-cosmic 2>/dev/null | head -n 40'

section "graphics"
vm 'dmesg | grep -iE "virgl|virtio_gpu|\[drm\]" | head -n 20; ls -l /dev/dri; lspci -nnk | grep -A3 -i vga'
vm 'journalctl -b --no-pager -o cat | grep -iE "primary gpu|software render|suitable gpu" | head -n 10'

section "login"
desktop_login || { thumb screenshots/02-login-failed; exit 1; }
sleep 30
vm "journalctl -b _UID=\$(id -u ${DEMO_USER}) --no-pager -o cat | grep -iE 'primary gpu|software render|suitable gpu|Using .* as' | head -n 10"
thumb screenshots/02-first-login

vm "tr '\\0' '\\n' < /proc/\$(pgrep -u ${DEMO_USER} -x cosmic-comp | head -n 1)/environ | grep -E 'RUST_LOG|WAYLAND'"
vm "journalctl -b _UID=\$(id -u ${DEMO_USER}) --no-pager -o cat | grep -E 'GL Renderer|GL Vendor|GL Version|dmabuf (import|render) formats' | head -n 12 | cut -c1-1500"

try_overview fresh

section "compositor debug since login"
vm "journalctl -b _UID=\$(id -u ${DEMO_USER}) --no-pager -o short-monotonic | grep -iE 'dmabuf|import|capture|protocol|invalid|gbm' | grep -v 'Supported dmabuf' | tail -n 60 | cut -c1-1200"

section "own instance, WAYLAND_DEBUG"
for backend in default tiny-skia; do
    echo "--- backend ${backend}"
    extra=""
    [[ "${backend}" == tiny-skia ]] && extra="ICED_BACKEND=tiny-skia"
    as_user "${extra} WAYLAND_DEBUG=1 RUST_LOG=debug dbus-run-session -- sh -c 'cosmic-workspaces > /tmp/ws-${backend}.log 2>&1 & p=\$!; sleep 5; busctl --user call com.system76.CosmicWorkspaces /com/system76/CosmicWorkspaces com.system76.CosmicWorkspaces Show; sleep 8; kill \$p 2>/dev/null; sleep 1'"
    screenshot "own-${backend}"
    vm "wc -l /tmp/ws-${backend}.log; grep -nE 'error|panicked|Protocol|gbm|Opened|Failed' /tmp/ws-${backend}.log | grep -v '^.*wl_callback' | head -n 30 | cut -c1-600"
    # The params object that failed, and its requests
    obj="$(vm "grep -oE 'wl_display[@#]1.error\\(zwp_linux_buffer_params_v1[@#][0-9]+' /tmp/ws-${backend}.log | head -n 1 | grep -oE '[0-9]+\$'")"
    echo "failing params object: ${obj:-none found}"
    vm "grep -nE 'wl_display[@#]1.error' /tmp/ws-${backend}.log | head -n 5 | cut -c1-600"
    if [[ -n "${obj}" ]]; then
        vm "grep -nE 'zwp_linux_buffer_params_v1[@#]${obj}[.(]|zwp_linux_buffer_params_v1[@#]${obj}[,)]' /tmp/ws-${backend}.log | tail -n 12 | cut -c1-600"
        vm "grep -nE -B3 'create_params\\(.*zwp_linux_buffer_params_v1[@#]${obj}' /tmp/ws-${backend}.log | tail -n 8 | cut -c1-600"
    fi
done

if [[ -S "${WORK}/vnc.sock" ]]; then
    section "resize"
    vm "pgrep -u ${DEMO_USER} -af sterenn-vm-display"
    echo "resize 1600x900: $(resize_window 1600x900 25 2>&1)"
    sleep 3
    echo "resize back 1920x1080: $(resize_window 1920x1080 25 2>&1)"
    sleep 5
    try_overview after-resize
else
    echo "no VNC: no resize step"
fi

section "scale"
as_user "/usr/libexec/sterenn-tools --display large"
sleep 5
as_user "/usr/libexec/sterenn-tools --display normal"
sleep 5
try_overview after-scale

section "restart cosmic-workspaces"
vm "pkill -u ${DEMO_USER} -x cosmic-workspac"
sleep 10
try_overview after-restart

section "full user journal (workspaces, panics)"
vm "journalctl -b _UID=\$(id -u ${DEMO_USER}) --no-pager -o short-monotonic \
    | grep -iE 'workspac|panic|abort|cosmic-comp|output' | tail -n 120"
vm "coredumpctl info --no-pager 2>&1 | grep -E 'PID|Command Line|Signal|#[0-9]+ ' | head -n 80"
echo "Done"
