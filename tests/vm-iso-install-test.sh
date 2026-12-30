#!/usr/bin/bash
# ISO install test: installs Sterenn OS from the live ISO with its Anaconda
# installer (a kickstart that keeps the ISO's own settings) on an empty
# virtual disk, then boots it with Secure Boot and checks what a person sees.
# Usage: tests/vm-iso-install-test.sh <iso> <image to follow> <output dir>
#   EXPECTED_VERSION: the version in the ISO
#   ENCRYPT=1: an encrypted disk, its passphrase typed at start in the
#     installer's layout. With 4 GB of memory and 2 processors
#   WINDOWS=1: a second disk with a Windows (NTFS) partition, left alone, the
#     clock in local time, the ISO on a USB stick and "Basic Graphics Mode"
#   NVIDIA=1: a card like NVIDIA's, the installer must choose its edition
# Needs: qemu-system-x86_64, OVMF, xorriso, mtools, sfdisk, socat, openssh-client, jq, KVM, mkntfs, sbverify.
set -euo pipefail
trap 'echo "::error::Command failed at line ${LINENO}: ${BASH_COMMAND}"' ERR

ISO="$(realpath "$1")"
IMAGE_REF="$2"
OUT="$(realpath -m "$3")"
: "${EXPECTED_VERSION:?The version of the image in the ISO is not given}"
# shellcheck source=tests/vm-lib.sh
source "$(dirname "$0")/vm-lib.sh"

# The installer's choices, checked on the installed system: a keyboard
# layout with a variant (Swiss French) and a language with a 24-hour clock
KS_LANG=fr_CH.UTF-8
KS_XLAYOUT="ch (fr)"
INSTALL_TIMEOUT=7200
# Typed at the start as a Swiss keyboard types it: its "z" is the US "y"
# key, so the disk only opens if the prompt uses the layout chosen in the
# installer, as a person with that keyboard needs
LUKS_PASSPHRASE=sterenn2026z
errors=0
error() { echo "::error::$*"; errors=1; }

ssh-keygen -q -t ed25519 -N '' -f "${WORK}/id_ed25519"
pubkey="$(cat "${WORK}/id_ed25519.pub")"

# 1. Boot the live ISO the way a PC boots it from a USB stick: firmware with
# Secure Boot on, then the ISO's own signed shim, GRUB and kernel. The test
# boots a copy of the ISO whose GRUB menu adds a serial console and SSH to the
# kernel arguments and shortens the menu timeout. The signed files are
# untouched. GRUB's menu is in the ISO and in its EFI partition (FAT), and
# both copies are edited. The SSH key reaches root through a systemd
# credential (QEMU SMBIOS), the live system has no password to log in with.
log "Preparing a copy of ${ISO##*/} with a serial console and SSH"
mkdir -p "${WORK}/iso"
# Its menu, in each place where the ISO has it
menus=()
for menu in /boot/grub2/grub.cfg /EFI/BOOT/grub.cfg /EFI/fedora/grub.cfg; do
    copy="${WORK}/iso/${menu//\//-}"
    xorriso -osirrox on -indev "${ISO}" -extract "${menu}" "${copy}" 2>/dev/null || true
    [[ -f "${copy}" ]] || continue
    chmod u+w "${copy}"
    sed -i -E -e 's/^set timeout=.*/set timeout=1/' \
        -e '/^[[:space:]]*linux /{s/ (quiet|rhgb)( |$)/\2/g; s/ (quiet|rhgb)( |$)/\2/g; s/ *$/ console=tty0 console=ttyS0,115200 systemd.wants=sshd.service/}' \
        "${copy}"
    grep -q 'systemd.wants=sshd.service' "${copy}" || fail "Could not edit the ISO's ${menu}"
    menus+=(-map "${copy}" "${menu}")
done
menu="${WORK}/iso/-EFI-BOOT-grub.cfg"
[[ -f "${menu}" ]] || fail "No boot menu in the ISO"
live_args="$(awk '$1 == "linux" { $1 = ""; $2 = ""; print; exit }' "${menu}" | xargs)"
[[ "${live_args}" == *root=live:* ]] || fail "No live boot entry in the ISO's grub.cfg"
echo "Live boot arguments: ${live_args}"
LIVE_ISO="${WORK}/live.iso"
xorriso -indev "${ISO}" -outdev "${LIVE_ISO}" -boot_image any replay "${menus[@]}" 2>&1 | grep -vE 'UPDATE :' || true
# The EFI partition, addressed by its byte offset for mtools
esp_start="$(sfdisk --json "${LIVE_ISO}" 2>/dev/null | jq -r \
    '.partitiontable.partitions[] | select(.type == "C12A7328-F81F-11D2-BA4B-00A0C93EC93B") | .start' | head -n 1)"
[[ -n "${esp_start}" ]] || fail "No EFI partition in ${ISO##*/}"
esp="${LIVE_ISO}@@$(( esp_start * 512 ))"
for folder in BOOT fedora; do
    if mdir -i "${esp}" "::/EFI/${folder}/grub.cfg" >/dev/null 2>&1; then
        mcopy -o -i "${esp}" "${menu}" "::/EFI/${folder}/grub.cfg"
    fi
done
mcopy -n -i "${esp}" ::/EFI/BOOT/grub.cfg - | grep -q 'systemd.wants=sshd.service' \
    || fail "Could not edit grub.cfg in the ISO's EFI partition"

# Who signed the first program that starts: a computer whose firmware knows
# none of these certificates refuses the USB stick (guide, "The computer does
# not start")
mcopy -n -i "${esp}" ::/EFI/BOOT/BOOTX64.EFI "${WORK}/iso/shim.efi" || error "No BOOTX64.EFI in the ISO"
signers="$(sbverify --list "${WORK}/iso/shim.efi" 2>/dev/null \
    | sed -n '/^image signature issuers/,/^image signature certificates/s|^ - .*/CN=||p' | sort -u | paste -sd '|' || true)"
log "The ISO's shim is signed with: ${signers:-unknown}"
[[ -n "${signers}" ]] || error "The ISO's shim has no signature that could be read"

# The smallest disk the welcome accepts without a red mark
truncate -s 40G "${WORK}/disk.raw"
# WINDOWS=1: Windows on a second disk, an NTFS partition as its installer
# makes one (vdb, after the install's disk)
windows_disk=()
if [[ -n "${WINDOWS:-}" ]]; then
    truncate -s 1G "${WORK}/windows.raw"
    printf 'label: gpt\nstart=2048, type=EBD0A0A2-B9E5-4433-87C0-68B6B72699C7, name="Basic data partition"\n' \
        | sfdisk -q "${WORK}/windows.raw"
    sectors="$(sfdisk --json "${WORK}/windows.raw" | jq '.partitiontable.partitions[0].size')"
    truncate -s "$(( sectors * 512 ))" "${WORK}/windows.ntfs"
    mkntfs -q -F -Q -s 512 -p 2048 -H 255 -S 63 -L Windows "${WORK}/windows.ntfs" 2>/dev/null
    dd if="${WORK}/windows.ntfs" of="${WORK}/windows.raw" bs=512 seek=2048 conv=notrunc,sparse status=none
    rm -f "${WORK}/windows.ntfs"
    # shellcheck disable=SC2054 # QEMU options are comma-separated
    windows_disk=(-drive "file=${WORK}/windows.raw,format=raw,if=virtio")
fi
# The ISO written to a USB stick: the firmware finds its EFI partition in the
# partition table, not in the CD's boot catalog
# shellcheck disable=SC2054 # QEMU options are comma-separated
usb_stick=(-device qemu-xhci,id=xhci -drive "file=${LIVE_ISO},format=raw,if=none,id=stick,readonly=on"
    -device usb-storage,bus=xhci.0,drive=stick,removable=true)
# One of the two installs on the smallest computer the website names (4 GB):
# the live session keeps its changes in memory while the installer runs
export VM_MEMORY=12288 VM_CPUS=4 VM_SERIAL=serial-live.log
[[ -z "${ENCRYPT:-}" ]] || export VM_MEMORY=4096 VM_CPUS=2
VM_EXTRA_ARGS=(-smbios "type=11,value=io.systemd.credential:ssh.authorized_keys.root=${pubkey}" "${windows_disk[@]}")
if [[ -n "${WINDOWS:-}" ]]; then
    VM_EXTRA_ARGS+=("${usb_stick[@]}")
else
    export VM_CDROM="${LIVE_ISO}"
fi
vm_start
vm_wait_ssh no-ssh-live
vm 'cat /proc/cmdline; findmnt -n -o SOURCE,FSTYPE /run/rootfsbase || true'
live_sb="$(vm 'mokutil --sb-state' 2>&1 || true)"
echo "Live session: ${live_sb}"
grep -q 'SecureBoot enabled' <<< "${live_sb}" || error "The live ISO did not start with Secure Boot on (${live_sb})"

# The language screen comes before the live desktop
# (iso_files/live/sterenn-live-start.sh). French is picked with the keyboard
# alone, as a person who reads no English would: the list's first row
# (Deutsch), then three rows down. The screen's first guess, from the
# country, comes within five seconds of its start.
mkdir -p "${OUT}/${SHOTS}"
language_screen=""
if wait_for 300 "pgrep -f '^/usr/libexec/sterenn-tour --live-start' || pgrep -x cosmic-panel" \
    && vm "pgrep -f '^/usr/libexec/sterenn-tour --live-start'" >/dev/null 2>&1; then
    language_screen=1
    sleep 15
    screenshot "${SHOTS}/00-language-screen"
    for _ in $(seq 10); do monitor "sendkey up"; sleep 0.2; done
    for _ in 1 2 3; do monitor "sendkey down"; sleep 0.2; done
    sleep 2
    screenshot "${SHOTS}/00-language-screen-french"
    monitor "sendkey ret"
else
    echo "::notice::The ISO has no language screen yet"
fi

# The live desktop, as it opens for a person trying Sterenn OS
if wait_for 300 'pgrep -x cosmic-panel'; then
    sleep 30
else
    warning "The live session did not start a COSMIC desktop"
    vm 'ps -o pid,ppid,etime,stat,wchan:20,args -u liveuser
        journalctl -b --no-pager -o short-monotonic _UID="$(id -u liveuser)" + SYSLOG_IDENTIFIER=greetd | tail -n 60' || true
fi
screenshot "${SHOTS}/00-live-session"
# The live session starts as one from the login screen does (start-cosmic,
# see iso_files/configure_live_iso.sh)
live_desktop="$(vm "tr '\\0' '\\n' < /proc/\$(pgrep -u liveuser -x cosmic-panel | head -n 1)/environ" \
    | sed -n 's/^XDG_CURRENT_DESKTOP=//p' || true)"
[[ "${live_desktop}" == COSMIC ]] \
    || error "Live session: XDG_CURRENT_DESKTOP is '${live_desktop}', not COSMIC: it did not start through start-cosmic"
# The language and keyboard chosen on the screen: the desktop, systemd's
# environment (the installer's language), the system's settings and the
# installer's keyboard (its %pre, configure_live_iso.sh)
if [[ -n "${language_screen}" ]]; then
    live_lang="$(vm "tr '\\0' '\\n' < /proc/\$(pgrep -u liveuser -x cosmic-panel | head -n 1)/environ" \
        | sed -n 's/^LANG=//p' || true)"
    echo "Language of the live desktop: ${live_lang}"
    [[ "${live_lang}" == fr_*.UTF-8 ]] \
        || error "Live session: the desktop's LANG is '${live_lang}', not the French chosen on the language screen"
    user_env="$(vm 'runuser -u liveuser -- env XDG_RUNTIME_DIR=/run/user/$(id -u liveuser) systemctl --user show-environment' || true)"
    grep -qx "LANG=${live_lang}" <<< "${user_env}" \
        || error "Live session: systemd's user environment does not have LANG=${live_lang}, the installer would start in English"
    grep -q '^LANGUAGE=' <<< "${user_env}" \
        && error "Live session: systemd's user environment has a LANGUAGE that outweighs LANG"
    vm 'localectl status' || true
    system_layout="$(vm "localectl status | sed -n 's/^ *X11 Layout: //p'" || true)"
    cosmic_layout="$(vm "sed -n 's/.*layout: \"\\([^\"]*\\)\".*/\\1/p' ~liveuser/.config/cosmic/com.system76.CosmicComp/v1/xkb_config" || true)"
    echo "Keyboard of the live session: ${cosmic_layout:-none} (COSMIC), ${system_layout:-none} (system)"
    [[ -n "${system_layout}" && "${cosmic_layout}" == "${system_layout}" ]] \
        || error "Live session: COSMIC's keyboard (${cosmic_layout:-none}) is not the system's (${system_layout:-none})"
    installer_keyboard="$(vm /usr/libexec/sterenn-live-keyboard || true)"
    echo "The installer's keyboard: ${installer_keyboard}"
    [[ "${installer_keyboard}" == "keyboard --xlayouts='${system_layout}"* ]] \
        || error "Live session: the installer is not given the keyboard chosen (${installer_keyboard:-nothing})"
fi
# Room for apps tried in the live session: the system's overlay and memory
vm "df -h --output=target,size,avail / /run; grep MemAvailable /proc/meminfo" || true
# The terminal's welcome banner, as the live session's first terminal prints it
live_banner="$(banner_check liveuser)"
echo "${live_banner}"
while IFS= read -r line; do
    [[ "${line}" == "FAIL "* ]] && error "Live session: ${line#FAIL }"
done <<< "${live_banner}"
# The dock's flatpaks (Firefox) that come in the ISO, for the installer to
# copy to the disk (none in an older ISO)
live_flatpaks="$(vm 'flatpak list --system --app --columns=application' || true)"
echo "Flatpaks in the live session: ${live_flatpaks//$'\n'/ }"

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
            warning "The live session found no time zone: the installer falls back on its own lookup"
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
autopart${ENCRYPT:+ --encrypted --passphrase=${LUKS_PASSPHRASE}}
user --name=${DEMO_USER} --password=${DEMO_PASSWORD} --plaintext --groups=wheel --gecos=Sterenn
# Only for the test: SSH for the checks (the key reaches root through a
# systemd credential at boot, see step 3), boot messages on the serial log
services --enabled=sshd
bootloader --append="console=tty0 console=ttyS0,115200${WINDOWS:+ nomodeset}"
# A text-mode install would make the system boot to a text console. The
# graphical installer a person uses boots it to the login screen
xconfig --startxonboot
poweroff

# NVIDIA edition: the test cannot answer the blue screen that asks to enroll
# the driver's Secure Boot key at the first boot, so withdraw the request,
# once noted for the checks.
%post --nochroot
logs="\${ANA_INSTALL_PATH:-/mnt/sysroot}/var/log/anaconda"
mkdir -p "\${logs}"
mokutil --list-new > "\${logs}/queued-key.txt" 2>&1 || :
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
# The computer's devices as they are, and one more with NVIDIA=1: the oldest
# card that its driver supports
edition="$(vm /usr/libexec/sterenn-live-edition)" || error "sterenn-live-edition failed"
[[ -z "${edition}" ]] || error "The installer would choose the NVIDIA edition without its card"
if [[ -n "${NVIDIA:-}" ]]; then
    vm 'set -e
        card=/run/test-devices/0000:7f:00.0
        mkdir -p "${card}"
        for device in /sys/bus/pci/devices/*; do ln -s "$(readlink -f "${device}")" /run/test-devices/; done
        echo 0x10de > "${card}/vendor"
        echo 0x030000 > "${card}/class"
        cp /usr/share/sterenn/nvidia-oldest-card "${card}/device"
        mount --bind /run/test-devices /sys/bus/pci/devices'
    [[ "$(vm /usr/libexec/sterenn-live-edition)" == -nvidia ]] || error "The installer does not see the NVIDIA card"
fi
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
minutes=$(( (SECONDS - started) / 60 ))
log "Install finished in ${minutes} minutes"
# The live tour says "in ten to thirty minutes" (tour_pages.rs)
(( minutes <= 30 )) || warning "The install took ${minutes} minutes: the live tour says ten to thirty"

# Types the passphrase at the prompt of the encrypted disk, as a person does
# (on the keyboard: the boot screen asks there). The prompt shows on the
# serial console too. Without it after 2 minutes, typed once all the same.
# A refused passphrase asks again: 3 tries.
unlock_disk() {
    local started=${SECONDS} typed=0 asked
    until vm true 2>/dev/null; do
        (( SECONDS - started > 600 )) && return 1
        asked="$(grep -aci 'passphrase' "${OUT}/${VM_SERIAL}" || true)"
        if (( asked > typed || (typed == 0 && SECONDS - started > 120) )); then
            (( typed < 3 )) || return 1
            log "Typing the disk passphrase (prompt ${asked} on the serial console)"
            sleep 2
            type_text "$(tr yz zy <<< "${LUKS_PASSPHRASE}")"
            monitor "sendkey ret"
            typed=$(( asked > typed ? asked : typed + 1 ))
        fi
        sleep 5
    done
}

# The passphrase opened the disk the first time it was typed: a prompt in
# another layout would refuse it, and a person would think they forgot it
# Usage: check_first_try <when>
check_first_try() {
    local refused
    echo "Prompts on the serial console:"
    grep -ai 'passphrase' "${OUT}/${VM_SERIAL}" | tail -n 5 || true
    refused="$(vm "journalctl -b -q --no-pager -o short-monotonic -g 'passphrase incorrect|with specified passphrase'" || true)"
    [[ -z "${refused}" ]] || error "The prompt refused the disk's passphrase $1: ${refused}"
}

# 3. Boot the installed system as the firmware chooses (the boot entry made by
# the installer), with Secure Boot still on and the ISO still in the drive or
# the USB port
# The SSH key reaches root through the same systemd credential as in the live
# session and the boot test (systemd-tmpfiles writes /root/.ssh with its
# SELinux labels). Since Fedora 45 the installed system did not accept the
# key the kickstart's sshkey command wrote (no SSH within 10 minutes, login
# prompt on the serial console), and people never install with that command.
export VM_MEMORY=4096 VM_CPUS=2 VM_SERIAL=serial.log
vm_start
if [[ -n "${ENCRYPT:-}" ]]; then
    unlock_disk || { screenshot no-unlock; tail -n 50 "${OUT}/${VM_SERIAL}" || true;
        fail "The encrypted disk was not unlocked at start: no passphrase prompt, or it refused the passphrase (typed in the layout chosen in the installer)"; }
fi
vm_wait_ssh no-ssh-installed
# The first start takes nomodeset away and restarts by itself, once
if [[ -n "${WINDOWS:-}" ]]; then
    if ! wait_for 300 "! grep -qw nomodeset /proc/cmdline"; then
        error "\"Basic Graphics Mode\" outlives the installation"
    elif ! vm "journalctl -k -b -1 -g 'Command line:.* nomodeset'" >/dev/null; then
        error "The first start had no nomodeset: \"Basic Graphics Mode\" is not tried"
    fi
fi
echo "Kernel command line: $(vm 'cat /proc/cmdline' || true)"
vm 'cp -r /var/log/anaconda /tmp/anaconda-logs && chmod -R a+rX /tmp/anaconda-logs' || true
mkdir -p "${OUT}/anaconda"
vm 'tar -cz -C /tmp/anaconda-logs .' | tar -xz -C "${OUT}/anaconda" 2>/dev/null || true

# 4. Checks of the installed system
# The installer used the Sterenn OS profile (iso_files/configure_live_iso.sh:
# btrfs layout, no network spoke...), matched on VARIANT_ID in os-release
grep -q "The 'sterenn' profile is detected" "${OUT}"/anaconda/anaconda.log 2>/dev/null \
    || error "The installer did not use the Sterenn OS profile: $(grep -ho "The '[^']*' profile is detected" "${OUT}"/anaconda/anaconda.log 2>/dev/null || echo 'anaconda.log missing')"
# The driver's key waits for the blue screen with the NVIDIA edition only
queued="$(cat "${OUT}/anaconda/queued-key.txt" 2>/dev/null || true)"
if [[ -z "${queued}" ]]; then
    error "The keys queued by the installer are unknown"
elif grep -q '^\[key ' <<< "${queued}"; then
    [[ -n "${NVIDIA:-}" ]] || error "The installer asks to allow NVIDIA's key without its edition"
elif [[ -n "${NVIDIA:-}" ]]; then
    error "The installer did not queue the key of NVIDIA's driver: ${queued}"
fi
if vm 'findmnt -n -o SOURCE /run/rootfsbase' >/dev/null 2>&1; then
    fail "The live ISO booted again instead of the installed system"
fi
booted="$(vm_status | jq -r '.status.booted.image.image | "\(.transport) \(.image)"')"
[[ "${booted}" == "registry ${IMAGE_REF}" ]] \
    || error "The installed system follows '${booted}', not 'registry ${IMAGE_REF}': updates would not come from GHCR"
version="$(vm_status | jq -r '.status.booted.image.version // empty')"
[[ "${version}" == "${EXPECTED_VERSION}" ]] \
    || error "The installed system runs version '${version}', not ${EXPECTED_VERSION} (the image in the ISO)"
vm_check_system installed || errors=1
vm_check_tuning installed || errors=1

# The dock's flatpaks are there from the first login: copied from the ISO,
# not installed by the first boot (flatpak-preinstall.service), which can
# end after the login and leave blank icons in the dock until then. (with
# WINDOWS=1 this is the second start, and only ENCRYPT=1 tells the first one)
if [[ -n "${live_flatpaks}" ]]; then
    btime="$(vm "awk '/^btime/ { print \$2 }' /proc/stat")"
    for app in ${live_flatpaks}; do
        deployed="$(vm "stat -c %Y /var/lib/flatpak/app/${app}/current/active/deploy" 2>/dev/null || true)"
        if [[ -z "${deployed}" ]]; then
            error "${app} came in the ISO but is not on the installed system"
        elif (( deployed >= btime )); then
            error "${app} was installed by the first boot, not copied from the ISO"
        fi
    done
    # In the language chosen in the installer
    lang="${KS_LANG%%_*}"
    vm "test -d /var/lib/flatpak/runtime/org.mozilla.firefox.Locale/x86_64/stable/active/files/${lang}" \
        || warning "Firefox came without its '${lang}' translation"
else
    echo "::notice::The ISO has no flatpaks yet: the dock's apps come with the first boot"
fi

fstype="$(vm 'findmnt -n -o FSTYPE /sysroot' || true)"
[[ "${fstype}" == btrfs ]] || error "The system is on '${fstype}', not btrfs"
# Compression chosen by the installer profile, applied at boot by
# sterenn-root-mount-options.service. An image published before that
# service (a pull request testing it) gets the script from this checkout,
# as does one whose service still ran with the other services: a remount
# started at the same time could take the compression back.
compressed() { vm 'findmnt -n -o OPTIONS /var | grep -q compress=zstd:1'; }
if ! vm 'systemctl cat sterenn-root-mount-options.service' >/dev/null 2>&1; then
    echo "::notice::The installed image has no sterenn-root-mount-options.service yet: running the script of this checkout"
    vm 'bash -s' < "$(dirname "$0")/../system_files/usr/libexec/sterenn-root-mount-options" || true
elif ! compressed && ! vm 'systemctl show -P DefaultDependencies sterenn-root-mount-options.service | grep -qx no'; then
    warning "The installed image applies the compression with the other services and lost it: running the script of this checkout"
    vm 'journalctl -b -k --no-pager -o short-monotonic | grep -E "BTRFS.*compression"' || true
    vm 'bash -s' < "$(dirname "$0")/../system_files/usr/libexec/sterenn-root-mount-options" || true
fi
if ! compressed; then
    error "btrfs compression (compress=zstd:1) is not active"
    # The kernel's btrfs lines say when the options changed, and the mounts
    # around them what changed them
    vm 'systemctl status --no-pager sterenn-root-mount-options.service; journalctl -b --no-pager -o short-monotonic | grep -E "root-mount-options|\.mount|Remount|remount|BTRFS" | tail -n 60' || true
fi
vm 'findmnt -n -o FSTYPE /var/home | grep -qx btrfs' || error "/var/home is not on btrfs"
if [[ -n "${ENCRYPT:-}" ]]; then
    vm 'lsblk -n -o TYPE | grep -qx crypt' || error "The disk is not encrypted although the installer was asked to"
    check_first_try "at the first start"
fi
vm 'cat /etc/fstab; findmnt -o TARGET,SOURCE,FSTYPE,OPTIONS -R /sysroot; findmnt /; findmnt /var; findmnt /var/home; lsblk -f' || true

# The time zone the installer started on
expected_zone="${live_zone:-Europe/Zurich}"
zone="$(vm 'timedatectl show --property=Timezone --value' || true)"
[[ "${zone}" == "${expected_zone}" ]] \
    || error "The installed system uses the time zone '${zone}', not ${expected_zone}"
# With no Windows on the computer, the hardware clock counts in UTC: in
# local time, the clock would be off by the time zone until the network sets
# it. With Windows (WINDOWS=1), in local time as Windows counts, when the
# installer was given the live session's time zone (the kickstart's own
# keeps UTC otherwise). Its partition stays as it was.
expected_rtc=no
if [[ -n "${WINDOWS:-}" ]]; then
    vm 'lsblk -nro FSTYPE,LABEL /dev/vdb1' | grep -qx 'ntfs Windows' \
        || error "The install changed the Windows partition of the second disk"
    if [[ -n "${live_zone}" ]]; then
        expected_rtc=yes
    else
        warning "No time zone from the live session: the clock with Windows beside was not tested"
    fi
fi
local_rtc="$(vm 'timedatectl show --property=LocalRTC --value' || true)"
[[ "${local_rtc}" == "${expected_rtc}" ]] \
    || error "The installed system reads its hardware clock with LocalRTC=${local_rtc}, not ${expected_rtc}"

# Keyboard layout and clock format from the installer, given to COSMIC by
# sterenn-user-defaults before the login screen
vm 'localectl status' || true
xkb="$(vm "cat ~${DEMO_USER}/.config/cosmic/com.system76.CosmicComp/v1/xkb_config" || true)"
echo "xkb_config of ${DEMO_USER}: ${xkb}"
grep -q 'layout: "ch"' <<< "${xkb}" && grep -q 'variant: "fr"' <<< "${xkb}" \
    || error "COSMIC did not get the keyboard layout chosen in the installer (${KS_XLAYOUT})"
# The login screen's own copy, which its password field types with
xkb="$(vm 'cat ~cosmic-greeter/.config/cosmic/com.system76.CosmicComp/v1/xkb_config' || true)"
grep -q 'layout: "ch"' <<< "${xkb}" && grep -q 'variant: "fr"' <<< "${xkb}" \
    || error "The login screen did not get the keyboard layout chosen in the installer (${KS_XLAYOUT})"
[[ "$(vm "cat ~${DEMO_USER}/.config/cosmic/com.system76.CosmicAppletTime/v1/military_time" || true)" == true ]] \
    || error "COSMIC did not get the 24-hour clock of ${KS_LANG}"
vm "id -nG ${DEMO_USER} | grep -qw wheel" || error "The user made in the installer is not an administrator"
# The first steps tour opens at this user's first login (images that have it)
if vm "test -f /etc/xdg/autostart/io.github.sterenn_os.FirstSteps.desktop"; then
    vm "test -e ~${DEMO_USER}/.config/sterenn/first-steps-pending" \
        || error "The user made in the installer will not get the first steps tour"
fi

# The first update check, as uupd runs it: while the followed tag still
# serves the image of the ISO, there is nothing to download. bootc alone
# offers it again, as the installer pulled no image by that tag.
found=""
if raw="$(vm 'timeout 300 bootc upgrade --check')"; then
    echo "${raw}"
    found="$(sed -n 's/^  Digest: //p' <<<"${raw}" | head -n 1)"
else
    warning "bootc upgrade --check failed on the installed system"
fi
if [[ -n "${found}" && "${found}" == "$(vm_booted_digest)" ]]; then
    if vm "grep -q 'the one running' /usr/libexec/sterenn-bootc"; then
        check="$(vm 'timeout 300 /usr/libexec/sterenn-bootc upgrade --check' || true)"
        [[ "${check}" == *"No changes in:"* ]] \
            || error "The first update check offers the installed version again: ${check}"
    else
        echo "::notice::The installed image offers its own version again at its first update check (fixed in newer images)"
    fi
fi

# The user made in the installer can log in. Only one screenshot: the full
# desktop tour already runs in the boot test of every build (vm-boot-test.sh).
if demo_user && demo_login 01-login-failed; then
    sleep 30
    screenshot "${SHOTS}/01-installed-desktop"
else
    error "The user made in the installer could not log in"
fi
demo_journal

# With a child account, the boot menu is locked, on this disk's own /boot.
# The starts below show that it still starts by itself.
child=""
if vm 'test -e /usr/lib/systemd/system/sterenn-boot-menu@.service'; then
    child=lea
    rules='{"limit":{"enabled":false,"weekdays":120,"weekend":120},"bedtime":{"enabled":false,"start":1230,"end":420},"web_filter":true}'
    vm "printf '%s\n%s\n' ${DEMO_PASSWORD} '${rules}' \
            | /usr/libexec/sterenn-parental-helper add-child ${child} 'Léa'" \
        || error "sterenn-parental-helper could not add a child"
    boot_menu_locked || error "The boot menu is not locked, or /boot can be written (above)"
else
    log "The boot menu's lock is not tested: this image does not have it"
fi

# 5. The only administrator forgot the password (the guide's steps, family.txt
# "forgot-password"): sterenn-reset-password in the live session gives a new
# one, which the installed system's login screen then takes. The ISO is
# started first this time, as a person picks the USB stick in the boot menu.
power_off() {
    vm 'systemctl poweroff' || true
    local i
    for i in $(seq 60); do vm_running || return 0; sleep 5; done
    fail "The virtual machine did not power off ($1)"
}
# (letters that are the same keys in the US layout and the installer's)
NEW_PASSWORD=sterennagain
password_in() { vm "awk -F: '\$1 == \"${DEMO_USER}\" { print \$2 }' $1"; }
forgotten="$(password_in /etc/shadow)" || true
log "Forgotten password: the live session again"
power_off "installed system"
unset VM_CDROM
VM_EXTRA_ARGS=(-smbios "type=11,value=io.systemd.credential:ssh.authorized_keys.root=${pubkey}"
    "${usb_stick[@]},bootindex=0" "${windows_disk[@]}")
export VM_SERIAL=serial-reset.log
vm_start
vm_wait_ssh no-ssh-live-reset
vm 'findmnt -n -o SOURCE /run/rootfsbase' >/dev/null \
    || fail "The installed system started instead of the live session"
# (the first of the accounts, when there is a child)
reset="$(printf '%s\n' ${ENCRYPT:+"${LUKS_PASSPHRASE}"} ${child:+1} "${NEW_PASSWORD}" "${NEW_PASSWORD}" \
    | vm sterenn-reset-password 2>&1)" || true
echo "${reset}"
grep -q "^Done: ${DEMO_USER} " <<<"${reset}" || error "sterenn-reset-password did not set a new password"
power_off "live session"
# The installed system without the ISO
VM_EXTRA_ARGS=(-smbios "type=11,value=io.systemd.credential:ssh.authorized_keys.root=${pubkey}" "${windows_disk[@]}")
export VM_SERIAL=serial-after-reset.log
vm_start
if [[ -n "${ENCRYPT:-}" ]]; then
    unlock_disk || fail "The encrypted disk was not unlocked after the password reset"
fi
vm_wait_ssh no-ssh-after-reset
[[ -z "${ENCRYPT:-}" ]] || check_first_try "after the password reset"
[[ -n "${forgotten}" && "$(password_in /etc/shadow-)" == "${forgotten}" ]] \
    || error "The accounts' passwords from before the reset are not kept beside the new ones"
DEMO_PASSWORD="${NEW_PASSWORD}"
if demo_user && demo_login 02-login-new-password; then
    log "The new password opens the session"
else
    error "The password set from the live session does not open the session"
fi

# 6. The versions' names in the boot menu, in the installer's language, on
# this disk's own /boot, before and after what an update does
if vm 'test -e /usr/lib/systemd/system/sterenn-boot-names.service'; then
    names=("version actuelle du" "version précédente du" "version plus récente du" "version plus ancienne du")
    boot_names_right "${names[@]}" || error "The boot menu does not name the installed version (above)"
    if stage_same_version; then
        power_off "installed system, with an update"
        export VM_SERIAL=serial-after-update.log
        vm_start
        if [[ -n "${ENCRYPT:-}" ]]; then
            unlock_disk || fail "The encrypted disk was not unlocked after the update"
        fi
        vm_wait_ssh no-ssh-after-update
        names_after_a_stop "${names[@]}" || error "An update does not come with its name in the boot menu (above)"
    else
        error "The update could not be prepared"
    fi
else
    log "The names in the boot menu are not tested: this image does not have them"
fi

(( errors == 0 )) || fail "ISO install test failed (see the logs and screenshots in the artifacts)"
log "ISO install test passed: ${ISO##*/} installed and booted"
