#!/usr/bin/bash
# Starts a workflow on a branch, waits for its result and prints the run's
# number. A branch pushed with the workflow token starts no workflow by
# itself, and the runs of its pull request wait for a person's approval. The
# rule on main lets a commit in only once "All checks" (all-checks.yml) passed
# on it: that run sets the commit status the rule counts.
#
# Usage: run-workflow.sh <workflow's file> <branch> <commit>
# Needs GH_TOKEN (actions: write) and GH_REPO.
set -euo pipefail

workflow="$1"
branch="$2"
sha="$3"
since="$(date -u -d '-1 min' +%FT%TZ)"
"$(dirname "$0")/retry.sh" gh workflow run "${workflow}" --ref "${branch}" >&2

run=""
for _ in $(seq 60); do
    sleep 10
    run="$(gh run list --workflow "${workflow}" --branch "${branch}" \
        --event workflow_dispatch --commit "${sha}" --limit 1 \
        --json databaseId,createdAt \
        --jq "map(select(.createdAt >= \"${since}\")) | .[0].databaseId // empty")" || true
    [[ -n "${run}" ]] && break
done
if [[ -z "${run}" ]]; then
    echo "::error::${workflow} did not start on ${branch}" >&2
    exit 1
fi
address="${GITHUB_SERVER_URL:-https://github.com}/${GH_REPO}/actions/runs/${run}"
echo "${workflow}: ${address}" >&2

# As long as the job that waits may last. A failed look is tried again
while true; do
    sleep 30
    state="$(gh run view "${run}" --json status,conclusion \
        --jq '.status + " " + .conclusion' 2>/dev/null)" || continue
    case "${state}" in
        "completed success")
            echo "${run}"
            exit 0 ;;
        completed*)
            echo "::error::${workflow} did not pass on ${branch}: ${state#completed } (${address})" >&2
            exit 1 ;;
    esac
done
