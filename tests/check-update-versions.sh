#!/usr/bin/bash
# Tests of the versions sterenn-bootc does not install from a channel: a
# development build, one far older than those that ran, one recalled, and any
# while the version running is being tried. It runs from a copy whose paths
# point into a temporary folder, with bootc and rpm-ostree replaced by stubs:
# nothing here touches the machine. By lint.sh.
set -euo pipefail
cd "$(dirname "$0")/.."

T="$(mktemp -d)"
trap 'rm -rf "${T}"' EXIT
export LOG="${T}/log"
cat > "${T}/bootc" <<'STUB'
#!/usr/bin/bash
echo "bootc $*" >> "${LOG}"
case "$1" in
    status)
        # What it says when another program holds the lock on the versions
        echo "Waiting for sysroot lock..."
        if [[ -n "${BOOTC_AFTER:-}" ]] && grep -q "upgrade --quiet" "${LOG}"; then
            printf '%s\n' "${BOOTC_AFTER}"
        else
            printf '%s\n' "${BOOTC_STATUS}"
        fi ;;
    upgrade) printf '%s\n' "${BOOTC_SAYS}" ;;
esac
STUB
chmod +x "${T}/bootc"
mkdir "${T}/stubs"
printf '#!/usr/bin/bash\necho "rpm-ostree $*" >> "${LOG}"\n' > "${T}/stubs/rpm-ostree"
chmod +x "${T}/stubs/rpm-ostree"
PATH="${T}/stubs:${PATH}"
sed -e "s|^BOOTC=/usr/bin/bootc$|BOOTC=${T}/bootc|" -e "s|=/var/lib/sterenn/|=${T}/lib/|" \
    -e "s|=/run/sterenn/|=${T}/run/|" -e "s|^LOCK=/run/|LOCK=${T}/|" \
    system_files/usr/libexec/sterenn-bootc > "${T}/sterenn-bootc"
chmod +x "${T}/sterenn-bootc"
if grep -nE '=/(var|run|usr)/' "${T}/sterenn-bootc"; then
    echo "check-update-versions.sh: a system path is left in the copy (above)" >&2
    exit 1
fi
mkdir -p "${T}/lib"

failures=0
pass=0
as_wanted() { # yes|no (installed), command
    if [[ "$1" == no ]]; then
        [[ "${status}" == 1 && ! -e "${T}/run/update-found.json" ]] && ! grep -q "upgrade --quiet" "${LOG}" \
            && grep -q "^error: Version refused: " "${T}/run/update-error"
    elif [[ "$2" == *check ]]; then
        [[ "${status}" == 0 && ! -e "${T}/run/update-error" && -e "${T}/run/update-found.json" ]]
    else
        [[ "${status}" == 0 && ! -e "${T}/run/update-error" ]] && grep -q "upgrade --quiet" "${LOG}"
    fi
}
# A version found on an image, by the version running: a check, then a
# download, with or without a version set aside by Go back. $NEWEST: what
# was noted of the versions that ran before
try() { # yes|no (installed), image, version found, version running
    local command status output held
    BOOTC_SAYS="Update available for: ostree-image-signed:docker://ghcr.io/$2"$'\n'"  Version: $3"$'\n'"  Digest: sha256:found"
    BOOTC_STATUS="$(jq -n --arg version "$4" --arg image "ghcr.io/$2" \
        '{status: {booted: {image: {image: {image: $image}, imageDigest: "sha256:booted", version: $version}}}}')"
    export BOOTC_SAYS BOOTC_STATUS
    for held in "" "sha256:left 45.20261128"; do
        for command in "upgrade --check" "upgrade --quiet"; do
            rm -rf "${T}/run" "${LOG}"
            printf '%s' "${held}" > "${T}/lib/update-hold"
            printf '%s\n' "${NEWEST:-}" > "${T}/lib/update-newest"
            status=0
            # shellcheck disable=SC2086 # two words
            output="$("${T}/sterenn-bootc" ${command} 2>&1)" || status=$?
            if as_wanted "$1" "${command}"; then
                pass=$((pass + 1))
            else
                echo "FAIL: $* (${command}${held:+, one set aside}): exit ${status}, ${output}" >&2
                failures=$((failures + 1))
            fi
        done
    done
}
stable=sterenn-os/sterenn:stable
try yes "${stable}" 45.20261127.1 45.20261127
try yes sterenn-os/sterenn-nvidia:testing 46.20270420 45.20270419.2
# A recall of stable, 30 days back at most
try yes "${stable}" 45.20261120 45.20261220
try no "${stable}" 45.20261119 45.20261220
try no sterenn-os/sterenn-nvidia:latest 45.20261119.3 45.20261220-dev.1a2b3c4
# ... counted from the newest version that ran, not from the last step back.
# A version newer than the one running is always one to take, and another
# channel has its own count
NEWEST="45.20261220 ghcr.io/${stable}"
try yes "${stable}" 45.20261120 45.20261125
try no "${stable}" 45.20261110 45.20261120
try yes "${stable}" 45.20261115 45.20261110
try yes "${stable}" 45.20261110.2 45.20261110
try yes sterenn-os/sterenn:testing 45.20261110 45.20261120
[[ "$(cat "${T}/lib/update-newest")" == "45.20261120 ghcr.io/sterenn-os/sterenn:testing" ]] \
    && pass=$((pass + 1)) || { echo "FAIL: the newest version of testing is not noted" >&2; failures=$((failures + 1)); }
# Written beside, then in its place: when that fails, what was noted stays
NEWEST="45.20261110 ghcr.io/${stable}"
mkdir "${T}/lib/update-newest.new"
try yes "${stable}" 45.20261127 45.20261120
rmdir "${T}/lib/update-newest.new"
[[ "$(cat "${T}/lib/update-newest")" == "${NEWEST}" ]] \
    && pass=$((pass + 1)) || { echo "FAIL: the newest version noted is not written beside first" >&2; failures=$((failures + 1)); }
NEWEST=""
# A development build is no version of a channel, but has a tag of its own
try no "${stable}" 45.20261221-dev.1a2b3c4 45.20261220
try no sterenn-os/sterenn:testing 45.20261221-dev.1a2b3c4 45.20261220-dev.1a2b3c4
try yes sterenn-os/sterenn:dev-1a2b3c4 45.20261221-dev.1a2b3c4 45.20261220
# Chosen by its date, whatever its age
try yes sterenn-os/sterenn:stable-20261110 45.20261110 45.20261220
# Nothing to compare: another image, or a version that is not known
try yes someone/sterenn:stable 1.2 45.20261220
try yes "${stable}" "" 45.20261220
try yes "${stable}" 45.20261110 ""

# The channel is back to the version running (a recall): the one downloaded
# since is dropped, not one of the channel chosen meanwhile
: > "${T}/lib/update-hold"
status_json() { # the image of the version waiting, its digest, the earlier version
    jq -n --arg image "$1" --arg staged "$2" --arg earlier "${3:-sha256:earlier}" '{
        spec: {image: {image: "ghcr.io/sterenn-os/sterenn:stable"}}, status: {
            booted: {image: {image: {image: "ghcr.io/sterenn-os/sterenn:stable"}, imageDigest: "sha256:booted", version: "45.20261220"}},
            staged: (if $staged == "" then null else {image: {image: {image: $image}, imageDigest: $staged}} end),
            rollback: {image: {imageDigest: $earlier}}}}'
}
found() { # digest served
    BOOTC_SAYS="Update available for: ghcr.io/${stable}"$'\n'"  Version: 45.20261220"$'\n'"  Digest: $1"
}
expect() { # what, a line of the log or "!" and a line that is not there
    local said=true
    output="$("${T}/sterenn-bootc" upgrade ${MODE:---check} 2>&1)" || output+=" (exit $?)"
    if [[ "$2" == "!" ]]; then ! grep -qF -- "$3" "${LOG}" || said=false; else grep -qF -- "$2" "${LOG}" || said=false; fi
    if [[ "${said}" == true && "${output}" == *"No changes in: "* && "${output}" != *"(exit "* ]]; then
        pass=$((pass + 1))
    else
        echo "FAIL: $1: ${output}, $(tr '\n' ';' < "${LOG}")" >&2
        failures=$((failures + 1))
    fi
    : > "${LOG}"
}
found sha256:booted
BOOTC_STATUS="$(status_json "ghcr.io/${stable}" sha256:recalled)"
expect "a version recalled while it waits" "rpm-ostree cleanup --pending"
BOOTC_STATUS="$(status_json "ghcr.io/${stable}" "")"
expect "nothing waits" "!" "rpm-ostree"
BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:testing sha256:testing)"
expect "another channel's version waits" "!" "rpm-ostree"
BOOTC_STATUS="$(jq '.spec.image.image = "ghcr.io/sterenn-os/sterenn:testing"' <<<"${BOOTC_STATUS}")"
expect "the version of the channel just chosen waits" "!" "rpm-ostree"

# uupd reads the versions through it: bootc's answer alone
: > "${LOG}"
for format in "--json" "--format=json"; do
    # shellcheck disable=SC2015 # both count
    [[ "$("${T}/sterenn-bootc" status "${format}" | jq -r .status.booted.image.imageDigest)" == sha256:booted ]] \
        && pass=$((pass + 1)) || { echo "FAIL: status ${format} is not JSON alone" >&2; failures=$((failures + 1)); }
done

# Nothing is downloaded over the version to go back to while the one running
# has not shown its login screen
found sha256:newer
mkdir -p "${T}/lib/starts"
echo "sha256:earlier" > "${T}/lib/starts/good"
echo "sha256:booted 1" > "${T}/lib/starts/tried"
BOOTC_STATUS="$(status_json "" "")"
expect "a version being tried" "!" "bootc upgrade"
MODE=--quiet expect "a version being tried, downloaded" "!" "bootc upgrade"
echo "sha256:earlier 45.20261201 again" > "${T}/lib/update-hold"
expect "a version set aside being tried again" "!" "bootc upgrade"
rm "${T}/lib/update-hold"
# ... unless there is none to go back to, or once it went well, or when the
# one that was tried is not the one running
downloads() { # what
    "${T}/sterenn-bootc" upgrade --quiet >/dev/null 2>&1 && grep -q "bootc upgrade --quiet" "${LOG}" \
        && pass=$((pass + 1)) || { echo "FAIL: $1: $(tr '\n' ';' < "${LOG}")" >&2; failures=$((failures + 1)); }
    : > "${LOG}"
}
BOOTC_STATUS="$(status_json "" "" sha256:other)" downloads "no earlier version that went well"
echo "sha256:other 1" > "${T}/lib/starts/tried"
downloads "another version was tried"
rm "${T}/lib/starts/tried"
downloads "the version running went well"
echo "sha256:earlier 45.20261201" > "${T}/lib/update-hold"
echo "sha256:booted 1" > "${T}/lib/starts/tried"
downloads "the earlier version is set aside"

# The channel moved between the check and the download
rm -f "${T}/lib/starts/tried" "${T}/lib/update-hold"
moved() { # what, the version downloaded, yes|no (kept)
    local status=0 kept=yes
    export BOOTC_AFTER
    BOOTC_AFTER="$(status_json "ghcr.io/${stable}" sha256:staged | jq --arg version "$2" '.status.staged.image.version = $version')"
    : > "${LOG}"
    output="$("${T}/sterenn-bootc" upgrade --quiet 2>&1)" || status=$?
    ! grep -q "rpm-ostree cleanup --pending" "${LOG}" || kept=no
    if [[ "${kept}" == "$3" && "$( ((status == 0)) && echo yes || echo no)" == "$3" ]]; then
        pass=$((pass + 1))
    else
        echo "FAIL: $1: exit ${status}, ${output}, $(tr '\n' ';' < "${LOG}")" >&2
        failures=$((failures + 1))
    fi
}
moved "the version announced is downloaded" 45.20261221 yes
moved "an older one is downloaded instead" 45.20261101 no
moved "a development build is downloaded instead" 45.20261221-dev.1a2b3c4 no

# bootc is asked once before the download, and once after it
(($(grep -cx "bootc status --json" "${LOG}") == 2)) \
    && pass=$((pass + 1)) || { echo "FAIL: bootc status asked $(grep -c "bootc status" "${LOG}") times" >&2; failures=$((failures + 1)); }

echo "check-update-versions.sh: ${pass} passed, ${failures} failed"
[[ "${failures}" == 0 ]]
