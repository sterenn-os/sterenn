#!/usr/bin/bash
# Trial: the files image-builder expects in the image (its generic-iso
# contract): signed boot loaders in /boot/efi, and an initramfs that can
# start from the ISO.
set -euxo pipefail

mkdir -p /boot/efi
cp -r /usr/lib/efi/*/*/EFI /boot/efi
# titanoboa copies the whole folder: with shim's fallback program in it, the
# ISO would write boot entries instead of starting. GRUB takes its place.
cp /boot/efi/EFI/fedora/grubx64.efi /boot/efi/EFI/BOOT/fbx64.efi
kernel="$(rpm -q kernel-core --queryformat '%{evr}.%{arch}\n' | tail -n 1)"
mkdir -p "$(realpath -m /root)"
DRACUT_NO_XATTR=1 dracut --zstd --reproducible --no-hostonly --kver "${kernel}" \
    --add "dmsquash-live dmsquash-live-autooverlay" --force \
    "/usr/lib/modules/${kernel}/initramfs.img"
