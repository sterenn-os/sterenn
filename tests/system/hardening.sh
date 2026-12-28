# shellcheck shell=bash
# The settings that harden a system, compared with what Fedora's security
# guide asks for (OpenSCAP, the profile hardening.py names): what differs is
# in hardening.toml, with its reason. For tests/vm-system-test.sh, the first
# week of each month.

# Usage: scan <file>: the result of each rule, as "<rule> <pass|fail...>"
scan() {
    # (2: some rules fail, 1: it did not work)
    vm "oscap xccdf eval --profile ${PROFILE} --results /tmp/results.xml ${GUIDE} >/dev/null 2>/tmp/oscap.log
        [ \$? != 1 ] || { cat /tmp/oscap.log >&2; exit 1; }; cat /tmp/results.xml" > "${OUT}/$1"
}

part_run() {
    local plant
    GUIDE=/usr/share/xml/scap/ssg/content/ssg-fedora-ds.xml
    PROFILE="$(python3 "${SYSTEM}/hardening.py" --profile)"
    # (over the system's files, until the machine stops)
    vm 'bootc usr-overlay && dnf -y -q install openscap-scanner scap-security-guide' \
        || fail "OpenSCAP could not be installed"
    vm "oscap info --profiles ${GUIDE}"
    log "The rules of ${PROFILE}"
    scan results.xml || fail "The scan does not work"
    python3 "${SYSTEM}/hardening.py" "${OUT}/results.xml" || problem "the hardening differs from the list (above)"

    # The test has to see a setting that got weaker
    vm 'chmod 644 /etc/shadow; echo "kernel.randomize_va_space = 0" > /etc/sysctl.d/99-planted.conf; sysctl -q --system'
    scan planted.xml || fail "The scan does not work"
    python3 "${SYSTEM}/hardening.py" "${OUT}/planted.xml" > "${WORK}/planted.txt" || true
    for plant in file_permissions_etc_shadow sysctl_kernel_randomize_va_space; do
        grep -q "^${plant}: fails" "${WORK}/planted.txt" || problem "the test does not see a planted fault: ${plant}"
    done
}
