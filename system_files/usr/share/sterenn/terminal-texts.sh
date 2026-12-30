# shellcheck shell=bash
# For the programs that speak in a terminal, which source it. Their texts are
# in a folder of each, one file per language: en.txt, fr.txt, pt_BR.txt for a
# regional variant...

# Sets `file` to the one of the messages locale, as gettext reads it: same
# language and region (de_CH.UTF-8), else same language, else another region
# of that language. English when there is none
texts_file() { # folder
    local name candidate names locale="${LC_ALL:-${LC_MESSAGES:-${LANG:-C}}}"
    IFS=: read -r -a names <<< "${LANGUAGE:-${locale}}"
    # (in the C locale, LANGUAGE counts for nothing)
    [[ ! "${locale}" =~ ^(C|POSIX)([.@]|$) ]] || names=()
    for name in "${names[@]}"; do
        name="${name%%[.@]*}"
        [[ -n "${name}" ]] || continue
        [[ "${name}" != C && "${name}" != POSIX ]] || break
        for candidate in "$1/${name}.txt" "$1/${name%%_*}.txt" "$1/${name%%_*}"_*.txt; do
            if [[ -f "${candidate}" ]]; then
                file="${candidate}"
                return
            fi
        done
    done
    # (read by the program)
    # shellcheck disable=SC2034
    file="$1/en.txt"
}

# Whether an output is a terminal that shows colors
has_colors() { # file descriptor
    [[ -t "$1" && -z "${NO_COLOR:-}" && "${TERM:-dumb}" != dumb ]]
}
