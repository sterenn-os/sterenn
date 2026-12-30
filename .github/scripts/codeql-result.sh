#!/usr/bin/bash
# Waits for CodeQL's result on a commit and fails if it found a problem, or
# if GitHub did not start the analysis. The result is a check that GitHub
# adds after the first language and updates after each other one, so it only
# counts once the analysis has finished. It is not a workflow run, so
# all-checks.sh does not see it.
#
# Usage: codeql-result.sh <commit>
# Needs GH_TOKEN (actions: read, checks: read) and GITHUB_REPOSITORY.
set -uo pipefail

sha="$1"
repo="repos/${GITHUB_REPOSITORY}"

# An analysis starts within seconds and takes about 15 minutes. Its result
# can come a little after its end. "neutral" means that GitHub lacks the
# result of a language.
missing=0
finished=0
result=""
for _ in $(seq 60); do
    if analysis="$(gh api "${repo}/actions/runs?head_sha=${sha}&event=dynamic&per_page=100" \
        --jq '[.workflow_runs[] | select(.path == "dynamic/github-code-scanning/codeql")]
            | max_by(.created_at) | .status // "missing"')" \
        && result="$(gh api "${repo}/commits/${sha}/check-runs?check_name=CodeQL" \
            --jq '.check_runs[] | select(.app.slug == "github-advanced-security")
                | "\(.conclusion // "no result") \(.html_url) \(.output.title // "")"')"; then
        case "${analysis}" in
            missing) missing=$((missing + 1)) ;;
            completed) finished=$((finished + 1)) ;;
        esac
        if (( missing >= 5 )); then
            echo "::error::GitHub did not start CodeQL on ${sha}. The next push to the branch starts it."
            exit 1
        fi
        if (( finished >= 1 )) && [[ "${result}" == success\ * ]]; then
            echo "CodeQL: ${result}"
            exit 0
        fi
        if (( finished >= 5 )) || { (( finished >= 1 )) && [[ "${result}" == failure\ * ]]; }; then
            echo "::error::CodeQL did not pass: ${result:-no result}"
            exit 1
        fi
    fi
    echo "Waiting for CodeQL"
    sleep 60
done
echo "::error::CodeQL did not finish on ${sha} within an hour"
exit 1
