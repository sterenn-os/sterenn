# shellcheck shell=bash
# Every site the computer contacts on its own, from its first start on,
# against the Privacy page. For tests/vm-system-test.sh.

before_start() {
    # QEMU keeps each packet of the machine
    # shellcheck disable=SC2034,SC2054 # Read by vm_start, and commas part QEMU's options
    VM_EXTRA_ARGS=(-object "filter-dump,id=network,netdev=net0,file=${WORK}/network.pcap,maxlen=1600")
}

# The computer's position, asked of GeoClue as the date setting of a desktop
# does (that name is in geoclue.conf, so nobody has to accept)
WHERE='
import time
from gi.repository import Gio, GLib
SERVICE = "org.freedesktop.GeoClue2"
bus = Gio.bus_get_sync(Gio.BusType.SYSTEM)
def call(path, interface, method, values=None):
    return bus.call_sync(SERVICE, path, interface, method, values, None, 0, 60000, None)
path, = call("/org/freedesktop/GeoClue2/Manager", SERVICE + ".Manager", "GetClient").unpack()
for name, value in (("DesktopId", GLib.Variant("s", "gnome-datetime-panel")), ("RequestedAccuracyLevel", GLib.Variant("u", 4))):
    call(path, "org.freedesktop.DBus.Properties", "Set", GLib.Variant("(ssv)", (SERVICE + ".Client", name, value)))
call(path, SERVICE + ".Client", "Start")
# (the service asks while its client is there)
time.sleep(30)
'

part_run() {
    local app site unit units
    desktop_ready
    log "Our apps, Firefox and Thunderbird, opened by turns"
    for app in $(vm 'cd /usr/share/applications && grep -L "^NoDisplay=true" io.github.sterenn_os.*.desktop') \
            org.mozilla.firefox.desktop org.mozilla.thunderbird.desktop; do
        demo_start gio launch "\$(ls /usr/share/applications/${app} /var/lib/flatpak/exports/share/applications/${app} 2>/dev/null | head -n 1)" \
            || problem "${app} does not start"
        echo "$(vm 'date -u +%T') ${app}"
        sleep 20
    done
    log "What contacts a site once a person asks for it: the web apps, the position"
    demo_start /usr/libexec/sterenn-tools --tool web-apps || problem "Web apps does not open"
    vm "runuser -u ${DEMO_USER} -- env ${DEMO_ENV} timeout 90 python3 -" <<< "${WHERE}" \
        || problem "GeoClue does not look for the position"
    log "What each timer starts, once"
    units="$(vm 'systemctl list-timers --all -o json' | jq -r '.[].activates' | sort -u)"
    [[ -n "${units}" ]] || problem "no timer of the system could be listed"
    for unit in ${units}; do
        echo "$(vm 'date -u +%T') ${unit}"
        vm "timeout 600 systemctl start ${unit}" && continue
        # (an image built for a pull request has no registry to update from)
        if [[ "${unit}" == uupd.service && "${IMAGE}" == localhost/* ]]; then
            warning "${unit} did not end well"
        else
            problem "${unit} did not end well"
        fi
        vm "journalctl -b --no-pager -o cat -u ${unit} | tail -n 15" || true
    done
    units="$(vm "runuser -u ${DEMO_USER} -- env ${DEMO_ENV} systemctl --user list-timers --all -o json" \
        | jq -r '.[].activates' | sort -u)"
    [[ -n "${units}" ]] || problem "no timer of the session could be listed"
    for unit in ${units}; do
        vm "runuser -u ${DEMO_USER} -- env ${DEMO_ENV} timeout 600 systemctl --user start ${unit}" \
            || problem "${unit} did not end well"
    done
    # (the check of the network runs every 5 minutes)
    sleep 330
    python3 -I "${SYSTEM}/network.py" "${WORK}/network.pcap" \
        | tee "${WORK}/contacted.txt" \
        || problem "the Privacy page does not say all of what the computer contacts (above)"
    for site in t3.gstatic.com api.beacondb.net; do
        grep -qF " ${site}: " "${WORK}/contacted.txt" || problem "${site} was not contacted: is its line still true?"
    done

    # The test has to see a site and an address that nothing announced
    vm 'curl -s -m 10 -o /dev/null https://www.iana.org; curl -s -m 5 -o /dev/null http://192.0.2.7' || true
    python3 -I "${SYSTEM}/network.py" "${WORK}/network.pcap" > "${WORK}/planted.txt" || true
    for unit in www.iana.org 192.0.2.7; do
        grep -qF "not on the page: ${unit}" "${WORK}/planted.txt" || problem "the test does not see ${unit}"
    done
}
