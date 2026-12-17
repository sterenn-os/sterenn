#!/usr/bin/bash
# Regenerate the initramfs so added dracut configs (e.g. TPM/passkeys) take effect.
set -euox pipefail

KVER="$(rpm -q --qf '%{VERSION}-%{RELEASE}.%{ARCH}\n' kernel-core | head -n1)"
export DRACUT_NO_XATTR=1
# The initramfs keeps a copy of os-release (initrd-release). Without the
# build's version in it, the same packages give the same initramfs, and an
# update does not download it again (about 250 MB).
release=/usr/lib/os-release
cp -a "${release}" /tmp/os-release
trap 'cp -a /tmp/os-release "${release}"' EXIT
sed -i -E '/^IMAGE_VERSION=/d; s/^(VERSION|PRETTY_NAME)="(.*) \(F[^)]*\)"$/\1="\2"/' "${release}"
/usr/bin/dracut --no-hostonly --kver "${KVER}" --reproducible -v --add ostree -f "/usr/lib/modules/${KVER}/initramfs.img"
chmod 0600 "/usr/lib/modules/${KVER}/initramfs.img"
