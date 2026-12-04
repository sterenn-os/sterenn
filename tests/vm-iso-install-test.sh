#!/usr/bin/bash
# ISO install test: boots the live ISO in a virtual machine with an empty
# disk and installs Sterenn OS with the live session's Anaconda installer
# (a kickstart that keeps the ISO's own installer settings). Then boots the
# installed system, Secure Boot on, and checks it the way a person would see
# it: clean boot, image followed for updates, btrfs layout, time zone,
# keyboard layout and clock format chosen in the installer, the installer's
# user able to log in.
#
# Usage: tests/vm-iso-install-test.sh <iso> <image ref> <output dir>
#   <image ref>: the image installed systems should follow (e.g. ...:stable)
#   EXPECTED_VERSION: the version of the image in the ISO, when known
# Needs: qemu-system-x86_64, OVMF, xorriso, mtools, sfdisk, socat, openssh-client, jq, KVM.
set -euo pipefail
trap 'echo "::error::Command failed at line ${LINENO}: ${BASH_COMMAND}"' ERR

ISO="$(realpath "$1")"
IMAGE_REF="$2"
OUT="$(realpath -m "$3")"
# shellcheck source=tests/vm-lib.sh
source "$(dirname "$0")/vm-lib.sh"

# The installer's choices, checked on the installed system: a keyboard
# layout with a variant (Swiss French) and a language with a 24-hour clock
KS_LANG=fr_CH.UTF-8
KS_XLAYOUT="ch (fr)"
INSTALL_TIMEOUT=7200
errors=0
error() { echo "::error::$*"; errors=1; }

ssh-keygen -q -t ed25519 -N '' -f "${WORK}/id_ed25519"
pubkey="$(cat "${WORK}/id_ed25519.pub")"

# 1. Boot the live ISO the way a PC boots it from a USB stick: firmware with
# Secure Boot on, then the ISO's own signed shim, GRUB and kernel. The test
# boots a copy of the ISO whose GRUB menu adds a serial console and SSH to the
# kernel arguments and shortens the menu timeout; the signed files are
# untouched. GRUB's menu is in the ISO and in its EFI partition (FAT), and
# both copies are edited. The SSH key reaches root through a systemd
# credential (QEMU SMBIOS), the live system has no password to log in with.
log "Preparing a copy of ${ISO##*/} with a serial console and SSH"
mkdir -p "${WORK}/iso"
xorriso -osirrox on -indev "${ISO}" -extract /boot/grub/grub.cfg "${WORK}/iso/grub.cfg" 2>/dev/null
live_args="$(awk '$1 == "linux" { $1 = ""; $2 = ""; print; exit }' "${WORK}/iso/grub.cfg" | xargs)"
[[ "${live_args}" == *root=live:* ]] || fail "No live boot entry in the ISO's grub.cfg"
echo "Live boot arguments: ${live_args}"
sed -E -e 's/^set timeout=.*/set timeout=1/' \
    -e '/^[[:space:]]*linux /{s/ (quiet|rhgb)( |$)/\2/g; s/ (quiet|rhgb)( |$)/\2/g; s/ *$/ console=tty0 console=ttyS0,115200 systemd.wants=sshd.service/}' \
    "${WORK}/iso/grub.cfg" > "${WORK}/iso/grub-test.cfg"
grep -q 'systemd.wants=sshd.service' "${WORK}/iso/grub-test.cfg" || fail "Could not edit the ISO's grub.cfg"
LIVE_ISO="${WORK}/live.iso"
xorriso -indev "${ISO}" -outdev "${LIVE_ISO}" -boot_image any replay \
    -map "${WORK}/iso/grub-test.cfg" /boot/grub/grub.cfg \
    -map "${WORK}/iso/grub-test.cfg" /EFI/BOOT/grub.cfg \
    -map "${WORK}/iso/grub-test.cfg" /EFI/BOOT/BOOT.conf 2>&1 | grep -vE 'UPDATE :' || true
# The EFI partition, addressed by its byte offset for mtools
esp_start="$(sfdisk --json "${LIVE_ISO}" 2>/dev/null | jq -r \
    '.partitiontable.partitions[] | select(.type == "C12A7328-F81F-11D2-BA4B-00A0C93EC93B") | .start' | head -n 1)"
[[ -n "${esp_start}" ]] || fail "No EFI partition in ${ISO##*/}"
esp="${LIVE_ISO}@@$(( esp_start * 512 ))"
for f in grub.cfg BOOT.conf; do
    if mdir -i "${esp}" "::/EFI/BOOT/${f}" >/dev/null 2>&1; then
        mcopy -o -i "${esp}" "${WORK}/iso/grub-test.cfg" "::/EFI/BOOT/${f}"
    fi
done
mcopy -n -i "${esp}" ::/EFI/BOOT/grub.cfg - | grep -q 'systemd.wants=sshd.service' \
    || fail "Could not edit grub.cfg in the ISO's EFI partition"

# The smallest disk the welcome accepts without a red mark
truncate -s 40G "${WORK}/disk.raw"
export VM_CDROM="${LIVE_ISO}" VM_MEMORY=12288 VM_CPUS=4 VM_SERIAL=serial-live.log
# A tablet to click on the live session's panel (pointer in vm-lib.sh)
VM_EXTRA_ARGS=(-smbios "type=11,value=io.systemd.credential:ssh.authorized_keys.root=${pubkey}"
    -device virtio-tablet-pci)
vm_start
vm_wait_ssh no-ssh-live
vm 'cat /proc/cmdline; findmnt -n -o SOURCE,FSTYPE /run/rootfsbase || true'
live_sb="$(vm 'mokutil --sb-state' 2>&1 || true)"
echo "Live session: ${live_sb}"
grep -q 'SecureBoot enabled' <<< "${live_sb}" || error "The live ISO did not start with Secure Boot on (${live_sb})"

# The live desktop, as it opens for a person trying Sterenn OS
mkdir -p "${OUT}/${SHOTS}"
if wait_for 300 'pgrep -x cosmic-panel'; then
    sleep 30
else
    echo "::warning::The live session did not start a COSMIC desktop"
fi
screenshot "${SHOTS}/00-live-session"
# The live session starts as one from the login screen does (start-cosmic,
# see iso_files/configure_live_iso.sh)
live_desktop="$(vm "tr '\\0' '\\n' < /proc/\$(pgrep -u liveuser -x cosmic-panel | head -n 1)/environ" \
    | sed -n 's/^XDG_CURRENT_DESKTOP=//p' || true)"
[[ "${live_desktop}" == COSMIC ]] \
    || error "Live session: XDG_CURRENT_DESKTOP is '${live_desktop}', not COSMIC: it did not start through start-cosmic"
# DEBUG (temporary): how the compositor found the graphics card
vm 'journalctl -b -o short-monotonic --no-pager _COMM=cosmic-comp | head -n 40
    journalctl -b -o short-monotonic --no-pager -k | grep -iE "drm|virtio.gpu|simpledrm|fb0|fbcon" | head -n 30
    journalctl -b -o short-monotonic --no-pager -u cosmic-greeter -u plymouth-quit -u plymouth-quit-wait \
        -u livesys -u livesys-late -u systemd-udev-settle | head -n 40
    ls -l /dev/dri/by-path; grep -H . /sys/class/drm/card*/device/boot_vga' || true
# The panel's Workspaces button opens the overview in the live session too,
# whose session livesys starts in its own way (it logs the live user in)
workspaces_shot liveuser 00-live-workspaces
for problem in ${DESKTOP_PROBLEMS[@]+"${DESKTOP_PROBLEMS[@]}"}; do
    error "Live session: ${problem}"
done

# DEBUG (temporary, removed before merge): how the live session started,
# and the overview from Super+W, before and after a screen size change as
# sterenn-vm-display makes in a VM window
vm 'loginctl list-sessions --no-legend
    for s in $(loginctl list-sessions --no-legend | awk "{print \$1}"); do
        loginctl show-session "$s" -p Name -p Type -p Class -p Service -p State -p Desktop; done
    head -n 40 /etc/greetd/*.toml 2>/dev/null; cat /etc/sysconfig/livesys 2>/dev/null
    ls /usr/libexec/livesys/sessions.d/ 2>/dev/null; cat /usr/libexec/livesys/sessions.d/livesys-cosmic 2>/dev/null
    ps -o pid,ppid,etimes,args -u liveuser | cut -c 1-200
    journalctl -b _UID=$(id -u liveuser) --no-pager -o short-monotonic \
        | grep -iE "workspaces|cosmic-session|panic|segfault|panel-button" | tail -n 60
    coredumpctl list --no-pager 2>/dev/null | tail -n 20
    ls -l /dev/dri
    tr "\0" "\n" < /proc/$(pgrep -u liveuser -x cosmic-panel | head -n 1)/environ | sort' || true
debug_overview_key() {
    local label="$1" change
    screenshot "debug-${label}-before"
    monitor "sendkey meta_l-w"
    sleep 4
    screenshot "${SHOTS}/debug-${label}"
    change="$(python3 -I - "${OUT}/debug-${label}-before.png" "${OUT}/${SHOTS}/debug-${label}.png" <<'EOF_DEBUG' || true
import sys
from PIL import Image, ImageChops, ImageStat

before, after = (Image.open(path).convert("L") for path in sys.argv[1:3])
box = (0, 60, before.width, before.height)
print(before.size, round(ImageStat.Stat(ImageChops.difference(before.crop(box), after.crop(box))).mean[0], 2))
EOF_DEBUG
)"
    echo "::notice::DEBUG overview from Super+W (${label}): size and screen change ${change}"
    monitor "sendkey esc"
    sleep 2
}
debug_overview_key key-1920
live_uid="$(vm 'id -u liveuser')"
live_env="XDG_RUNTIME_DIR=/run/user/${live_uid} WAYLAND_DISPLAY=$(vm "ls /run/user/${live_uid} | grep -E '^wayland-[0-9]+\$' | head -n 1")"
live_output="$(vm "runuser -u liveuser -- env ${live_env} wlr-randr --json | jq -r '.[0].name'" || true)"
echo "DEBUG live output: ${live_output}"
vm "runuser -u liveuser -- env ${live_env} wlr-randr --output ${live_output} --custom-mode 1600x900" || true
sleep 5
debug_overview_key key-1600
vm "runuser -u liveuser -- env ${live_env} wlr-randr --output ${live_output} --custom-mode 1920x1080" || true
sleep 5
debug_overview_key key-back-1920
DESKTOP_PROBLEMS=()
workspaces_shot liveuser debug-click-after-resize
echo "::notice::DEBUG click after the size change: ${DESKTOP_PROBLEMS[*]:-overview opened}"
vm 'journalctl -b _UID=$(id -u liveuser) --no-pager -o short-monotonic \
    | grep -iE "workspaces|panic|segfault" | tail -n 30; coredumpctl list --no-pager 2>/dev/null | tail -n 5' || true

# The live session's time zone, found from the network with Fedora's GeoIP
# service: the installer starts on it. That service is outside Sterenn OS,
# so no answer from it is only a warning.
live_zone=""
if vm 'systemctl cat sterenn-live-timezone.service' >/dev/null 2>&1; then
    wait_for 180 '! systemctl is-active --quiet sterenn-live-timezone.service' || true
    vm 'journalctl -b -u sterenn-live-timezone.service --no-pager -o cat' || true
    if vm 'systemctl is-failed --quiet sterenn-live-timezone.service'; then
        error "sterenn-live-timezone.service failed in the live session"
    fi
    live_zone="$(vm 'timedatectl show --property=Timezone --value' || true)"
    case "${live_zone}" in
        "" | UTC | Etc/UTC)
            echo "::warning::The live session found no time zone: the installer falls back on its own lookup"
            live_zone=""
            ;;
        *) echo "Time zone of the live session: ${live_zone}" ;;
    esac
else
    echo "::notice::The ISO has no sterenn-live-timezone.service yet"
fi

# 2. Automated install. The kickstart includes the installer settings of the
# live ISO (iso_files/configure_live_iso.sh), then gives the answers a person
# would give in the installer. The time zone comes before those settings: a
# person keeps the one the installer offers, the live session's, and
# Europe/Zurich only stays when the live session found none.
cat > "${WORK}/ks.cfg" <<EOF
timezone Europe/Zurich --utc
%include /usr/share/anaconda/interactive-defaults.ks

lang ${KS_LANG}
keyboard --xlayouts='${KS_XLAYOUT}'
ignoredisk --only-use=vda
zerombr
clearpart --all --initlabel --disklabel=gpt
# The profile's layout (btrfs with /, /home and /var)
autopart
user --name=${DEMO_USER} --password=${DEMO_PASSWORD} --plaintext --groups=wheel --gecos=Sterenn
# Only for the test: SSH for the checks (the key reaches root through a
# systemd credential at boot, see step 3), boot messages on the serial log
services --enabled=sshd
bootloader --append="console=tty0 console=ttyS0,115200"
# A text-mode install would make the system boot to a text console; the
# graphical installer a person uses boots it to the login screen
xconfig --startxonboot
poweroff

# NVIDIA image: the test cannot answer the blue screen that asks to enroll
# the driver's Secure Boot key at the first boot, so withdraw the request.
%post --nochroot
mokutil --revoke-import 2>/dev/null || :
%end
EOF
# The installer shortcut runs liveinst, which restarts as root and starts
# Anaconda's graphical interface in the live user's session, with
# --liveinst. In that mode Anaconda only reads interactive-defaults.ks and
# never runs unattended, so here it runs in text mode without --liveinst,
# with the kickstart above: same installer settings, payload, storage and
# post-install scripts. Its own session bus (it inhibits the screensaver on
# one) keeps it away from the live desktop.
cat > "${WORK}/install.sh" <<'EOF'
#!/usr/bin/bash
unset WAYLAND_DISPLAY DISPLAY
anaconda-cleanup anaconda || true
exec dbus-run-session -- anaconda --cmdline --kickstart=/root/ks.cfg
EOF
vm 'cat > /root/ks.cfg' < "${WORK}/ks.cfg"
vm 'cat > /root/install.sh && chmod +x /root/install.sh' < "${WORK}/install.sh"

collect_live_logs() {
    mkdir -p "${OUT}/anaconda-live"
    vm 'tar -cz -C / root/install.log root/ks.cfg $(cd / && ls -d tmp/*.log tmp/anaconda-tb-* 2>/dev/null)' \
        | tar -xz -C "${OUT}/anaconda-live" 2>/dev/null || true
    vm 'journalctl -b --no-pager' > "${OUT}/journal-live.log" 2>/dev/null || true
    # Shown in the job log too, as artifacts are not always at hand
    vm 'for f in /root/install.log /tmp/anaconda.log /tmp/program.log /tmp/storage.log /tmp/packaging.log; do
            [ -f "$f" ] && { echo "== $f"; tail -n 40 "$f"; }; done; ls /tmp/anaconda-tb-* 2>/dev/null' || true
}

log "Installing from the live ISO"
started=${SECONDS}
vm 'systemd-run --unit=sterenn-install --service-type=exec \
    -p StandardOutput=file:/root/install.log -p StandardError=file:/root/install.log \
    /root/install.sh'
# Anaconda powers the virtual machine off when the install succeeds
last_progress=""
last_stats=${SECONDS}
while vm_running; do
    if (( SECONDS - started > INSTALL_TIMEOUT )); then
        screenshot install-timeout
        collect_live_logs
        fail "The install did not finish within $((INSTALL_TIMEOUT / 60)) minutes"
    fi
    state="$(vm 'systemctl show -p ActiveState --value sterenn-install' 2>/dev/null || true)"
    if [[ "${state}" == failed || "${state}" == inactive ]]; then
        sleep 30  # a successful install powers off right after Anaconda exits
        vm_running || break
        screenshot install-failed
        collect_live_logs
        fail "The installer stopped without powering off (unit ${state}): the install failed, see anaconda-live in the artifacts"
    fi
    # An installer error: show its traceback before Anaconda powers the
    # machine off and the live session's logs are lost
    if vm 'ls /tmp/anaconda-tb-* >/dev/null 2>&1 || grep -q "running handleException" /tmp/anaconda.log' 2>/dev/null; then
        sleep 20  # let Anaconda finish writing the traceback
        screenshot install-error
        collect_live_logs
        vm 'for f in /tmp/anaconda-tb-*; do [ -f "$f" ] && { echo "== $f"; head -n 120 "$f"; }; done' || true
        fail "The installer hit an error, see the traceback above and anaconda-live in the artifacts"
    fi
    progress="$(vm 'tail -n 1 /tmp/anaconda.log' 2>/dev/null | cut -c 1-200 || true)"
    if [[ -n "${progress}" && "${progress}" != "${last_progress}" ]]; then
        echo "[$(( (SECONDS - started) / 60 )) min] ${progress}"
        last_progress="${progress}"
    fi
    # Every 5 minutes: is the image deploy writing to the disk, or stuck?
    if (( SECONDS - last_stats >= 300 )); then
        last_stats=${SECONDS}
        echo "[$(( (SECONDS - started) / 60 )) min] $(vm 'echo "written: $(df -BM --output=used /mnt/sysimage 2>/dev/null | tail -n 1)"; \
            free -m | awk "/^Mem/ { print \"memory used/available MB: \" \$3 \"/\" \$7 }"; \
            ps -eo pcpu,stat,etime,args --sort=-pcpu | head -n 4 | cut -c 1-160; \
            dmesg | grep -iE "oom|hung task|blocked for" | tail -n 3' 2>/dev/null || true)"
    fi
    sleep 20
done
log "Install finished in $(( (SECONDS - started) / 60 )) minutes"

# 3. Boot the installed system as the firmware chooses (the boot entry made by
# the installer), with Secure Boot still on and the ISO still in the drive
# The SSH key reaches root through the same systemd credential as in the live
# session and the boot test (systemd-tmpfiles writes /root/.ssh with its
# SELinux labels). Since Fedora 45 the installed system did not accept the
# key the kickstart's sshkey command wrote (no SSH within 10 minutes, login
# prompt on the serial console), and people never install with that command.
VM_EXTRA_ARGS=(-smbios "type=11,value=io.systemd.credential:ssh.authorized_keys.root=${pubkey}")
export VM_MEMORY=4096 VM_CPUS=2 VM_SERIAL=serial.log
vm_start
vm_wait_ssh no-ssh-installed
vm 'cp -r /var/log/anaconda /tmp/anaconda-logs && chmod -R a+rX /tmp/anaconda-logs' || true
mkdir -p "${OUT}/anaconda"
vm 'tar -cz -C /tmp/anaconda-logs .' | tar -xz -C "${OUT}/anaconda" 2>/dev/null || true

# 4. Checks of the installed system
# The installer used the Sterenn OS profile (iso_files/configure_live_iso.sh:
# btrfs layout, no network spoke...), matched on VARIANT_ID in os-release
grep -q "The 'sterenn' profile is detected" "${OUT}"/anaconda/anaconda.log 2>/dev/null \
    || error "The installer did not use the Sterenn OS profile: $(grep -ho "The '[^']*' profile is detected" "${OUT}"/anaconda/anaconda.log 2>/dev/null || echo 'anaconda.log missing')"
if vm 'findmnt -n -o SOURCE /run/rootfsbase' >/dev/null 2>&1; then
    fail "The live ISO booted again instead of the installed system"
fi
booted="$(vm 'bootc status --json' | jq -r '.status.booted.image.image | "\(.transport) \(.image)"')"
[[ "${booted}" == "registry ${IMAGE_REF}" ]] \
    || error "The installed system follows '${booted}', not 'registry ${IMAGE_REF}': updates would not come from GHCR"
if [[ -n "${EXPECTED_VERSION:-}" ]]; then
    version="$(vm 'bootc status --json' | jq -r '.status.booted.image.version // empty')"
    [[ "${version}" == "${EXPECTED_VERSION}" ]] \
        || error "The installed system runs version '${version}', not ${EXPECTED_VERSION} (the image in the ISO)"
fi
vm_check_system installed || errors=1
vm_check_tuning installed || errors=1

fstype="$(vm 'findmnt -n -o FSTYPE /sysroot' || true)"
[[ "${fstype}" == btrfs ]] || error "The system is on '${fstype}', not btrfs"
# Compression chosen by the installer profile, applied at boot by
# sterenn-root-mount-options.service. An image published before that
# service (a pull request testing it) gets the script from this checkout.
if ! vm 'systemctl cat sterenn-root-mount-options.service' >/dev/null 2>&1; then
    echo "::notice::The installed image has no sterenn-root-mount-options.service yet: running the script of this checkout"
    vm 'bash -s' < "$(dirname "$0")/../system_files/usr/libexec/sterenn-root-mount-options" || true
fi
if ! vm 'findmnt -n -o OPTIONS /var | grep -q compress=zstd:1'; then
    error "btrfs compression (compress=zstd:1) is not active"
    vm 'systemctl status --no-pager sterenn-root-mount-options.service; journalctl -b --no-pager -o short-monotonic | grep -E "root-mount-options|var.mount|Remount|remount" | tail -n 40' || true
fi
vm 'findmnt -n -o FSTYPE /var/home | grep -qx btrfs' || error "/var/home is not on btrfs"
vm 'cat /etc/fstab; findmnt -o TARGET,SOURCE,FSTYPE,OPTIONS -R /sysroot; findmnt /; findmnt /var; findmnt /var/home; lsblk -f' || true

# The time zone the installer started on
expected_zone="${live_zone:-Europe/Zurich}"
zone="$(vm 'timedatectl show --property=Timezone --value' || true)"
[[ "${zone}" == "${expected_zone}" ]] \
    || error "The installed system uses the time zone '${zone}', not ${expected_zone}"

# Keyboard layout and clock format from the installer, given to COSMIC by
# sterenn-user-defaults before the login screen
vm 'localectl status' || true
xkb="$(vm "cat ~${DEMO_USER}/.config/cosmic/com.system76.CosmicComp/v1/xkb_config" || true)"
echo "xkb_config of ${DEMO_USER}: ${xkb}"
grep -q 'layout: "ch"' <<< "${xkb}" && grep -q 'variant: "fr"' <<< "${xkb}" \
    || error "COSMIC did not get the keyboard layout chosen in the installer (${KS_XLAYOUT})"
[[ "$(vm "cat ~${DEMO_USER}/.config/cosmic/com.system76.CosmicAppletTime/v1/military_time" || true)" == true ]] \
    || error "COSMIC did not get the 24-hour clock of ${KS_LANG}"
vm "id -nG ${DEMO_USER} | grep -qw wheel" || error "The user made in the installer is not an administrator"
# The first steps tour opens at this user's first login (images that have it)
if vm "test -f /etc/xdg/autostart/io.github.sterenn_os.FirstSteps.desktop"; then
    vm "test -e ~${DEMO_USER}/.config/sterenn/first-steps-pending" \
        || error "The user made in the installer will not get the first steps tour"
fi

vm 'timeout 300 bootc upgrade --check' \
    || echo "::warning::bootc upgrade --check failed on the installed system"

# The user made in the installer can log in. Only one screenshot: the full
# desktop tour already runs in the boot test of every build (vm-boot-test.sh).
if demo_user && demo_login 01-login-failed; then
    sleep 30
    screenshot "${SHOTS}/01-installed-desktop"
else
    error "The user made in the installer could not log in"
fi
demo_journal

(( errors == 0 )) || fail "ISO install test failed (see the logs and screenshots in the artifacts)"
log "ISO install test passed: ${ISO##*/} installed and booted"
