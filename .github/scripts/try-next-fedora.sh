#!/usr/bin/bash
# Builds the image on the next Fedora release and starts it in a virtual
# machine, and writes what does not work yet. Nothing is published or cached.
# For check-next-fedora.yml.
#
# Usage: try-next-fedora.sh <Fedora release> <report>
#   <report>: Markdown, empty when all works
# Needs: just, podman and sudo, and what tests/vm-boot-test.sh needs. It
# changes the Containerfile of the checkout.
set -uo pipefail

RELEASE="$1"
REPORT="$2"
WORK="$(mktemp -d -p "${RUNNER_TEMP:-/var/tmp}")"
IMAGE=localhost/sterenn:next
# As root for the image: `bootc install` reads root's storage
AS_ROOT=(sudo env -u XDG_RUNTIME_DIR -u DBUS_SESSION_BUS_ADDRESS "PATH=${PATH}" GIT_OPTIONAL_LOCKS=0)
# (git refuses, as root, a checkout owned by another user)
sudo git config --system --add safe.directory "${PWD}"
: > "${REPORT}"

# Usage: tried <what> <command>...
#   Its whole output in the log, its errors in the report when it fails
tried() {
    local what="$1" log="${WORK}/log"
    echo "::group::${what}"
    "${@:2}" 2>&1 | tee "${log}"
    local result=${PIPESTATUS[0]}
    echo "::endgroup::"
    (( result != 0 )) || { echo "${what}: works"; return 0; }
    echo "::warning::${what}: does not work"
    {
        echo "**${what}**"
        echo
        echo '```text'
        { grep -aiE '(^|[^a-z])(error|failed|fatal|not found|no match|FAIL)([^a-z]|$)' "${log}" || tail -n 15 "${log}"; } \
            | grep -vE '^\+' | cut -c 1-300 | tail -n 15
        echo '```'
        echo
    } >> "${REPORT}"
    return 1
}

sed -i -E -e "s/^(ARG BASE_TAG=\")[0-9]+\"/\1${RELEASE}\"/" \
    -e "s/^(ARG BASE_IMAGE=\"[^:]+:)[0-9]+\"/\1${RELEASE}\"/" Containerfile
[[ "$(just fedora-version)" == "${RELEASE}" ]] || { echo "::error::The Containerfile has no release to change"; exit 1; }

# (the builds take them all the same)
tried "The signatures of the base image" "${AS_ROOT[@]}" just verify-base
tried "The signatures of the image that compiles" just verify-base helpers

stages=1
for stage in $(just helper-stages); do
    tried "Building ${stage} (Containerfile.helpers)" env VERIFY_BASE=false \
        just build-helpers "${WORK}/helpers" "${stage}" || stages=0
    podman system prune --all --force >/dev/null 2>&1
done

# Without one of them there is no image to try
if (( stages )); then
    if tried "Building the image" "${AS_ROOT[@]}" HELPERS_DIR="${WORK}/helpers" PACKAGE_DRIFT=warn just build sterenn next; then
        tried "Starting it, up to a session" env BOOT_TEST=short tests/vm-boot-test.sh "${IMAGE}" "${WORK}/boot"
    fi
fi
exit 0
