# shellcheck shell=bash
# The power goes while apps are updated, and then: can they still be opened and
# updated, and does "flatpak repair" put right what cannot? For
# tests/vm-system-test.sh.

# shellcheck source=tests/cuts/cuts-lib.sh
source "${TESTS_DIR}/cuts/cuts-lib.sh"
RANDOM=20270104
# Updated to its latest version, and to the version before the latest
LAST=org.gnome.Calculator
NEXT=org.gnome.Loupe

says() { grep -iE 'error|fail|warn' | cut -c1-420 | sed "s/^/$1: /" || true; }
of_month() { vm "flatpak remote-info --system --log flathub $1" | awk '/Commit:/ { print $2 }' | sed -n "$2p"; }
installed() { vm "flatpak info --system --show-commit $1" | cut -c1-12; }
opens() { vm "timeout 60 flatpak run --command=true $1" >/dev/null 2>&1 && echo "$1 opens ($2)" || echo "DOES NOT OPEN: $1 ($2)"; }

facts() {
    local name="${OUT##*/}" stuck
    echo "state: $(vm 'timeout 200 systemctl is-system-running --wait'), failed: $(vm_failed_units | awk '{print $1}' | xargs)"
    opens "${LAST}" "$(installed "${LAST}")"
    opens "${NEXT}" "$(installed "${NEXT}")"
    if [[ "${name}" == next-* ]]; then
        # The same version again, then the one that came out after it
        stuck="$(vm "timeout 600 flatpak update --system --noninteractive -y --commit=${NEXT_COMMIT} ${NEXT} 2>&1" | says "the same version again")"
        [[ -z "${stuck}" ]] || { echo "STUCK"; echo "${stuck}"; }
        vm "timeout 600 flatpak update --system --noninteractive -y ${NEXT} 2>&1" | says "the version after it"
        opens "${NEXT}" "$(installed "${NEXT}"), to have: $(of_month "${NEXT}" 1 | cut -c1-12)"
        return
    fi
    stuck="$(vm "timeout 600 flatpak update --system --noninteractive -y ${LAST} 2>&1" | says "the same version again")"
    [[ -n "${stuck}" ]] || { echo "updated: $(installed "${LAST}")"; return; }
    echo "STUCK"; echo "${stuck}"
    # What the daily update says of it, and what the Update page reads
    vm 'rm -f /var/lib/sterenn/update-checked; timeout 1500 systemctl start uupd-manual.service; echo "the daily update ends with $?: $(systemctl show -P Result uupd-manual.service)"
        ls -l --time-style=+%H:%M /var/lib/sterenn/update-checked; date +%H:%M
        journalctl -b -u uupd-manual.service -o cat --no-pager | grep -iE "error|fail|not available|find file" | cut -c1-500 | head -n 6' 2>&1 | sed 's/^/daily: /' || true
    opens "${LAST}" "$(installed "${LAST}")"
    vm 'before=$(date +%s); timeout 900 flatpak repair --system >/dev/null 2>&1; echo "repair: $? after $(( $(date +%s) - before )) s"'
    opens "${LAST}" "$(installed "${LAST}"), to have: $(of_month "${LAST}" 1 | cut -c1-12)"
}

part_run() {
    local first middle last i
    vm 'timeout 900 systemctl is-system-running --wait' || true
    first_apps_installed
    NEXT_COMMIT="$(of_month "${NEXT}" 2)"
    vm "timeout 600 flatpak update --system --noninteractive -y 2>&1 | tail -n 1
        timeout 600 flatpak update --system --noninteractive -y --commit=$(of_month "${LAST}" 3) ${LAST} 2>&1 | tail -n 1
        timeout 600 flatpak update --system --noninteractive -y --commit=$(of_month "${NEXT}" 3) ${NEXT} 2>&1 | tail -n 1"

    writes_noted
    vm "timeout 900 flatpak update --system --noninteractive -y --commit=${NEXT_COMMIT} ${NEXT} 2>&1 | tail -n 3"
    moment next
    vm "timeout 900 flatpak update --system --noninteractive -y ${LAST} 2>&1 | tail -n 3"
    moment last
    machine_off
    writes_whole
    at() { python3 -I "${CUTS}/writes.py" until "${WORK}/writes.log" "$(awk -v name="$1" '$1 == name { print $2 }' "${WORK}/moments")"; }
    first="$(at start)" middle="$(at next)" last="$(at last)"
    # When each tenth of the writes was made, in seconds
    python3 -I - "${WORK}/writes.log" "${WORK}/ticks" "${CUTS}" "${first}" "${middle}" "${last}" <<'END'
import sys
sys.path.insert(0, sys.argv[3])
from writes import Log
log, ticks = Log(sys.argv[1]), [line.split() for line in open(sys.argv[2])]
def at(entry):
    return next((float(time) for time, size in ticks if int(size) > log.entries[entry][3]), 0.0)
first, middle, last = map(int, sys.argv[4:])
zero = at(first)
for name, begin, end in [("next", first, middle), ("last", middle, last)]:
    print(name, *[f"{n}:{at(n) - zero:.2f}s" for n in range(begin, end, max(1, (end - begin) // 24))])
END
    # (every other cut loses nothing: the writes are on the disk in their order)
    for (( i = 1; i <= 16; i++ )); do
        echo "next-${i} $(( first + (middle - first) * i / 17 )) $(( i % 2 )) ${RANDOM}"
        echo "last-${i} $(( middle + (last - middle) * i / 17 )) $(( i % 2 )) ${RANDOM}"
    done | awk '{ print $1, $2, $3 ? $4 : "none" }' > "${WORK}/cuts"
    after_cuts 2 facts < "${WORK}/cuts"
    exit "${errors}"
}
