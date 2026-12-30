#!/usr/bin/bash
# Checks of sterenn-updates-helper (tests/check-helpers.sh)
# shellcheck source=tests/helpers/common.sh
source "$(dirname "$0")/common.sh"

# Anything else is refused before any change
refused sterenn-updates-helper
refused sterenn-updates-helper rollback now
refused sterenn-updates-helper rollback by-itself now
refused sterenn-updates-helper keep it
refused sterenn-updates-helper cancel-rollback now
refused sterenn-updates-helper channel next
refused sterenn-updates-helper channel "stable;reboot"
refused sterenn-updates-helper channel stable testing
refused sterenn-updates-helper pin stable-2026
refused sterenn-updates-helper pin latest
refused sterenn-updates-helper pin "stable-20261124 x"
refused sterenn-updates-helper edition amd
refused sterenn-updates-helper automatic
refused sterenn-updates-helper automatic now
refused sterenn-updates-helper automatic off now
run sterenn-updates-helper --help
{ [[ "${status}" == 0 && ! -s "${LOG}" ]] && says "Usage: sterenn-updates-helper rollback" && says "a past week: no updates"; } \
    && ok || fail "--help: ${status}, ${output}"

# Another channel: the notes of the one left are put aside until the restart
mkdir -p "${T}/hold"
notes() { cat "${T}/hold/update-hold" "${T}/hold/update-dropped" 2>/dev/null | tr '\n' ' '; }
note() { echo "sha256:older 45.20261120" > "${T}/hold/update-hold"; echo "sha256:waited 45.20261128" > "${T}/hold/update-dropped"; }
for channel in testing dev; do
    note
    BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable)" run sterenn-updates-helper channel "${channel}"
    { [[ "${status}" == 0 ]] && logged "sterenn-bootc switch --enforce-container-sigpolicy ghcr.io/sterenn-os/sterenn:${channel}" \
        && ! logged "held: ${T}/versions.lock" && [[ -z "$(notes)" ]]; } && ok || fail "channel ${channel}: ${output}"
done
# Turned back before the restart: the testing version waiting for it is
# dropped, stable is not downloaded again
BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:testing "" false ghcr.io/sterenn-os/sterenn:stable)" \
    run sterenn-updates-helper channel stable
{ [[ "${status}" == 0 ]] && logged "rpm-ostree cleanup --pending" && ! grep -q "sterenn-bootc switch" "${LOG}" \
    && says "Back to ghcr.io/sterenn-os/sterenn:stable" \
    && [[ "$(notes)" == "sha256:older 45.20261120 sha256:waited 45.20261128 " ]]; } \
    && ok || fail "channel turned back before the restart: $(notes) ${output}"
# Running testing, nothing waiting: switching to stable downloads it
BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:testing "" false ghcr.io/sterenn-os/sterenn:testing)" \
    run sterenn-updates-helper channel stable
{ logged "sterenn-bootc switch --enforce-container-sigpolicy ghcr.io/sterenn-os/sterenn:stable" \
    && ! grep -q "rpm-ostree" "${LOG}"; } && ok || fail "channel stable from testing: ${output}"
# Asked for the image it runs, with nothing waiting, or with a newer version
# of it waiting: that version is not dropped, nor are the notes
note
BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable)" run sterenn-updates-helper channel stable
{ logged "sterenn-bootc switch --enforce-container-sigpolicy ghcr.io/sterenn-os/sterenn:stable" \
    && ! grep -q "rpm-ostree" "${LOG}" && [[ -n "$(notes)" ]]; } && ok || fail "channel stable from stable: ${output}"
same="$(status_json ghcr.io/sterenn-os/sterenn:stable | jq '.status.staged.image.image.image = .spec.image.image')"
BOOTC_STATUS="${same}" run sterenn-updates-helper channel stable
{ [[ "${status}" == 0 ]] && ! grep -q "rpm-ostree" "${LOG}"; } && ok || fail "channel stable, an update waiting: ${output}"
BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn-nvidia:testing)" run sterenn-updates-helper pin stable-20261124
logged "sterenn-bootc switch --enforce-container-sigpolicy ghcr.io/sterenn-os/sterenn-nvidia:stable-20261124" \
    && ok || fail "pin: ${output}"
for image in ghcr.io/sterenn-os-evil/sterenn:stable quay.io/other/image:stable \
    ghcr.io/sterenn-os/sterenn@sha256:0000 ghcr.io/sterenn-os/sterenn ""; do
    BOOTC_STATUS="$(status_json "${image}")" run sterenn-updates-helper channel stable
    { [[ "${status}" == 1 ]] && ! grep -q "sterenn-bootc switch" "${LOG}"; } && ok || fail "image ${image:-none} followed: ${output}"
    BOOTC_STATUS="$(status_json "${image}")" run sterenn-updates-helper edition nvidia
    { [[ "${status}" == 1 ]] && ! grep -q "sterenn-bootc switch" "${LOG}"; } && ok || fail "edition of ${image:-none}: ${output}"
done
# (a switch that fails leaves the notes, and one that cannot put them aside
# removes them: they are about the image left)
note
FAILING=switch BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable)" run sterenn-updates-helper edition nvidia
{ [[ "${status}" == 1 && -n "$(notes)" ]]; } && ok || fail "edition nvidia, not downloaded: ${output}"
rm -rf "${T}/left"
touch "${T}/left"
BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable)" run sterenn-updates-helper edition nvidia
{ logged "sterenn-bootc switch --enforce-container-sigpolicy ghcr.io/sterenn-os/sterenn-nvidia:stable" \
    && ! grep -q "mokutil --import" "${LOG}" && [[ -z "$(notes)" ]]; } \
    && ok || fail "edition nvidia: ${output}"
rm "${T}/left"
# With Secure Boot, the driver's key waits for the restart, without a time
# limit where the firmware can. Not when it is there already
for failing in "" mok-timeout; do
    FAILING="${failing}" SECURE_BOOT=1 BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:testing)" \
        run sterenn-updates-helper edition nvidia
    { [[ "${status}" == 0 ]] && logged "mokutil --timeout -1" && logged "mokutil --import ${T}/key.der" && says "type the password \"sterennos\""; } \
        && ok || fail "driver key not queued with Secure Boot ${failing}: ${output}"
done
for version in 0.7.2 0.7.3; do
    ENROLLED="${version}" SECURE_BOOT=1 BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:testing)" \
        run sterenn-updates-helper edition nvidia
    { [[ "${status}" == 0 ]] && logged "sterenn-bootc switch --enforce-container-sigpolicy ghcr.io/sterenn-os/sterenn-nvidia:testing" \
        && ! grep -q "mokutil --import" "${LOG}" && ! says "Enroll MOK"; } \
        && ok || fail "driver key queued twice, mokutil ${version}: ${output}"
done
BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn-nvidia:stable)" run sterenn-updates-helper edition nvidia
{ [[ "${status}" == 0 ]] && says "already follows" && ! grep -q "sterenn-bootc switch" "${LOG}"; } && ok || fail "nvidia again: ${output}"
# (a second try, once the image is there: the key that was not queued is)
SECURE_BOOT=1 BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn-nvidia:stable)" run sterenn-updates-helper edition nvidia
{ [[ "${status}" == 0 ]] && says "already follows" && logged "mokutil --import ${T}/key.der"; } && ok || fail "nvidia again, its key: ${output}"
# The automatic updates turned back on, even when masked, or off, with the
# timer that starts one after a sleep: also when bootc says nothing
FAILING=status run sterenn-updates-helper automatic on
{ [[ "${status}" == 0 ]] && logged "systemctl unmask uupd.timer" && logged "systemctl enable --now uupd.timer" \
    && says "updates are on"; } \
    && ok || fail "automatic on: ${output}"
FAILING=status run sterenn-updates-helper automatic off
{ [[ "${status}" == 0 && "$(grep -v "^sterenn-bootc" "${LOG}")" == "systemctl disable --now uupd.timer uupd-resume.timer" ]] \
    && says "updates are off"; } \
    && ok || fail "automatic off: ${output}"
# Resume updates (back from a past week) turns them back on as well. A
# channel switch between stable and testing leaves them as they are
BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable-20261124)" run sterenn-updates-helper channel stable
{ [[ "${status}" == 0 ]] && logged "systemctl enable --now uupd.timer"; } \
    && ok || fail "resume from a past week: ${output}"
BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:testing)" run sterenn-updates-helper channel stable
{ [[ "${status}" == 0 ]] && ! grep -q "systemctl enable" "${LOG}"; } \
    && ok || fail "channel stable turned the automatic updates on: ${output}"
# The note is on the disk before the rollback, and everyone can read it,
# whatever the account that asks lets others read
umask 077
BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable sha256:previous)" run sterenn-updates-helper rollback
umask 022
{ logged "bootc rollback" && [[ "$(cat "${T}/hold/update-hold")" == "sha256:booted 45.20261127" ]] \
    && [[ "$(stat -c %a "${T}/hold/update-hold")" == 644 ]] \
    && [[ "$(grep -xE "sync .*|bootc rollback" "${LOG}")" == "sync ${T}/hold/update-hold.new"$'\n'"bootc rollback" ]] \
    && says "Version 45.20261127 is set aside"; } && ok || fail "rollback: ${output}"
# ... or by the computer: the note says so before the rollback
BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable sha256:previous)" \
    AT_ROLLBACK="${T}/hold/update-hold" run sterenn-updates-helper rollback by-itself
{ [[ "${status}" == 0 ]] && logged "noted: sha256:booted 45.20261127 by-itself" \
    && says "Version 45.20261127 is set aside"; } && ok || fail "rollback by-itself: ${output}"
# bootc never ends: asked once more, unless its work is done, which a second
# rollback would undo
for hanging in yes:2 done:1; do
    HANGING="${hanging%:*}" BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable sha256:previous)" \
        run sterenn-updates-helper rollback
    { [[ "${status}" == 0 && "$(cat "${T}/hold/update-hold")" == "sha256:booted 45.20261127" ]] \
        && (($(grep -cx "bootc rollback" "${LOG}") == ${hanging#*:})); } \
        && ok || fail "rollback that never ends (${hanging}): ${output}"
    rm -f "${T}/turned"
done
# Nothing says whether it did: the version left stays set aside
HANGING="done" SILENT=1 BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable sha256:previous)" \
    run sterenn-updates-helper rollback
{ [[ "${status}" == 1 && "$(cat "${T}/hold/update-hold")" == "sha256:booted 45.20261127" ]] \
    && (($(grep -cx "bootc rollback" "${LOG}") == 1)); } \
    && ok || fail "rollback, then no status: ${output}"
rm -f "${T}/turned"
BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable)" run sterenn-updates-helper rollback
{ [[ "${status}" == 1 ]] && ! logged "bootc rollback"; } && ok || fail "rollback without a previous version: ${output}"
BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable sha256:previous true)" run sterenn-updates-helper rollback
{ [[ "${status}" == 0 ]] && ! logged "bootc rollback" && says "already starts at the next restart"; } \
    && ok || fail "rollback queued twice: ${output}"
BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:testing sha256:previous true ghcr.io/sterenn-os/sterenn:stable)" \
    run sterenn-updates-helper rollback
{ [[ "${status}" == 1 ]] && ! logged "bootc rollback" && says "restart first"; } \
    && ok || fail "rollback queued, then another version: ${output}"
# Go back canceled before the restart: the order put back, the note gone
BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable sha256:previous true)" \
    run sterenn-updates-helper cancel-rollback
{ [[ "${status}" == 0 ]] && logged "bootc rollback" && [[ ! -e "${T}/hold/update-hold" ]] \
    && [[ "${output}" == "Going back is cancelled: this version stays." ]]; } && ok || fail "cancel-rollback: ${output}"
# Nothing queued, or a version chosen in the boot menu: nothing changes
BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable sha256:previous)" \
    run sterenn-updates-helper cancel-rollback
{ [[ "${status}" == 0 ]] && ! logged "bootc rollback" && says "already starts at every restart"; } \
    && ok || fail "cancel-rollback, nothing queued: ${output}"
echo "sha256:older 45.20261120" > "${T}/hold/update-hold"
BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable sha256:previous true)" \
    run sterenn-updates-helper cancel-rollback
{ [[ "${status}" == 1 && "$(cat "${T}/hold/update-hold")" == "sha256:older 45.20261120" ]] \
    && ! logged "bootc rollback"; } && ok || fail "cancel-rollback, chosen at startup: ${output}"
# A second rollback that fails leaves the note
echo "sha256:booted 45.20261127" > "${T}/hold/update-hold"
FAILING=rollback BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable sha256:previous true)" \
    run sterenn-updates-helper cancel-rollback
{ [[ "${status}" == 1 && "$(cat "${T}/hold/update-hold")" == "sha256:booted 45.20261127" ]]; } \
    && ok || fail "cancel-rollback failed, note kept: ${output}"
# (nor when nothing says whether it worked: 2 is for a wrong use)
HANGING="done" SILENT=1 BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable sha256:previous true)" \
    run sterenn-updates-helper cancel-rollback
{ [[ "${status}" == 1 && -s "${T}/hold/update-hold" ]]; } \
    && ok || fail "cancel-rollback, then no status: ${status}, ${output}"
rm -f "${T}/turned"
rm -f "${T}/hold/update-hold"
# The previous version chosen in the boot menu, then kept: the other one is
# set aside
BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable sha256:previous true)" run sterenn-updates-helper keep
{ logged "bootc rollback" && [[ "$(cat "${T}/hold/update-hold")" == "sha256:previous 45.20261126" ]]; } \
    && ok || fail "keep: ${output}"
BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable sha256:previous)" run sterenn-updates-helper keep
{ [[ "${status}" == 0 ]] && ! logged "bootc rollback" && says "already starts at every restart"; } \
    && ok || fail "keep the version that starts anyway: ${output}"
# A rollback that fails leaves the note as it was
echo "sha256:older 45.20261120" > "${T}/hold/update-hold"
FAILING=rollback BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable sha256:previous)" \
    run sterenn-updates-helper rollback
{ [[ "${status}" == 1 && "$(cat "${T}/hold/update-hold")" == "sha256:older 45.20261120" ]]; } \
    && ok || fail "failed rollback, note kept: ${output}"
rm -f "${T}/hold/update-hold"
FAILING=rollback BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable sha256:previous)" \
    run sterenn-updates-helper rollback
{ [[ "${status}" == 1 && ! -e "${T}/hold/update-hold" ]]; } && ok || fail "failed rollback, no note: ${output}"
# A full disk (/dev/full) does not stop going back
ln -s /dev/full "${T}/hold/update-hold.new"
BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable sha256:previous)" run sterenn-updates-helper rollback
{ [[ "${status}" == 0 && "${output}" == *"can bring version 45.20261127 back"* && "${output}" != *"is set aside"* ]] \
    && logged "bootc rollback" \
    && [[ ! -e "${T}/hold/update-hold" && ! -L "${T}/hold/update-hold.new" ]]; } \
    && ok || fail "rollback on a full disk: ${output}"

# Never to the version this computer left by itself, which goes back to it
# from the boot menu alone. To one left by hand, yes
echo "sha256:previous 45.20261126 by-itself" > "${T}/hold/update-hold"
BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable sha256:previous)" run sterenn-updates-helper rollback
{ [[ "${status}" == 1 && "${output}" == "Version 45.20261126 never showed"* ]] && ! logged "bootc rollback" \
    && [[ "$(cat "${T}/hold/update-hold")" == *by-itself ]]; } && ok || fail "rollback to a version left by itself: ${output}"
echo "sha256:previous 45.20261126" > "${T}/hold/update-hold"
BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable sha256:previous)" run sterenn-updates-helper rollback
{ [[ "${status}" == 0 && "$(cat "${T}/hold/update-hold")" == "sha256:previous 45.20261126 again" ]] \
    && logged "bootc rollback" && ! says "is set aside"; } && ok || fail "rollback to a version left by hand: ${output}"
# ... nor once a newer version was found, which removes the note
echo "sha256:previous 45.20261126" > "${T}/hold/never-shown"
rm -f "${T}/hold/update-hold"
BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable sha256:previous)" run sterenn-updates-helper rollback
{ [[ "${status}" == 1 && "${output}" == "Version 45.20261126 never showed"* ]] && ! logged "bootc rollback"; } \
    && ok || fail "rollback to a version left by itself, a newer one found: ${output}"
BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable sha256:other)" run sterenn-updates-helper rollback
{ [[ "${status}" == 0 ]] && logged "bootc rollback"; } && ok || fail "rollback to another version: ${output}"
rm -f "${T}/hold/never-shown"
rm -f "${T}/hold/update-hold"
# The version set aside, asked for again: canceled before the restart, it is
# set aside as it was
echo "sha256:previous 45.20261126 again" > "${T}/hold/update-hold"
BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable sha256:previous true)" \
    run sterenn-updates-helper cancel-rollback
{ [[ "${status}" == 0 && "$(cat "${T}/hold/update-hold")" == "sha256:previous 45.20261126" ]] \
    && logged "bootc rollback" && says "Going back is cancelled"; } && ok || fail "cancel-rollback, asked for again: ${output}"
# Once it runs, left again: set aside as the first time
echo "sha256:booted 45.20261127 again" > "${T}/hold/update-hold"
BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable sha256:previous)" run sterenn-updates-helper rollback
[[ "${status}" == 0 && "$(cat "${T}/hold/update-hold")" == "sha256:booted 45.20261127" ]] \
    && ok || fail "rollback from a version asked for again: ${output}"
# Chosen in the boot menu, then kept: the other one is not set aside for it
echo "sha256:booted 45.20261127 by-itself" > "${T}/hold/update-hold"
BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable sha256:previous true)" run sterenn-updates-helper keep
{ [[ "${status}" == 0 && "$(cat "${T}/hold/update-hold")" == "sha256:booted 45.20261127 again" ]] && logged "bootc rollback"; } \
    && ok || fail "keep a version set aside: ${output}"
# Another channel waits for the restart: going back drops it, so the notes put
# aside for it come back, on a full disk or not. Not when it fails or is refused
rm "${T}/hold/update-hold"
moved="$(status_json ghcr.io/sterenn-os/sterenn:testing sha256:previous false ghcr.io/sterenn-os/sterenn:stable)"
for room in yes no; do
    mkdir -p "${T}/left"
    echo "sha256:previous 45.20261126" > "${T}/left/update-hold"
    echo "sha256:waited 45.20261128" > "${T}/left/update-dropped"
    [[ "${room}" == yes ]] || ln -s /dev/full "${T}/hold/update-dropped.new"
    BOOTC_STATUS="${moved}" run sterenn-updates-helper rollback
    want="sha256:previous 45.20261126 again "
    [[ "${room}" == no ]] || want+="sha256:waited 45.20261128 "
    { [[ "${status}" == 0 && "$(notes)" == "${want}" && ! -e "${T}/left/update-hold" ]] && logged "bootc rollback"; } \
        && ok || fail "rollback with another channel waiting, room: ${room}: $(notes) ${output}"
    rm -rf "${T}/left" "${T}/hold/update-hold" "${T}/hold/update-dropped"
done
for case in rollback: ":by-itself"; do
    mkdir -p "${T}/left"
    echo "sha256:previous 45.20261126 ${case#*:}" > "${T}/left/update-hold"
    echo "sha256:waited 45.20261128" > "${T}/left/update-dropped"
    FAILING="${case%:*}" BOOTC_STATUS="${moved}" run sterenn-updates-helper rollback
    [[ "${status}" == 1 && -z "$(notes)" && -s "${T}/left/update-hold" && -s "${T}/left/update-dropped" ]] \
        && ok || fail "rollback that does not work (${case}), another channel waiting: $(notes) ${output}"
done
# (nothing says whether it worked: Cancel brings them back)
echo "sha256:previous 45.20261126" > "${T}/left/update-hold"
HANGING="done" SILENT=1 BOOTC_STATUS="${moved}" run sterenn-updates-helper rollback
rm "${T}/turned"
BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable sha256:previous true)" \
    run sterenn-updates-helper cancel-rollback
[[ "${status}" == 0 && "$(notes)" == "sha256:previous 45.20261126 sha256:waited 45.20261128 " ]] \
    && ok || fail "cancel-rollback, then the notes put aside: $(notes) ${output}"
rm -rf "${T}/left" "${T}/hold/update-hold" "${T}/hold/update-dropped"

# Go back while a new version waits for the restart: the rollback drops it,
# so it is noted for sterenn-bootc. Cancel finds it again at once
waiting="$(jq -n '{spec: {image: {image: "ghcr.io/sterenn-os/sterenn:stable"}}, status: {
    booted: {image: {imageDigest: "sha256:booted", version: "45.20261127"}},
    staged: {image: {imageDigest: "sha256:waiting", version: "45.20261129"}},
    rollback: {image: {imageDigest: "sha256:previous", version: "45.20261126"}}, rollbackQueued: false}}
    | (.status.booted, .status.staged).image.image = .spec.image')"
BOOTC_STATUS="${waiting}" run sterenn-updates-helper rollback
{ logged "bootc rollback" && [[ "$(cat "${T}/hold/update-hold")" == "sha256:booted 45.20261127" \
    && "$(cat "${T}/hold/update-dropped")" == "sha256:waiting 45.20261129" ]]; } \
    && ok || fail "rollback with a version waiting: ${output}"
BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable sha256:previous true)" \
    run sterenn-updates-helper cancel-rollback
{ [[ "${status}" == 0 && ! -e "${T}/hold/update-hold" ]] && logged "bootc rollback" \
    && logged "sterenn-bootc upgrade --check" && ! logged "held: ${T}/versions.lock" && ! says "comes back"; } \
    && ok || fail "cancel-rollback, a version was waiting: ${output}"
# ... or later, without an answer now
BOOTC_STATUS="${waiting}" run sterenn-updates-helper rollback
FAILING=find BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable sha256:previous true)" \
    run sterenn-updates-helper cancel-rollback
{ [[ "${status}" == 0 ]] && says "comes back with the next update check"; } \
    && ok || fail "cancel-rollback, no answer about the version that was waiting: ${output}"
FAILING=rollback BOOTC_STATUS="${waiting}" run sterenn-updates-helper rollback
{ [[ "${status}" == 1 && ! -e "${T}/hold/update-hold" && ! -e "${T}/hold/update-dropped" ]]; } \
    && ok || fail "failed rollback with a version waiting: ${output}"
# The version set aside is the one waiting (staged again): noted once
BOOTC_STATUS="$(jq '.status.staged.image.imageDigest = "sha256:booted"' <<<"${waiting}")" run sterenn-updates-helper rollback
{ [[ "${status}" == 0 && -s "${T}/hold/update-hold" && ! -e "${T}/hold/update-dropped" ]]; } \
    && ok || fail "rollback, the same version waiting: ${output}"
# One of another channel is not to be found again
rm -f "${T}/hold/update-hold"
BOOTC_STATUS="$(jq '.status.staged.image.image.image = "ghcr.io/sterenn-os/sterenn:testing"' <<<"${waiting}")" \
    run sterenn-updates-helper rollback
{ [[ "${status}" == 0 && -s "${T}/hold/update-hold" && ! -e "${T}/hold/update-dropped" ]]; } \
    && ok || fail "rollback, another channel waiting: ${output}"
# Neither note can be written: going back works all the same, and a rollback
# that fails too leaves no note of the version that waited
rm -f "${T}/hold/update-hold"
mkdir "${T}/hold/update-dropped.new"
BOOTC_STATUS="${waiting}" run sterenn-updates-helper rollback
{ [[ "${status}" == 0 && ! -e "${T}/hold/update-dropped" ]] && logged "bootc rollback" \
    && says "can bring version 45.20261129 back"; } && ok || fail "rollback, the version waiting not noted: ${output}"
rmdir "${T}/hold/update-dropped.new"
echo "sha256:older 45.20261120" > "${T}/hold/update-hold"
mkdir "${T}/hold/update-hold.new"
FAILING=rollback BOOTC_STATUS="${waiting}" run sterenn-updates-helper rollback
{ [[ "${status}" == 1 && "$(cat "${T}/hold/update-hold")" == "sha256:older"* && ! -e "${T}/hold/update-dropped" ]]; } \
    && ok || fail "failed rollback, notes that cannot be written: ${output}"
rmdir "${T}/hold/update-hold.new"
echo "sha256:waiting 45.20261129" > "${T}/hold/update-dropped"
BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable)" run sterenn-updates-helper channel testing
[[ ! -e "${T}/hold/update-dropped" ]] && ok || fail "channel change keeps a dropped version: ${output}"

# Two at once: twice.sh. The lock is for root alone. While another change goes
# on nothing is changed, and going back works where no lock can be made
{ BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable sha256:previous)" run sterenn-updates-helper rollback
    [[ "${status}" == 0 && "$(/usr/bin/stat -c %a "${T}/versions.lock")" == 600 ]] && ! says "without the lock" \
        && logged "bootc rollback" && ! logged "given the lock"; } && ok || fail "the versions' lock: ${output} $(cat "${LOG}")"
# An update holds the lock (HOLDER, which the stub of systemctl stops): it is
# stopped while it downloads, and waited for once it writes to the disk
mkdir -p "${T}/progress"
update() { # seconds
    (exec 9>"${T}/versions.lock"; flock 9; exec /usr/bin/sleep "$1") &
    HOLDER=$!
    export HOLDER
    until ! flock -n "${T}/versions.lock" true; do /usr/bin/sleep 0.02; done
}
stop="systemctl stop uupd.service uupd-manual.service sterenn-update-check.service sterenn-signed-updates.service"
says_progress() { printf '{"type":"%s","task":"%s"}\n' "$@" > "${T}/progress/update-progress.jsonl"; }
for step in "" "ProgressBytes pulling" "ProgressSteps importing" "ProgressSteps staging"; do
    # shellcheck disable=SC2086 # two words, or none
    [[ -z "${step}" ]] || says_progress ${step}
    seconds=30
    [[ "${step}" != ProgressSteps* ]] || seconds=0.5
    rm -f "${T}/hold/update-hold"
    update "${seconds}"
    BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable sha256:previous)" run sterenn-updates-helper rollback
    { [[ "${status}" == 0 && -s "${T}/hold/update-hold" ]] && logged "bootc rollback" \
        && if [[ "${seconds}" == 30 ]]; then logged "${stop}"; else ! logged "${stop}"; fi; } \
        && ok || fail "rollback while an update holds the lock (${step:-no progress}): ${output}"
    wait "${HOLDER}" 2>/dev/null || true
done
rm "${T}/progress/update-progress.jsonl"
unset HOLDER
# Another change that does not end: nothing is changed
exec {held}>"${T}/versions.lock"
flock "${held}"
for action in rollback keep cancel-rollback; do
    queued=true
    [[ "${action}" != rollback ]] || queued=false
    echo "sha256:booted 45.20261127" > "${T}/hold/update-hold"
    BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable sha256:previous "${queued}")" \
        run sterenn-updates-helper "${action}"
    { [[ "${status}" == 1 && "$(cat "${T}/hold/update-hold")" == "sha256:booted 45.20261127" ]] \
        && ! logged "bootc rollback" && says "Another change of version is under way"; } \
        && ok || fail "${action} while the lock is held: ${output}"
done
run sterenn-updates-helper automatic off
[[ "${status}" == 0 ]] && ok || fail "automatic off while the lock is held: ${output}"
exec {held}>&-
rm "${T}/versions.lock"
mkdir "${T}/versions.lock"
BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable sha256:previous)" run sterenn-updates-helper rollback
{ [[ "${status}" == 0 ]] && logged "bootc rollback" && says "without the lock"; } \
    && ok || fail "rollback without a lock: ${output}"
rmdir "${T}/versions.lock"

finish
