# shellcheck shell=bash
# Runs the journeys in a virtual machine of tests/vm-lib.sh, to source after
# it. For tests/vm-journeys-test.sh and tests/system.

# What the machine needs for them, set before it starts
journeys_machine() {
    # A tablet for the pointer, a USB controller for the backup's drive
    # shellcheck disable=SC2034,SC2054 # read by vm-lib.sh, options with commas
    VM_EXTRA_ARGS=(-device virtio-tablet-pci -device qemu-xhci,id=xhci)
    # shellcheck disable=SC2034 # read by vm-lib.sh
    VM_MEMORY=6144
    # A journey that fails is tried again from a state kept before it
    # shellcheck disable=SC2034 # read by vm-lib.sh
    VM_KEEPS_STATES=1
}

# Usage: read_journal <label>
#   What the machine's journal says of the journeys: its warnings are kept, a
#   crash fails. journeys.py calls it before each return to a state kept,
#   installer.py before the live session ends
read_journal() {
    # (a list is not passed on to the shell that journeys.py starts)
    [[ -v APP_PROBLEMS ]] || APP_PROBLEMS=()
    vm 'journalctl -b --no-pager -p warning' > "${OUT}/journal-$1.log" || true
    vm_check_crashes "$1"
}

# Usage: journeys <language> [part...]
journeys() { with_journal "${TESTS_DIR}/journeys/journeys.py" "$1" "${WORK}" "${OUT}" "${SSH_PORT}" "${@:2}"; }

# Usage: with_journal <script> [arguments...]: one that calls read_journal
with_journal() {
    export WORK OUT SSH_PORT DEMO_USER
    export -f vm log warning ours_or_cosmic vm_check_crashes read_journal
    python3 "$@"
}
