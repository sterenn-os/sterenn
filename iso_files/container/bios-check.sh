#!/usr/bin/bash
# Trial: does the ISO start on a computer without UEFI (SeaBIOS)?
# Usage: bios-check.sh <file.iso>
set -euo pipefail
iso="$1"
dir="$(mktemp -d)"
maps=()
for menu in /boot/grub/grub.cfg /boot/grub2/grub.cfg; do
    xorriso -osirrox on -indev "${iso}" -extract "${menu}" "${dir}/grub.cfg" 2>/dev/null || continue
    chmod u+w "${dir}/grub.cfg"
    sed -i -E -e 's/^set timeout=.*/set timeout=1/' -e 's/^([[:space:]]*linux .*)/\1 console=ttyS0,115200/' "${dir}/grub.cfg"
    maps+=(-map "${dir}/grub.cfg" "${menu}")
    break
done
(( ${#maps[@]} > 0 )) || { echo "No menu for a computer without UEFI"; exit 0; }
xorriso -indev "${iso}" -outdev "${dir}/copy.iso" -boot_image any replay "${maps[@]}" 2>/dev/null
for medium in cd usb; do
    drive=(-drive "file=${dir}/copy.iso,media=cdrom,readonly=on")
    [[ "${medium}" == cd ]] || drive=(-device qemu-xhci -drive "file=${dir}/copy.iso,format=raw,if=none,id=stick,readonly=on" -device usb-storage,drive=stick,removable=true)
    : > "${dir}/serial.log"
    timeout 150 qemu-system-x86_64 -machine q35,accel=kvm -cpu host -smp 2 -m 4096 -display none \
        -serial "file:${dir}/serial.log" "${drive[@]}" &
    result="does not start"
    for _ in $(seq 28); do
        sleep 5
        if grep -aq 'login:' "${dir}/serial.log"; then result="starts, up to the login prompt"; break; fi
    done
    [[ "${result}" == starts* ]] || ! grep -aq 'Linux version' "${dir}/serial.log" || result="starts the kernel only"
    echo "Without UEFI, from a ${medium}: ${result}"
    kill %% 2>/dev/null || true
    wait 2>/dev/null || true
done
