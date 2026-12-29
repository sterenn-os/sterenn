#!/usr/bin/bash
# The parts of the system test (tests/system) that a run goes through, as a
# list in JSON. For test-system.yml.
#
# Usage: pick-parts.sh <words>           the parts asked for, all when empty
#        pick-parts.sh --week <date>     those of the week of that date
#        pick-parts.sh --changed <file>  those whose files are in a list
set -euo pipefail

mapfile -t all < <(basename -s .sh tests/system/*.sh)

# The files of a part: its script, and those named there or in these
files_of() {
    local named
    named="$(grep -ohE '\b[a-z_]+\.(py|toml)\b' "tests/system/$1.sh" || true)"
    printf 'tests/system/%s\n' "$1.sh"
    for name in ${named}; do
        for file in "tests/system/${name}" "tests/journeys/${name}"; do
            [[ -f "${file}" ]] || continue
            echo "${file}"
            { grep -ohE '\b[a-z_]+\.toml\b' "${file}" || true; } | sort -u | sed 's|^|tests/system/|'
        done
    done
}

parts=()
case "${1:-}" in
    --week)
        # Once a month is enough for the rules of Fedora's security guide
        for part in "${all[@]}"; do
            [[ "${part}" == hardening ]] && (( 10#$(date -d "$2" +%d) > 7 )) || parts+=("${part}")
        done
        ;;
    --changed)
        for part in "${all[@]}"; do
            ! grep -qxFf <(files_of "${part}") "$2" || parts+=("${part}")
        done
        # What they all go through, else the workflow alone: the shortest
        if grep -qxE 'tests/(system/windows\.py|vm-system-test\.sh)' "$2"; then
            parts=("${all[@]}")
        elif (( ${#parts[@]} == 0 )); then
            parts=(accounts)
        fi
        ;;
    *)
        read -ra parts <<< "${1:-${all[*]}}"
        for part in "${parts[@]}"; do
            [[ -f "tests/system/${part}.sh" ]] \
                || { echo "::error::tests/system has no part \"${part}\": ${all[*]}" >&2; exit 1; }
        done
        ;;
esac
jq -cn '$ARGS.positional' --args "${parts[@]}"
