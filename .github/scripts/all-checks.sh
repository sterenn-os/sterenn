#!/usr/bin/bash
# Waits until every other workflow run of a commit has finished, and fails
# as soon as one did not pass. Only the newest run of each workflow counts: a
# run canceled by a newer one, or started again, is not a failure. Beside a
# newer one started by hand, the pull request's own counts too. Runs of the
# same second (a push and an edit of the pull request) have no order, so a
# canceled one counts only when every run of its workflow was canceled. The
# held runs of a pull request opened with the workflow token do not count: the
# workflow that opened it starts the checks it needs.
#
# Usage: all-checks.sh <commit>
# Needs GH_TOKEN (actions: read), GITHUB_REPOSITORY, GITHUB_EVENT_NAME, DRAFT
# (true for a draft), and on a pull request GITHUB_EVENT_PATH and RUNNER_TEMP.
set -uo pipefail

sha="$1"
# Each run with the name of its workflow's file (`name` can be its title). The
# runs of a draft that left the long tests out say so in their title
# (build.yml, test-update.yml). Once it is ready for review, they do not
# count: those that this starts are awaited
counted='[.[] | .file = (.path | split("/")[-1])
    | select(.file != "all-checks.yml")
    | select((.conclusion == "action_required" and .actor.login == "github-actions[bot]") | not)]
  | [(., map(select(.event == "pull_request"))) | group_by(.workflow_id)[]
    | max_by([.conclusion != "cancelled", .created_at, .id])]
  | unique
  | map(if env.DRAFT != "true" and ((.display_title // "") | startswith("Without the long tests: "))
        then .status = "awaited" | .conclusion = null else . end)'

# The runs that ended in another way than those given
ended_otherwise() {
    jq -r '.[] | select(.status == "completed" and (.conclusion | IN($ARGS.positional[]) | not)) | .file' \
        --args "$@" <<< "${runs}"
}

# The other runs of the same event start with this one. The pause lets the
# slowest of them appear before the first look
sleep 60

errors=0
settled=0
missing=0
screens=unknown
[[ "${GITHUB_EVENT_NAME:-}" == pull_request ]] || screens=none
while true; do
    if ! runs="$(gh api --paginate "repos/${GITHUB_REPOSITORY}/actions/runs?head_sha=${sha}&per_page=100" \
        --jq '.workflow_runs[]' 2>/dev/null | jq -s "${counted}")"; then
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

    # A run canceled may have a newer one that is not listed yet
    failed="$(ended_otherwise success skipped neutral cancelled action_required)"
    [[ -z "${failed}" ]] || break

    # The lint runs on every pull request: without it, the list is not complete
    absent="$(jq -r '.[] | select(.status == "awaited") | .file' <<< "${runs}")"
    if [[ "${GITHUB_EVENT_NAME:-}" == pull_request ]] \
        && ! jq -e 'any(.[]; .file == "lint.yml")' <<< "${runs}" > /dev/null; then
        absent="lint.yml ${absent}"
    fi
    if [[ -n "${absent}" ]]; then
        missing=$((missing + 1))
        if (( missing >= 30 )); then
            echo "::error::Did not start on ${sha}: ${absent//$'\n'/ }"
            exit 1
        fi
        settled=0
        echo "Waiting for the start of: ${absent//$'\n'/ }"
        sleep 60
        continue
    fi

    # The screens of our apps that change, as soon as the image build has
    # their list
    build="$(jq -r '.[] | select(.file == "build.yml" and .event == "pull_request") | .id' <<< "${runs}")"
    if [[ "${screens}" == unknown && -n "${build}" ]]; then
        status=0
        "$(dirname "$0")/changed-screens.sh" "${build}" || status=$?
        case "${status}" in
            0) screens=named ;;
            3) ;;  # No list yet
            *) exit 1 ;;
        esac
    fi

    waiting="$(jq -r '.[] | select(.status != "completed") | .file' <<< "${runs}")"
    if [[ -n "${waiting}" ]]; then
        settled=0
        echo "Waiting for: $(paste -sd ',' <<< "${waiting}" | sed 's/,/, /g')"
    else
        # Twice in a row, a minute apart: a workflow started late still counts
        settled=$((settled + 1))
        if (( settled >= 2 )); then
            failed="$(ended_otherwise success skipped neutral)"
            [[ -z "${failed}" && "${screens}" == unknown && -n "${build}" ]] || break
            if (( settled >= 5 )); then
                echo "::error::No list of changed screens in the image build ${build}: run it again"
                exit 1
            fi
        fi
    fi
    sleep 60
done

jq -r '.[] | "\(.conclusion // .status)\t\(.file)\t\(.html_url)"' <<< "${runs}" | sort |
    while IFS=$'\t' read -r conclusion name url; do
        echo "${conclusion}: ${name} (${url})"
    done

if [[ -n "${failed}" ]]; then
    while read -r name; do
        echo "::error::${name} did not pass"
    done <<< "${failed}"
    exit 1
fi
echo "Every workflow of ${sha} passed"
