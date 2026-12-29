#!/usr/bin/bash
# Checks the values typed by hand in the form of a workflow ("Run workflow"),
# before a step uses them: each must look like what it stands for. An empty
# one passes, as the workflows give it a meaning. tests/check-release-steps.py
# makes sure that no workflow leaves one out.
#
# Usage: check-inputs.sh VARIABLE=form... (the variable holds the value)
# Forms: tag (of an image or a release), branch, run (its number), languages
#        (a list in JSON), words (small letters, separated by spaces), text
#        (Markdown)
set -euo pipefail
# Letters without accents, whatever the language
export LC_ALL=C

looks_like() {
    local form="$1" value="$2" language='"[a-z]{2}(_[A-Z]{2})?"'
    case "${form}" in
        tag) [[ "${value}" =~ ^[A-Za-z0-9_][A-Za-z0-9._-]{0,127}$ ]] ;;
        branch) [[ "${value}" =~ ^[A-Za-z0-9_][A-Za-z0-9._/-]{0,199}$ ]] && git check-ref-format "refs/heads/${value}" ;;
        run) [[ "${value}" =~ ^[1-9][0-9]{0,18}$ ]] ;;
        words) [[ "${value}" =~ ^[a-z-]+(\ [a-z-]+)*$ ]] ;;
        languages) [[ "${value}" =~ ^\[${language}(,\ ?${language})*\]$ ]] ;;
        # The release notes find their own parts by HTML comments
        text) value="${value//[$'\t\r\n']/}"; [[ "${value}" != *[[:cntrl:]]* && "${value}" != *'<!--'* ]] ;;
        *) echo "::error::check-inputs.sh knows no form \"${form}\""; exit 1 ;;
    esac
}

status=0
for each in "$@"; do
    name="${each%%=*}" form="${each#*=}"
    value="${!name?}"
    if [[ -n "${value}" ]] && ! looks_like "${form}" "${value}"; then
        # Quoted, on one line: the runner reads commands in what is printed
        printf '::error::%s does not have the form "%s": %.200q\n' "${name}" "${form}" "${value}"
        status=1
    fi
done
exit "${status}"
