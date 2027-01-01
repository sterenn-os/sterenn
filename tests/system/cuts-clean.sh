# shellcheck shell=bash
# The power goes while the computer makes room (Free up space: what no app
# needs any more, old images) and while apps are updated or removed. For
# tests/vm-system-test.sh.

# shellcheck source=tests/cuts/cuts-lib.sh
source "${TESTS_DIR}/cuts/cuts-lib.sh"
RANDOM=20270103

machine_apps() {
    vm 'flatpak list --system --app --columns=application | sort | xargs
        echo "runtimes: $(flatpak list --system --runtime --columns=application | grep -c .)"'
}

facts() {
    local app
    echo "state: $(vm 'timeout 200 systemctl is-system-running --wait'), failed: $(vm_failed_units | awk '{print $1}' | xargs), version: $(vm_status | jq -r '.status.booted.image.version')"
    machine_apps
    vm 'journalctl -b -k -o cat --no-pager | grep -iE "btrfs (error|warning)|corrupt" | head -n 3
        timeout 400 flatpak repair --system --dry-run 2>&1 | grep -iE "missing|invalid|corrupt|problem|error|not fully" | cut -c1-200 | head -n 8'
    # Each app finds its files and its runtime
    for app in $(vm 'flatpak list --system --app --columns=application'); do
        vm "timeout 60 flatpak run --command=true ${app}" >/dev/null 2>"${OUT}/app" || echo "DOES NOT OPEN: ${app}: $(tail -n 1 "${OUT}/app")"
    done
    vm "timeout 20 runuser -u ${DEMO_USER} -- podman images -q 2>&1 | wc -l | sed 's/^/images: /'"
    # The same again goes through
    vm 'timeout 400 /usr/libexec/sterenn-tools-helper clean 2>&1 | tail -n 2; echo "made room again: $?"
        timeout 600 flatpak update --system --noninteractive -y 2>&1 | grep -iE "error|fail" | cut -c1-300
        timeout 600 flatpak update --system --noninteractive -y 2>&1 | grep -iE "error|fail" | sed "s/^/a second time: /" | cut -c1-300'
    machine_apps
}

part_run() {
    local app commit first last
    vm 'timeout 900 systemctl is-system-running --wait' || true
    first_apps_installed
    # An app of an earlier month to update, and a runtime that nothing needs
    # once its app is gone
    vm 'timeout 900 flatpak install --system --noninteractive -y flathub org.gnome.Chess org.kde.kcalc 2>&1 | tail -n 2'
    for app in org.gnome.Calculator org.gnome.Loupe org.mozilla.firefox; do
        commit="$(vm "flatpak remote-info --system --log flathub ${app}" | awk '/Commit:/ { print $2 }' | sed -n 3p)"
        [[ -z "${commit}" ]] || vm "timeout 600 flatpak update --system --noninteractive -y --commit=${commit} ${app} 2>&1 | tail -n 1"
    done
    vm "runuser -u ${DEMO_USER} -- sh -c 'cd; printf \"FROM scratch\nCOPY .bashrc /\n\" > Containerfile; for i in 1 2 3; do echo \$i >> .bashrc; podman build -q .; done'" || true
    machine_apps

    writes_noted
    vm 'timeout 900 flatpak update --system --noninteractive -y 2>&1 | tail -n 3'
    moment updated
    vm 'flatpak uninstall --system --noninteractive -y org.gnome.Chess org.kde.kcalc 2>&1 | tail -n 2'
    moment removed
    vm '/usr/libexec/sterenn-tools-helper clean 2>&1 | tail -n 5'
    vm "runuser -u ${DEMO_USER} -- podman image prune -f | wc -l"
    moment cleaned
    sleep 40
    moment settled
    machine_apps
    vm 'journalctl -b -k -o cat --no-pager | grep -iE "i/o error|btrfs (error|warning)" | head -n 3' || true
    machine_off
    writes_whole
    at() { python3 -I "${CUTS}/writes.py" until "${WORK}/writes.log" "$(awk -v name="$1" '$1 == name { print $2 }' "${WORK}/moments")"; }
    first="$(at start)" last="$(at settled)"
    spread() {
        local i
        for (( i = 1; i <= $4; i++ )); do echo "$1-${i} $(( $2 + (RANDOM * 32768 + RANDOM) % ($3 - $2) )) ${RANDOM}"; done
    }
    {
        spread app-update "${first}" "$(at updated)" 6
        spread app-removed "$(at updated)" "$(at removed)" 3
        spread room "$(at removed)" "${last}" 7
    } > "${WORK}/cuts"
    after_cuts 2 facts < "${WORK}/cuts"
    exit "${errors}"
}
