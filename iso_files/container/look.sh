#!/usr/bin/bash
# Trial: what each ISO holds, to compare the builders.
# Usage (root): look.sh <file.iso>
set -uo pipefail
iso="$1"
dir="$(mktemp -d)"
mkdir "${dir}/iso" "${dir}/live"
mount -o loop,ro "${iso}" "${dir}/iso" && mount -o loop,ro "${dir}/iso/LiveOS/squashfs.img" "${dir}/live" || exit 1
live="${dir}/live"
echo "Volume: $(blkid -o value -s LABEL "${iso}")"
echo "El Torito:"; xorriso -indev "${iso}" -report_el_torito plain 2>/dev/null | grep -E 'boot img|platform'
unsquashfs -s "${dir}/iso/LiveOS/squashfs.img" | grep -iE 'size|compression|duplicate'
du -sh "${dir}/iso"/* 2>/dev/null
echo "Packages in the live system's database: $(rpm --root "${live}" -qa 2>/dev/null | wc -l)"
echo "Images for the installer:"; jq -c '.[] | [.names, .digest]' "${live}/var/lib/containers/storage/overlay-images/images.json"
echo "SELinux labels:"
for file in usr/bin/bash usr/lib/systemd/systemd etc/shadow var/lib/flatpak; do
    echo "  ${file}: $(getfattr --absolute-names --only-values -h -n security.selinux "${live}/${file}" 2>&1 | tr -d '\0')"
done
echo "File capabilities: $(getcap "${live}/usr/bin/newuidmap" "${live}/usr/bin/ping" 2>&1 | tr '\n' ' ')"
echo "Owners: $(stat -c '%U:%G %a %n' "${live}/etc/shadow" "${live}/usr/bin/sudo" "${live}/var/lib/flatpak" | sed "s|${live}||" | tr '\n' ' ')"
echo "Media check:"; checkisomd5 --md5sumonly "${iso}" 2>&1 | head -n 5 || true
echo "Boot loaders:"; (cd "${dir}/iso" && find . -iname '*.efi' -printf '  %p %s\n' | sort)
umount "${live}" "${dir}/iso"
