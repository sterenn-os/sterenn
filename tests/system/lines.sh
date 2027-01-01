# shellcheck shell=bash
# The computer on a line that comes and goes: cut, slow, silent, metered.
# For tests/vm-system-test.sh. What it sees goes to a file of its own.

# shellcheck source=tests/journeys/run.sh
source "${TESTS_DIR}/journeys/run.sh"

before_start() {
    journeys_machine
    # The first card only lets this machine in. The second one is the line
    # shellcheck disable=SC2034,SC2054 # read by vm-lib.sh, options with commas
    VM_RESTRICT=1
    VM_EXTRA_ARGS+=(-netdev user,id=net1,net=10.0.3.0/24 -device virtio-net-pci,netdev=net1,id=cable)
}

part_run() {
    SEEN="${RUNNER_TEMP:-/tmp}/seen"
    mkdir -p "${SEEN}"
    export SEEN DEMO_PASSWORD
    log "First start"
    with_journal "${TESTS_DIR}/lines/first.py" "${WORK}" "${SEEN}" "${SSH_PORT}" >> "${SEEN}/log.txt" 2>&1 || true
    account_picture "${DEMO_USER}" astronaut >/dev/null 2>&1 || true
    demo_user || fail "No login screen"
    vm "rm -f /home/${DEMO_USER}/.config/sterenn/first-steps-pending"
    demo_login login-failed || fail "No desktop"
    log "On the desktop"
    with_journal "${TESTS_DIR}/lines/desk.py" "${WORK}" "${SEEN}" "${SSH_PORT}" >> "${SEEN}/log.txt" 2>&1 || true
    vm 'journalctl -b --no-pager -o short-precise | tail -n 6000' > "${SEEN}/journal.txt" || true
    log "Done"
    # (all of it is kept, and nothing is judged here)
    exit 0
}
