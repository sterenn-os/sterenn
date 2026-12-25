#!/usr/bin/bash
# After stable went back to an older version: opens the issue that holds the
# weekly promotion until a person closes it (or comments on it, if it is
# already open), then says so on the release of the version left. The issue
# first: without it, the weekly run would bring the same version back.
#
# Usage: recall.sh <version left> <stable's version now> <issue title>
# Needs: GH_TOKEN (contents and issues: write), GH_REPO.
set -euo pipefail
left="$1" now="$2" title="$3"
run_url="${GITHUB_SERVER_URL}/${GITHUB_REPOSITORY}/actions/runs/${GITHUB_RUN_ID}"
retry=.github/scripts/retry.sh

body="$(mktemp)"
cat > "${body}" <<END
\`stable\` went back from ${left} to ${now}: ${run_url}

The weekly promotion waits while this issue is open: it would bring the same fault back. Close it once a build with the fix has been promoted by hand, or is 7 days old.

Until then:

- [ ] The live ISOs of ${now} are online. The website offers those of ${left} until the run of build-live-iso.yml that this recall started ends.
- [ ] No daily build without the fix is promoted by hand.

The steps are in docs/maintaining.md, "Recall a stable".
END
issues=.github/actions/failure-issue/issue.sh
number="$("${retry}" "${issues}" number "${title}")"
if [[ -n "${number}" ]]; then
    "${retry}" gh issue comment "${number}" --body-file "${body}"
else
    "${retry}" "${issues}" open "${title}" "${body}"
fi

# (none: promoted and recalled the same day, its notes are already replaced)
releases="$("${retry}" gh release list --limit 20 --json tagName,name)"
release="$(jq -r --arg name "(F${left}," '[.[] | select(.name | contains($name)).tagName][0] // empty' <<< "${releases}")"
if [[ -n "${release}" ]]; then
    old="$("${retry}" gh release view "${release}" --json body --jq .body)"
    notes="$(mktemp)"
    {
        printf '> [!WARNING]\n> This version was recalled on %s. ' "$(date -u +%F)"
        printf 'Computers go back to F%s with their next automatic update.\n\n%s\n' "${now}" "${old}"
    } > "${notes}"
    "${retry}" gh release edit "${release}" --notes-file "${notes}"
fi
