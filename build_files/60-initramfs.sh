#!/usr/bin/bash
# Regenerate the initramfs so added dracut configs (e.g. TPM/passkeys) take effect.
set -euox pipefail

KVER="$(rpm -q --qf '%{VERSION}-%{RELEASE}.%{ARCH}\n' kernel-core | head -n1)"

# Nouveau takes the newest version it finds of the firmware of an NVIDIA card's
# own processor (GSP). The older one, for when that one is missing, is 38 MB
# here and as much in the initramfs. Only these large files go: the newer
# version uses some of the small ones beside them. Most are links to another
# chip's, which stays as long as one chip needs it.
firmware=/usr/lib/firmware
declare -A newest=()
while IFS=/ read -r vendor chip folder file; do
    path="${firmware}/${vendor}/${chip}/${folder}/${file}.xz"
    [[ ! -s "${path}" ]] || newest["${chip}"]="$(realpath "${path}")"
done < <(modinfo -k "${KVER}" -F firmware nouveau | grep -E '^nvidia/[^/]+/gsp/gsp-[0-9.]+\.bin$' | sort -V)
[[ "${#newest[@]}" -gt 0 ]] || { echo "None of the GSP firmware that nouveau lists is there"; exit 1; }
while IFS= read -r file; do
    [[ " ${newest[*]} " == *" $(realpath -m "${file}") "* ]] || rm -v "${file}"
done < <(find "${firmware}/nvidia" -path '*/gsp/gsp-*.bin.xz')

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
