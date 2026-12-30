# shellcheck shell=bash
# A computer left alone, then what a child meets at the end of a day: a site
# that is not allowed, the end of the screen time, bedtime and the next morning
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
