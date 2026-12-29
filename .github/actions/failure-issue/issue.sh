#!/usr/bin/bash
# The issues the workflows keep open, one per title. Only those they opened
# themselves count: anyone can open an issue with the same title. They are
# assigned to the maintainers, so that GitHub tells them.
#
# Usage: issue.sh number <title>        its number, nothing when none is open
#        issue.sh body <title>          its text
#        issue.sh since <title>         when it was opened
#        issue.sh open <title> <file>   a new one, with the text of the file
#        issue.sh say <title> <file> [<file of a new one>]
#                                       a comment on it, or a new one
# Environment: GH_TOKEN (issues: write to open one), GITHUB_REPOSITORY.
set -euo pipefail

# As in GOVERNANCE.md
MAINTAINERS="Njal57"

find_issue() { # <title> <what to show of it>
    gh api "repos/${GITHUB_REPOSITORY}/issues?state=open&creator=github-actions%5Bbot%5D&per_page=100" \
        | jq -r --arg title "$1" "[.[] | select(.title == \$title) | $2][0] // empty"
}

open_issue() { # <title> <file>
    local create=(gh issue create --repo "${GITHUB_REPOSITORY}" --title "$1" --body "$(< "$2")")
    # Without them when one cannot be assigned any more
    "${create[@]}" --assignee "${MAINTAINERS}" || "${create[@]}"
}

say() { # <title> <file> <file of a new one>
    local found number people
    # (on its own: it stops here when GitHub does not answer)
    found="$(find_issue "$1" '"\(.number) \(.assignees | length)"')"
    read -r number people <<< "${found}" || true
    if [[ -z "${number}" ]]; then
        open_issue "$1" "$3"
        return
    fi
    gh issue comment "${number}" --repo "${GITHUB_REPOSITORY}" --body-file "$2"
    # Assigned to nobody (removed, or not possible when it was opened)
    [[ "${people}" != 0 ]] || gh issue edit "${number}" --repo "${GITHUB_REPOSITORY}" --add-assignee "${MAINTAINERS}" || true
}

case "${1:-} $#" in
    "number 2") find_issue "$2" .number ;;
    "body 2") find_issue "$2" .body ;;
    "since 2") find_issue "$2" .created_at ;;
    "open 3") open_issue "$2" "$3" ;;
    "say 3" | "say 4") say "$2" "$3" "${4:-$3}" ;;
    *)
        echo "Usage: ${0##*/} number|body|since <title> | open <title> <file> | say <title> <file> [<file>]" >&2
        exit 2
        ;;
esac
