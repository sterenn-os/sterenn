#!/usr/bin/bash
# After stable went back to an older version: says so on the release of the
# version left, and opens the issue that holds the weekly promotion until a
# person closes it (or comments on it, if it is already open).
#
# Usage: recall.sh <version left> <stable's version now> <issue title>
# Needs: GH_TOKEN (contents and issues: write), GH_REPO.
set -euo pipefail
left="$1" now="$2" title="$3"
run_url="${GITHUB_SERVER_URL}/${GITHUB_REPOSITORY}/actions/runs/${GITHUB_RUN_ID}"

# (none: promoted and recalled the same day, its notes are already replaced)
release="$(gh release list --limit 20 --json tagName,name \
    | jq -r --arg name "(F${left}," '[.[] | select(.name | contains($name)).tagName][0] // empty')"
if [[ -n "${release}" ]]; then
    notes="$(mktemp)"
    {
        printf '> [!WARNING]\n> This version was recalled on %s. ' "$(date -u +%F)"
        printf 'Computers go back to F%s with their next automatic update.\n\n' "${now}"
        gh release view "${release}" --json body --jq .body
    } > "${notes}"
    gh release edit "${release}" --notes-file "${notes}"
fi

body="\`stable\` went back from ${left} to ${now}: ${run_url}

The weekly promotion waits while this issue is open: it would bring the same fault back. Close it once a build with the fix has been promoted by hand, or is 7 days old.

Until then:

- [ ] The live ISOs of ${now} are online. The website offers those of ${left} until the run of build-live-iso.yml that this recall started ends.
- [ ] No daily build without the fix is promoted by hand.

The steps are in docs/maintaining.md, \"Recall a stable\"."
number="$(gh api "repos/${GH_REPO}/issues?state=open&creator=github-actions%5Bbot%5D&per_page=100" \
    | jq -r --arg title "${title}" '[.[] | select(.title == $title).number][0] // empty')"
if [[ -n "${number}" ]]; then
    gh issue comment "${number}" --body "${body}"
else
    gh issue create --title "${title}" --body "${body}"
fi
