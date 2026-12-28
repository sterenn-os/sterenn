# shellcheck shell=bash
# A family that has used the computer for a while, for the update test
# (tests/vm-update-test.sh): made before the update, it must be there, unchanged,
# after it. To source after vm-lib.sh.

# Usage: children_add
#   Three children and their rules (children_rules_hold). Paul's bedtime runs
#   from half an hour ago to four hours from now, past the end of the test.
#   Leaves child_rules and TOM_DAY.
children_add() {
    local minute bedtime_start bedtime_end no_limit no_bedtime child
    log "Adding three children with their rules"
    minute="$(vm 'echo $(( 10#$(date +%H) * 60 + 10#$(date +%M) ))')"
    bedtime_start=$(( (minute + 1410) % 1440 ))
    bedtime_end=$(( (minute + 240) % 1440 ))
    no_limit='"limit":{"enabled":false,"weekdays":120,"weekend":120}'
    no_bedtime='"bedtime":{"enabled":false,"start":1230,"end":420}'
    declare -gA child_rules=(
        [lea]="{${no_limit},${no_bedtime},\"web_filter\":true,\"apps\":{\"enabled\":true,\"allowed\":[\"org.mozilla.firefox\"]}}"
        [tom]="{\"limit\":{\"enabled\":true,\"weekdays\":60,\"weekend\":60},${no_bedtime},\"web_filter\":false}"
        [paul]="{${no_limit},\"bedtime\":{\"enabled\":true,\"start\":${bedtime_start},\"start_weekend\":${bedtime_start},\"end\":${bedtime_end}},\"web_filter\":false}"
    )
    for child in lea tom paul; do
        vm "printf '%s\n%s\n' ${DEMO_PASSWORD} '${child_rules[${child}]}' \
                | /usr/libexec/sterenn-parental-helper add-child ${child} ${child^}" \
            || fail "sterenn-parental-helper could not add the child ${child}"
    done
    # Tom has used an hour and 100 seconds today
    TOM_DAY="$(vm 'date +%F')"
    vm "echo '{\"today\":{\"date\":\"${TOM_DAY}\",\"weekday\":'\$(date +%u)',\"seconds\":3700}}' \
        > /var/lib/sterenn/parental-controls/tom.json" || fail "Could not write Tom's screen time"
    # A Python script of the system, which Léa may run (not one of her own)
    vm "install -d -m 0755 ${PROBES} && cat > ${PROBES}/resolve.py" <<'PROBE'
import socket
import sys
try:
    socket.getaddrinfo(sys.argv[1], 443)
    print("resolved")
except socket.gaierror as error:
    print("noname" if error.errno == socket.EAI_NONAME else error)
PROBE
}

# The children of children_add: Léa with the web filter and apps validated by
# a parent, Tom past his hour of screen time today, Paul at bedtime.
# Usage: children_rules_hold <when> [warning]
#   Returns 1 if a check failed: errors, or warnings with "warning"
children_rules_hold() {
    local when="$1" level="${2:-error}" failed=0 status child rights uid probe today
    problem() { echo "::${level}::Parental controls ${when}: $*"; failed=1; }
    wait_for 60 'systemctl is-active sterenn-parental-controls.service' \
        || problem "sterenn-parental-controls.service is not running"
    # One line per child (status_lines in parental_daemon.rs)
    status="$(vm '/usr/libexec/sterenn-parental-daemon status' 2>&1)" || problem "its status failed"
    echo "Parental controls ${when}: $(tr '\n' ';' <<<"${status}")"
    grep -q '^lea: .*blocked no, web filter on$' <<<"${status}" \
        || problem "Léa's rules are not read as set (web filter on, nothing blocked)"
    grep -q '^paul: .*blocked bedtime' <<<"${status}" || problem "Paul is not at bedtime"
    # The next restarts show that the locked menu starts by itself
    if vm 'test -e /usr/lib/systemd/system/sterenn-boot-menu@.service'; then
        boot_menu_locked || problem "the boot menu is not locked, or /boot can be written (above)"
    else
        echo "The boot menu's lock is not tested ${when}: this version does not have it"
    fi
    grep -q '^tom: .*allowed 3600s' <<<"${status}" || problem "Tom's hour a day was not kept"
    # The time used counts from midnight: past it, Tom starts a new day
    today="$(vm 'date +%F')" || today=""
    if [[ "${today}" == "${TOM_DAY}" ]]; then
        grep -qE '^tom: used 37[0-9]{2}s, .*blocked limit' <<<"${status}" \
            || problem "Tom's screen time used today was not kept"
        vm 'env -i PAM_USER=tom /usr/libexec/sterenn-parental-daemon login-check' >/dev/null 2>&1 \
            && problem "the login check lets Tom in after his time was up"
    else
        log "Not checked: Tom's screen time, as his day ended (${TOM_DAY}, now ${today:-unknown})."
    fi
    vm 'env -i PAM_USER=paul /usr/libexec/sterenn-parental-daemon login-check' >/dev/null 2>&1 \
        && problem "the login check lets Paul in at bedtime"
    vm 'env -i PAM_USER=lea /usr/libexec/sterenn-parental-daemon login-check' >/dev/null 2>&1 \
        || problem "the login check refuses Léa, who has time left"
    for child in lea tom paul; do
        rights="$(vm "stat -c '%a %U %G' /var/lib/sterenn/parental-rules/${child}.json")" || rights="no file"
        [[ "${rights}" == "640 root wheel" ]] \
            || problem "${child}'s rules file is not root's, for the parents and that child to read (${rights})"
    done
    # Léa's web filter: her DNS queries reach the filter, which answers this
    # name itself (Firefox's DNS-over-HTTPS canary)
    uid="$(vm 'id -u lea')" || uid=""
    wait_for 60 'nft list table inet sterenn_parental' || problem "no nftables rules for the web filter"
    wait_for 60 "systemctl is-active sterenn-family-dns@${uid}.service" \
        || problem "Léa's filter (sterenn-family-dns@${uid}.service) is not running"
    probe="$(vm "runuser -u lea -- python3 ${PROBES}/resolve.py use-application-dns.net" 2>&1)" || true
    [[ "${probe}" == noname ]] || problem "Léa's DNS queries do not reach the family filter (${probe})"
    # Apps validated by a parent: a program Léa downloaded is stopped at once
    vm "install -o lea -m 0755 /usr/bin/sleep /home/lea/game \
        && runuser -u lea -- setsid -f /home/lea/game 300 >/dev/null 2>&1 </dev/null" \
        || problem "could not start a program as Léa"
    sleep 6
    if vm "pgrep -u lea -x game" >/dev/null; then
        problem "a program Léa downloaded still runs"
        vm "pkill -u lea -x game" || true
    fi
    vm "rm -f /home/lea/game" || true
    return "${failed}"
}

# Usage: family_set_up
#   Marie, a parent: her desktop's settings, a web app, a letter, a Wi-Fi
#   network, the parental code, a note to each child, and the family's backup
#   on a USB drive (needs a USB controller named xhci). And what our apps keep
#   for an account, in hers and in the test user's, who opens these apps.
family_set_up() {
    local child account
    log "Setting up a family"
    vm "useradd -m -c Marie -G wheel marie && echo marie:${DEMO_PASSWORD} | chpasswd" \
        || fail "Could not create Marie's account"
    account_picture marie comet
    # As COSMIC Settings writes them, each a value that no version of the image
    # had (sterenn-migrate-defaults brings the others to the current one)
    vm "runuser -u marie -- bash -s" <<'FILES' || fail "Could not write Marie's settings"
set -e
cd
put() { mkdir -p "$(dirname "$1")" && cat > "$1"; }
cosmic=.config/cosmic/com.system76
put "${cosmic}.CosmicTheme.Mode/v1/is_dark" <<< false
put "${cosmic}.CosmicAppList/v1/favorites" <<< '["com.system76.CosmicFiles", "org.mozilla.firefox"]'
put "${cosmic}.CosmicAppletTime/v1/military_time" <<< false
put "${cosmic}.CosmicPanel.Dock/v1/anchor" <<< Left
put "${cosmic}.CosmicSettings.Shortcuts/v1/custom" <<< '{(modifiers: [Super], key: "F9"): Spawn("cosmic-files")}'
put "${cosmic}.CosmicBackground/v1/all" <<'WALLPAPER'
(
    output: "all",
    source: Path("/usr/share/backgrounds/sterenn/sterenn-comet.jpg"),
    filter_by_theme: true,
    rotation_frequency: 300,
    filter_method: Lanczos,
    scaling_mode: Zoom,
    sampling_method: Alphanumeric,
)
WALLPAPER
put .local/share/applications/io.github.sterenn_os.WebApp_example_org.desktop <<'WEBAPP'
[Desktop Entry]
Type=Application
Name=Example
Exec=flatpak run org.mozilla.firefox https://example.org/
Categories=X-Sterenn-WebApp;
WEBAPP
put Documents/letter.txt <<< "a letter to keep"
FILES
    # A default once, chosen by a new account: kept since a new account has the
    # list of the defaults
    if vm "test -s /etc/skel/.local/state/sterenn/defaults.list"; then
        vm "runuser -u marie -- sh -c 'echo Never > \
            ~/.config/cosmic/com.system76.CosmicPanel.Dock/v1/autohide'" || fail "Could not write Marie's dock"
    fi
    for account in marie "${DEMO_USER}"; do
        vm "runuser -u ${account} -- bash -s" <<'FILES' || fail "Could not write the apps' files of ${account}"
set -e
cd
put() { mkdir -p "$(dirname "$1")" && cat > "$1"; }
put .config/sterenn/capsule.json <<< '{"v":1,"tell":true}'
put .config/sterenn/sky.json <<< '{"v":1,"tell":true}'
put .local/state/sterenn/capsule.json <<< '{"v":1,"days":["2026-12-01","2026-12-02"]}'
put .local/state/sterenn/missions.json <<< '{"v":1,"done":{"polaris-4":1765720000}}'
put .local/share/sterenn/sky/notebook.json <<< '{"v":1,"seen":{"saturn":"2026-12-14"}}'
FILES
    done
    vm "nmcli connection add type wifi con-name Home ifname '*' ssid Home autoconnect no \
            wifi-sec.key-mgmt wpa-psk wifi-sec.psk only-for-this-test >/dev/null" \
        || fail "Could not save the Wi-Fi network"
    vm "echo 482913 | /usr/libexec/sterenn-parental-helper set-code" || fail "Could not set the parental code"
    # (a new account's box is made a moment later)
    for child in lea tom; do
        wait_for 60 "test -d /var/lib/sterenn/board/${child}" || fail "${child} has no box for the notes"
        vm "runuser -u marie -- sh -c 'umask 022 && cat > \
                /var/lib/sterenn/board/${child}/0123456789abcdef0123456789abcdef.note'" \
            <<< '{"v":1,"all":false,"text":"See you at four"}' || fail "Could not leave a note to ${child}"
    done
    vm "runuser -u marie -- sh -c 'echo backed-up > ~/Documents/old.txt'" || fail "Could not write Marie's file"
    family_backup_made
    # Deleted since: only the copy has it
    vm "rm /home/marie/Documents/old.txt" || fail "Could not delete Marie's file"
}

family_backup_made() {
    # shellcheck disable=SC2034 # set by backup_set_up
    local disk="" uuid=""
    problem() { fail "The family's backup, before the update: $*"; }
    backup_set_up "$(vm 'id -u marie')"
}

# Usage: family_files <name> [all]
#   Keeps what people set up or wrote in ${WORK}/<name>.tar.gz: the homes, the
#   files of our programs, the accounts' pictures, and /etc, where it differs
#   from the image (whole with "all"). Not the caches, Homebrew, nor what
#   Firefox and the desktop of the test user write by themselves.
family_files() {
    vm "bash -s -- ${DEMO_USER} ${2:-changed}" > "${WORK}/$1.tar.gz" <<'LIST' || fail "Could not read the family's files"
set -euo pipefail
cd /
{
    find var/home -path "var/home/$1" -prune -o \( -name .cache -o -name .var -o -name .mozilla -o -name linuxbrew \) -prune \
        -o \( -type f -o -type l \) -size -1024k -print0 || true
    find "var/home/$1"/.config/sterenn "var/home/$1"/.local/{share,state}/sterenn var/lib/sterenn \
        var/lib/AccountsService \( -type f -o -type l \) -size -1024k -print0 || true
    find etc -type f -size -1024k -print0 | while IFS= read -r -d '' file; do
        [[ "$2" == changed ]] && cmp -s "${file}" "usr/${file}" || printf '%s\0' "${file}"
    done
} | tar -czf - --null --no-recursion --files-from - --ignore-failed-read --warning=no-file-changed || (($? == 1))
LIST
}

# Usage: family_kept <when> [folder...]
#   What family_files kept as "family-before" is still there: all of it, or
#   what is in the folders. Returns 1 when something is lost.
family_kept() {
    local when="$1" failed=0 unread
    shift
    log "The family's files ${when}"
    family_files family-now all
    python3 -I "${TESTS_DIR}/kept-files.py" "${WORK}/family-before.tar.gz" "${WORK}/family-now.tar.gz" "$@" \
        || failed=1
    # What our programs cannot read, they put aside under these names
    unread="$(vm "find /var/home /var/lib/sterenn \\( -name '*.unreadable' -o -name '*.damaged' \\) || true")"
    [[ -z "${unread}" ]] \
        || { echo "::error::Files our programs could not read ${when}: ${unread//$'\n'/, }"; failed=1; }
    return "${failed}"
}

# Usage: family_apps_open
#   The test user's session (demo_login) after the update: what starts with
#   it runs, a terminal greets, and the App Library, our apps and COSMIC's
#   open. They read what the version before left in the account and write it
#   again.
family_apps_open() {
    local command program name
    # (the apps that open at login are there)
    sleep 20
    no_first_run
    panel_seen || app_problem "the panel is not drawn after the update"
    screenshot "${SHOTS}/after-desktop"
    login_services
    terminal_checks || true
    monitor "sendkey meta_l-a"
    sleep 5
    screenshot "${SHOTS}/after-app-library"
    monitor "sendkey esc"
    sleep 3
    for command in /usr/libexec/sterenn-{sky,capsule,tools,downloads,tour,parental-controls,updates} \
        "/usr/libexec/sterenn-tools --quick" cosmic-files cosmic-settings cosmic-store cosmic-term; do
        program="${command%% *}"
        name="${command##*/}"
        name="${name/ --/-}"
        # An older image does not have each of them
        vm "command -v ${program}" >/dev/null || { log "${name}: not in this image"; continue; }
        echo -n "${name} after the update: "
        # shellcheck disable=SC2086 # the program, then its argument
        window_open ${command} || { app_problem "${name} did not start"; continue; }
        # These two fill their first window late: from rpm-ostree and flatpak,
        # and from the app catalogs
        case "${name}" in
            sterenn-tools | cosmic-store) sleep 6 ;;
        esac
        app_shown "${program}" watched
        screenshot "${SHOTS}/after-${name}"
        # (not its agent nor its applet, which have other arguments)
        close_app "^(/usr/bin/)?${command}\$"
    done
}

# Usage: family_backup_kept
#   The copy made by the version before opens, and a new one is made. Returns
#   1 when something is wrong.
family_backup_kept() {
    local backup_failed=0 uid copies="" oldest shown state=/var/lib/sterenn/backup/state.json
    local backup=/usr/libexec/sterenn-backup
    problem() { echo "::error::The family's backup, after the update: $*"; backup_failed=1; }
    log "The family's backup after the update"
    uid="$(vm 'id -u marie')"
    vm "runuser -u marie -- sh -c 'echo new > ~/Documents/new.txt'" || problem "could not write a new file"
    # (waits for the copy that starts with the computer, the drive in)
    vm "systemctl start sterenn-backup.service" || problem "its service failed"
    vm "jq -e '.last != null and .problem == null' ${state} >/dev/null" \
        || { problem "no copy: $(vm "cat ${state}" 2>&1)"
             vm "journalctl -b -u sterenn-backup.service --no-pager -n 30" || true; }
    copies="$(vm "PKEXEC_UID=${uid} ${backup} dates marie" | sort)" || copies=""
    (( $(grep -c . <<< "${copies}") >= 2 )) || problem "fewer than two copies: ${copies:-none}"
    oldest="$(awk 'NF { print $2; exit }' <<< "${copies}")"
    shown="$(vm "PKEXEC_UID=${uid} ${backup} open marie ${oldest:-none} 2>/run/backup-open.log")" \
        || problem "the first copy did not open: $(vm "cat /run/backup-open.log" 2>/dev/null)"
    vm "runuser -u marie -- grep -qx backed-up '${shown}/Documents/old.txt'" \
        || problem "the file deleted before the update is not in the first copy (${shown:-not open})"
    vm "PKEXEC_UID=${uid} ${backup} close" || true
    return "${backup_failed}"
}
