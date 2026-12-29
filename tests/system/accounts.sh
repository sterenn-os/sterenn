# shellcheck shell=bash
# What each account may do, tried with real ones, and what a child's web
# filter really stops. For tests/vm-system-test.sh.

# Usage: accounts_add: Léa, a child with the web filter and the social
#   networks blocked, no time limit, Sam, an adult without administrator
#   rights, and Tom, a child whose family board is off
accounts_add() {
    local times='"limit":{"enabled":false,"weekdays":120,"weekend":120},"bedtime":{"enabled":false,"start":1230,"end":420}'
    local rules="{${times},\"web_filter\":true,\"sites\":{\"blocked\":[\"example.org\"],\"social\":true}}"
    vm "printf '%s\n%s\n' ${DEMO_PASSWORD} '${rules}' | /usr/libexec/sterenn-parental-helper add-child lea Léa" \
        || fail "The child's account could not be made"
    vm "useradd -m -c Sam sam && echo sam:${DEMO_PASSWORD} | chpasswd" || fail "The adult's account could not be made"
    rules="{${times},\"web_filter\":false,\"board\":false}"
    vm "printf '%s\n%s\n' ${DEMO_PASSWORD} '${rules}' | /usr/libexec/sterenn-parental-helper add-child tom Tom" \
        || fail "The second child's account could not be made"
    wait_for 60 "test -e /var/lib/sterenn/board-off/tom.\$(id -u tom)" || problem "Tom's family board is not off"
    wait_for 60 "systemctl is-active sterenn-family-dns@\$(id -u lea).service" \
        || problem "the child's web filter did not start"
}

# Usage: rights_compare <file>: what the accounts of the machine may do,
#   against tests/system/rights.toml
rights_compare() {
    vm "python3 - collect parent=${DEMO_USER}=8 adult=sam=9 child=lea=10" < "${SYSTEM}/rights.py" > "${OUT}/$1" \
        || { problem "the rights could not be read"; return 1; }
    python3 -I "${SYSTEM}/rights.py" compare "${OUT}/$1"
}

# Usage: account_goes: the files of a deleted account and what its programs
#   wrote in its journal, the next account does not read, with the same number.
#   The others' journals and the system's stay
account_goes() {
    local uid read
    # Whether an account finds those words in the journals it may read
    reads() { vm "runuser -u $1 -- journalctl --quiet --no-pager --output=cat | grep -qxF '$2'"; }
    vm "useradd -m -c Zoe zoe" || fail "The account to delete could not be made"
    uid="$(vm 'id -u zoe')"
    vm "runuser -u zoe -- sh -c 'echo secret > ~/letter.txt && chmod 644 ~/letter.txt'" \
        || problem "an account could not write in its home folder"
    vm "runuser -u zoe -- logger 'a line of Zoe' && runuser -u sam -- logger 'a line of Sam' && journalctl --sync"
    reads zoe 'a line of Zoe' || problem "an account does not read its own journal"
    # As the settings do: the home folder stays (false)
    vm "busctl call org.freedesktop.Accounts /org/freedesktop/Accounts org.freedesktop.Accounts \
            DeleteUser xb ${uid} false" || problem "the account could not be deleted"
    wait_for 60 "! journalctl --quiet --no-pager --output=cat _UID=${uid} | grep -q ." \
        || problem "the journal of a deleted account is still there"
    wait_for 60 "[ \"\$(stat -c %U:%a /var/home/zoe)\" = root:700 ]" \
        || problem "the home folder of a deleted account is not root's alone"
    vm "useradd -m -u ${uid} -c Max max" || fail "The next account could not be made"
    # (made once what the number left is removed)
    wait_for 60 "test -d /var/lib/sterenn/board/max" || problem "the next account has no family board"
    vm "test -s /var/home/zoe/letter.txt && ! runuser -u max -- cat /var/home/zoe/letter.txt" \
        || problem "the next account reads the files of the deleted one, or they are gone"
    vm "runuser -u max -- logger 'a line of Max' && journalctl --sync"
    reads max 'a line of Max' || problem "the next account does not read its own journal"
    read="$(vm "runuser -u max -- journalctl --quiet --no-pager --output=cat | grep -c Zoe")" || true
    [[ "${read}" == 0 ]] || problem "the next account reads ${read:-?} lines of the deleted one"
    reads sam 'a line of Sam' || problem "another account's journal went with the deleted one's"
    vm "journalctl --quiet --no-pager --boot _PID=1 --lines=1 --grep='Reached target' | grep -q ." \
        || problem "the system's journal went with the deleted account's"
}

part_run() {
    local plants
    accounts_add
    log "Sites, from the child's account and from the adult's"
    vm "python3 - lea sam" < "${SYSTEM}/filter.py" || problem "the web filter (above)"
    log "Rights of a parent, an adult and a child"
    # (the first start's own work ends first: it leaves files being written)
    first_apps_installed
    session_open "${DEMO_USER}" 8
    session_open sam 9
    session_open lea 10
    rights_compare rights.json || problem "an account may do something new, or no longer (above)"
    # The same once five doors are opened: the test has to see each
    vm 'bash -s' <<'PLANTS' || fail "The faults could not be planted"
set -e
echo 'polkit.addRule(function (action, subject) {
    return action.id === "org.freedesktop.timedate1.set-time" && subject.user === "lea" ? "yes" : null;
});' \
    > /etc/polkit-1/rules.d/00-planted.rules
touch /etc/planted && chmod 666 /etc/planted
install -m 4755 /usr/bin/id /var/lib/planted
chmod 755 /home/demo
# (usermod only changes the groups of /etc/group)
getent group video >> /etc/group
usermod -aG video lea
sleep 3
PLANTS
    plants="$(rights_compare rights-planted.json)" || true
    for plant in timedate1.set-time /etc/planted /var/lib/planted /home/demo "'video'"; do
        grep -qF -- "${plant}" <<< "${plants}" || problem "the test does not see a planted fault: ${plant}"
    done
    log "What a deleted account leaves"
    account_goes
}
