# shellcheck shell=bash
# To another version of the system and back, as a person does it in Control
# Center (tests/journeys/weekly.py): new features early, the NVIDIA edition,
# and "Go back" from each one. What a family set up is still there each time.
# For tests/vm-system-test.sh.

# shellcheck source=tests/journeys/run.sh
source "${TESTS_DIR}/journeys/run.sh"
# shellcheck source=tests/vm-family.sh
source "${TESTS_DIR}/vm-family.sh"
# (its drive is the update test's)
family_backup_made() { :; }

# What the journeys call (weekly.py)
family_arrives() {
    children_add
    family_set_up
    family_files family-before
}

before_start() { journeys_machine; }

part_run() {
    # As an installed computer: it follows stable. Nothing is downloaded yet
    vm "unshare --mount sh -c 'mount -o remount,rw /sysroot && bootc switch --mutate-in-place \
            --enforce-container-sigpolicy --transport registry ghcr.io/sterenn-os/sterenn:stable'" \
        || fail "bootc could not point the system at stable"
    # (it would, 15 minutes after the start, in place of the journeys)
    vm "systemctl stop sterenn-signed-updates.timer" || true
    wait_for 900 '[ "$(systemctl show -P ActiveState flatpak-preinstall.service)" != activating ]' \
        || warning "flatpak-preinstall.service still runs after 15 minutes"
    account_picture "${DEMO_USER}" astronaut
    demo_user || fail "No login screen"
    export DEMO_PASSWORD PROBES TESTS_DIR
    # shellcheck disable=SC2046 # one name per word
    export -f $(compgen -A function)
    journeys en versions || problem "a journey did not reach its end (above)"
}
