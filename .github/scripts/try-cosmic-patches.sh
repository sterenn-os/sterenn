#!/usr/bin/bash
# Tries every change that Sterenn OS makes to COSMIC's programs on the main
# branch of their code. For check-cosmic-patches.yml.
#
# Usage: try-cosmic-patches.sh <report>
#   <report>: Markdown, what no longer applies, empty when all does
# Fails when some code could not be read.
set -euo pipefail
cd "$(dirname "$0")/../.."

REPORT="$1"
WORK="$(mktemp -d)"
trap 'rm -rf "${WORK}"' EXIT
: > "${REPORT}"
unread=0

# Usage: applies <patch> <code>. Else says which parts of which files do not
applies() {
    patch --directory="$2" --strip=1 --forward --fuzz=0 --dry-run < "$1" > "${WORK}/log" 2>&1 && return
    grep -E '^(checking|patching) file|FAILED|hunks? ignored|can.t find file' "${WORK}/log" \
        | grep -B1 -E 'FAILED|ignored|find file' | grep -v '^--$'
    return 1
}

# Usage: try_change <patch or patch.py> <code>
try_change() {
    local next="${1%.patch}.next.patch"
    case "$1" in
        *.py)
            PYTHONPATH=build_files python3 -B "$1" "$2" ;;
        */zbus.patch)
            if grep -qsx 'name = "zbus"' "$2/Cargo.lock" \
                && ! build_files/greeter/old-zbus.sh "$2/Cargo.lock" >/dev/null; then
                echo "(no longer needed there)"
            else
                applies "$1" "$2"
            fi ;;
        *)
            # (<name>.next.patch, when there is one: the same change, already
            # adapted to the next release)
            if [[ ! -f "${next}" ]]; then
                applies "$1" "$2"
            elif ! applies "$1" "$2" >/dev/null; then
                echo "(${next##*/})"
                applies "${next}" "$2"
            fi ;;
    esac
}

# Usage: check <program> <its change>
check() {
    local code="${WORK}/$1" commit said
    if [[ ! -d "${code}" ]] && ! .github/scripts/retry.sh \
        git clone --quiet --depth 1 "https://github.com/pop-os/$1.git" "${code}"; then
        unread=1
        return
    fi
    commit="$(git -C "${code}" rev-parse --short HEAD)"
    if said="$(try_change "$2" "${code}" 2>&1)"; then
        # (what it says on a line of its own: GitHub shows a warning only there)
        echo "$2 applies on pop-os/$1 at ${commit}${said:+$'\n'${said}}"
        return
    fi
    echo "$2 no longer applies on pop-os/$1 at ${commit}:"$'\n'"${said}"
    {
        echo "\`$2\` no longer applies on \`pop-os/$1\` at ${commit}:"
        echo
        echo '```text'
        echo "${said}"
        echo '```'
        echo
    } >> "${REPORT}"
}

check cosmic-greeter build_files/greeter/user-switch.patch
check cosmic-greeter build_files/greeter/zbus.patch
check cosmic-applets build_files/applets/power-switch-user.patch
check cosmic-osd build_files/osd/session-language.patch
check cosmic-comp build_files/compositor/patch.py
check cosmic-store build_files/store/patch.py
check cosmic-files build_files/filemanager/patch.py
exit "${unread}"
