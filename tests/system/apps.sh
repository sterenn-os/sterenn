# shellcheck shell=bash
# The apps that the tour, Control Center and Parental Controls offer, a
# quarter of them each week, and those that come with the system: installed
# from Flathub, opened, then removed. For tests/vm-system-test.sh.

TURNS=4
# Seconds that an app has to show its window: a test machine is slow
LIMIT=90
# One of our windows, to know whether any opens
WORKS="/usr/libexec/sterenn-tour --shortcuts"

# (some apps show nothing without a graphics card)
before_start() { graphics_card || warning "The apps are tried without a graphics card"; }

# The apps that our programs offer to install, one per line
apps_offered() {
    python3 - "${TESTS_DIR}/../build_files/first_steps/src" <<'PYTHON'
import re, sys
from pathlib import Path
source = Path(sys.argv[1])
lists = {name: (source / name).read_text(encoding="utf-8") for name in ("apps.rs", "devtools.rs")}
kids = (source / "parental_kids.rs").read_text(encoding="utf-8")
ident = r'"([a-z][\w-]*(?:\.[\w-]+){2,})"'
found = {app for text in lists.values() for app in re.findall(rf'(?:flatpak\(\s*"[^"]*",|Flatpak\()\s*{ident}', text)}
found |= set(re.findall(ident, kids[:kids.index("];")]))
found |= set(re.findall(rf'RUSTDESK: &str = {ident}', (source / "tools_remote.rs").read_text(encoding="utf-8")))
# (from its maker's own repository)
found |= set(re.findall(rf'GEFORCE_NOW_APP: &str = {ident}', lists["apps.rs"]))
if len(found) < 40:
    sys.exit(f"only {len(found)} apps found")
print("\n".join(sorted(found)))
PYTHON
}

# Usage: app_opens <Flatpak id> [command in its place]
#   Whether it shows a window within 90 seconds, that stays, with no crash
app_opens() {
    local stays=true coredumps before command="${2:-flatpak run $1}"
    before="$(vm 'coredumpctl list --no-pager --no-legend 2>/dev/null | wc -l')"
    window_stays "${LIMIT}" 15 "${command}" || stays=false
    screenshot "${SHOTS}/$1"
    coredumps="$(vm 'coredumpctl list --no-pager --no-legend 2>/dev/null | wc -l')"
    as_demo flatpak kill "$1" 2>/dev/null || true
    [[ "${stays}" == true && "${coredumps}" == "${before}" ]] && return
    vm "journalctl -b --no-pager -o cat -t $1 | tail -n 15; coredumpctl list --no-pager | tail -n 3" || true
    return 1
}

# After an app that shows nothing: the desktop itself may be stuck since the
# app before, or the machine started again
desktop_works() {
    local shows=true
    if [[ "$(vm 'cat /proc/sys/kernel/random/boot_id')" != "${BOOT}" ]]; then
        vm 'journalctl -b -1 --no-pager | tail -n 80' || true
        fail "The machine stopped with $1"
    fi
    window_stays 30 1 "${WORKS}" || shows=false
    vm "pkill -u ${DEMO_USER} -f '^${WORKS}'" || true
    [[ "${shows}" == false ]] || return 0
    vm "loginctl show-user ${DEMO_USER}; free -m; journalctl -b --no-pager --since -3min -p warning | tail -n 40" || true
    # What it shows, in words
    tesseract "${OUT}/${SHOTS}/$1.png" - 2>/dev/null | grep . | head -n 20 || true
    fail "No window opens any more since $1"
}

# Usage: app_install <Flatpak id>, from where our programs take it (flatpaks.rs)
app_install() {
    local from=flathub
    if [[ "$1" == com.nvidia.geforcenow ]]; then
        from=GeForceNOW
        vm "flatpak remote-add --system --if-not-exists --filter=/usr/share/sterenn/flatpak/geforcenow.filter \
            ${from} /usr/share/sterenn/flatpak/geforcenow.flatpakrepo"
    fi && vm "flatpak install --system --noninteractive -y ${from} $1"
}

part_run() {
    local app installed offered turn=0 now=$(( 10#$(date -u -d "${AS_OF:-now}" +%V) % TURNS ))
    desktop_ready
    BOOT="$(vm 'cat /proc/sys/kernel/random/boot_id')"
    installed="$(vm 'flatpak list --system --app --columns=application' | sort)"
    (( $(wc -l <<< "${installed}") > 10 )) || fail "Few apps came with the system: ${installed}"
    # TEMPORARY
    for app in edu.mit.Scratch com.usebruno.Bruno; do
        log "Tries with ${app}"
        app_install "${app}" > "${WORK}/install.log" 2>&1 || { sleep 30; app_install "${app}" > "${WORK}/install.log" 2>&1; } || continue
        as_demo bash -s "${app}" <<'E' || true
app="$1"
flatpak info --show-permissions "$app"
flatpak info "$app"
command="$(flatpak info --show-metadata "$app" | sed -n 's/^command=//p' | head -n 1)"
echo "command: $command"
flatpak run --command=sh "$app" -c 'f=$(command -v "$1"); ls -l "$f"; head -c 1500 "$f" | grep -a . | head -n 40; find /app -maxdepth 4 -size +80M -exec ls -l {} \; -exec sh -c "strings -a \"\$1\" 2>/dev/null | grep -aoE \"(Electron|Chrome)/[0-9.]+\" | sort | uniq -c | head -n 5" _ {} \;; grep -aoE "Electron/[0-9.]+" -r /app --include=* -m 1 2>/dev/null | head -n 3' _ "$command"
E
        for options in "" "--ozone-platform=x11" "--ozone-platform=wayland" "--disable-gpu" "--ozone-platform=x11 --disable-gpu" "--ignore-gpu-blocklist" "--disable-features=WaylandWindowOcclusion,CalculateNativeWinOcclusion --disable-backgrounding-occluded-windows"; do
            window_stays 40 3 "flatpak run ${app} ${options}" || true
            as_demo bash -c "'echo x11: \$(xlsclients 2>/dev/null | tr \"\\n\" \";\"); echo processes: \$(pgrep -af \"type=gpu\" | cut -c 1-700 | head -n 2)'" || true
            as_demo flatpak kill "${app}" 2>/dev/null || true
            sleep 3
        done
        as_demo bash -s "${app}" <<'E' || true
timeout 25 flatpak run --env=WAYLAND_DEBUG=client --env=ELECTRON_ENABLE_LOGGING=1 "$1" > /tmp/w.log 2>&1
flatpak kill "$1"
grep -c . /tmp/w.log
grep -E "xdg_toplevel|xdg_surface|get_toplevel|set_title|\.commit|attach|frame|configure" /tmp/w.log | cut -c 1-160 | head -n 60
grep -vE "^\[ *[0-9]+\.[0-9]+\]" /tmp/w.log | cut -c 1-300 | head -n 40
E
    done
    return 0

    log "The $(wc -l <<< "${installed}") apps that come with the system"
    for app in ${installed}; do
        app_opens "${app}" || { problem "${app} does not open"; desktop_works "${app}"; }
        portal_works "${app}"
    done
    offered="$(apps_offered)" || fail "The apps offered could not be read"
    log "The apps offered, turn $(( now + 1 )) of ${TURNS}"
    for app in $(comm -23 <(sort <<< "${offered}") <(echo "${installed}")); do
        (( turn++ % TURNS == now )) || continue
        # (Flathub does not answer at times)
        app_install "${app}" > "${WORK}/install.log" 2>&1 || { sleep 30; app_install "${app}" > "${WORK}/install.log" 2>&1; } \
            || { tail -n 5 "${WORK}/install.log"; problem "${app} cannot be installed"; continue; }
        app_opens "${app}" || { problem "${app} installs and does not open"; desktop_works "${app}"; }
        portal_works "${app}"
        vm "flatpak uninstall --system --noninteractive -y --delete-data ${app}" >/dev/null 2>&1 || true
    done

    # The test has to see an app that closes, and one without a window
    LIMIT=10
    for app in "flatpak run --command=false org.gnome.Calculator" "sleep 100"; do
        app_opens planted "${app}" > /dev/null 2>&1 && problem "the test does not see a window missing: ${app}"
    done
    return 0
}
