#!/usr/bin/bash
# Checks of sterenn-bootc, which looks for updates and stages them (tests/check-helpers.sh)
# shellcheck source=tests/helpers/common.sh
source "$(dirname "$0")/common.sh"

# A check that finds no update, or a download that went well, is noted for
# the Updates app. An update found or a failure is not
checked="${T}/checked/update-checked"
BOOTC_SAYS="No changes in: ghcr.io/sterenn-os/sterenn:stable" run sterenn-bootc upgrade --check
{ [[ "${status}" == 0 && "${output}" == "No changes in: "* && -e "${checked}" ]]; } \
    && ok || fail "bootc check, up to date: ${output}"
# (not written: said in the journal, the check stands)
rm -r "${checked%/*}"
touch "${checked%/*}"
BOOTC_SAYS="No changes in: ghcr.io/sterenn-os/sterenn:stable" run sterenn-bootc upgrade --check
{ [[ "${status}" == 0 && "${output}" == *"No changes in: "* ]] \
    && grep -q "^logger -t sterenn-bootc -p warning -- Could not write ${checked}" "${LOG}"; } \
    && ok || fail "bootc check, not written: ${output} $(tr '\n' ';' < "${LOG}")"
rm "${checked%/*}"
BOOTC_SAYS="Update available for: ghcr.io/sterenn-os/sterenn:stable" run sterenn-bootc upgrade --check
{ [[ "${status}" == 0 && "${output}" == "Update available for: "* && ! -e "${checked}" ]]; } \
    && ok || fail "bootc check, update found: ${output}"
# Installed from the ISO, the system never pulled its image by the tag it
# follows: bootc's first check finds the version running, which is no update
found=$'Update available for: ghcr.io/sterenn-os/sterenn:stable\n  Version: 45.20261127\n  Digest: sha256:'
BOOTC_SAYS="${found}booted" BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable)" \
    run sterenn-bootc upgrade --check
{ [[ "${status}" == 0 && "${output}" == "No changes in: ghcr.io/sterenn-os/sterenn:stable "* && -e "${checked}" ]]; } \
    && ok || fail "bootc check, version running found: ${output}"
rm -f "${checked}"
BOOTC_SAYS="${found}newer" BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable)" \
    run sterenn-bootc upgrade --check
{ [[ "${status}" == 0 && "${output}" == "Update available for: "* && ! -e "${checked}" ]] \
    && jq -e '. == {version: "45.20261127", digest: "sha256:newer"}' "${T}/progress/update-found.json" >/dev/null; } \
    && ok || fail "bootc check, newer version found and noted: ${output}"
FAILING=upgrade run sterenn-bootc upgrade --quiet
{ [[ "${status}" == 1 && ! -e "${checked}" && ! -e "${T}/progress/update-progress.jsonl" \
    && -e "${T}/progress/update-found.json" ]]; } \
    && ok || fail "bootc download failed: ${output}"
run sterenn-bootc upgrade --quiet
{ [[ "${status}" == 0 && -e "${checked}" && ! -e "${T}/progress/update-found.json" ]] \
    && logged "bootc upgrade --quiet --progress-fd 3"; } \
    && ok || fail "bootc download: ${output}"
# A change of the versions holds the lock, which bootc does not get. What only
# reads them does not wait for it. No lock can be made: the update goes on
for command in "upgrade --quiet" "upgrade --check" "switch --quiet ghcr.io/sterenn-os/sterenn:testing"; do
    # shellcheck disable=SC2086 # a command and its arguments
    run sterenn-bootc ${command}
    { [[ "${status}" == 0 ]] && logged "held: ${T}/versions.lock" && ! logged "given the lock"; } \
        && ok || fail "bootc ${command} without the lock: ${output} $(cat "${LOG}")"
done
[[ "$(/usr/bin/stat -c %a "${T}/versions.lock")" == 600 ]] && ok || fail "the versions' lock is open to others"
FAILING=upgrade run sterenn-bootc upgrade --quiet
[[ "${status}" == 1 ]] && ok || fail "bootc download failed, with the lock: ${status}"
exec {held}>"${T}/versions.lock"
flock "${held}"
BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable)" run sterenn-bootc status --json
[[ "${status}" == 0 ]] && ok || fail "bootc status while the versions change: ${output}"
exec {held}>&-
rm "${T}/versions.lock"
mkdir "${T}/versions.lock"
run sterenn-bootc upgrade --quiet
{ [[ "${status}" == 0 ]] && logged "bootc upgrade --quiet --progress-fd 3"; } \
    && ok || fail "bootc download without a lock: ${output}"
rmdir "${T}/versions.lock"
# Stopped, it leaves no bar on the Update page
SLOW_DOWNLOAD=1 PATH="${STUBS}:${PATH}" setsid "${T}/sterenn-bootc" upgrade --quiet > /dev/null 2>&1 &
group=$!
for _ in {1..100}; do [[ ! -s "${T}/progress/update-progress.jsonl" ]] || break; /usr/bin/sleep 0.05; done
[[ -s "${T}/progress/update-progress.jsonl" ]] && ok || fail "no progress of a download"
kill -- "-${group}"
wait "${group}" || true
# (flock, which the group starts with, can end before the script has cleaned up)
let_go() { [[ -z "$(ls "${T}/progress")" ]] && flock -n "${T}/versions.lock" true; }
for _ in {1..40}; do ! let_go || break; /usr/bin/sleep 0.05; done
let_go && ok || fail "a download stopped leaves: $(ls "${T}/progress")"
# Right after Go back, the registry still serves the version set aside, which
# bootc already has: no upgrade, the note stays
echo "sha256:left 45.20261128" > "${T}/bootc-hold"
BOOTC_SAYS="No changes in: ghcr.io/sterenn-os/sterenn:stable" \
    BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable sha256:left)" run sterenn-bootc upgrade --quiet
{ [[ "${status}" == 0 && "${output}" == "No changes in: "* && -s "${T}/bootc-hold" ]] \
    && ! grep -q "upgrade --quiet" "${LOG}"; } && ok || fail "bootc after Go back: ${output}"
echo '{}' > "${T}/progress/update-found.json"
BOOTC_SAYS="${found}left" BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable sha256:left)" \
    run sterenn-bootc upgrade --check
{ [[ "${status}" == 0 && "${output}" == "No changes in: "* && -s "${T}/bootc-hold" \
    && ! -e "${T}/progress/update-found.json" ]]; } && ok || fail "bootc check after Go back: ${output}"
# A system that updated twice keeps bootc's note of the version left on the
# commit it went back to: a newer version is still found, and the note of
# the version set aside goes
stale="$(status_json ghcr.io/sterenn-os/sterenn:stable sha256:left false ghcr.io/sterenn-os/sterenn:stable sha256:left)"
BOOTC_SAYS="${found}newer" BOOTC_STATUS="${stale}" run sterenn-bootc upgrade --check
{ [[ "${status}" == 0 && "${output}" == "Update available for: "* && ! -e "${T}/bootc-hold" ]] \
    && jq -e '.digest == "sha256:newer"' "${T}/progress/update-found.json" >/dev/null; } \
    && ok || fail "bootc check after Go back, newer version: ${output}"
echo "sha256:left 45.20261128" > "${T}/bootc-hold"
BOOTC_SAYS="${found}newer" BOOTC_STATUS="${stale}" run sterenn-bootc upgrade --quiet
{ [[ "${status}" == 0 && ! -e "${T}/bootc-hold" ]] && logged "bootc upgrade --quiet --progress-fd 3"; } \
    && ok || fail "bootc update after Go back, newer version: ${output}"
rm -f "${T}/bootc-hold"
# An update waiting for the restart, then a newer one: the newer one is noted
BOOTC_SAYS="${found}newer" \
    BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable "" false ghcr.io/sterenn-os/sterenn:stable sha256:waiting)" \
    run sterenn-bootc upgrade --check
jq -e '.digest == "sha256:newer"' "${T}/progress/update-found.json" >/dev/null \
    && ok || fail "bootc check with an update waiting: $(cat "${T}/progress/update-found.json")"
# A check that prints no digest: bootc's note is all there is
BOOTC_SAYS=$'Update available for: ghcr.io/sterenn-os/sterenn:stable\n  Version: 45.20261127' \
    BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable "" false ghcr.io/sterenn-os/sterenn:stable sha256:noted)" \
    run sterenn-bootc upgrade --check
jq -e '.digest == "sha256:noted"' "${T}/progress/update-found.json" >/dev/null \
    && ok || fail "bootc check without a digest: $(cat "${T}/progress/update-found.json")"

# bootc's status as the wrapper reads it: booted digest, staged digest,
# rollback queued
state_json() { # booted [staged] [queued]
    jq -n --arg booted "$1" --arg staged "${2:-}" --argjson queued "${3:-false}" '{
        spec: {image: {image: "ghcr.io/sterenn-os/sterenn:stable"}},
        status: {
            booted: {image: {imageDigest: $booted, version: "45.20261127"}},
            staged: (if $staged == "" then null else {image: {imageDigest: $staged, version: "45.20261129"}} end),
            rollbackQueued: $queued
        }}'
}
unchanged="No changes in: ghcr.io/sterenn-os/sterenn:stable"
# Before the restart that goes back, nothing is installed, even a newer
# version: it would start instead of the previous one
echo "sha256:booted 45.20261128" > "${T}/bootc-hold"
echo "sha256:waiting 45.20261129" > "${T}/bootc-dropped"
BOOTC_SAYS="${found}newer" BOOTC_STATUS="$(state_json sha256:booted "" true)" run sterenn-bootc upgrade --quiet
{ [[ "${status}" == 0 && "${output}" == "No changes in: "* && -s "${T}/bootc-hold" && -s "${T}/bootc-dropped" ]] \
    && ! grep -q "upgrade --quiet" "${LOG}"; } && ok || fail "bootc before the restart that goes back: ${output}"
# After it, the version that waited is found again, although bootc, which
# has it already, sees no change. The upgrade stages it
echo "sha256:left 45.20261128" > "${T}/bootc-hold"
BOOTC_SAYS="${unchanged}" BOOTC_STATUS="$(state_json sha256:previous)" run sterenn-bootc upgrade --check
{ [[ "${status}" == 0 && "${output}" == "Update available for: "* && ! -e "${T}/bootc-hold" ]] \
    && jq -e '. == {version: "45.20261129", digest: "sha256:waiting"}' "${T}/progress/update-found.json" >/dev/null; } \
    && ok || fail "bootc check after going back, a version was waiting: ${output}"
echo "sha256:left 45.20261128" > "${T}/bootc-hold"
# (another image leaves both notes to sterenn-updates-helper)
run sterenn-bootc switch --quiet ghcr.io/sterenn-os/sterenn:testing
[[ "${status}" == 0 && -s "${T}/bootc-hold" && -s "${T}/bootc-dropped" ]] \
    && ok || fail "bootc switch, a version was waiting: ${output}"
BOOTC_SAYS="${unchanged}" BOOTC_STATUS="$(state_json sha256:previous)" run sterenn-bootc upgrade --quiet
{ [[ "${status}" == 0 && ! -e "${T}/bootc-hold" && ! -e "${T}/bootc-dropped" ]] \
    && logged "bootc upgrade --quiet --progress-fd 3"; } \
    && ok || fail "bootc update after going back, a version was waiting: ${output}"
# Staged again, or behind a newer version: the note goes
echo "sha256:waiting 45.20261129" > "${T}/bootc-dropped"
BOOTC_SAYS="${unchanged}" BOOTC_STATUS="$(state_json sha256:previous sha256:waiting)" run sterenn-bootc upgrade --check
{ [[ "${output}" == "No changes in: "* && ! -e "${T}/bootc-dropped" ]]; } \
    && ok || fail "bootc check, the dropped version waits again: ${output}"
echo "sha256:waiting 45.20261129" > "${T}/bootc-dropped"
BOOTC_SAYS="${found}newer" BOOTC_STATUS="$(state_json sha256:previous)" run sterenn-bootc upgrade --check
{ jq -e '.digest == "sha256:newer"' "${T}/progress/update-found.json" >/dev/null && [[ ! -e "${T}/bootc-dropped" ]]; } \
    && ok || fail "bootc check, newer than the dropped version: ${output}"
# With a version set aside, a check that fails installs nothing: the upgrade
# would stage bootc's last download, the version set aside. Its error is
# noted for the Updates app, and a check that works removes it.
echo "sha256:left 45.20261128" > "${T}/bootc-hold"
FAILING=upgrade BOOTC_ERROR="error: Fetching manifest: 503 Service Unavailable" \
    BOOTC_STATUS="$(state_json sha256:previous)" run sterenn-bootc upgrade --quiet
{ [[ "${status}" == 1 && -s "${T}/bootc-hold" ]] && ! grep -q "upgrade --quiet" "${LOG}" \
    && [[ "$(cat "${T}/progress/update-error")" == "error: Fetching manifest: 503 Service Unavailable" ]]; } \
    && ok || fail "bootc after going back, registry error: ${output}"
rm -f "${T}/bootc-hold"
BOOTC_SAYS="${unchanged}" BOOTC_STATUS="$(state_json sha256:booted)" run sterenn-bootc upgrade --check
[[ ! -e "${T}/progress/update-error" ]] && ok || fail "bootc check keeps an old error: ${output}"
FAILING=upgrade BOOTC_ERROR="error: Creating importer: A signature was required" run sterenn-bootc upgrade --quiet
{ [[ "${status}" == 1 && "$(cat "${T}/progress/update-error")" == *"A signature was required" ]]; } \
    && ok || fail "bootc download error not noted: ${output}"
rm -rf "${T}/bootc-dropped" "${T}/progress" "${T}/checked"

# What bootc was asked, its versions apart, and how often these
asked() { diff <(grep -E "^(bootc|rpm-ostree) " "${LOG}" | grep -vx "bootc status --json") - >&2; }
versions_asked() { (($(grep -cx "bootc status --json" "${LOG}") == $1)); }
went_wrong() { grep -q "Could not write" "${LOG}"; }
is() { [[ "$(cat "$1")" == "$2" ]]; } # file, what it holds
image=ghcr.io/sterenn-os/sterenn:stable
BOOTC_STATUS="$(state_json sha256:booted)"
export BOOTC_STATUS

# The versions on the disk: bootc's answer alone, once it gives one
for args in --json --format=json "--format json"; do
    # shellcheck disable=SC2086 # one or two words
    run sterenn-bootc status ${args}
    { [[ "${status}" == 0 && "${output}" == "${BOOTC_STATUS}" ]] && versions_asked 1 && tidy; } \
        && ok || fail "status ${args}: ${output}"
done
rmdir "${T}/run"
run sterenn-bootc status --json
{ [[ "${status}" == 0 && "${output}" == "${BOOTC_STATUS}" ]]; } && ok || fail "status, no room in memory: ${output}"
mkdir "${T}/run"
FAILING=mktemp-file run sterenn-bootc status --json
{ [[ "${status}" == 1 ]] && versions_asked 0; } && ok || fail "status, no room: ${status}, ${output}"
# No answer: five tries, each said in the journal when it can be
for bad in "status|$(state_json sha256:x)|1" "status logger|$(state_json sha256:x)|1" "|{\"spec\"|0" "|{}|0"; do
    IFS='|' read -rd '' failing answer code <<<"${bad}" || true
    code="${code%$'\n'}"
    FAILING="${failing}" BOOTC_STATUS="${answer}" run sterenn-bootc status --json
    { [[ "${status}" == 1 && "${output}" == "error: bootc does not say which versions are on the disk" ]] \
        && versions_asked 5 && tidy && [[ "$(grep -cx "pause 2" "${LOG}")" == 4 ]] \
        && logged "logger -t sterenn-bootc -p warning -- bootc status, try 5: no answer (exit ${code})" \
        && [[ "$(tail -n 1 "${LOG}")" == logger* ]]; } && ok || fail "status, failing ${bad}: ${status}, ${output}"
done
# Any other command goes to bootc as it is, and so does its end
run sterenn-bootc rollback
{ [[ "${status}" == 0 ]] && asked <<<"bootc rollback" && versions_asked 0; } && ok || fail "rollback: ${output}"
FAILING=rollback run sterenn-bootc rollback
[[ "${status}" == 1 ]] && ok || fail "rollback that fails: ${status}"

# A check: what it found, or its error, for the Updates app to read whatever
# the umask. The next one takes its place
umask 077
BOOTC_SAYS="${found}newer" run sterenn-bootc upgrade --check
{ [[ "${status}" == 0 && "${output}" == "${found}newer" ]] && asked <<<"bootc upgrade --check" \
    && is "${T}/checked/update-newest" "45.20261127 " && ! went_wrong \
    && [[ "$(/usr/bin/stat -c %a "${T}/progress/update-found.json")" == 644 ]]; } && ok || fail "check: ${output}"
FAILING=upgrade BOOTC_ERROR=$'error: Fetching\nerror: 503\n\n' run sterenn-bootc upgrade --check
{ [[ "${status}" == 1 && "${output}" == *$'error: Fetching\nerror: 503' ]] && ! went_wrong \
    && is "${T}/progress/update-error" "error: 503" \
    && [[ "$(/usr/bin/stat -c %a "${T}/progress/update-error")" == 644 ]]; } && ok || fail "check that fails: ${output}"
umask 022
BOOTC_SAYS="${unchanged}" run sterenn-bootc upgrade --check
{ [[ "${status}" == 0 && "${output}" == "${unchanged}" && ! -e "${T}/progress/update-found.json" ]] \
    && [[ ! -e "${T}/progress/update-error" ]]; } && ok || fail "check, nothing found any more: ${output}"
# A version refused: said, and no longer one to install
echo "{}" > "${T}/progress/update-found.json"
BOOTC_SAYS="${found/45.20261127/45.20260101-dev.1a2b3c4}newer" run sterenn-bootc upgrade --check
refused="error: Version refused: 45.20260101-dev.1a2b3c4 is not a version of stable"
{ [[ "${status}" == 1 && "$(uniq <<<"${output}")" == "${refused}" && ! -e "${T}/progress/update-found.json" ]] \
    && is "${T}/progress/update-error" "${refused}"; } && ok || fail "check, version refused: ${output}"
# Nothing can be written: said in the journal when it can be, the check stands
rm -r "${T}/progress" "${T}/checked"
mkdir -p "${T}/progress/update-found.json" "${T}/checked/update-newest.new"
for failing in "" logger; do
    FAILING="${failing}" BOOTC_SAYS="${found}newer" run sterenn-bootc upgrade --check
    { [[ "${status}" == 0 ]] && says "${found}newer" \
        && logged "logger -t sterenn-bootc -p warning -- Could not write ${T}/progress/update-found.json" \
        && logged "logger -t sterenn-bootc -p warning -- Could not write ${T}/checked/update-newest"; } \
        && ok || fail "check, nothing written, failing ${failing}: ${output}"
done
mkdir "${T}/progress/update-error"
FAILING=upgrade BOOTC_ERROR="error: 503" run sterenn-bootc upgrade --check
{ [[ "${status}" == 1 ]] && went_wrong; } && ok || fail "check that fails, not written: ${output}"
rm -r "${T}/progress" "${T}/checked"
touch "${T}/checked"
FAILING=logger BOOTC_SAYS="${unchanged}" run sterenn-bootc upgrade --check
{ [[ "${status}" == 0 ]] && says "${unchanged}"; } && ok || fail "check, no journal: ${output}"
rm "${T}/checked"
# bootc's note of the version found, written by the check itself. A status in
# another form changes nothing
BOOTC_AFTER="$(status_json "${image}" "" false "${image}" sha256:noted)" \
    BOOTC_SAYS="${found%$'\n'*}" run sterenn-bootc upgrade --check
is "${T}/progress/update-found.json" "$(jq -n '{version: "45.20261127", digest: "sha256:noted"}')" \
    && ok || fail "check, bootc's note: ${output}"
BOOTC_STATUS='{"status": "other"}' BOOTC_SAYS="${found}newer" run sterenn-bootc upgrade --check
{ [[ "${status}" == 0 && "${output}" == "${found}newer" ]]; } && ok || fail "check, status in another form: ${output}"

# A download: bootc's progress while it lasts, for the Updates app and for
# uupd when it asks for it, then nothing left of it
umask 077
echo "error: before" > "${T}/progress/update-error"
BOOTC_SAYS="${found}newer" run sterenn-bootc upgrade --quiet
{ [[ "${status}" == 0 && "$(ls -A "${T}/progress")" == "" && -e "${T}/checked/update-checked" ]] && versions_asked 2 \
    && is "${T}/shown" $'644\n{"step": 1}' && asked <<'EOF'; } && ok || fail "download: ${output}"
bootc upgrade --check
bootc upgrade --quiet --progress-fd 3
EOF
rm "${T}/shown"
BOOTC_SAYS="${found}newer" run sterenn-bootc upgrade --progress-fd 3 3> "${T}/uupd"
{ [[ "${status}" == 0 && "$(ls -A "${T}/progress")" == "" ]] && is "${T}/uupd" '{"step": 1}' \
    && is "${T}/shown" $'644\n{"step": 1}' && asked <<'EOF'; } && ok || fail "download for uupd: ${output}"
bootc upgrade --check
bootc upgrade --progress-fd 3
EOF
umask 022
# One that fails: its error, or its status when it says nothing. No version is
# looked at, and updates did not go through
for args in "upgrade --quiet|error: 503|error: 503" "upgrade --progress-fd 3|error: 503|error: 503" \
    "upgrade --quiet||bootc upgrade ended with status 1"; do
    IFS='|' read -r args error noted <<<"${args}"
    rm -r "${T}/checked"
    BOOTC_SAYS="${found}newer" run sterenn-bootc upgrade --check
    # shellcheck disable=SC2086 # two words
    BOOTC_SAYS="${found}newer" BOOTC_ERROR="${error}" FAILING=download run sterenn-bootc ${args} 3>/dev/null
    { [[ "${status}" == 1 && ! -e "${T}/checked/update-checked" ]] && says "${error}" && versions_asked 1 \
        && [[ "$(ls "${T}/progress")" == $'update-error\nupdate-found.json' ]] \
        && is "${T}/progress/update-error" "${noted}"; } && ok || fail "download that fails, ${args}: ${output}"
done
# Another channel: no check first, and any version of it, chosen by a person
older="$(status_json "${image}" | jq '.status.staged = {image: {image: {image: "ghcr.io/sterenn-os/sterenn:testing"},
    version: "45.20260101"}}')"
BOOTC_STATUS="${older}" run sterenn-bootc switch ghcr.io/sterenn-os/sterenn:testing
{ [[ "${status}" == 0 && "$(ls -A "${T}/progress")" == "" && ! -e "${T}/checked/update-checked" ]] \
    && versions_asked 0 && is "${T}/shown" $'644\n{"step": 1}' \
    && asked <<<"bootc switch ghcr.io/sterenn-os/sterenn:testing --progress-fd 3"; } && ok || fail "switch: ${output}"
# The channel moved during the download: the version is dropped, and why is noted
BOOTC_AFTER="$(jq --arg image "${image}" '.status.staged.image.image.image = $image' <<<"${older}")" \
    BOOTC_SAYS="${found}newer" run sterenn-bootc upgrade --quiet
refused="error: Version refused: 45.20260101 is more than 30 days older than 45.20261127, which ran on this computer"
{ [[ "${status}" == 1 ]] && says "${refused}" && is "${T}/progress/update-error" "${refused}" \
    && logged "rpm-ostree cleanup --pending"; } && ok || fail "download of an older version: ${output}"
# No room for the progress: the download goes on without it
rm -r "${T}/progress"
touch "${T}/progress"
for want in 0 1; do
    [[ "${want}" == 0 ]] && failing="" || failing=download
    BOOTC_SAYS="${found}newer" FAILING="${failing}" run sterenn-bootc upgrade --quiet
    { [[ "${status}" == "${want}" ]] && asked <<'EOF'; } && ok || fail "download without its progress, ${want}: ${output}"
bootc upgrade --check
bootc upgrade --quiet
EOF
done
rm "${T}/progress"

# The version Go back dropped, found by bootc itself, or running since, or
# before a restart that goes back: only the second is no longer to be found
dropped="${T}/bootc-dropped"
echo "sha256:waiting 45.20261129" > "${dropped}"
BOOTC_SAYS="${found}waiting" run sterenn-bootc upgrade --check
{ [[ "${output}" == "${found}waiting" ]] && is "${dropped}" "sha256:waiting 45.20261129"; } \
    && ok || fail "check, the dropped version found: ${output}"
BOOTC_STATUS="$(state_json sha256:booted "" true)" BOOTC_SAYS="${unchanged}" run sterenn-bootc upgrade --check
{ [[ "${output}" == "${unchanged}" ]] && is "${dropped}" "sha256:waiting 45.20261129"; } \
    && ok || fail "check, dropped version, going back: ${output}"
for note in "sha256:booted 45.20261129" ""; do
    echo "${note}" > "${dropped}"
    BOOTC_SAYS="${unchanged}" run sterenn-bootc upgrade --check
    { [[ "${output}" == "${unchanged}" && ! -e "${dropped}" ]]; } && ok || fail "check, dropped: ${note}: ${output}"
done

# The version set aside runs again, and stays: its note goes, updates go on
hold="${T}/bootc-hold"
for note in "sha256:booted 45.20261127" "sha256:booted 45.20261127 again" ""; do
    echo "${note}" > "${hold}"
    BOOTC_SAYS="${found}newer" run sterenn-bootc upgrade --quiet
    { [[ "${status}" == 0 && ! -e "${hold}" ]] && logged "bootc upgrade --quiet --progress-fd 3"; } \
        && ok || fail "update, set aside: ${note}: ${output}"
done
# Before the restart that goes back, or that uses the version set aside again,
# or with nothing newer than that one: no version to install, updates went
# through all the same
for case in "sha256:booted|true|newer|${unchanged} (the previous version starts at the next restart, updates go on after it)" \
    "sha256:left|true|newer|${unchanged} (the previous version starts at the next restart, updates go on after it)|again" \
    "sha256:left|false|left|${unchanged} (version 45.20261128 was set aside after going back to the previous one)|again" \
    "sha256:left|false|none|${unchanged}" \
    "sha256:left|false|left|${unchanged} (version 45.20261128 was set aside after going back to the previous one)"; do
    IFS='|' read -r left queued served want why <<<"${case}"
    rm -r "${T}/checked"
    echo "{}" > "${T}/progress/update-found.json"
    echo "${left} 45.20261128${why:+ ${why}}" > "${hold}"
    says="${found}${served}"
    [[ "${served}" != none ]] || says="${unchanged}"
    for command in --quiet --check; do
        BOOTC_STATUS="$(state_json sha256:booted "" "${queued}")" BOOTC_SAYS="${says}" run sterenn-bootc upgrade "${command}"
        { [[ "${status}" == 0 && "${output}" == "${want}" && -e "${T}/checked/update-checked" ]] \
            && [[ ! -e "${T}/progress/update-found.json" ]] && is "${hold}" "${left} 45.20261128${why:+ ${why}}" \
            && ! grep -q "upgrade --quiet" "${LOG}"; } && ok || fail "${command}, set aside, ${why} ${served} served: ${output}"
    done
done
# (without a status, the image is the one the check names)
BOOTC_STATUS='{"status": {}}' BOOTC_SAYS="${found}left" run sterenn-bootc upgrade --check
{ [[ "${status}" == 0 ]] && says "${unchanged} (version"; } && ok || fail "check, set aside, no status: ${output}"
# A newer one: looked for once, by a check as by a download
BOOTC_SAYS="${found}newer" run sterenn-bootc upgrade --check
{ [[ "${status}" == 0 && "${output}" == "${found}newer" ]] && asked <<<"bootc upgrade --check"; } \
    && ok || fail "check, set aside, newer: ${output}"
echo "sha256:left 45.20261128" > "${hold}"
BOOTC_SAYS="${found}newer" run sterenn-bootc upgrade --quiet
{ [[ "${status}" == 0 ]] && asked <<'EOF'; } && ok || fail "update, set aside, newer: ${output}"
bootc upgrade --check
bootc upgrade --quiet --progress-fd 3
EOF

finish
