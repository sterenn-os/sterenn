#!/usr/bin/bash
# Checks that the session's service copies the passwords of an account that
# comes from a system where oo7 keeps them (docs/architecture.md, "Saved
# passwords"), with SELinux and the unit's sandbox, which
# build_files/keyring-import-test.sh does not have. Run in the test virtual
# machine, as the test user in its session (vm-lib.sh, saved_passwords_checks):
#   bash -s -- <the account's password> < tests/vm-saved-passwords-checks.sh
set -euo pipefail

password="$1"
unit=sterenn-keyring-import.service
keyrings="${HOME}/.local/share/keyrings"
work="$(mktemp -d)"
[[ ! -e "${keyrings}/v1" ]] || { echo "oo7 has keyrings in this account already"; exit 1; }
trap 'rm -rf "${work}" "${keyrings}/v1" "${keyrings}/login.keyring.migrated" \
    "${HOME}/.local/state/sterenn/keyring-imported"' EXIT

# A password saved with oo7, on a bus of its own
# shellcheck disable=SC2016 # for the shell of that bus
XDG_DATA_HOME="${work}" timeout 60 dbus-run-session -- bash -euo pipefail -c '
    printf %s "$1" | /usr/libexec/oo7-daemon --login >/dev/null 2>&1 &
    gdbus wait --session --timeout 20 org.freedesktop.secrets
    printf %s copied | secret-tool store --label="Boot test" sterenn-test keyring
    pkill -P $$' keyring "${password}" </dev/null
mkdir -p "${keyrings}"
mv "${work}/keyrings/v1" "${keyrings}/"

# What pam_oo7 starts at sign-in, over by now
rm -f "${XDG_RUNTIME_DIR}/oo7-daemon-login.sock"
printf %s "${password}" | /usr/libexec/oo7-daemon-login >/dev/null 2>&1 &
for _ in {1..50}; do
    [[ ! -S "${XDG_RUNTIME_DIR}/oo7-daemon-login.sock" ]] || break
    sleep 0.1
done

if ! systemctl --user start "${unit}"; then
    journalctl --user -b --no-pager -n 20 -u "${unit}"
    exit 1
fi
found="$(timeout 20 secret-tool lookup sterenn-test keyring </dev/null || true)"
if [[ "${found}" != copied ]]; then
    echo "the session's keyring does not have the password"
    journalctl --user -b --no-pager -n 20 -u "${unit}"
    exit 1
fi
secret-tool clear sterenn-test keyring </dev/null
