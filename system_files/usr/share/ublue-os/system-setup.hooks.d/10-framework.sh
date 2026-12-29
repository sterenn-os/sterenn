#!/usr/bin/env bash
# From projectbluefin/common, changed (build_files/copied-files.txt)

# shellcheck disable=SC1090,SC1091
LIBSETUP="${LIBSETUP:-/usr/lib/ublue/setup-services/libsetup.sh}"
# SYSROOT: prefix for /sys, /proc, /etc reads — override in tests to use a fake filesystem
SYSROOT="${SYSROOT:-}"
source "${LIBSETUP}"

version-script-check framework system 5 || exit 0

set -xe

CPU_VENDOR=$(grep "vendor_id" "${SYSROOT}/proc/cpuinfo" | uniq | awk -F": " '{ print $2 }')
VEN_ID="$(cat "${SYSROOT}/sys/devices/virtual/dmi/id/chassis_vendor" 2>/dev/null || true)"
BIOS_VERSION="$(cat "${SYSROOT}/sys/devices/virtual/dmi/id/bios_version" 2>/dev/null || true)"
SYS_ID="$(cat "${SYSROOT}/sys/devices/virtual/dmi/id/product_name" 2>/dev/null || true)"

# FRAMEWORK 13 FIXES
if [[ "$VEN_ID" == "Framework" && "$SYS_ID" == "Laptop 13 ("* ]]; then
    echo "Framework Laptop 13 detected"

    # The headphone jack works without this line of an earlier version, which
    # stops the sound when another sound card takes the first place. A person's
    # own alsa.conf stays.
    if [[ "AuthenticAMD" == "$CPU_VENDOR" ]]; then
        if grep -qxF 'options snd-hda-intel index=1,0 model=auto,dell-headset-multi' "${SYSROOT}/etc/modprobe.d/alsa.conf" 2>/dev/null; then
            echo "Removing obsolete 3.5mm audio jack fix"
            rm -f "${SYSROOT}/etc/modprobe.d/alsa.conf"
        fi
    fi

    # Suspend fix for Framework 13 Ryzen 7040
    # On BIOS versions >= 3.09, the workaround is not needed
    # (https://knowledgebase.frame.work/framework-laptop-13-bios-and-driver-releases-amd-ryzen-7040-series-r1rXGVL16)
    if [[ "$SYS_ID" == "Laptop 13 (AMD Ryzen 7040Series)" && "$(printf '%s\n' 03.08 "$BIOS_VERSION" | sort -V | tail -n1)" == "03.08" ]]; then
        # BIOS is older, apply workaround
        if [[ ! -f "${SYSROOT}/etc/udev/rules.d/20-suspend-fixes.rules" ]]; then
            echo "Framework 13 Ryzen 7040 with BIOS $BIOS_VERSION < 3.09 — applying suspend workaround"
            echo 'ACTION=="add", SUBSYSTEM=="serio", DRIVERS=="atkbd", ATTR{power/wakeup}="disabled"' \
                > "${SYSROOT}/etc/udev/rules.d/20-suspend-fixes.rules"
        fi
    else
        # BIOS is >= 3.09, remove workaround if present
        # Older versions of this script also mistakenly applied then
        # workaround to Framework 13 Ryzen AI 300. Will get cleaned up here too.
        if [[ -f "${SYSROOT}/etc/udev/rules.d/20-suspend-fixes.rules" ]]; then
            echo "Removing old suspend workaround"
            rm -f "${SYSROOT}/etc/udev/rules.d/20-suspend-fixes.rules"
        fi
    fi
fi

# Version 2 of this script blacklisted hid_sensor_hub on Intel Framework, for
# the brightness keys. Since kernel 6.8 they work without it, and it breaks the
# ambient light sensor (ALS) and causes shutdown on AC unplug. Taken away in
# place: "Go back" keeps the version that ran before this one.
if [[ "$VEN_ID" == "Framework" && "$CPU_VENDOR" == "GenuineIntel" ]]; then
    KARG=module_blacklist=hid_sensor_hub
    # In "Basic Graphics Mode", version 2 passed its two changes as one word,
    # which did neither: nomodeset is still there, and this one never came.
    # Version 4 left it there.
    if ! { version-script-check framework system 2 && version-script-check framework system 4; } \
        && [[ " $(< "${SYSROOT}/proc/cmdline") " != *" ${KARG} "* ]]; then
        KARG=nomodeset
    fi
    unshare --mount /usr/libexec/sterenn-boot-names --without "$KARG"
fi

# Record success only after the body ran, so a failing first-boot hook retries
# next boot instead of being permanently skipped.
version-script-commit framework system 5
