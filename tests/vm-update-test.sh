#!/usr/bin/bash
# Update test: installs a published image (the current `stable`), boots it,
# logs a user in, then updates it to another published image by its automatic
# update, signature checked. Checks that the updated system starts cleanly,
# keeps files, /etc and the children's rules, and can download the next
# version. Then goes back, starts the updated system once more, and turns its
# login screen off: the third start goes back by itself.
#
# Usage: tests/vm-update-test.sh <from image> <to image> <output dir>
#   Both images are registry references, e.g.
#   ghcr.io/sterenn-os/sterenn:stable ghcr.io/sterenn-os/sterenn:20261106
# Needs: podman, skopeo, qemu-system-x86_64, OVMF, socat, openssh-client, jq, KVM.
set -euo pipefail
trap 'echo "::error::Command failed at line ${LINENO}: ${BASH_COMMAND}"' ERR

FROM="$1"
TO="$2"
OUT="$(realpath -m "$3")"
[[ "${RETURNS:-1}" == [1-6] ]] || { echo "::error::RETURNS is a number from 1 to 6"; exit 1; }
# shellcheck source=tests/vm-lib.sh
source "$(dirname "$0")/vm-lib.sh"

# Reboots and waits for the new boot to answer over SSH
vm_reboot() {
    local old new deadline=$((SECONDS + 600))
    old="$(vm cat /proc/sys/kernel/random/boot_id)"
    log "Rebooting the virtual machine"
    vm 'systemctl reboot' || true
    until new="$(vm cat /proc/sys/kernel/random/boot_id 2>/dev/null)" && [[ "${new}" != "${old}" ]]; do
        if (( SECONDS > deadline )); then
            screenshot "no-reboot"
            tail -n 50 "${OUT}/${VM_SERIAL:-serial.log}" || true
            fail "The virtual machine did not come back within 10 minutes of the reboot"
        fi
        sleep 10
    done
    log "The virtual machine is back"
}

# The children of step 2b: Léa with the web filter and apps validated by a
# parent, Tom past his hour of screen time today, Paul at bedtime.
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

to_digest="$(skopeo inspect --retry-times 3 --format '{{.Digest}}' "docker://${TO}")"
log "Pulling ${FROM}"
sudo podman pull -q "${FROM}" >/dev/null
from_digest="$(sudo podman image inspect --format '{{.Digest}}' "${FROM}")"
echo "From: ${FROM} (${from_digest})"
echo "To:   ${TO} (${to_digest})"
version_of() { # image: the day of its version, in seconds, then its version
    local version
    version="$(skopeo inspect --retry-times 3 --format '{{index .Labels "org.opencontainers.image.version"}}' "docker://$1")"
    echo "$(date -ud "$(cut -d. -f2 <<<"${version}" | cut -c1-8)" +%s) ${version}"
}
read -r from_day from_version <<<"$(version_of "${FROM}")"
read -r to_day _ <<<"$(version_of "${TO}")"
if [[ "${from_digest}" == "${to_digest}" ]]; then
    log "Both images are the same (${to_digest}): nothing to update"
    exit 0
fi
errors=0

# 1. The old image, installed as from the ISO (which tracks the tag of FROM)
vm_install "${FROM}" "${FROM}"
sudo podman rmi -f "${FROM}" >/dev/null || true
vm_start
vm_wait_ssh
[[ "$(vm_booted_digest)" == "${from_digest}" ]] || fail "The installed system did not boot ${from_digest}"
# Problems of the old image are already known: warnings only
CHECK_LEVEL=warning vm_check_system before-update || true

# What is mounted on /boot: on an install where /boot is a directory of the
# root filesystem, an automount of the EFI system partition stacked there
# makes ostree drop the staged update at shutdown (build_files/50-services.sh)
vm 'findmnt -R /boot; systemctl list-units --all --no-legend --plain "*.automount"' || true
# An image that does not mask the generator yet: mask it here and boot again,
# so the rest of the update can still be tested. The update is finalized by
# the old system, so without this it would never apply.
gpt_auto=/etc/systemd/system-generators/systemd-gpt-auto-generator
if [[ "$(vm "readlink ${gpt_auto}" || true)" != /dev/null ]]; then
    warning "${FROM} predates the /boot automount fix: masking systemd-gpt-auto-generator before the update, as newer images do"
    vm "mkdir -p ${gpt_auto%/*} && ln -sf /dev/null ${gpt_auto}"
    vm_reboot
fi

# 2. Some user data and settings that the update must keep, and a logged in
# user, as on a real system. A file among the parental rules of older
# images, which the update moves to /var.
vm "echo kept > /etc/sterenn-update-test"
vm "install -d /etc/sterenn/parental-controls && echo kept > /etc/sterenn/parental-controls/update-test"
if demo_user && demo_login 00-login-failed-before-update; then
    sleep 30
    vm "pkill -u ${DEMO_USER} -f cosmic-initial-setup" || true
    sleep 8
    mkdir -p "${OUT}/${SHOTS}"
    screenshot "${SHOTS}/00-before-update"
fi
vm "id ${DEMO_USER}" >/dev/null || fail "Could not create the test user"
vm "runuser -u ${DEMO_USER} -- sh -c 'echo kept > ~${DEMO_USER}/update-test'"
demo_journal before-update

# 2b. Three children and their rules (children_rules_hold), made after the
# test user's login so that the login screen still offers that account
# first. Paul's bedtime runs from half an hour ago to four hours from now,
# past the end of the test.
log "Adding three children with their rules"
minute="$(vm 'echo $(( 10#$(date +%H) * 60 + 10#$(date +%M) ))')"
bedtime_start=$(( (minute + 1410) % 1440 ))
bedtime_end=$(( (minute + 240) % 1440 ))
no_limit='"limit":{"enabled":false,"weekdays":120,"weekend":120}'
no_bedtime='"bedtime":{"enabled":false,"start":1230,"end":420}'
declare -A child_rules=(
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
# Problems of the old image are already known: warnings only
children_rules_hold "before the update" warning || true

# 3. The update, then a reboot into it
log "Updating to ${TO}"
# As users get it: once their channel's tag moves, the daily automatic update
# (uupd.service) downloads the new image through sterenn-bootc, signature
# checked, then updates the apps and Homebrew. The channel cannot move before
# this test, so the system is pointed at the new image first (recorded only,
# nothing downloaded). The hardware checks stay on, with limits a busy
# virtual machine passes. sterenn-bootc copies the download progress for the
# Updates app while it runs: a watcher keeps the last copy it saw.
progress=false
vm "grep -q update-progress /usr/libexec/sterenn-bootc" 2>/dev/null && progress=true
# The new image is recorded in the running deployment's origin, under the
# read-only /sysroot: like bootc's other commands, it is made writable in a
# mount namespace of its own, which the rest of the system does not see.
vm "unshare --mount sh -c 'mount -o remount,rw /sysroot \
        && bootc switch --mutate-in-place --enforce-container-sigpolicy --transport registry ${TO}'" \
    || fail "bootc could not point the system at ${TO}"
vm "mkdir -p /run/systemd/system/uupd.service.d \
    && cat > /run/systemd/system/uupd.service.d/50-test.conf && systemctl daemon-reload" <<'EOF'
[Service]
Environment=UUPD_CPU_MAX_LOAD_PERCENT=100 UUPD_MEMORY_MAX_PERCENT=100 UUPD_NETWORK_MAX_BYTES=1000000000000
EOF
if ! vm "(while sleep 1; do cp /run/sterenn/update-progress.jsonl /run/progress-seen 2>/dev/null; done) >/dev/null 2>&1 &
    watcher=\$!
    timeout 1800 systemctl start uupd.service; status=\$?
    kill \${watcher}
    exit \${status}"; then
    vm 'journalctl -b --no-pager -o cat -u uupd.service | tail -n 80' || true
    fail "The automatic update (uupd.service) failed, see its log above"
fi
log "uupd: $(vm 'journalctl -b --no-pager -o cat -u uupd.service' 2>/dev/null \
    | grep -oE '"msg":"[^"]*"' | sort | uniq -c | tr -s ' ' | tr '\n' ';' | cut -c1-1500)"
if [[ "${progress}" == true ]]; then
    seen="$(vm "cat /run/progress-seen" 2>/dev/null)" || seen=""
    echo "Download progress (last lines): $(tail -n 3 <<<"${seen}")"
    grep -q '"type":"ProgressBytes"' <<<"${seen}" \
        || { echo "::error::sterenn-bootc did not record the download progress"; errors=1; }
    if vm "test -e /run/sterenn/update-progress.jsonl"; then
        echo "::error::the download progress was not removed after the download"
        errors=1
    fi
fi
staged="$(vm_status | jq -r '.status.staged.image.imageDigest // empty')"
[[ "${staged}" == "${to_digest}" ]] || fail "The staged update is '${staged}', not ${to_digest}"
# People reboot long after the update is staged, by which time idle
# automounts (2 minutes) have expired: wait as long before rebooting
sleep 180
vm_reboot

# 4. Checks of the updated system
if [[ "$(vm_booted_digest)" != "${to_digest}" ]]; then
    echo "::error::The system did not boot the update ${to_digest}"
    errors=1
    # The staged update is written to the boot loader at shutdown
    # (ostree-finalize-staged): its log from the previous boot
    vm 'journalctl -b -1 --no-pager -u ostree-finalize-staged.service -u ostree-finalize-staged-hold.service; journalctl -b -1 --no-pager -n 60' || true
fi
vm_check_system after-update || errors=1
# The defaults migration at the update's first boot: what it reset in the
# test user's account, and the panel and dock settings the account still has
# of its own
log "Defaults migration: $(vm 'journalctl -b --no-pager -o cat -u sterenn-migrate-defaults.service' \
    | tr '\n' ';' | cut -c1-3000)"
log "Account panel and dock settings: $(vm "find ~${DEMO_USER}/.config/cosmic \\( -path '*CosmicPanel*' \
    -o -path '*CosmicAppList*' \\) -type f -printf '%P | ' 2>&1" | cut -c1-2000)"
# Older images turned FlatPark on by themselves: an update that brings
# sterenn-flatpark-off turns it off (no app was installed from it)
if vm 'test -e /usr/libexec/sterenn-flatpark-off' \
    && vm 'flatpak remotes --system --columns=name' | grep -qx flatpark; then
    echo "::error::FlatPark is still on after the update"
    errors=1
fi
vm "grep -qx kept /etc/sterenn-update-test" \
    || { echo "::error::A change to /etc was lost in the update"; errors=1; }
if vm 'test -e /usr/lib/systemd/system/sterenn-parental-rules-move.service'; then
    vm "grep -qx kept /var/lib/sterenn/parental-rules/update-test && test ! -e /etc/sterenn/parental-controls" \
        || { echo "::error::The parental rules were not moved to /var/lib/sterenn/parental-rules"; errors=1; }
fi
children_rules_hold "after the update" || errors=1
# Nina, at bedtime like Paul: the old image does not have her account
vm "printf '%s\n%s\n' ${DEMO_PASSWORD} '${child_rules[paul]}' \
        | /usr/libexec/sterenn-parental-helper add-child nina Nina" \
    || { echo "::error::sterenn-parental-helper could not add the child nina"; errors=1; }
vm "grep -qx kept ~${DEMO_USER}/update-test" \
    || { echo "::error::A file in the home folder was lost in the update"; errors=1; }
sleep 20
screenshot login-screen-after-update
# Screenshots of the updated system, for the user from the old image, who
# must still get a session that does not crash
desktop_tour || { echo "::error::The test user could not log in after the update"; errors=1; }
vm_check_crashes after-update || errors=1
demo_journal after-update

# 4b. The new image's own updater (its uupd and sterenn-bootc) downloads an
# image for real, as it will at the next update of the people who get it:
# the system is pointed at the old image again, whose layers are already on
# the disk. The version it stages is then dropped and the system follows the
# new image again, for the rest of the test. sterenn-bootc refuses a channel
# that goes back over 30 days: the old image has its version's tag then.
older="${FROM}"
((to_day - from_day <= 30 * 86400)) || older="${FROM%:*}:${from_version}"
log "The updater of ${TO} downloads an image, ${older}"
from_now="$(skopeo inspect --retry-times 3 --format '{{.Digest}}' "docker://${older}")"
vm "unshare --mount sh -c 'mount -o remount,rw /sysroot \
        && bootc switch --mutate-in-place --enforce-container-sigpolicy --transport registry ${older}'" \
    || fail "bootc could not point the system at ${older}"
vm "mkdir -p /run/systemd/system/uupd.service.d \
    && cat > /run/systemd/system/uupd.service.d/50-test.conf && systemctl daemon-reload" <<'EOF'
[Service]
Environment=UUPD_CPU_MAX_LOAD_PERCENT=100 UUPD_MEMORY_MAX_PERCENT=100 UUPD_NETWORK_MAX_BYTES=1000000000000
EOF
# Check now's unit, in its sandbox, on a system that pulled an image: bootc
# notes what it finds there, which a new install never does
if ! vm "timeout 360 systemctl start sterenn-update-check.service"; then
    vm 'journalctl -b --no-pager -o cat -u sterenn-update-check.service | tail -n 40' || true
    echo "::error::Check now (sterenn-update-check.service) failed on ${TO}, see its log above"
    errors=1
fi
log "Check now on ${TO}: $(vm 'journalctl -b --no-pager -o cat -u sterenn-update-check.service | tail -n 3' \
    | tr '\n' ';')"
# Its layers are already on the disk: nothing to download, so no progress
# to check here (step 3 checks it)
if ! vm "timeout 1800 systemctl start uupd.service"; then
    vm 'journalctl -b --no-pager -o cat -u uupd.service | tail -n 80' || true
    echo "::error::The automatic update of ${TO} (uupd.service) failed, see its log above"
    errors=1
fi
staged="$(vm_status | jq -r '.status.staged.image.imageDigest // empty')"
if [[ "${staged}" != "${from_now}" ]]; then
    vm 'journalctl -b --no-pager -o cat -u uupd.service | tail -n 40' || true
    echo "::error::The updater of ${TO} staged '${staged}', not ${from_now}"
    errors=1
fi
vm "rpm-ostree cleanup --pending" || { echo "::error::The staged ${older} could not be dropped"; errors=1; }
# What our key did not sign is refused, even from our own repository: the
# signature of the new image, stored there as an image, has none itself
unsigned="${TO%:*}:sha256-${to_digest#sha256:}.sig"
refused="$(vm "bootc switch --enforce-container-sigpolicy ${unsigned} 2>&1; true")" || refused="no answer"
log "An image without a signature: $(tail -n 1 <<<"${refused}")"
[[ "${refused}" == *"signature was required"* ]] \
    || { echo "::error::${unsigned} was not refused for its missing signature"; errors=1; }
vm "unshare --mount sh -c 'mount -o remount,rw /sysroot \
        && bootc switch --mutate-in-place --enforce-container-sigpolicy --transport registry ${TO}'" \
    || fail "bootc could not point the system at ${TO} again"
[[ -z "$(vm_status | jq -r '.status.staged.image.imageDigest // empty')" ]] \
    || { echo "::error::A version is still staged before going back"; errors=1; }

# 5. Back to the old image as Go back does it (sterenn-updates-helper,
# from the updated system): the version left is set aside. Cancel first: the
# next restart starts the version running again, and nothing is set aside.
hold=/var/lib/sterenn/update-hold
log "Going back, then cancelling"
vm '/usr/libexec/sterenn-updates-helper rollback && /usr/libexec/sterenn-updates-helper cancel-rollback' \
    || { echo "::error::Go back then Cancel (sterenn-updates-helper) failed"; errors=1; }
[[ "$(vm_status | jq -r '.status.rollbackQueued')" == false ]] \
    || { echo "::error::Cancel left the previous version queued for the next restart"; errors=1; }
vm "test ! -s ${hold}" || { echo "::error::Cancel left a version set aside"; errors=1; }
log "Going back"
vm '/usr/libexec/sterenn-updates-helper rollback' \
    || { echo "::error::Go back (sterenn-updates-helper rollback) failed"; errors=1; }
vm "grep -q '^${to_digest} ' ${hold}" \
    || { echo "::error::Go back did not set ${to_digest} aside"; errors=1; }
vm_reboot
[[ "$(vm_booted_digest)" == "${from_digest}" ]] \
    || { echo "::error::The rollback did not boot ${from_digest}"; errors=1; }
CHECK_LEVEL=warning vm_check_system after-rollback || true
vm "grep -qx kept ~${DEMO_USER}/update-test" \
    || { echo "::error::A file in the home folder was lost in the rollback"; errors=1; }
# The image gone back to reads the rules and times the update left
children_rules_hold "after going back" || errors=1
# While the channel still serves the version left, the automatic update does
# not bring it back: sterenn-bootc as uupd runs it, a check and then an
# upgrade if the check finds one. The channel is ${TO} since the update.
check="$(vm '/usr/libexec/sterenn-bootc upgrade --check 2>&1' || true)"
log "Update check after going back: $(tail -n 1 <<<"${check}")"
if [[ "${check}" != *"No changes in:"* ]]; then
    log "Update after going back: $(vm '/usr/libexec/sterenn-bootc upgrade 2>&1 | tail -n 3' || true)"
fi
staged="$(vm_status | jq -r '.status.staged.image.imageDigest // empty')"
[[ -z "${staged}" ]] \
    || { echo "::error::The version left with Go back was installed again (${staged})"; errors=1; }
vm "grep -q '^${to_digest} ' ${hold}" \
    || { echo "::error::The version set aside was forgotten by the update check"; errors=1; }

# 6. The updated system again: Nina's rules waited for her account there
# (parental_aside.rs, which older images do not have)
if vm 'grep -aq sterenn/parental-aside /usr/libexec/sterenn-parental-daemon'; then
    wait_for 90 'test -e /var/lib/sterenn/parental-aside/nina/parental-rules/nina.json' \
        || { echo "::error::Nina's rules were not set aside by ${FROM}, which does not have her account"; errors=1; }
    log "Starting ${TO} again"
    vm 'bootc rollback' || { echo "::error::bootc rollback failed"; errors=1; }
    vm_reboot
    [[ "$(vm_booted_digest)" == "${to_digest}" ]] \
        || { echo "::error::The system did not boot ${to_digest} again"; errors=1; }
    children_rules_hold "in the updated system again" || errors=1
    nina="$(vm '/usr/libexec/sterenn-parental-daemon status | grep ^nina:')" || nina="no rules"
    [[ "${nina}" == *"blocked bedtime"* ]] \
        || { echo "::error::Nina's rules did not come back with her account (${nina})"; errors=1; }
else
    log "${FROM} does not set the rules of a missing account aside: not checked"
fi

# 7. An update whose login screen never shows: the updated system, with that
# screen turned off, as if it had just been installed over ${FROM}
# (RETURNS: how many times, for a fault that does not show each time.
# START_WATCH: the folder of the programs to test in place of the image's)
updated_system() {
    [[ "$(vm_booted_digest)" != "${to_digest}" ]] || return 0
    vm 'bootc rollback' || fail "bootc rollback failed"
    vm_reboot
}
updated_system
if vm 'test -x /usr/libexec/sterenn-start-watch'; then
    starts=/var/lib/sterenn/starts
    # A branch tests its own copies of the programs: the images are older
    if [[ -n "${START_WATCH:-}" ]]; then
        unit=/etc/systemd/system/sterenn-start-watch.service.d
        for program in sterenn-start-watch sterenn-updates-helper sterenn-bootc; do
            sed -E 's,/usr/libexec/(sterenn-(updates-helper|bootc)),/etc/sterenn-test/\1,g' "${START_WATCH}/${program}" \
                | vm "mkdir -p /etc/sterenn-test && cat > /etc/sterenn-test/${program} \
                    && chmod 0755 /etc/sterenn-test/${program} && chcon -t bin_t /etc/sterenn-test/${program}" \
                || fail "${program} could not be copied"
        done
        vm "mkdir -p ${unit} && printf '[Service]\nExecStart=\nExecStart=/etc/sterenn-test/sterenn-start-watch\n' \
            > ${unit}/test.conf" || fail "The service could not be changed"
    fi
    for ((return = 1; return <= ${RETURNS:-1}; return++)); do
        log "Automatic return ${return} of ${RETURNS:-1}"
        updated_system
        vm "mkdir -p ${starts} && echo ${from_digest} > ${starts}/good && rm -f ${starts}/tried ${hold} \
            && systemctl mask cosmic-greeter.service" || fail "The login screen could not be turned off"
        for start in 1 2; do
            vm_reboot
            wait_for 200 "grep -qx '${to_digest} ${start}' ${starts}/tried" \
                || { echo "::error::Start ${start} without a login screen was not counted"; errors=1; }
            log "Start ${start} without a login screen"
            vm "journalctl -b --no-pager -u sterenn-start-watch.service; cat ${starts}/tried" || true
            # Turned off in its first minute, a start does not count
            sleep 70
        done
        vm_reboot
        # The third start restarts by itself
        log "Waiting for ${FROM} to start by itself"
        deadline=$((SECONDS + 750))
        until [[ "$(vm_booted_digest 2>/dev/null)" == "${from_digest}" ]]; do
            if ((SECONDS > deadline)); then
                screenshot no-automatic-return
                vm 'journalctl -b --no-pager -u sterenn-start-watch.service
                    cat /var/lib/sterenn/starts/*; systemctl status --no-pager --full sterenn-start-watch.service
                    ps -eo pid,ppid,stat,wchan:32,etimes,args | grep -E "bootc|ostree|sterenn-" | grep -v grep
                    for pid in $(pgrep -f bootc); do echo "${pid}:"; cat "/proc/${pid}/stack"; done
                    cat /proc/locks' || true
                fail "The computer did not go back by itself after two starts without a login screen"
            fi
            sleep 10
        done
        vm "grep -qx '${to_digest} .* by-itself' ${hold}" \
            || { echo "::error::The version left by itself is not set aside (${hold})"; errors=1; }
        # Its button would bring the black screen back
        if vm 'grep -q "never showed its login screen" /usr/libexec/sterenn-updates-helper'; then
            ! vm '/usr/libexec/sterenn-updates-helper rollback' \
                || { echo "::error::Go back returns to the version that never showed its login screen"; errors=1; }
        else
            echo "::notice::${FROM} is older than the refusal to go back to that version: not checked"
        fi
    done
else
    log "${TO} does not go back by itself: not checked"
fi

(( errors == 0 )) || fail "Update test failed (see the logs and screenshots in the artifacts)"
log "Update test passed: ${FROM} -> ${TO} -> rollback"
