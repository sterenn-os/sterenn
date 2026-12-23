#!/usr/bin/bash
# Checks sterenn-keyring-import with the image's own gnome-keyring and oo7,
# on a made-up account. Run by 99-tests.sh. Also runs on a computer with both:
#   build_files/keyring-import-test.sh system_files/usr/libexec/sterenn-keyring-import
set -euo pipefail

SCRIPT="$(realpath "${1:-/usr/libexec/sterenn-keyring-import}")"
# gnome-keyring does not start as a root without every capability, which is
# what a container build has: another account runs the test
if (( EUID == 0 )); then
    meet="/run/user/$(id -u nobody)"
    install -d -m 0755 /run/user
    install -d -m 0700 -o nobody -g "$(id -g nobody)" "${meet}"
    status=0
    runuser -u nobody -- "$0" "${SCRIPT}" || status=$?
    rm -rf "${meet}"
    exit "${status}"
fi
WORK="$(mktemp -d)"
# Where oo7-daemon and its sign-in helper meet, whatever XDG_RUNTIME_DIR says
MEET="/run/user/$(id -u)"
ended() {
    local status=$?
    (( status == 0 )) || tail -n 40 "${WORK}/stores.log" >&2 || true
    rm -rf "${WORK}"
    exit "${status}"
}
trap ended EXIT
install -d -m 0700 "${WORK}/run"
export HOME="${WORK}/home" XDG_RUNTIME_DIR="${WORK}/run" MEET WORK SCRIPT
unset XDG_DATA_HOME XDG_STATE_HOME DBUS_SESSION_BUS_ADDRESS
KEYRINGS="${HOME}/.local/share/keyrings"
DONE="${HOME}/.local/state/sterenn/keyring-imported"
mkdir -p "${HOME}"
# A copy without its file capability, which a container build may not grant
cp "$(command -v gnome-keyring-daemon)" "${WORK}/gnome-keyring-daemon"

cat >"${WORK}/notes.py" <<'PYTHON'
import sys
from importlib.machinery import SourceFileLoader
from importlib.util import module_from_spec, spec_from_loader

from gi.repository import Gio

loader = SourceFileLoader("keyring_import", sys.argv[1])
script = module_from_spec(spec_from_loader(loader.name, loader))
loader.exec_module(script)
store = script.Store(Gio.bus_get_sync(Gio.BusType.SESSION, None))
if sys.argv[2] == "add":
    store.add({"Label": sys.argv[4], "Attributes": {}, "value": sys.argv[3].encode(),
               "type": "text/plain"})
else:
    for note in sorted(store.items()[frozenset()], key=lambda item: item["Label"]):
        print(note["Label"], note["value"].decode())
PYTHON

fail() { echo "keyring-import-test: $*" >&2; exit 1; }

# One session of the account with that store, unlocked with that password
# (none: a sign-in without a password), then the commands
session() { # gnome-keyring|oo7 password commands
    STORE="$1" PASSWORD="$2" timeout 60 dbus-run-session -- bash -euo pipefail -c '
        case "${STORE}" in
        gnome-keyring)
            rm -rf "${XDG_RUNTIME_DIR}/keyring"
            store=("${WORK}/gnome-keyring-daemon" --foreground --components=secrets)
            [[ -z "${PASSWORD}" ]] || store+=(--unlock)
            # What pam_oo7 starts at a sign-in with a password
            if [[ -n "${PASSWORD}" ]]; then
                printf %s "${PASSWORD}" | /usr/libexec/oo7-daemon-login >/dev/null 2>&1 &
                until [[ -S "${MEET}/oo7-daemon-login.sock" ]]; do sleep 0.05; done
            fi
            ;;
        oo7) store=(/usr/libexec/oo7-daemon --login) ;;
        esac
        printf %s "${PASSWORD}" | "${store[@]}" >>"${WORK}/stores.log" 2>&1 &
        until gdbus call --session -d org.freedesktop.DBus -o /org/freedesktop/DBus \
            -m org.freedesktop.DBus.NameHasOwner org.freedesktop.secrets | grep -q true; do
            sleep 0.05
        done
        save() { # value label attributes...
            printf %s "$1" | secret-tool store --label="$2" "${@:3}"
        }
        # Items without attributes, as a password manager saves them
        store() { python3 -I "${WORK}/notes.py" "${SCRIPT}" "$@"; }
        note() { store add "$@"; }
        notes() { store list; }
        eval "$1"
        pkill -P $$ || true
        rm -f "${MEET}/oo7-daemon-login.sock"
    ' session "$3"
}
import() { # what it says, then more commands of that session
    session gnome-keyring "${PASSWORD-sesame}" "
        \"\${SCRIPT}\" >\"\${WORK}/said\" 2>&1 || { cat \"\${WORK}/said\"; exit 1; }; ${2:-}"
    cat "${WORK}/said" >>"${WORK}/all-said"
    grep -qF "$1" "${WORK}/said" || { cat "${WORK}/said"; fail "expected: $1"; }
}
has() { # value attributes...: in the session's keyring
    local value
    value="$(session gnome-keyring sesame "secret-tool lookup ${*:2} || true")"
    [[ "${value}" == "$1" ]] || fail "${*:2}: another value than expected"
}
source_hash() { cat "${KEYRINGS}"/v1/* | sha256sum; }

# An account of ours: no file where the script looks, whatever its apps save
session gnome-keyring sesame 'save ours-1 "Ours" app ours'
[[ ! -e "${KEYRINGS}/v1" ]] || fail "gnome-keyring wrote in oo7's folder"
"${SCRIPT}"
[[ ! -e "${DONE}" ]] || fail "nothing to copy, yet marked as done"
rm -rf "${KEYRINGS}"

# An account that comes from a system with oo7: a browser's key, passwords
# with and without a schema, an accent, and one saved again later here
session oo7 sesame '
    save key-1== "Chrome Safe Storage" application chrome \
        xdg:schema chrome_libsecret_os_crypt_password_v2
    save pass-1 "Mail" service mail user lea
    save "pâss-2 2" "Mail" service mail user tom
    save older-3 "Site" site example'
before="$(source_hash)"
sleep 1.1
session gnome-keyring sesame 'save newer-3 "Site" site example'

# A sign-in without a password: nothing is read, and it is not over
PASSWORD="" import "keyring is locked"
[[ ! -e "${DONE}" ]] || fail "marked as done with everything locked"

import "3 copied, 1 already there" 'ls -A "${XDG_RUNTIME_DIR}" >"${WORK}/left"'
if grep -q sterenn-keyring "${WORK}/left"; then fail "files left in ${XDG_RUNTIME_DIR}"; fi
[[ "$(source_hash)" == "${before}" ]] || fail "oo7's keyrings were changed"
has key-1== application chrome xdg:schema chrome_libsecret_os_crypt_password_v2
has pass-1 service mail user lea
has "pâss-2 2" service mail user tom
has newer-3 site example

# Once only: a password removed since does not come back
session gnome-keyring sesame 'secret-tool clear service mail user tom'
session gnome-keyring sesame '"${SCRIPT}" >"${WORK}/said" 2>&1'
[[ ! -s "${WORK}/said" ]] || fail "ran a second time"
has "" service mail user tom

# Back on the other system for a while, then here again: what was changed
# there follows, and what was changed here stays
sleep 1.1
session gnome-keyring sesame 'save here-4 "Mail" service mail user lea'
session oo7 sesame '
    [[ "$(secret-tool lookup service mail user lea)" == pass-1 ]]
    save there-5 "New" app new
    save there-3 "Site" site example'
import "3 copied, 2 already there"
has here-4 service mail user lea
has there-5 app new
has there-3 site example
has key-1== application chrome

# A password of the account that oo7 does not know (changed by an
# administrator): its keyring stays locked, and ours is not touched
session oo7 sesame 'save there-6 "Later" app later'
session gnome-keyring sesame 'cp -r "${HOME}/.local/share/keyrings/login.keyring" "${WORK}/login"'
rm "${KEYRINGS}/login.keyring"
PASSWORD=other import "oo7's login keyring is locked" 'save ours-7 "Ours" app ours'
rm "${KEYRINGS}/login.keyring"
mv "${WORK}/login" "${KEYRINGS}/login.keyring"

# An account whose keyring oo7 converted from gnome-keyring's, which it left
# in place: the older passwords in there do not win
rm -rf "${KEYRINGS}" "${DONE}"
session gnome-keyring sesame '
    save older-8 "Site" site converted
    save same-9 "Site" site same
    note note-12 Router'
# (what it converts is dated from that moment)
session oo7 sesame '
    sleep 1.1
    save newer-8 "Site" site converted
    note note-10 Bank
    save double-11 "Old name" app double'
[[ -e "${KEYRINGS}/login.keyring.migrated" ]] || fail "oo7 marks what it converted in another way"
sleep 1.1
session gnome-keyring sesame 'save double-13 "New name" app double'
import "3 copied, 3 already there" 'notes >"${WORK}/notes"'
has newer-8 site converted
has same-9 site same
# Two of the same name: the one saved last answers
has double-13 app double
[[ "$(cat "${WORK}/notes")" == $'Bank note-10\nRouter note-12' ]] || fail "a note without attributes was lost"

# Numbers only in the journal
if grep -E -i 'key-1|pass-1|pâss|newer|older|here-|there-|sesame|mail|chrome' "${WORK}/all-said"; then
    fail "a password or its name was printed"
fi
echo "keyring-import-test: ok"
