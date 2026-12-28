#!/usr/bin/bash
# Every program that pkexec starts has the umask of the account that asks:
# each script sets its own first (sterenn-backup, compiled, does too:
# build_files/99-tests.sh). Run by tests/check-helpers.sh
set -euo pipefail
cd "$(dirname "$0")/../.."

failures=0
pass=0
for helper in $(sed -n 's/.*policykit\.exec\.path">\([^<]*\)<.*/\1/p' \
    system_files/usr/share/polkit-1/actions/*.policy | sort -u); do
    [[ -f "system_files${helper}" ]] || continue
    if [[ "$(grep -vE '^(#|$|set )' "system_files${helper}" | head -n 1)" == "umask 022" ]]; then
        pass=$((pass + 1))
    else
        echo "FAIL: ${helper} keeps the umask of the account that asks" >&2
        failures=$((failures + 1))
    fi
done
echo "umask: ${pass} checks passed, ${failures} failed"
((failures == 0 && pass > 0))
