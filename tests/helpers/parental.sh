#!/usr/bin/bash
# Checks of sterenn-parental-helper and of sterenn-login-pictures, which it
# starts (tests/check-helpers.sh)
# shellcheck source=tests/helpers/common.sh
source "$(dirname "$0")/common.sh"

# Anything else is refused before any change
refused sterenn-parental-helper
refused sterenn-parental-helper set
refused sterenn-parental-helper set Bob
refused sterenn-parental-helper set ../root
refused sterenn-parental-helper set "bob;id"
refused sterenn-parental-helper add-child bob
refused sterenn-parental-helper remove
refused sterenn-parental-helper remove Bob
refused sterenn-parental-helper remove ../bob
refused sterenn-parental-helper remove bob now
refused sterenn-parental-helper install-apps
refused sterenn-parental-helper install-apps org.evil.App
refused sterenn-parental-helper install-apps edu.mit.Scratch "edu.mit.Scratch;id"
refused sterenn-parental-helper install-apps edu.mit.Scratch --user
refused sterenn-parental-helper install-apps "edu.mit.Scratch com.tux4kids.tuxmath"
refused sterenn-parental-helper set-code 1234
refused sterenn-parental-helper remove-code now
refused sterenn-parental-helper read bob
refused sterenn-parental-helper answer bob site scratch.mit.edu
refused sterenn-parental-helper answer bob site scratch.mit.edu maybe
refused sterenn-parental-helper answer bob web scratch.mit.edu today
refused sterenn-parental-helper answer bob site "a b.org" today
refused sterenn-parental-helper answer bob site "x.org;id" today
refused sterenn-parental-helper answer bob app ../x today
refused sterenn-parental-helper answer bob app -x today
refused sterenn-parental-helper answer Bob site scratch.mit.edu today
refused sterenn-parental-helper answer bob site scratch.mit.edu today here
refused sterenn-parental-helper answer bob time 30 always
refused sterenn-parental-helper answer bob time 30-early today
refused sterenn-parental-helper answer bob time "30;id" today
refused sterenn-parental-helper allow bob time 30
refused sterenn-parental-helper allow bob site "x.org;id"
refused sterenn-parental-helper link now
refused sterenn-parental-helper unlink
refused sterenn-parental-helper unlink ../../etc
refused sterenn-parental-helper unlink 0123456789ABCDEF
refused sterenn-parental-helper answer-remote 0123456789abcdef 1111222233334444 bob time 30 always
refused sterenn-parental-helper answer-remote 0123456789abcdef 1111222233334444 bob site x.org maybe
refused sterenn-parental-helper answer-remote 0123456789abcdef ../x bob site x.org today
refused sterenn-parental-helper answer-remote ../x 1111222233334444 bob site x.org today
refused sterenn-parental-helper answer-remote 0123456789abcdef 1111222233334444 Bob site x.org today
refused sterenn-parental-helper answer-remote-undo x
refused sterenn-parental-helper add-child Lea "Léa"
refused sterenn-parental-helper allow Bob site x.org
run sterenn-parental-helper --help
{ [[ "${status}" == 0 && ! -s "${LOG}" ]] && says "Usage: sterenn-parental-helper set <user>" \
    && says "or its rules is removed again"; } && ok || fail "--help: ${status}, ${output}"

export UID_bob=1001 UID_admin=1000 GROUPS_admin=wheel UID_daemon=2
rules='{"limit":{"enabled":true,"weekdays":5000,"weekend":-3.5},"bedtime":{"enabled":false,"start":1260,"end":420},"web_filter":true,"apps":{"enabled":true,"allowed":["org.mozilla.firefox","a;b","../x",3,"org.mozilla.firefox"]},"sites":{"blocked":["roblox.com","Bad.com","a.com --server=1.2.3.4","x","-a.com",3],"exceptions":["vikidia.org","a b.com"],"allowed":["lumni.fr"],"social":true},"family_folder":false,"extra":"x"}'
printf '%s\n' "${rules}" > "${T}/input"
# (the first rules of all, from an account that lets nobody read what it writes)
umask 077
INPUT="${T}/input" run sterenn-parental-helper set bob
umask 022
want='{"limit":{"enabled":true,"weekdays":1440,"weekend":0,"days":[1440,1440,1440,1440,1440,0,0],"warn_only":false},"bedtime":{"enabled":false,"start":1260,"start_weekend":1260,"end":420},"web_filter":true,"apps":{"enabled":true,"allowed":["org.mozilla.firefox"]},"sites":{"blocked":["roblox.com"],"exceptions":["vikidia.org"],"allowed":["lumni.fr"],"social":true,"only_allowed":false},"family_folder":false,"phone":true,"board":true,"videos":false,"torrents":false,"browser_vpns":false,"school":{"enabled":false,"apps":["edu.mit.Scratch","org.kde.gcompris","org.libreoffice.LibreOffice"],"sites":[]}}'
{ [[ "${status}" == 0 && "$(cat "${T}/rules/bob.json")" == "${want}" ]] \
    && logged "groupadd -f sterenn-children" && logged "usermod -aG sterenn-children bob" && logged "systemctl start sterenn-parental-controls.service" \
    && ! grep -q "^held" "${LOG}"; } \
    && ok || fail "set bob: ${output} $(cat "${T}/rules/bob.json" 2>/dev/null)"
# Readable by the parents and by bob only
{ [[ "$(stat -c %a "${T}/rules/bob.json" "${T}/rules")" == $'640\n755' ]] && logged "chown root:wheel ${T}/rules/bob.json.tmp" \
    && logged "setfacl -m u:bob:r ${T}/rules/bob.json.tmp"; } && ok || fail "rights of bob's rules: $(cat "${LOG}")"
[[ "$(grep '^sync ' "${LOG}")" == "sync ${T}/rules/bob.json.tmp"$'\n'"sync ${T}/rules/bob.json" ]] \
    && ok || fail "bob's rules, not written to the disk: $(cat "${LOG}")"
# In place already: said in the journal, not as a failure
FAILING="sync-name" INPUT="${T}/input" run sterenn-parental-helper set bob
{ [[ "${status}" == 0 ]] && grep -q "^logger .*bob's rules are set" "${LOG}" \
    && logged "systemctl start sterenn-parental-controls.service"; } \
    && ok || fail "bob's rules in place, the disk not sure: ${output} $(cat "${LOG}")"
# Without ACLs: still closed to the others, read through bob's own group,
# and said in the journal
FAILING="setfacl" INPUT="${T}/input" run sterenn-parental-helper set bob
{ [[ "${status}" == 0 && "$(stat -c %a "${T}/rules/bob.json")" == 640 ]] \
    && logged "chgrp bob ${T}/rules/bob.json.tmp" \
    && grep -q "^logger .*No ACL on bob's rules" "${LOG}"; } && ok || fail "rules without ACLs: ${output} $(cat "${LOG}")"
FAILING="setfacl chgrp logger" INPUT="${T}/input" run sterenn-parental-helper set bob
{ [[ "${status}" == 0 ]] && logged "systemctl start sterenn-parental-controls.service"; } \
    && ok || fail "rules without ACLs, group or journal: ${output} $(cat "${LOG}")"
# What an older version did not write yet: each value as it was then
printf '%s\n' '{"limit":{"enabled":false,"weekdays":60,"weekend":90},"bedtime":{"enabled":false,"start":1200,"end":0},"web_filter":false}' > "${T}/input"
INPUT="${T}/input" run sterenn-parental-helper set bob
old='{"limit":{"enabled":false,"weekdays":60,"weekend":90,"days":[60,60,60,60,60,90,90],"warn_only":false},"bedtime":{"enabled":false,"start":1200,"start_weekend":1200,"end":0},"web_filter":false,"apps":{"enabled":false,"allowed":[]},"sites":{"blocked":[],"exceptions":[],"allowed":[],"social":false,"only_allowed":false},"family_folder":true,"phone":true,"board":true,"videos":false,"torrents":false,"browser_vpns":false,"school":{"enabled":false,"apps":["edu.mit.Scratch","org.kde.gcompris","org.libreoffice.LibreOffice"],"sites":[]}}'
{ [[ "${status}" == 0 && "$(cat "${T}/rules/bob.json")" == "${old}" ]]; } \
    && ok || fail "set bob with older rules: ${output} $(cat "${T}/rules/bob.json" 2>/dev/null)"
# A site's name: 253 characters at most
label="$(printf 'a%.0s' {1..63})"
long="${label}.${label}.${label}.${label:2}"
jq -c --arg long "${long}" '.sites.allowed = [$long, "b\($long)"]' "${T}/input" > "${T}/long"
INPUT="${T}/long" run sterenn-parental-helper set bob
{ [[ "${status}" == 0 && ${#long} == 253 ]] \
    && jq -e --arg long "${long}" '.sites.allowed == [$long]' "${T}/rules/bob.json" >/dev/null; } \
    && ok || fail "set bob with a long site: ${output} $(cat "${T}/rules/bob.json")"
# A damaged file is kept beside, when it can be, not one that is well or empty
{ [[ ! -e "${T}/rules/bob.damaged" ]]; } && ok || fail "rules that were well kept as damaged"
: > "${T}/rules/bob.json"
INPUT="${T}/input" run sterenn-parental-helper set bob
{ [[ "${status}" == 0 && -s "${T}/rules/bob.json" && ! -e "${T}/rules/bob.damaged" ]]; } && ok || fail "an empty file kept: ${output}"
for damaged in '{"limit":{"enabled"' '{"limit":{"enabled":true},"bedtime":{"enabled":"x"}}'; do
    echo "${damaged}" > "${T}/rules/bob.json"
    INPUT="${T}/input" run sterenn-parental-helper set bob
    { [[ "${status}" == 0 && "$(cat "${T}/rules/bob.damaged")" == "${damaged}" ]] \
        && [[ "$(cat "${T}/rules/bob.json")" == "${old}" ]]; } && ok || fail "damaged rules not kept: ${output}"
done
rm "${T}/rules/bob.damaged"
mkdir -p "${T}/rules/bob.damaged/bob.json"
echo damaged > "${T}/rules/bob.json"
INPUT="${T}/input" run sterenn-parental-helper set bob
{ [[ "${status}" == 0 && "$(cat "${T}/rules/bob.json")" == "${old}" ]]; } \
    && ok || fail "damaged rules with no room beside: ${output}"
rm -r "${T}/rules/bob.damaged"
# The first account of the computer can be a child's
UID_ana=1000 INPUT="${T}/input" run sterenn-parental-helper set ana
{ [[ "${status}" == 0 && -e "${T}/rules/ana.json" ]]; } && ok || fail "rules for the first account: ${output}"
rm "${T}/rules/ana.json"
# Homebrew is that account's then: once the rules apply, it is closed to the
# others
stub chown '[[ "$*" != *linuxbrew || " ${FAILING:-} " != *" homebrew "* ]]'
mkdir "${T}/linuxbrew" "${T}/sudoers.d"
printf 'Defaults env_reset\nDefaults\tsecure_path = /usr/bin:%s/bin:%s/sbin:/opt/bin\n' \
    "${T}/linuxbrew/.linuxbrew" "${T}/linuxbrew/.linuxbrew" > "${T}/sudoers"
homebrew() { # owner of its folder
    OWNER="$1" INPUT="${T}/input" run sterenn-parental-helper set bob
    [[ "${status}" == 0 && "${output}" == "${old}" ]]
}
{ homebrew 1001 && [[ "$(grep -vE "^(id|stat) " "${LOG}" | tail -n 3)" == "systemctl start sterenn-parental-controls.service
chown root: ${T}/linuxbrew
setfacl --set u::rwx,u:bob:rx,g::---,o::--- ${T}/linuxbrew" ]] \
    && logged "stat -c %u ${T}/linuxbrew ${T}/linuxbrew/.linuxbrew" \
    && [[ "$(/usr/bin/stat -c %a "${T}/sudoers.d/sterenn-homebrew")" == 440 \
        && "$(< "${T}/sudoers.d/sterenn-homebrew")" == $'Defaults\tsecure_path = /usr/bin:/opt/bin' ]] \
    && rm "${T}/sudoers.d/sterenn-homebrew"; } \
    && ok || fail "Homebrew of a child: ${output} $(cat "${LOG}")"
{ homebrew 1000 && ! grep -qE "^(chown|setfacl) .*linuxbrew|^logger" "${LOG}" \
    && [[ ! -e "${T}/sudoers.d/sterenn-homebrew" ]]; } \
    && ok || fail "Homebrew of another account: ${output} $(cat "${LOG}")"
# Said in the journal when it cannot be
{ FAILING=homebrew homebrew 1001 && ! grep -q "^setfacl.*linuxbrew" "${LOG}" \
    && grep -q "^logger .*Homebrew belongs to bob: could not close it" "${LOG}"; } \
    && ok || fail "Homebrew, not closed: ${output} $(cat "${LOG}")"
# One limit a day and a later bedtime on Friday and Saturday
printf '%s\n' '{"limit":{"enabled":true,"weekdays":60,"weekend":60,"days":[60,90,120,60,60,2000,-1]},"bedtime":{"enabled":true,"start":1230,"start_weekend":1290,"end":420},"web_filter":false}' > "${T}/input"
INPUT="${T}/input" run sterenn-parental-helper set bob
{ [[ "${status}" == 0 ]] && jq -e '.limit.days == [60,90,120,60,60,1440,0] and .bedtime.start_weekend == 1290' "${T}/rules/bob.json" >/dev/null; } \
    && ok || fail "set bob with days: ${output} $(cat "${T}/rules/bob.json" 2>/dev/null)"
# The applications and sites for school, checked as the others
printf '%s\n' '{"limit":{"enabled":true,"weekdays":60,"weekend":60},"bedtime":{"enabled":false,"start":0,"end":0},"web_filter":false,"school":{"enabled":true,"apps":["org.kde.gcompris","a;b"],"sites":["vikidia.org","x y"]}}' > "${T}/input"
INPUT="${T}/input" run sterenn-parental-helper set bob
{ [[ "${status}" == 0 ]] && jq -e '.school == {"enabled":true,"apps":["org.kde.gcompris"],"sites":["vikidia.org"]}' "${T}/rules/bob.json" >/dev/null; } \
    && ok || fail "set bob with school: ${output} $(cat "${T}/rules/bob.json" 2>/dev/null)"
# A phone, the family board, the videos of web pages, torrents and the
# browsers' VPNs, as a parent set them. The last three must be true or false
printf '%s\n' '{"limit":{"enabled":false,"weekdays":60,"weekend":60},"bedtime":{"enabled":false,"start":0,"end":0},"web_filter":true,"phone":false,"board":false,"videos":true,"torrents":true,"browser_vpns":true}' > "${T}/input"
INPUT="${T}/input" run sterenn-parental-helper set bob
{ [[ "${status}" == 0 ]] && jq -e '.phone == false and .board == false and .videos == true and .torrents == true and .browser_vpns == true' "${T}/rules/bob.json" >/dev/null; } \
    && ok || fail "set bob with a phone, the board, videos, torrents and VPNs: ${output} $(cat "${T}/rules/bob.json" 2>/dev/null)"
for wrong in videos torrents browser_vpns; do
    printf '%s\n' '{"limit":{"enabled":false,"weekdays":60,"weekend":60},"bedtime":{"enabled":false,"start":0,"end":0},"web_filter":true,"'"${wrong}"'":1}' > "${T}/input"
    INPUT="${T}/input" run sterenn-parental-helper set bob
    { [[ "${status}" != 0 ]] && jq -e --arg rule "${wrong}" '.[$rule] == true' "${T}/rules/bob.json" >/dev/null; } \
        && ok || fail "set bob with ${wrong} not true or false: ${output}"
done
printf '%s\n' '{"limit":{"enabled":false,"weekdays":60,"weekend":60},"bedtime":{"enabled":false,"start":0,"end":0},"web_filter":true,"videos":"yes"}' > "${T}/input"
INPUT="${T}/input" run sterenn-parental-helper set bob
{ [[ "${status}" != 0 ]] && jq -e '.videos == true' "${T}/rules/bob.json" >/dev/null; } \
    && ok || fail "set bob with videos not true or false: ${output}"
# A newer version's true or false values stay for when it comes back. Other
# unknown values do not
printf '%s\n' '{"limit":{"enabled":false,"weekdays":60,"weekend":60},"bedtime":{"enabled":false,"start":0,"end":0},"web_filter":true,"later":false,"Bad-Key":true,"note":"x","count":3}' > "${T}/input"
INPUT="${T}/input" run sterenn-parental-helper set bob
{ [[ "${status}" == 0 ]] && jq -e '.later == false and .phone == true and (has("Bad-Key") or has("note") or has("count") | not)' "${T}/rules/bob.json" >/dev/null; } \
    && ok || fail "set bob with a newer version's values: ${output} $(cat "${T}/rules/bob.json" 2>/dev/null)"
# More than 500 sites: refused, not cut
cp "${T}/rules/bob.json" "${T}/bob.before"
jq -c '.sites.blocked = [range(501) | "s\(.).example"]' "${T}/bob.before" > "${T}/input"
INPUT="${T}/input" run sterenn-parental-helper set bob
{ [[ "${status}" == 1 ]] && says "more than 500 sites" && cmp -s "${T}/rules/bob.json" "${T}/bob.before"; } \
    && ok || fail "set bob with 501 sites: ${output}"
# Rules changed since the window read them: what this parent changed, and all
# that the other one did. Each change: jq filters for the rules on the disk
# now, for the window's, and what must be true of those written and printed
changed() { # <on the disk> <in the window> <what is written>
    jq -c '.sites = {"allowed":["a.example","b.example"]} | .limit.enabled = true' "${T}/bob.before" > "${T}/base"
    jq -c "$1" "${T}/base" > "${T}/rules/bob.json"
    { jq -c "$2" "${T}/base"; cat "${T}/base"; } > "${T}/input"
    INPUT="${T}/input" run sterenn-parental-helper set bob
    { [[ "${status}" == 0 && "${output}" == "$(cat "${T}/rules/bob.json")" ]] \
        && jq -e "$3" "${T}/rules/bob.json" >/dev/null; } \
        && ok || fail "set bob ($2) after another change ($1): ${output}"
}
changed '.sites.allowed += ["c.example"]' '.videos = false' \
    '.sites.allowed == ["a.example","b.example","c.example"] and .videos == false'
changed '.sites.allowed += ["c.example"]' '.sites.allowed = ["b.example","d.example"]' \
    '.sites.allowed == ["b.example","c.example","d.example"]'
changed '.sites.allowed = ["b.example"]' '.sites.allowed = []' '.sites.allowed == []'
changed '.sites.allowed += ["c.example"]' '.sites.allowed = []' '.sites.allowed == ["c.example"]'
changed '.web_filter = false | .bedtime.enabled = true' '.phone = false' \
    '.web_filter == false and .bedtime.enabled and .phone == false'
changed '.limit.days = [10,60,60,60,60,60,60]' '.limit.days = [60,60,60,60,60,60,90]' \
    '.limit.days == [10,60,60,60,60,60,90]'
# (what happens once the time is up is one choice)
changed '.limit.warn_only = true' '.school.enabled = true' '.school.enabled and (.limit.warn_only | not)'
changed '.limit.warn_only = true' '.phone = false' '.limit.warn_only and .phone == false'
# (the same one changed by both: the last parent's)
changed '.bedtime.end = 400' '.bedtime.end = 440' '.bedtime.end == 440'
changed '.later = true' '.phone = false' '.later == true and .phone == false'
changed '"damaged"' '.phone = false' '.phone == false and .sites.allowed == ["a.example","b.example"]'
rm -f "${T}/rules/bob.damaged"
# (both full: one more than the filter takes)
cp "${T}/bob.before" "${T}/rules/bob.json"
{ jq -c '.sites.blocked = ["mine.example"]' "${T}/bob.before"; cat "${T}/bob.before"; } > "${T}/input"
jq -c '.sites.blocked = [range(500) | "s\(.).example"]' "${T}/bob.before" > "${T}/rules/bob.json"
INPUT="${T}/input" run sterenn-parental-helper set bob
{ [[ "${status}" == 1 ]] && says "more than 500 sites" && jq -e '.sites.blocked | length == 500' "${T}/rules/bob.json" >/dev/null; } \
    && ok || fail "set bob, 501 sites together: ${output}"
# (made a child by another parent meanwhile: with that parent's rules)
cp "${T}/bob.before" "${T}/rules/bob.json"
{ jq -c '.phone = false' "${T}/bob.before"; echo null; } > "${T}/input"
INPUT="${T}/input" run sterenn-parental-helper set bob
{ [[ "${status}" == 0 && "${output}" == "$(cat "${T}/rules/bob.json")" ]] \
    && jq -e '.phone' "${T}/rules/bob.json" >/dev/null; } \
    && ok || fail "set bob, a child since: ${output}"
for found in none "" '"damaged"'; do
    rm -f "${T}/rules/bob.json"
    [[ "${found}" == none ]] || echo "${found}" > "${T}/rules/bob.json"
    INPUT="${T}/input" run sterenn-parental-helper set bob
    { [[ "${status}" == 0 ]] && jq -e '.phone == false' "${T}/rules/bob.json" >/dev/null; } \
        && ok || fail "set bob, not a child yet, rules on the disk: ${found}: ${output}"
done
rm -f "${T}/rules/bob.damaged"
# (no longer a child meanwhile: it does not become one again)
rm "${T}/rules/bob.json"
cat "${T}/bob.before" "${T}/bob.before" > "${T}/input"
INPUT="${T}/input" run sterenn-parental-helper set bob
{ [[ "${status}" == 1 && "${output}" == "bob has no rules." && ! -e "${T}/rules/bob.json" ]]; } \
    && ok || fail "set bob, no longer a child: ${output}"
cp "${T}/bob.before" "${T}/rules/bob.json"
# (rules read before that are not rules: nothing changes)
{ jq -c '.phone = false' "${T}/bob.before"; echo '{"limit":3}'; } > "${T}/input"
INPUT="${T}/input" run sterenn-parental-helper set bob
{ [[ "${status}" == 1 ]] && cmp -s "${T}/rules/bob.json" "${T}/bob.before"; } \
    && ok || fail "set bob from bad rules: ${output}"
# Only a warning once the time is up
printf '%s\n' '{"limit":{"enabled":true,"weekdays":60,"weekend":60,"warn_only":true},"bedtime":{"enabled":false,"start":0,"end":0},"web_filter":false}' > "${T}/input"
INPUT="${T}/input" run sterenn-parental-helper set bob
{ [[ "${status}" == 0 ]] && jq -e '.limit.warn_only == true' "${T}/rules/bob.json" >/dev/null; } \
    && ok || fail "set bob with only a warning: ${output} $(cat "${T}/rules/bob.json" 2>/dev/null)"
for user in admin daemon nobody; do
    INPUT="${T}/input" run sterenn-parental-helper set "${user}"
    { [[ "${status}" == 1 && ! -e "${T}/rules/${user}.json" ]] && ! grep -q usermod "${LOG}"; } \
        && ok || fail "rules for ${user}: ${output}"
done
for bad in '{"limit":{"enabled":"yes","weekdays":60,"weekend":60}}' \
    '{"limit":{"enabled":true,"weekdays":60,"weekend":60,"days":[60,60]},"bedtime":{"enabled":false,"start":0,"end":0},"web_filter":true}' \
    '{"limit":{"enabled":true,"weekdays":60,"weekend":60},"bedtime":{"enabled":false,"start":0,"end":0},"web_filter":true,"sites":{"only_allowed":"yes"}}' \
    '{"limit":{"enabled":true,"weekdays":60,"weekend":60},"bedtime":{"enabled":false,"start":0,"end":0},"web_filter":true,"school":{"enabled":1}}' \
    '{"limit":{"enabled":true,"weekdays":60,"weekend":60,"warn_only":"yes"},"bedtime":{"enabled":false,"start":0,"end":0},"web_filter":true}' \
    'not json' ''; do
    printf '%s\n' "${bad}" > "${T}/input"
    cp "${T}/rules/bob.json" "${T}/bob.before"
    INPUT="${T}/input" run sterenn-parental-helper set bob
    { [[ "${status}" == 1 ]] && cmp -s "${T}/rules/bob.json" "${T}/bob.before"; } \
        && ok || fail "rules '${bad}' taken: ${output}"
done
printf 'secret\n%s\n' "${rules}" > "${T}/input"
for args in "léa|Léa|/etc/shadow" "lea|Léa|/usr/share/pixmaps/faces/../../../etc/shadow.png" \
    "lea|Léa:0:0|" "lea||" "bob|Bob|"; do
    IFS='|' read -r user name picture <<<"${args}"
    INPUT="${T}/input" run sterenn-parental-helper add-child "${user}" "${name}" ${picture:+"${picture}"}
    { [[ "${status}" != 0 ]] && ! grep -q useradd "${LOG}"; } && ok || fail "add-child ${args}: ${output}"
done
printf '\n%s\n' "${rules}" > "${T}/input"
INPUT="${T}/input" run sterenn-parental-helper add-child lea Léa
{ [[ "${status}" == 1 ]] && ! grep -q useradd "${LOG}"; } && ok || fail "add-child without a password: ${output}"
: > "${T}/input"
INPUT="${T}/input" run sterenn-parental-helper add-child lea Léa
{ [[ "${status}" == 1 && "${output}" == "No password given." ]] && ! grep -q useradd "${LOG}"; } \
    && ok || fail "add-child without an input: ${output}"
# A name of 64 characters at most, on one line, a picture that exists
printf 'secret\n%s' "${rules}" > "${T}/input"
long="$(printf 'e%.0s' {1..64})"
for name in "${long}e" "Léa, the first" $'Léa\nMartin'; do
    INPUT="${T}/input" run sterenn-parental-helper add-child lea "${name}"
    { [[ "${status}" == 1 && "${output}" == "Name not allowed: ${name}" && ! -s "${LOG}" ]]; } \
        && ok || fail "add-child ${name}: ${output}"
done
INPUT="${T}/input" run sterenn-parental-helper add-child lea Léa "${T}/faces/none.png"
{ [[ "${status}" == 1 && "${output}" == "Picture not allowed: ${T}/faces/none.png" && ! -s "${LOG}" ]]; } \
    && ok || fail "add-child with a picture that is not there: ${output}"
INPUT="${T}/input" run sterenn-parental-helper add-child lea "${long}"
{ [[ "${status}" == 0 && "${output}" == "Account lea created." ]] \
    && logged "useradd --create-home --comment ${long} lea"; } && ok || fail "add-child with a long name: ${output}"
rm "${T}/created" "${T}/rules/lea.json"
# Rules that are not understood: no account is made
printf 'secret\n%s\n' '{"limit":{"enabled":"yes"}}' > "${T}/input"
INPUT="${T}/input" run sterenn-parental-helper add-child lea Léa
{ [[ "${status}" == 1 ]] && ! grep -q useradd "${LOG}"; } && ok || fail "add-child with bad rules: ${output}"
# A password that is refused, or rules that cannot be applied: the account is
# removed again, with its rules, so that trying again works
printf 'secret\n%s\n' "${rules}" > "${T}/input"
for failing in chpasswd systemctl; do
    rm -f "${T}/created"
    FAILING="${failing}" INPUT="${T}/input" run sterenn-parental-helper add-child lea Léa
    { [[ "${status}" != 0 ]] && logged "useradd --create-home --comment Léa lea" \
        && logged "userdel --remove lea" && [[ ! -e "${T}/rules/lea.json" ]] \
        && grep -q "The account lea was not created" <<<"${output}"; } \
        && ok || fail "add-child with a failing ${failing}: ${output} ($(tr '\n' ';' < "${LOG}"))"
done
rm -f "${T}/created"
FAILING="systemctl userdel" INPUT="${T}/input" run sterenn-parental-helper add-child lea Léa
{ [[ "${status}" != 0 && ! -e "${T}/rules/lea.json" ]] \
    && says "The account lea is incomplete and could not be removed."; } && ok || fail "add-child not undone: ${output}"
# (new accounts made administrators: rules would not hold)
rm -f "${T}/created"
GROUPS_lea=wheel INPUT="${T}/input" run sterenn-parental-helper add-child lea Léa
{ [[ "${status}" == 1 && ! -e "${T}/rules/lea.json" ]] && says "lea is an administrator" \
    && logged "userdel --remove lea"; } && ok || fail "add-child as an administrator: ${output}"
# All goes well: the account, its password, its rules, its picture, which
# is where the app reads it once the helper ends
rm -f "${T}/created"
INPUT="${T}/input" run sterenn-parental-helper add-child lea Léa "${T}/faces/rocket.png"
{ [[ "${status}" == 0 && "$(cat "${T}/rules/lea.json")" == "${want}" ]] \
    && logged "useradd --create-home --comment Léa lea" && logged "chpasswd " \
    && logged "usermod -aG sterenn-children lea" && ! grep -q userdel "${LOG}" \
    && [[ "${output}" == "Account lea created." ]] \
    && cmp "${T}/faces/rocket.png" "${T}/icons/lea"; } \
    && ok || fail "add-child lea: ${output} ($(tr '\n' ';' < "${LOG}"))"
# No password before the rules are on the disk
[[ "$(grep -oE '^(sync|chpasswd) ' "${LOG}" | uniq | xargs)" == "sync chpasswd" ]] \
    && ok || fail "add-child lea, in this order: $(tr '\n' ';' < "${LOG}")"
# Nothing of an older account with this name, its new rules after that
[[ "$(grep -oE '^(useradd|sterenn-parental-daemon forget lea|sync) ?' "${LOG}" | uniq | xargs)" \
    == "useradd sterenn-parental-daemon forget lea sync" ]] \
    && ok || fail "add-child lea, after an older one: $(tr '\n' ';' < "${LOG}")"
# What an older one left cannot be erased: in the journal, and the account is made
rm -rf "${T}/created" "${T}/rules/lea.json"
FAILING=forget INPUT="${T}/input" run sterenn-parental-helper add-child lea Léa
{ [[ "${status}" == 0 && -e "${T}/rules/lea.json" ]] \
    && logged "logger -t sterenn-parental-helper -p warning -- lea may have the time used of an older account"; } \
    && ok || fail "add-child with a failing forget: ${output}"
# Without a picture, or with one that cannot be copied: the account is made
# all the same, and the login screen's copy comes later
rm -rf "${T}/created" "${T}/rules/lea.json" "${T}/icons" "${T}/accounts/lea"
INPUT="${T}/input" run sterenn-parental-helper add-child lea Léa
{ [[ "${status}" == 0 && -e "${T}/rules/lea.json" && ! -e "${T}/icons/lea" ]] \
    && ! grep -q "SetIconFile\|userdel" "${LOG}"; } \
    && ok || fail "add-child without a picture: ${output} ($(tr '\n' ';' < "${LOG}"))"
rm -f "${T}/created" "${T}/rules/lea.json"
echo "not a folder" > "${T}/icons"
INPUT="${T}/input" run sterenn-parental-helper add-child lea Léa "${T}/faces/rocket.png"
{ [[ "${status}" == 0 && -e "${T}/rules/lea.json" ]] && grep -q " SetIconFile s ${T}/faces/rocket.png$" "${LOG}" \
    && ! grep -q userdel "${LOG}" && grep -q "Account lea created" <<<"${output}"; } \
    && ok || fail "add-child with a picture not copied: ${output} ($(tr '\n' ';' < "${LOG}"))"
rm -f "${T}/icons"
for failing in accounts picture; do
    rm -f "${T}/created" "${T}/rules/lea.json"
    FAILING="${failing}" INPUT="${T}/input" run sterenn-parental-helper add-child lea Léa "${T}/faces/rocket.png"
    { [[ "${status}" == 0 && "${output}" == $'The picture of lea could not be set.\nAccount lea created.' ]]; } \
        && ok || fail "add-child, failing ${failing}: ${output}"
done
rm -f "${T}/created" "${T}/rules/lea.json"
# The login screen's pictures, one run at a time, under a lock for root alone.
# On a full disk, the picture there stays. The next accounts get theirs
echo "Icon=${T}/faces/rocket.png" | tee "${T}/accounts/ana" > "${T}/accounts/tom"
run sterenn-login-pictures
{ [[ "${status}" == 0 && "${output}" == "ana: rocket.png"* ]] && cmp "${T}/faces/rocket.png" "${T}/icons/tom" \
    && [[ "$(/usr/bin/stat -c %a "${T}/pictures.lock")" == 600 ]]; } && ok || fail "login-pictures: ${output}"
echo "a planet" > "${T}/faces/rocket.png"
FULL=1 run sterenn-login-pictures
{ [[ "${status}" == 1 && "$(cat "${T}/icons/ana" "${T}/icons/tom")" == $'a rocket\na rocket' ]] \
    && [[ -z "$(find "${T}/icons" -name '.*.new')" ]] \
    && grep -q "^tom: could not copy rocket.png$" <<<"${output}"; } && ok || fail "login-pictures, full disk: ${output}"
exec {held}>"${T}/pictures.lock"
flock "${held}"
run sterenn-login-pictures
exec {held}>&-
{ [[ "${status}" == 0 && "$(cat "${T}/icons/ana" "${T}/icons/tom")" == $'a planet\na planet' ]] \
    && says "Another copy of the pictures has not ended" \
    && [[ -z "$(find "${T}/icons" -name '.*.new')" ]]; } && ok || fail "login-pictures, another one runs: ${output}"
rm -rf "${T}/icons" "${T}/accounts"/*
# Only the system's own pictures, by whatever way they are named: not a file
# that a link or ".." leads to, nor one that is gone, nor a person's own. The
# next accounts get theirs, and a link in place of a picture is not followed
echo "a secret" > "${T}/secret"
ln -s "${T}/secret" "${T}/faces/away.png"
ln -s rocket.png "${T}/faces/linked.png"
mkdir "${T}/accounts/a-folder" "${T}/faces/a-folder" "${T}/icons"
ln -s "${T}/secret" "${T}/icons/zoe"
for icon in "b ${T}/faces/away.png" "c ${T}/faces/../secret" "d ${T}/faces/gone.png" "e ${T}/faces/a-folder" \
    "f ${T}/secret" "zoe ${T}/faces/linked.png"; do
    printf '[User]\nIcon=%s\n' "${icon#* }" > "${T}/accounts/${icon%% *}"
done
run sterenn-login-pictures
{ [[ "${status}" == 0 && "${output}" == "zoe: rocket.png" && "$(ls -A "${T}/icons")" == zoe && ! -L "${T}/icons/zoe" ]] \
    && cmp "${T}/faces/rocket.png" "${T}/icons/zoe" && [[ "$(cat "${T}/secret")" == "a secret" ]] \
    && [[ "$(/usr/bin/stat -c %a "${T}/icons/zoe")" == 644 ]]; } && ok || fail "login-pictures, not its own: ${output}"
run sterenn-login-pictures
[[ "${status}" == 0 && -z "${output}" ]] && ok || fail "login-pictures, nothing to do: ${output}"
rm -rf "${T}/icons" "${T}/accounts"/* "${T}/secret" "${T}/faces"/{away.png,linked.png,a-folder}
# No account chose one yet
mv "${T}/accounts" "${T}/accounts.kept"
run sterenn-login-pictures
{ [[ "${status}" == 0 && -z "${output}" && ! -e "${T}/icons" ]]; } && ok || fail "login-pictures, no account: ${output}"
mv "${T}/accounts.kept" "${T}/accounts"
# No longer a child: nothing is kept about the account, which leaves the
# children's group. An account without rules, or rules that could not be
# erased: nothing else is changed.
run sterenn-parental-helper remove lea
{ [[ "${status}" == 1 ]] && ! grep -q . "${LOG}"; } && ok || fail "remove without rules: ${output}"
FAILING=forget run sterenn-parental-helper remove bob
{ [[ "${status}" != 0 && -e "${T}/rules/bob.json" ]] && ! grep -q gpasswd "${LOG}"; } \
    && ok || fail "remove with a failing forget: ${output}"
GROUPS_bob=sterenn-children run sterenn-parental-helper remove bob
{ [[ "${status}" == 0 && ! -e "${T}/rules/bob.json" ]] && logged "sterenn-parental-daemon forget bob" \
    && logged "gpasswd -d bob sterenn-children"; } \
    && ok || fail "remove bob: ${output} ($(tr '\n' ';' < "${LOG}"))"
# Its Homebrew is open to all again. Said in the journal when it cannot be
printf '%s\n' "${want}" | tee "${T}/rules/bob.json" > "${T}/rules/ana.json"
chmod 0700 "${T}/linuxbrew"
: > "${T}/sudoers.d/sterenn-homebrew"
OWNER=1001 run sterenn-parental-helper remove bob
{ [[ "${status}" == 0 && "$(/usr/bin/stat -c %a "${T}/linuxbrew")" == 755 ]] && logged "setfacl -b ${T}/linuxbrew" \
    && logged "chown bob: ${T}/linuxbrew" && [[ ! -e "${T}/sudoers.d/sterenn-homebrew" ]] \
    && ! grep -q "^logger" "${LOG}"; } \
    && ok || fail "remove, with Homebrew: ${output} $(cat "${LOG}")"
FAILING=homebrew OWNER=1001 UID_ana=1001 run sterenn-parental-helper remove ana
{ [[ "${status}" == 0 ]] && grep -q "^logger .*Homebrew belongs to ana: could not open it" "${LOG}"; } \
    && ok || fail "remove, Homebrew not opened: ${output} $(cat "${LOG}")"
# An account in no group, or deleted since. A change of the rules that does
# not end is said, as below
printf '%s\n' "${want}" > "${T}/rules/bob.json"
exec {held}>"${T}/rules.lock"
flock "${held}"
UID_bob="" run sterenn-parental-helper remove bob
exec {held}>&-
{ [[ "${status}" == 0 && ! -e "${T}/rules/bob.json" ]] && ! grep -q "^gpasswd" "${LOG}" \
    && grep -q "^logger .*Rules changed without their lock" "${LOG}"; } && ok || fail "remove, deleted: ${output}"
printf '%s\n' "${want}" > "${T}/rules/bob.json"

# The files a parent's password opens on another account: each with its size
# in bytes, the rules, the time used and the history, not a link (a child
# could not make one there, but nothing follows one)
mkdir -p "${T}/state/bob.history"
printf '{"today":{"seconds":60,"name":"Léa"}}\n' > "${T}/state/bob.json"
printf '[]\n' > "${T}/state/bob.history/2026-12.json"
printf 'secret\n' > "${T}/secret"
ln -sf "${T}/secret" "${T}/state/linked.json"
mkfifo "${T}/state/waiting.json"
echo "for nobody" > "${T}/state/other"
mkdir -p "${T}/link"/{service,remote}
files=(rules/bob.json state/bob.json state/bob.extra state/bob.refused state/bob.requests
    state/bob.history/2026-12.json state/bob.own-flatpaks state/code-attempts link/peers.json
    link/service/status.json link/answered.json link/remote/0123456789abcdef.json)
for file in "${files[@]}"; do [[ -e "${T}/${file}" ]] || echo "[\"${file}\"]" > "${T}/${file}"; done
shown() { # files...
    for file in "$@"; do
        printf '%s %s\n' "${T}/${file}" "$(/usr/bin/stat -c %s "${T}/${file}")"
        cat "${T}/${file}"
    done
}
# (with no room in memory: beside)
for memory in run none; do
    [[ "${memory}" == run ]] || rmdir "${T}/run"
    run sterenn-parental-helper read
    { [[ "${status}" == 0 && "${output}" == "$(shown "${files[@]}")" ]] && ! grep -q secret <<<"${output}"; } \
        && ok || fail "read, ${memory}: ${output}"
    mkdir -p "${T}/run"
    tidy && ok || fail "read, ${memory}: a copy is left"
done
# No room to copy one: it fails, rather than show fewer files
FULL=1 run sterenn-parental-helper read
{ [[ "${status}" == 1 ]] && grep -q "Could not copy ${T}/rules/bob.json" <<<"${output}"; } \
    && ok || fail "read, full disk: ${output}"
# One that cannot be read (a damaged disk): the others are there, and a
# child's rules are not missing, but empty
cat > "${STUBS}/dd" <<EOF
#!/bin/bash
[[ "\$*" != *"if=${T}/rules/bob.json "* ]] || exit 1
PATH="\${PATH#*:}" exec dd "\$@"
EOF
chmod +x "${STUBS}/dd"
run sterenn-parental-helper read
{ [[ "${status}" == 0 && "${output}" == "Could not copy ${T}/rules/bob.json
${T}/rules/bob.json 0
$(shown "${files[@]:1}")" ]]; } && ok || fail "read, a damaged file: ${output}"
# One removed, or replaced by a link, just before it is copied: not shown
for instead in "rm" "ln -sf ${T}/secret"; do
    cat > "${STUBS}/dd" <<EOF
#!/bin/bash
[[ "\$*" != *"if=${T}/state/bob.json "* ]] || ${instead} ${T}/state/bob.json
PATH="\${PATH#*:}" exec dd "\$@"
EOF
    run sterenn-parental-helper read
    { [[ "${status}" == 0 && "${output}" == "$(shown rules/bob.json "${files[@]:2}")" ]]; } \
        && ok || fail "read, ${instead%% *} meanwhile: ${output}"
    echo again > "${T}/state/bob.json"
done
rm -rf "${T}/state" "${T}/secret" "${STUBS}/dd" "${T}/link"

# The apps for children, from Flathub
run sterenn-parental-helper install-apps org.tuxpaint.Tuxpaint
{ [[ "${status}" == 0 ]] && logged "flatpak install --system --noninteractive -y flathub org.tuxpaint.Tuxpaint"; } \
    && ok || fail "install-apps, one: ${output}"
run sterenn-parental-helper install-apps edu.mit.Scratch com.tux4kids.tuxmath
{ [[ "${status}" == 0 ]] \
    && logged "flatpak install --system --noninteractive -y flathub edu.mit.Scratch com.tux4kids.tuxmath"; } \
    && ok || fail "install-apps: ${output} ($(tr '\n' ';' < "${LOG}"))"
# Only the apps that "Add a child account" offers (KIDS_APPS of
# parental_kids.rs)
app_list="$(sed -n '/^pub(super) const KIDS_APPS/,/^];/p' build_files/first_steps/src/parental_kids.rs \
    | grep -oE '"[a-z0-9]+(\.[A-Za-z0-9]+){2,}"' | tr -d '"' | sort)"
helper_list="$(sed -n '/^KIDS_APPS=(/,/)/p' "${LIBEXEC}/sterenn-parental-helper" \
    | tr -d '()' | sed 's/^KIDS_APPS=//' | tr -s ' ' '\n' | grep . | sort)"
[[ -n "${app_list}" && "${app_list}" == "${helper_list}" ]] \
    && ok || fail "install-apps: the helper's list ($(echo ${helper_list})) is not the app's ($(echo ${app_list}))"
# The same first apps for school in the app (SCHOOL_APPS) and in the
# helper's default. The same game launchers given the Games folder in the
# home and on other disks
app_ids() { grep -oE '[a-z0-9]+(\.[A-Za-z0-9]+){2,}' | sort -u; }
app_list="$(sed -n '/^pub const SCHOOL_APPS/,/^];/p' build_files/first_steps/src/parental_rules.rs | app_ids)"
helper_list="$(grep -o '\.school\.apps // \[[^]]*\]' "${LIBEXEC}/sterenn-parental-helper" | app_ids)"
[[ -n "${app_list}" && "${app_list}" == "${helper_list}" ]] \
    && ok || fail "school apps: the helper's ($(echo ${helper_list})) are not the app's ($(echo ${app_list}))"
tools_list="$(grep '^GAME_APPS=(' "${LIBEXEC}/sterenn-tools-helper" | app_ids)"
folder_list="$(grep '^GAME_APPS=(' "${LIBEXEC}/sterenn-games-folder" | app_ids)"
[[ -n "${tools_list}" && "${tools_list}" == "${folder_list}" ]] \
    && ok || fail "game launchers: sterenn-games-folder ($(echo ${folder_list})) is not GAME_APPS ($(echo ${tools_list}))"

# The parental code: 4 to 6 digits, nothing else reaches the service
for code in 123 1234567 12a4 "1234 x" ""; do
    printf '%s\n' "${code}" > "${T}/input"
    INPUT="${T}/input" run sterenn-parental-helper set-code
    { [[ "${status}" == 1 ]] && ! grep -q . "${LOG}"; } && ok || fail "set-code ${code}: ${output}"
done
# (the first change of all: the folder is made)
printf '2468' > "${T}/input"
mv "${T}/rules" "${T}/rules.before"
umask 077
INPUT="${T}/input" run sterenn-parental-helper set-code
umask 022
{ [[ "${status}" == 0 && "$(/usr/bin/stat -c %a "${T}/rules")" == 755 ]]; } && ok || fail "set-code, no folder: ${output}"
mv "${T}/rules.before"/* "${T}/rules" && rmdir "${T}/rules.before"
INPUT="${T}/input" run sterenn-parental-helper set-code
{ [[ "${status}" == 0 && "${output}" == "Parental code saved." && "$(cat "${T}/rules/code.hash")" == 2468 ]] && logged "sterenn-parental-daemon code-set"; } \
    && ok || fail "set-code 2468: ${output}"
# No code any more: its file goes, and nothing else changes (the code is
# kept for the tests below)
cp "${T}/rules/code.hash" "${T}/code.hash"
before="$(ls "${T}/rules" | wc -l)"
run sterenn-parental-helper remove-code
{ [[ "${status}" == 0 && "${output}" == "Parental code removed." && ! -e "${T}/rules/code.hash" && ! -s "${LOG}" \
    && "$(ls "${T}/rules" | wc -l)" == "$((before - 1))" ]]; } && ok || fail "remove-code: ${output}"
mv "${T}/code.hash" "${T}/rules/code.hash"

# A parent's answer to a child's request: for today or refused, the service
# keeps it. For good, the site or the app joins the child's rules first
cp "${T}/rules/bob.json" "${T}/bob.before"
run sterenn-parental-helper answer bob site scratch.mit.edu today
{ [[ "${status}" == 0 ]] && logged "sterenn-parental-daemon answer bob site - today" && named scratch.mit.edu \
    && cmp -s "${T}/rules/bob.json" "${T}/bob.before"; } && ok || fail "answer today: ${output}"
run sterenn-parental-helper answer bob site scratch.mit.edu always
{ [[ "${status}" == 0 ]] && logged "sterenn-parental-daemon answer bob site - always" && named scratch.mit.edu \
    && jq -e '.sites.allowed == ["lumni.fr","scratch.mit.edu"] and .apps.allowed == ["org.mozilla.firefox"]' \
        "${T}/rules/bob.json" >/dev/null; } && ok || fail "answer always for a site: ${output} $(cat "${T}/rules/bob.json")"
run sterenn-parental-helper answer bob app com.discordapp.Discord always
{ [[ "${status}" == 0 ]] && logged "sterenn-parental-daemon answer bob app - always" && named com.discordapp.Discord \
    && jq -e '.apps.allowed == ["com.discordapp.Discord","org.mozilla.firefox"]' "${T}/rules/bob.json" >/dev/null; } \
    && ok || fail "answer always for an app: ${output} $(cat "${T}/rules/bob.json")"
cp "${T}/bob.before" "${T}/rules/bob.json"
for change in "answer admin site x.org always" "answer lea site x.org today" "allow lea site x.org"; do
    UID_lea=1002 run sterenn-parental-helper ${change}
    { [[ "${status}" == 1 && "${output}" == *" has no rules." && ! -s "${LOG}" ]]; } && ok || fail "${change}: ${output}"
done
# A child who became an administrator since: rules would not hold
cp "${T}/rules/bob.json" "${T}/rules/admin.json"
run sterenn-parental-helper answer admin site x.org always
{ [[ "${status}" == 1 ]] && says "admin is an administrator" && ! grep -q "daemon\|^usermod" "${LOG}" \
    && cmp -s "${T}/rules/admin.json" "${T}/bob.before"; } && ok || fail "answer for an administrator: ${output}"
rm "${T}/rules/admin.json"
# Rules that are damaged stay as they are
for damaged in '{"limit"' '{"limit":{"enabled":"x"}}'; do
    echo "${damaged}" > "${T}/rules/bob.json"
    run sterenn-parental-helper answer bob site x.org always
    { [[ "${status}" == 1 && "$(cat "${T}/rules/bob.json")" == "${damaged}" ]] && ! grep -q daemon "${LOG}" \
        && { says "The rules of bob could not be read." || says "Rules not understood"; }; } \
        && ok || fail "answer always, damaged rules: ${status}, ${output}"
done
cp "${T}/bob.before" "${T}/rules/bob.json"
# More time for today, the time chosen
rm "${T}/named"
umask 077
run sterenn-parental-helper answer bob time 60-late today
umask 022
{ [[ "${status}" == 0 ]] && logged "sterenn-parental-daemon answer bob time - today" && named 60-late \
    && [[ "$(/usr/bin/stat -c %a "${T}/named")" == 644 ]]; } \
    && ok || fail "answer time: ${output}"
# The name on the standard input, as the window gives it
# (with or without the end of the line)
printf 'scratch.mit.edu' > "${T}/input"
rm "${T}/named"
INPUT="${T}/input" run sterenn-parental-helper answer bob site - always
{ [[ "${status}" == 0 && "$(/usr/bin/stat -c %a "${T}/named")" == 644 ]] && logged "sterenn-parental-daemon answer bob site - always" && named scratch.mit.edu \
    && ! grep -q "scratch" "${LOG}" \
    && jq -e '.sites.allowed == ["lumni.fr","scratch.mit.edu"]' "${T}/rules/bob.json" >/dev/null; } \
    && ok || fail "answer, the name on the input: ${output}"
cp "${T}/bob.before" "${T}/rules/bob.json"
for input in "x.org;id" "-" ""; do
    printf '%s\n' "${input}" > "${T}/input"
    INPUT="${T}/input" run sterenn-parental-helper answer bob site - always
    { [[ "${status}" == 2 && ! -s "${LOG}" ]] && cmp -s "${T}/rules/bob.json" "${T}/bob.before"; } \
        && ok || fail "answer, '${input}' on the input: ${output}"
done
# A linked computer's answer for good: the site joins the rules, once
run sterenn-parental-helper allow bob site scratch.mit.edu
run sterenn-parental-helper allow bob site scratch.mit.edu
{ [[ "${status}" == 0 ]] && ! grep -q "parental-daemon" "${LOG}" \
    && jq -e '.sites.allowed == ["lumni.fr","scratch.mit.edu"]' "${T}/rules/bob.json" >/dev/null; } \
    && ok || fail "allow: ${output} $(cat "${T}/rules/bob.json")"
# Two answers for good at the same moment: both stay. The lock is for root
# alone
cp "${T}/bob.before" "${T}/rules/bob.json"
both "sterenn-parental-helper answer bob site a.example always" "sterenn-parental-helper allow bob site b.example"
{ [[ "${status}" == 0 && "$(/usr/bin/stat -c %a "${T}/rules.lock")" == 600 ]] \
    && jq -e '.sites.allowed == ["a.example","b.example","lumni.fr"]' "${T}/rules/bob.json" >/dev/null; } \
    && ok || fail "two answers at once: ${output} $(cat "${T}/rules/bob.json")"
# Neither a change that never ends nor a lock that cannot be made stops the
# next one
exec {held}>"${T}/rules.lock"
flock "${held}"
run sterenn-parental-helper allow bob site c.example
exec {held}>&-
{ [[ "${status}" == 0 ]] && grep -q "^logger .*Rules changed without their lock" "${LOG}" \
    && jq -e '.sites.allowed | index("c.example")' "${T}/rules/bob.json" >/dev/null; } \
    && ok || fail "allow during a change that does not end: ${output}"
rm "${T}/rules.lock"
mkdir "${T}/rules.lock"
run sterenn-parental-helper allow bob site d.example
{ [[ "${status}" == 0 ]] && grep -q "^logger .*Rules changed without their lock" "${LOG}" \
    && logged "systemctl start sterenn-parental-controls.service" \
    && jq -e '.sites.allowed | index("d.example")' "${T}/rules/bob.json" >/dev/null; } \
    && ok || fail "allow without a lock: ${output}"
rmdir "${T}/rules.lock"
# The same names as our programs (parental_names.txt)
while read -r kind wanted name; do
    [[ "${kind}" != "#" ]] || continue
    cp "${T}/bob.before" "${T}/rules/bob.json"
    case "${kind}" in
        user) run sterenn-parental-helper set "${name}" ;;
        code) echo "${name}" > "${T}/input"; INPUT="${T}/input" run sterenn-parental-helper set-code ;;
        time) run sterenn-parental-helper answer bob time "${name}" today ;;
        *) run sterenn-parental-helper allow bob "${kind}" "${name}" ;;
    esac
    taken=no
    case "${kind}" in
        user) [[ "${status}" == 2 ]] || taken=yes ;;
        site | app) ! jq -e --arg name "${name}" --arg list "${kind}s" '.[$list].allowed | index($name)' \
            "${T}/rules/bob.json" >/dev/null || taken=yes ;;
        *) [[ "${status}" != 0 ]] || taken=yes ;;
    esac
    [[ "${taken}" == "${wanted}" ]] && ok || fail "${kind} ${name}: ${taken}, our programs say ${wanted}"
    # (never told yes for what is not taken)
    [[ "${taken}" == yes || "${status}" != 0 ]] && ok || fail "${kind} ${name}: said to be taken"
done < build_files/first_steps/src/parental_names.txt
rm -f "${T}/rules/code.hash"
cp "${T}/bob.before" "${T}/rules/bob.json"
# 500 sites at most: one more is refused, and none is lost
jq '.sites.allowed = [range(500) | "s\(.).example"]' "${T}/bob.before" > "${T}/rules/bob.json"
cp "${T}/rules/bob.json" "${T}/bob.full"
run sterenn-parental-helper answer bob site s499.example always
{ [[ "${status}" == 0 ]] && logged "sterenn-parental-daemon answer bob site - always"; } \
    && ok || fail "answer always for the last site of a full list: ${output}"
cp "${T}/bob.full" "${T}/rules/bob.json"
run sterenn-parental-helper answer bob site a.example always
{ [[ "${status}" == 1 && "${output}" == *"500 sites"* ]] && ! grep -q "parental-daemon" "${LOG}" \
    && cmp -s "${T}/rules/bob.json" "${T}/bob.full"; } && ok || fail "answer always with a full list: ${output}"
cp "${T}/bob.before" "${T}/rules/bob.json"

# Linking: the service and its port for the code, both kept once linked.
# Both gone again when linking fails with no computer linked
mkdir -p "${T}/link"
run sterenn-parental-helper link
{ [[ "${status}" == 0 ]] && logged "systemctl start sterenn-family-link.service" \
    && logged "sterenn-family-keys link" \
    && logged "systemctl enable --now sterenn-family-link.service sterenn-family-link-apply.path" \
    && logged "firewall-cmd --quiet --permanent --zone=home --add-service=sterenn-family-link" \
    && logged "firewall-cmd --quiet --permanent --zone=public --add-service=sterenn-family-link" \
    && ! grep -q -- "--zone=drop" "${LOG}"; } \
    && ok || fail "link: ${output} $(tr '\n' ';' < "${LOG}")"
# (nobody linked: no file yet, an empty one, or a damaged one)
for peers in none '{"v":1,"peers":[]}' '{"v":1,"pe'; do
    [[ "${peers}" == none ]] || echo "${peers}" > "${T}/link/peers.json"
    LINK_STATUS=3 FAILING=stop run sterenn-parental-helper link
    { [[ "${status}" == 3 ]] && logged "systemctl stop sterenn-family-link.service" \
        && logged "firewall-cmd --quiet --zone=public --add-service=sterenn-family-link" \
        && logged "firewall-cmd --quiet --zone=public --remove-service=sterenn-family-link" \
        && ! grep -q -- "--permanent" "${LOG}"; } && ok || fail "link, wrong code, linked: ${peers}: ${output}"
done
# A network where everything is closed: no port. The firewall turned off: only
# its settings, for the day it is on again
for zone in drop block; do
    ZONE="${zone}" run sterenn-parental-helper link
    { [[ "${status}" == 0 ]] && ! grep -q "add-service" "${LOG}" && logged "sterenn-family-keys link"; } \
        && ok || fail "link, zone ${zone}: ${output}"
done
said="logger -t sterenn-parental-helper -p warning -- Linked computers: could not"
for failing in "" firewall-offline-cmd; do
    FAILING="firewall-off ${failing}" run sterenn-parental-helper link
    { [[ "${status}" == 0 && "$(grep "^firewall-cmd" "${LOG}" | sort -u)" == "firewall-cmd --state" ]] \
        && [[ "$(grep "^firewall-offline" "${LOG}")" == "firewall-offline-cmd --quiet --add-service=sterenn-family-link" ]] \
        && [[ "$(grep "^logger" "${LOG}")" == "${failing:+${said} add their port in the firewall, turned off}" ]]; } \
        && ok || fail "link, firewall off ${failing}: ${output} $(cat "${LOG}")"
done
FAILING=firewall-off LINK_STATUS=3 run sterenn-parental-helper link
{ [[ "${status}" == 3 ]] && ! grep -q "^firewall-offline" "${LOG}"; } \
    && ok || fail "link, wrong code, firewall off: ${output}"
# With a computer still linked, a failed run leaves the service on
printf '{"v":1,"peers":[{"id":"0123456789abcdef"}]}\n' > "${T}/link/peers.json"
LINK_STATUS=4 run sterenn-parental-helper link
{ [[ "${status}" == 4 ]] && ! grep -q "systemctl stop" "${LOG}"; } && ok || fail "link, expired: ${output}"
LEFT=1 run sterenn-parental-helper unlink 0123456789abcdef
{ [[ "${status}" == 0 ]] && logged "sterenn-family-keys unlink 0123456789abcdef" \
    && ! grep -q "systemctl" "${LOG}"; } && ok || fail "unlink, one left: ${output}"
run sterenn-parental-helper unlink 0123456789abcdef
{ [[ "${status}" == 0 ]] \
    && logged "systemctl disable --now sterenn-family-link.service sterenn-family-link-apply.path" \
    && logged "firewall-cmd --quiet --permanent --zone=block --remove-service=sterenn-family-link" \
    && logged "firewall-cmd --quiet --permanent --zone=trusted --remove-service=sterenn-family-link"; } \
    && ok || fail "unlink, none left: ${output} $(tr '\n' ';' < "${LOG}")"
# What the firewall or systemd refused: said in the journal, the rest goes on
FAILING="systemctl firewall" run sterenn-parental-helper unlink 0123456789abcdef
{ [[ "${status}" == 0 ]] && logged "${said} disable their service" \
    && logged "${said} remove their port in the firewall's zone home" \
    && logged "${said} remove their port for good in the firewall's zone home"; } \
    && ok || fail "unlink, refused: ${output} $(tr '\n' ';' < "${LOG}")"
# Answering a linked computer's request: signed with the parent's first name
NAME_1000=marie GECOS_marie="Marie Martin,,," PKEXEC_UID=1000 \
    run sterenn-parental-helper answer-remote 0123456789abcdef 1111222233334444 bob time 30 today
{ [[ "${status}" == 0 ]] \
    && logged "sterenn-family-keys answer 0123456789abcdef 1111222233334444 bob time - today Marie" && named 30; } \
    && ok || fail "answer-remote: ${output}"
NAME_1000=marie PKEXEC_UID=1000 \
    run sterenn-parental-helper answer-remote 0123456789abcdef 1111222233334444 bob site x.org no
{ [[ "${status}" == 0 ]] \
    && logged "sterenn-family-keys answer 0123456789abcdef 1111222233334444 bob site - no marie" && named x.org; } \
    && ok || fail "answer-remote without a full name: ${output}"
run sterenn-parental-helper answer-remote-undo 1111222233334444
{ [[ "${status}" == 0 ]] && logged "sterenn-family-keys undo 1111222233334444"; } \
    && ok || fail "answer-remote-undo: ${output}"

# KDE Connect's daemon, in a child's session: not when a parent turned linking
# a phone off, nor with rules that cannot be read. Without Python, whose typed
# in code is stopped for a child (parental_policy.rs)
copy sterenn-phone-daemon -e "s|/var/lib/sterenn/parental-rules/\$(id -un)|${T}/rules/kid|" \
    -e "s|/usr/bin/kdeconnectd|${STUBS}/kdeconnectd|"
stub kdeconnectd
stub python3 'exit 1'
phone() { # rules ("": not a child) [option]: whether it starts
    if [[ -n "$1" ]]; then echo "$1" > "${T}/rules/kid.json"; else rm -f "${T}/rules/kid.json"; fi
    XDG_CONFIG_HOME="${T}/phones" run sterenn-phone-daemon ${2:+"$2"}
    [[ "${status}" == 0 && -z "${output}" ]] && logged "kdeconnectd "
}
for rules in "" '{"phone":true}' '{}'; do
    phone "${rules}" --activated && ok || fail "phone-daemon, rules '${rules}': ${output}"
    ! phone "${rules}" && ok || fail "phone-daemon, rules '${rules}': started without a phone"
done
# (a child's own settings of jq change nothing)
echo 'def _notequal(a; b): true;' > "${T}/.jq"
for rules in '{"phone":false}' 'damaged'; do
    ! HOME="${T}" phone "${rules}" --activated && ok || fail "phone-daemon, rules '${rules}': started"
done
mkdir -p "${T}/phones/kdeconnect"
echo '[0123_abcd]' > "${T}/phones/kdeconnect/trusted_devices"
phone '{}' && ok || fail "phone-daemon, a phone linked: ${output}"
! phone '{"phone":false}' && ok || fail "phone-daemon, a phone linked, turned off since"

finish
