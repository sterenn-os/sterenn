#!/usr/bin/bash
# Live session only: the edition for this computer, as the end of its image's
# name. "-nvidia" with a graphics card that NVIDIA's driver supports, nothing
# otherwise. The installer asks (configure_live_iso.sh). Control Center tells
# the same cards apart (build_files/first_steps/src/edition.rs).
set -euo pipefail

oldest="$(< /usr/share/sterenn/nvidia-oldest-card)"
for device in /sys/bus/pci/devices/*; do
    # Class 0x03xxxx: display controller (VGA, 3D)
    [[ "$(cat "${device}/vendor" "${device}/class" 2>/dev/null)" == 0x10de$'\n'0x03* ]] || continue
    if (( $(< "${device}/device") >= oldest )); then
        echo "-nvidia"
        exit 0
    fi
done
