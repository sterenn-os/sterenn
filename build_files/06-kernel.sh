#!/usr/bin/bash
# Fedora's newest kernel, whole and alone: the base image has the one of the
# day it was made, without kernel-modules-extra. Fedora signs it: Secure Boot
# needs nothing more. sterenn-nvidia takes the newest one that Universal Blue
# has built the driver's modules for (35-nvidia.sh installs them), older than
# the base image's while they are not ready. The initramfs comes later
# (60-initramfs.sh).
set -euox pipefail

packages=(kernel kernel-core kernel-modules kernel-modules-core kernel-modules-extra)
repos=(--repo=fedora --repo=updates)
if [[ "${IMAGE_NAME}" == *-nvidia ]]; then
    # updates keeps the latest build only, the archive the ones before. Out of
    # reach, dnf would leave it out without a word
    repos+=(--repo=updates-archive --setopt=updates-archive.skip_if_unavailable=False)
fi
installed() { rpm -q --qf '%{VERSION}-%{RELEASE}.%{ARCH}\n' kernel-core; }
base="$(installed)"

offered="$(dnf5 -q repoquery --refresh "${repos[@]}" --arch="$(uname -m)" \
    --qf '%{version}-%{release}.%{arch}\n' kernel-core | grep . | sort -ruV)"
modules=""
if [[ "${IMAGE_NAME}" == *-nvidia ]]; then
    command -v skopeo >/dev/null || dnf5 -y install skopeo
    modules="$(skopeo list-tags --retry-times 3 docker://ghcr.io/ublue-os/akmods-nvidia-open | jq -r '.Tags[]')"
fi

chosen=""
while read -r kver; do
    if [[ "${IMAGE_NAME}" == *-nvidia ]] \
        && ! grep -qxF "main-${FEDORA_MAJOR_VERSION}-${kver}" <<< "${modules}"; then
        echo "::warning::No NVIDIA modules yet for the kernel ${kver}: ${IMAGE_NAME} takes one before it"
        continue
    fi
    chosen="${kver}"
    break
done <<< "${offered}"
[[ -n "${chosen}" ]] || { echo "None of Fedora's kernels has NVIDIA modules"; exit 1; }

# kernel-install prepares a running system's start, which an image build
# has none of: 77 ends it at its first step (kernel-install(8))
hook=/etc/kernel/install.d/00-image-build.install
trap 'rm -f "${hook}"' EXIT
install -D -m 0755 /dev/stdin "${hook}" <<< $'#!/usr/bin/bash\nexit 77'
if [[ "${chosen}" != "${base}" ]]; then
    # The old one goes first: dnf keeps kernels side by side, an image has one
    readarray -t old < <(rpm -qa --qf '%{NAME}\n' "${packages[@]}")
    rpm --erase --nodeps "${old[@]}"
    rm -rf "/usr/lib/modules/${base}"
fi
dnf5 -y install "${repos[@]}" "${packages[@]/%/-${chosen}}"
depmod -a "${chosen}"
# (a list of its symbols that only a boot partition has a use for)
rm -f /boot/symvers-*

[[ "$(installed)" == "${chosen}" ]] || { echo "Kernel $(installed) instead of ${chosen}"; exit 1; }
echo "Kernel: ${chosen} (base image: ${base})"
