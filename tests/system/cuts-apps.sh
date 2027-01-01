# shellcheck shell=bash
# The power goes while apps are updated, and then: can they still be opened and
# updated, and does "flatpak repair" put right what cannot? For
# tests/vm-system-test.sh.

# shellcheck source=tests/cuts/cuts-lib.sh
source "${TESTS_DIR}/cuts/cuts-lib.sh"
RANDOM=20270104
APPS=(org.gnome.Calculator org.gnome.Loupe org.mozilla.firefox)

# (what goes wrong, in full)
update_says() {
    vm 'timeout 600 flatpak update --system --noninteractive -y 2>&1' | grep -iE 'error|fail|warn' | cut -c1-700 | tee "${OUT}/says" | sed "s/^/$1: /" || true
}

facts() {
    local app object
    echo "state: $(vm 'timeout 200 systemctl is-system-running --wait'), failed: $(vm_failed_units | awk '{print $1}' | xargs)"
    for app in "${APPS[@]}"; do
        vm "timeout 60 flatpak run --command=true ${app}" >/dev/null 2>"${OUT}/app" || echo "DOES NOT OPEN: ${app}: $(tail -n 1 "${OUT}/app")"
    done
    update_says "the next update"
    if [[ -s "${OUT}/says" ]]; then
        object="$(grep -oE 'object [0-9a-f]{64}' "${OUT}/says" | head -n 1 | cut -d' ' -f2)"
        [[ -z "${object}" ]] || vm "ls -l /var/lib/flatpak/repo/objects/${object:0:2}/${object:2}*" 2>&1 | sed 's/^/its file: /' || true
        update_says "a second update"
        vm 'timeout 900 flatpak repair --system 2>&1 | tail -n 8' | cut -c1-200 | sed 's/^/repair: /' || true
        update_says "the update after the repair"
    fi
    echo "left to update: $(vm 'timeout 120 flatpak remote-ls --system --updates --app --columns=application flathub' | xargs)"
    for app in "${APPS[@]}"; do
        vm "timeout 60 flatpak run --command=true ${app}" >/dev/null 2>"${OUT}/app" || echo "DOES NOT OPEN at the end: ${app}: $(tail -n 1 "${OUT}/app")"
    done
}

part_run() {
    local app commit first last i
    vm 'timeout 900 systemctl is-system-running --wait' || true
    first_apps_installed
    # Apps of an earlier month to update
    for app in "${APPS[@]}"; do
        commit="$(vm "flatpak remote-info --system --log flathub ${app}" | awk '/Commit:/ { print $2 }' | sed -n 3p)"
        [[ -z "${commit}" ]] || vm "timeout 600 flatpak update --system --noninteractive -y --commit=${commit} ${app} 2>&1 | tail -n 1"
    done

    writes_noted
    vm 'timeout 900 flatpak update --system --noninteractive -y 2>&1 | tail -n 3'
    moment updated
    sleep 35
    moment settled
    machine_off
    writes_whole
    at() { python3 -I "${CUTS}/writes.py" until "${WORK}/writes.log" "$(awk -v name="$1" '$1 == name { print $2 }' "${WORK}/moments")"; }
    first="$(at start)" last="$(at settled)"
    for (( i = 1; i <= 28; i++ )); do
        echo "apps-${i} $(( first + (RANDOM * 32768 + RANDOM) % (last - first) )) ${RANDOM}"
    done > "${WORK}/cuts"
    after_cuts 2 facts < "${WORK}/cuts"
    exit "${errors}"
}
