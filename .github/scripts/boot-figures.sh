#!/usr/bin/env bash
# The boot figures of the last builds of main, from the notices of their boot
# tests: a step from one build to the next shows here. A virtual machine on
# a shared computer: only a change that lasts means something.
#
# Usage: boot-figures.sh [<how many builds, 20 without>]
# Needs: gh, signed in. GH_REPO names another repository than Sterenn OS's.
set -euo pipefail

repo="${GH_REPO:-sterenn-os/sterenn}"
count="${1:-20}"
row='%-17s %-8s %-8s %8s %9s %11s %10s %8s\n'
# shellcheck disable=SC2059 # the same columns for every line
printf "${row}" "built (UTC)" commit image "login s" "memory MB" "download MB" "system MB" "var MB"
gh api "repos/${repo}/actions/workflows/build.yml/runs?branch=main&status=success&per_page=${count}" \
    --jq '.workflow_runs[] | [.id, .created_at[:16], .head_sha[:7]] | @tsv' \
    | while IFS=$'\t' read -r run built commit; do
        gh api "repos/${repo}/actions/runs/${run}/jobs?per_page=100" \
            --jq '.jobs[] | select(.name | test("^Image.*/ Build and push$")) | select(.conclusion == "success")
                  | [.id, (if .name | contains("nvidia") then "nvidia" else "standard" end)] | @tsv' \
            | while IFS=$'\t' read -r job image; do
                notices="$(gh api "repos/${repo}/check-runs/${job}/annotations?per_page=100" --jq '.[].message')"
                figure() { sed -nE "s/$1/\\1/p" <<< "${notices}" | head -n 1; }
                # shellcheck disable=SC2059
                printf "${row}" "${built/T/ }" "${commit}" "${image}" \
                    "$(figure '^Boot: .*login screen started at ([0-9.]+) s.*')" \
                    "$(figure '^Boot: .*login screen: ([0-9]+) MB used.*')" \
                    "$(figure '^First boot: ([0-9]+) MB downloaded.*')" \
                    "$(figure '^First boot: .*system ([0-9]+) MB.*')" \
                    "$(figure '^First boot: .*\/var ([0-9]+) MB.*')"
            done
    done
