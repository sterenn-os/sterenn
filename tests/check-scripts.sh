#!/usr/bin/bash
# Tests of scripts, with stubs in place of the commands they call. By lint.sh.
# - sterenn-docs opens, and sterenn-welcome names, a page that the website has.
# - sterenn-switch-user shows the login screen only on a locked session.
# - sterenn-live-start always reaches the desktop, and sterenn-reset-password
#   sets a forgotten password only (live session).
# - sterenn-report-bug keeps names and address tokens out of the report.
# - sterenn-parental-rules-move loses no rule on a full disk.
# - ujust's update recipes go through sterenn-bootc and its helper.
# - upload-iso.sh (CI) counts both ISOs of a run, and tries an upload again.
# - english_only.py (image build) names COSMIC's untranslated texts.
# - retry.sh (CI) and dnf5 (image build) try again. 06-kernel.sh (image build)
#   takes the newest kernel. vm-lib.sh tells a new SELinux refusal.
set -euo pipefail
cd "$(dirname "$0")/.."
BIN="${PWD}/system_files/usr/bin"
LIBEXEC="${PWD}/system_files/usr/libexec"
SITE="https://sterenn-os.org/"

T="$(mktemp -d)"
trap 'rm -rf "${T}"' EXIT
# The website's pages, as website/render.py writes them
SITE_PAGES="$(python3 -I website/render.py --pages)"
STUBS="${T}/stubs"
LOG="${T}/log"
mkdir -p "${STUBS}"
export LOG T

failures=0
pass=0
fail() {
    echo "FAIL: $*" >&2
    failures=$((failures + 1))
}
ok() { pass=$((pass + 1)); }

stub() { # name [body]
    printf '#!/usr/bin/bash\necho "%s $*" >> "${LOG}"\n%s\n' "$1" "${2:-exit 0}" > "${STUBS}/$1"
    chmod +x "${STUBS}/$1"
}
logged() { grep -qxF -- "$1" "${LOG}"; }

# Runs a script with the stubs, only the given variables of the locale and
# none of the runner's XDG folders: sets $status and $output, empties the log
run() { # [VAR=value...] script args...
    local env=()
    while [[ "$1" == *=* ]]; do
        env+=("$1")
        shift
    done
    : > "${LOG}"
    status=0
    output="$(env -u LANGUAGE -u LC_ALL -u LC_MESSAGES -u LANG -u XDG_SESSION_ID \
        -u XDG_CONFIG_HOME -u XDG_STATE_HOME \
        PATH="${STUBS}:${PATH}" "${env[@]}" "$@" 2>&1 < /dev/null)" || status=$?
}

# --- sterenn-docs, sterenn-welcome: the documentation in the session language ---
stub xdg-open
docs() { # folder of the language, then the variables of the locale
    local want="${SITE}$1docs/"
    shift
    run "$@" "${BIN}/sterenn-docs"
    if [[ "${status}" == 0 ]] && logged "xdg-open ${want}"; then ok
    else fail "sterenn-docs with $*: opened $(tr '\n' ';' < "${LOG}"), not ${want}"; fi
    # (the message ends the address without its last /)
    local shown="${want#https://}"
    run "$@" HOME="${T}/home" STERENN_WELCOME_DIR=system_files/usr/share/sterenn/welcome "${BIN}/sterenn-welcome"
    if [[ "${status}" == 0 && "${output}" == *" ${shown%/}"$'\n'* ]]; then ok
    else fail "sterenn-welcome with $*: ${output}, not ${want}"; fi
    # The page is in the website
    if grep -qxF "${want#"${SITE}"}index.html" <<< "${SITE_PAGES}"; then ok
    else fail "${want} is not a page of the website"; fi
}
docs "" LANG=en_US.UTF-8
docs "" LANG=C.UTF-8
docs "fr/" LANG=fr_FR.UTF-8
docs "fr/" LANG=fr_CH.UTF-8
docs "de/" LANG=de_DE.UTF-8
docs "es/" LANG=es_MX.UTF-8
docs "it/" LANG=it_IT.UTF-8
docs "nl/" LANG=nl_BE.UTF-8
docs "pl/" LANG=pl_PL.UTF-8
docs "pt-br/" LANG=pt_BR.UTF-8
# A language the site does not have: English
docs "" LANG=ja_JP.UTF-8
# The same order as gettext: LANGUAGE (a list), LC_ALL, LC_MESSAGES, LANG
docs "de/" LANGUAGE=de:fr LANG=fr_FR.UTF-8
docs "it/" LANGUAGE=ja:it LANG=fr_FR.UTF-8
docs "es/" LC_ALL=es_ES.UTF-8 LC_MESSAGES=de_DE.UTF-8 LANG=fr_FR.UTF-8
docs "de/" LC_MESSAGES=de_DE.UTF-8 LANG=fr_FR.UTF-8
docs "" LC_MESSAGES=en_GB.UTF-8 LANG=fr_FR.UTF-8
# The apps' pages: the website's, or without it the same part of the copy on
# the computer, in the account's own folder (a Flatpak browser reads no other)
python3 -I website/guide/one_page.py "${T}/guide"
ALSO=(STERENN_GUIDE_DIR="${T}/guide" XDG_CACHE_HOME="${T}/cache" LANG=fr_FR.UTF-8)
stub curl
run "${ALSO[@]}" "${BIN}/sterenn-docs" "docs/kids/#for-you"
if [[ "${status}" == 0 ]] && logged "xdg-open ${SITE}fr/docs/kids/#for-you"; then ok
else fail "sterenn-docs with a page: $(tr '\n' ';' < "${LOG}")"; fi
stub curl "exit 6"
in_copy() { # page, the part it must open
    rm -rf "${T}/cache"
    run "${ALSO[@]}" "${BIN}/sterenn-docs" "$1"
    if [[ "${status}" == 0 ]] && logged "xdg-open ${T}/cache/sterenn/guide.html" \
        && grep -qF "location.replace(\"#$2\")" "${T}/cache/sterenn/guide.html" \
        && grep -q '<html lang="fr">' "${T}/cache/sterenn/guide.html" \
        && { [[ "$2" == search=* ]] || grep -qF " id=\"$2\"" "${T}/cache/sterenn/guide.html"; }; then ok
    else fail "sterenn-docs $1 without the website: status ${status}, $(tr '\n' ';' < "${LOG}"), not at #$2"; fi
}
in_copy "docs/" index
in_copy "docs/kids/" kids
in_copy "docs/?search=mise%20%C3%A0%20jour" search=mise%20%C3%A0%20jour
# (never words of the address in the page)
in_copy 'docs/?search=")</script><b>' index
while read -r page; do
    part="${page#docs/}"
    in_copy "${page}" "${part%%/*}-${page#*#}"
done < <(grep -rhoE '"docs/[a-z]+/#[a-z0-9-]+"' build_files/first_steps/src | tr -d '"' | sort -u)
# No copy (an image without it), or a full disk: the website's page, the
# system's own copy
run "${ALSO[@]}" STERENN_GUIDE_DIR="${T}/none" "${BIN}/sterenn-docs"
if [[ "${status}" == 0 ]] && logged "xdg-open ${SITE}fr/docs/"; then ok
else fail "sterenn-docs without a copy: $(tr '\n' ';' < "${LOG}")"; fi
run "${ALSO[@]}" XDG_CACHE_HOME=/dev/null "${BIN}/sterenn-docs"
if [[ "${status}" == 0 ]] && logged "xdg-open ${T}/guide/fr.html"; then ok
else fail "sterenn-docs with a full disk: $(tr '\n' ';' < "${LOG}")"; fi

# --- sterenn-switch-user: the login screen only once the session is locked ---
# loginctl: the session of the user from $SESSION. Lock-session locks when
# LOCKS=1 and fails when LOCKS=fail. The lock is read from ${T}/locked
stub loginctl '
case "$1" in
    show-user) echo "${SESSION:-}" ;;
    lock-session)
        [[ "${LOCKS:-1}" != fail ]] || exit 1
        [[ "${LOCKS:-1}" != 1 ]] || echo yes > "${T}/locked" ;;
    show-session) cat "${T}/locked" ;;
esac'
stub systemctl
stub sleep
# Control Center shows the message and ends with 1. TOOLS=missing: not there
stub sterenn-tools '[[ "${TOOLS:-}" != missing ]] || exit 127; echo "message shown" >&2; exit 1'
sed "s|/usr/libexec/sterenn-tools|${STUBS}/sterenn-tools|g" "${LIBEXEC}/sterenn-switch-user" \
    > "${T}/sterenn-switch-user"
chmod +x "${T}/sterenn-switch-user"
START="systemctl start --no-block sterenn-switch-user.service"
switched() { # what, then the variables
    local what="$1"
    shift
    run "$@" "${T}/sterenn-switch-user"
    if [[ "${status}" == 0 ]] && logged "${START}"; then ok
    else fail "switch user, ${what}: status ${status}, ran $(sort -u "${LOG}" | tr '\n' ';')"; fi
}
not_switched() { # what, then the variables
    local what="$1"
    shift
    run "$@" "${T}/sterenn-switch-user"
    if [[ "${status}" == 1 ]] && ! grep -q "^systemctl" "${LOG}" \
        && logged "sterenn-tools --switch-user-failed"; then ok
    else fail "switch user, ${what}: status ${status}, ran $(sort -u "${LOG}" | tr '\n' ';')"; fi
}
# Locked by the script, which waits for the lock screen
echo no > "${T}/locked"
switched "session locked on the way" XDG_SESSION_ID=3
logged "loginctl lock-session 3" && ok || fail "switch user: the session was not locked"
# Already locked (the lock screen's own button): not locked again
echo yes > "${T}/locked"
switched "from the lock screen" XDG_SESSION_ID=3
! grep -q "lock-session" "${LOG}" && ok || fail "switch user: a locked session was locked again"
# The session found from the account, without XDG_SESSION_ID
echo no > "${T}/locked"
switched "session of the account" SESSION=5
logged "loginctl lock-session 5" && ok || fail "switch user: the account's session was not locked"
# Never the login screen over a session that is not locked
echo no > "${T}/locked"
not_switched "no session"
not_switched "the lock fails" XDG_SESSION_ID=3 LOCKS=fail
not_switched "the lock screen never shows" XDG_SESSION_ID=3 LOCKS=0
[[ "${output}" == "message shown" ]] && ok || fail "switch user: no message (${output})"
# Without Control Center, the message is still on the error output
run XDG_SESSION_ID=3 LOCKS=fail TOOLS=missing "${T}/sterenn-switch-user"
{ [[ "${status}" == 1 ]] && grep -q "Could not switch user" <<<"${output}" \
    && ! grep -q "^systemctl" "${LOG}"; } && ok || fail "switch user without Tools: ${output}"

# --- sterenn-reset-password (live session): a forgotten password --------------
# The disk: an encrypted partition holding a btrfs volume, two deployments
# of the image in its "root" subvolume. mount links the volume's folders
# into the mount point, umount takes them out
D="${T}/disk"
for deploy in aaa.0 bbb.1; do
    etc="${D}/root/ostree/deploy/default/deploy/${deploy}/etc"
    mkdir -p "${etc}"
    printf '%s\n' "root:x:0:0:root:/root:/bin/bash" "alex:x:1000:1000:Alex:/var/home/alex:/bin/bash" \
        "lea:x:1001:1001:Léa:/var/home/lea:/bin/bash" "gdm:x:1002:1002::/var/lib/gdm:/sbin/nologin" \
        > "${etc}/passwd"
    printf '%s\n' "wheel:x:10:alex" > "${etc}/group"
    printf '%s\n' 'root:!locked::0:99999:7:::' 'alex:$y$old$alex:20000:0:99999:7:::' \
        'lea:$y$old$lea:20000:0:99999:7:::' 'gdm:!!:20000::::::' > "${etc}/shadow"
    chmod 0600 "${etc}/shadow"
done
stub lsblk 'printf "%s\n" "/dev/vda1 vfat" "/dev/vda3 crypto_LUKS"
[[ ! -e "${T}/opened" ]] || echo "/dev/mapper/sterenn-reset-0 btrfs"'
stub cryptsetup '[[ "$1" != open ]] || { [[ "$(cat)" == "${PASSPHRASE:-}" ]] && touch "${T}/opened"; }'
stub mount 'ln -s "${DISK}"/* "${@: -1}"/'
stub umount 'rm -f "${@: -1}"/*'
stub udevadm
# Without its root check: as another user, the script would ask sudo again
# and again (the commands it needs as root are stubs)
sed '/^((EUID == 0))/d' iso_files/welcome/sterenn-reset-password > "${T}/reset-password"
reset_password() { # input lines, then the variables
    local input="$1"
    shift
    : > "${LOG}"
    rm -f "${T}/opened"
    status=0
    output="$(printf '%s\n' "${input}" | env PATH="${STUBS}:${PATH}" DISK="${D}" "$@" \
        bash "${T}/reset-password" 2>&1)" || status=$?
}
# A wrong passphrase, the right one, the first account (Alex), the password twice
reset_password $'wrong\nsecret\n1\nnew pass\nnew pass' PASSPHRASE=secret
for deploy in aaa.0 bbb.1; do
    shadow="${D}/root/ostree/deploy/default/deploy/${deploy}/etc/shadow"
    hash="$(awk -F: '$1 == "alex" { print $2 }' "${shadow}")"
    # (yescrypt: the hash again from the same setting)
    again="$(HASH="${hash}" python3 -I -c '
import ctypes, ctypes.util, os
crypt = ctypes.CDLL(ctypes.util.find_library("crypt"))
crypt.crypt.restype = ctypes.c_char_p
crypt.crypt.argtypes = [ctypes.c_char_p, ctypes.c_char_p]
print(crypt.crypt(b"new pass", os.environ["HASH"].encode()).decode())')"
    { [[ "${status}" == 0 && "${hash}" == '$y$'* && "${again}" == "${hash}" ]] \
        && grep -qxF 'lea:$y$old$lea:20000:0:99999:7:::' "${shadow}" \
        && grep -qxF 'gdm:!!:20000::::::' "${shadow}"; } \
        && ok || fail "reset password in ${deploy}: ${output} ($(cat "${shadow}"))"
done
# Replaced in one step, with the same rights. The old file kept as shadow-
etc="${D}/root/ostree/deploy/default/deploy/aaa.0/etc"
{ [[ "$(stat -c %a "${etc}/shadow")" == 600 && ! -e "${etc}/.shadow.sterenn" ]] \
    && grep -qxF 'alex:$y$old$alex:20000:0:99999:7:::' "${etc}/shadow-"; } \
    && ok || fail "reset password: the file's rights or the old copy ($(ls -la "${etc}"))"
grep -q "Alex), administrator" <<<"${output}" && ! grep -q "gdm" <<<"${output}" \
    && ok || fail "reset password: the list of accounts (${output})"
grep -q "subvolid=5 /dev/mapper/sterenn-reset-0" "${LOG}" && ok || fail "reset password: mounted $(grep mount "${LOG}")"
# Two deployments that differ: every account is listed, as the one with the
# later date names it. After a wrong clock, that can be the previous one
other="${D}/root/ostree/deploy/default/deploy/bbb.1/etc"
sed -i 's/^lea:/tom:/' "${etc}/passwd" "${etc}/shadow"
echo "wheel:x:10:alex,tom" > "${etc}/group"
echo "wheel:x:10:" > "${other}/group"
for expected in "${etc} tom alex tom" "${other} lea tom"; do
    read -r latest second admins <<<"${expected}"
    touch -d '1 hour ago' "${etc}" "${other}"
    touch "${latest}"
    reset_password $'secret\n2\nnew pass\nnew pass' PASSPHRASE=secret
    { [[ "${status}" == 0 && "$(grep -c '^  [0-9]*) ' <<<"${output}")" == 3 ]] && grep -q "Done: ${second} " <<<"${output}" \
        && [[ "$(sed -n 's/^  .) \(.*\) (.*), administrator$/\1/p' <<<"${output}" | paste -sd ' ')" == "${admins}" ]]; } \
        && ok || fail "reset password, two deployments that differ, ${latest##*/deploy/}: ${output}"
done
sed -i 's/^tom:/lea:/' "${etc}/passwd" "${etc}/shadow"
# A session that cannot give new files the label of the system's: written in
# place. The old one stays beside, in the shadow- that has it already, or not
# at all: the account tools could not write over one with another label
stub stat '[[ "$2" != %C ]] || { [[ "$3" == */etc/shadow || -s "$3.label" ]] && echo shadow_t || echo other; exit; }
exec /usr/bin/stat "$@"'
echo shadow_t > "${etc}/shadow-.label"
rm "${etc/aaa.0/bbb.1}/shadow-"
before="$(cat "${etc}/shadow")"
file="$(stat -c %i "${etc}/shadow")"
reset_password $'secret\n1\nother pass\nother pass' PASSPHRASE=secret
{ [[ "${status}" == 0 && "$(cat "${etc}/shadow-")" == "${before}" && "$(cat "${etc}/shadow")" != "${before}" ]] \
    && [[ "$(stat -c %i "${etc}/shadow")" == "${file}" && ! -e "${etc}/.shadow.sterenn" ]] \
    && [[ ! -e "${etc/aaa.0/bbb.1}/shadow-" ]]; } \
    && ok || fail "reset password without the label: ${output} ($(ls -la "${etc}"))"
rm "${STUBS}/stat" "${etc}/shadow-.label"
# Three wrong passphrases: nothing found, nothing changed
cp "${D}/root/ostree/deploy/default/deploy/aaa.0/etc/shadow" "${T}/shadow-before"
reset_password $'a\nb\nc' PASSPHRASE=secret
{ [[ "${status}" == 1 ]] && grep -q "No installed Sterenn OS" <<<"${output}" \
    && cmp -s "${T}/shadow-before" "${D}/root/ostree/deploy/default/deploy/aaa.0/etc/shadow"; } \
    && ok || fail "reset password with a wrong passphrase: ${output}"
# Two different passwords: asked again
reset_password $'secret\n2\none\ntwo\nthree\nthree' PASSPHRASE=secret
{ [[ "${status}" == 0 ]] && grep -q "not the same" <<<"${output}" \
    && grep -q "Done: lea" <<<"${output}"; } && ok || fail "reset password, two passwords: ${output}"

# --- sterenn-live-start: the language screen, then the desktop --------------
# (the compositor's stub stays once its program has ended, as cosmic-comp can)
sed "s|/usr/libexec/sterenn-tour|${STUBS}/sterenn-tour|g; s|/etc/locale.conf|${T}/locale.conf|g" \
    iso_files/live/sterenn-live-start.sh > "${T}/live-start"
echo 'LANG=en_US.UTF-8' > "${T}/locale.conf"
stub cosmic-comp '"$@" & wait; exec /usr/bin/sleep 5'
stub start-cosmic 'echo "desktop in ${LANG}" >> "${LOG}"'
stub systemctl
stub dbus-update-activation-environment
live_start() { # name, the screen's program, the desktop's language, what is said
    rm -rf "${T}/live-home"
    stub sterenn-tour "$2"
    run HOME="${T}/live-home" timeout 3 bash "${T}/live-start"
    # (this machine may not have the language)
    output="$(grep -v "setlocale" <<< "${output}" || true)"
    { [[ "${status}" == 0 && "${output}" == "$4" ]] && logged "sterenn-tour --live-start" \
        && logged "desktop in $3"; } && ok || fail "live-start, $1: ${status} ${output} ($(cat "${LOG}"))"
}
keeps='mkdir -p "${HOME}/.config/sterenn"; echo fr_CH.UTF-8 > "${HOME}/.config/sterenn/live-language"'
live_start "a language chosen" "${keeps}" fr_CH.UTF-8 ""
live_start "the screen fails" "exit 3" en_US.UTF-8 \
    "The language screen ended with an error: the desktop starts as it is"
# Chosen before (sterenn-live-restart): no screen
mkdir -p "${T}/live-home/.config/sterenn"
echo de_DE.UTF-8 > "${T}/live-home/.config/sterenn/live-language"
run HOME="${T}/live-home" timeout 3 bash "${T}/live-start"
{ [[ "${status}" == 0 ]] && ! grep -q "^cosmic-comp" "${LOG}" \
    && logged "desktop in de_DE.UTF-8"; } && ok || fail "live-start, chosen before: ${output} ($(cat "${LOG}"))"

# --- sterenn-migrate-defaults: an account moves off a wallpaper taken out ---
H="${T}/home"
mkdir -p "${H}/.config/cosmic/com.system76.CosmicBackground/v1" \
    "${H}/.local/state/cosmic/com.system76.CosmicBackground/v1"
old="/usr/share/backgrounds/sterenn/sterenn-galaxy.jpg"
printf '(source: Path("%s"))\n' "${old}" > "${H}/.config/cosmic/com.system76.CosmicBackground/v1/all"
printf '(source: Path("/home/me/cat.png"))\n' > "${H}/.local/state/cosmic/com.system76.CosmicBackground/v1/wallpapers"
cp "${H}/.local/state/cosmic/com.system76.CosmicBackground/v1/wallpapers" "${T}/own"
# Only the function and its list: the rest of the script works on the image
sed -n '/^REPLACED_WALLPAPERS=(/,/^)/p; /^replace_wallpapers() {/,/^}/p' \
    "${LIBEXEC}/sterenn-migrate-defaults" > "${T}/wallpapers.sh"
run HOME="${H}" bash -c "source '${T}/wallpapers.sh'; replace_wallpapers"
{ [[ "${status}" == 0 ]] \
    && grep -qF '"/usr/share/backgrounds/sterenn/sterenn-shooting-stars.jpg"' \
        "${H}/.config/cosmic/com.system76.CosmicBackground/v1/all" \
    && cmp -s "${T}/own" "${H}/.local/state/cosmic/com.system76.CosmicBackground/v1/wallpapers"; } \
    && ok || fail "wallpapers: not replaced, or the own one changed (${output})"
# No settings at all: nothing to do, no error
run HOME="${T}/empty" bash -c "source '${T}/wallpapers.sh'; replace_wallpapers"
[[ "${status}" == 0 && -z "${output}" ]] && ok || fail "wallpapers without settings: ${output}"

# --- sterenn-report-bug: no account or person's name in the report ---------
# (no /etc/hostname, as on a computer that has no name yet)
sed "s|/usr/libexec/sterenn-system-info|${STUBS}/system-info|; s|/var/lib/sterenn/family-link|${T}/family-link|; s|/etc/hostname|${T}/hostname|" \
    "${LIBEXEC}/sterenn-report-bug" > "${T}/sterenn-report-bug"
mkdir -p "${T}/family-link/remote"
echo '{"name": "Salon Dupond", "children": [{"user": "zoe", "name": "Zoé"}, {"user": "max", "name": "Max"}]}' \
    > "${T}/family-link/remote/0123456789abcdef.json"
stub uname 'echo attic-pc'
chmod +x "${T}/sterenn-report-bug"
stub system-info 'echo "Image: test"'
stub getent 'printf "%s\n" "root:x:0:0:root:/root:/bin/bash" \
    "marie:x:1000:1000:Marie Dupont,,,:/home/marie:/bin/bash" "lea:x:1001:1001:Léa:/home/lea:/bin/bash" \
    "tom:x:1002:1002:Tom:/home/tom:/bin/bash"'
run HOME=/home/marie \
    STERENN_REPORT_ERROR="Could not write /home/lea/.config/x for Léa (lea), asked by MARIE; Tom's tomatoes; on attic-pc; Zoe and Zoé (computer Salon-Dupond); /root kept; https://jo:pw@files.example.org/r.pdf?token=SECRET#k" \
    "${T}/sterenn-report-bug" url
report="$(python3 -c 'import sys, urllib.parse; print(urllib.parse.unquote(sys.argv[1]))' "${output}")"
{ [[ "${status}" == 0 && "${report}" == *"/root kept"* && "${report}" == *"<user>'s tomatoes"* ]] \
    && [[ "${report}" == *"https://files.example.org/r.pdf"* ]] \
    && ! grep -qiE "lea|léa|marie|dupon|\btom\b|zo[eé]|salon|attic|secret|pw@" <<<"${report}"; } \
    && ok || fail "report-bug keeps a name or a token: ${report}"
run HOME=/home/marie STERENN_REPORT_ERROR="cp: '/home/marie/Documents/Fiche de paie.pdf': No space left
/run/media/marie/Clé de Mamie Jeanne/photos: Read-only
/var/home/lea/Musique/chanson.mp3: gone, /home/marie/.config/cosmic/theme: Permission denied
/home/marie/Lettre d'Amélie.pdf: gone, '/home/marie/L’été.odt': gone" "${T}/sterenn-report-bug" url
report="$(python3 -c 'import sys, urllib.parse; print(urllib.parse.unquote(sys.argv[1]).split("Error:\n")[1])' "${output}")"
[[ "${report}" == "cp: '~/…': No space left
/run/media/<user>/…: Read-only
/var/home/<user>/…: gone, ~/.config/cosmic/theme: Permission denied
~/…: gone, '~/…': gone"* ]] \
    && ok || fail "report-bug keeps the name of a file or a drive: ${report}"
# (a home folder that starts like another one)
run HOME=/home/a STERENN_REPORT_ERROR="/home/alex/Notes.txt: gone" "${T}/sterenn-report-bug" url
[[ "$(python3 -c 'import sys, urllib.parse; print(urllib.parse.unquote(sys.argv[1]))' "${output}")" == *$'\n/home/alex/…: gone'* ]] \
    && ok || fail "report-bug takes a home folder for another one: ${output}"

# --- sterenn-system-info: a unit's name can hold an account's or a drive's --
mkdir -p "${T}/units/system" "${T}/units/user"
touch "${T}/units/system/user@.service" "${T}/units/system/uupd.service"
sed "s|^units=.*|units=${T}/units|" "${LIBEXEC}/sterenn-system-info" > "${T}/sterenn-system-info"
stub systemctl '[[ " $* " != *" --system "* ]] || printf "%s loaded failed failed A unit\n" \
    user@1001.service uupd.service "run-media-lea-PHOTOS\\x20LEA.mount"'
run bash "${T}/sterenn-system-info"
{ grep -qxF "Failed system services: user@.service uupd.service (1 not from the system)" <<<"${output}" \
    && grep -qxF "Failed user services: none" <<<"${output}"; } \
    && ok || fail "system-info: $(grep Failed <<<"${output}")"
stub systemctl
# A real computer: the program says "none", and fails
stub systemd-detect-virt 'echo "${VIRT:-none}"; [[ -n "${VIRT:-}" ]]'
for virtual in "" kvm; do
    run VIRT="${virtual}" bash "${T}/sterenn-system-info"
    [[ "$(grep -A1 "^Virtual machine" <<<"${output}" | head -n 2 | cut -d, -f1)" == "Virtual machine: ${virtual:-no}
Firmware: "* ]] && ok || fail "system-info, virtual machine: ${output}"
done

# --- sterenn-ai-assistant: the AI assistant, in the account only -----------
# Homebrew in a folder of its own. Llmman's API answers through curl's stub:
# a download in two parts, or an error when FAILING names it, and nothing
# without the account's key. The kernel's list of open ports is a file too
AI="${LIBEXEC}/sterenn-ai-assistant"
mkdir -p "${T}/brew/bin" "${T}/ai-home"
printf '#!/usr/bin/bash\necho "brew $*" >> "${LOG}"\n%s\n' \
    'if [[ "$1" == list ]]; then grep -qxF "${@: -1}" "${T}/brewed" 2>/dev/null; fi' > "${T}/brew/bin/brew"
printf '#!/usr/bin/bash\necho "goose-desktop root=${GOOSE_PATH_ROOT} keyring=${GOOSE_DISABLE_KEYRING:-} key=${OPENAI_API_KEY}" >> "${LOG}"\n' \
    > "${T}/brew/bin/goose-desktop"
printf '#!/usr/bin/bash\necho "llmman $* host=${LLMMAN_HOST} shell=${LLMMAN_SHELL} history=${LLMMAN_NOHISTORY} key=${LLMMAN_API_KEYS}" >> "${LOG}"\n' \
    > "${T}/brew/bin/llmman"
chmod +x "${T}/brew/bin/"*
stub uname 'echo "${MACHINE:-x86_64}"'
stub curl 'url="" body="" header=""
while (( $# )); do case "$1" in
    -d) body="$2"; shift ;; -H) header="$(cat "${2#@}")"; shift ;; http*) url="$1" ;;
esac; shift; done
[[ "${header}" == "Authorization: Bearer $(cat "${XDG_RUNTIME_DIR}/sterenn-ai/key")" ]] || exit 22
echo "api ${url##*/} ${body}" >> "${LOG}"
case "${url##*/}" in
    pull)
        [[ " ${FAILING:-} " != *" pull "* ]] || { echo "{\"error\":\"manifest unknown\"}"; exit 0; }
        printf "%s\n" "{\"status\":\"pulling manifest\"}" \
            "{\"status\":\"downloading\",\"digest\":\"a\",\"total\":600,\"completed\":200}" \
            "{\"status\":\"downloading\",\"digest\":\"b\",\"total\":400,\"completed\":400}" \
            "{\"status\":\"success\"}" ;;
    generate) [[ " ${FAILING:-} " != *" generate "* ]] ;;
esac'
ai() { # [VAR=value...] args...
    local env=()
    while [[ "$1" == *=* ]]; do env+=("$1"); shift; done
    run HOME="${T}/ai-home" XDG_RUNTIME_DIR="${T}/ai-run" STERENN_PROC_NET="${T}/net" \
        STERENN_BREW_PREFIX="${T}/brew" "${env[@]}" "${AI}" "$@"
}
# Usage: listens <user id>, on the model server's port
listens() {
    printf '  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid\n%s\n%s\n' \
        "   0: 0100007F:0277 00000000:0000 0A 00000000:00000000 00:00000000 00000000     0        0 1" \
        "   1: 0100007F:441A 00000000:0000 0A 00000000:00000000 00:00000000 00000000  $1        0 2" \
        > "${T}/net/tcp"
}
mkdir -p "${T}/net"
listens "${UID}"
state="${T}/ai-home/.local/state/sterenn-ai"
key_file="${T}/ai-run/sterenn-ai/key"
qwen="qwen3.5:9b-q4_K_M@sha256:$(printf '0%.0s' {1..64})"
# Nothing installed yet: the three tools, the model server, the model
: > "${T}/brewed"
ai setup "${qwen}"
{ [[ "${status}" == 0 ]] && logged "brew install llmmanorg/tap/llmman" \
    && logged "brew install ublue-os/tap/linux-mcp-server" \
    && logged "brew install --cask ublue-os/tap/goose-linux" \
    && logged "systemctl --user enable sterenn-llmman.service" \
    && logged "systemctl --user restart sterenn-llmman.service" \
    && grep -qxF "step=ready" "${state}/state" \
    && [[ "$(< "${state}/model")" == "${qwen}" ]]; } \
    && ok || fail "ai setup: ${output} $(tr '\n' ';' < "${LOG}")"
# (a key only this account reads, the same until the person logs out)
key="$(< "${key_file}")"
[[ "${key}" =~ ^[0-9a-f]{64}$ && "$(stat -c %a "${key_file}")" == 600 ]] \
    && ok || fail "ai setup: the model server's key ($(stat -c %a "${key_file}"))"
# (the download's progress: its two parts summed, then ready)
grep -q '"keep_alive":0' "${LOG}" && ok || fail "ai setup: the model was not started once"
# Another model: the one before goes. What Homebrew already had stays
printf '%s\n' llmman linux-mcp-server goose-linux > "${T}/brewed"
ai setup granite4.2:8b-q4_K_M
{ [[ "${status}" == 0 ]] && logged "api delete {\"model\":\"${qwen}\"}" \
    && ! grep -q "^brew install" "${LOG}"; } \
    && ok || fail "ai setup of another model: $(tr '\n' ';' < "${LOG}")"
# A download that fails says so, for Tools
ai FAILING=pull setup ministral-3:14b-instruct-q4_K_M
{ [[ "${status}" == 1 ]] && grep -qxF "step=failed" "${state}/state" \
    && grep -qxF "error=download" "${state}/state"; } \
    && ok || fail "ai setup with a failed download: ${status} $(tr '\n' ';' < "${state}/state")"
ai FAILING=generate setup granite4.2:8b-q4_K_M
grep -qxF "error=start" "${state}/state" && ok || fail "ai setup: a model that does not start"
# Not a model's reference, or not an x86_64 computer: nothing installed
refused() { # what was asked
    { [[ "${status}" == 1 ]] && ! grep -q "^brew install\|^systemctl" "${LOG}"; } \
        && ok || fail "ai $1: $(tr '\n' ';' < "${LOG}")"
}
ai setup 'x","stream":false'
refused "setup with a quote"
ai MACHINE=aarch64 setup granite4.2:8b-q4_K_M
refused "setup on aarch64"
# Goose: its own profile, the local model, only the read-only tools
ai setup granite4.2:8b-q4_K_M
ai open
config="${T}/ai-home/.local/share/sterenn-ai/goose/config/config.yaml"
{ [[ "${status}" == 0 ]] && logged "goose-desktop root=${T}/ai-home/.local/share/sterenn-ai/goose keyring=1 key=${key}" \
    && grep -qxF "GOOSE_MODEL: granite4.2:8b-q4_K_M" "${config}" \
    && logged "systemctl --user start sterenn-llmman.service" \
    && grep -qxF "OPENAI_HOST: http://127.0.0.1:17434" "${config}" \
    && grep -qxF "      LINUX_MCP_HOST_MODE: local-only" "${config}" \
    && python3 -I -c 'import sys
text = open(sys.argv[1]).read()
developer = text.split("  developer:")[1].split("\n  linux-mcp-server:")[0]
sys.exit("enabled: false" not in developer or "- FIXED" not in text)' "${config}"; } \
    && ok || fail "ai open: ${output} $(tr '\n' ';' < "${LOG}")"
# The model server: for the holder of the key, without its terminal, also
# in an account set up before it had a key
ai serve
logged "llmman serve host=http://127.0.0.1:17434 shell=0 history=1 key=${key}" \
    && ok || fail "ai serve: ${output} $(tr '\n' ';' < "${LOG}")"
rm "${key_file}"
echo "an older version's" > "${state}/key"
ai serve
new="$(< "${key_file}")"
{ [[ "${new}" != "${key}" && ! -e "${state}/key" ]] \
    && logged "llmman serve host=http://127.0.0.1:17434 shell=0 history=1 key=${new}"; } \
    && ok || fail "ai serve without a key: ${output} $(tr '\n' ';' < "${LOG}")"
# A damaged key: another one, which the server is started again with
echo "not a key" > "${key_file}"
ai open
key="$(< "${key_file}")"
{ [[ "${status}" == 0 && "${key}" =~ ^[0-9a-f]{64}$ ]] && grep -q "^goose-desktop .*key=${key}$" "${LOG}" \
    && logged "systemctl --user restart sterenn-llmman.service"; } \
    && ok || fail "ai open with a damaged key: ${output} $(tr '\n' ';' < "${LOG}")"
# A program of another account holds the port: it never gets the key, and
# the key changes, as Goose may have given it
listens 4242
for asked in "setup granite4.2:8b-q4_K_M" open; do
    # shellcheck disable=SC2086 # the command's words
    ai ${asked}
    { [[ "${status}" == 1 ]] && ! grep -q "^api\|^goose" "${LOG}"; } \
        && ok || fail "ai ${asked} with the port taken: ${output} $(tr '\n' ';' < "${LOG}")"
done
grep -qxF "error=server" "${state}/state" && ok || fail "ai setup with the port taken: $(tr '\n' ';' < "${state}/state")"
ai serve
{ [[ "${status}" == 1 && ! -e "${key_file}" ]] && ! grep -q "^llmman" "${LOG}"; } \
    && ok || fail "ai serve with the port taken: ${output} $(tr '\n' ';' < "${LOG}")"
listens "${UID}"
# Remove: the model, the server, and only what setup installed
printf '%s\n' "formula llmman" "cask goose-linux" > "${state}/installed"
mkdir -p "${T}/ai-home/.local/share/llmman/store"
ai remove
{ [[ "${status}" == 0 ]] && logged 'api delete {"model":"granite4.2:8b-q4_K_M"}' \
    && logged "systemctl --user disable --now sterenn-llmman.service" \
    && logged "brew uninstall --formula llmman" && logged "brew uninstall --cask goose-linux" \
    && ! grep -q "brew uninstall --formula linux-mcp-server" "${LOG}" \
    && [[ ! -e "${state}" && ! -e "${key_file}" && ! -e "${T}/ai-home/.local/share/llmman" \
        && ! -e "${T}/ai-home/.local/share/sterenn-ai" ]]; } \
    && ok || fail "ai remove: ${output} $(tr '\n' ';' < "${LOG}")"

# --- sterenn-dev-containers: VS Code's development containers with Podman ---
DEV="${T}/dev-home"
code="${DEV}/.config/Code/User/settings.json"
dev_containers() { run HOME="${DEV}" STERENN_BREW_PREFIX="${T}/brew" "${LIBEXEC}/sterenn-dev-containers"; }
# Usage: code_has <jq filter> <what it is>
code_has() {
    { [[ "${status}" == 0 ]] && jq -e "$1" "${code}" >/dev/null 2>&1; } \
        && ok || fail "dev containers: $2: ${output} $(cat "${code}" 2>&1)"
}
dev_containers
{ [[ "${status}" == 0 && ! -e "${DEV}/.config" ]]; } \
    && ok || fail "dev containers: settings written without an editor: ${output}"
mkdir -p "${T}/brew/Caskroom/visual-studio-code-linux"
dev_containers
code_has '. == {"dev.containers.dockerPath": "podman"}' "no settings yet"
echo '{"editor.fontSize": 15, "files.autoSave": "off"}' > "${code}"
chmod 600 "${code}"
dev_containers
code_has '."editor.fontSize" == 15 and ."files.autoSave" == "off" and ."dev.containers.dockerPath" == "podman"' \
    "the other settings"
[[ "$(stat -c %a "${code}")" == 600 ]] && ok || fail "dev containers: the settings' mode changed"
echo '{"dev.containers.dockerPath": "docker"}' > "${code}"
dev_containers
code_has '."dev.containers.dockerPath" == "docker"' "a choice already made"
printf '{\n    // mine\n    "editor.fontSize": 15\n}\n' > "${code}"
cp "${code}" "${T}/commented"
dev_containers
{ [[ "${status}" == 0 && "${output}" == *"has comments"* ]] && cmp -s "${code}" "${T}/commented"; } \
    && ok || fail "dev containers: settings with comments: ${output}"
echo '{"editor.fontSize": 15}' > "${code}"
chmod 400 "${code}"
dev_containers
{ [[ "${status}" == 0 && "${output}" == *"read-only"* && "$(ls "${code%/*}")" == settings.json ]] \
    && jq -e 'has("dev.containers.dockerPath") | not' "${code}" >/dev/null; } \
    && ok || fail "dev containers: read-only settings: ${output} $(ls "${code%/*}")"

# --- 30-docker-podman.sh: docker over Podman, with Homebrew's plugins --------
# (the versions already run, from Universal Blue's library: files here)
printf '%s\n' 'version-script-check() { [[ ! -e "${HOME}/done-$1" ]]; }' \
    'version-script-commit() { touch "${HOME}/done-$1"; }' > "${T}/libsetup.sh"
sed "s|^source .*|source ${T}/libsetup.sh|" \
    system_files/usr/share/ublue-os/user-setup.hooks.d/30-docker-podman.sh > "${T}/docker-podman.sh"
plugins=/home/linuxbrew/.linuxbrew/lib/docker/cli-plugins
# Usage: docker_has <account> <jq filter> <what it is>
docker_has() {
    run HOME="${T}/$1" bash "${T}/docker-podman.sh"
    { [[ "${status}" == 0 && "$(stat -c %a "${T}/$1/.docker/config.json")" == 600 ]] \
        && jq -e --arg plugins "${plugins}" "$2" "${T}/$1/.docker/config.json" >/dev/null; } \
        && ok || fail "docker over Podman: $3: ${output} $(cat "${T}/$1/.docker/config.json" 2>&1)"
}
mkdir -p "${T}/docker-new" "${T}/docker-own/.docker"
docker_has docker-new '. == {currentContext: "podman", cliPluginsExtraDirs: [$plugins]}' "a new account"
# An account that went back to a real Docker, with a registry's password
touch "${T}/docker-own/done-docker-podman"
echo '{"auths": {"registry.example": {}}, "cliPluginsExtraDirs": ["/opt/plugins"]}' > "${T}/docker-own/.docker/config.json"
chmod 600 "${T}/docker-own/.docker/config.json"
docker_has docker-own '. == {auths: {"registry.example": {}}, cliPluginsExtraDirs: ["/opt/plugins", $plugins]}' \
    "an account's own settings"

# --- 20-framework.sh: Framework's tool and wallpapers, by the account that has
# Homebrew, and the sound of the Framework Desktop in each one
brew="${T}/linuxbrew/.linuxbrew"
sed -e "s|^source .*|source ${T}/libsetup.sh|; s|/sys/devices/virtual/dmi/id/|${T}/dmi/|" \
    -e "s|=/home/|=${T}/|; s|=/usr/share/|=${PWD}/system_files/usr/share/|" \
    system_files/usr/share/ublue-os/user-setup.hooks.d/20-framework.sh > "${T}/framework.sh"
mkdir -p "${T}/dmi" "${brew}/bin"
printf '#!/usr/bin/bash\n%s\n' 'if [[ "$1" == shellenv ]]; then echo "export PATH=\"${0%/*}:${PATH}\""; exit; fi' \
    'echo "brew $*" >> "${LOG}"' '[[ -z "${OFFLINE:-}" && -f "${2#--file=}" ]]' > "${brew}/bin/brew"
chmod +x "${brew}/bin/brew"
# Usage: framework <account> <what it is> <exit status> <what Homebrew installs>
framework() {
    mkdir -p "${T}/$1"
    run HOME="${T}/$1" bash "${T}/framework.sh"
    [[ "${status}" == "$3" && "$(cat "${LOG}")" == "$4" ]] && ok || fail "framework hook, $2: ${status}, ${output}, $(cat "${LOG}")"
}
sound() { [[ -f "${T}/$1/.config/wireplumber/wireplumber.conf.d/51-framework-desktop.conf" ]]; }
bundle="brew bundle --file=${PWD}/system_files/usr/share/ublue-os/oem/Framework/packages.Brewfile"
framework fw-other "no maker" 0 ""
echo "Framework Desktop" > "${T}/dmi/product_name"
echo LENOVO > "${T}/dmi/chassis_vendor"
framework fw-other "another maker" 0 ""
! sound fw-other && ok || fail "framework hook: another maker gets its sound"
echo Framework > "${T}/dmi/chassis_vendor"
OFFLINE=1 framework fw-owner "without a network" 1 "${bundle}"
framework fw-owner "at the next login" 0 "${bundle}"
sound fw-owner && ok || fail "framework hook: no sound setting for the Framework Desktop"
framework fw-owner "once done" 0 ""
echo "Laptop 13" > "${T}/dmi/product_name"
framework fw-laptop "a laptop" 0 "${bundle}"
! sound fw-laptop && ok || fail "framework hook: a laptop gets the Desktop's sound"
# Root writes everywhere: only checked as someone else, as on GitHub
if ((EUID != 0)); then
    chmod a-w "${brew}"
    framework fw-child "an account that does not have Homebrew" 0 ""
    chmod u+w "${brew}"
else
    echo "framework hook: an account without Homebrew is not checked as root"
fi
mv "${brew}" "${brew}.aside"
framework fw-child "before Homebrew is there" 0 ""

# --- sterenn-games-folder: the Games folder, and the launchers sent there ----
# xdg-user-dirs-update --set records a folder. Flatpak keeps in the app's
# override the folders it must not see, as Flatpak does
stub xdg-user-dirs-update '[[ "${1:-}" != --set ]] || printf "XDG_%s_DIR=\"\$HOME/%s\"\n" "$2" "${3#"${HOME}/"}" >> "${HOME}/.config/user-dirs.dirs"'
stub flatpak 'if [[ "$1 $2" == "override --user" && "$3" == --nofilesystem=* ]]; then
    mkdir -p "${HOME}/.local/share/flatpak/overrides"
    printf "[Context]\nfilesystems=!%s;\n" "${3#--nofilesystem=}" > "${HOME}/.local/share/flatpak/overrides/$4"
fi'
games() { # home, variables of the locale
    local home="$1"
    shift
    mkdir -p "${home}/.config"
    run HOME="${home}" XDG_DATA_HOME="${home}/.local/share" "$@" "${LIBEXEC}/sterenn-games-folder"
}
files() { # every file of the home, with its content
    find "$1" -type f -print0 | sort -z | xargs -0 md5sum
}
heroic_moved() { # home, folder of Heroic, the store's settings it should have
    local heroic="$1/.var/app/com.heroicgameslauncher.hgl/config/heroic"
    jq -e --arg d "$2" '.version == "v0" and .defaultSettings == {defaultInstallPath: $d,
        defaultWinePrefixDir: ($d + "/Prefixes"), defaultWinePrefix: ($d + "/Prefixes"),
        winePrefix: ($d + "/Prefixes/shared")}' "${heroic}/config.json" > /dev/null \
        && jq -e --argjson s "$3" '.settings == $s' "${heroic}/store/config.json" > /dev/null
}
# A new account in French: Jeux, given to the launchers. Heroic, Lutris and
# Bottles sent there before they ever start, no Games folder
home="${T}/games-fr"
games "${home}" LANG=fr_FR.UTF-8
{ [[ "${status}" == 0 && -d "${home}/Jeux" && ! -e "${home}/Games" ]] \
    && grep -qxF 'XDG_GAMES_DIR="$HOME/Jeux"' "${home}/.config/user-dirs.dirs" \
    && logged "flatpak override --user --filesystem=~/Jeux com.heroicgameslauncher.hgl" \
    && logged "flatpak override --user --nofilesystem=~/Games/Heroic com.heroicgameslauncher.hgl" \
    && logged "flatpak override --user --nofilesystem=~/Games/umu com.usebottles.bottles" \
    && heroic_moved "${home}" "${home}/Jeux/Heroic" "{\"defaultInstallPath\": \"${home}/Jeux/Heroic\"}" \
    && [[ "$(cat "${home}/.var/app/net.lutris.Lutris/data/lutris/system.yml")" \
        == "system:"$'\n'"  game_path: '${home}/Jeux'" ]]; } \
    && ok || fail "games folder in French: ${output} $(tr '\n' ';' < "${LOG}")"
# The next login changes nothing
before="$(files "${home}")"
games "${home}" LANG=fr_FR.UTF-8
{ [[ "${status}" == 0 && "$(files "${home}")" == "${before}" ]] && ! grep -q '^flatpak' "${LOG}"; } \
    && ok || fail "games folder, next login: $(tr '\n' ';' < "${LOG}")"
# Heroic and Lutris started before: Heroic's defaults move, a folder the user
# chose stays. Lutris keeps its settings. The empty launcher folders go
home="${T}/games-started"
mkdir -p "${home}/.config" "${home}/Jeux" "${home}/Games/Heroic/Prefixes/default" "${home}/Games/umu" \
    "${home}/.var/app/com.heroicgameslauncher.hgl/config/heroic/store" "${home}/.var/app/net.lutris.Lutris/config/lutris"
echo 'XDG_GAMES_DIR="$HOME/Jeux"' > "${home}/.config/user-dirs.dirs"
old="${home}/Games/Heroic"
jq -n --arg d "${old}" '{defaultSettings: {defaultInstallPath: $d, defaultWinePrefixDir: "/mnt/prefixes",
    defaultWinePrefix: ($d + "/Prefixes"), winePrefix: ($d + "/Prefixes/shared"), language: "en"}, version: "v0"}' \
    > "${home}/.var/app/com.heroicgameslauncher.hgl/config/heroic/config.json"
printf '{\n\t"userHome": "%s",\n\t"theme": "midnightMirage"\n}\n' "${home}" \
    > "${home}/.var/app/com.heroicgameslauncher.hgl/config/heroic/store/config.json"
printf 'system:\n  disable_runtime: true\n' > "${home}/.var/app/net.lutris.Lutris/config/lutris/system.yml"
games "${home}" LANG=fr_FR.UTF-8
heroic="${home}/.var/app/com.heroicgameslauncher.hgl/config/heroic"
{ [[ "${status}" == 0 && ! -e "${home}/Games" && ! -e "${home}/.var/app/net.lutris.Lutris/data" ]] \
    && jq -e --arg d "${home}/Jeux/Heroic" '.defaultSettings == {defaultInstallPath: $d, defaultWinePrefixDir: "/mnt/prefixes",
        defaultWinePrefix: ($d + "/Prefixes"), winePrefix: ($d + "/Prefixes/shared"), language: "en"}' \
        "${heroic}/config.json" > /dev/null \
    && jq -e --arg h "${home}" '. == {userHome: $h, theme: "midnightMirage",
        settings: {defaultInstallPath: ($h + "/Jeux/Heroic")}}' "${heroic}/store/config.json" > /dev/null \
    && [[ "$(cat "${home}/.var/app/net.lutris.Lutris/config/lutris/system.yml")" \
        == "system:"$'\n'"  game_path: '${home}/Jeux'"$'\n'"  disable_runtime: true" ]]; } \
    && ok || fail "games folder after the launchers started: ${output} $(tr '\n' ';' < "${LOG}")"
# Games already in ~/Games: nothing moves, nothing is hidden
home="${T}/games-installed"
mkdir -p "${home}/.config" "${home}/Jeux" "${home}/Games/Heroic/Celeste"
touch "${home}/Games/Heroic/Celeste/Celeste.exe"
echo 'XDG_GAMES_DIR="$HOME/Jeux"' > "${home}/.config/user-dirs.dirs"
before="$(files "${home}")"
games "${home}" LANG=fr_FR.UTF-8
{ [[ "${status}" == 0 && "$(files "${home}")" == "${before}" && ! -e "${home}/.var" ]] \
    && ! grep -q '^flatpak' "${LOG}"; } \
    && ok || fail "games folder with games in ~/Games: $(tr '\n' ';' < "${LOG}")"
# An empty Games folder the user made stays. A game_path Lutris was given too
home="${T}/games-own"
mkdir -p "${home}/.config" "${home}/Jeux" "${home}/Games" "${home}/.var/app/net.lutris.Lutris/data/lutris"
echo 'XDG_GAMES_DIR="$HOME/Jeux"' > "${home}/.config/user-dirs.dirs"
printf 'system:\n  game_path: /mnt/jeux\n' > "${home}/.var/app/net.lutris.Lutris/data/lutris/system.yml"
games "${home}" LANG=fr_FR.UTF-8
{ [[ "${status}" == 0 && -d "${home}/Games" ]] \
    && [[ "$(cat "${home}/.var/app/net.lutris.Lutris/data/lutris/system.yml")" == $'system:\n  game_path: /mnt/jeux' ]]; } \
    && ok || fail "games folder: the user's own Games folder or Lutris folder changed"
# Dutch and Polish get their own name too
for pair in nl_NL:Spellen pl_PL:Gry; do
    home="${T}/games-${pair%%:*}"
    games "${home}" LANG="${pair%%:*}.UTF-8"
    { [[ "${status}" == 0 && -d "${home}/${pair#*:}" && ! -e "${home}/Games" ]] \
        && grep -qxF "XDG_GAMES_DIR=\"\$HOME/${pair#*:}\"" "${home}/.config/user-dirs.dirs"; } \
        && ok || fail "games folder in ${pair%%:*}: ${output} $(tr '\n' ';' < "${LOG}")"
done
# In English, or a language the site does not have, the launchers' own
# ~/Games is the folder: nothing to point them at
for lang in en_US sv_SE; do
    home="${T}/games-${lang}"
    games "${home}" LANG="${lang}.UTF-8"
    { [[ "${status}" == 0 && -d "${home}/Games" && ! -e "${home}/.var" ]] \
        && grep -qxF 'XDG_GAMES_DIR="$HOME/Games"' "${home}/.config/user-dirs.dirs" \
        && ! grep -q nofilesystem "${LOG}"; } \
        && ok || fail "games folder in ${lang}: ${output} $(tr '\n' ';' < "${LOG}")"
done

# --- sterenn-parental-rules-move: the rules of older images, from /etc ------
sed -e "s|^OLD=.*|OLD=${T}/rules-old|" -e "s|^NEW=.*|NEW=${T}/rules|" \
    "${LIBEXEC}/sterenn-parental-rules-move" > "${T}/rules-move"
mkdir -p "${T}/rules-old" "${T}/rules"
head -c 9000 /dev/zero | tr '\0' ' ' > "${T}/rules-old/lea.json"
echo old > "${T}/rules-old/paul.json"
echo new > "${T}/rules/paul.json"
echo new > "${T}/rules-old/tom.json"
echo old > "${T}/rules/tom.json"
touch -d "2 days ago" "${T}/rules-old/paul.json" "${T}/rules/tom.json" "${T}/rules-old/lea.json"
cp -a "${T}/rules-old/lea.json" "${T}/lea.json"
# A disk with room for a part of the first file only: nothing is lost
status=0
(trap '' XFSZ; ulimit -f 4; bash "${T}/rules-move") >/dev/null 2>&1 || status=$?
{ [[ "${status}" != 0 && ! -e "${T}/rules/lea.json" ]] && cmp -s "${T}/lea.json" "${T}/rules-old/lea.json"; } \
    && ok || fail "rules move, disk full (${status}): $(ls -l "${T}/rules" "${T}/rules-old")"
# Room again: the newer copy of each, with its own date, on the disk before
# the old one goes
stub sync 'exec sync "$@"'
sed -i "s|exec sync|exec $(command -v sync)|" "${STUBS}/sync"
run bash "${T}/rules-move"
{ [[ "${status}" == 0 && ! -e "${T}/rules-old" && "$(cat "${T}/rules/paul.json" "${T}/rules/tom.json")" == $'new\nnew' ]] \
    && cmp -s "${T}/lea.json" "${T}/rules/lea.json" && [[ ! "${T}/rules/lea.json" -nt "${T}/lea.json" ]] \
    && [[ "$(find "${T}/rules" -type f | wc -l)" == 3 ]] \
    && [[ "$(head -n 2 "${LOG}")" == "sync ${T}/rules/lea.json.moving"$'\n'"sync ${T}/rules" ]]; } \
    && ok || fail "rules move, room again (${status}): $(ls -l "${T}/rules")"
# Every file, hidden ones too, to a folder made for them. What is no file
# stays, a link is not followed
rm -r "${T}/rules"
mkdir -p "${T}/rules-old/folder"
ln -s "${T}/lea.json" "${T}/rules-old/a-link.json"
echo hidden > "${T}/rules-old/.hidden"
echo rules > "${T}/rules-old/tom.json"
run bash "${T}/rules-move"
{ [[ "${status}" == 0 && "$(ls -A "${T}/rules")" == $'.hidden\ntom.json' ]] \
    && [[ "$(ls -A "${T}/rules-old")" == $'a-link.json\nfolder' && "$(stat -c %a "${T}/rules")" == 755 ]]; } \
    && ok || fail "rules move, what is there (${status}): $(ls -lA "${T}/rules" "${T}/rules-old")"
rm "${STUBS}/sync"

# --- sterenn-user-defaults: the installer's keyboard and clock ---------------
# marie has an account made on Sterenn OS, paul one from another system
U="${T}/users"
sed -e "s|/etc/X11/xorg.conf.d/00-keyboard.conf|${U}/keyboard.conf|g" \
    -e "s|/etc/vconsole.conf|${U}/vconsole.conf|g; s|/etc/locale.conf|${U}/locale.conf|g" \
    -e "s|/usr/share/systemd/kbd-model-map|${U}/map|g; s|^configure /etc/skel$|configure ${U}/skel|" \
    -e "s#\"\${home}\" == /home/\* || #\"\${home}\" == ${U}/home/* || #" \
    "${LIBEXEC}/sterenn-user-defaults" > "${T}/sterenn-user-defaults"
chmod +x "${T}/sterenn-user-defaults"
stub getent "accounts=(
    \"root:x:0:0:root:/root:/bin/bash\" \"cosmic-greeter:x:980:980::${U}/greeter:/sbin/nologin\"
    \"marie:x:1000:1000:Marie:${U}/home/marie:/bin/bash\" \"paul:x:1001:1001:Paul:${U}/home/paul:/bin/bash\"
    \"tom:x:1002:1002:Tom:${U}/home/gone:/bin/bash\" \"demo:x:990:990:A service:${U}/home/runner:/sbin/nologin\"
    \"box:x:60000:60000:A container:${U}/home/runner:/bin/bash\" \"away:x:1003:1003:Away:${U}/elsewhere:/bin/bash\")"'
printf "%s\n" "${accounts[@]}" | grep "^${2:-}"'
# As runuser does: -u account -- command
stub runuser '[[ "$2" != "${REFUSED:-}" ]] || exit 1; shift 3; exec "$@"'
XKB=.config/cosmic/com.system76.CosmicComp/v1/xkb_config
CLOCK=.config/cosmic/com.system76.CosmicAppletTime/v1
# The homes, then what the installer wrote: keyboard.conf, vconsole.conf, locale.conf
installed() {
    rm -rf "${U}"
    mkdir -p "${U}"/{skel,greeter,elsewhere,home/{marie/.config/sterenn,paul,runner}}
    printf '%s\n' "# console layout model variant options" "fr_CH ch pc105 fr terminate:ctrl_alt_bksp" \
        "us us pc105+inet - terminate:ctrl_alt_bksp" "de-nodeadkeys de pc105 nodeadkeys -" > "${U}/map"
    [[ -z "$1" ]] || printf 'Section "InputClass"\n        Option "XkbLayout" "%s"\n        Option "XkbVariant" "%s"\nEndSection\n' \
        "${1% *}" "${1#* }" > "${U}/keyboard.conf"
    [[ -z "$2" ]] || echo "KEYMAP=\"$2\"" > "${U}/vconsole.conf"
    [[ -z "$3" ]] || echo "LANG=$3" > "${U}/locale.conf"
}
layout() { sed -n 's/^ *\(layout\|variant\|options\): \(.*\),$/\2/p' "$1/${XKB}" 2>/dev/null | tr '\n' ' '; }
defaults() { # what is tested, the keyboard, the clock and the week that marie, paul and new accounts get
    local home
    [[ "${status}" == 0 ]] && ok || fail "defaults, $1: ${output}"
    for home in "${U}/home/marie" "${U}/home/paul" "${U}/skel"; do
        [[ "$(layout "${home}")|$(cat "${home}/${CLOCK}/military_time" 2>/dev/null)|$(cat "${home}/${CLOCK}/first_day_of_week" 2>/dev/null)" == "$2" ]] \
            && ok || fail "defaults, $1, ${home##*/}: $(layout "${home}"), $(ls "${home}/${CLOCK}" 2>&1)"
    done
}
installed "ch fr" "" fr_CH.UTF-8
run "${T}/sterenn-user-defaults"
defaults "Swiss French" '"ch" "fr" None |true|0'
[[ "${output}" == "A first steps tour for an account that comes from another system" ]] \
    && ok || fail "defaults, what is said: ${output}"
[[ "$(stat -c %a "${U}/home/paul/.config")" == 700 ]] && ok || fail "defaults: paul's settings are open to others"
[[ "$(layout "${U}/greeter")" == '"ch" "fr" None ' && ! -e "${U}/greeter/${CLOCK}" ]] \
    && ok || fail "defaults, login screen: $(layout "${U}/greeter")"
[[ ! -e "${U}/home/runner/.config" && ! -e "${U}/home/gone" && ! -e "${U}/elsewhere/.config" ]] && ok || fail "defaults: a service or an account without a home got settings"
# The tour opens for paul alone, and only once
[[ -e "${U}/home/paul/.config/sterenn/first-steps-pending" && -e "${U}/home/paul/.config/cosmic-initial-setup-done" \
    && -z "$(ls "${U}/home/marie/.config/sterenn")" ]] && ok || fail "defaults: the first steps tour is not for paul alone"
rm "${U}/home/paul/.config/sterenn/first-steps-pending"
# Next start: what a person has set stays, an empty file (a power cut) is
# written again, and a link is left alone. The login screen follows the system
echo "(layout: \"pl\")" > "${U}/home/marie/${XKB}"
echo false > "${U}/home/marie/${CLOCK}/military_time"
: > "${U}/home/paul/${XKB}"
rm "${U}/home/paul/${CLOCK}/military_time"
ln -s "${U}/planted" "${U}/home/paul/${CLOCK}/military_time"
sed -i 's/"ch"/"be"/; s/"fr"/""/' "${U}/keyboard.conf"
run "${T}/sterenn-user-defaults"
[[ "${status}" == 0 && -z "${output}" && "$(cat "${U}/home/marie/${XKB}")" == '(layout: "pl")' && "$(cat "${U}/home/marie/${CLOCK}/military_time")" == false ]] \
    && ok || fail "defaults changed what marie had set: ${output}"
[[ "$(layout "${U}/home/paul")" == '"be" "" None ' && ! -e "${U}/home/paul/.config/sterenn/first-steps-pending" \
    && -L "${U}/home/paul/${CLOCK}/military_time" && ! -e "${U}/planted" ]] \
    && ok || fail "defaults, next start of paul: $(layout "${U}/home/paul")"
[[ "$(layout "${U}/greeter")" == '"be" "" None ' ]] && ok || fail "defaults, login screen after a change: $(layout "${U}/greeter")"
# Only the console's keyboard is known
installed "" fr_CH de_DE.UTF-8
run "${T}/sterenn-user-defaults"
defaults "console keyboard" '"ch" "fr" Some("terminate:ctrl_alt_bksp") |true|0'
installed "" de-nodeadkeys de_DE.UTF-8
run "${T}/sterenn-user-defaults"
defaults "console keyboard without options" '"de" "nodeadkeys" None |true|0'
# A keyboard that systemd's map does not know, or no map
installed "" unknown de_DE.UTF-8
run "${T}/sterenn-user-defaults"
defaults "unknown console keyboard" '|true|0'
installed "" fr_CH de_DE.UTF-8
rm "${U}/map"
run "${T}/sterenn-user-defaults"
defaults "console keyboard without a map" '|true|0'
[[ "${output}" != *map* ]] && ok || fail "defaults without a map: ${output}"
# The keyboard's model and options, as the installer wrote them
installed "ch fr" "" fr_CH.UTF-8
sed -i '1a\        Option "XkbModel" "pc104"\n        Option "XkbOptions" "compose:ralt"' "${U}/keyboard.conf"
run "${T}/sterenn-user-defaults"
defaults "model and options" '"ch" "fr" Some("compose:ralt") |true|0'
grep -qF 'model: "pc104"' "${U}/skel/${XKB}" && ok || fail "defaults, model: $(cat "${U}/skel/${XKB}")"
# The United States: COSMIC's own settings are right. Then nothing known
installed "" us en_US.UTF-8
run "${T}/sterenn-user-defaults"
defaults "United States" '||'
installed "" "" ""
run "${T}/sterenn-user-defaults"
defaults "nothing known" '||'
# An account that cannot be written does not keep the next one waiting
installed "ch fr" "" fr_CH.UTF-8
run REFUSED=marie "${T}/sterenn-user-defaults"
[[ "${status}" == 0 && "${output}" == *"Account marie: could not apply"* && "$(layout "${U}/home/paul")" == '"ch" "fr" None ' ]] \
    && ok || fail "defaults, an account refused: ${output}"
# An account cannot keep the login screen waiting: not with a pipe in place of
# the file that is written, nor for ever in another way
installed "ch fr" "" fr_CH.UTF-8
mkdir -p "${U}/home/marie/${CLOCK}"
mkfifo "${U}/home/marie/${CLOCK}/military_time.tmp"
run timeout 5 "${T}/sterenn-user-defaults"
defaults "a pipe" '"ch" "fr" None |true|0'
stub runuser '[[ "$2" != "${WAITS:-}" ]] || exec tail -f /dev/null; shift 3; exec "$@"'
installed "ch fr" "" fr_CH.UTF-8
sed -i 's/timeout 30 /timeout 1 /' "${T}/sterenn-user-defaults"
run WAITS=marie timeout 5 "${T}/sterenn-user-defaults"
[[ "${status}" == 0 && "${output}" == *"Account marie: could not apply"* && "$(layout "${U}/home/paul")" == '"ch" "fr" None ' ]] \
    && ok || fail "defaults, an account that never ends: ${status}, ${output}"

# --- sterenn-clean: only what nothing uses, and the space freed --------------
stub flatpak
stub podman
stub docker
stub brew "[[ \"\$1\" != --prefix ]] || echo '${T}'"
stub pkexec 'exit "${PKEXEC:-0}"'
# 1 GB free, then 3.5 GB
stub df 'echo Avail; if [[ "$(grep -c "^df " "${LOG}")" == 1 ]]; then echo 1000000000; else echo "${AFTER:-3500000000}"; fi'
run "${LIBEXEC}/sterenn-clean"
{ [[ "${status}" == 0 && "${output}" == *"Freed: 2.5GB" ]] \
    && [[ "$(grep -v '^df ' "${LOG}")" == "$(printf '%s\n' "pkexec /usr/libexec/sterenn-tools-helper clean" \
        "flatpak uninstall --user --unused --noninteractive -y" "podman image prune -f" "docker info" \
        "docker image prune -f" "brew --prefix" "brew cleanup --prune=all")" ]]; } \
    && ok || fail "clean: ${output}, $(tr '\n' ';' < "${LOG}")"
# Docker is not for this account, a step fails, the password is not given
stub docker 'exit 1'
stub podman 'exit 1'
run PKEXEC=126 AFTER=900000000 "${LIBEXEC}/sterenn-clean"
{ [[ "${status}" == 126 && "${output}" == *"Nothing more to remove." ]] \
    && ! logged "docker image prune -f" && logged "brew cleanup --prune=all"; } \
    && ok || fail "clean, password not given: ${status}, ${output}, $(tr '\n' ';' < "${LOG}")"

# --- upload-iso.sh: the R2 total with both ISOs of the run at their new size --
# The bucket as it was before the promotion of 2026-12-06, the two new ISOs
# (sparse files of their real sizes). Each upload runs before the other's
UPLOAD="${PWD}/.github/scripts/upload-iso.sh"
printf '%s' '{"Contents":[{"Key":"sterenn-live-amd64.iso","Size":3688382622},
    {"Key":"sterenn-live-amd64.iso.sha256","Size":89},
    {"Key":"sterenn-live-amd64.iso.sha256.sigstore.json","Size":3200},
    {"Key":"sterenn-nvidia-live-amd64.iso","Size":4561719580},
    {"Key":"other.txt","Size":1000}]}' > "${T}/bucket.json"
stub aws '[[ "$1 $2" != "s3api list-objects-v2" ]] || cat "${T}/bucket.json"'
stub gh
stub cosign
stub sha256sum 'echo "0  $1"'
mkdir -p "${T}/isos" "${T}/sizes"
truncate -s 4150792350 "${T}/isos/sterenn-live-amd64.iso"
truncate -s 5024114972 "${T}/isos/sterenn-nvidia-live-amd64.iso"
echo 4150792350 > "${T}/sizes/sterenn-live-amd64.size"
echo 5024114972 > "${T}/sizes/sterenn-nvidia-live-amd64.size"
upload() { # ISO name, more arguments
    run AWS_ACCESS_KEY_ID=k AWS_SECRET_ACCESS_KEY=s R2_ACCOUNT_ID=a R2_BUCKET=b \
        COSIGN_PRIVATE_KEY=key GITHUB_WORKSPACE="${PWD}" GITHUB_SERVER_URL=s \
        GITHUB_REPOSITORY=r GITHUB_RUN_ID=1 "${UPLOAD}" "${T}/isos" "$@"
}
for iso in sterenn-live-amd64 sterenn-nvidia-live-amd64; do
    upload "${iso}" "${T}/sizes"
    { [[ "${status}" == 0 && "${output}" == *"R2 bucket after upload: 9.17 GB"* ]] \
        && logged "aws s3 cp --endpoint-url https://a.r2.cloudflarestorage.com --no-progress ${iso}.iso s3://b/${iso}.iso" \
        && ! grep -q '^gh ' "${LOG}"; } \
        && ok || fail "upload ${iso}: not 9.17 GB, or not uploaded (${output})"
done
# As the workflows call it: both folders relative to the working directory
cd "${T}"
run AWS_ACCESS_KEY_ID=k AWS_SECRET_ACCESS_KEY=s R2_ACCOUNT_ID=a R2_BUCKET=b \
    COSIGN_PRIVATE_KEY=key GITHUB_WORKSPACE="${OLDPWD}" GITHUB_SERVER_URL=s \
    GITHUB_REPOSITORY=r GITHUB_RUN_ID=1 "${UPLOAD}" isos sterenn-live-amd64 sizes
cd "${OLDPWD}"
[[ "${status}" == 0 && "${output}" == *"9.17 GB (with sterenn-live-amd64.iso, sterenn-nvidia-live-amd64.iso"* ]] \
    && ok || fail "upload with relative folders: ${output}"
# A sizes folder without this ISO's size: refused
upload sterenn-live-amd64 "${T}/no-sizes"
[[ "${status}" == 1 && "${output}" == *"holds no size for sterenn-live-amd64"* ]] \
    && ok || fail "upload with a missing sizes folder: ${output}"
# Without sizes: the other ISO at its size in the bucket
upload sterenn-live-amd64
[[ "${status}" == 0 && "${output}" == *"R2 bucket after upload: 8.71 GB"* ]] \
    && ok || fail "upload without sizes: ${output}"
# Over 9.5 GB: uploaded, with a warning issue
echo 4500000000 > "${T}/sizes/sterenn-nvidia-live-amd64.size"
upload sterenn-live-amd64 "${T}/sizes"
{ [[ "${status}" == 0 && "${output}" == *"8.65 GB"* ]]; } && ok || fail "upload at 8.65 GB: ${output}"
echo 5400000000 > "${T}/sizes/sterenn-nvidia-live-amd64.size"
upload sterenn-live-amd64 "${T}/sizes"
{ [[ "${status}" == 0 && "${output}" == *"9.55 GB"* ]] && grep -q '^gh issue create .*R2 bucket over 9.5 GB' "${LOG}" \
    && grep -q '^aws s3 cp ' "${LOG}"; } && ok || fail "upload at 9.55 GB: ${output}"
# Over 10 GB together: refused, nothing uploaded
echo 5900000000 > "${T}/sizes/sterenn-nvidia-live-amd64.size"
upload sterenn-live-amd64 "${T}/sizes"
{ [[ "${status}" == 1 && "${output}" == *"10.05 GB"* ]] && grep -q '^gh issue create .*over 10 GB' "${LOG}" \
    && ! grep -q '^aws s3 cp ' "${LOG}"; } && ok || fail "upload at 10.05 GB: ${output}"
# The same total before stable moves, from the sizes alone
room() {
    run AWS_ACCESS_KEY_ID=k AWS_SECRET_ACCESS_KEY=s R2_ACCOUNT_ID=a R2_BUCKET=b GITHUB_WORKSPACE="${PWD}" \
        GITHUB_SERVER_URL=s GITHUB_REPOSITORY=r GITHUB_RUN_ID=1 "${UPLOAD}" --check "$1"
}
room "${T}/sizes"
{ [[ "${status}" == 1 && "${output}" == *"10.05 GB"*"stable stays"* ]] && grep -q '^gh issue create .*over 10 GB' "${LOG}"; } \
    && ok || fail "room for 10.05 GB: ${output}"
echo 5400000000 > "${T}/sizes/sterenn-nvidia-live-amd64.size"
room "${T}/sizes"
{ [[ "${status}" == 0 && "${output}" == *"9.55 GB"* ]] && ! grep -qE '^(gh issue|aws s3 cp) ' "${LOG}"; } \
    && ok || fail "room for 9.55 GB: ${output}"
room "${T}/no-sizes"
[[ "${status}" == 1 && "${output}" == *"holds no size"* ]] && ok || fail "room without sizes: ${output}"
# A file that R2 refuses once is sent again, and the list of what it holds
# asked again. An ISO refused each time: its checksum does not replace the one
# that matches the ISO online
refuse() { # end of the command, times
    echo "$2" > "${T}/refusals"
    stub aws 'left="$(< "${T}/refusals")"
if [[ "$*" == *"'"$1"'" ]] && (( left > 0 )); then echo $((left - 1)) > "${T}/refusals"; exit 1; fi
[[ "$1 $2" != "s3api list-objects-v2" ]] || cat "${T}/bucket.json"'
}
sent() { sed -n 's/^aws s3 cp .* s3:\/\/b\/sterenn-live-amd64//p' "${LOG}" | tr '\n' ' '; }
sent_with() { # end of the command, times, exit status, files sent
    refuse "$1" "$2"
    upload sterenn-live-amd64
    [[ "${status}" == "$3" && "$(sent)" == "${4:+$4 }" ]] \
        && ok || fail "upload with $1 refused $2 times: ${status}, $(sent)"
}
sent_with .iso 1 0 ".iso .iso .iso.sha256.sigstore.json .iso.sha256"
sent_with .iso.sha256.sigstore.json 1 0 ".iso .iso.sha256.sigstore.json .iso.sha256.sigstore.json .iso.sha256"
sent_with .iso.sha256 1 0 ".iso .iso.sha256.sigstore.json .iso.sha256 .iso.sha256"
sent_with .iso 3 1 ".iso .iso .iso"
sent_with "--output json" 1 0 ".iso .iso.sha256.sigstore.json .iso.sha256"
sent_with "--output json" 3 1 ""

# --- english_only.py: the texts of a COSMIC program left in English ---
for language in en de es fr it nl pl pt-BR; do
    mkdir -p "${T}/i18n/${language}"
    printf 'open = x\nitems = { $n ->\n    [one] a\n   *[other] b\n}\n' > "${T}/i18n/${language}/app.ftl"
done
run python3 -I build_files/english_only.py "${T}/i18n"
[[ "${status}" == 0 && -z "${output}" ]] && ok || fail "COSMIC texts all translated: ${output}"
echo 'copy-to = Copy to' >> "${T}/i18n/en/app.ftl"
for language in de fr nl pl pt-BR; do echo 'copy-to = x' >> "${T}/i18n/${language}/app.ftl"; done
rm "${T}/i18n/it/app.ftl"
run python3 -I build_files/english_only.py "${T}/i18n"
[[ "${status}" == 0 && "${output}" == "::warning::app.ftl, in English only (es): copy-to
::warning::app.ftl, in English only (it): copy-to items open" ]] \
    && ok || fail "COSMIC texts in English only: ${output}"
run python3 -I build_files/english_only.py "${T}/none"
[[ "${status}" == 1 ]] && ok || fail "COSMIC texts, folder missing: ${output}"

# --- ujust: the recipes that change the system's versions ---
# The body of a recipe, with its {{ argument }}
recipe() { # file, recipe, argument
    awk -v name="$2" '$0 ~ "^" name "[ :]" { body = 1; next } body && /^[^ ]/ { exit } body { sub(/^    /, ""); print }' \
        "system_files/usr/share/ublue-os/just/$1.just" | sed "s|{{ [A-Za-z]* }}|${3:-}|" > "${T}/recipe"
    [[ -s "${T}/recipe" ]] || fail "$1.just has no recipe $2"
}
bootc="/usr/libexec/sterenn-bootc upgrade"
helper="/usr/libexec/sterenn-updates-helper"
# (FAILING="bootc", "flatpak". $WORKING: a service at work, $LAYERED: packages
# added to the image)
stub sudo '[[ "$1" != */sterenn-bootc || " ${FAILING:-} " != *" bootc "* ]] || exit 7'
stub systemctl 'case "$1" in
    is-active) [[ "$2" == "${WORKING:-}" ]] && echo "${STATE:-activating}" || { echo inactive; exit 3; } ;;
    is-enabled) exit "${TIMER_OFF:-0}" ;;
esac'
stub flatpak '[[ "$1" != remotes ]] || echo "flathub system,user"
[[ "$1" != update || " ${FAILING:-} " != *" flatpak "* ]] || exit 9'
stub rpm-ostree 'if [[ "$2" == --json ]]; then
    printf "{\"deployments\": [{\"booted\": true, \"version\": \"45.20261127\", \"container-image-reference\": \"ostree-image-signed:docker://ghcr.io/sterenn-os/sterenn:%s\"}]}" "${TAG:-stable}"
else echo "${LAYERED:-}"; fi'
stub gum 'echo "${CHOICE:-Cancel}"'
recipe update update
update() { # what, exit status, the lines of the log that matter [VAR=value...]
    run "${@:4}" bash "${T}/recipe"
    [[ "${status}" == "$2" && "$(grep -E '^(sudo|flatpak update)' "${LOG}" | paste -sd,)" == "$3" ]] \
        && ok || fail "ujust update, $1: exit ${status}, $(tr '\n' ';' < "${LOG}") ${output}"
}
apps="flatpak update -y,flatpak update --user -y"
update "all of it" 0 "sudo ${bootc},${apps}"
update "the system fails" 7 "sudo ${bootc},${apps}" FAILING=bootc
update "the apps fail" 9 "sudo ${bootc},${apps}" FAILING=flatpak
update "packages added to the image" 1 "${apps}" LAYERED="Layered packages: vim"
# (a service that ends by itself is never "active" while it works)
for service in uupd.service uupd-manual.service; do
    update "${service} at work" 1 "" WORKING="${service}"
    update "${service} active" 1 "" WORKING="${service}" STATE=active
done
for choice in enable:on disable:off; do
    recipe apps toggle-updates "${choice%:*}"
    run bash "${T}/recipe"
    [[ "${status}" == 0 && "$(cat "${LOG}")" == "sudo ${helper} automatic ${choice#*:}" ]] \
        && ok || fail "ujust toggle-updates ${choice%:*}: ${status} $(cat "${LOG}")"
done
recipe apps toggle-updates prompt
run CHOICE=Disable TIMER_OFF=1 bash "${T}/recipe"
{ [[ "${status}" == 0 && "${output}" == *"currently disabled"* ]] && logged "sudo ${helper} automatic off"; } \
    && ok || fail "ujust toggle-updates, asked: ${status} ${output} $(cat "${LOG}")"
run bash "${T}/recipe"
{ [[ "${status}" == 0 && "${output}" == *"currently enabled"* ]] && ! grep -q "^sudo" "${LOG}"; } \
    && ok || fail "ujust toggle-updates, canceled: ${status} ${output} $(cat "${LOG}")"
for channel in stable:testing:testing stable:latest:testing testing:dev:dev stable-20261124:stable:stable; do
    IFS=: read -r from asked to <<<"${channel}"
    recipe 60-custom switch-channel "${asked}"
    run TAG="${from}" bash "${T}/recipe"
    { [[ "${status}" == 0 ]] && logged "sudo ${helper} channel ${to}"; } \
        && ok || fail "ujust switch-channel ${asked}: ${status} ${output} $(cat "${LOG}")"
done
recipe 60-custom switch-channel stable
run bash "${T}/recipe"
{ [[ "${status}" == 0 && "${output}" == "Already on the stable channel"* ]] && ! grep -q "^sudo" "${LOG}"; } \
    && ok || fail "ujust switch-channel to the same: ${status} ${output}"
# The version set aside, until it is the one that starts next
recipe 60-custom check-update
sed -i -E "s#/(run|var/lib)/sterenn/#${T}/versions/#" "${T}/recipe"
mkdir "${T}/versions"
for note in "sha256:left 45.20261128:yes" "sha256:left 45.20261128 by-itself:yes" "sha256:left 45.20261128 again:no" \
    "sha256:runs 45.20261127:no"; do
    echo "${note%:*}" > "${T}/versions/update-hold"
    want="You are up to date: F45.20261127."
    [[ "${note##*:}" == no ]] || want+=$'\nVersion F45.20261128 stays set aside.'
    run bash "${T}/recipe"
    [[ "${status}" == 0 && "${output}" == *"system..."$'\n'"${want}" ]] \
        && ok || fail "ujust check-update, ${note}: ${status} ${output}"
done
# Nothing else changes the versions, or a version left with "Go back" would
# come back, or an update start instead of the version gone back to
others="$(git grep -nE '(^|[ "/])bootc (upgrade|update|switch|rollback|edit)\b' -- system_files \
    ':!system_files/usr/libexec/sterenn-bootc' ':!system_files/usr/libexec/sterenn-updates-helper' \
    | grep -vE ':[0-9]+: *(#|//)' || true)"
[[ -z "${others}" ]] && ok || fail "bootc is run without sterenn-bootc: ${others}"

# --- 20-sterenn-update-check.rules: who may start an update ---
cat > "${T}/polkit.js" <<'EOF'
// (polkit's engine does not have it. 99-tests.sh runs the rules in that engine)
delete Array.prototype.includes;
const answers = [];
const polkit = { Result: { YES: "yes", NOT_HANDLED: "" }, addRule: (rule) => answers.push(rule) };
eval(require("fs").readFileSync(process.argv[2], "utf8"));
const [unit, verb, local, active] = process.argv.slice(3);
const action = { id: "org.freedesktop.systemd1.manage-units", lookup: (key) => ({ unit, verb })[key] };
console.log(answers.map((rule) => rule(action, { local: local === "true", active: active === "true" })).join());
EOF
while read -r unit verb local active answer; do
    said="$(node "${T}/polkit.js" "${PWD}/system_files/usr/share/polkit-1/rules.d/20-sterenn-update-check.rules" \
        "${unit}" "${verb}" "${local}" "${active}")"
    [[ "${said}" == "${answer:-}" ]] && ok || fail "polkit, ${verb} ${unit} (local ${local}, active ${active}): ${said:-no}"
done <<'EOF'
uupd-manual.service start true true yes
sterenn-update-check.service start true true yes
uupd-manual.service stop true true
uupd-manual.service restart true true
uupd-manual.service start true false
uupd-manual.service start false true
uupd.service start true true
uupd.service stop true true
EOF

# --- stop-times.py: the services that a log out or a restart waits for ---
stopping=de5b426a63be47a7b6ac3eaac82e2f6f stopped=9d1aaa27d60140bd96365438aad20286
entry() { # seconds, message's id, field of the unit, unit, message
    printf '{"__MONOTONIC_TIMESTAMP":"%s000000","MESSAGE_ID":"%s","%s":"%s","_UID":"1000","MESSAGE":"%s"}\n' "$@"
}
times() { # <journal>
    status=0
    output="$(python3 -I tests/stop-times.py <<< "$1")" || status=$?
}
journal="$(entry 10 "${stopping}" UNIT quick.service "Stopping"
    entry 10 "${stopping}" USER_UNIT slow.service "Stopping"
    entry 11 "${stopped}" UNIT quick.service "Stopped"
    entry 14 "${stopped}" USER_UNIT slow.service "Stopped"
    echo "-- not JSON")"
times "${journal}"
[[ "${status}" == 0 && "${output}" == "2 services stopped, 0 killed
slow.service 4.0 s" ]] && ok || fail "time to stop: ${status}, ${output}"
times "${journal}
$(entry 20 "${stopping}" USER_UNIT stuck.service "Stopping"
    entry 65 none USER_UNIT stuck.service "stuck.service: State 'stop-sigterm' timed out. Killing."
    entry 65 "${stopped}" USER_UNIT stuck.service "Stopped")"
[[ "${status}" == 3 && "${output}" == "3 services stopped, 1 killed
KILLED stuck.service 45.0 s
slow.service 4.0 s" ]] && ok || fail "time to stop, one killed: ${status}, ${output}"

# --- retry.sh (CI): what a failed try printed is not the command's output -----
stub sleep
stub answers 'if [[ "$(grep -c "^answers" "${LOG}")" -lt "$1" ]]; then echo "{an error}"; exit 5; fi
printf "%s\\n" "${@:2}"'
for tries in 1 3; do
    run bash -c '.github/scripts/retry.sh answers "$1" "a b" c 2> /dev/null' - "${tries}"
    [[ "${status}" == 0 && "${output}" == $'a b\nc' ]] && ok || fail "retry, ${tries} tries (${status}): ${output}"
done
run .github/scripts/retry.sh answers 4
[[ "${status}" == 5 && "$(grep -c '{an error}' <<< "${output}")" == 3 && "$(grep -c '^answers' "${LOG}")" == 3 ]] \
    && ok || fail "retry, a command that never works (${status}): ${output}"

# --- build_files/bin/dnf5 (image build): a failed download is tried again -----
# What each call says, one line each: the last one is kept
stub dnf5 'say="$(sed -n "$(grep -c "^dnf5 " "${LOG}")p" "${T}/dnf5-says")"
echo "a package"
[[ -n "${say}" ]] || exit 0
echo "${say}" >&2
exit 4'
dnf5_is() { # what is checked, calls, exit code, what dnf5 says at each call...
    local what="$1" calls="$2" code="$3"
    shift 3
    printf '%s\n' "$@" > "${T}/dnf5-says"
    run DNF5="${STUBS}/dnf5" bash -c 'found="$(build_files/bin/dnf5 -y install "a b")" || code=$?
        echo "found: ${found##*$'"'\\n'"'}"
        exit "${code:-0}"'
    [[ "${status}" == "${code}" && "$(grep -cE "^dnf5 (--refresh )?-y install a b$" "${LOG}")" == "${calls}" \
        && "${output}" == *"found: a package" ]] && ok || fail "dnf5, ${what} (${status}): ${output} $(cat "${LOG}")"
}
dnf5_is "that works" 1 0 ""
dnf5_is "a mirror that fails once" 2 0 "Failed to download packages" ""
[[ "$(grep '^dnf5' "${LOG}")" == $'dnf5 -y install a b\ndnf5 --refresh -y install a b' ]] && ok \
    || fail "dnf5: a second try with the lists of the first: $(cat "${LOG}")"
dnf5_is "a mirror that never answers" 5 4 "Failed to download metadata (metalink: https://x): Usable URL not found"{,,,,}
[[ "${output}" == *"Usable URL not found"* ]] && ok || fail "dnf5: its reasons are lost: ${output}"
# (a repository left out, then a package that does not install)
dnf5_is "a failed installation" 1 4 ">>> Failed to download metadata"
[[ "${output}" != *"trying again"* ]] && ok || fail "dnf5: ${output}"
dnf5_is "a second try that fails otherwise" 2 4 "Failed to download packages" "No match for argument"
# Every package step of the image goes through it
grep -qx 'export PATH="/ctx/build_files/bin:${PATH}"' build_files/build.sh \
    && ! grep -rnE '/(usr/)?bin/dnf5?\b' build_files/*.sh build_files/*/build.sh && ok || fail "dnf5: a package step without a second try"
[[ "$(grep -A 1 '^FROM registry.fedoraproject.org/fedora:' Containerfile.helpers)" \
    == *" AS fedora"$'\n'"COPY build_files/bin/dnf5 /usr/local/bin/dnf5" ]] && ok || fail "dnf5: a helper stage without a second try"
# dnf goes on without a repository out of reach, if it is not told otherwise.
# What it is told stays in no image (99-tests.sh)
while read -r file repo; do
    grep -qF "${repo}.skip_if_unavailable=False" "build_files/${file}" && ok || fail "${file}: ${repo} can be left out without a word"
done <<'EOF'
02-desktop-base.sh fedora-multimedia
30-packages.sh tailscale-stable
35-nvidia.sh fedora-nvidia
35-nvidia.sh nvidia-container-toolkit
EOF

# --- 06-kernel.sh (image build): Fedora's newest kernel ----------------------
K="${T}/kernel"
hook="${K}/install.d/00-image-build.install"
sed -e "s|/usr/lib/modules|${K}/modules|g; s|/etc/kernel/install.d|${K}/install.d|g" \
    -e "s|/boot/|${K}/boot/|g" build_files/06-kernel.sh > "${T}/06-kernel.sh"
# The kernel installed is the folder in modules. dnf offers those of
# ${K}/offered, and installs only while kernel-install is held back
stub rpm 'case "$1" in
    -q) ls "${T}/kernel/modules" ;;
    -qa) echo kernel-core ;;
    --erase) [[ -x "${T}/kernel/install.d/00-image-build.install" ]] ;;
esac'
# Without the archive, dnf only knows the newest. When it is out of reach, dnf
# says so only if asked
stub dnf5 'archive=" --repo=updates-archive "
case "$*" in
    *repoquery*)
        [[ "$*" == *" --repo=fedora --repo=updates "* ]] || exit 1
        if [[ " $* " != *"${archive}"* ]]; then
            sort -rV "${T}/kernel/offered" | head -n 1
        elif [[ ! -e "${T}/kernel/no-archive" ]]; then
            cat "${T}/kernel/offered"
        elif [[ "$*" == *" --setopt=updates-archive.skip_if_unavailable=False "* ]]; then
            exit 1
        else
            sort -rV "${T}/kernel/offered" | head -n 1
        fi ;;
    *" install "*)
        "${T}/kernel/install.d/00-image-build.install"
        [[ $? == 77 ]] || exit 1
        [[ -e "${T}/kernel/broken" ]] && exit 1
        touch "${T}/kernel/boot/symvers-7.3.11.xz"
        last="${*: -1}"
        mkdir -p "${T}/kernel/modules/${last#kernel-modules-extra-}" ;;
esac'
stub skopeo '[[ ! -e "${T}/kernel/no-registry" ]] || exit 1
jq -Rn "{Tags: [inputs]}" "${T}/kernel/built"'
stub depmod
kernel() { # image name, the base image's kernel
    rm -rf "${K}/modules" "${K}/install.d"
    mkdir -p "${K}/modules/$2" "${K}/boot"
    run IMAGE_NAME="$1" FEDORA_MAJOR_VERSION=45 bash "${T}/06-kernel.sh"
}
kernel_is() { # version, what is checked
    { [[ "${status}" == 0 && "$(ls "${K}/modules")" == "$1" && ! -e "${hook}" ]] \
        && [[ "$(tail -n 1 "${LOG}")" == "rpm -q "* ]]; } \
        && ok || fail "kernel, $2 (${status}): $(ls "${K}/modules"), ${output##*$'\n'}"
}
mkdir -p "${K}"
printf '7.3.%s-300.fc45.x86_64\n' 9 11 8 10 3 > "${K}/offered"
printf 'main-45-7.3.%s-300.fc45.x86_64\n' 8 9 10 > "${K}/built"
echo main-44-7.3.11-300.fc45.x86_64 >> "${K}/built"
kernel sterenn 7.3.8-300.fc45.x86_64
kernel_is 7.3.11-300.fc45.x86_64 "the newest"
[[ "${output}" != *"::warning::No"* && ! -e "${K}/boot/symvers-7.3.11.xz" ]] && ok || fail "kernel: ${output}"
logged "depmod -a 7.3.11-300.fc45.x86_64" && ! grep -q '^skopeo ' "${LOG}" && ok || fail "kernel: $(cat "${LOG}")"
# The driver's modules do not exist yet for the newest
kernel sterenn-nvidia 7.3.8-300.fc45.x86_64
kernel_is 7.3.10-300.fc45.x86_64 "the newest with NVIDIA modules"
# ...also when the base image's is newer
kernel sterenn-nvidia 7.3.11-300.fc45.x86_64
kernel_is 7.3.10-300.fc45.x86_64 "one before the base image's"
[[ "${output}" == *"::warning::No NVIDIA modules yet for the kernel 7.3.11-300.fc45.x86_64"* ]] \
    && ok || fail "kernel: the one without NVIDIA modules is not named"
# The base image already has the newest: it stays, and gets its extra modules
kernel sterenn 7.3.11-300.fc45.x86_64
kernel_is 7.3.11-300.fc45.x86_64 "the base image's"
! grep -q '^rpm --erase ' "${LOG}" && grep -q '^dnf5 -y install .* kernel-modules-extra-7.3.11-300.fc45.x86_64$' "${LOG}" \
    && ok || fail "kernel, the base image's: $(cat "${LOG}")"
# One that Fedora's servers do not have yet: its extra modules cannot be had
kernel sterenn 7.4.0-300.fc45.x86_64
kernel_is 7.3.11-300.fc45.x86_64 "the newest that can be had whole"
# No modules for any of them: the build stops
mv "${K}/built" "${K}/built.all"
echo main-44-7.3.11-300.fc45.x86_64 > "${K}/built"
kernel sterenn-nvidia 7.3.8-300.fc45.x86_64
[[ "${status}" != 0 && "$(ls "${K}/modules")" == 7.3.8-300.fc45.x86_64 ]] && ok || fail "kernel: no NVIDIA modules at all went unseen"
mv "${K}/built.all" "${K}/built"
# No answer, or a failed install: the build stops, never on the old kernel
mv "${K}/offered" "${K}/offered.all"
: > "${K}/offered"
kernel sterenn 7.3.8-300.fc45.x86_64
[[ "${status}" != 0 ]] && ok || fail "kernel: no list from Fedora went unseen"
mv "${K}/offered.all" "${K}/offered"
touch "${K}/no-registry"
kernel sterenn-nvidia 7.3.8-300.fc45.x86_64
[[ "${status}" != 0 ]] && ok || fail "kernel: no list of NVIDIA modules went unseen"
rm "${K}/no-registry"
touch "${K}/no-archive"
kernel sterenn-nvidia 7.3.8-300.fc45.x86_64
[[ "${status}" != 0 ]] && ok || fail "kernel: the older ones out of reach went unseen"
kernel sterenn 7.3.8-300.fc45.x86_64
kernel_is 7.3.11-300.fc45.x86_64 "the newest, without the archive"
rm "${K}/no-archive"
touch "${K}/broken"
kernel sterenn 7.3.8-300.fc45.x86_64
[[ "${status}" != 0 && ! -e "${hook}" ]] && ok || fail "kernel: a failed install went unseen"

# --- check-kids-apps.py: the apps for children, for children ---
# Flathub's catalog, with the chat between players rated $1 in Tux Math
kids_catalog() { # rating [app left out]
    local app rating
    {
        echo '<components>'
        while read -r app; do
            [[ "${app}" != "${2:-}" ]] || continue
            rating='<content_rating type="oars-1.1"/>'
            [[ "${app}" != com.tux4kids.tuxmath ]] || rating="$1"
            echo "<component type=\"desktop-application\"><id>${app}</id>${rating}</component>"
        done < <(python3 -I -c 'import runpy; print(*runpy.run_path("tests/check-kids-apps.py")["kids_apps"](), sep="\n")')
        echo '</components>'
    } | gzip > "${T}/appstream.xml.gz"
}
chat() { echo "<content_rating type=\"oars-1.1\"><content_attribute id=\"social-chat\">$1</content_attribute></content_rating>"; }
kids_apps() { # <exit status> <text> <what it is>
    run python3 -I tests/check-kids-apps.py "${T}/appstream.xml.gz"
    [[ "${status}" == "$1" && "${output}" == *"$2"* ]] && ok || fail "check-kids-apps.py, $3: ${output}"
}
kids_catalog "$(chat mild)"
kids_apps 0 "com.tux4kids.tuxmath: 4+" "all for children"
kids_catalog "$(chat intense)"
kids_apps 1 "com.tux4kids.tuxmath is for 13 and over (social-chat)" "a chat"
kids_catalog ""
kids_apps 1 "com.tux4kids.tuxmath has no age rating" "not rated"
kids_catalog "" com.tux4kids.tuxmath
kids_apps 1 "Flathub has no com.tux4kids.tuxmath" "gone"

# --- pick-parts.sh: the parts of the system test ---
picks() { # <what it gives> argument...
    run "${PWD}/.github/scripts/pick-parts.sh" "${@:2}"
    [[ "${output}" == "$1" ]] && ok || fail "pick-parts.sh ${*:2}: ${output}"
}
every="$(cd tests/system && printf '"%s"\n' *.sh | sed 's/\.sh"/"/' | paste -sd,)"
picks "[${every}]" ""
picks '["looks","apps"]' "looks apps"
picks "[${every}]" --week 2027-01-07
picks "[${every/\"hardening\",/}]" --week 2027-01-08
while read -r changed parts; do
    echo "${changed}" > "${T}/changed"
    picks "${parts}" --changed "${T}/changed"
done <<PARTS
tests/system/faults.sh ["faults"]
tests/system/network.toml ["network"]
tests/journeys/weekly.py ["evening","versions"]
tests/system/windows.py [${every}]
.github/workflows/test-system.yml ["accounts"]
PARTS
run "${PWD}/.github/scripts/pick-parts.sh" "looks loks"
[[ "${status}" == 1 && "${output}" == *'no part "loks"'* ]] && ok || fail "pick-parts.sh, no such part: ${output}"

# --- vm-lib.sh: an SELinux refusal nobody explained ---
refusal() { # <program> <what> <on what> [permissive]
    echo "avc:  denied  { $2 } for  pid=812 comm=\"$1\" capability=33 scontext=system_u:system_r:a_t:s0 tcontext=b tclass=$3 permissive=${4:-0}"
}
unexplained() { # the refusals on the input
    # shellcheck source=/dev/null
    (export TESTS_DIR=tests && source <(sed -n '/^selinux_.*() {$/,/^}$/p' tests/vm-lib.sh) && selinux_unknown)
}
output="$(sed -n 's/^\([^ #]*\) { \(.*\) } \([^ ]*\) # .*/\1|\2|\3/p' tests/selinux-refusals.txt \
    | while IFS='|' read -r program what on; do refusal "${program}" "${what}" "${on}"; done | tee "${T}/explained" | unexplained)"
[[ -s "${T}/explained" && -z "${output}" ]] && ok || fail "SELinux: explained, yet told: ${output}"
for other in "chcon mac_admin capability" "bootupctl write file" "mandb read file"; do
    # shellcheck disable=SC2086
    output="$({ cat "${T}/explained"; refusal ${other}; } | unexplained)"
    # shellcheck disable=SC2086
    [[ "${output}" == "$(refusal ${other})" ]] && ok || fail "SELinux: ${other} gives: ${output}"
done
output="$(refusal bootupctl write file 1 | unexplained)"
[[ -z "${output}" ]] && ok || fail "SELinux: a permissive domain gives: ${output}"
# (a program whose name has a space comes in hexadecimal, without quotes)
output="$(refusal x read file | sed 's/"x"/6120622E7368/' | tee "${T}/spaced" | unexplained)"
[[ "${output}" == "$(< "${T}/spaced")" ]] && ok || fail "SELinux: a program with a space gives: ${output}"

# --- vm-lib.sh: a check for updates is tried again after an error of the registry ---
asked() { # <tries that fail> <their exit code> <what they say> <last status> <tries made>
    stub ssh "if [ \"\$(grep -c ^ssh \"\${LOG}\")\" -le $1 ]; then echo '$3'; exit $2; fi; echo 'No changes'"
    : > "${LOG}"
    status=0
    output="$(export PATH="${STUBS}:${PATH}" WORK="${T}" SSH_PORT=1
        # shellcheck source=/dev/null
        source <(sed -n '/^\(vm\|ask_registry\)() {$/,/^}$/p' tests/vm-lib.sh)
        ask_registry check 2>"${T}/why")" || status=$?
    local want="No changes"
    [[ "$4" == 0 ]] || want="$3"
    [[ "${output}|${status}|$(grep -c ^ssh "${LOG}")" == "${want}|$4|$5" ]] && ok \
        || fail "ask_registry, $1 tries end with $2, \"$3\": ${output}, exit ${status}"
    # What each try that was made again said is in the log
    [[ "$(grep -cxF -- "$3" "${T}/why")" == "$(($4 == 75 ? $5 : $5 - 1))" ]] && ok \
        || fail "ask_registry, $1 tries end with $2, says: $(< "${T}/why")"
}
stub sleep
asked 0 0 "" 0 1
asked 2 1 "error: Pulling: 503" 0 3
asked 9 1 "error: Pulling: 503" 75 3
asked 1 255 "Connection closed" 0 2
# Not the registry: at once
asked 1 1 "No changes in: x" 1 1
asked 1 1 $'No changes in: x\nerror: Saving: denied' 1 1
asked 1 1 $'Update available for: x\nerror: Saving: denied' 1 1
asked 1 139 "" 139 1
asked 1 1 "error: Recipe \`check-update\` failed" 1 1
asked 1 1 "error: recipe \`check-update\` failed" 1 1
asked 1 1 "error: Version refused: x" 1 1
grep -qF ' check; exit $?' "${LOG}" && ok || fail "ask_registry: a crash would be taken for an error of ssh"

# --- try-cosmic-patches.sh: the changes to COSMIC on its next code ---
try_patches="${PWD}/.github/scripts/try-cosmic-patches.sh"
# (code that takes none of them)
stub git 'case "$*" in clone*) mkdir -p "${@: -1}" ;; *) echo abc1234 ;; esac'
stub sleep
run "${try_patches}" "${T}/report"
[[ "${status}" == 0 ]] && ok || fail "try-cosmic-patches.sh: ${output}"
while IFS= read -r change; do
    grep -qF "\`${change}\` no longer applies" "${T}/report" && ok \
        || fail "try-cosmic-patches.sh does not try ${change}"
done < <(git ls-files 'build_files/*/patch.py' 'build_files/*/*.patch' | grep -v '\.next\.patch$')
# (the one adapted to the next release is taken once the other fails)
grep -qF 'user-switch.next.patch' "${T}/report" && ok || fail "try-cosmic-patches.sh: no try of user-switch.next.patch"
# (the code of a patch as it was, then with a line beside its changes renamed:
# the builds would refuse it)
osd=build_files/osd/session-language.patch
awk -v to="${T}/osd/" '/^--- a\// { file = to substr($2, 3); n = 1; system("mkdir -p \"$(dirname \"" file "\")\"") }
    /^@@ / { split($2, at, /[-,]/); for (; n < at[2]; n++) print "" > file }
    /^( |-[^-])/ { print substr($0, 2) > file; n++ }' "${osd}"
stub git 'case "$*" in
    clone*/cosmic-osd) cp -r "${T}/osd" "${@: -1}" ;;
    clone*) mkdir -p "${@: -1}" ;;
    *) echo abc1234 ;;
esac'
run "${try_patches}" "${T}/report"
[[ "${output}" == *"${osd} applies on "* ]] && ! grep -qF "${osd}" "${T}/report" && ok \
    || fail "try-cosmic-patches.sh, a patch that applies: ${output}"
find "${T}/osd" -type f -exec sed -i '0,/./s/^./renamed &/' {} +
run "${try_patches}" "${T}/report"
grep -qF "\`${osd}\` no longer applies" "${T}/report" && ok || fail "try-cosmic-patches.sh, code renamed: ${output}"
stub git 'exit 1'
run "${try_patches}" "${T}/report"
[[ "${status}" == 1 && ! -s "${T}/report" ]] && ok || fail "try-cosmic-patches.sh, no code: ${output}"
rm "${STUBS}/git" "${STUBS}/sleep"

# --- check-copied-files.py: an original that changed, or that is gone ---
copies="${T}/copies"
mkdir -p "${copies}"/{tests,build_files,system_files/etc}
cp tests/check-copied-files.py "${copies}/tests/"
echo mine | tee "${copies}/system_files/etc/named" > "${copies}/system_files/etc/unnamed"
echo "# From name/project, changed" >> "${copies}/system_files/etc/named"
printf '%s\n' "# https://example.org/name/project" "0123456789ab etc/"{named,unnamed,lost} > "${copies}/build_files/copied-files.txt"
run python3 -I "${copies}/tests/check-copied-files.py"
[[ "${status}" == 1 && "${output}" == *"etc/unnamed: changed, without a line"*"etc/lost: named in"*" 2 problem(s)" ]] && ok \
    || fail "check-copied-files.py, our copies: ${output}"
copied="$(grep -c '^[0-9a-f]' build_files/copied-files.txt)"
python3 -I tests/check-copied-files.py --projects | while IFS= read -r project; do mkdir -p "${T}/originals/${project##*/}"; done
cp system_files/usr/share/licenses/tailscale/LICENSE "${T}/originals/tailscale/"
run python3 -I tests/check-copied-files.py "${T}/originals"
[[ "${status}" == 1 && "$(grep -c '^::error::.*: gone from https://' <<<"${output}")" == $((copied - 1)) ]] && ok \
    || fail "check-copied-files.py, originals gone: ${output}"
echo >> "${T}/originals/tailscale/LICENSE"
run python3 -I tests/check-copied-files.py "${T}/originals"
[[ "${status}" == 1 && "${output}" == *"::error::LICENSE: https://github.com/tailscale/tailscale changed it"* ]] && ok \
    || fail "check-copied-files.py, an original changed: ${output}"
# (a project that did not answer)
rmdir "${T}/originals/common"
run python3 -I tests/check-copied-files.py "${T}/originals"
[[ "${status}" == 1 && "${output}" == *"/common could not be read"*"tailscale changed it"* && "${output}" != *"gone from "*"/common."* ]] && ok \
    || fail "check-copied-files.py, a project not read: ${output}"

# --- check-app-sources.sh: what Flathub no longer describes ---
sources=(env -C "${T}/sources" "${PWD}/tests/check-app-sources.sh" "${T}/image")
mkdir -p "${T}/sources" "${T}/image/usr/share/flatpak/preinstall.d" "${T}/image/usr/share/ublue-os/"{just,homebrew}
printf '[Flatpak Preinstall org.example.First]\nIsRuntime=false\n' > "${T}/image/usr/share/flatpak/preinstall.d/a.preinstall"
printf 'flatpak install org.example.Theme\n"A tool|cask|a-tool"\n' > "${T}/image/usr/share/ublue-os/just/60-custom.just"
printf 'brew "b-tool"\ncask "c-tool"\n' > "${T}/image/usr/share/ublue-os/homebrew/a.Brewfile"
python3 -I tests/system/apps_offered.py --flathub > "${T}/apps"
echo org.example.First >> "${T}/apps"
cp tests/app-permissions.txt "${T}/reached"
stub flatpak 'case "$*" in
    *"${UNREAD:-none}"*) exit 1 ;;
    *--show-metadata*) app="${*: -1}" app="${app#app/}"
        echo "[Context]"
        sed -n "s|^${app%%/*} \(.*\) # .*|\1|p" "${T}/reached" ;;
    remote-ls*--app*) cat "${T}/apps" ;;
    remote-ls*) cat "${T}/apps"; echo org.example.Theme ;;
    *app/*) echo "    Runtime: org.example.Platform/x86_64/1" ;;&
    *"${ENDED:-none}"*) echo "End-of-life: no more fixes" ;;
esac'
stub brew
stub sleep
run "${sources[@]}"
[[ "${status}" == 0 && "${output}" != *::* && "$(xargs < "${T}/sources/brew.txt")" == "cask a-tool cask c-tool formula b-tool" ]] \
    && ok || fail "check-app-sources.sh: ${output}"
run "${sources[@]::4}" "${T}/no-image"
[[ "${status}" == 1 && "$(grep -c '^::error::Nothing is read from the ' <<<"${output}")" == 4 ]] && ok \
    || fail "check-app-sources.sh, an image without its lists: ${output}"
# (an app of the tour, the runtime of them all)
for what in org.example.First com.usebruno.Bruno org.example.Platform; do
    run UNREAD="${what}" "${sources[@]}"
    [[ "${status}" == 1 && "${output}" == *"::error::Flathub does not describe "*"${what}"* ]] && ok \
        || fail "check-app-sources.sh, ${what} not read: ${output}"
    run ENDED="${what}" "${sources[@]}"
    [[ "${status}" == 0 && "${output}" == *"::warning::"*"${what}"*" is end-of-life"* ]] && ok \
        || fail "check-app-sources.sh, ${what} at its end: ${output}"
done
run UNREAD=org.gnome.Loupe "${sources[@]}"
[[ "${status}" == 1 && "${output}" == *"Flathub does not say what org.gnome.Loupe reaches"* ]] && ok \
    || fail "check-app-sources.sh, rights not read: ${output}"
echo "org.gnome.Loupe devices=all # new" >> "${T}/reached"
run "${sources[@]}"
[[ "${status}" == 1 && "${output}" == *"app-permissions.txt lacks: org.gnome.Loupe devices=all"* ]] && ok \
    || fail "check-app-sources.sh, a new right: ${output}"
sed -i '/ # new$/d' "${T}/reached"
run UNREAD=--app "${sources[@]}"
[[ "${status}" == 1 && "${output}" == *"Could not list Flathub"* ]] && ok \
    || fail "check-app-sources.sh, no list of apps: ${output}"
stub python3 'exit 1'
run "${sources[@]}"
[[ "${status}" == 1 && "${output}" == *"The apps that our programs offer could not be read"* ]] && ok \
    || fail "check-app-sources.sh, our programs not read: ${output}"
rm "${STUBS}/python3"
sed -i /com.usebruno.Bruno/d "${T}/apps"
run "${sources[@]}"
[[ "${status}" == 1 && "${output}" == *"Flathub has no com.usebruno.Bruno"* ]] && ok \
    || fail "check-app-sources.sh, an app gone: ${output}"
rm "${STUBS}/flatpak" "${STUBS}/brew" "${STUBS}/sleep"

echo "scripts: ${pass} checks passed, ${failures} failed"
((failures == 0))
