#!/usr/bin/bash
# Boot smoke test: installs the image to a virtual disk with `bootc install`,
# boots it in QEMU (UEFI with Secure Boot, KVM) and checks over SSH that the
# system starts cleanly, with the first-boot apps and the login screen. Then
# logs in a test user, takes the screenshots of the desktop (desktop_tour in
# vm-lib.sh), runs the user's ujust recipes and checks that no COSMIC program
# crashed.
#
# Usage: tests/vm-boot-test.sh <image> <output dir>
#   <image> must be in the root (sudo) podman storage.
#   BOOT_TEST=short leaves out the desktop tour and the checks of the apps:
#   the full test runs on another build of the same system (build-image.yml).
# Needs: podman, qemu-system-x86_64, OVMF, socat, openssh-client, jq, KVM.
set -euo pipefail
trap 'echo "::error::Command failed at line ${LINENO}: ${BASH_COMMAND}"' ERR

IMAGE="$1"
OUT="$(realpath -m "$2")"
TARGET_IMGREF="${TARGET_IMGREF:-ghcr.io/sterenn-os/sterenn:testing}"
# shellcheck source=tests/vm-lib.sh
source "$(dirname "$0")/vm-lib.sh"
SYSTEM_FILES="$(dirname "$0")/../system_files"

vm_install "${IMAGE}" "${TARGET_IMGREF}"
# The SBOM of build.yml starts once the image is installed
if [[ -n "${INSTALLED_MARK:-}" ]]; then
    touch "${INSTALLED_MARK}" || warning "Could not write ${INSTALLED_MARK}: the SBOM will not start"
fi
# A second, empty disk for Other disks (disks_prepare in vm-lib.sh). The
# SPICE channel of spice-vdagent, as GNOME Boxes and virt-manager give their
# virtual machines, and a VNC server to resize the "window" through
# (login_screen_size_checks and window_size_checks in vm-lib.sh). A tablet to click on the panel (pointer
# in vm-lib.sh). A sound card that plays to nothing (sound_checks). A USB
# controller for the stick plugged in later (session_watch_checks).
truncate -s 1G "${WORK}/data.raw"
# shellcheck disable=SC2054 # QEMU options are comma-separated
VM_EXTRA_ARGS=(-drive file="${WORK}/data.raw",format=raw,if=virtio
    -spice unix=on,addr="${WORK}/spice.sock",disable-ticketing=on
    -device virtio-serial-pci
    -chardev spicevmc,id=vdagent,name=vdagent
    -device virtserialport,chardev=vdagent,name=com.redhat.spice.0
    -vnc unix:"${WORK}/vnc.sock"
    -device virtio-tablet-pci
    -audiodev none,id=sound -device ich9-intel-hda -device hda-output,audiodev=sound
    -device qemu-xhci,id=xhci)
# The website's screenshots show a family's afternoon, whatever the hour the
# test runs at: the time zone of a city where it is about 16:00 (Tonight's
# sky takes its town from it)
VM_TIME_ZONE="$(afternoon_time_zone)"
log "Time zone: ${VM_TIME_ZONE}, $(TZ="${VM_TIME_ZONE}" date '+%A %H:%M') there"
vm_start
vm_wait_ssh

errors=0
vm_check_system boot || errors=1
vm_check_tuning boot || errors=1
vm_check_locks || errors=1
# Startup time and memory in use at the login screen, to follow over time
# (a virtual machine: compare runs with each other, not with real computers).
# The login screen comes 14 to 22 s after the kernel, by the runner's CPU,
# and 22 to 35 s with the NVIDIA drivers. `just boot-figures` lists those of
# the last builds.
SLOW_LOGIN=25
[[ "${IMAGE}" != *-nvidia* ]] || SLOW_LOGIN=37
boot_time="$(vm "systemd-analyze time" 2>/dev/null | head -n 1 || true)"
memory="$(vm "free -m" 2>/dev/null | awk '/^Mem/ { print $3 " MB used, " $7 " MB available" }' || true)"
greeter="$(vm "systemctl show cosmic-greeter.service -P ActiveEnterTimestampMonotonic" 2>/dev/null || true)"
[[ "${greeter}" =~ ^[0-9]+$ ]] || greeter=""
slow="$(( ${greeter:-0} > SLOW_LOGIN * 1000000 ))"
greeter="${greeter:+$(awk -v us="${greeter}" 'BEGIN { printf "%.1f s", us / 1e6 }')}"
(( slow == 0 )) || warning "The login screen started after ${greeter}, ${SLOW_LOGIN} s at most expected"
log "Boot: ${boot_time:-unknown}; login screen started at ${greeter:-unknown} (from power on of the kernel); memory at the login screen: ${memory:-unknown}"
# What the startup waited for, slowest first, then the steps that only run
# when they find the image changed
vm "systemd-analyze critical-chain; systemd-analyze blame | head -n 15; \
    systemd-analyze blame | grep -E ' (ldconfig|systemd-hwdb-update|systemd-update-done)\.service$'" || true
vm_status | jq -e --arg ref "${TARGET_IMGREF}" \
    '.status.booted.image.image.image == $ref' >/dev/null \
    || { echo "::error::The booted image is not ${TARGET_IMGREF}"; errors=1; }
# `bootc install` here, like a manual `bootc switch`, records the image
# without signature verification: sterenn-signed-updates must offer to
# turn it on (dry run: the real switch would download the published image).
# Its timer is stopped first so it does not start that download mid-test.
vm "systemctl stop sterenn-signed-updates.timer"
signed_updates="$(vm "/usr/libexec/sterenn-signed-updates --dry-run")" || signed_updates=""
echo "${signed_updates}"
grep -q 'would turn on the signature check' <<<"${signed_updates}" \
    || { echo "::error::sterenn-signed-updates would not turn on the signature check"; errors=1; }

# Network exposure: the firewall is on, and only known services listen on
# the network. Desktop firewall zones (such as Fedora Workstation's) let
# other computers reach any port above 1024, so a new service listening there
# would be reachable on every network the computer joins. sshd only runs for
# these tests.
firewall="$(vm 'firewall-cmd --state && firewall-cmd --list-all' 2>&1)" \
    || { echo "::error::firewalld is not running: ${firewall}"; errors=1; }
echo "Firewall (default zone): ${firewall}"
listening='sshd|sshd-session|avahi-daemon|NetworkManager|chronyd|tailscaled|systemd-resolve|cupsd|cups-browsed'
listeners="$(vm "ss -H -tulnp" 2>&1)" || listeners=""
echo "${listeners}"
unexpected="$(awk '$5 !~ /^(127\.|\[::1\]|\[::ffff:127\.)/' <<<"${listeners}" \
    | grep -vE "users:\(\(\"(${listening})\"" || true)"
if [[ -n "${unexpected}" ]]; then
    echo "::error::Unexpected services listening on the network:"
    echo "${unexpected}"
    errors=1
fi
# The same once a session has opened every app of ours (TCP only: a program
# asks questions over UDP from a port of its own). kdeconnectd: Your phone
# was open. A port on 127.0.0.1 is within reach of the other accounts, a
# child's too: to look at.
session_listeners() {
    local tcp unknown
    tcp="$(vm "ss -H -tlnp" 2>&1)" || tcp="not known: ${tcp}"
    echo "Listening with a session open:"
    echo "${tcp}"
    unknown="$(grep -vE "users:\(\(\"(${listening}|kdeconnectd)\"" <<<"${tcp}" || true)"
    [[ -n "${unknown}" ]] || return 0
    if grep -qvE '^LISTEN +[0-9]+ +[0-9]+ +(127\.|\[::1\]|\[::ffff:127\.)' <<<"${unknown}"; then
        echo "::error::Unexpected programs listening on the network with a session open: $(xargs <<<"${unknown}")"
        return 1
    fi
    warning "Unexpected programs listening on this computer with a session open: $(xargs <<<"${unknown}")"
}

# Tailscale sends nothing before someone signs in: its log uploads are off
# (tailscaled.service.d/sterenn-no-logs.conf)
tailscale_env="$(vm "systemctl show -P Environment tailscaled.service")" || tailscale_env=""
grep -qw 'TS_NO_LOGS_NO_SUPPORT=true' <<<"${tailscale_env}" \
    || { echo "::error::tailscaled would upload its logs to log.tailscale.com (environment: ${tailscale_env})"; errors=1; }

# First-boot apps (flatpak-preinstall.service): every app of the image's list
# (this checkout's, which the image was built from) is installed, and every
# default application (Papers, Loupe, Gear Lever for AppImages...) has its
# launcher
preinstall_problem() { echo "::error::First-boot apps: $*"; errors=1; }
wait_for 600 '[ "$(systemctl show -P ActiveState flatpak-preinstall.service)" != activating ]' \
    || preinstall_problem "flatpak-preinstall.service still runs after 10 minutes"
# What the first boot downloaded (the first-boot apps and their catalog, as
# the network cards count it), and the system's and /var's size on disk then,
# to follow over time like the startup time
first_boot="$(vm 'for nic in /sys/class/net/*; do [ "${nic##*/}" = lo ] || cat "${nic}/statistics/rx_bytes"; done' 2>/dev/null \
    | awk '{ rx += $1 } END { printf "%d MB downloaded", rx / 1e6 }')" || first_boot=""
system_size="$(vm 'du -sm /sysroot/ostree/repo' 2>/dev/null | cut -f1)" || system_size=""
var_size="$(vm 'du -sxm /var' 2>/dev/null | cut -f1)" || var_size=""
log "First boot: ${first_boot:-download unknown}; system ${system_size:-?} MB on disk, /var ${var_size:-?} MB"
wanted="$(awk '/^\[Flatpak Preinstall / { app = substr($3, 1, length($3) - 1) }
    /^IsRuntime=false/ { print app }' "${SYSTEM_FILES}/usr/share/flatpak/preinstall.d/sterenn.preinstall" | sort -u)"
installed="$(vm 'flatpak list --system --app --columns=application' | sort -u)" || installed=""
echo "Installed flatpaks:"
echo "${installed}"
[[ -n "${wanted}" ]] || preinstall_problem "no app in the list of first-boot apps"
missing="$(comm -23 <(echo "${wanted}") <(echo "${installed}") | xargs)"
[[ -z "${missing}" ]] || preinstall_problem "not installed: ${missing}"
for launcher in $(sed -n '/^\[Default Applications\]/,/^\[/{s/^[a-z][^=]*=//p}' \
        "${SYSTEM_FILES}/etc/xdg/mimeapps.list" | tr ';' '\n' | sort -u); do
    vm "test -e /usr/share/applications/${launcher} || test -e /var/lib/flatpak/exports/share/applications/${launcher}" \
        || preinstall_problem "the default application ${launcher} has no launcher"
done
# The app catalog of each remote, which COSMIC Store lists (Explore page,
# categories, search): downloaded before the first-boot apps by
# sterenn-flatpak-catalog.service. (The Store started by the desktop tour
# cannot download it itself: it is not in an active local session.)
catalog_units="sterenn-flatpak-catalog.service flatpak-appstream-refresh.timer flatpak-appstream-refresh.service"
for remote in flathub cosmic; do
    catalog="/var/lib/flatpak/appstream/${remote}/x86_64/active"
    if ! vm "test -s ${catalog}/appstream.xml.gz || test -s ${catalog}/appstream.xml"; then
        preinstall_problem "no app catalog for the ${remote} remote: COSMIC Store lists none of its apps"
        vm "systemctl status --no-pager ${catalog_units}; journalctl -b --no-pager -n 40 \
            -u sterenn-flatpak-catalog.service -u flatpak-appstream-refresh.service; ls -la ${catalog%/*}" || true
    fi
done

# `ujust report-bug` lists the image and the booted deployment
bug_report="$(vm "ujust report-bug print")" || bug_report=""
echo "${bug_report}"
grep -qE '^Image: sterenn(-nvidia)? F[0-9]' <<<"${bug_report}" \
    && grep -qE '^Booted: F[0-9][^ ]* +.*ghcr\.io/sterenn-os/sterenn' <<<"${bug_report}" \
    || { echo "::error::ujust report-bug does not show the image and the booted deployment"; errors=1; }
grep -qE '^Free disk space: [0-9.,]+[KMGT]' <<<"${bug_report}" \
    || { echo "::error::ujust report-bug does not show the free disk space"; errors=1; }

# `ujust switch-channel` reads the channel this system follows (the tag of
# TARGET_IMGREF, as installed above, latest is another name of testing). Switching
# itself would download the published image
channel="$(vm "ujust switch-channel status" 2>&1)" || channel=""
echo "${channel}"
expected="${TARGET_IMGREF##*:}"
[[ "${expected}" != latest ]] || expected=testing
case "${expected}" in
    stable|testing|dev)
        grep -q "^Channel: ${expected} " <<<"${channel}" \
            || { echo "::error::ujust switch-channel status does not show the ${expected} channel"; errors=1; } ;;
esac

# Updates app: what it shows (read from rpm-ostree, as in the user's session)
# on a new install: this version, the channel, no previous version yet
updates="$(vm "/usr/libexec/sterenn-updates --status" 2>&1)" || updates=""
echo "${updates}"
grep -qE '^current: [0-9]' <<<"${updates}" \
    && grep -qx 'previous: none' <<<"${updates}" \
    || { echo "::error::sterenn-updates --status does not show the version"; errors=1; }
case "${expected}" in
    stable|testing|dev)
        grep -qx "channel: ${expected}" <<<"${updates}" \
            || { echo "::error::sterenn-updates --status does not show the ${expected} channel"; errors=1; } ;;
esac
# The older stable versions it offers (stable-YYYYMMDD tags of the registry)
older="$(vm "/usr/libexec/sterenn-updates --older" 2>&1)" || older=""
echo "Older stable versions: ${older//$'\n'/ }"
grep -qE '^stable-[0-9]{8}$' <<<"${older}" \
    || warning "sterenn-updates --older lists no older stable version (${older})"
# Its root helper only does what it is meant to: no rollback without a
# previous version, no tag other than stable-YYYYMMDD
vm "/usr/libexec/sterenn-updates-helper rollback" 2>/dev/null \
    && { echo "::error::sterenn-updates-helper rolled back without a previous version"; errors=1; }
vm "/usr/libexec/sterenn-updates-helper pin testing" 2>/dev/null \
    && { echo "::error::sterenn-updates-helper pinned something else than a stable-YYYYMMDD tag"; errors=1; }
# The login screen showed: this version is one to go back to
wait_for 60 "grep -q '^sha256:' /var/lib/sterenn/starts/good" \
    || { echo "::error::sterenn-start-watch did not note that the login screen showed"; errors=1; \
         vm 'journalctl -b --no-pager -u sterenn-start-watch.service; loginctl list-sessions; loginctl show-seat seat0' || true; }
# and the boot menu stays hidden at the next start (/boot is read-only
# outside of that unit)
vm "grub2-editenv list" | grep -qx 'boot_success=1' \
    || { echo "::error::GRUB's flag of a good start is not set"; errors=1; \
         vm 'grub2-editenv list; ls -l /boot/grub2; journalctl -b --no-pager -u sterenn-start-watch.service' || true; }
# The only version has its name in the boot menu
boot_names_right || { echo "::error::The boot menu does not name the version (above)"; errors=1; }
# A version left behind with "Go back" is not installed again by uupd
# (through sterenn-bootc), until a newer one is out. The published
# image of TARGET_IMGREF is an update for this test build: set it aside as
# the Updates app's helper would, then pretend another version was.
hold=/var/lib/sterenn/update-hold checked=/var/lib/sterenn/update-checked
wrong_check() { # <what is wrong> <what the check said>
    echo "::error::$1"
    echo "The check said: ${2:-nothing}"
    vm 'tail -n +1 /var/lib/sterenn/update-* /run/sterenn/update-*' 2>&1 || true
    errors=1
}
upgrade_check="$(ask_registry "bootc upgrade --check")" || [[ $? -eq 75 ]] \
    || wrong_check "bootc's check failed" "${upgrade_check}"
# While a check runs, bootc can say that it waits before its answer: the
# answer must stay readable for the programs that ask it (vm_status)
answer="$(vm 'bootc upgrade --check > /dev/null 2>&1 & sleep 0.5; bootc status --json; wait')" || answer=""
log "bootc's status during a check starts with: $(head -n 1 <<<"${answer}" | cut -c 1-60)"
sed -n '/^{/,$p' <<<"${answer}" | jq -e .status.booted >/dev/null \
    || { echo "::error::bootc's status cannot be read during a check"; errors=1; }
available="$(sed -n 's/^  Digest: //p' <<<"${upgrade_check}" | head -n 1)"
if [[ -n "${available}" ]]; then
    held_check="$(ask_registry "mkdir -p ${hold%/*} && echo '${available} 44.test' > ${hold} \
        && /usr/libexec/sterenn-bootc upgrade --check")" \
        || wrong_check "sterenn-bootc's check failed (exit $?)" "${held_check}"
    echo "${held_check}"
    grep -q '^No changes in: ' <<<"${held_check}" && vm "test -s ${hold}" \
        || wrong_check "sterenn-bootc's check does not leave out the version set aside" "${held_check}"
    # Up to date: noted for the Updates app (updates_checked.rs), an update
    # found is not
    vm "test -e ${checked}" || { echo "::error::sterenn-bootc did not note the check"; errors=1; }
    vm "rm -f ${checked}"
    # (the note is written at each try: the check removes it)
    new_check="$(ask_registry "echo 'sha256:0000000000000000000000000000000000000000000000000000000000000000 44.old' > ${hold} \
        && /usr/libexec/sterenn-bootc upgrade --check")" \
        || wrong_check "sterenn-bootc's check failed (exit $?)" "${new_check}"
    grep -q '^Update available for: ' <<<"${new_check}" && vm "test ! -e ${hold} && test ! -e ${checked}" \
        || wrong_check "sterenn-bootc's check does not offer a newer version after one was set aside" "${new_check}"
    vm "rm -f ${hold}"
    # "Check now" runs the same check in its own unit, sandboxed, and notes
    # the version found for the Updates app. `ujust check-update` starts
    # that unit and says what it found
    found=/run/sterenn/update-found.json
    vm "rm -f ${found}"
    if ! check_update="$(ask_registry "timeout 300 ujust check-update")"; then
        echo "${check_update}"
        vm "journalctl -b --no-pager -o cat -u sterenn-update-check.service | tail -n 30" || true
        echo "::error::Check now (ujust check-update, sterenn-update-check.service) failed"
        errors=1
    fi
    [[ "$(vm "jq -r .digest ${found}" 2>/dev/null)" == "${available}" ]] \
        || wrong_check "Check now did not note ${available} for the Updates app" "${check_update}"
    grep -q '^A new version is available: ' <<<"${check_update}" \
        || wrong_check "ujust check-update does not say that a new version is available" "${check_update}"
else
    warning "No update offered for ${TARGET_IMGREF} (${upgrade_check}): the update hold was not tested"
fi

# FlatPark is off by default. `ujust toggle-flatpark` turns it on at the
# lowest priority with its filter, and off again. The one-time cleanup for
# systems where another image turned it on removes it when no app uses it.
flatpark_state() { # --user (the installation COSMIC Store manages) or --system
    vm "flatpak remotes $1 --columns=name,priority,filter" | awk '$1 == "flatpark" {print $2, $3}'
}
flatpark_problem() { echo "::error::FlatPark: $*"; errors=1; }
vm 'test -e /var/lib/sterenn/flatpark-off-done' \
    || flatpark_problem "sterenn-flatpark-off.service did not run"
[[ -z "$(flatpark_state --user)$(flatpark_state --system)" ]] || flatpark_problem "on by default"
vm 'ujust toggle-flatpark on' || flatpark_problem "ujust toggle-flatpark on failed"
state="$(flatpark_state --user || true)"
echo "FlatPark priority and filter: ${state}"
[[ "${state}" == "0 /usr/share/flatpak/flatpark.filter" ]] \
    || flatpark_problem "not on at priority 0 with its filter after ujust toggle-flatpark on"
vm 'ujust toggle-flatpark off' || flatpark_problem "ujust toggle-flatpark off failed"
[[ -z "$(flatpark_state --user)" ]] || flatpark_problem "still on after ujust toggle-flatpark off"
# As another image leaves it: system-wide, from remotes.d
vm 'flatpak remote-add --system flatpark /usr/share/sterenn/flatpak/flatpark.flatpakrepo \
        && rm /var/lib/sterenn/flatpark-off-done && systemctl start sterenn-flatpark-off.service' \
    || flatpark_problem "sterenn-flatpark-off.service failed"
[[ -z "$(flatpark_state --system)" ]] || flatpark_problem "sterenn-flatpark-off.service left it on"

# A picture of the login screen (up for minutes by now: the system only
# counts as started once the first-boot apps are installed)
sleep 5
screenshot login-screen

if (( errors == 0 )) && [[ "${BOOT_TEST:-full}" == short ]]; then
    desktop_login || { echo "::error::The test user could not log in to a COSMIC session"; errors=1; }
    for problem in "${DESKTOP_PROBLEMS[@]}"; do
        echo "::error::${problem}"
        errors=1
    done
    vm_check_crashes boot || errors=1
    demo_journal
elif (( errors == 0 )); then
    image_facts
    # The login screen follows the virtual machine's window, as the desktop
    # does (window_size_checks, later)
    login_screen_size_checks || errors=1
    disks_prepare || errors=1
    desktop_tour || { echo "::error::The test user could not log in to a COSMIC session"; errors=1; }
    # A new account: its first login and Firefox must be right (vm-lib.sh)
    for problem in "${DESKTOP_PROBLEMS[@]}"; do
        echo "::error::${problem}"
        errors=1
    done
    session_listeners || errors=1
    if vm "id ${DEMO_USER}" >/dev/null 2>&1; then
        # The user's own runtime folder (just writes there), not root's from SSH
        ujust_checks="$(vm "runuser -u ${DEMO_USER} -- env -u XDG_RUNTIME_DIR ${DEMO_ENV:-} bash -s" \
            < "${TESTS_DIR}/vm-ujust-checks.sh" 2>&1)" \
            || ujust_checks="FAIL could not run the checks as ${DEMO_USER}: ${ujust_checks}"
        echo "${ujust_checks}"
        while IFS= read -r line; do
            [[ "${line}" == "FAIL "* ]] && { echo "::error::${line#FAIL }"; errors=1; }
        done <<< "${ujust_checks}"
        sound_checks || errors=1
        brew_checks || errors=1
        saved_passwords_checks || errors=1
        disks_checks || errors=1
        session_watch_checks || errors=1
        board_checks || errors=1
        backup_checks || errors=1
        archive_checks || errors=1
        name_checks || errors=1
        downloads_checks || errors=1
        video_checks || errors=1
        torrent_checks || errors=1
        browser_checks || errors=1
        switch_user_checks || errors=1
        # (the session is unlocked again from here)
        downloads_shot
        parental_checks || errors=1
        # What a child's account may not do, with those rules
        parental_limits="$(vm "bash -s -- ${PARENTAL_CHILD} ${DEMO_USER}" \
            < "${TESTS_DIR}/vm-parental-checks.sh" 2>&1)" \
            || parental_limits+=$'\nFAIL could not run the checks'
        echo "${parental_limits}"
        while IFS= read -r line; do
            [[ "${line}" == "FAIL "* ]] && { echo "::error::Parental controls: ${line#FAIL }"; errors=1; }
        done <<< "${parental_limits}"
        # With the locks of the children's requests, made since the start
        vm_check_locks || errors=1
    fi
    # Display "Large" and back, then the screen follows the virtual
    # machine's window. Once the screenshots are taken: after the resizes,
    # COSMIC's dock keeps a piece of itself where it was drawn at 1600x900,
    # which would show in them. The theme back and forth too. Before the crash
    # check: none must crash COSMIC.
    if vm "pgrep -u ${DEMO_USER} -x cosmic-panel" >/dev/null 2>&1; then
        display_checks || errors=1
        window_size_checks || errors=1
        theme_checks="$(vm "runuser -u ${DEMO_USER} -- env ${DEMO_ENV:-} bash -s" \
            < "${TESTS_DIR}/vm-theme-checks.sh" 2>&1)" \
            || theme_checks+=$'\nFAIL could not run the checks'
        echo "${theme_checks}"
        while IFS= read -r line; do
            [[ "${line}" == "FAIL "* ]] && { echo "::error::Theme: ${line#FAIL }"; errors=1; }
        done <<< "${theme_checks}"
        # The compositor takes the dark theme back too
        demo_dark_theme true || errors=1
    fi
    vm_check_crashes boot || errors=1
    # After the crash check: applets dump their core when the panel they
    # belong to is stopped
    if vm "pgrep -u ${DEMO_USER} -x cosmic-panel" >/dev/null 2>&1; then
        panel_after_sizes_checks || errors=1
    fi
    # Last: it closes the test user's session
    if vm "id ${DEMO_USER}" >/dev/null 2>&1; then
        before_log_out="$(journal_end)" || before_log_out=""
        parental_time_up_checks || errors=1
        stop_times 0 "log out" "${before_log_out}" || errors=1
        # Without rules left, the boot menu is unlocked
        vm 'rm -f /var/lib/sterenn/parental-rules/*.json'
        wait_for 60 'test ! -e /boot/grub2/user.cfg' \
            || { echo "::error::The boot menu stays locked without rules"; errors=1; }
    fi
    # The website and the README show some of these screenshots: dark ones
    python3 -I "${TESTS_DIR}/check-site-shots.py" "${OUT}/${SHOTS}" || errors=1
    # and each shows what the site's texts say of it (website/guide/shows.txt)
    python3 -I "${TESTS_DIR}/check-site-pictures.py" "${OUT}/${SHOTS}" || errors=1
    # A picked account picture's ring: round and centered on it
    python3 -I "${TESTS_DIR}/check-avatar-rings.py" "${OUT}/${SHOTS}" || errors=1
    demo_journal
fi
# /var after the test's use: a session, a few apps, the parental checks
log "/var after the test: $(vm 'du -sxm /var' 2>/dev/null | cut -f1 || echo '?') MB (${var_size:-?} MB after the first boot)"

# (last: it changes the settings of the next starts)
[[ "${IMAGE}" != *-nvidia* ]] || no_nvidia_driver_checks || errors=1

(( errors == 0 )) || fail "Boot test failed (see the logs and screenshot in the artifacts)"
log "Boot test passed"
