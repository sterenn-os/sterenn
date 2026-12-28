# shellcheck shell=bash
# What each account may do, tried with real ones, and what a child's web
# filter really stops. For tests/vm-system-test.sh.

# Usage: accounts_add: Léa, a child with the web filter and the social
#   networks blocked, no time limit, and Sam, an adult without
#   administrator rights
accounts_add() {
    local rules='{"limit":{"enabled":false,"weekdays":120,"weekend":120},"bedtime":{"enabled":false,"start":1230,"end":420},"web_filter":true,"sites":{"blocked":["example.org"],"social":true}}'
    vm "printf '%s\n%s\n' ${DEMO_PASSWORD} '${rules}' | /usr/libexec/sterenn-parental-helper add-child lea Léa" \
        || fail "The child's account could not be made"
    vm "useradd -m -c Sam sam && echo sam:${DEMO_PASSWORD} | chpasswd" || fail "The adult's account could not be made"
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

part_run() {
    local plants
    accounts_add
    log "Sites, from the child's account and from the adult's"
    vm "python3 - lea sam" < "${SYSTEM}/filter.py" || problem "the web filter (above)"
    log "Rights of a parent, an adult and a child"
    # (the first start's own work ends first: it leaves files being written)
    wait_for 900 '[ "$(systemctl show -P ActiveState flatpak-preinstall.service)" != activating ]' \
        || warning "flatpak-preinstall.service still runs after 15 minutes"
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
}
