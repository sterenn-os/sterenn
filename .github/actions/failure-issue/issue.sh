#!/usr/bin/bash
# The issues the workflows keep open, one per title. Only those they opened
# themselves count: anyone can open an issue with the same title. A new one
# is assigned to the maintainers, so that GitHub tells them.
#
# Usage: issue.sh number <title>        its number, nothing when none is open
#        issue.sh body <title>          its text
#        issue.sh open <title> <file>   a new one, with the text of the file
# Environment: GH_TOKEN (issues: write to open one), GITHUB_REPOSITORY.
set -euo pipefail

# As in GOVERNANCE.md
MAINTAINERS="Njal57"

find_issue() { # <title> <field>
    gh api "repos/${GITHUB_REPOSITORY}/issues?state=open&creator=github-actions%5Bbot%5D&per_page=100" \
        | jq -r --arg title "$1" "[.[] | select(.title == \$title).$2][0] // empty"
}

case "${1:-} $#" in
    "number 2") find_issue "$2" number ;;
    "body 2") find_issue "$2" body ;;
    "open 3")
        create=(gh issue create --repo "${GITHUB_REPOSITORY}" --title "$2" --body "$(< "$3")")
        # Without them when one cannot be assigned any more
        "${create[@]}" --assignee "${MAINTAINERS}" || "${create[@]}"
        ;;
    *)
        echo "Usage: ${0##*/} number <title> | body <title> | open <title> <file>" >&2
        exit 2
        ;;
esac
