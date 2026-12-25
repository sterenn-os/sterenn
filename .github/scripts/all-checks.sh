#!/usr/bin/bash
# Waits until every other workflow run of a commit has finished, then fails
# if one of them did not pass. Only the newest run of each workflow counts:
# a run canceled by a newer one, or started again, is not a failure. Runs
# that start in the same second (a push and an edit of the pull request)
# have no reliable order, so a canceled run counts only when every run of
# its workflow was canceled. The runs of a pull request opened with the
# workflow token do not count: GitHub holds them until a person approves
# them, and the workflow that opened it starts the checks it needs.
# The lint runs on every pull request: without it, the list is not complete.
#
# Usage: all-checks.sh <commit>
# Needs GH_TOKEN (actions: read), GITHUB_REPOSITORY and GITHUB_EVENT_NAME.
set -uo pipefail

sha="$1"
newest='[.workflow_runs[] | select(.path != ".github/workflows/all-checks.yml")
    | select((.conclusion == "action_required" and .actor.login == "github-actions[bot]") | not)]
  | group_by(.workflow_id)
  | map(max_by([.conclusion != "cancelled", .created_at, .id]))'

# The other runs of the same event start with this one. The pause lets the
# slowest of them appear before the first look
sleep 60

errors=0
settled=0
missing=0
while true; do
    if ! runs="$(gh api "repos/${GITHUB_REPOSITORY}/actions/runs?head_sha=${sha}&per_page=100" \
        --jq "${newest}" 2>/dev/null)"; then
        # GitHub's API can fail for a moment: give up only after 10 in a row
        errors=$((errors + 1))
        if (( errors >= 10 )); then
            echo "::error::Could not list the workflow runs of ${sha}"
            exit 1
        fi
        sleep 60
        continue
    fi
    errors=0

    if [[ "${GITHUB_EVENT_NAME:-}" == pull_request ]] \
        && ! jq -e 'any(.[]; .path == ".github/workflows/lint.yml")' <<< "${runs}" > /dev/null; then
        missing=$((missing + 1))
        if (( missing >= 30 )); then
            echo "::error::The lint did not start on ${sha}"
            exit 1
        fi
        settled=0
        echo "Waiting for the lint to start"
        sleep 60
        continue
    fi

    waiting="$(jq -r '.[] | select(.status != "completed") | .name' <<< "${runs}")"
    if [[ -z "${waiting}" ]]; then
        # Twice in a row, a minute apart: a workflow started late still counts
        settled=$((settled + 1))
        (( settled >= 2 )) && break
    else
        settled=0
        echo "Waiting for: $(paste -sd ',' <<< "${waiting}" | sed 's/,/, /g')"
    fi
    sleep 60
done

jq -r '.[] | "\(.conclusion)\t\(.name)\t\(.html_url)"' <<< "${runs}" | sort |
    while IFS=$'\t' read -r conclusion name url; do
        echo "${conclusion}: ${name} (${url})"
    done

failed="$(jq -r '.[] | select(.conclusion as $c
    | ["success", "skipped", "neutral"] | index($c) | not) | .name' <<< "${runs}")"
if [[ -n "${failed}" ]]; then
    while read -r name; do
        echo "::error::${name} did not pass"
    done <<< "${failed}"
    exit 1
fi
echo "Every workflow of ${sha} passed"
