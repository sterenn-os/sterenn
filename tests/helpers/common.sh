#!/usr/bin/bash
# What the checks of the root helpers share (tests/check-helpers.sh), sourced
# by each of them.
#
# Each helper runs from a copy whose system paths point into a temporary
# folder, with the commands that change the system (bootc, mount,
# systemctl, useradd...) replaced by stubs that only log their arguments.
# The copy is refused if a system path is left in it, so nothing here
# touches the machine, even as root.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."
LIBEXEC="${PWD}/system_files/usr/libexec"

T="$(mktemp -d)"
trap 'rm -rf "${T}"' EXIT
STUBS="${T}/stubs"
LOG="${T}/log"
# The folders for temporary files (/run, then /tmp)
export TMPDIR="${T}/tmp"
mkdir -p "${STUBS}" "${TMPDIR}" "${T}/run"
export LOG T

failures=0
pass=0
fail() {
    echo "FAIL: $*" >&2
    failures=$((failures + 1))
}
ok() { pass=$((pass + 1)); }
# The last line of each file
finish() {
    echo "$(basename "$0" .sh): ${pass} checks passed, ${failures} failed"
    ((failures == 0 && pass > 0))
}

# --- Stubs ----------------------------------------------------------------
stub() { # name [body]
    printf '#!/usr/bin/bash\necho "%s $*" >> "${LOG}"\n%s\n' "$1" "${2:-exit 0}" > "${STUBS}/$1"
    chmod +x "${STUBS}/$1"
}
# Each fails on request: FAILING="flatpak" or "modprobe pkill"
for name in flatpak rpm-ostree chown chgrp groupadd usermod userdel hostnamectl \
    gpasswd logger modprobe udevadm pkill restorecon chcon firewall-offline-cmd; do
    stub "${name}" "[[ \" \${FAILING:-} \" != *\" ${name} \"* ]]"
done
# (FAILING="sync-name": once the new file has its name)
stub sync '[[ " ${FAILING:-} " != *" sync "* && ( "$1" != *.json || " ${FAILING:-} " != *" sync-name "* ) ]]'
# (labeled before: FAILING="semanage-add")
stub semanage '[[ " ${FAILING:-} " != *" semanage "* && ( "$2" != -a || " ${FAILING:-} " != *" semanage-add "* ) ]]'
# What the service does takes the locks of the helpers: they let go of them
# first (`is-free`, for the stubs below)
printf '#!/usr/bin/bash\n[[ ! -f "$1" ]] || flock -n "$1" true || echo "held: $1" >> "${LOG}"\n' > "${STUBS}/is-free"
# (`has-no-lock`: a program that a helper starts did not get its lock)
printf '#!/usr/bin/bash\n[[ "$(readlink /proc/$$/fd/*)" != *.lock* ]] || echo "given the lock" >> "${LOG}"\n' > "${STUBS}/has-no-lock"
chmod +x "${STUBS}/is-free" "${STUBS}/has-no-lock"
# (SLOW: how long it takes, for two helpers at once)
stub setfacl 'sleep "${SLOW:-0}"; [[ " ${FAILING:-} " != *" setfacl "* ]]'
# A disk that opens already holds the file $HOLDS. An update stopped lets go of
# the versions: $HOLDER
stub systemctl '[[ "$1 $2" != "stop uupd.service" || -z "${HOLDER:-}" ]] || kill "${HOLDER}"
[[ "$1" != start || -z "${HOLDS:-}" ]] || touch "${HOLDS}"
[[ "$*" != "start sterenn-parental-controls.service" ]] || is-free "${T}/rules.lock"
[[ " ${FAILING:-} " != *" systemctl "* && " ${FAILING:-} " != *" $1 "* ]]'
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
if [[ "$1" == answer ]]; then
    is-free "${T}/locks/parental-requests-$2.lock"
    [[ " ${FAILING:-} " != *" answer "* ]] || exit 1
fi
if [[ "$1" == code-check ]]; then [[ "$(cat)" == "$(cat "${T}/rules/code.hash")" ]] || { echo 2; exit 10; }; fi
if [[ "$1" == password-check ]]; then [[ "$3" == marie && "$(cat)" == secret ]] || { echo 1; exit 10; }; fi
[[ "$1" != code-waits ]] || echo "0 1700000000"'
# The linked computers' keys: link ends as $LINK_STATUS says, unlink
# prints the computers left ($LEFT)
stub sterenn-family-keys '[[ "$1" != answer ]] || cat > "${T}/named"
[[ "$1" != link ]] || exit "${LINK_STATUS:-0}"
[[ "$1" != unlink ]] || echo "${LEFT:-0}"'
# The firewall, running (not with FAILING="firewall-off"), with a second zone
# for the Wi-Fi, or $ZONE alone. FAILING="firewall" when it changes nothing. An
# account's full name from GECOS_<name>
stub firewall-cmd 'case "$*" in
    --state) [[ " ${FAILING:-} " != *" firewall-off "* ]] ;;
    --get-default-zone) echo "${ZONE:-public}" ;;
    --get-active-zones) [[ -n "${ZONE:-}" ]] || printf "public (default)\n  interfaces: eth0\nhome\n  interfaces: wlan0\ndrop\n  sources: 10.0.0.9\n" ;;
    --get-zones) echo "block drop home public trusted" ;;
    *-service=*) [[ " ${FAILING:-} " != *" firewall "* ]] ;;
esac'
stub getent 'var="GECOS_$2"; [[ "$1" == passwd && -n "${!var:-}" ]] || exit 2
echo "$2:x:1000:1000:${!var}:/home/$2:/bin/bash"'
# The accounts useradd made are known to id (below)
stub useradd 'echo "${@: -1}" >> "${T}/created"'
# A laptop's battery, charged up to $LIMIT percent when it is set
stub upower 'echo "  /org/freedesktop/UPower/devices/line_power_AC"
echo "  /org/freedesktop/UPower/devices/battery_BAT0"'
# AccountsService: it names a picture of the system in lea's settings.
# FAILING="accounts" when it is not there, "picture" when it refuses this one
stub busctl 'case "$*" in
    *" ChargeThresholdEnabled") [[ -n "${LIMIT:-}" ]] && echo "b true" || echo "b false"; exit ;;
    *" ChargeEndThreshold") echo "u ${LIMIT}"; exit ;;
esac
[[ " ${FAILING:-} " != *" accounts "* ]] || exit 1
echo "o \"/org/freedesktop/Accounts/User1001\""
[[ "$*" != *" SetIconFile "* || " ${FAILING:-} " != *" picture "* ]] || exit 1
[[ "$*" != *" SetIconFile "* ]] || echo "Icon=${@: -1}" > "${T}/accounts/lea"'
stub pause
stub systemd-escape 'echo "unit.mount"'
stub mountpoint 'exit "${MOUNTED:-1}"'
# Secure Boot off unless SECURE_BOOT=1. The driver key enrolled with
# ENROLLED="0.7.2" or "0.7.3", the version of mokutil: the first one ends with
# a failure then. FAILING="mok-timeout": a firmware without this setting
stub mokutil '[[ "$1" != --timeout || " ${FAILING:-} " != *" mok-timeout "* ]] || exit 1
if [[ "$1" == --test-key ]]; then
    [[ -n "${ENROLLED:-}" ]] || { echo "$2 is not enrolled"; exit; }
    echo "$2 is already enrolled"
    [[ "${ENROLLED}" == 0.7.3 ]]; exit
fi
[[ "$1" != --import ]] || cat > /dev/null
[[ "$1" != --sb-state || "${SECURE_BOOT:-0}" != 1 ]] || echo "SecureBoot enabled"'
# bootc status prints $BOOTC_STATUS ($BOOTC_AFTER once it looked for an
# update), after the line it writes when another program holds the lock on the
# versions, upgrade $BOOTC_SAYS (and $BOOTC_ERROR on its error output). The
# progress of a download is shown while it lasts: "shown" is what the Updates
# app reads then. FAILING="status", "rollback", "upgrade" or "download"
stub bootc 'if [[ "$*" == *" --progress-fd 3"* ]]; then
    echo "{\"step\": 1}" >&3
    for _ in {1..50}; do [[ ! -s "${T}/progress/update-progress.jsonl" ]] || break; sleep 0.02; done
    { stat -c %a "${T}/progress/update-progress.jsonl"; cat "${T}/progress/update-progress.jsonl"; } > "${T}/shown"
    [[ -z "${SLOW_DOWNLOAD:-}" ]] || sleep 30
fi
has-no-lock
[[ "$1" != upgrade && "$1" != switch ]] || is-free "${T}/versions.lock"
case "$1" in
    status)
        [[ -z "${BOOTC_AFTER:-}" ]] || ! grep -q "^bootc upgrade" "${LOG}" || BOOTC_STATUS="${BOOTC_AFTER}"
        printf "%s\n" "Waiting for sysroot lock..." "${BOOTC_STATUS}"
        [[ " ${FAILING:-} " != *" status "* ]] ;;
    rollback)
        # AT_ROLLBACK: a note as it is by then
        [[ -z "${AT_ROLLBACK:-}" ]] || echo "noted: $(cat "${AT_ROLLBACK}")" >> "${LOG}"
        # HANGING: the first one never ends, "done" once its work is done
        if [[ -n "${HANGING:-}" ]] && (($(grep -cx "bootc rollback" "${LOG}") == 1)); then
            [[ "${HANGING}" != done ]] || touch "${T}/turned"
            exec sleep 30
        fi
        [[ " ${FAILING:-} " != *" rollback "* ]] ;;
    upgrade) [[ -z "${BOOTC_SAYS:-}" ]] || echo "${BOOTC_SAYS}"
        [[ -z "${BOOTC_ERROR:-}" ]] || echo "${BOOTC_ERROR}" >&2
        [[ " ${FAILING:-} " != *" download "* || "$*" == *" --check"* ]] || exit 1
        [[ " ${FAILING:-} " != *" upgrade "* ]] ;;
esac'
# The same answer through sterenn-bootc, with the versions the other way round
# once a rollback did its work without ending, or none with SILENT=1
# (FAILING="find": no answer about new versions, "switch": no download)
stub sterenn-bootc '[[ "$1" == status ]] || is-free "${T}/versions.lock"
has-no-lock
[[ "$1" != upgrade || " ${FAILING:-} " != *" find "* ]] || exit 1
[[ "$1" != "switch" || " ${FAILING:-} " != *" switch "* ]] || exit 1
[[ "$1" == status ]] || exit 0
[[ " ${FAILING:-} " != *" status "* ]] || exit 1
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
# fstab checks: the new file fails when VERIFY_NEW=1, the one there too when
# VERIFY_OLD=1
stub findmnt '[[ "$1" != -rno || -z "${BLANK:-}" ]] || echo
[[ "${VERIFY_OLD:-0}" != 1 || "$*" != *--verify* ]] || exit 1
[[ "$1" != -rno ]] || printf "%s\n" "${OPEN_AT:-}"
[[ "$1" != --verify ]] || sleep "${SLOW:-0}"
[[ "${VERIFY_NEW:-0}" == 1 && "$*" == *--verify*fstab.* ]] && exit 1; exit 0'
# No room for a folder with FAILING="mktemp", for a file with "mktemp-file"
stub mktemp 'kind=mktemp; [[ "$1" == -d ]] || kind=mktemp-file
[[ " ${FAILING:-} " != *" ${kind} "* ]] || exit 1; exec /usr/bin/mktemp "${@/#\/run/${T}/run}"'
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

# Downloads: the fake releases made below (CORRUPT=1: the same files, but not
# the bytes pinned)
stub curl 'out=""; prev=""
for arg in "$@"; do [[ "${prev}" != -o ]] || out="${arg}"; prev="${arg}"; done
case "${@: -1}" in *asusctl*) cp "${T}/fake-asus.tar.gz" "${out}" ;; *) cp "${T}/fake-otd.tar.gz" "${out}" ;; esac
[[ "${CORRUPT:-0}" != 1 ]] || { gzip -dc "${out}" | gzip -1 > "${out}.other" && mv "${out}.other" "${out}"; }'
# SELinux off, as on the machines running these tests, unless $SELINUX
stub getenforce 'echo "${SELINUX:-Disabled}"'

# Fake releases of OpenTabletDriver and asusctl, laid out as the real ones
fake="${T}/fake/opentabletdriver-Simple"
mkdir -p "${fake}"
echo 'KERNEL=="uinput", TAG+="uaccess"' > "${fake}/70-opentabletdriver.rules"
tar -czf "${T}/fake-otd.tar.gz" -C "${T}/fake" opentabletdriver-Simple
fake="${T}/fake/asusctl-6.5.0-ubuntu-22.04-amd64/usr"
mkdir -p "${fake}"/{bin,lib/systemd/system,lib/udev/rules.d,share/dbus-1/system.d,share/asusd,share/rog-gui,share/applications} \
    "${fake}"/share/{locale/fr/LC_MESSAGES,metainfo,icons/hicolor/512x512/apps}
for program in asusd asus-shutdown rog-control-center; do printf '#!/bin/sh\n' > "${fake}/bin/${program}"; done
printf '#!/bin/bash\necho "asusctl $*" >> "${LOG}"\n[[ " ${FAILING:-} " != *" asusctl "* ]]\n' > "${fake}/bin/asusctl"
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
        echo "helpers/common.sh: ${helper} keeps a system path (above): add it to its copy" >&2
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
    -e "s|^LEFT=/run/sterenn/left$|LEFT=${T}/left|" \
    -e "s|^PROGRESS=/run/sterenn/update-progress.jsonl$|PROGRESS=${T}/progress/update-progress.jsonl|" \
    -e "s|/usr/libexec/sterenn-bootc|${STUBS}/sterenn-bootc|g" -e "s|^ROLLBACK_SECONDS=90$|ROLLBACK_SECONDS=1|" \
    -e "s|^LOCK=/run/sterenn-versions.lock$|LOCK=${T}/versions.lock|" -e "s|flock -w 240|flock -w \${LOCK_WAIT:-1}|" \
    -e "s|/etc/pki/akmods/certs/akmods-ublue.der|${T}/key.der|" \
    -e "s|/usr/libexec/sterenn-tools-helper|${T}/sterenn-tools-helper|"
copy sterenn-parental-helper \
    -e "s|^CONFIG_DIR=/var/lib/sterenn/parental-rules$|CONFIG_DIR=${T}/rules|" \
    -e "s|^STATE_DIR=/var/lib/sterenn/parental-controls$|STATE_DIR=${T}/state|" \
    -e "s|^LINK_DIR=/var/lib/sterenn/family-link$|LINK_DIR=${T}/link|" \
    -e "s|^LOCK=/run/sterenn-parental-rules.lock$|LOCK=${T}/rules.lock|" -e "s|flock -w 10|flock -w \${LOCK_WAIT:-1}|" \
    -e "s|^KEYS=/usr/libexec/sterenn-family-keys$|KEYS=${STUBS}/sterenn-family-keys|" \
    -e "s|^HOMEBREW=.*|HOMEBREW=${T}/linuxbrew|" -e "s|^SUDOERS=.*|SUDOERS=${T}/sudoers|" \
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
    -e "s|^STATUS_SECONDS=30$|STATUS_SECONDS=5|; s/|| sleep 2$/|| pause 2/" \
    -e "s|^BOOTC=/usr/bin/bootc$|BOOTC=${STUBS}/bootc|" \
    -e "s|^HOLD=/var/lib/sterenn/update-hold$|HOLD=${T}/bootc-hold|" \
    -e "s|^DROPPED=/var/lib/sterenn/update-dropped$|DROPPED=${T}/bootc-dropped|" \
    -e "s|^PROGRESS=/run/sterenn/update-progress.jsonl$|PROGRESS=${T}/progress/update-progress.jsonl|" \
    -e "s|^FOUND=/run/sterenn/update-found.json$|FOUND=${T}/progress/update-found.json|" \
    -e "s|^ERROR=/run/sterenn/update-error$|ERROR=${T}/progress/update-error|" \
    -e "s|^CHECKED=/var/lib/sterenn/update-checked$|CHECKED=${T}/checked/update-checked|" \
    -e "s|^NEWEST=/var/lib/sterenn/update-newest$|NEWEST=${T}/checked/update-newest|" \
    -e "s|^LOCK=/run/sterenn-versions.lock$|LOCK=${T}/versions.lock|" \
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
# other one writes it. The second waits for the lock however slow the computer.
# It starts $DELAY later
both() { # "helper args" "helper args"
    : > "${LOG}"
    status=0
    local one other
    local -a first second
    read -ra first <<<"$1"
    read -ra second <<<"$2"
    SLOW=0.5 LOCK_WAIT=30 PATH="${STUBS}:${PATH}" "${T}/${first[0]}" "${first[@]:1}" > "${T}/one" 2>&1 < "${INPUT:-/dev/null}" &
    one=$!
    [[ -z "${DELAY:-}" ]] || sleep "${DELAY}"
    SLOW=0.5 LOCK_WAIT=30 PATH="${STUBS}:${PATH}" "${T}/${second[0]}" "${second[@]:1}" > "${T}/other" 2>&1 < "${INPUT:-/dev/null}" &
    other=$!
    wait "${one}" || status=$?
    wait "${other}" || status=$?
    output="$(cat "${T}/one" "${T}/other")"
}
logged() { grep -qxF -- "$1" "${LOG}"; }
# No temporary file is left
tidy() { [[ -z "$(find "${TMPDIR}" "${T}/run" -mindepth 1)" ]]; }
says() { [[ "${output}" == *"$1"* ]]; }
# What the last request or answer was given on its standard input
named() { [[ "$(cat "${T}/named")" == "$1" ]]; }

# Anything else than what a helper documents
refused() { # helper args...
    run "$@"
    if [[ "${status}" != 2 || "${output}" != "Usage: "* || -s "${LOG}" ]]; then
        fail "$* not refused (status ${status}, ${output}, ran: $(tr '\n' ';' < "${LOG}"))"
    else
        ok
    fi
}
# An answer of bootc status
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
