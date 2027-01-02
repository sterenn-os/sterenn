#!/usr/bin/bash
# The files image-builder looks for in the live image: the signed boot
# loaders in /boot/efi, and an initramfs that starts from the ISO.
set -euxo pipefail

mkdir -p /boot/efi
cp -R /usr/lib/efi/*/*/EFI /boot/efi
# The whole folder goes on the ISO's EFI partition: with shim's fallback
# program in it, a computer would write boot entries instead of starting.
# GRUB takes its place.
cp /boot/efi/EFI/fedora/grubx64.efi /boot/efi/EFI/BOOT/fbx64.efi
kernel="$(rpm -q kernel-core --queryformat '%{evr}.%{arch}\n' | tail -n 1)"
mkdir -p "$(realpath -m /root)"
DRACUT_NO_XATTR=1 dracut --zstd --reproducible --no-hostonly --kver "${kernel}" \
    --add "dmsquash-live dmsquash-live-autooverlay" --force \
    "/usr/lib/modules/${kernel}/initramfs.img"
