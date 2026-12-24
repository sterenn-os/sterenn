#!/usr/bin/bash
# Tests of the versions sterenn-bootc refuses to install from a channel: a
# development build, or one far older than the version running. It runs from
# a copy whose paths point into a temporary folder, with bootc replaced by a
# stub: nothing here touches the machine. By lint.sh.
set -euo pipefail
cd "$(dirname "$0")/.."

T="$(mktemp -d)"
trap 'rm -rf "${T}"' EXIT
export LOG="${T}/log"
cat > "${T}/bootc" <<'STUB'
#!/usr/bin/bash
echo "bootc $*" >> "${LOG}"
case "$1" in
    status) printf '%s\n' "${BOOTC_STATUS}" ;;
    upgrade) printf '%s\n' "${BOOTC_SAYS}" ;;
esac
STUB
chmod +x "${T}/bootc"
sed -e "s|^BOOTC=/usr/bin/bootc$|BOOTC=${T}/bootc|" -e "s|=/var/lib/sterenn/|=${T}/lib/|" \
    -e "s|=/run/sterenn/|=${T}/run/|" system_files/usr/libexec/sterenn-bootc > "${T}/sterenn-bootc"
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
# download, with or without a version set aside by Go back
try() { # yes|no (installed), image, version found, version running
    local command status output held
    BOOTC_SAYS="Update available for: ostree-image-signed:docker://ghcr.io/$2"$'\n'"  Version: $3"$'\n'"  Digest: sha256:found"
    BOOTC_STATUS="$(jq -n --arg version "$4" '{status: {booted: {image: {imageDigest: "sha256:booted", version: $version}}}}')"
    export BOOTC_SAYS BOOTC_STATUS
    for held in "" "sha256:left 45.20261128"; do
        for command in "upgrade --check" "upgrade --quiet"; do
            rm -rf "${T}/run" "${LOG}"
            printf '%s' "${held}" > "${T}/lib/update-hold"
            status=0
            # shellcheck disable=SC2086 # two words
            output="$(bash "${T}/sterenn-bootc" ${command} 2>&1)" || status=$?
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

echo "check-update-versions.sh: ${pass} passed, ${failures} failed"
[[ "${failures}" == 0 ]]
