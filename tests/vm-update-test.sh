#!/usr/bin/bash
# Update test: installs a published image (the current `stable`), boots it,
# logs a user in, then updates it to another published image as an
# installed system does (its automatic update, signature checked). Checks
# that the updated system starts cleanly, keeps the user's files and /etc,
# and shows the login screen and desktop, and that its own updater can
# download the next version. Then goes back as Go back does: the old image
# boots again and the update does not bring the version back.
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

to_digest="$(skopeo inspect --retry-times 3 --format '{{.Digest}}' "docker://${TO}")"
log "Pulling ${FROM}"
sudo podman pull -q "${FROM}" >/dev/null
from_digest="$(sudo podman image inspect --format '{{.Digest}}' "${FROM}")"
echo "From: ${FROM} (${from_digest})"
echo "To:   ${TO} (${to_digest})"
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
    echo "::warning::${FROM} predates the /boot automount fix: masking systemd-gpt-auto-generator before the update, as newer images do"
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
staged="$(vm 'bootc status --json' | jq -r '.status.staged.image.imageDigest // empty')"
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
# new image again, for the rest of the test.
log "The updater of ${TO} downloads an image"
from_now="$(skopeo inspect --retry-times 3 --format '{{.Digest}}' "docker://${FROM}")"
vm "unshare --mount sh -c 'mount -o remount,rw /sysroot \
        && bootc switch --mutate-in-place --enforce-container-sigpolicy --transport registry ${FROM}'" \
    || fail "bootc could not point the system at ${FROM}"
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
staged="$(vm 'bootc status --json' | jq -r '.status.staged.image.imageDigest // empty')"
if [[ "${staged}" != "${from_now}" ]]; then
    vm 'journalctl -b --no-pager -o cat -u uupd.service | tail -n 40' || true
    echo "::error::The updater of ${TO} staged '${staged}', not ${from_now}"
    errors=1
fi
vm "rpm-ostree cleanup --pending" || { echo "::error::The staged ${FROM} could not be dropped"; errors=1; }
vm "unshare --mount sh -c 'mount -o remount,rw /sysroot \
        && bootc switch --mutate-in-place --enforce-container-sigpolicy --transport registry ${TO}'" \
    || fail "bootc could not point the system at ${TO} again"
[[ -z "$(vm 'bootc status --json' | jq -r '.status.staged.image.imageDigest // empty')" ]] \
    || { echo "::error::A version is still staged before going back"; errors=1; }

# 5. Back to the old image as Go back does it (sterenn-updates-helper,
# from the updated system): the version left is set aside. Cancel first: the
# next restart starts the version running again, and nothing is set aside.
hold=/var/lib/sterenn/update-hold
log "Going back, then cancelling"
vm '/usr/libexec/sterenn-updates-helper rollback && /usr/libexec/sterenn-updates-helper cancel-rollback' \
    || { echo "::error::Go back then Cancel (sterenn-updates-helper) failed"; errors=1; }
[[ "$(vm 'bootc status --json' | jq -r '.status.rollbackQueued')" == false ]] \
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
# While the channel still serves the version left, the automatic update does
# not bring it back: sterenn-bootc as uupd runs it, a check and then an
# upgrade if the check finds one. The channel is ${TO} since the update.
check="$(vm '/usr/libexec/sterenn-bootc upgrade --check 2>&1' || true)"
log "Update check after going back: $(tail -n 1 <<<"${check}")"
if [[ "${check}" != *"No changes in:"* ]]; then
    log "Update after going back: $(vm '/usr/libexec/sterenn-bootc upgrade 2>&1 | tail -n 3' || true)"
fi
staged="$(vm 'bootc status --json' | jq -r '.status.staged.image.imageDigest // empty')"
[[ -z "${staged}" ]] \
    || { echo "::error::The version left with Go back was installed again (${staged})"; errors=1; }
vm "grep -q '^${to_digest} ' ${hold}" \
    || { echo "::error::The version set aside was forgotten by the update check"; errors=1; }

(( errors == 0 )) || fail "Update test failed (see the logs and screenshots in the artifacts)"
log "Update test passed: ${FROM} -> ${TO} -> rollback"
