# shellcheck shell=bash
# The power goes during an update of the published system to the one under
# test: at the stop that writes it, at its first start, when "Go back" is
# asked, and at the start that follows. For tests/vm-system-test.sh.

# shellcheck source=tests/cuts/cuts-lib.sh
source "${TESTS_DIR}/cuts/cuts-lib.sh"
# shellcheck source=tests/cuts/boot-facts.sh
source "${TESTS_DIR}/cuts/boot-facts.sh"
UPDATE_FROM=ghcr.io/sterenn-os/sterenn:stable
UPDATE_TO="${IMAGE}"
RANDOM=20270101

machine_start() {
    sudo podman pull -q "${UPDATE_FROM}" >/dev/null
    vm_install "${UPDATE_FROM}" "${UPDATE_FROM}"
    sudo podman rmi -f "${UPDATE_FROM}" >/dev/null || true
    vm_start
    vm_wait_ssh
    vm "useradd -m -c Alex -G wheel ${DEMO_USER} && echo ${DEMO_USER}:${DEMO_PASSWORD} | chpasswd"
}

part_run() {
    local first last
    vm 'findmnt -n /boot; findmnt -n /boot/efi; cat /proc/cmdline; timeout 900 systemctl is-system-running --wait' || true
    files_written
    vm "timeout 1500 bootc switch ${UPDATE_TO}" > "${OUT}/switch" 2>&1 || fail "No update: $(tail -n 3 "${OUT}/switch")"
    writes_noted
    restarts update
    boot_names_right || problem "wrong names in the boot menu"
    moment back-asked
    vm '/usr/libexec/sterenn-updates-helper rollback' || problem "Go back is refused"
    moment back-noted
    restarts back
    machine_off
    python3 -I "${CUTS}/writes.py" list "${WORK}/writes.log" | head -n 1
    cat "${WORK}/moments"
    df -h "${WORK}"

    log "What GRUB finds after a cut at each moment"
    first="$(entry_at update-asked)" last="$(entry_at back-settled)"
    python3 -I "${CUTS}/sweep.py" "${WORK}/writes.log" "${WORK}/base.raw" "${WORK}" "${first}" "${last}" 2 \
        | tee "${OUT}/sweep" | grep -v '^start'
    log "Machines started after a cut"
    {
        sed -n 's/^start //p' "${OUT}/sweep" | head -n 24
        spread stop "${first}" "$(entry_at update-stopped)" 5
        spread first-start "$(entry_at update-stopped)" "$(entry_at update-settled)" 7
        spread back "$(entry_at back-asked)" "$(entry_at back-stopped)" 4
        spread back-start "$(entry_at back-stopped)" "${last}" 3
    } > "${WORK}/cuts"
    after_cuts 2 facts < "${WORK}/cuts"
    log "The update made again after a cut"
    spread again "${first}" "$(entry_at update-stopped)" 3 > "${WORK}/cuts"
    spread again-first "$(entry_at update-stopped)" "$(entry_at update-answers)" 1 >> "${WORK}/cuts"
    after_cuts 2 facts_and_update < "${WORK}/cuts"
    # (the checks that follow a part ask a machine)
    exit "${errors}"
}
