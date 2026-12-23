#!/usr/bin/bash
# Helpers of the switch rehearsal (vm-switch-install.sh, vm-switch-test.sh):
# another bootc system with a GNOME desktop, used, then switched to Sterenn OS
# and back. Source it after vm-lib.sh.

DEMO_NAME=Alex
KS_LANG=fr_CH.UTF-8
KS_XLAYOUT="ch (fr)"
LUKS_PASSPHRASE=sterenn2026z

# Root's SSH key, given at each start through a systemd credential
ssh_credential() {
    # shellcheck disable=SC2034 # read by vm_start
    VM_EXTRA_ARGS=(-smbios "type=11,value=io.systemd.credential:ssh.authorized_keys.root=$(cat "${WORK}/id_ed25519.pub")"
        -device virtio-tablet-pci "$@")
}

# The image's kernel is signed with Universal Blue's key: enrolled in the
# firmware's variables (MokList), as the person does on the blue screen of the
# first boot
enroll_key() {
    local der="${WORK}/akmods.der" pem="${WORK}/akmods.pem" vars=/usr/share/OVMF/OVMF_VARS_4M.ms.fd
    curl -fsSL --retry 5 -o "${der}" https://raw.githubusercontent.com/ublue-os/akmods/main/certs/public_key.der
    openssl x509 -inform DER -in "${der}" -out "${pem}"
    openssl x509 -in "${pem}" -noout -subject -enddate
    virt-fw-vars -i "${vars}" -o "${WORK}/vars.fd" \
        --add-mok 605dab50-e046-4300-abb6-3dd810dd8b23 "${pem}"
}

# Types the disk's passphrase: with the layout chosen in the installer first,
# then as a US keyboard, and says which one opened the disk
unlock_disk() {
    local started=${SECONDS} typed=0 asked text
    until vm true 2>/dev/null; do
        (( SECONDS - started > 600 )) && return 1
        asked="$(grep -aci 'passphrase' "${OUT}/${VM_SERIAL:-serial.log}" || true)"
        if (( asked > typed || (typed == 0 && SECONDS - started > 120) )); then
            (( typed < 4 )) || return 1
            text="$(tr yz zy <<< "${LUKS_PASSPHRASE}")"
            (( typed == 2 )) && text="${LUKS_PASSPHRASE}"
            screenshot "luks-prompt-${VM_STAGE:-boot}-${typed}"
            log "Typing the disk passphrase, try $((typed + 1)) ($( (( typed == 2 )) && echo US || echo 'Swiss French') keys)"
            type_text "${text}"
            monitor "sendkey ret"
            typed=$(( asked > typed ? asked : typed + 1 ))
        fi
        sleep 5
    done
}

boot_wait() { # stage name
    VM_STAGE="$1"
    [[ -z "${ENCRYPT:-}" ]] || unlock_disk || { screenshot "no-unlock-$1"; fail "$1: the encrypted disk was not unlocked"; }
    vm_wait_ssh "no-ssh-$1"
}

vm_reboot() { # stage name
    local old new deadline=$((SECONDS + 900))
    old="$(vm cat /proc/sys/kernel/random/boot_id)"
    log "Rebooting: $1"
    : > "${OUT}/${VM_SERIAL:-serial.log}"
    vm 'systemctl reboot' || true
    # (SSH goes away before the prompt of the next start)
    sleep 15
    boot_wait "$1"
    until new="$(vm cat /proc/sys/kernel/random/boot_id 2>/dev/null)" && [[ "${new}" != "${old}" ]]; do
        (( SECONDS > deadline )) && { screenshot "no-reboot-$1"; fail "$1: no reboot"; }
        sleep 5
    done
}

power_off() {
    vm 'sync; systemctl poweroff' || true
    local i
    for i in $(seq 90); do vm_running || return 0; sleep 2; done
    fail "The virtual machine did not power off"
}

started_up() { # label
    local state
    state="$(vm 'timeout 1200 systemctl is-system-running --wait' 2>/dev/null)" || true
    echo "$1: system state ${state}"
    vm 'systemctl --failed --no-legend --plain' || true
}

# A program in the test user's session, whichever desktop it runs
as_demo() {
    printf 'cd\n%s\n' "$1" | vm "cat > /tmp/as-demo.sh; cd /; runuser -u ${DEMO_USER} -- env XDG_RUNTIME_DIR=/run/user/\$(id -u ${DEMO_USER}) \
        DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/\$(id -u ${DEMO_USER})/bus WAYLAND_DISPLAY=wayland-0 \
        HOME=/home/${DEMO_USER} bash -l /tmp/as-demo.sh < /dev/null"
}

# The same windows before and after: Files (from the image) and an editor
# (a Flatpak), side by side with the dock and the panel
window_shot() { # screenshot name
    as_demo 'setsid -f nautilus --new-window ~/Documents >/dev/null 2>&1 </dev/null
        sleep 6; setsid -f gnome-control-center system >/dev/null 2>&1 </dev/null' || true
    sleep 14
    screenshot "${SHOTS}/$1"
    as_demo 'pkill -f nautilus; pkill -f gnome-control-center; true' || true
    sleep 2
}

# Which systems the disk holds, in the order of the boot menu
systems() {
    echo "::group::Systems on the disk: $1"
    vm 'ostree admin status; bootc status --format=humanreadable; df -h /boot / | cat; du -sh /boot/ostree/* | cat' || true
    echo "::endgroup::"
    echo "Systems, $1: $(vm 'rpm-ostree status --json' | jq -r '.deployments[] | "\(if .booted then "*" else "" end)\(."container-image-reference" // .origin | sub(".*/"; "")) \(.version)\(if .pinned then " pinned" else "" end)\(if .staged then " staged" else "" end)"' | tr '\n' '|')"
}
booted_image() { vm 'bootc status --json' | jq -r '.status.booted.image.image.image'; }

# GDM: Enter picks the first account, then its password
gnome_login() { # screenshot name
    local try
    mkdir -p "${OUT}/${SHOTS}"
    wait_for 180 "pgrep -x gnome-shell" || { screenshot "${SHOTS}/$1-no-gdm"; return 1; }
    sleep 20
    screenshot "${SHOTS}/$1-gdm"
    for try in 1 2; do
        monitor "sendkey ret"
        sleep 4
        type_text "${DEMO_PASSWORD}"
        sleep 1
        monitor "sendkey ret"
        if wait_for 90 "pgrep -u ${DEMO_USER} -x gnome-shell"; then
            sleep 40
            # (the overview of the first seconds closes)
            monitor "sendkey esc"
            sleep 5
            screenshot "${SHOTS}/$1-desktop"
            return 0
        fi
        screenshot "${SHOTS}/$1-try${try}"
        monitor "sendkey esc"
        sleep 5
    done
    echo "::error::$1: no GNOME session"
    vm 'journalctl -b -u gdm --no-pager -n 60' || true
    return 1
}

# Everything a switch could change, as text files in ${OUT}/state-<label>
snapshot_state() {
    local dir="${OUT}/state-$1"
    mkdir -p "${dir}"
    vm 'cat > /root/state.sh' < "${TESTS_DIR}/vm-switch-state.sh"
    vm "DEMO_USER=${DEMO_USER} bash /root/state.sh < /dev/null" > "${dir}.tar.gz" 2> "${dir}/errors.txt" \
        || echo "::warning::state $1: the script ended with an error"
    tar -xzf "${dir}.tar.gz" -C "${dir}" && rm -f "${dir}.tar.gz"
    echo "State $1: $(find "${dir}" -type f | wc -l) files, $(wc -l < "${dir}/home.txt") lines of the home folder"
}

state_diff() { # before after file [lines]
    echo "::group::$3: $1 to $2"
    diff -U0 "${OUT}/state-$1/$3" "${OUT}/state-$2/$3" | grep -vE '^(@@|---|\+\+\+)' | head -n "${4:-200}" || true
    echo "::endgroup::"
}

# The results in the job's log, as text
results_in_log() {
    echo "::group::RESULTS"
    (cd "${OUT}" && tar -cJ --exclude=./disk --exclude='*.png' --exclude='journal-*' --exclude='serial*' . | base64 -w 200 | sed 's/^/RESULT:/')
    echo "::endgroup::"
    local f
    for f in "${OUT}"/"${SHOTS}"/*.png "${OUT}"/*.png; do
        [[ -f "${f}" ]] || continue
        python3 -I -c 'import sys; from PIL import Image; i = Image.open(sys.argv[1]).convert("RGB"); i.thumbnail((1100, 1100)); i.save(sys.argv[2], quality=62)' \
            "${f}" "${WORK}/shot.jpg" || continue
        echo "::group::SHOT ${f##*/}"
        base64 -w 200 "${WORK}/shot.jpg" | sed "s|^|SHOT:${f##*/}:|"
        echo "::endgroup::"
    done
}
