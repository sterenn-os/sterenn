#!/usr/bin/bash
# Starts "All checks" (all-checks.yml) on a branch and waits for its result.
# A branch pushed with the workflow token starts no workflow by itself, the
# runs of its pull request wait for a person's approval, and the rule on main
# lets a commit in only once that check passed on it (the run sets the commit
# status the rule counts).
#
# Usage: all-checks-run.sh <branch> <commit>
# Needs GH_TOKEN (actions: write) and GH_REPO.
set -euo pipefail

branch="$1"
sha="$2"
since="$(date -u -d '-1 min' +%FT%TZ)"
"$(dirname "$0")/retry.sh" gh workflow run all-checks.yml --ref "${branch}"

run=""
for _ in $(seq 60); do
    sleep 10
    run="$(gh run list --workflow all-checks.yml --branch "${branch}" \
        --event workflow_dispatch --commit "${sha}" --limit 1 \
        --json databaseId,createdAt \
        --jq "map(select(.createdAt >= \"${since}\")) | .[0].databaseId // empty")" || true
    [[ -n "${run}" ]] && break
done
if [[ -z "${run}" ]]; then
    echo "::error::All checks did not start on ${branch}" >&2
    exit 1
fi
echo "All checks: ${GITHUB_SERVER_URL:-https://github.com}/${GH_REPO}/actions/runs/${run}" >&2

# Up to 6 hours, as the check's own time limit; a failed look is tried again
for _ in $(seq 720); do
    sleep 30
    state="$(gh run view "${run}" --json status,conclusion \
        --jq '.status + " " + .conclusion' 2>/dev/null)" || continue
    case "${state}" in
        "completed success") exit 0 ;;
        completed*)
            echo "::error::All checks did not pass on ${branch}: ${state#completed }" >&2
            exit 1 ;;
    esac
done
echo "::error::All checks did not finish on ${branch}" >&2
exit 1
