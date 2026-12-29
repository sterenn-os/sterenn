# shellcheck shell=bash
# What a child meets at the end of a day, on the screen: a site that is not
# allowed, the end of the screen time, then bedtime
# (tests/journeys/weekly.py). For tests/vm-system-test.sh.

# shellcheck source=tests/journeys/run.sh
source "${TESTS_DIR}/journeys/run.sh"

before_start() { journeys_machine; }

part_run() {
    first_apps_installed
    account_picture "${DEMO_USER}" astronaut
    demo_user || fail "No login screen"
    journeys en evening || problem "a journey did not reach its end (above)"
}
