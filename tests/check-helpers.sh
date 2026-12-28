#!/usr/bin/bash
# Tests of the helpers that run as root through pkexec (system_files/usr/
# libexec: sterenn-tools-helper, sterenn-updates-helper, sterenn-parental-helper,
# sterenn-parental-extend, sterenn-parental-extend-code, sterenn-parental-ask).
# They are the privilege boundary: whatever the
# calling user passes, a helper must only do the few changes it documents.
#
# Each helper runs from a copy whose system paths point into a temporary
# folder, with the commands that change the system (bootc, mount,
# systemctl, useradd...) replaced by stubs that only log their arguments.
# The copy is refused if a system path is left in it, so nothing here
# touches the machine, even as root. Run by tests/lint.sh.
set -euo pipefail
cd "$(dirname "$0")/.."
LIBEXEC="${PWD}/system_files/usr/libexec"

T="$(mktemp -d)"
trap 'rm -rf "${T}"' EXIT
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

# --- Stubs ----------------------------------------------------------------
stub() { # name [body]
    printf '#!/usr/bin/bash\necho "%s $*" >> "${LOG}"\n%s\n' "$1" "${2:-exit 0}" > "${STUBS}/$1"
    chmod +x "${STUBS}/$1"
}
for name in flatpak rpm-ostree chown chgrp groupadd usermod \
    userdel hostnamectl gpasswd logger modprobe udevadm pkill upower; do
    stub "${name}"
done
# What the service does takes the locks of the helpers: they let go of them
# first (`is-free`, for the stubs below)
printf '#!/usr/bin/bash\n[[ ! -f "$1" ]] || flock -n "$1" true || echo "held: $1" >> "${LOG}"\n' > "${STUBS}/is-free"
chmod +x "${STUBS}/is-free"
# (SLOW: how long it takes, for two helpers at once)
stub setfacl 'sleep "${SLOW:-0}"; [[ " ${FAILING:-} " != *" setfacl "* ]]'
# Fail on request: FAILING="chpasswd" or "systemctl". A disk that opens
# already holds the file $HOLDS
stub systemctl '[[ "$1" != start || -z "${HOLDS:-}" ]] || touch "${HOLDS}"
[[ "$*" != "start sterenn-parental-controls.service" ]] || is-free "${T}/rules.lock"
[[ " ${FAILING:-} " != *" systemctl "* ]]'
# (stubs that are given text read all of it, as the real programs do: a
# printf into a stub that ended first would fail with a broken pipe)
stub chpasswd 'cat > /dev/null; [[ " ${FAILING:-} " != *" chpasswd "* ]]'
# What the service keeps about an account: forget erases it, unless it fails.
# A parental code is saved as it came (code-set) and checked against it
# (code-check: 10 when wrong). Code-waits: no wait for the code, one for a
# password
stub sterenn-parental-daemon '[[ " ${FAILING:-} " != *" forget "* ]] || exit 1
[[ "$1" != forget ]] || rm -f "${T}/rules/$2.json"
[[ "$1" != code-set ]] || cat > "${T}/rules/code.hash"
[[ "$1" != ask && "$1" != answer ]] || cat > "${T}/named"
[[ "$1" != answer ]] || is-free "${T}/locks/parental-requests-$2.lock"
if [[ "$1" == code-check ]]; then [[ "$(cat)" == "$(cat "${T}/rules/code.hash")" ]] || { echo 2; exit 10; }; fi
if [[ "$1" == password-check ]]; then [[ "$3" == marie && "$(cat)" == secret ]] || { echo 1; exit 10; }; fi
[[ "$1" != code-waits ]] || echo "0 1700000000"'
# The linked computers' keys: link ends as $LINK_STATUS says, unlink
# prints the computers left ($LEFT)
stub sterenn-family-keys '[[ "$1" != answer ]] || cat > "${T}/named"
[[ "$1" != link ]] || exit "${LINK_STATUS:-0}"
[[ "$1" != unlink ]] || echo "${LEFT:-0}"'
# The firewall, running, with a second zone for the Wi-Fi. FAILING="firewall"
# when it changes nothing. An account's full name from GECOS_<name>
stub firewall-cmd 'case "$*" in
    --get-default-zone) echo public ;;
    --get-active-zones) printf "public (default)\n  interfaces: eth0\nhome\n  interfaces: wlan0\ndrop\n  sources: 10.0.0.9\n" ;;
    --get-zones) echo "block drop home public trusted" ;;
    *-service=*) [[ " ${FAILING:-} " != *" firewall "* ]] ;;
esac'
stub getent 'var="GECOS_$2"; [[ "$1" == passwd && -n "${!var:-}" ]] || exit 2
echo "$2:x:1000:1000:${!var}:/home/$2:/bin/bash"'
# The accounts useradd made are known to id (below)
stub useradd 'echo "${@: -1}" >> "${T}/created"'
# AccountsService: it names a picture of the system in lea's settings
stub busctl 'echo "o \"/org/freedesktop/Accounts/User1001\""
[[ "$*" != *" SetIconFile "* ]] || echo "Icon=${@: -1}" > "${T}/accounts/lea"'
stub systemd-escape 'echo "unit.mount"'
stub mountpoint 'exit "${MOUNTED:-1}"'
# Secure Boot off unless SECURE_BOOT=1. The driver key never enrolled
stub mokutil '[[ "$1" != --import ]] || cat > /dev/null
[[ "$1" != --sb-state || "${SECURE_BOOT:-0}" != 1 ]] || echo "SecureBoot enabled"'
# bootc status prints $BOOTC_STATUS, after the line it writes when another
# program holds the lock on the versions, upgrade $BOOTC_SAYS (and $BOOTC_ERROR
# on its error output). FAILING="rollback" or "upgrade"
stub bootc 'case "$1" in
    status) printf "%s\n" "Waiting for sysroot lock..." "${BOOTC_STATUS}" ;;
    rollback)
        # HANGING: the first one never ends, "done" once its work is done
        if [[ -n "${HANGING:-}" ]] && (($(grep -cx "bootc rollback" "${LOG}") == 1)); then
            [[ "${HANGING}" != done ]] || touch "${T}/turned"
            exec sleep 30
        fi
        [[ " ${FAILING:-} " != *" rollback "* ]] ;;
    upgrade) [[ -z "${BOOTC_SAYS:-}" ]] || echo "${BOOTC_SAYS}"
        [[ -z "${BOOTC_ERROR:-}" ]] || echo "${BOOTC_ERROR}" >&2
        [[ " ${FAILING:-} " != *" upgrade "* ]] ;;
esac'
# The same answer through sterenn-bootc, with the versions the other way round
# once a rollback did its work without ending, or none with SILENT=1
stub sterenn-bootc '[[ "$1" == status ]] || exit 0
[[ ! -e "${T}/turned" || "${SILENT:-0}" != 1 ]] || exit 1
if [[ -e "${T}/turned" ]]; then jq ".status.rollbackQueued |= not" <<<"${BOOTC_STATUS}"; else printf "%s\n" "${BOOTC_STATUS}"; fi'
# A disk: its columns from DISK_<column>, open in the folder $OPEN_AT, with
# Windows on it when WINDOWS=1. FAILING="umount": a file on it is open
stub lsblk 'var="DISK_$2"; echo "${!var:-}"'
stub mount '[[ -z "${WINDOWS:-}" ]] || mkdir -p "${@: -1}/Windows/System32"'
stub umount '[[ -z "${WINDOWS:-}" ]] || rm -r "${@: -1}/Windows"
[[ " ${FAILING:-} " != *" umount "* ]]'
stub stat '[[ "$2" != %u ]] || { echo "${OWNER:-0}"; exit; }
exec /usr/bin/stat "$@"'
# fstab checks: the new file fails when VERIFY_NEW=1
stub findmnt '[[ "$1" != -rno ]] || printf "%s\n" "${OPEN_AT:-}"
[[ "$1" != --verify ]] || sleep "${SLOW:-0}"
[[ "${VERIFY_NEW:-0}" == 1 && "$*" == *--verify*fstab.* ]] && exit 1; exit 0'
# No room for a folder with FAILING="mktemp"
stub mktemp '[[ "$1" != -d || " ${FAILING:-} " != *" mktemp "* ]] || exit 1; exec /usr/bin/mktemp "$@"'
# Accounts: uid from UID_<name> (none: no such account), groups from
# GROUPS_<name>. Numeric ids are their own group
stub id '
case "$1" in
    -u) var="UID_$2"
        if grep -qxF -- "$2" "${T}/created" 2>/dev/null; then echo 1002; exit 0; fi
        [[ -n "${!var:-}" ]] || exit 1; echo "${!var}" ;;
    -nG) var="GROUPS_$2"; echo "$2 ${!var:-}" ;;
    -nu) var="NAME_$2"; [[ -n "${!var:-}" ]] || exit 1; echo "${!var}" ;;
    -g) echo "$2" ;;
esac'

# Downloads: the fake releases made below (CORRUPT=1: not the bytes pinned)
stub curl 'out=""; prev=""
for arg in "$@"; do [[ "${prev}" != -o ]] || out="${arg}"; prev="${arg}"; done
case "${@: -1}" in *asusctl*) cp "${T}/fake-asus.tar.gz" "${out}" ;; *) cp "${T}/fake-otd.tar.gz" "${out}" ;; esac
[[ "${CORRUPT:-0}" != 1 ]] || echo corrupt >> "${out}"'
# SELinux off, as on the machines running these tests
stub getenforce 'echo Disabled'

# Fake releases of OpenTabletDriver and asusctl, laid out as the real ones
fake="${T}/fake/opentabletdriver-Simple"
mkdir -p "${fake}"
echo 'KERNEL=="uinput", TAG+="uaccess"' > "${fake}/70-opentabletdriver.rules"
tar -czf "${T}/fake-otd.tar.gz" -C "${T}/fake" opentabletdriver-Simple
fake="${T}/fake/asusctl-6.5.0-ubuntu-22.04-amd64/usr"
mkdir -p "${fake}"/{bin,lib/systemd/system,lib/udev/rules.d,share/dbus-1/system.d,share/asusd,share/rog-gui,share/applications} \
    "${fake}"/share/{locale/fr/LC_MESSAGES,metainfo,icons/hicolor/512x512/apps}
for program in asusd asus-shutdown rog-control-center; do printf '#!/bin/sh\n' > "${fake}/bin/${program}"; done
printf '#!/bin/sh\necho "asusctl $*" >> "${LOG}"\n' > "${fake}/bin/asusctl"
for unit in asusd:ASUSD asus-shutdown:ASUS_SHUTDOWN; do
    printf '[Service]\nEnvironment=%s_EXEC=/usr/bin/%s\nExecStart=/bin/sh -c x\n' "${unit#*:}" "${unit%:*}" \
        > "${fake}/lib/systemd/system/${unit%:*}.service"
done
touch "${fake}/lib/udev/rules.d/99-asusd.rules" "${fake}/share/dbus-1/system.d/asusd.conf" \
    "${fake}/share/asusd/aura_support.ron" "${fake}/share/rog-gui/layout.ron" \
    "${fake}/share/locale/fr/LC_MESSAGES/rog-control-center.mo" "${fake}/share/metainfo/rog.xml" \
    "${fake}/share/icons/hicolor/512x512/apps/rog-control-center.png"
printf '[Desktop Entry]\nExec=rog-control-center\n' \
    > "${fake}/share/applications/org.opengamingcollective.rog-control-center.desktop"
tar -czf "${T}/fake-asus.tar.gz" -C "${T}/fake" asusctl-6.5.0-ubuntu-22.04-amd64
sum() { sha256sum "$1" | cut -d' ' -f1; }

# --- Copies of the helpers, with their paths in ${T} ----------------------
copy() { # helper sed-expression...
    local helper="$1" copy="${T}/$1"
    shift
    sed "$@" "${LIBEXEC}/${helper}" > "${copy}"
    chmod +x "${copy}"
    if grep -nE '(^|[ ="])/(etc|var|usr/libexec)/' "${copy}" | grep -v '^[0-9]*:#'; then
        echo "check-helpers.sh: ${helper} keeps a system path (above): add it to its copy" >&2
        exit 1
    fi
}
copy sterenn-tools-helper \
    -e "s|^FSTAB=/etc/fstab$|FSTAB=${T}/fstab|" \
    -e "s|^ETC=/etc$|ETC=${T}/etc|" \
    -e "s|^OPT=/opt$|OPT=${T}/opt|" \
    -e "s|^LOCAL=/usr/local$|LOCAL=${T}/local|" \
    -e "s|^OTD_SHA256=.*|OTD_SHA256=$(sum "${T}/fake-otd.tar.gz")|" \
    -e "s|^ASUS_SHA256=.*|ASUS_SHA256=$(sum "${T}/fake-asus.tar.gz")|" \
    -e "s|^MOUNT_ROOT=/var/mnt$|MOUNT_ROOT=${T}/mnt|" \
    -e "s|^LOCK=/run/sterenn-disks.lock$|LOCK=${T}/disks.lock|" -e "s|flock -w 30|flock -w \${LOCK_WAIT:-1}|" \
    -e "s|/dev/disk/by-uuid/|${T}/by-uuid/|; s|-b \"\${dev}\"|-e \"\${dev}\"|" \
    -e "s|/var/lib/flatpak/overrides|${T}/overrides|g" \
    -e "s|/etc/pki/akmods/certs/akmods-ublue.der|${T}/key.der|"
copy sterenn-updates-helper \
    -e "s|^HOLD=/var/lib/sterenn/update-hold$|HOLD=${T}/hold/update-hold|" \
    -e "s|^DROPPED=/var/lib/sterenn/update-dropped$|DROPPED=${T}/hold/update-dropped|" \
    -e "s|^NEVER_SHOWN=/var/lib/sterenn/starts/never-shown$|NEVER_SHOWN=${T}/hold/never-shown|" \
    -e "s|/usr/libexec/sterenn-bootc|${STUBS}/sterenn-bootc|g" -e "s|^ROLLBACK_SECONDS=90$|ROLLBACK_SECONDS=1|" \
    -e "s|/etc/pki/akmods/certs/akmods-ublue.der|${T}/key.der|"
copy sterenn-parental-helper \
    -e "s|^CONFIG_DIR=/var/lib/sterenn/parental-rules$|CONFIG_DIR=${T}/rules|" \
    -e "s|^STATE_DIR=/var/lib/sterenn/parental-controls$|STATE_DIR=${T}/state|" \
    -e "s|^LINK_DIR=/var/lib/sterenn/family-link$|LINK_DIR=${T}/link|" \
    -e "s|^LOCK=/run/sterenn-parental-rules.lock$|LOCK=${T}/rules.lock|" -e "s|flock -w 10|flock -w \${LOCK_WAIT:-1}|" \
    -e "s|^KEYS=/usr/libexec/sterenn-family-keys$|KEYS=${STUBS}/sterenn-family-keys|" \
    -e "s|/usr/libexec/sterenn-parental-daemon|${STUBS}/sterenn-parental-daemon|" \
    -e "s|/usr/libexec/sterenn-login-pictures|${T}/sterenn-login-pictures|" \
    -e "s|\^/usr/share/pixmaps/faces/|^${T}/faces/|"
copy sterenn-login-pictures \
    -e "s|^USERS=/var/lib/AccountsService/users$|USERS=${T}/accounts|" \
    -e "s|^ICONS=/var/lib/AccountsService/icons$|ICONS=${T}/icons|" \
    -e "s|^FACES=/usr/share/pixmaps/faces$|FACES=${T}/faces|" \
    -e "s|^LOCK=/run/sterenn-login-pictures.lock$|LOCK=${T}/pictures.lock|" -e "s|flock -w 30|flock -w \${LOCK_WAIT:-1}|"
mkdir "${T}/accounts" "${T}/faces"
echo "a rocket" > "${T}/faces/rocket.png"
copy sterenn-parental-extend \
    -e "s|^STATE_DIR=/var/lib/sterenn/parental-controls$|STATE_DIR=${T}/state|" \
    -e "s|^LOCKS=/run/sterenn$|LOCKS=${T}/locks|" -e "s|flock -w 10|flock -w \${LOCK_WAIT:-1}|" \
    -e "s|/var/lib/sterenn/parental-rules/|${T}/rules/|" \
    -e "s|/usr/libexec/sterenn-parental-daemon|${STUBS}/sterenn-parental-daemon|"
copy sterenn-parental-ask \
    -e "s|/usr/libexec/sterenn-parental-daemon|${STUBS}/sterenn-parental-daemon|"
copy sterenn-parental-extend-code \
    -e "s|/usr/libexec/sterenn-parental-daemon|${STUBS}/sterenn-parental-daemon|" \
    -e "s|/usr/libexec/sterenn-parental-extend|${T}/sterenn-parental-extend|"
copy sterenn-bootc \
    -e "s/|| sleep 2$/|| sleep 0/" \
    -e "s|^BOOTC=/usr/bin/bootc$|BOOTC=${STUBS}/bootc|" \
    -e "s|^HOLD=/var/lib/sterenn/update-hold$|HOLD=${T}/bootc-hold|" \
    -e "s|^DROPPED=/var/lib/sterenn/update-dropped$|DROPPED=${T}/bootc-dropped|" \
    -e "s|^PROGRESS=/run/sterenn/update-progress.jsonl$|PROGRESS=${T}/progress/update-progress.jsonl|" \
    -e "s|^FOUND=/run/sterenn/update-found.json$|FOUND=${T}/progress/update-found.json|" \
    -e "s|^ERROR=/run/sterenn/update-error$|ERROR=${T}/progress/update-error|" \
    -e "s|^CHECKED=/var/lib/sterenn/update-checked$|CHECKED=${T}/checked/update-checked|" \
    -e "s|^NEWEST=/var/lib/sterenn/update-newest$|NEWEST=${T}/checked/update-newest|" \
    -e "s|=/var/lib/sterenn/starts/|=${T}/starts/|"
touch "${T}/key.der"

# Runs a helper copy with the stubs: sets $status and $output, empties the
# log. FULL=1: writing to a file fails, as on a full disk
run() {
    : > "${LOG}"
    status=0
    output="$([[ -z "${FULL:-}" ]] || { trap '' XFSZ && ulimit -f 0; }
        PATH="${STUBS}:${PATH}" "${T}/$1" "${@:2}" 2>&1 < "${INPUT:-/dev/null}")" || status=$?
}
# Two at the same moment: with SLOW, each has read what it changes before the
# other one writes it. The second waits for the lock however slow the computer
both() { # "helper args" "helper args"
    : > "${LOG}"
    status=0
    local one other
    local -a first second
    read -ra first <<<"$1"
    read -ra second <<<"$2"
    SLOW=0.5 LOCK_WAIT=30 PATH="${STUBS}:${PATH}" "${T}/${first[0]}" "${first[@]:1}" > "${T}/one" 2>&1 < /dev/null &
    one=$!
    SLOW=0.5 LOCK_WAIT=30 PATH="${STUBS}:${PATH}" "${T}/${second[0]}" "${second[@]:1}" > "${T}/other" 2>&1 < /dev/null &
    other=$!
    wait "${one}" || status=$?
    wait "${other}" || status=$?
    output="$(cat "${T}/one" "${T}/other")"
}
logged() { grep -qxF -- "$1" "${LOG}"; }
# What the last request or answer was given on its standard input
named() { [[ "$(cat "${T}/named")" == "$1" ]]; }

# --- Arguments: anything else is refused before any change ----------------
refused() { # helper args...
    run "$@"
    if [[ "${status}" != 2 || -s "${LOG}" ]]; then
        fail "$* not refused (status ${status}, ran: $(tr '\n' ';' < "${LOG}"))"
    else
        ok
    fi
}
refused sterenn-tools-helper
refused sterenn-tools-helper clean now
refused sterenn-tools-helper driver-key x
refused sterenn-tools-helper disks
refused sterenn-tools-helper disks 1234-ABCD
refused sterenn-tools-helper disks 1234-ABCD=maybe
refused sterenn-tools-helper disks "../../etc=on"
refused sterenn-tools-helper disks "1234-ABCD=on;reboot"
refused sterenn-tools-helper disks "1234-ABCD=on" "x=off"
refused sterenn-tools-helper format 1234-ABCD
refused sterenn-tools-helper hostname
refused sterenn-tools-helper hostname ""
refused sterenn-tools-helper hostname -sterenn
refused sterenn-tools-helper hostname sterenn-
refused sterenn-tools-helper hostname "Léa"
refused sterenn-tools-helper hostname "my pc"
refused sterenn-tools-helper hostname my.pc
refused sterenn-tools-helper hostname "pc;reboot"
refused sterenn-tools-helper hostname "$(printf 'a%.0s' {1..64})"
refused sterenn-tools-helper hostname pc other
refused sterenn-tools-helper tablet-driver
refused sterenn-tools-helper tablet-driver yes
refused sterenn-tools-helper tablet-driver on now
refused sterenn-tools-helper asus
refused sterenn-tools-helper asus install
refused sterenn-tools-helper asus off "; reboot"
refused sterenn-updates-helper
refused sterenn-updates-helper rollback now
refused sterenn-updates-helper keep it
refused sterenn-updates-helper cancel-rollback now
refused sterenn-updates-helper channel dev
refused sterenn-updates-helper channel "stable;reboot"
refused sterenn-updates-helper channel stable testing
refused sterenn-updates-helper pin stable-2026
refused sterenn-updates-helper pin latest
refused sterenn-updates-helper pin "stable-20261124 x"
refused sterenn-updates-helper edition amd
refused sterenn-updates-helper automatic
refused sterenn-updates-helper automatic now
refused sterenn-updates-helper automatic off now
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
refused sterenn-parental-helper install-apps "edu.mit.Scratch net.supertuxkart.SuperTuxKart"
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
refused sterenn-parental-ask
refused sterenn-parental-ask bob site
refused sterenn-parental-ask bob web scratch.mit.edu
refused sterenn-parental-ask bob site scratch.mit.edu now
refused sterenn-parental-extend
refused sterenn-parental-extend bob
refused sterenn-parental-extend bob 4
refused sterenn-parental-extend bob 241
refused sterenn-parental-extend bob 05
refused sterenn-parental-extend bob 10 forever
refused sterenn-parental-extend bob day late
refused sterenn-parental-extend bob allow web scratch.mit.edu
refused sterenn-parental-extend bob allow site

# --- sterenn-tools-helper ----------------------------------------------------
run sterenn-tools-helper clean
{ [[ "${status}" == 0 ]] && logged "flatpak uninstall --system --unused --noninteractive -y" \
    && logged "rpm-ostree cleanup --base --repomd"; } && ok || fail "clean: ${output}"

# The computer's name: hostnamectl with the name, nothing else
run sterenn-tools-helper hostname Leas-laptop
{ [[ "${status}" == 0 && "$(cat "${LOG}")" == "hostnamectl hostname Leas-laptop" ]]; } \
    && ok || fail "hostname: ${output}"
run sterenn-tools-helper hostname "$(printf 'a%.0s' {1..63})"
[[ "${status}" == 0 ]] && ok || fail "hostname of 63 characters: ${output}"

# The driver key: queued for Secure Boot with mokutil, nothing else
run sterenn-tools-helper driver-key
{ [[ "${status}" == 0 ]] && logged "mokutil --import ${T}/key.der" && ! grep -qv '^mokutil ' "${LOG}"; } \
    && ok || fail "driver-key: ${output}"

# OpenTabletDriver: nothing changes when the download is not the one pinned
CORRUPT=1 run sterenn-tools-helper tablet-driver on
{ [[ "${status}" != 0 ]] && ! grep -q '^flatpak' "${LOG}" && [[ ! -e "${T}/etc/modprobe.d" ]]; } \
    && ok || fail "tablet driver from a corrupt download: ${output}"
# Else the app for everyone, its rules, Linux's drivers set aside at once
run sterenn-tools-helper tablet-driver on
{ [[ "${status}" == 0 ]] && logged "flatpak install --system --noninteractive flathub net.opentabletdriver.OpenTabletDriver" \
    && grep -q uaccess "${T}/etc/udev/rules.d/71-opentabletdriver.rules" \
    && [[ "$(cat "${T}/etc/modprobe.d/blacklist-opentabletdriver.conf")" == $'blacklist hid_uclogic\nblacklist wacom' ]] \
    && logged "modprobe -r hid_uclogic wacom"; } && ok || fail "tablet driver on: ${output}"
# Removed: Linux's drivers take the tablets back
run sterenn-tools-helper tablet-driver off
{ [[ "${status}" == 0 ]] && logged "flatpak uninstall --system --noninteractive net.opentabletdriver.OpenTabletDriver" \
    && [[ ! -e "${T}/etc/udev/rules.d/71-opentabletdriver.rules" && ! -e "${T}/etc/modprobe.d/blacklist-opentabletdriver.conf" ]] \
    && logged "udevadm trigger --action=add --subsystem-match=hid"; } && ok || fail "tablet driver off: ${output}"

# ROG Control Center: the service from /opt, the app for every account, the
# battery limit kept (none here: 100%)
CORRUPT=1 run sterenn-tools-helper asus on
{ [[ "${status}" != 0 && ! -e "${T}/opt/sterenn-asusctl" ]] && ! grep -q '^systemctl' "${LOG}"; } \
    && ok || fail "asus from a corrupt download: ${output}"
run sterenn-tools-helper asus on
desktop="${T}/local/share/applications/org.opengamingcollective.rog-control-center.desktop"
{ [[ "${status}" == 0 && -x "${T}/opt/sterenn-asusctl/bin/asusd" && -x "${T}/local/bin/rog-control-center" ]] \
    && grep -qx "ExecStart=${T}/opt/sterenn-asusctl/bin/asusd" "${T}/etc/systemd/system/asusd.service" \
    && ! grep -q ASUSD_EXEC "${T}/etc/systemd/system/asusd.service" \
    && grep -qx "Exec=${T}/local/bin/rog-control-center" "${desktop}" \
    && [[ -e "${T}/local/share/locale/fr/LC_MESSAGES/rog-control-center.mo" && -e "${T}/etc/asusd/asusd.env" ]] \
    && logged "systemctl start asusd.service" && logged "asusctl battery limit 100"; } \
    && ok || fail "asus on: ${output}"
run sterenn-tools-helper asus off
{ [[ "${status}" == 0 && ! -e "${T}/opt/sterenn-asusctl" && ! -e "${desktop}" && ! -e "${T}/local/bin/asusctl" ]] \
    && [[ ! -e "${T}/local/share/locale/fr/LC_MESSAGES/rog-control-center.mo" && ! -e "${T}/etc/systemd/system/asusd.service" ]] \
    && logged "systemctl disable --now asus-shutdown.service"; } && ok || fail "asus off: ${output}"

# A disk that is not there
printf 'UUID=0000-1111 / ext4 defaults 0 1\n' > "${T}/fstab"
run sterenn-tools-helper disks 1234-ABCD=on
[[ "${status}" == 1 && "${output}" == "1234-ABCD not-found" ]] && ok || fail "missing disk: ${output}"

# A system without fstab: the first line makes it, readable by everyone
rm "${T}/fstab"
run sterenn-tools-helper disks 1234-ABCD=on
[[ "${status}" == 1 && "${output}" == "1234-ABCD not-found" ]] && ok || fail "missing disk, no fstab: ${output}"
run sterenn-tools-helper disks 1234-ABCD=off
[[ "${status}" == 0 && -z "${output}" && ! -e "${T}/fstab" ]] && ok || fail "disk off, no fstab: ${output}"
(
    PATH="${STUBS}:${PATH}"
    # shellcheck source=/dev/null
    source <(sed -n '/^beside() {/,/^}/p; /^fstab() {/p; /^write_fstab() {/,/^}/p' "${T}/sterenn-tools-helper")
    # shellcheck disable=SC2034 # read by write_fstab
    FSTAB="${T}/fstab" MARK=x-sterenn-disk
    write_fstab 1234-ABCD "UUID=1234-ABCD /mnt/Games ext4 x-sterenn-disk 0 2"
) && [[ "$(cat "${T}/fstab")" == "UUID=1234-ABCD /mnt/Games ext4 x-sterenn-disk 0 2" ]] \
    && [[ "$(stat -c %a "${T}/fstab")" == 644 && ! -e "${T}/fstab.sterenn.bak" ]] && ok || fail "first fstab line"

# Turning off our line only: the other lines stay, a copy is kept
mkdir -p "${T}/mnt/Games" "${T}/overrides"
cat > "${T}/fstab" <<'EOF'
UUID=0000-1111 / ext4 defaults 0 1
UUID=AAAA-BBBB /data ext4 defaults 0 2
UUID=1234-ABCD /var/mnt/Games ext4 defaults,nosuid,nodev,nofail,x-gvfs-show,x-sterenn-disk 0 2
EOF
sed -i "s|/var/mnt/Games|${T}/mnt/Games|" "${T}/fstab"
printf '[Context]\nfilesystems=%s;home;\n\n[Environment]\nA=1\n' "${T}/mnt/Games" \
    > "${T}/overrides/com.valvesoftware.Steam"
printf '[Context]\nfilesystems=%s;\n' "${T}/mnt/Games" > "${T}/overrides/net.lutris.Lutris"
cp "${T}/fstab" "${T}/fstab.before"
run sterenn-tools-helper disks AAAA-BBBB=off 1234-ABCD=off
if [[ "${status}" != 0 ]] || grep -q 1234-ABCD "${T}/fstab" || ! grep -q AAAA-BBBB "${T}/fstab" \
    || ! cmp -s "${T}/fstab.before" "${T}/fstab.sterenn.bak" || [[ -e "${T}/mnt/Games" ]]; then
    fail "disk off: ${output}"; cat "${T}/fstab" >&2
else
    ok
fi
# The game launchers lose the folder, and keep their other settings
steam="$(cat "${T}/overrides/com.valvesoftware.Steam")"
[[ "${steam}" == $'[Context]\nfilesystems=home;\n\n[Environment]\nA=1' ]] && ok || fail "Steam override: ${steam}"
[[ ! -e "${T}/overrides/net.lutris.Lutris" ]] && ok || fail "empty Lutris override kept"

# Two disks turned off at once: neither line stays. The lock is for root alone
sed "s|1234-ABCD ${T}/mnt/Games|CCCC-DDDD ${T}/mnt/Films|;\$!d" "${T}/fstab.before" | cat "${T}/fstab.before" - > "${T}/fstab"
both "sterenn-tools-helper disks 1234-ABCD=off" "sterenn-tools-helper disks CCCC-DDDD=off"
{ [[ "${status}" == 0 && -z "${output}" ]] && cmp -s "${T}/fstab" <(head -n 2 "${T}/fstab.before") \
    && [[ "$(/usr/bin/stat -c %a "${T}/disks.lock")" == 600 ]]; } && ok || fail "two disks off at once: ${output} $(cat "${T}/fstab")"
cp "${T}/fstab.before" "${T}/fstab"
rm "${T}/disks.lock"
mkdir "${T}/disks.lock"
run sterenn-tools-helper disks 1234-ABCD=off
{ [[ "${status}" == 0 ]] && cmp -s "${T}/fstab" <(head -n 2 "${T}/fstab.before"); } \
    && ok || fail "disk off without a lock: ${output}"
rmdir "${T}/disks.lock"

# An fstab that would not be valid any more is not written
cp "${T}/fstab.before" "${T}/fstab"
VERIFY_NEW=1 run sterenn-tools-helper disks 1234-ABCD=off
{ [[ "${status}" == 1 && "${output}" == "1234-ABCD not-closed" ]] && cmp -s "${T}/fstab.before" "${T}/fstab"; } \
    && ok || fail "invalid fstab written: ${output}"

# A full disk (no file may grow): fstab and the launchers' settings stay
# whole, whatever fails first, and nothing is left beside them
full() { # helper arguments...
    output="$(trap '' XFSZ; ulimit -f 0; "${T}/$1" "${@:2}" 2>/dev/null)" && status=0 || status=$?
}
mkdir -p "${T}/mnt/Games"
printf '[Context]\nfilesystems=%s;home;\n' "${T}/mnt/Games" > "${T}/overrides/com.valvesoftware.Steam"
cp "${T}/overrides/com.valvesoftware.Steam" "${T}/steam.before"
printf 'before\n' > "${T}/fstab.sterenn.bak"
full sterenn-tools-helper disks 1234-ABCD=off
{ [[ "${status}" == 1 && "${output}" == "1234-ABCD not-closed" ]] \
    && cmp -s "${T}/fstab.before" "${T}/fstab" && [[ "$(cat "${T}/fstab.sterenn.bak")" == before ]] \
    && [[ "$(cd "${T}" && echo fstab*)" == "fstab fstab.before fstab.sterenn.bak" ]]; } && ok || fail "full disk, fstab: ${output}"
# shellcheck source=/dev/null
source <(sed -n '/^beside() {/,/^}/p; /^GAME_APPS=/p; /^games_access() {/,/^}/p' "${T}/sterenn-tools-helper")
# shellcheck disable=SC2034 # read by games_access
OVERRIDES="${T}/overrides"
(trap '' XFSZ; ulimit -f 0; games_access off "${T}/mnt/Games") 2>/dev/null && fail "full disk: overrides said written"
{ cmp -s "${T}/steam.before" "${T}/overrides/com.valvesoftware.Steam" \
    && [[ "$(ls "${T}/overrides")" == com.valvesoftware.Steam ]]; } && ok || fail "full disk, launchers' settings"
games_access on "${T}/mnt/Games"
[[ "$(cat "${T}/overrides/com.usebottles.bottles")" == $'[Context]\nfilesystems='"${T}/mnt/Games;" \
    && "$(stat -c %a "${T}/overrides/com.usebottles.bottles")" == 644 ]] && ok || fail "launcher not given the folder"

# A disk opened at every startup, as the person's: its line, then opened
mkdir -p "${T}/by-uuid"
touch "${T}/sdb1"
ln -s "${T}/sdb1" "${T}/by-uuid/5555-AAAA"
ln -s "${T}/sdb1" "${T}/by-uuid/AAAA-BBBB"
export PKEXEC_UID=1000 DISK_TYPE=part DISK_RM=0 DISK_PKNAME=sdb DISK_TRAN=sata DISK_LABEL="My games" \
    DISK_PARTTYPE=0fc63daf-8483-4772-8e79-3d69d8477de4 DISK_FSTYPE OPEN_AT WINDOWS FAILING=""
opens() {
    cp "${T}/fstab.before" "${T}/fstab"
    rm -rf "${T}/overrides/net.lutris.Lutris" "${T}/mnt/My-games"
    run sterenn-tools-helper disks 5555-AAAA=on
}
given() { logged "chown 1000:1000 ${T}/mnt/My-games"; }
theirs="nosuid,nodev,uid=1000,gid=1000,umask=0022"
for case in "ext4|ext4 defaults,nosuid,nodev|2" "btrfs|btrfs defaults,nosuid,nodev|0" "ntfs|ntfs3 ${theirs},windows_names|0" \
    "exfat|exfat ${theirs}|0" "vfat|vfat ${theirs},shortname=mixed,utf8|0"; do
    IFS='|' read -r DISK_FSTYPE kind check <<<"${case}"
    opens
    line="UUID=5555-AAAA ${T}/mnt/My-games ${kind},nofail,x-systemd.device-timeout=10s,x-gvfs-show,x-sterenn-disk 0 ${check}"
    { [[ "${status}" == 0 && -z "${output}" && "$(cat "${T}/fstab")" == "$(cat "${T}/fstab.before")"$'\n'"${line}" ]] \
        && logged "lsblk -dno TRAN /dev/sdb" && logged "systemd-escape -p --suffix=mount ${T}/mnt/My-games" \
        && logged "systemctl start unit.mount" && grep -q "${T}/mnt/My-games;" "${T}/overrides/net.lutris.Lutris"; } \
        && ok || fail "${DISK_FSTYPE} disk on: ${output}, $(tail -1 "${T}/fstab")"
    # An empty Linux disk becomes the person's, the others are by their line
    if [[ "${kind}" == *uid=* ]]; then ! given; else given; fi && ok || fail "${DISK_FSTYPE} disk on: given or not"
done
# Asked again: opened if it is not, its line written once
cp "${T}/fstab" "${T}/fstab.on"
for mounted in 1 0; do
    MOUNTED="${mounted}" run sterenn-tools-helper disks 5555-AAAA=on
    { [[ "${status}" == 0 && "$(grep -cx "systemctl start unit.mount" "${LOG}")" == "${mounted}" ]] \
        && cmp -s "${T}/fstab.on" "${T}/fstab"; } && ok || fail "disk on again: ${output}"
done
# A Linux disk with files, or already someone's, keeps its owner
DISK_FSTYPE=ext4
HOLDS="${T}/mnt/My-games/saves" opens
[[ "${status}" == 0 && -e "${T}/mnt/My-games/saves" ]] && ! given && ok || fail "disk with files: ${output}"
OWNER=1001 opens
[[ "${status}" == 0 ]] && ! given && ok || fail "disk of someone: ${output}"
# Open in Files: closed there first
OPEN_AT='/run/media/lea/My\x20games'
opens
{ [[ "${status}" == 0 ]] && logged "umount -- /run/media/lea/My games"; } && ok || fail "disk open in Files: ${output}"
OPEN_AT=""
# Left as they are, and why. fstab too, and no folder stays
for case in "DISK_FSTYPE=BitLocker|encrypted" "DISK_FSTYPE=swap|unsupported" "DISK_TYPE=crypt|not-internal" \
    "DISK_RM=1|not-internal" "DISK_TRAN=usb|not-internal" "OPEN_AT=/var|system" "FAILING=systemctl|not-opened" \
    "DISK_PARTTYPE=C12A7328-F81F-11D2-BA4B-00A0C93EC93B|not-internal" "VERIFY_NEW=1|not-opened" \
    "OPEN_AT=/run/media/lea/a FAILING=umount|busy" "DISK_FSTYPE=ntfs WINDOWS=1|windows" \
    "DISK_FSTYPE=ntfs FAILING=mktemp|not-opened" "DISK_FSTYPE=ntfs FAILING=systemctl|windows-not-shut-down"; do
    IFS='|' read -r changes reason <<<"${case}"
    rm -rf "${T}/mnt/My-games"
    read -ra changes <<<"${changes}"
    cp "${T}/fstab.before" "${T}/fstab"
    : > "${LOG}"
    status=0
    output="$(export "${changes[@]}" PATH="${STUBS}:${PATH}"
        "${T}/sterenn-tools-helper" disks 5555-AAAA=on 2>&1)" || status=$?
    { [[ "${status}" == 1 && "${output}" == "5555-AAAA ${reason}" && ! -e "${T}/mnt/My-games" ]] \
        && { [[ "${reason}" != windows ]] || grep -q "^umount " "${LOG}"; } \
        && cmp -s "${T}/fstab.before" "${T}/fstab"; } && ok || fail "${changes[*]}: ${output}, not ${reason}"
done
cp "${T}/fstab.before" "${T}/fstab"
run sterenn-tools-helper disks AAAA-BBBB=on
{ [[ "${status}" == 1 && "${output}" == "AAAA-BBBB in-fstab" ]] && cmp -s "${T}/fstab.before" "${T}/fstab"; } \
    && ok || fail "disk of the person's own line: ${output}"
# Off with a file open on it: not at the next startup
MOUNTED=0 FAILING=umount run sterenn-tools-helper disks 1234-ABCD=off
{ [[ "${status}" == 0 && "${output}" == "1234-ABCD busy-until-restart" ]] && ! grep -q 1234-ABCD "${T}/fstab"; } \
    && ok || fail "busy disk off: ${output}"
unset PKEXEC_UID FAILING WINDOWS OPEN_AT "${!DISK_@}"

# Folder names from labels: no way out of the disks' folder
# shellcheck source=/dev/null
source <(sed -n '/^mount_name() {/,/^}/p' "${T}/sterenn-tools-helper")
# shellcheck disable=SC2034 # read by mount_name
FSTAB="${T}/fstab" MOUNT_ROOT="${T}/mnt"
mkdir -p "${T}/mnt/Photos" && touch "${T}/mnt/Photos/x"
for case in "My Disk|1234|My-Disk" "../../etc|1234|etc" "|12345678ABCD|Disk-12345678" \
    "Été 2025|1|Été-2025" ".hidden|1|hidden" 'a/b\c$(id)|1|abcid' "Photos|1|Photos-2"; do
    IFS='|' read -r label uuid want <<<"${case}"
    got="$(mount_name "${label}" "${uuid}")"
    [[ "${got}" == "${want}" ]] && ok || fail "mount_name '${label}': ${got}, not ${want}"
done

# --- sterenn-updates-helper --------------------------------------------------
status_json() { # image [rollback digest] [queued] [booted image, when another is staged] [bootc's note of an update]
    jq -n --arg image "$1" --arg rollback "${2:-}" --argjson queued "${3:-false}" \
        --arg booted "${4:-$1}" --arg cached "${5:-}" '{
        spec: {image: {image: $image}},
        status: {
            booted: {image: {image: {image: $booted}, imageDigest: "sha256:booted", version: "45.20261127"},
                cachedUpdate: (if $cached == "" then null else {imageDigest: $cached} end)},
            staged: (if $booted == $image then null else {image: {image: {image: $image}}} end),
            rollback: (if $rollback == "" then null else {image: {imageDigest: $rollback, version: "45.20261126"}} end),
            rollbackQueued: $queued
        }}'
}
mkdir -p "${T}/hold" && touch "${T}/hold/update-hold"
BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable)" run sterenn-updates-helper channel testing
{ [[ "${status}" == 0 ]] && logged "sterenn-bootc switch --enforce-container-sigpolicy ghcr.io/sterenn-os/sterenn:testing" \
    && [[ ! -e "${T}/hold/update-hold" ]]; } && ok || fail "channel testing: ${output}"
# Turned back before the restart: the testing version waiting for it is
# dropped, stable is not downloaded again
BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:testing "" false ghcr.io/sterenn-os/sterenn:stable)" \
    run sterenn-updates-helper channel stable
{ [[ "${status}" == 0 ]] && logged "rpm-ostree cleanup --pending" && ! grep -q "sterenn-bootc switch" "${LOG}"; } \
    && ok || fail "channel turned back before the restart: ${output}"
# Running testing, nothing waiting: switching to stable downloads it
BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:testing "" false ghcr.io/sterenn-os/sterenn:testing)" \
    run sterenn-updates-helper channel stable
{ logged "sterenn-bootc switch --enforce-container-sigpolicy ghcr.io/sterenn-os/sterenn:stable" \
    && ! grep -q "rpm-ostree" "${LOG}"; } && ok || fail "channel stable from testing: ${output}"
BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn-nvidia:testing)" run sterenn-updates-helper pin stable-20261124
logged "sterenn-bootc switch --enforce-container-sigpolicy ghcr.io/sterenn-os/sterenn-nvidia:stable-20261124" \
    && ok || fail "pin: ${output}"
for image in ghcr.io/sterenn-os-evil/sterenn:stable quay.io/other/image:stable \
    ghcr.io/sterenn-os/sterenn@sha256:0000 ghcr.io/sterenn-os/sterenn ""; do
    BOOTC_STATUS="$(status_json "${image}")" run sterenn-updates-helper channel stable
    { [[ "${status}" == 1 ]] && ! grep -q "sterenn-bootc switch" "${LOG}"; } && ok || fail "image ${image:-none} followed: ${output}"
done
BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable)" run sterenn-updates-helper edition nvidia
{ logged "sterenn-bootc switch --enforce-container-sigpolicy ghcr.io/sterenn-os/sterenn-nvidia:stable" \
    && ! grep -q "mokutil --import" "${LOG}"; } && ok || fail "edition nvidia: ${output}"
SECURE_BOOT=1 BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:testing)" run sterenn-updates-helper edition nvidia
logged "mokutil --import ${T}/key.der" && ok || fail "driver key not queued with Secure Boot: ${output}"
BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn-nvidia:stable)" run sterenn-updates-helper edition nvidia
{ [[ "${status}" == 0 ]] && ! grep -q "sterenn-bootc switch" "${LOG}"; } && ok || fail "nvidia again: ${output}"
# The automatic updates turned back on, even when masked
BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable)" run sterenn-updates-helper automatic on
{ [[ "${status}" == 0 ]] && logged "systemctl unmask uupd.timer" && logged "systemctl enable --now uupd.timer"; } \
    && ok || fail "automatic on: ${output}"
BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable)" run sterenn-updates-helper automatic off
{ [[ "${status}" == 0 ]] && logged "systemctl disable --now uupd.timer" && ! grep -q "systemctl enable" "${LOG}"; } \
    && ok || fail "automatic off: ${output}"
# Resume updates (back from a past week) turns them back on as well. A
# channel switch between stable and testing leaves them as they are
BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable-20261124)" run sterenn-updates-helper channel stable
{ [[ "${status}" == 0 ]] && logged "systemctl enable --now uupd.timer"; } \
    && ok || fail "resume from a past week: ${output}"
BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:testing)" run sterenn-updates-helper channel stable
{ [[ "${status}" == 0 ]] && ! grep -q "systemctl enable" "${LOG}"; } \
    && ok || fail "channel stable turned the automatic updates on: ${output}"
BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable sha256:previous)" run sterenn-updates-helper rollback
{ logged "bootc rollback" && [[ "$(cat "${T}/hold/update-hold")" == "sha256:booted 45.20261127" ]]; } \
    && ok || fail "rollback: ${output}"
# bootc never ends: asked once more, unless its work is done, which a second
# rollback would undo
for hanging in yes:2 done:1; do
    HANGING="${hanging%:*}" BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable sha256:previous)" \
        run sterenn-updates-helper rollback
    { [[ "${status}" == 0 && "$(cat "${T}/hold/update-hold")" == "sha256:booted 45.20261127" ]] \
        && (($(grep -cx "bootc rollback" "${LOG}") == ${hanging#*:})); } \
        && ok || fail "rollback that never ends (${hanging}): ${output}"
    rm -f "${T}/turned"
done
# Nothing says whether it did: the version left stays set aside
HANGING="done" SILENT=1 BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable sha256:previous)" \
    run sterenn-updates-helper rollback
{ [[ "${status}" == 1 && "$(cat "${T}/hold/update-hold")" == "sha256:booted 45.20261127" ]] \
    && (($(grep -cx "bootc rollback" "${LOG}") == 1)); } \
    && ok || fail "rollback, then no status: ${output}"
rm -f "${T}/turned"
BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable)" run sterenn-updates-helper rollback
{ [[ "${status}" == 1 ]] && ! logged "bootc rollback"; } && ok || fail "rollback without a previous version: ${output}"
BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable sha256:previous true)" run sterenn-updates-helper rollback
{ [[ "${status}" == 0 ]] && ! logged "bootc rollback"; } && ok || fail "rollback queued twice: ${output}"
# Go back canceled before the restart: the order put back, the note gone
BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable sha256:previous true)" \
    run sterenn-updates-helper cancel-rollback
{ [[ "${status}" == 0 ]] && logged "bootc rollback" && [[ ! -e "${T}/hold/update-hold" ]]; } \
    && ok || fail "cancel-rollback: ${output}"
# Nothing queued, or a version chosen in the boot menu: nothing changes
BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable sha256:previous)" \
    run sterenn-updates-helper cancel-rollback
{ [[ "${status}" == 0 ]] && ! logged "bootc rollback"; } && ok || fail "cancel-rollback, nothing queued: ${output}"
echo "sha256:older 45.20261120" > "${T}/hold/update-hold"
BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable sha256:previous true)" \
    run sterenn-updates-helper cancel-rollback
{ [[ "${status}" == 1 && "$(cat "${T}/hold/update-hold")" == "sha256:older 45.20261120" ]] \
    && ! logged "bootc rollback"; } && ok || fail "cancel-rollback, chosen at startup: ${output}"
# A second rollback that fails leaves the note
echo "sha256:booted 45.20261127" > "${T}/hold/update-hold"
FAILING=rollback BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable sha256:previous true)" \
    run sterenn-updates-helper cancel-rollback
{ [[ "${status}" == 1 && "$(cat "${T}/hold/update-hold")" == "sha256:booted 45.20261127" ]]; } \
    && ok || fail "cancel-rollback failed, note kept: ${output}"
# (nor when nothing says whether it worked: 2 is for a wrong use)
HANGING="done" SILENT=1 BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable sha256:previous true)" \
    run sterenn-updates-helper cancel-rollback
{ [[ "${status}" == 1 && -s "${T}/hold/update-hold" ]]; } \
    && ok || fail "cancel-rollback, then no status: ${status}, ${output}"
rm -f "${T}/turned"
rm -f "${T}/hold/update-hold"
# The previous version chosen in the boot menu, then kept: the other one is
# set aside
BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable sha256:previous true)" run sterenn-updates-helper keep
{ logged "bootc rollback" && [[ "$(cat "${T}/hold/update-hold")" == "sha256:previous 45.20261126" ]]; } \
    && ok || fail "keep: ${output}"
BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable sha256:previous)" run sterenn-updates-helper keep
{ [[ "${status}" == 0 ]] && ! logged "bootc rollback"; } && ok || fail "keep the version that starts anyway: ${output}"
# A rollback that fails leaves the note as it was
echo "sha256:older 45.20261120" > "${T}/hold/update-hold"
FAILING=rollback BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable sha256:previous)" \
    run sterenn-updates-helper rollback
{ [[ "${status}" == 1 && "$(cat "${T}/hold/update-hold")" == "sha256:older 45.20261120" ]]; } \
    && ok || fail "failed rollback, note kept: ${output}"
rm -f "${T}/hold/update-hold"
FAILING=rollback BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable sha256:previous)" \
    run sterenn-updates-helper rollback
{ [[ "${status}" == 1 && ! -e "${T}/hold/update-hold" ]]; } && ok || fail "failed rollback, no note: ${output}"
# A full disk (/dev/full) does not stop going back
ln -s /dev/full "${T}/hold/update-hold.new"
BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable sha256:previous)" run sterenn-updates-helper rollback
{ [[ "${status}" == 0 && "${output}" == *"can bring version 45.20261127 back"* && "${output}" != *"is set aside"* ]] \
    && logged "bootc rollback" \
    && [[ ! -e "${T}/hold/update-hold" && ! -L "${T}/hold/update-hold.new" ]]; } \
    && ok || fail "rollback on a full disk: ${output}"

# Never to the version this computer left by itself, which goes back to it
# from the boot menu alone. To one left by hand, yes
echo "sha256:previous 45.20261126 by-itself" > "${T}/hold/update-hold"
BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable sha256:previous)" run sterenn-updates-helper rollback
{ [[ "${status}" == 1 && "${output}" == "Version 45.20261126 never showed"* ]] && ! logged "bootc rollback" \
    && [[ "$(cat "${T}/hold/update-hold")" == *by-itself ]]; } && ok || fail "rollback to a version left by itself: ${output}"
echo "sha256:previous 45.20261126" > "${T}/hold/update-hold"
BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable sha256:previous)" run sterenn-updates-helper rollback
{ [[ "${status}" == 0 ]] && logged "bootc rollback"; } && ok || fail "rollback to a version left by hand: ${output}"
# ... nor once a newer version was found, which removes the note
echo "sha256:previous 45.20261126" > "${T}/hold/never-shown"
rm -f "${T}/hold/update-hold"
BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable sha256:previous)" run sterenn-updates-helper rollback
{ [[ "${status}" == 1 && "${output}" == "Version 45.20261126 never showed"* ]] && ! logged "bootc rollback"; } \
    && ok || fail "rollback to a version left by itself, a newer one found: ${output}"
BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable sha256:other)" run sterenn-updates-helper rollback
{ [[ "${status}" == 0 ]] && logged "bootc rollback"; } && ok || fail "rollback to another version: ${output}"
rm -f "${T}/hold/never-shown"
rm -f "${T}/hold/update-hold"

# Go back while a new version waits for the restart: the rollback drops it,
# so it is noted for sterenn-bootc. Cancel finds it again at once
waiting="$(jq -n '{spec: {image: {image: "ghcr.io/sterenn-os/sterenn:stable"}}, status: {
    booted: {image: {imageDigest: "sha256:booted", version: "45.20261127"}},
    staged: {image: {imageDigest: "sha256:waiting", version: "45.20261129"}},
    rollback: {image: {imageDigest: "sha256:previous", version: "45.20261126"}}, rollbackQueued: false}}')"
BOOTC_STATUS="${waiting}" run sterenn-updates-helper rollback
{ logged "bootc rollback" && [[ "$(cat "${T}/hold/update-hold")" == "sha256:booted 45.20261127" \
    && "$(cat "${T}/hold/update-dropped")" == "sha256:waiting 45.20261129" ]]; } \
    && ok || fail "rollback with a version waiting: ${output}"
BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable sha256:previous true)" \
    run sterenn-updates-helper cancel-rollback
{ [[ "${status}" == 0 && ! -e "${T}/hold/update-hold" ]] && logged "bootc rollback" \
    && logged "sterenn-bootc upgrade --check"; } && ok || fail "cancel-rollback, a version was waiting: ${output}"
FAILING=rollback BOOTC_STATUS="${waiting}" run sterenn-updates-helper rollback
{ [[ "${status}" == 1 && ! -e "${T}/hold/update-hold" && ! -e "${T}/hold/update-dropped" ]]; } \
    && ok || fail "failed rollback with a version waiting: ${output}"
echo "sha256:waiting 45.20261129" > "${T}/hold/update-dropped"
BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable)" run sterenn-updates-helper channel testing
[[ ! -e "${T}/hold/update-dropped" ]] && ok || fail "channel change keeps a dropped version: ${output}"

# --- sterenn-bootc -------------------------------------------------------------
# A check that finds no update, or a download that went well, is noted for
# the Updates app. An update found or a failure is not
checked="${T}/checked/update-checked"
BOOTC_SAYS="No changes in: ghcr.io/sterenn-os/sterenn:stable" run sterenn-bootc upgrade --check
{ [[ "${status}" == 0 && "${output}" == "No changes in: "* && -e "${checked}" ]]; } \
    && ok || fail "bootc check, up to date: ${output}"
# (not written: said in the journal, the check stands)
rm -r "${checked%/*}"
touch "${checked%/*}"
BOOTC_SAYS="No changes in: ghcr.io/sterenn-os/sterenn:stable" run sterenn-bootc upgrade --check
{ [[ "${status}" == 0 && "${output}" == *"No changes in: "* ]] \
    && grep -q "^logger -t sterenn-bootc -p warning -- Could not write ${checked}" "${LOG}"; } \
    && ok || fail "bootc check, not written: ${output} $(tr '\n' ';' < "${LOG}")"
rm "${checked%/*}"
BOOTC_SAYS="Update available for: ghcr.io/sterenn-os/sterenn:stable" run sterenn-bootc upgrade --check
{ [[ "${status}" == 0 && "${output}" == "Update available for: "* && ! -e "${checked}" ]]; } \
    && ok || fail "bootc check, update found: ${output}"
# Installed from the ISO, the system never pulled its image by the tag it
# follows: bootc's first check finds the version running, which is no update
found=$'Update available for: ghcr.io/sterenn-os/sterenn:stable\n  Version: 45.20261127\n  Digest: sha256:'
BOOTC_SAYS="${found}booted" BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable)" \
    run sterenn-bootc upgrade --check
{ [[ "${status}" == 0 && "${output}" == "No changes in: ghcr.io/sterenn-os/sterenn:stable "* && -e "${checked}" ]]; } \
    && ok || fail "bootc check, version running found: ${output}"
rm -f "${checked}"
BOOTC_SAYS="${found}newer" BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable)" \
    run sterenn-bootc upgrade --check
{ [[ "${status}" == 0 && "${output}" == "Update available for: "* && ! -e "${checked}" ]] \
    && jq -e '. == {version: "45.20261127", digest: "sha256:newer"}' "${T}/progress/update-found.json" >/dev/null; } \
    && ok || fail "bootc check, newer version found and noted: ${output}"
FAILING=upgrade run sterenn-bootc upgrade --quiet
{ [[ "${status}" == 1 && ! -e "${checked}" && ! -e "${T}/progress/update-progress.jsonl" \
    && -e "${T}/progress/update-found.json" ]]; } \
    && ok || fail "bootc download failed: ${output}"
run sterenn-bootc upgrade --quiet
{ [[ "${status}" == 0 && -e "${checked}" && ! -e "${T}/progress/update-found.json" ]] \
    && logged "bootc upgrade --quiet --progress-fd 3"; } \
    && ok || fail "bootc download: ${output}"
# Right after Go back, the registry still serves the version set aside, which
# bootc already has: no upgrade, the note stays
echo "sha256:left 45.20261128" > "${T}/bootc-hold"
BOOTC_SAYS="No changes in: ghcr.io/sterenn-os/sterenn:stable" \
    BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable sha256:left)" run sterenn-bootc upgrade --quiet
{ [[ "${status}" == 0 && "${output}" == "No changes in: "* && -s "${T}/bootc-hold" ]] \
    && ! grep -q "upgrade --quiet" "${LOG}"; } && ok || fail "bootc after Go back: ${output}"
echo '{}' > "${T}/progress/update-found.json"
BOOTC_SAYS="${found}left" BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable sha256:left)" \
    run sterenn-bootc upgrade --check
{ [[ "${status}" == 0 && "${output}" == "No changes in: "* && -s "${T}/bootc-hold" \
    && ! -e "${T}/progress/update-found.json" ]]; } && ok || fail "bootc check after Go back: ${output}"
# A system that updated twice keeps bootc's note of the version left on the
# commit it went back to: a newer version is still found, and the note of
# the version set aside goes
stale="$(status_json ghcr.io/sterenn-os/sterenn:stable sha256:left false ghcr.io/sterenn-os/sterenn:stable sha256:left)"
BOOTC_SAYS="${found}newer" BOOTC_STATUS="${stale}" run sterenn-bootc upgrade --check
{ [[ "${status}" == 0 && "${output}" == "Update available for: "* && ! -e "${T}/bootc-hold" ]] \
    && jq -e '.digest == "sha256:newer"' "${T}/progress/update-found.json" >/dev/null; } \
    && ok || fail "bootc check after Go back, newer version: ${output}"
echo "sha256:left 45.20261128" > "${T}/bootc-hold"
BOOTC_SAYS="${found}newer" BOOTC_STATUS="${stale}" run sterenn-bootc upgrade --quiet
{ [[ "${status}" == 0 && ! -e "${T}/bootc-hold" ]] && logged "bootc upgrade --quiet --progress-fd 3"; } \
    && ok || fail "bootc update after Go back, newer version: ${output}"
rm -f "${T}/bootc-hold"
# An update waiting for the restart, then a newer one: the newer one is noted
BOOTC_SAYS="${found}newer" \
    BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable "" false ghcr.io/sterenn-os/sterenn:stable sha256:waiting)" \
    run sterenn-bootc upgrade --check
jq -e '.digest == "sha256:newer"' "${T}/progress/update-found.json" >/dev/null \
    && ok || fail "bootc check with an update waiting: $(cat "${T}/progress/update-found.json")"
# A check that prints no digest: bootc's note is all there is
BOOTC_SAYS=$'Update available for: ghcr.io/sterenn-os/sterenn:stable\n  Version: 45.20261127' \
    BOOTC_STATUS="$(status_json ghcr.io/sterenn-os/sterenn:stable "" false ghcr.io/sterenn-os/sterenn:stable sha256:noted)" \
    run sterenn-bootc upgrade --check
jq -e '.digest == "sha256:noted"' "${T}/progress/update-found.json" >/dev/null \
    && ok || fail "bootc check without a digest: $(cat "${T}/progress/update-found.json")"

# bootc's status as the wrapper reads it: booted digest, staged digest,
# rollback queued
state_json() { # booted [staged] [queued]
    jq -n --arg booted "$1" --arg staged "${2:-}" --argjson queued "${3:-false}" '{
        spec: {image: {image: "ghcr.io/sterenn-os/sterenn:stable"}},
        status: {
            booted: {image: {imageDigest: $booted, version: "45.20261127"}},
            staged: (if $staged == "" then null else {image: {imageDigest: $staged, version: "45.20261129"}} end),
            rollbackQueued: $queued
        }}'
}
unchanged="No changes in: ghcr.io/sterenn-os/sterenn:stable"
# Before the restart that goes back, nothing is installed, even a newer
# version: it would start instead of the previous one
echo "sha256:booted 45.20261128" > "${T}/bootc-hold"
echo "sha256:waiting 45.20261129" > "${T}/bootc-dropped"
BOOTC_SAYS="${found}newer" BOOTC_STATUS="$(state_json sha256:booted "" true)" run sterenn-bootc upgrade --quiet
{ [[ "${status}" == 0 && "${output}" == "No changes in: "* && -s "${T}/bootc-hold" && -s "${T}/bootc-dropped" ]] \
    && ! grep -q "upgrade --quiet" "${LOG}"; } && ok || fail "bootc before the restart that goes back: ${output}"
# After it, the version that waited is found again, although bootc, which
# has it already, sees no change. The upgrade stages it
echo "sha256:left 45.20261128" > "${T}/bootc-hold"
BOOTC_SAYS="${unchanged}" BOOTC_STATUS="$(state_json sha256:previous)" run sterenn-bootc upgrade --check
{ [[ "${status}" == 0 && "${output}" == "Update available for: "* && ! -e "${T}/bootc-hold" ]] \
    && jq -e '. == {version: "45.20261129", digest: "sha256:waiting"}' "${T}/progress/update-found.json" >/dev/null; } \
    && ok || fail "bootc check after going back, a version was waiting: ${output}"
echo "sha256:left 45.20261128" > "${T}/bootc-hold"
BOOTC_SAYS="${unchanged}" BOOTC_STATUS="$(state_json sha256:previous)" run sterenn-bootc upgrade --quiet
{ [[ "${status}" == 0 && ! -e "${T}/bootc-hold" && ! -e "${T}/bootc-dropped" ]] \
    && logged "bootc upgrade --quiet --progress-fd 3"; } \
    && ok || fail "bootc update after going back, a version was waiting: ${output}"
# Staged again, or behind a newer version: the note goes
echo "sha256:waiting 45.20261129" > "${T}/bootc-dropped"
BOOTC_SAYS="${unchanged}" BOOTC_STATUS="$(state_json sha256:previous sha256:waiting)" run sterenn-bootc upgrade --check
{ [[ "${output}" == "No changes in: "* && ! -e "${T}/bootc-dropped" ]]; } \
    && ok || fail "bootc check, the dropped version waits again: ${output}"
echo "sha256:waiting 45.20261129" > "${T}/bootc-dropped"
BOOTC_SAYS="${found}newer" BOOTC_STATUS="$(state_json sha256:previous)" run sterenn-bootc upgrade --check
{ jq -e '.digest == "sha256:newer"' "${T}/progress/update-found.json" >/dev/null && [[ ! -e "${T}/bootc-dropped" ]]; } \
    && ok || fail "bootc check, newer than the dropped version: ${output}"
# With a version set aside, a check that fails installs nothing: the upgrade
# would stage bootc's last download, the version set aside. Its error is
# noted for the Updates app, and a check that works removes it.
echo "sha256:left 45.20261128" > "${T}/bootc-hold"
FAILING=upgrade BOOTC_ERROR="error: Fetching manifest: 503 Service Unavailable" \
    BOOTC_STATUS="$(state_json sha256:previous)" run sterenn-bootc upgrade --quiet
{ [[ "${status}" == 1 && -s "${T}/bootc-hold" ]] && ! grep -q "upgrade --quiet" "${LOG}" \
    && [[ "$(cat "${T}/progress/update-error")" == "error: Fetching manifest: 503 Service Unavailable" ]]; } \
    && ok || fail "bootc after going back, registry error: ${output}"
rm -f "${T}/bootc-hold"
BOOTC_SAYS="${unchanged}" BOOTC_STATUS="$(state_json sha256:booted)" run sterenn-bootc upgrade --check
[[ ! -e "${T}/progress/update-error" ]] && ok || fail "bootc check keeps an old error: ${output}"
FAILING=upgrade BOOTC_ERROR="error: Creating importer: A signature was required" run sterenn-bootc upgrade --quiet
{ [[ "${status}" == 1 && "$(cat "${T}/progress/update-error")" == *"A signature was required" ]]; } \
    && ok || fail "bootc download error not noted: ${output}"
rm -f "${T}/bootc-dropped" "${T}/progress/update-error"

# --- sterenn-parental-helper -------------------------------------------------
export UID_bob=1001 UID_admin=1000 GROUPS_admin=wheel UID_daemon=2
rules='{"limit":{"enabled":true,"weekdays":5000,"weekend":-3.5},"bedtime":{"enabled":false,"start":1260,"end":420},"web_filter":true,"apps":{"enabled":true,"allowed":["org.mozilla.firefox","a;b","../x",3,"org.mozilla.firefox"]},"sites":{"blocked":["roblox.com","Bad.com","a.com --server=1.2.3.4","x","-a.com",3],"exceptions":["vikidia.org","a b.com"],"allowed":["lumni.fr"],"social":true},"family_folder":false,"extra":"x"}'
printf '%s\n' "${rules}" > "${T}/input"
INPUT="${T}/input" run sterenn-parental-helper set bob
want='{"limit":{"enabled":true,"weekdays":1440,"weekend":0,"days":[1440,1440,1440,1440,1440,0,0],"warn_only":false},"bedtime":{"enabled":false,"start":1260,"start_weekend":1260,"end":420},"web_filter":true,"apps":{"enabled":true,"allowed":["org.mozilla.firefox"]},"sites":{"blocked":["roblox.com"],"exceptions":["vikidia.org"],"allowed":["lumni.fr"],"social":true,"only_allowed":false},"family_folder":false,"phone":true,"board":true,"videos":false,"torrents":false,"browser_vpns":false,"school":{"enabled":false,"apps":["edu.mit.Scratch","org.kde.gcompris","org.libreoffice.LibreOffice"],"sites":[]}}'
{ [[ "${status}" == 0 && "$(cat "${T}/rules/bob.json")" == "${want}" ]] \
    && logged "usermod -aG sterenn-children bob" && logged "systemctl start sterenn-parental-controls.service" \
    && ! grep -q "^held" "${LOG}"; } \
    && ok || fail "set bob: ${output} $(cat "${T}/rules/bob.json" 2>/dev/null)"
# Readable by the parents and by bob only
{ [[ "$(stat -c %a "${T}/rules/bob.json")" == 640 ]] && logged "chown root:wheel ${T}/rules/bob.json.tmp" \
    && logged "setfacl -m u:bob:r ${T}/rules/bob.json.tmp"; } && ok || fail "rights of bob's rules: $(cat "${LOG}")"
# Without ACLs: still closed to the others, read through bob's own group,
# and said in the journal
FAILING="setfacl" INPUT="${T}/input" run sterenn-parental-helper set bob
{ [[ "${status}" == 0 && "$(stat -c %a "${T}/rules/bob.json")" == 640 ]] \
    && logged "chgrp bob ${T}/rules/bob.json.tmp" \
    && grep -q "^logger .*No ACL on bob's rules" "${LOG}"; } && ok || fail "rules without ACLs: ${output} $(cat "${LOG}")"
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
printf '%s\n' '{"limit":{"enabled":false,"weekdays":60,"weekend":60},"bedtime":{"enabled":false,"start":0,"end":0},"web_filter":true,"torrents":1}' > "${T}/input"
INPUT="${T}/input" run sterenn-parental-helper set bob
{ [[ "${status}" != 0 ]] && jq -e '.torrents == true' "${T}/rules/bob.json" >/dev/null; } \
    && ok || fail "set bob with torrents not true or false: ${output}"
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
# All goes well: the account, its password, its rules, its picture, which
# is where the app reads it once the helper ends
rm -f "${T}/created"
INPUT="${T}/input" run sterenn-parental-helper add-child lea Léa "${T}/faces/rocket.png"
{ [[ "${status}" == 0 && "$(cat "${T}/rules/lea.json")" == "${want}" ]] \
    && logged "useradd --create-home --comment Léa lea" && logged "chpasswd " \
    && logged "usermod -aG sterenn-children lea" && ! grep -q userdel "${LOG}" \
    && grep -q "Account lea created" <<<"${output}" \
    && cmp "${T}/faces/rocket.png" "${T}/icons/lea"; } \
    && ok || fail "add-child lea: ${output} ($(tr '\n' ';' < "${LOG}"))"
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
rm -f "${T}/icons" "${T}/created" "${T}/rules/lea.json"
# The login screen's pictures, one run at a time, under a lock for root alone.
# On a full disk, the picture there stays. The next accounts get theirs
echo "Icon=${T}/faces/rocket.png" | tee "${T}/accounts/ana" > "${T}/accounts/tom"
run sterenn-login-pictures
{ [[ "${status}" == 0 && "${output}" == "ana: rocket.png"* ]] && cmp "${T}/faces/rocket.png" "${T}/icons/tom" \
    && [[ "$(/usr/bin/stat -c %a "${T}/pictures.lock")" == 600 ]]; } && ok || fail "login-pictures: ${output}"
echo "a planet" > "${T}/faces/rocket.png"
FULL=1 run sterenn-login-pictures
{ [[ "${status}" == 1 && "$(cat "${T}/icons/ana" "${T}/icons/tom")" == $'a rocket\na rocket' ]] \
    && grep -q "^tom: could not copy rocket.png$" <<<"${output}"; } && ok || fail "login-pictures, full disk: ${output}"
exec {held}>"${T}/pictures.lock"
flock "${held}"
run sterenn-login-pictures
exec {held}>&-
{ [[ "${status}" == 0 && "$(cat "${T}/icons/ana" "${T}/icons/tom")" == $'a planet\na planet' ]] \
    && [[ -z "$(find "${T}/icons" -name '.*.new')" ]]; } && ok || fail "login-pictures, another one runs: ${output}"
rm -rf "${T}/icons" "${T}/accounts"/*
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
run sterenn-parental-helper read
expected="$(for file in "${T}/rules/bob.json" "${T}/state/bob.json" "${T}/state/bob.history/2026-12.json"; do
    printf '%s %s\n' "${file}" "$(stat -c %s "${file}")"; cat "${file}"; done)"
{ [[ "${status}" == 0 && "${output}" == "${expected}" ]] && ! grep -q secret <<<"${output}"; } \
    && ok || fail "read: ${output}"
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
{ [[ "${status}" == 0 ]] && grep -q "Could not copy ${T}/rules/bob.json" <<<"${output}" \
    && grep -qxF "${T}/rules/bob.json 0" <<<"${output}" \
    && grep -q '"name":"Léa"' <<<"${output}"; } && ok || fail "read, a damaged file: ${output}"
rm -rf "${T}/state" "${T}/secret" "${STUBS}/dd"

# The apps for children, from Flathub
run sterenn-parental-helper install-apps edu.mit.Scratch net.supertuxkart.SuperTuxKart
{ [[ "${status}" == 0 ]] \
    && logged "flatpak install --system --noninteractive -y flathub edu.mit.Scratch net.supertuxkart.SuperTuxKart"; } \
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
printf '2468\n' > "${T}/input"
INPUT="${T}/input" run sterenn-parental-helper set-code
{ [[ "${status}" == 0 && "$(cat "${T}/rules/code.hash")" == 2468 ]] && logged "sterenn-parental-daemon code-set"; } \
    && ok || fail "set-code 2468: ${output}"
# No code any more: its file goes, and nothing else changes (the code is
# kept for the tests below)
cp "${T}/rules/code.hash" "${T}/code.hash"
before="$(ls "${T}/rules" | wc -l)"
run sterenn-parental-helper remove-code
{ [[ "${status}" == 0 && ! -e "${T}/rules/code.hash" && ! -s "${LOG}" \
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
for user in admin lea; do
    run sterenn-parental-helper answer "${user}" site scratch.mit.edu always
    { [[ "${status}" == 1 ]] && ! grep -q "parental-daemon" "${LOG}"; } && ok || fail "answer for ${user}: ${output}"
done
# More time for today, the time chosen
run sterenn-parental-helper answer bob time 60-late today
{ [[ "${status}" == 0 ]] && logged "sterenn-parental-daemon answer bob time - today" && named 60-late; } \
    && ok || fail "answer time: ${output}"
# The name on the standard input, as the window gives it
printf 'scratch.mit.edu\n' > "${T}/input"
INPUT="${T}/input" run sterenn-parental-helper answer bob site - always
{ [[ "${status}" == 0 ]] && logged "sterenn-parental-daemon answer bob site - always" && named scratch.mit.edu \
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
# 500 sites at most: one more is refused, and none is lost
jq '.sites.allowed = [range(500) | "s\(.).example"]' "${T}/bob.before" > "${T}/rules/bob.json"
cp "${T}/rules/bob.json" "${T}/bob.full"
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
LINK_STATUS=3 run sterenn-parental-helper link
{ [[ "${status}" == 3 ]] && logged "systemctl stop sterenn-family-link.service" \
    && grep -q -- "--remove-service=sterenn-family-link" "${LOG}" \
    && ! grep -q -- "--permanent" "${LOG}"; } && ok || fail "link, wrong code: ${output}"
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
said="logger -t sterenn-parental-helper -p warning -- Linked computers: could not"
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

# --- sterenn-parental-extend -------------------------------------------------
mkdir -p "${T}/state"
now="$(date +%s)"
# Three days old, an hour old, and given while the clock was a month ahead:
# it could be behind now, only what is old goes
printf '%s 30 bedtime\n%s 0\n%s 0\n' "$((now - 3 * 86400))" "$((now - 3600))" "$((now + 30 * 86400))" \
    > "${T}/state/bob.extra"
run sterenn-parental-extend bob 30 late
mapfile -t lines < "${T}/state/bob.extra"
{ [[ "${status}" == 0 && "${#lines[@]}" == 3 && "${lines[0]}" == "$((now - 3600)) 0" \
    && "${lines[1]}" == "$((now + 30 * 86400)) 0" \
    && "${lines[2]}" =~ ^[0-9]+\ 30\ late\ $(date +%F)$ ]] && ! grep -q "^held" "${LOG}"; } \
    && ok || fail "extend bob 30 late: ${output} ${lines[*]}"
{ [[ "$(stat -c %a "${T}/state/bob.extra")" == 640 ]] && logged "chown root:wheel ${T}/state/bob.extra.tmp" \
    && logged "setfacl -m u:bob:r ${T}/state/bob.extra.tmp"; } && ok || fail "rights of bob's grants: $(cat "${LOG}")"
# Two at the same moment: both count
both "sterenn-parental-extend bob 15" "sterenn-parental-extend bob 45"
{ [[ "${status}" == 0 && "$(tail -n 2 "${T}/state/bob.extra" | cut -d ' ' -f 2 | sort | xargs)" == "15 45" \
    && "$(/usr/bin/stat -c %a "${T}/locks/parental-requests-bob.lock")" == 600 ]]; } \
    && ok || fail "two at once: ${output} $(cat "${T}/state/bob.extra")"
# No lock can be made (/run is full): given all the same
mv "${T}/locks" "${T}/locks.kept"
touch "${T}/locks"
run sterenn-parental-extend bob 20
{ [[ "${status}" == 0 && "$(tail -n 1 "${T}/state/bob.extra" | cut -d ' ' -f 2)" == 20 ]]; } \
    && ok || fail "extend without a lock: ${output}"
rm "${T}/locks"
run sterenn-parental-extend bob day
[[ "$(tail -n 1 "${T}/state/bob.extra")" =~ ^[0-9]+\ 0\ $(date +%F)$ ]] && ok || fail "extend bob day: ${output}"
# What the child asked for, allowed until midnight with a parent's password
run sterenn-parental-extend bob allow app com.discordapp.Discord
{ [[ "${status}" == 0 ]] && logged "sterenn-parental-daemon answer bob app com.discordapp.Discord today here"; } \
    && ok || fail "extend bob allow: ${output}"
for user in lea ../bob; do
    run sterenn-parental-extend "${user}" 30
    { [[ "${status}" == 1 ]] && [[ ! -e "${T}/state/${user}.extra" ]]; } && ok || fail "extend ${user}: ${output}"
done

# --- sterenn-parental-extend-code --------------------------------------------
# Only for the account that runs it, through pkexec, then the code decides
export NAME_1001=bob
printf '2468\n' > "${T}/input"
INPUT="${T}/input" run sterenn-parental-extend-code bob 30
{ [[ "${status}" == 1 ]] && ! grep -q parental "${LOG}"; } && ok || fail "extend-code without pkexec: ${output}"
PKEXEC_UID=1001 INPUT="${T}/input" run sterenn-parental-extend-code lea 30
{ [[ "${status}" == 1 ]] && ! grep -q parental "${LOG}"; } && ok || fail "extend-code for another account: ${output}"
lines_before="$(wc -l < "${T}/state/bob.extra")"
PKEXEC_UID=1001 INPUT="${T}/input" run sterenn-parental-extend-code bob 30
{ [[ "${status}" == 0 && "$(wc -l < "${T}/state/bob.extra")" == $((lines_before + 1)) ]] \
    && logged "sterenn-parental-daemon code-check bob"; } && ok || fail "extend-code with the code: ${output}"
printf '1357\n' > "${T}/input"
PKEXEC_UID=1001 INPUT="${T}/input" run sterenn-parental-extend-code bob 30
{ [[ "${status}" == 10 && "${output}" == 2 && "$(wc -l < "${T}/state/bob.extra")" == $((lines_before + 1)) ]]; } \
    && ok || fail "extend-code with a wrong code: ${status} ${output}"
# Or a parent's password, the parent chosen in the window
printf 'secret\n' > "${T}/input"
PKEXEC_UID=1001 INPUT="${T}/input" run sterenn-parental-extend-code --parent marie bob 30
{ [[ "${status}" == 0 && "$(wc -l < "${T}/state/bob.extra")" == $((lines_before + 2)) ]] \
    && logged "sterenn-parental-daemon password-check bob marie"; } && ok || fail "extend-code with a password: ${output}"
PKEXEC_UID=1001 INPUT="${T}/input" run sterenn-parental-extend-code --parent alex bob 30
{ [[ "${status}" == 10 && "$(wc -l < "${T}/state/bob.extra")" == $((lines_before + 2)) ]]; } \
    && ok || fail "extend-code with another parent's password: ${status} ${output}"
PKEXEC_UID=1001 INPUT="${T}/input" run sterenn-parental-extend-code --parent marie lea 30
{ [[ "${status}" == 1 ]] && ! grep -q parental "${LOG}"; } && ok || fail "extend-code with a password for another account: ${output}"
# A site the child asked for, allowed until midnight on its own screen
printf '2468\n' > "${T}/input"
PKEXEC_UID=1001 INPUT="${T}/input" run sterenn-parental-extend-code bob allow site scratch.mit.edu
{ [[ "${status}" == 0 ]] && logged "sterenn-parental-daemon code-check bob" \
    && logged "sterenn-parental-daemon answer bob site scratch.mit.edu today here"; } \
    && ok || fail "extend-code allow: ${output}"
# ... its name on the line before the code
printf 'scratch.mit.edu\n2468\n' > "${T}/input"
PKEXEC_UID=1001 INPUT="${T}/input" run sterenn-parental-extend-code bob allow site -
{ [[ "${status}" == 0 ]] && logged "sterenn-parental-daemon code-check bob" \
    && logged "sterenn-parental-daemon answer bob site - today here" && named scratch.mit.edu; } \
    && ok || fail "extend-code allow, the name on the input: ${output}"
printf 'scratch.mit.edu\n1357\n' > "${T}/input"
PKEXEC_UID=1001 INPUT="${T}/input" run sterenn-parental-extend-code bob allow site -
{ [[ "${status}" == 10 ]] && ! grep -q "answer" "${LOG}"; } \
    && ok || fail "extend-code allow with a wrong code, the name on the input: ${output}"
printf '1357\n' > "${T}/input"
PKEXEC_UID=1001 INPUT="${T}/input" run sterenn-parental-extend-code bob allow site scratch.mit.edu
{ [[ "${status}" == 10 ]] && ! grep -q "answer" "${LOG}"; } && ok || fail "extend-code allow with a wrong code: ${output}"
# When a code, and a password, can be typed again: for that account alone,
# and nothing given
run sterenn-parental-extend-code --waits bob
{ [[ "${status}" == 1 ]] && ! grep -q parental "${LOG}"; } && ok || fail "extend-code --waits without pkexec: ${output}"
PKEXEC_UID=1001 run sterenn-parental-extend-code --waits lea
{ [[ "${status}" == 1 ]] && ! grep -q parental "${LOG}"; } && ok || fail "extend-code --waits for another account: ${output}"
lines_before="$(wc -l < "${T}/state/bob.extra")"
PKEXEC_UID=1001 run sterenn-parental-extend-code --waits bob
{ [[ "${status}" == 0 && "${output}" == "0 1700000000" && "$(wc -l < "${T}/state/bob.extra")" == "${lines_before}" ]] \
    && logged "sterenn-parental-daemon code-waits" && ! grep -q "code-check\|answer" "${LOG}"; } \
    && ok || fail "extend-code --waits: ${status} ${output}"

# --- sterenn-parental-ask ----------------------------------------------------
# Only for the account that runs it, through pkexec. The service decides
run sterenn-parental-ask bob site scratch.mit.edu
{ [[ "${status}" == 1 ]] && ! grep -q parental "${LOG}"; } && ok || fail "ask without pkexec: ${output}"
PKEXEC_UID=1001 run sterenn-parental-ask lea site scratch.mit.edu
{ [[ "${status}" == 1 ]] && ! grep -q parental "${LOG}"; } && ok || fail "ask for another account: ${output}"
PKEXEC_UID=1001 run sterenn-parental-ask bob app com.discordapp.Discord
{ [[ "${status}" == 0 ]] && logged "sterenn-parental-daemon ask bob app com.discordapp.Discord"; } \
    && ok || fail "ask: ${output}"

# --- Every program that pkexec starts -----------------------------------------
# It has the umask of the account that asks: each script sets its own first
# (sterenn-backup, compiled, does too: build_files/99-tests.sh)
for helper in $(sed -n 's/.*policykit\.exec\.path">\([^<]*\)<.*/\1/p' \
    system_files/usr/share/polkit-1/actions/*.policy | sort -u); do
    [[ -f "system_files${helper}" ]] || continue
    [[ "$(grep -vE '^(#|$|set )' "system_files${helper}" | head -n 1)" == "umask 022" ]] \
        && ok || fail "${helper} keeps the umask of the account that asks"
done

echo "helpers: ${pass} checks passed, ${failures} failed"
((failures == 0))
