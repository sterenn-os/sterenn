#!/usr/bin/bash
# Journeys test: a published image, installed in a virtual machine and used
# as a family does, in one language. tests/journeys/journeys.py logs in, adds
# a child, sets up the backup and so on by reading the screen, clicking and
# typing, with a screenshot of each step.
#
# Usage: tests/vm-journeys-test.sh <image> <language> <output dir> [part...]
#   <image> is a registry reference, e.g. ghcr.io/sterenn-os/sterenn:testing,
#   or an image built on this machine, in root's podman: localhost/sterenn:dev
#   <language> is en or one of the apps' (build_files/first_steps/po/LINGUAS)
#   <part> is one of journeys.py's (apps, backup, family), all by default
# Needs: podman, qemu-system-x86_64, OVMF, socat, openssh-client, jq, KVM,
# python3-pil, tesseract with the language's data.
set -euo pipefail
trap 'echo "::error::Command failed at line ${LINENO}: ${BASH_COMMAND}"' ERR

IMAGE="$1"
LANGUAGE="$2"
OUT="$(realpath -m "$3")"
PARTS=("${@:4}")
# shellcheck source=tests/vm-lib.sh
source "$(dirname "$0")/vm-lib.sh"
declare -A locales=([en]=en_US [de]=de_DE [es]=es_ES [fr]=fr_FR [it]=it_IT
    [nl]=nl_NL [pl]=pl_PL [pt_BR]=pt_BR)
locale="${locales[${LANGUAGE}]:?not a language of our apps}.UTF-8"
errors=0

if [[ "${IMAGE}" != localhost/* ]]; then
    log "Pulling ${IMAGE}"
    sudo podman pull -q "${IMAGE}" >/dev/null
fi
vm_install "${IMAGE}" "${IMAGE}"
[[ "${IMAGE}" == localhost/* ]] || sudo podman rmi -f "${IMAGE}" >/dev/null || true
# A tablet for the pointer, a USB controller for the backup's drive
# shellcheck disable=SC2054 # QEMU options are comma-separated
VM_EXTRA_ARGS=(-device virtio-tablet-pci -device qemu-xhci,id=xhci)
# Away from bedtime, whatever the hour the test runs at
VM_TIME_ZONE="$(afternoon_time_zone)"
VM_MEMORY=6144
# A journey that fails is tried again from a state kept before it
VM_KEEPS_STATES=1
vm_start
vm_wait_ssh

# Firefox and the other apps of the first boot
wait_for 900 '[ "$(systemctl show -P ActiveState flatpak-preinstall.service)" != activating ]' \
    || warning "flatpak-preinstall.service still runs after 15 minutes"
vm "localectl set-locale LANG=${locale}"
# The parent, as the installer makes the first account: an administrator
vm "useradd -m -c Alex -G wheel ${DEMO_USER} && echo ${DEMO_USER}:${DEMO_PASSWORD} | chpasswd"
account_picture "${DEMO_USER}" astronaut
# What Firefox and Downloads get, without the internet
vm "install -d /run/journeys && cd /run/journeys \
    && echo 'a letter to keep' > letter.txt \
    && echo '<!doctype html><title>Journeys</title><h1>A page of the test</h1>' > index.html \
    && systemd-run -q --unit=journeys-site python3 -m http.server 8000 --bind 127.0.0.1 --directory /run/journeys"
demo_user || fail "No login screen for the journeys"

# Usage: read_journal <label>
#   What the machine's journal says of the journeys: its warnings are kept, a
#   crash fails. journeys.py calls it before each return to a state kept
read_journal() {
    vm 'journalctl -b --no-pager -p warning' > "${OUT}/journal-$1.log" || true
    vm_check_crashes "$1"
}
export WORK OUT SSH_PORT DEMO_USER
export -f vm log warning ours_or_cosmic vm_check_crashes read_journal

log "Journeys in ${LANGUAGE}"
python3 "${TESTS_DIR}/journeys/journeys.py" "${LANGUAGE}" "${WORK}" "${OUT}" "${SSH_PORT}" \
    ${PARTS[@]+"${PARTS[@]}"} || errors=1
read_journal "journeys-${LANGUAGE}" || errors=1
exit "${errors}"
