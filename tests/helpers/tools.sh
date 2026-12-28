#!/usr/bin/bash
# Checks of sterenn-tools-helper (tests/check-helpers.sh)
# shellcheck source=tests/helpers/common.sh
source "$(dirname "$0")/common.sh"

# Anything else is refused before any change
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
run sterenn-tools-helper --help
{ [[ "${status}" == 0 && ! -s "${LOG}" ]] && says "Usage: sterenn-tools-helper clean" && says "rename the computer"; } \
    && ok || fail "--help: ${status}, ${output}"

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
# (without a time limit where the firmware can). Not twice
for failing in "" mok-timeout; do
    FAILING="${failing}" run sterenn-tools-helper driver-key
    { [[ "${status}" == 0 ]] && logged "mokutil --timeout -1" && logged "mokutil --import ${T}/key.der" \
        && says "At the next restart" && says "type the password \"sterennos\"" && ! grep -qv '^mokutil ' "${LOG}"; } \
        && ok || fail "driver-key ${failing}: ${output}"
done
for version in 0.7.2 0.7.3; do
    ENROLLED="${version}" run sterenn-tools-helper driver-key
    { [[ "${status}" == 0 && "${output}" == "The driver key is already enrolled." ]] && ! grep -q import "${LOG}"; } \
        && ok || fail "driver-key, enrolled, mokutil ${version}: ${output}"
done

# OpenTabletDriver: nothing changes when the download is not the one pinned
CORRUPT=1 run sterenn-tools-helper tablet-driver on
{ [[ "${status}" != 0 ]] && ! grep -q '^flatpak' "${LOG}" && [[ ! -e "${T}/etc/modprobe.d" ]] && tidy; } \
    && ok || fail "tablet driver from a corrupt download: ${output}"
# Else the app for everyone, its rules, Linux's drivers set aside at once
# (whether these drivers run or not)
ran() { grep -vE '^(curl|mktemp|getenforce) ' "${LOG}"; }
for failing in "" modprobe; do
    FAILING="${failing}" run sterenn-tools-helper tablet-driver on
    { [[ "${status}" == 0 ]] && grep -q uaccess "${T}/etc/udev/rules.d/71-opentabletdriver.rules" \
        && [[ "$(cat "${T}/etc/modprobe.d/blacklist-opentabletdriver.conf")" == $'blacklist hid_uclogic\nblacklist wacom' ]] \
        && tidy && diff - <(ran) <<'EOF'; } && ok || fail "tablet driver on ${failing}: ${output}"
flatpak install --system --noninteractive flathub net.opentabletdriver.OpenTabletDriver
modprobe -r hid_uclogic wacom
udevadm control --reload
udevadm trigger --subsystem-match=hidraw --subsystem-match=misc --subsystem-match=usb
EOF
done
# Removed: Linux's drivers take the tablets back
run sterenn-tools-helper tablet-driver off
{ [[ "${status}" == 0 && ! -e "${T}/etc/udev/rules.d/71-opentabletdriver.rules" ]] \
    && [[ ! -e "${T}/etc/modprobe.d/blacklist-opentabletdriver.conf" ]] && diff - <(ran) <<'EOF'; } \
    && ok || fail "tablet driver off: ${output}"
flatpak info --system net.opentabletdriver.OpenTabletDriver
flatpak uninstall --system --noninteractive net.opentabletdriver.OpenTabletDriver
udevadm control --reload
udevadm trigger --action=add --subsystem-match=hid
EOF
# ... also when the app is gone already
FAILING=flatpak run sterenn-tools-helper tablet-driver off
{ [[ "${status}" == 0 ]] && ! grep -q "flatpak uninstall" "${LOG}" && logged "udevadm control --reload"; } \
    && ok || fail "tablet driver off, no app: ${output}"

# ROG Control Center: the service from /opt, the app for every account, the
# battery limit kept (none here: 100%)
CORRUPT=1 run sterenn-tools-helper asus on
{ [[ "${status}" != 0 && ! -e "${T}/opt/sterenn-asusctl" ]] && says "does not match its checksum" \
    && ! grep -q '^systemctl' "${LOG}" && tidy; } \
    && ok || fail "asus from a corrupt download: ${output}"
run sterenn-tools-helper asus on
desktop="${T}/local/share/applications/org.opengamingcollective.rog-control-center.desktop"
{ [[ "${status}" == 0 && -x "${T}/opt/sterenn-asusctl/bin/asusd" && -x "${T}/local/bin/rog-control-center" ]] \
    && grep -qx "ExecStart=${T}/opt/sterenn-asusctl/bin/asusd" "${T}/etc/systemd/system/asusd.service" \
    && ! grep -q ASUSD_EXEC "${T}/etc/systemd/system/asusd.service" \
    && grep -qx "Exec=${T}/local/bin/rog-control-center" "${desktop}" \
    && [[ -e "${T}/local/share/locale/fr/LC_MESSAGES/rog-control-center.mo" && -e "${T}/etc/asusd/asusd.env" ]] \
    && [[ -e "${T}/etc/udev/rules.d/99-asusd.rules" && -e "${T}/etc/dbus-1/system.d/asusd.conf" ]] \
    && [[ -x "${T}/local/bin/asusctl" && -e "${T}/opt/sterenn-asusctl/share/asusd/aura_support.ron" ]] \
    && tidy && ! grep -q "^semanage\|^restorecon" "${LOG}" && logged "asusctl battery limit 100"; } \
    && ok || fail "asus on: ${output}"
# Again, for a newer one: the older one stopped, its data replaced, its
# programs labeled for SELinux, the battery's limit as it was. What is not
# there to stop, or cannot be labeled at first, changes nothing
bin="${T}/opt/sterenn-asusctl/bin(/.*)?"
touch "${T}/opt/sterenn-asusctl/share/asusd/older"
for failing in "" "pkill asusctl restorecon semanage"; do
    FAILING="${failing}" SELINUX=Enforcing LIMIT=60 run sterenn-tools-helper asus on
    labels="semanage fcontext -a -t bin_t ${bin}"
    [[ -z "${failing}" ]] \
        || labels+=$'\n'"semanage fcontext -m -t bin_t ${bin}"$'\n'"chcon -R -t bin_t ${T}/opt/sterenn-asusctl/bin"
    { [[ "${status}" == 0 && "$(ls "${T}/opt/sterenn-asusctl/share/asusd")" == aura_support.ron ]] \
        && diff - <(ran | grep -v "^upower\|^busctl") <<EOF; } && ok || fail "asus on again, failing: ${failing}: ${output}"
${labels}
restorecon -RF ${T}/opt/sterenn-asusctl ${T}/etc/systemd/system ${T}/etc/udev/rules.d ${T}/etc/dbus-1/system.d ${T}/etc/asusd
pkill -KILL -x asus-shutdown
pkill -KILL -x asusd
systemctl daemon-reload
systemctl reset-failed asusd.service asus-shutdown.service
udevadm control --reload
systemctl start asusd.service
systemctl enable --now asus-shutdown.service
asusctl battery limit 60
EOF
done
FAILING=semanage-add SELINUX=Enforcing run sterenn-tools-helper asus on
{ [[ "${status}" == 0 ]] && logged "semanage fcontext -m -t bin_t ${bin}" && ! grep -q chcon "${LOG}"; } \
    && ok || fail "asus on, labeled before: ${output}"
FAILING=reset-failed run sterenn-tools-helper asus on
{ [[ "${status}" == 0 ]] && logged "systemctl start asusd.service"; } && ok || fail "asus on, nothing failed before: ${output}"
FAILING="pkill semanage stop disable" SELINUX=Enforcing run sterenn-tools-helper asus off
{ [[ "${status}" == 0 && ! -e "${T}/opt/sterenn-asusctl" ]] && diff - <(ran) <<EOF; } && ok || fail "asus off: ${output}"
systemctl disable --now asus-shutdown.service
systemctl stop asusd.service
pkill -KILL -x asus-shutdown
pkill -KILL -x asusd
semanage fcontext -d ${bin}
systemctl daemon-reload
udevadm control --reload
EOF
run sterenn-tools-helper asus on
run sterenn-tools-helper asus off
{ [[ "${status}" == 0 && ! -e "${T}/opt/sterenn-asusctl" && ! -e "${desktop}" && ! -e "${T}/local/bin/asusctl" ]] \
    && [[ ! -e "${T}/local/share/locale/fr/LC_MESSAGES/rog-control-center.mo" && ! -e "${T}/etc/systemd/system/asusd.service" ]] \
    && logged "systemctl disable --now asus-shutdown.service" && ! grep -q "^semanage" "${LOG}"; } \
    && ok || fail "asus off, no SELinux: ${output}"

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
printf '[Context]\nfilesystems=home;%s;\n' "${T}/mnt/Games" > "${T}/overrides/com.usebottles.bottles"
chmod 640 "${T}/fstab"
cp -p "${T}/fstab" "${T}/fstab.before"
run sterenn-tools-helper disks AAAA-BBBB=off 1234-ABCD=off
logged "systemctl daemon-reload" && [[ "$(stat -c %a "${T}/fstab")" == 640 ]] && ok || fail "disk off: fstab's rights, units not read again"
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
[[ "$(cat "${T}/overrides/com.usebottles.bottles")" == $'[Context]\nfilesystems=home;' ]] \
    && ok || fail "Bottles override: $(cat "${T}/overrides/com.usebottles.bottles")"
rm "${T}/overrides/com.usebottles.bottles"

# Two disks turned off at once: neither line stays. The lock is for root alone
sed "s|1234-ABCD ${T}/mnt/Games|CCCC-DDDD ${T}/mnt/Films|;\$!d" "${T}/fstab.before" | cat "${T}/fstab.before" - > "${T}/fstab"
both "sterenn-tools-helper disks 1234-ABCD=off" "sterenn-tools-helper disks CCCC-DDDD=off"
{ [[ "${status}" == 0 && -z "${output}" ]] && cmp -s "${T}/fstab" <(head -n 2 "${T}/fstab.before") \
    && [[ "$(/usr/bin/stat -c %a "${T}/disks.lock")" == 600 ]]; } && ok || fail "two disks off at once: ${output} $(cat "${T}/fstab")"
cp "${T}/fstab.before" "${T}/fstab"
rm "${T}/disks.lock"
mkdir "${T}/disks.lock"
run sterenn-tools-helper disks 1234-ABCD=off
{ [[ "${status}" == 0 ]] && says "Disks changed without the lock" \
    && cmp -s "${T}/fstab" <(head -n 2 "${T}/fstab.before"); } \
    && ok || fail "disk off without a lock: ${output}"
rmdir "${T}/disks.lock"

# An fstab that would not be valid any more is not written
cp "${T}/fstab.before" "${T}/fstab"
VERIFY_NEW=1 run sterenn-tools-helper disks 1234-ABCD=off
{ [[ "${status}" == 1 && "${output}" == "1234-ABCD not-closed" ]] && cmp -s "${T}/fstab.before" "${T}/fstab"; } \
    && ok || fail "invalid fstab written: ${output}"
# ... unless it was not before either. No room for the new one: the copy kept
# from the last change stays too
echo "UUID=older / ext4 defaults 0 1" > "${T}/fstab.sterenn.bak"
FAILING=mktemp-file run sterenn-tools-helper disks 1234-ABCD=off
{ [[ "${status}" == 1 && "${output}" == "1234-ABCD not-closed" ]] && cmp -s "${T}/fstab.before" "${T}/fstab" \
    && grep -q older "${T}/fstab.sterenn.bak"; } && ok || fail "no room for the new fstab: ${output}"
VERIFY_NEW=1 VERIFY_OLD=1 run sterenn-tools-helper disks 1234-ABCD=off
{ [[ "${status}" == 0 && -z "${output}" ]] && ! grep -q 1234-ABCD "${T}/fstab"; } \
    && ok || fail "fstab that was not valid before: ${output}"
cp -p "${T}/fstab.before" "${T}/fstab"

# A full disk (no file may grow): fstab and the launchers' settings stay
# whole, whatever fails first, and nothing is left beside them
full() { # helper arguments...
    output="$(trap '' XFSZ; ulimit -f 0; PATH="${STUBS}:${PATH}" "${T}/$1" "${@:2}" 2>/dev/null)" && status=0 || status=$?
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
    { [[ "${status}" == 0 && -z "${output}" && "$(cat "${T}/fstab")" == "$(cat "${T}/fstab.before")"$'\n'"${line}" ]] && tidy \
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
FAILING=systemctl run sterenn-tools-helper disks 5555-AAAA=on
[[ "${status}" == 1 && "${output}" == "5555-AAAA not-opened" ]] && ok || fail "disk on again, not opened: ${status}, ${output}"
# The person's account lets nobody read what it writes: the folder of the
# disk is for everyone. The launchers' settings, not there yet, are made
mv "${T}/overrides" "${T}/overrides.before"
umask 077
opens
umask 022
{ [[ "${status}" == 0 && "$(/usr/bin/stat -c %a "${T}/mnt/My-games" "${T}/overrides" | uniq)" == 755 \
    && "$(ls "${T}/overrides" | wc -l)" == 4 ]] && logged "systemctl daemon-reload"; } \
    && ok || fail "disk on, the account's umask: ${output}"
rm -r "${T}/overrides"
mv "${T}/overrides.before" "${T}/overrides"
# Launchers that do not get the folder: said, the disk opens all the same
printf '#!/bin/bash\n[[ "$*" != *"folder="* ]] || exit 1\nPATH="${PATH#*:}" exec awk "$@"\n' > "${STUBS}/awk"
chmod +x "${STUBS}/awk"
opens
{ [[ "${status}" == 0 && "${output}" == "The game launchers did not get ${T}/mnt/My-games" ]]; } \
    && ok || fail "disk on, launchers' settings: ${output}"
rm "${STUBS}/awk"
# An fstab that cannot be read is not replaced
rm "${T}/fstab" && mkdir "${T}/fstab"
run sterenn-tools-helper disks 5555-AAAA=on
{ [[ "${status}" == 1 && -d "${T}/fstab" ]] && says "5555-AAAA not-opened" && ! grep -q "systemctl start" "${LOG}"; } \
    && ok || fail "fstab not readable: ${output}"
rmdir "${T}/fstab"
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
    "BLANK=1 OPEN_AT=/var|system" \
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
mkdir -p "${T}/mnt/Games"
MOUNTED=0 FAILING=umount run sterenn-tools-helper disks 1234-ABCD=off
{ [[ "${status}" == 0 && "${output}" == "1234-ABCD busy-until-restart" && -d "${T}/mnt/Games" ]] \
    && ! grep -q 1234-ABCD "${T}/fstab"; } && ok || fail "busy disk off: ${output}"
# Off while it is not open: only its line and its folder go
cp "${T}/fstab.before" "${T}/fstab"
MOUNTED=1 FAILING=umount run sterenn-tools-helper disks 1234-ABCD=off
{ [[ "${status}" == 0 && -z "${output}" && ! -e "${T}/mnt/Games" ]] && ! grep -q "^umount" "${LOG}"; } \
    && ok || fail "closed disk off: ${output}"
unset PKEXEC_UID FAILING WINDOWS OPEN_AT "${!DISK_@}"

# Folder names from labels: no way out of the disks' folder
# shellcheck source=/dev/null
source <(sed -n '/^mount_name() {/,/^}/p' "${T}/sterenn-tools-helper")
# shellcheck disable=SC2034 # read by mount_name
FSTAB="${T}/fstab" MOUNT_ROOT="${T}/mnt"
# (an empty folder is used again, not one with files or named in fstab)
mkdir -p "${T}/mnt"/{Photos,Videos,Music} && touch "${T}/mnt/Photos/x"
echo "UUID=1 ${T}/mnt/Music ext4 defaults 0 2" >> "${FSTAB}"
for case in "My Disk|1234|My-Disk" "../../etc|1234|etc" "|12345678ABCD|Disk-12345678" \
    "Été 2025|1|Été-2025" ".hidden|1|hidden" 'a/b\c$(id)|1|abcid' "Photos|1|Photos-2" "Videos|1|Videos" "Music|1|Music-2"; do
    IFS='|' read -r label uuid want <<<"${case}"
    got="$(mount_name "${label}" "${uuid}")"
    [[ "${got}" == "${want}" ]] && ok || fail "mount_name '${label}': ${got}, not ${want}"
done

finish
