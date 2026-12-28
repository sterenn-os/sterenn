#!/usr/bin/bash
# Fedora's newest kernel, in place of the one the base image brings and locks,
# which is as old as the base image. Fedora signs it: Secure Boot needs nothing
# more. sterenn-nvidia takes the newest one that Universal Blue has built the
# driver's modules for (35-nvidia.sh installs them). The initramfs comes later
# (60-initramfs.sh).
set -euox pipefail

packages=(kernel kernel-core kernel-modules kernel-modules-core kernel-modules-extra)
# (updates keeps the latest build only, updates-archive the ones before)
repos=(--repo=fedora --repo=updates --repo=updates-archive)
installed() { rpm -q --qf '%{VERSION}-%{RELEASE}.%{ARCH}\n' kernel-core; }
base="$(installed)"

# The base image's lock would hide the newer ones
dnf5 versionlock delete "${packages[@]}"
offered="$(dnf5 -q repoquery --refresh "${repos[@]}" --arch="$(uname -m)" \
    --qf '%{version}-%{release}.%{arch}\n' kernel-core | grep . | sort -ruV)"
modules=""
if [[ "${IMAGE_NAME}" == *-nvidia ]]; then
    command -v skopeo >/dev/null || dnf5 -y install skopeo
    modules="$(skopeo list-tags --retry-times 3 docker://ghcr.io/ublue-os/akmods-nvidia-open | jq -r '.Tags[]')"
fi

chosen="${base}"
while read -r kver; do
    # From here on, none is newer than the base image's
    [[ "$(printf '%s\n' "${base}" "${kver}" | sort -V | tail -n 1)" != "${base}" ]] || break
    if [[ "${IMAGE_NAME}" == *-nvidia ]] \
        && ! grep -qxF "main-${FEDORA_MAJOR_VERSION}-${kver}" <<< "${modules}"; then
        echo "Kernel ${kver}: no NVIDIA modules yet, trying the one before"
        continue
    fi
    chosen="${kver}"
    break
done <<< "${offered}"

if [[ "${chosen}" != "${base}" ]]; then
    # kernel-install prepares a running system's start, which an image build
    # has none of: 77 ends it at its first step (kernel-install(8))
    hook=/etc/kernel/install.d/00-image-build.install
    trap 'rm -f "${hook}"' EXIT
    install -D -m 0755 /dev/stdin "${hook}" <<< $'#!/usr/bin/bash\nexit 77'
    # The old one goes first: dnf keeps kernels side by side, an image has one
    rpm --erase --nodeps "${packages[@]}"
    rm -rf "/usr/lib/modules/${base}"
    dnf5 -y install "${repos[@]}" "${packages[@]/%/-${chosen}}"
    depmod -a "${chosen}"
fi
# No later step moves it: the driver's modules are built for this one
dnf5 versionlock add "${packages[@]}"

[[ "$(installed)" == "${chosen}" ]] || { echo "Kernel $(installed) instead of ${chosen}"; exit 1; }
echo "Kernel: ${chosen} (base image: ${base})"
