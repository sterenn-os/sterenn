#!/usr/bin/bash
# NVIDIA proprietary driver, only for the sterenn-nvidia image.
#
# The open kernel modules (Turing / GTX 16xx and newer) come prebuilt from
# ghcr.io/ublue-os/akmods-nvidia-open, built for the exact kernel of the
# image (06-kernel.sh picks one that has them) and signed with the Universal
# Blue akmods key. The kernel itself stays Fedora's, signed by Fedora, so
# Secure Boot works once that key is enrolled as a Machine Owner Key:
# `ujust enroll-secure-boot-key`, which imports
# /etc/pki/akmods/certs/akmods-ublue.der (certs/public_key.der of
# ublue-os/akmods).
set -euox pipefail

if [[ "${IMAGE_NAME}" != *-nvidia ]]; then
    echo "Not an NVIDIA image, nothing to do"
    exit 0
fi

# The modules must match the kernel of the image: pick the akmods build for it
# rather than the latest one, so a newer kernel in akmods cannot break the build.
KVER="$(rpm -q --qf '%{VERSION}-%{RELEASE}.%{ARCH}\n' kernel-core | head -n1)"
AKMODS_IMAGE="ghcr.io/ublue-os/akmods-nvidia-open:main-${FEDORA_MAJOR_VERSION}-${KVER}"

command -v skopeo >/dev/null || dnf5 -y install skopeo
# skopeo checks the Universal Blue signature of the modules image: the
# policy (system_files/etc/containers/policy.json) requires it for
# ghcr.io/ublue-os, with the signatures attached in the registry
jq -e '.transports.docker."ghcr.io/ublue-os"[0].type == "sigstoreSigned"' /etc/containers/policy.json
grep -rqs 'use-sigstore-attachments: true' /etc/containers/registries.d/ublue-os.yaml
skopeo copy --retry-times 3 "docker://${AKMODS_IMAGE}" dir:/tmp/akmods-nvidia
# The image holds a single layer with rpms/{kmods,nvidia,ublue-os}
NVIDIA_TARGZ="$(jq -r '.layers[].digest' </tmp/akmods-nvidia/manifest.json | cut -d : -f 2)"
mkdir -p /tmp/akmods-nvidia-layer
tar -xzf "/tmp/akmods-nvidia/${NVIDIA_TARGZ}" -C /tmp/akmods-nvidia-layer
AKMODNV_PATH=/tmp/akmods-nvidia-layer/rpms
find "${AKMODNV_PATH}"

# Fedora's Go build of the container toolkit conflicts with NVIDIA's own
dnf5 config-manager setopt excludepkgs=golang-github-nvidia-container-toolkit

# The driver's repositories (negativo17.org) have one server and dnf's own
# tries all come within a second: wait for an answer, 10 minutes at most
dnf5 -y install "${AKMODNV_PATH}"/ublue-os/ublue-os-nvidia-addons-*.rpm
for try in {1..10}; do
    dnf5 --repo='fedora-nvidia*' --repo=nvidia-container-toolkit makecache && break
    if (( try == 10 )); then
        echo "The NVIDIA repositories do not answer" >&2
        exit 1
    fi
    sleep 60
done

# Universal Blue's install script, shipped with the modules: installs the
# driver, the modules, egl-wayland, libva-nvidia-driver and the container
# toolkit, checks the module and driver versions match, forces the nvidia
# modules into the initramfs and enables the CDI and persistenced services.
# No 32-bit libraries (MULTILIB=0): Steam and games come as flatpaks.
# IMAGE_NAME=base: no GNOME/KDE-specific extras.
# shellcheck disable=SC2097,SC2098 # the path is set above. The script reads it from its environment
IMAGE_NAME=base AKMODNV_PATH="${AKMODNV_PATH}" MULTILIB=0 \
    "${AKMODNV_PATH}/ublue-os/nvidia-install.sh"
# It adds a repository for a program of other desktops, and turns it off in
# dnf's own settings, which rpm-ostree does not read
rm -f /etc/yum.repos.d/_copr*:ublue-os:staging.repo /etc/dnf/vendors.d/*_copr*:ublue-os:staging.conf
dnf5 config-manager unsetopt copr:copr.fedorainfracloud.org:ublue-os:staging.enabled

# Three of these packages lack their license: the modules, the firmware (under
# the driver's) and the settings, whose SELinux module comes from dgx-selinux
install -Dpm 0644 -t /usr/share/licenses/kmod-nvidia /ctx/build_files/nvidia/open-gpu-kernel-modules/COPYING
install -Dpm 0644 -t /usr/share/licenses/nvidia-kmod-common /usr/share/licenses/nvidia-driver/LICENSE
install -Dpm 0644 -t /usr/share/licenses/ublue-os-nvidia-addons /ctx/build_files/nvidia/dgx-selinux/LICENSE

# Some CUDA/NVML tools look for the unversioned library
ln -sf libnvidia-ml.so.1 /usr/lib64/libnvidia-ml.so

# Kernel arguments applied by bootc on install and on switch: keep nouveau
# away, enable kernel modesetting (needed by Wayland compositors such as
# cosmic-comp) and skip the firmware framebuffer driver so it does not linger
# as a second, unaccelerated display.
mkdir -p /usr/lib/bootc/kargs.d
cat > /usr/lib/bootc/kargs.d/00-nvidia.toml <<'EOF'
kargs = ["rd.driver.blacklist=nouveau", "modprobe.blacklist=nouveau", "nvidia-drm.modeset=1", "initcall_blacklist=simpledrm_platform_driver_init"]
EOF

# A card that NVIDIA's driver does not take (older than those it supports, or
# its key not allowed yet with Secure Boot on) would leave the screen without
# a driver: nouveau takes it. By its name, which the settings above let
# through, once NVIDIA's own (loaded before udev starts) had its turn. From
# the initramfs, for the passphrase of an encrypted disk to show.
cat > /usr/lib/udev/rules.d/85-sterenn-nouveau.rules <<'EOF'
ACTION=="add", SUBSYSTEM=="pci", ATTR{vendor}=="0x10de", ATTR{class}=="0x03*", RUN+="/usr/bin/sh -c '[ -e %S%p/driver ] || exec modprobe nouveau'"
EOF
echo 'install_items+=" /usr/lib/udev/rules.d/85-sterenn-nouveau.rules "' \
    > /usr/lib/dracut/dracut.conf.d/90-sterenn-nouveau.conf

# Flatpak NVIDIA GL extensions matching the driver, installed at boot
systemctl enable sterenn-nvidia-flatpak-gl.service

rm -rf /tmp/akmods-nvidia /tmp/akmods-nvidia-layer
