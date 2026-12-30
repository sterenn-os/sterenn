#!/usr/bin/bash
# Regenerate the initramfs so added dracut configs (e.g. TPM/passkeys) take effect.
set -euox pipefail

KVER="$(rpm -q --qf '%{VERSION}-%{RELEASE}.%{ARCH}\n' kernel-core | head -n1)"

# Nouveau takes the newest version of the firmware of an NVIDIA card's own
# processor (GSP). An older one, for when that one is missing, is 38 MB here
# and as much in the initramfs. Only that file goes: the newer version uses
# some of the small ones beside it.
declare -A newest=()
while IFS=/ read -r _ chip _ file; do
    newest["${chip}"]="${file}"
done < <(modinfo -k "${KVER}" -F firmware nouveau | grep -E '^nvidia/[^/]+/gsp/gsp-[0-9.]+\.bin$' | sort -V)
[[ "${#newest[@]}" -gt 0 ]] || { echo "No GSP firmware in nouveau's list"; exit 1; }
for chip in "${!newest[@]}"; do
    gsp="/usr/lib/firmware/nvidia/${chip}/gsp"
    [[ -s "${gsp}/${newest[${chip}]}.xz" ]] || { echo "Missing: ${gsp}/${newest[${chip}]}.xz"; exit 1; }
    find "${gsp}/" -name 'gsp-*.bin.xz' ! -name "${newest[${chip}]}.xz" -print -delete
done

export DRACUT_NO_XATTR=1
# The initramfs keeps a copy of os-release (initrd-release). Without the
# build's version in it, the same packages give the same initramfs, and an
# update does not download it again (about 215 MB).
release=/usr/lib/os-release
cp -a "${release}" /tmp/os-release
trap 'cp -a /tmp/os-release "${release}"' EXIT
sed -i -E '/^IMAGE_VERSION=/d; s/^(VERSION|PRETTY_NAME)="(.*) \(F[^)]*\)"$/\1="\2"/' "${release}"
/usr/bin/dracut --no-hostonly --kver "${KVER}" --reproducible -v --add ostree -f "/usr/lib/modules/${KVER}/initramfs.img"
chmod 0600 "/usr/lib/modules/${KVER}/initramfs.img"
