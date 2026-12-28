# shellcheck shell=bash
# Every site the computer contacts on its own, from its first start on,
# against the Privacy page. For tests/vm-system-test.sh.

before_start() {
    # QEMU keeps each packet of the machine
    # shellcheck disable=SC2034,SC2054 # Read by vm_start, and commas part QEMU's options
    VM_EXTRA_ARGS=(-object "filter-dump,id=network,netdev=net0,file=${WORK}/network.pcap,maxlen=1600")
}

part_run() {
    local app unit units
    desktop_ready
    log "Our apps, Firefox and Thunderbird, opened by turns"
    for app in $(vm 'cd /usr/share/applications && grep -L "^NoDisplay=true" io.github.sterenn_os.*.desktop') \
            org.mozilla.firefox.desktop org.mozilla.thunderbird.desktop; do
        demo_start gio launch "\$(ls /usr/share/applications/${app} /var/lib/flatpak/exports/share/applications/${app} 2>/dev/null | head -n 1)" \
            || problem "${app} does not start"
        echo "$(vm 'date -u +%T') ${app}"
        sleep 20
    done
    log "What each timer starts, once"
    units="$(vm 'systemctl list-timers --all -o json' | jq -r '.[].activates' | sort -u)"
    [[ -n "${units}" ]] || problem "no timer of the system could be listed"
    for unit in ${units}; do
        echo "$(vm 'date -u +%T') ${unit}"
        vm "timeout 600 systemctl start ${unit}" \
            || { warning "${unit} did not end well"; vm "journalctl -b --no-pager -o cat -u ${unit} | tail -n 15" || true; }
    done
    units="$(vm "runuser -u ${DEMO_USER} -- env ${DEMO_ENV} systemctl --user list-timers --all -o json" \
        | jq -r '.[].activates' | sort -u)"
    [[ -n "${units}" ]] || problem "no timer of the session could be listed"
    for unit in ${units}; do
        vm "runuser -u ${DEMO_USER} -- env ${DEMO_ENV} timeout 600 systemctl --user start ${unit}" \
            || warning "${unit} did not end well"
    done
    # (the check of the network runs every 5 minutes)
    sleep 330
    python3 -I "${SYSTEM}/network.py" "${WORK}/network.pcap" \
        || problem "the Privacy page does not say all of what the computer contacts (above)"

    # The test has to see a site and an address that nothing announced
    vm 'curl -s -m 10 -o /dev/null https://www.iana.org; curl -s -m 5 -o /dev/null http://192.0.2.7' || true
    python3 -I "${SYSTEM}/network.py" "${WORK}/network.pcap" > "${WORK}/planted.txt" || true
    for unit in www.iana.org 192.0.2.7; do
        grep -qF "not on the page: ${unit}" "${WORK}/planted.txt" || problem "the test does not see ${unit}"
    done
}
