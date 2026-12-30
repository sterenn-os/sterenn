#!/usr/bin/bash
# Update test: installs a published image (the current `stable`), boots it,
# logs a user in, then updates it to another image. Checks that the updated
# system starts cleanly, keeps what a family set up (tests/vm-family.sh) and
# can download the next version (an image in a registry). Then goes back, and
# returns by itself from a version whose login screen never shows. The boot
# menu names the versions rightly after each of these.
#
# Usage: tests/vm-update-test.sh <from image> <to image> <output dir>
#   In a registry (ghcr.io/sterenn-os/sterenn:stable), or the second one in
#   root's podman (localhost/...). UPDATE_TEST=short stops before going back.
# Needs: podman, skopeo, qemu-system-x86_64, OVMF, socat, openssh-client, jq, KVM.
set -euo pipefail
trap 'echo "::error::Command failed at line ${LINENO}: ${BASH_COMMAND}"' ERR

FROM="$1"
TO="$2"
OUT="$(realpath -m "$3")"
[[ "${RETURNS:-1}" == [1-6] ]] || { echo "::error::RETURNS is a number from 1 to 6"; exit 1; }
# shellcheck source=tests/vm-lib.sh
source "$(dirname "$0")/vm-lib.sh"
# shellcheck source=tests/vm-family.sh
source "$(dirname "$0")/vm-family.sh"
# The family's backup drive goes there. The tablet is the pointer's
# shellcheck disable=SC2054 # QEMU options are comma-separated
VM_EXTRA_ARGS=(-device qemu-xhci,id=xhci -device virtio-tablet-pci)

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

# An image built here, in root's podman (localhost/...): the virtual machine
# reads it from a folder they share. What needs a signed image in a registry
# is left out: the automatic update, and what the updater does after it.
built=false
if [[ "${TO}" == localhost/* ]]; then
    built=true
    log "Copying ${TO} to a folder"
    mkdir "${WORK}/update"
    sudo skopeo copy -q --dest-oci-accept-uncompressed-layers \
        "containers-storage:${TO}" "oci:${WORK}/update:test"
    sudo podman rmi -f "${TO}" >/dev/null
    sudo chown -R "$(id -u):$(id -g)" "${WORK}/update"
    chmod -R a+rX "${WORK}/update"
    # shellcheck disable=SC2054 # QEMU options are comma-separated
    VM_EXTRA_ARGS+=(-virtfs "local,path=${WORK}/update,mount_tag=update,security_model=none,readonly=on")
    to_digest="$(skopeo inspect --format '{{.Digest}}' "oci:${WORK}/update:test")"
else
    to_digest="$(skopeo inspect --retry-times 3 --format '{{.Digest}}' "docker://${TO}")"
fi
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
[[ "${built}" == true ]] || read -r to_day _ <<<"$(version_of "${TO}")"
if [[ "${from_digest}" == "${to_digest}" ]]; then
    log "Both images are the same (${to_digest}): nothing to update"
    exit 0
fi
errors=0
finish() {
    (( errors == 0 )) || fail "Update test failed (see the logs and screenshots in the artifacts)"
    log "Update test passed: $*"
    exit 0
}

# The updater's hardware checks stay on, with limits a busy virtual machine
# passes
uupd_limits() {
    vm "mkdir -p /run/systemd/system/uupd.service.d \
        && cat > /run/systemd/system/uupd.service.d/50-test.conf && systemctl daemon-reload" <<'EOF' \
        || fail "The updater's limits could not be written"
[Service]
Environment=UUPD_CPU_MAX_LOAD_PERCENT=100 UUPD_MEMORY_MAX_PERCENT=100 UUPD_NETWORK_MAX_BYTES=1000000000000
EOF
}

# As users get it: once their channel's tag moves, the daily automatic update
# (uupd.service) downloads the new image through sterenn-bootc, signature
# checked, then updates the apps and Homebrew. The channel cannot move before
# this test, so the system is pointed at the new image first (recorded only,
# nothing downloaded). sterenn-bootc copies the download progress for the
# Updates app while it runs: a watcher keeps the last copy it saw.
update_from_registry() {
    local progress seen
    progress=false
    vm "grep -q update-progress /usr/libexec/sterenn-bootc" 2>/dev/null && progress=true
    # The new image is recorded in the running deployment's origin, under the
    # read-only /sysroot: like bootc's other commands, it is made writable in a
    # mount namespace of its own, which the rest of the system does not see.
    vm "unshare --mount sh -c 'mount -o remount,rw /sysroot \
            && bootc switch --mutate-in-place --enforce-container-sigpolicy --transport registry ${TO}'" \
        || fail "bootc could not point the system at ${TO}"
    uupd_limits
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
}

# The image built here is not signed: its folder is read with a policy that
# takes it, back to the system's own right after.
update_from_folder() {
    vm "mkdir -p /run/update && mount -t 9p -o trans=virtio,version=9p2000.L,msize=512000,access=any,ro update /run/update \
        && echo '{\"default\":[{\"type\":\"insecureAcceptAnything\"}]}' > /run/any-image.json \
        && mount --bind /run/any-image.json /etc/containers/policy.json" \
        || fail "The virtual machine could not read the folder of the update"
    if ! vm "timeout 1800 bootc switch --transport oci /run/update:test > /run/switch.log 2>&1"; then
        vm "tail -c 3000 /run/switch.log" || true
        fail "bootc could not read ${TO}"
    fi
    vm "umount -l /etc/containers/policy.json" || fail "The system's own policy did not come back"
}

# The new image's own updater (its uupd and sterenn-bootc) downloads an
# image for real, as it will at the next update of the people who get it:
# the system is pointed at the old image again, whose layers are already on
# the disk. The version it stages is then dropped and the system follows the
# new image again, for the rest of the test. sterenn-bootc refuses a channel
# that goes back over 30 days: the old image has its version's tag then.
next_update_downloads() {
    local older from_now staged unsigned refused
    older="${FROM}"
    ((to_day - from_day <= 30 * 86400)) || older="${FROM%:*}:${from_version}"
    log "The updater of ${TO} downloads an image, ${older}"
    from_now="$(skopeo inspect --retry-times 3 --format '{{.Digest}}' "docker://${older}")" \
        || fail "${older} could not be read in the registry"
    vm "unshare --mount sh -c 'mount -o remount,rw /sysroot \
            && bootc switch --mutate-in-place --enforce-container-sigpolicy --transport registry ${older}'" \
        || fail "bootc could not point the system at ${older}"
    uupd_limits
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
    staged="$(vm_status | jq -r '.status.staged.image.imageDigest // empty')" \
        || fail "The status of ${TO} could not be read"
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
}

# The units that failed since the start
failed_units() { vm 'systemctl --failed --no-legend --plain' | awk '{print $1}' | sort; }

# Runs a script in the virtual machine with the EFI system partition, which
# nothing mounts on a running system, in /run/esp
with_esp() {
    {
        cat <<'MOUNT'
set -euo pipefail
mkdir -p /run/esp
mount "$(lsblk -nro PATH,PARTTYPE | awk '$2 == "c12a7328-f81f-11d2-ba4b-00a0c93ec93b" { print $1 }')" /run/esp
trap 'umount /run/esp' EXIT
MOUNT
        cat
    } | vm 'bash -s'
}

# Most updates bring the same GRUB and shim: one file of the EFI partition,
# which the start does not need, is made older with bootupd's note of it, so
# that the update has something to write there
boot_file_older() {
    with_esp <<'OLDER'
file=fedora/mmx64.efi
state=/boot/bootupd-state.json
test -s "/run/esp/EFI/${file}"
echo older > "/run/esp/EFI/${file}"
jq -e --arg file "${file}" --arg sum "sha512:$(sha512sum < "/run/esp/EFI/${file}" | cut -d ' ' -f 1)" \
    '.installed.EFI.filetree.children[$file] |= (.size = 6 | .sha512 = $sum)' "${state}" > /run/bootupd-state.json
unshare --mount sh -c "mount -o remount,rw /boot && cat /run/bootupd-state.json > ${state}"
OLDER
}

# The EFI partition holds the GRUB and the shim of the image, file by file
boot_files_updated() {
    with_esp <<'FILES'
failed=0 files=0
while IFS= read -r -d '' file; do
    files=$((files + 1))
    cmp "${file}" "/run/esp/EFI/${file#*/EFI/}" || failed=1
done < <(find /usr/lib/efi -path '*/EFI/*' -type f -print0)
echo "${files} files of the EFI partition compared with the image's"
((files > 0 && failed == 0))
FILES
}

# 1. The old image, installed as from the ISO (which tracks the tag of FROM)
vm_install "${FROM}" "${FROM}"
sudo podman rmi -f "${FROM}" >/dev/null || true
vm_start
vm_wait_ssh
[[ "$(vm_booted_digest)" == "${from_digest}" ]] || fail "The installed system did not boot ${from_digest}"
# Problems of the old image are already known: warnings only
CHECK_LEVEL=warning vm_check_system before-update || true
failed_before="$(failed_units)"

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

# `bootc install` records the image without its signature check: 15 minutes
# after the start, this would download it again, in place of the update
vm "systemctl stop sterenn-signed-updates.timer" || true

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

# 2b. A family that used the computer before the update, made after the test
# user's login so that the login screen still offers that account first
children_add
family_set_up
# Problems of the old image are already known: warnings only
children_rules_hold "before the update" warning || true

# 2c. A kernel option that an older image put there on Intel Framework laptops:
# the update comes with it, as it does with all of them
old_option=module_blacklist=hid_sensor_hub
vm "unshare --mount sh -c 'mount -o remount,rw /boot \
        && sed -i \"s/^options .*/& ${old_option}/\" /boot/loader/entries/ostree-*.conf'" \
    || fail "The boot menu's entry could not be changed"

# 3. The update, then a reboot into it
log "Updating to ${TO}"
if [[ "${built}" == true ]]; then
    update_from_folder
else
    update_from_registry
fi
staged="$(vm_status | jq -r '.status.staged.image.imageDigest // empty')"
[[ "${staged}" == "${to_digest}" ]] || fail "The staged update is '${staged}', not ${to_digest}"
# People reboot long after the update is staged, by which time idle
# automounts (2 minutes) have expired: wait as long before rebooting
[[ "${built}" == true ]] || sleep 180
family_files family-before
boot_file_older || fail "The EFI partition could not be made older than the update's"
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
# The old image may not name the versions in the boot menu: the start of the
# new one does then
names=false
if vm 'test -e /usr/lib/systemd/system/sterenn-boot-names.service'; then names=true; fi
names_hold() { # after what
    [[ "${names}" == false ]] || boot_names_right \
        || { echo "::error::The boot menu does not name the versions rightly $1 (above)"; errors=1; }
}
names_hold "after the update"
# The hook of those laptops takes the option away from the version that runs
# alone. The one before the update stays on the disk, to go back to.
framework=10-framework.sh hooks=/usr/share/ublue-os/system-setup.hooks.d
if vm "grep -q sterenn-boot-names ${hooks}/${framework}"; then
    vm "grep -qw ${old_option} /proc/cmdline" \
        || { echo "::error::The update did not come with the kernel options of ${FROM}"; errors=1; }
    vm "mkdir -p /run/pc/proc /run/pc/sys/devices/virtual/dmi/id && cd /run/pc \
            && cp /proc/cmdline proc/ && echo 'vendor_id : GenuineIntel' > proc/cpuinfo \
            && echo Framework > sys/devices/virtual/dmi/id/chassis_vendor \
            && SYSROOT=/run/pc SETUP_CHECKER_FILE=/run/pc/done.json ${hooks}/${framework}" \
        || { echo "::error::${framework} failed on an Intel Framework laptop"; errors=1; }
    with_option="$(vm 'for entry in $(ls -rv /boot/loader/entries/ostree-*.conf); do
        grep "^options " "${entry}"; done' | sed -n "/ ${old_option}\\b/=" | xargs)"
    others="$(vm_status | jq -r '.status | "\(.staged) \(.rollback.image.imageDigest)"')"
    [[ "${with_option}" == 2 && "${others}" == "null ${from_digest}" ]] \
        || { echo "::error::${framework} did not change the version that runs alone (option in entry: ${with_option}, waiting and earlier versions: ${others})"; errors=1; }
else
    log "${TO} has an older ${framework}: not checked"
    framework=""
fi
# The EFI partition got the GRUB and the shim of the new image
if ! vm 'systemctl is-active --quiet bootloader-update.service && bootupctl validate' \
    || [[ -n "$(vm 'bootupctl status --print-if-available')" ]] || ! boot_files_updated; then
    echo "::error::The EFI partition was not updated with the system"
    vm 'bootupctl status; journalctl -b --no-pager -u bootloader-update.service' || true
    errors=1
fi
log "Boot partition: $(vm 'bootupctl status' | tr '\n' ' ')"
# The defaults migration at the update's first boot: what it reset in the
# test user's account, and the panel and dock settings the account still has
# of its own
log "Defaults migration: $(vm 'journalctl -b --no-pager -o cat -u sterenn-migrate-defaults.service' \
    | tr '\n' ';' | cut -c1-3000)"
log "Account panel and dock settings: $(vm "find ~${DEMO_USER}/.config/cosmic \\( -path '*CosmicPanel*' \
    -o -path '*CosmicAppList*' \\) -type f -printf '%P | ' 2>&1" | cut -c1-2000)"
# FlatPark left on by another image is turned off by sterenn-flatpark-off
# (no app was installed from it)
if in_image /usr/libexec/sterenn-flatpark-off \
    && vm 'flatpak remotes --system --columns=name' | grep -qx flatpark; then
    echo "::error::FlatPark is still on after the update"
    errors=1
fi
vm "grep -qx kept /etc/sterenn-update-test" \
    || { echo "::error::A change to /etc was lost in the update"; errors=1; }
if in_image /usr/lib/systemd/system/sterenn-parental-rules-move.service; then
    vm "grep -qx kept /var/lib/sterenn/parental-rules/update-test && test ! -e /etc/sterenn/parental-controls" \
        || { echo "::error::The parental rules were not moved to /var/lib/sterenn/parental-rules"; errors=1; }
fi
children_rules_hold "after the update" || errors=1
family_kept "after the update" || errors=1
family_backup_kept || errors=1
# Nina, at bedtime like Paul: the old image does not have her account
vm "printf '%s\n%s\n' ${DEMO_PASSWORD} '${child_rules[paul]}' \
        | /usr/libexec/sterenn-parental-helper add-child nina Nina" \
    || { echo "::error::sterenn-parental-helper could not add the child nina"; errors=1; }
vm "grep -qx kept ~${DEMO_USER}/update-test" \
    || { echo "::error::A file in the home folder was lost in the update"; errors=1; }
sleep 20
screenshot login-screen-after-update
# The user from the old image must still get a session that does not crash,
# where the apps open. (the whole tour of the desktop is the boot test's)
{ demo_login login-failed-after-update && family_apps_open; } \
    || { echo "::error::The test user could not log in after the update"; errors=1; }
vm_check_crashes after-update || errors=1
demo_journal after-update
family_kept "once the apps opened" "var/home/${DEMO_USER}" var/home/marie || errors=1

# 4b. The updater of the new image downloads the next version
[[ "${built}" == true ]] || next_update_downloads

[[ "${UPDATE_TEST:-full}" == full ]] || finish "${FROM} -> ${TO}"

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
# (the test user's session was open, with apps)
stop_times -1 "restart" || errors=1
[[ "$(vm_booted_digest)" == "${from_digest}" ]] \
    || { echo "::error::The rollback did not boot ${from_digest}"; errors=1; }
CHECK_LEVEL=warning vm_check_system after-rollback || true
# Only what failed before the update may fail, and the update of the boot
# partition: bootupd before 0.4 cannot read what 0.4 notes in /boot. (to
# remove once every version to go back to has 0.4)
for unit in $(comm -13 <(echo "${failed_before}") <(failed_units)); do
    if [[ "${unit}" == bootloader-update.service ]] \
        && vm "journalctl -b --no-pager -o cat -u ${unit} | grep -q 'missing field .rpm_evr'"; then
        log "${unit} of ${FROM} cannot read the note of a newer bootupd: expected"
        continue
    fi
    echo "::error::${unit} fails after going back, and did not before the update"
    errors=1
done
names_hold "after going back"
vm "grep -qx kept ~${DEMO_USER}/update-test" \
    || { echo "::error::A file in the home folder was lost in the rollback"; errors=1; }
# The image gone back to reads the rules and times the update left
children_rules_hold "after going back" || errors=1
family_kept "after going back" var/home/marie || errors=1
if [[ "${built}" == false ]] && in_image /usr/libexec/sterenn-bootc; then
    # While the channel still serves the version left, the automatic update
    # does not bring it back: sterenn-bootc as uupd runs it, a check and then
    # an upgrade if the check finds one. The channel is ${TO} since the update.
    check="$(ask_registry '/usr/libexec/sterenn-bootc upgrade --check')" \
        || warning "The update check after going back failed (exit $?): ${check}"
    log "Update check after going back: $(tail -n 1 <<<"${check}")"
    if [[ "${check}" != *"No changes in:"* ]]; then
        log "Update after going back: $(vm '/usr/libexec/sterenn-bootc upgrade 2>&1 | tail -n 3' || true)"
    fi
    staged="$(vm_status | jq -r '.status.staged.image.imageDigest // empty')"
    [[ -z "${staged}" ]] \
        || { echo "::error::The version left with Go back was installed again (${staged})"; errors=1; }
    vm "grep -q '^${to_digest} ' ${hold}" \
        || { echo "::error::The version set aside was forgotten by the update check"; errors=1; }
fi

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
    names_hold "in the updated system again"
    [[ -z "${framework}" ]] || vm "! grep -qw ${old_option} /proc/cmdline" \
        || { echo "::error::The kernel option that ${framework} took away came back"; errors=1; }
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
if in_image /usr/libexec/sterenn-start-watch; then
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
        # (stopped first: the service notes this start too once the login screen
        # has stood for 15 seconds, and a version that went well is not counted)
        vm "systemctl stop sterenn-start-watch.service && mkdir -p ${starts} \
            && echo ${from_digest} > ${starts}/good && rm -f ${starts}/tried ${hold} \
            && systemctl mask cosmic-greeter.service" || fail "The login screen could not be turned off"
        for start in 1 2; do
            vm_reboot
            wait_for 200 "grep -qx '${to_digest} ${start}' ${starts}/tried" \
                || { echo "::error::Start ${start} without a login screen was not counted"; errors=1; }
            log "Start ${start} without a login screen"
            vm "journalctl -b --no-pager -u sterenn-start-watch.service; grep . ${starts}/*" || true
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
        names_hold "after the automatic return"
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

# 8. The next update, written to the disk by the updated system as it stops:
# its name comes right after it. Last: the old image leaves the disk
if [[ "${names}" == true ]]; then
    updated_system
    vm 'systemctl unmask cosmic-greeter.service' || true
    if stage_same_version; then
        vm_reboot
        names_after_a_stop \
            || { echo "::error::The next update does not come with its name in the boot menu (above)"; errors=1; }
    else
        echo "::error::The next update could not be prepared"
        errors=1
    fi
else
    log "${TO} does not name the versions in the boot menu: not checked"
fi

finish "${FROM} -> ${TO} -> rollback"
