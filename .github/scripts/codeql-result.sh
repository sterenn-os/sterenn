#!/usr/bin/bash
# Waits for CodeQL's result on a commit and fails if it found a problem, or
# if GitHub did not start the analysis. The result is a check that GitHub
# adds once the analysis is read. It is not a workflow run, so all-checks.sh
# does not see it.
#
# Usage: codeql-result.sh <commit>
# Needs GH_TOKEN (actions: read, checks: read) and GITHUB_REPOSITORY.
set -uo pipefail

sha="$1"
repo="repos/${GITHUB_REPOSITORY}"

# An analysis starts within seconds and takes a few minutes
answers=0
for _ in $(seq 60); do
    if result="$(gh api "${repo}/commits/${sha}/check-runs?check_name=CodeQL" \
        --jq '.check_runs[] | select(.app.slug == "github-advanced-security")
            | "\(.conclusion // "") \(.html_url) \(.output.title // "")"')" \
        && started="$(gh api "${repo}/actions/runs?head_sha=${sha}&per_page=100" \
            --jq '[.workflow_runs[] | select(.path == "dynamic/github-code-scanning/codeql")] | length')"; then
        answers=$((answers + 1))
        case "${result}" in
            success\ * | neutral\ *)
                echo "CodeQL: ${result}"
                exit 0 ;;
            [a-z]*)
                echo "::error::CodeQL did not pass: ${result}"
                exit 1 ;;
        esac
        if (( started == 0 && answers >= 5 )); then
            echo "::error::GitHub did not start CodeQL on ${sha}. The next push to the branch starts it."
            exit 1
        fi
    fi
    echo "Waiting for CodeQL"
    sleep 60
done
echo "::error::No CodeQL result on ${sha} after an hour"
exit 1
