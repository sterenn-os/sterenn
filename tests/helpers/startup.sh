#!/usr/bin/bash
# Checks of the small scripts that services and udev start as root: updates
# signed, FlatPark off, the installation's record, the NVIDIA parts of Flatpak
# apps, the installer's disk options, USB sticks, "Switch user", the shell of
# the rescue mode, the apps of the first start, the hooks of the first start
# (tests/check-helpers.sh)
# shellcheck source=tests/helpers/common.sh
source "$(dirname "$0")/common.sh"

# The commands run that match, in order: those given, or none
ran() { [[ "$(grep -E "$1" "${LOG}")" == "${2:-}" ]]; }
quiet() { [[ "${status}" == 0 && -z "${output}" ]]; }

# --- sterenn-signed-updates --------------------------------------------------
copy sterenn-signed-updates -e "s|/usr/libexec/sterenn-bootc|${STUBS}/sterenn-bootc|" \
    -e "s|^LOCK=/run/sterenn-versions.lock$|LOCK=${T}/versions.lock|" \
    -e "s|^HOLD=/var/lib/sterenn/update-hold$|HOLD=${T}/update-hold|" \
    -e "s|/etc/containers/policy.json|${T}/policy.json|"
follows() { # image [transport] [signature]
    BOOTC_STATUS="$(jq -n --arg image "$1" --arg transport "${2:-registry}" --arg signature "${3:-}" \
        '{spec: {image: ({image: $image, transport: $transport} + if $signature == "" then {} else {signature: $signature} end)}}')"
    export BOOTC_STATUS
}
echo '{"transports": {"docker": {"ghcr.io/sterenn-os": [{"type": "sigstoreSigned"}]}}}' > "${T}/policy.json"
for image in ghcr.io/sterenn-os/sterenn:stable GHCR.io/Sterenn-OS/sterenn-nvidia:testing; do
    follows "${image}"
    run sterenn-signed-updates
    { [[ "${status}" == 0 && "${output}" == "${image}: turning on the signature check" ]] \
        && ran "bootc switch" "sterenn-bootc switch --enforce-container-sigpolicy ${image}"; } \
        && ok || fail "signed-updates, ${image}: ${output}"
done
follows ghcr.io/sterenn-os/sterenn:stable
rm "${T}/versions.lock"
run sterenn-signed-updates --dry-run
{ [[ "${status}" == 0 && ! -e "${T}/versions.lock" ]] && says "would turn on the signature check" && ran "bootc switch"; } \
    && ok || fail "signed-updates --dry-run: ${output}"
for policy in '{"transports": {"docker": {"ghcr.io/sterenn-os": [{"type": "insecureAcceptAnything"}]}}}' '{}'; do
    echo "${policy}" > "${T}/policy.other"
    mv "${T}/policy.json" "${T}/policy.kept"
    mv "${T}/policy.other" "${T}/policy.json"
    run sterenn-signed-updates
    { [[ "${status}" == 0 ]] && says "no Sterenn OS key in" && ran "bootc switch"; } \
        && ok || fail "signed-updates, policy ${policy}: ${output}"
    mv "${T}/policy.kept" "${T}/policy.json"
done
follows ghcr.io/sterenn-os/sterenn:stable registry containerPolicy
run sterenn-signed-updates
{ [[ "${status}" == 0 ]] && says "signature check already on (containerPolicy)" && ran "bootc switch"; } \
    && ok || fail "signed-updates, already on: ${output}"
for args in "ghcr.io/sterenn-os-evil/sterenn:stable" "quay.io/other/image:latest" \
    "ghcr.io/sterenn-os/sterenn:stable oci"; do
    # shellcheck disable=SC2086 # one or two words
    follows ${args}
    run sterenn-signed-updates
    { [[ "${status}" == 0 ]] && says "nothing to do" && ran "bootc switch"; } \
        && ok || fail "signed-updates, ${args}: ${output}"
done
# ... nor while a "Go back" waits for the restart: the new image would start.
# Nor after it, as the image can be the version left
follows ghcr.io/sterenn-os/sterenn:stable
BOOTC_STATUS="$(jq '.status.rollbackQueued = true' <<<"${BOOTC_STATUS}")" run sterenn-signed-updates
{ [[ "${status}" == 0 ]] && says "the signature check waits" && ran "bootc switch"; } \
    && ok || fail "signed-updates, going back: ${output}"
echo "sha256:left 45.20261128" > "${T}/update-hold"
run sterenn-signed-updates
{ [[ "${status}" == 0 ]] && says "the signature check waits" && ran "bootc switch"; } \
    && ok || fail "signed-updates, a version set aside: ${output}"
rm "${T}/update-hold"
BOOTC_STATUS='{"spec": {}}' run sterenn-signed-updates
{ [[ "${status}" == 0 && "${output}" == *"(none:none): nothing to do" ]] && ran "bootc switch"; } \
    && ok || fail "signed-updates, no image followed: ${output}"
# No "Go back" comes between what it reads and what it changes
stub sterenn-bootc 'is-free "${T}/versions.lock"
has-no-lock
echo "alone: ${STERENN_VERSIONS_LOCKED:-}" >> "${LOG}"
printf "%s\n" "${BOOTC_STATUS}"'
follows ghcr.io/sterenn-os/sterenn:stable
run sterenn-signed-updates
{ [[ "${status}" == 0 && "$(stat -c %a "${T}/versions.lock")" == 600 ]] \
    && ran "" "$(for command in "status --json" "switch --enforce-container-sigpolicy ghcr.io/sterenn-os/sterenn:stable"; do
        printf '%s\n' "sterenn-bootc ${command}" "held: ${T}/versions.lock" "alone: 1"
    done)"; } && ok || fail "signed-updates, the versions' lock: ${output} $(cat "${LOG}")"
# (without a lock when it cannot be made)
rm "${T}/versions.lock"
mkdir "${T}/versions.lock"
run sterenn-signed-updates
{ [[ "${status}" == 0 ]] && ran "bootc switch" "sterenn-bootc switch --enforce-container-sigpolicy ghcr.io/sterenn-os/sterenn:stable"; } \
    && ok || fail "signed-updates, no lock: ${output}"
rmdir "${T}/versions.lock"

# --- sterenn-flatpark-off ----------------------------------------------------
copy sterenn-flatpark-off -e "s|^STAMP=/var/lib/sterenn/flatpark-off-done$|STAMP=${T}/done/flatpark|" \
    -e "s|/var/lib/flatpak/repo/flatpark.filter|${T}/flatpark.filter|"
# The remotes from $REMOTES, the applications and their remote from $APPS, the
# extensions installed from $EXTENSIONS
stub flatpak 'case "$1" in
    remotes) printf "%s\n" ${REMOTES} ;;
    list) printf "%b" "${APPS}" ;;
    info) [[ " ${EXTENSIONS} " == *" ${@: -1} "* ]] ;;
    *) [[ " ${FAILING:-} " != *" flatpak "* ]] ;;
esac'
export REMOTES="" APPS="" EXTENSIONS=""
flatpark() { # what, the change expected
    { [[ "${status}" == 0 && -e "${T}/done/flatpark" ]] && ran "^flatpak remote-" "$2"; } \
        && ok || fail "flatpark-off, $1: ${output}"
    rm -rf "${T}/done"
}
touch "${T}/flatpark.filter"
REMOTES="flathub flatpark-other" run sterenn-flatpark-off
flatpark "not there" ""
APPS="org.a.App\tflathub\norg.b.App\tflatpark\norg.c.App\tflatpark\n" REMOTES="flathub flatpark" run sterenn-flatpark-off
says "at the lowest priority: org.b.App org.c.App" && ok || fail "flatpark-off, the apps kept: ${output}"
[[ -e "${T}/flatpark.filter" ]] && ok || fail "flatpark-off: its list of apps is gone with apps from it"
flatpark "with apps from it" "flatpak remote-modify --system --prio=0 flatpark"
APPS="org.a.App\tflathub\n" REMOTES="flathub flatpark" run sterenn-flatpark-off
[[ ! -e "${T}/flatpark.filter" ]] && says "Removing the FlatPark remote" && ok || fail "flatpark-off, its list of apps: ${output}"
flatpark "no app from it" "flatpak remote-delete --system flatpark"
# It failed: tried again at the next start
FAILING=flatpak REMOTES="flatpark" run sterenn-flatpark-off
[[ "${status}" != 0 && ! -e "${T}/done" ]] && ok || fail "flatpark-off that fails: ${output}"

# --- sterenn-nvidia-flatpak-gl -----------------------------------------------
copy sterenn-nvidia-flatpak-gl -e "s|/sys/module/nvidia/version|${T}/nvidia|"
echo 610.55.04 > "${T}/nvidia"
gl=org.freedesktop.Platform.GL.nvidia-610-55-04
gl32=org.freedesktop.Platform.GL32.nvidia-610-55-04
for case in "0|" "0|${gl}" "0|${gl32}" "0|org.freedesktop.Platform.GL.nvidia-600-1" "1|${gl} ${gl32}"; do
    EXTENSIONS="${case#*|}" run sterenn-nvidia-flatpak-gl check
    { [[ "${status}" == "${case%%|*}" ]] && says "for driver 610.55.04 $( ((status)) && echo already || echo missing)" \
        && ran "^flatpak install"; } && ok || fail "nvidia-flatpak-gl check ${case}: ${status}, ${output}"
done
run sterenn-nvidia-flatpak-gl sync
{ [[ "${status}" == 0 ]] && says "Installing" \
    && ran . "flatpak install --system --noninteractive --assumeyes flathub ${gl} ${gl32}"; } \
    && ok || fail "nvidia-flatpak-gl sync: ${output}"
for args in "" remove; do
    run sterenn-nvidia-flatpak-gl ${args}
    { [[ "${status}" == 2 ]] && says "Usage: " && ran .; } && ok || fail "nvidia-flatpak-gl ${args}: ${output}"
done

# --- sterenn-fix-aleph -------------------------------------------------------
copy sterenn-fix-aleph -e "s|^ALEPH=/sysroot/|ALEPH=${T}/|" -e "s|/usr/libexec/sterenn-bootc|${STUBS}/sterenn-bootc|"
aleph="${T}/.bootc-aleph.json"
# How /sysroot is mounted
stub findmnt '[[ "$*" == "-no OPTIONS /sysroot" ]] && echo "${SYSROOT}"'
stub mount '[[ " ${FAILING:-} " != *" $2 "* ]]'
export SYSROOT="rw,relatime,errors=remount-ro"
BOOTC_STATUS='{"status": {"booted": {"image": {"version": "45.20261127"}}}}'
run sterenn-fix-aleph
{ quiet && ran .; } && ok || fail "fix-aleph, no record: ${output}"
for kept in '{"image": "x", "version": "45"}' '["a", null]' '{"image": null'; do
    echo "${kept}" > "${aleph}"
    SYSROOT=ro run sterenn-fix-aleph
    { [[ "${status}" == 0 && "$(cat "${aleph}")" == "${kept}" ]] && ran .; } \
        && ok || fail "fix-aleph, ${kept} changed: ${output}"
done
null='{"image": "x", "version": null, "timestamp": null}'
for case in "45.20261127|${BOOTC_STATUS}" 'unknown|{"status": {}}' "unknown|none"; do
    echo "${null}" > "${aleph}"
    BOOTC_STATUS="${case#*|}" run sterenn-fix-aleph
    { [[ "${status}" == 0 ]] && says "Repaired ${aleph} (null values replaced, version ${case%%|*})" \
        && jq -e --arg version "${case%%|*}" '. == {image: "x", version: $version, timestamp: ""}' "${aleph}" \
        && ran "^(mount|sync)" "sync -f ${aleph}"; } > /dev/null && ok || fail "fix-aleph ${case}: ${output}"
done
# A disk that is read-only is so again, as far as it can be
for failing in "" remount,ro; do
    echo "${null}" > "${aleph}"
    SYSROOT=ro,relatime FAILING="${failing}" run sterenn-fix-aleph
    { [[ "${status}" == 0 && ! -e "${aleph}.tmp" ]] && says Repaired && ran "^(mount|sync)" "mount -o remount,rw /sysroot
sync -f ${aleph}
mount -o remount,ro /sysroot"; } && ok || fail "fix-aleph, read-only, failing ${failing}: ${output}"
done

# --- sterenn-root-mount-options ----------------------------------------------
unset SYSROOT
copy sterenn-root-mount-options -e "s|/etc/fstab|${T}/fstab|g"
stub findmnt 'case "$*" in
    "-n -o FSTYPE /sysroot") echo "${SYSROOT-btrfs}" ;;
    "-n -o FSTYPE /var") echo "${VAR-btrfs}" ;;
    "-n -o MAJ:MIN /sysroot") echo 0:35 ;;
    "-n -o MAJ:MIN /var") echo "${NUMBER:-0:35}" ;;
esac'
fstab() { # the options of "/" [its file system]
    printf '%s\n' "# / btrfs" "#UUID=old / btrfs discard 0 0" "UUID=boot /boot ext4 noatime 1 2" \
        "UUID=root / ${2:-btrfs} $1 0 0" "UUID=other / btrfs nossd 0 0" > "${T}/fstab"
}
fstab "subvol=root,compress=zstd:1,ro,x-systemd.device-timeout=0,subvolid=5,noatime,defaults,nofail,auto,rw,noauto,"
run sterenn-root-mount-options
{ [[ "${status}" == 0 && "${output}" == "Applying compress=zstd:1,noatime to the root btrfs filesystem" ]] \
    && ran "^mount" "mount --options-mode ignore -o remount,compress=zstd:1,noatime /var"; } \
    && ok || fail "root-mount-options: ${output}"
for case in SYSROOT=ext4 VAR=ext4 VAR= NUMBER=0:40; do
    (export "${case?}"; run sterenn-root-mount-options; quiet && ran "^mount") \
        && ok || fail "root-mount-options, ${case}"
done
fstab subvol=root,rw
run sterenn-root-mount-options
{ quiet && ran "^mount"; } && ok || fail "root-mount-options, nothing to apply: ${output}"
rm "${T}/fstab"
run sterenn-root-mount-options
{ quiet && ran "^mount"; } && ok || fail "root-mount-options, no fstab: ${output}"

# --- sterenn-usb-cache -------------------------------------------------------
copy sterenn-usb-cache -e "s|/sys/|${T}/sys/|g"
port="${T}/sys/devices/pci/usb2/2-1"
mkdir -p "${port}/host/block/sdb" "${T}/sys/devices/pci/host/block/sdc" "${T}/sys/class/block"
ln -s "${port}/host/block/sdb" "${T}/sys/class/block/sdb"
ln -s "${T}/sys/devices/pci/host/block/sdc" "${T}/sys/class/block/sdc"
cache() { # MiB, disk, usb|sd [the port's speed]
    [[ -z "${4:-}" ]] || echo "$4" > "${port}/speed"
    run sterenn-usb-cache "$2" "$3"
    [[ "${status}" == 0 && "${output}" == "STERENN_WRITE_CACHE=$(($1 * 1024 * 1024))" ]] \
        && ok || fail "usb-cache ${*:2}: ${output}"
}
cache 16 sdc usb
cache 64 sdb usb 5000
cache 64 sdb usb 10000
cache 16 sdb sd 5000
cache 16 sdb usb 480
cache 16 sdb usb 1.5
cache 16 sdb usb unknown
# Already in use: its writes stay as they are
DISK_MOUNTPOINTS=$'\n/run/initramfs/live' run sterenn-usb-cache sdb usb
quiet && ok || fail "usb-cache, a disk in use: ${output}"
for args in "../sdb usb" "sdb" ""; do
    # shellcheck disable=SC2086 # none to two words
    run sterenn-usb-cache ${args}
    [[ "${status}" != 0 && "${output}" != *STERENN* ]] && ok || fail "usb-cache ${args}: ${output}"
done

# --- sterenn-login-screen ----------------------------------------------------
copy sterenn-login-screen -e ''
# The sessions from $SESSIONS: "<id> <class> <seat> <state> <console>|...". The
# login screens already started from $ACTIVE
stub loginctl 'IFS="|" read -ra sessions <<<"${SESSIONS}"
case "$1" in
    list-sessions) for session in "${sessions[@]}"; do echo "  ${session%% *} 1000 lea seat0"; done ;;
    show-session) for session in "${sessions[@]}"; do
        read -r id Class Seat State VTNr <<<"${session}"
        [[ "${id}" != "$2" || "${Class}" == gone ]] || { echo "${!4}"; exit 0; }
    done
    exit 1 ;;
esac'
stub busctl
stub systemctl '[[ "$2" != is-active || " ${ACTIVE:-} " == *" $3 "* ]]'
changes="^(loginctl activate|systemctl start|busctl)"
SESSIONS="3 user seat0 active 2|5 greeter seat0 online 7" run sterenn-login-screen
{ [[ "${status}" == 0 && "${output}" == "Showing the login screen of session 5" ]] \
    && ran "${changes}" "loginctl activate 5"; } && ok || fail "login-screen, one is there: ${output}"
# Another one starts on the first console that is free, from 7
new_one() { # console, sessions
    SESSIONS="$2" run sterenn-login-screen
    { [[ "${status}" == 0 && "${output}" == "Starting a login screen on console $1" ]] \
        && ran "${changes}" "systemctl start sterenn-login-screen@$1.service
busctl call org.freedesktop.login1 /org/freedesktop/login1/seat/seat0 org.freedesktop.login1.Seat SwitchTo u $1"; } \
        && ok || fail "login-screen, console $1 with $2: ${output}"
}
new_one 7 "3 user seat0 active 2"
new_one 7 "3 user seat0 active 2|5 greeter seat0 closing 1"
new_one 7 "3 user seat0 active 2|5 greeter seat1 online 1|6 gone"
new_one 8 "3 user seat0 active 7"
ACTIVE="sterenn-login-screen@8.service sterenn-login-screen@9.service" new_one 10 "3 user seat0 active 7"
ACTIVE="$(printf 'sterenn-login-screen@%s.service ' {7..63})" SESSIONS="3 user seat0 active 2" run sterenn-login-screen
{ [[ "${status}" == 1 && "${output}" == "No free console for another login screen" ]] && ran "${changes}"; } \
    && ok || fail "login-screen, no console left: ${output}"

# --- sterenn-rescue-shell ----------------------------------------------------
sed "s|/proc/cmdline|${T}/cmdline|" system_files/usr/lib/systemd/system-generators/sterenn-rescue-shell > "${T}/rescue-shell"
chmod +x "${T}/rescue-shell"
grep -q "< ${T}/cmdline$" "${T}/rescue-shell" || fail "rescue-shell: the kernel's command line of this computer"
opens() { # the command line, the services whose shell opens without a password
    local folder expected="" name
    folder="$(mktemp -d)"
    echo "$1" > "${T}/cmdline"
    run rescue-shell "${folder}"
    for name in ${2:-}; do
        expected+="${folder}/${name}.service.d/10-sterenn-rescue-shell.conf:[Service]
${folder}/${name}.service.d/10-sterenn-rescue-shell.conf:Environment=SYSTEMD_SULOGIN_FORCE=1
"
    done
    { quiet && [[ "$(grep -r "" "${folder}" | sort -r)" == "$(sort -r <<<"${expected}" | sed '/^$/d')" ]]; } \
        && ok || fail "rescue-shell, $1: ${output} $(grep -r "" "${folder}")"
}
opens "BOOT_IMAGE=/vmlinuz root=UUID=1 rw quiet"
opens "root=UUID=1 systemd.unit=multi-user.target rescued 10 bs"
for word in systemd.unit=rescue.target rescue single s S 1; do opens "root=UUID=1 ${word} quiet" rescue; done
for word in systemd.unit=emergency.target emergency -b; do opens "root=UUID=1 ${word}" emergency; done
opens "rescue emergency" "emergency rescue"

# --- 90-sterenn-first-apps (NetworkManager) ----------------------------------
sed "s|^DONE=/run/|DONE=${T}/run/|" \
    system_files/usr/lib/NetworkManager/dispatcher.d/90-sterenn-first-apps > "${T}/first-apps"
chmod +x "${T}/first-apps"
grep -qx "DONE=${T}/run/sterenn/first-apps-online" "${T}/first-apps" || fail "first-apps: the mark of this computer"
stub systemctl '[[ "$1" != show ]] || echo "${STATE:-active}"'
network() { # what NetworkManager says, of the internet
    CONNECTIVITY_STATE="$2" run first-apps "" "$1"
}
for case in "connectivity-change PORTAL" "connectivity-change LIMITED" "up FULL"; do
    # shellcheck disable=SC2086 # two words
    network ${case}
    { quiet && ran .; } && ok || fail "first-apps, ${case}: ${output}"
done
# The service has not run yet, is off (the live session), or runs
for state in inactive activating; do
    STATE="${state}" network connectivity-change FULL
    { quiet && ran "start|reset"; } && ok || fail "first-apps, ${state}: ${output}"
done
for state in active failed; do
    rm -rf "${T}/run"
    STATE="${state}" network connectivity-change FULL
    { quiet && ran "start|reset" "systemctl reset-failed flatpak-preinstall.service
systemctl start --no-block sterenn-flatpak-catalog.service
systemctl restart --no-block flatpak-preinstall.service"; } && ok || fail "first-apps, the internet comes, ${state}: ${output}"
done
network connectivity-change FULL
{ quiet && ran .; } && ok || fail "first-apps, the internet comes back: ${output}"

# --- The setup hooks, each run once ------------------------------------------
# What says which ones are done: libsetup.sh, by itself first
setup="${PWD}/system_files/usr/lib/ublue/setup-services"
printf '#!/usr/bin/bash\nsource "%s/libsetup.sh"\n"$@"\n' "${setup}" > "${T}/library"
chmod +x "${T}/library"
stub mv 'sleep "${SLOW:-0}"; [[ " ${FAILING:-} " != *" mv "* ]] && exec /usr/bin/mv "$@"'
export HOME="${T}/home"
records="${HOME}/.local/share/ublue/setup_versioning.json"
holds() { [[ "$(jq -c .version "${records}")" == "$1" && "$(find "${records%/*}" -type f | wc -l)" == 2 ]]; }
to_do() { run library version-script-check "$@" && [[ "${status}" == 0 ]]; }
is_done() { run library version-script-check "$@" && [[ "${status}" == 1 ]] && says "Exiting as current version ($3) for $2-$1"; }
{ to_do one system 1 && [[ -z "${output}" ]] && holds null; } && ok || fail "library, nothing done yet: ${output}"
rm -r "${HOME}"
run library version-script-commit one system 1
{ quiet && holds '{"system":{"one":"1"}}'; } && ok || fail "library, the first one: ${output}"
# (in one step: from a file beside it, not from another file system)
grep -q "^mv ${records}\.[^ /]* ${records}$" "${LOG}" && ok || fail "library, how it is written: $(cat "${LOG}")"
{ is_done one system 1 && to_do one system 2 && to_do one user 1 && to_do two system 1; } && ok || fail "library, one is done: ${output}"
run library version-script-commit one system 2
{ quiet && holds '{"system":{"one":"2"}}' && to_do one system 1; } && ok || fail "library, a new version: ${output}"
# Two at once: none is lost, and a question waits for the answer
both "library version-script-commit one user 1" "library version-script-commit two system 1"
{ quiet && holds '{"system":{"one":"2","two":"1"},"user":{"one":"1"}}'; } && ok || fail "library, two at once: ${output}"
DELAY=0.2 both "library version-script-commit three system 1" "library version-script-check three system 1"
[[ "${status}" == 1 ]] && ok || fail "library, asked while it is written: ${output}"
# What cannot be written is not done, and leaves nothing behind
before="$(jq -c .version "${records}")"
FAILING="mv" run library version-script-commit four system 1
{ [[ "${status}" == 1 ]] && says "failed to install version update for system-four" && holds "${before}"; } \
    && ok || fail "library, not written: ${output}"
echo '{"version":"another shape"}' > "${records}"
run library version-script-commit four system 1
{ [[ "${status}" == 1 ]] && says "failed to write version update for system-four" && holds '"another shape"'; } \
    && ok || fail "library, another shape: ${output}"
# A damaged file starts over
for damaged in '{"version":' ""; do
    for asked in to_do "run library version-script-commit"; do
        echo "${damaged}" > "${records}"
        { ${asked} one system 1 && says "is malformed; resetting"; } && ok || fail "library, '${damaged}' in the file: ${output}"
    done
done
holds '{"system":{"one":"1"}}' && ok || fail "library, after a damaged file: $(cat "${records}")"

# $DONE: what was done before. What the hook records then goes in the log
hook() { # name, its path
    sed -e "s|^source /usr/lib/ublue/setup-services/libsetup.sh$|source ${T}/libsetup.sh|" \
        -e "s|/usr/libexec/sterenn-boot-names|sterenn-boot-names|" \
        "system_files/usr/share/ublue-os/$2" > "${T}/$1"
    chmod +x "${T}/$1"
    grep -qxE "source (${T}/libsetup.sh|\"\\$\{LIBSETUP\}\")" "${T}/$1" || fail "$1: not the library of this test"
}
{ echo "source '${setup}/libsetup.sh'"; cat <<'EOT'; } > "${T}/libsetup.sh"
mktemp() { command -p mktemp "$@"; }
mv() { command -p mv "$@"; }
rm -f "${SETUP_CHECKER_FILE}"
while read -r one; do [[ -z "${one}" ]] || version-script-commit ${one}; done <<< "${DONE:-}"
eval "really-$(declare -f version-script-commit)"
version-script-commit() { [[ " ${FAILING:-} " != *" record "* ]] && really-version-script-commit "$@" && echo "recorded $*" >> "${LOG}"; }
EOT
# "Basic Graphics Mode" does not outlive the installation
hook basic-graphics system-setup.hooks.d/05-basic-graphics.sh
stub plymouth '[[ " ${FAILING:-} " != *" plymouth "* ]]'
# The boot menu's program says what it took away from $OPTIONS, if anything
stub unshare 'shift; exec "$@"'
stub sterenn-boot-names '[[ " ${FAILING:-} " != *" boot-names "* ]] || exit 1
[[ " ${OPTIONS:-} " != *" $2 "* ]] || echo "Without $2"'
# (in mounts of its own, where /boot can be written)
without() { printf 'unshare --mount sterenn-boot-names --without %s\nsterenn-boot-names --without %s\n' "$1" "$1"; }
away="$(without nomodeset)"
for failing in "" plymouth; do
    FAILING="${failing}" OPTIONS="root=UUID=1 nomodeset quiet" run basic-graphics
    { [[ "${status}" == 0 ]] && ran "" "${away}
recorded basic-graphics system 1
plymouth display-message --text=Finishing the installation
systemctl reboot"; } && ok || fail "basic graphics ${failing}: ${output}"
done
OPTIONS="root=UUID=1 quiet nomodeset2" run basic-graphics
{ quiet && ran "" "${away}
recorded basic-graphics system 1"; } && ok || fail "no basic graphics: ${output}"
# Put there later, on purpose: it stays
DONE="basic-graphics system 1" OPTIONS=nomodeset run basic-graphics
{ [[ "${status}" == 0 ]] && ran ""; } && ok || fail "basic graphics, a second time: ${output}"
DONE="framework system 2" OPTIONS=nomodeset run basic-graphics
{ [[ "${status}" == 0 ]] && ran "" "recorded basic-graphics system 1"; } && ok || fail "basic graphics, an older computer: ${output}"
# Tried again at the next start when it failed, without a restart
for failing in boot-names record; do
    FAILING="${failing}" OPTIONS=nomodeset run basic-graphics
    { [[ "${status}" != 0 ]] && ran "" "${away}"; } && ok || fail "basic graphics, ${failing} fails: ${output}"
done

# The first account may use Tailscale without a password
hook tailscale-hook privileged-setup.hooks.d/10-tailscale.sh
stub tailscale '[[ " ${FAILING:-} " != *" tailscale "* ]]'
PKEXEC_UID=1000 GECOS_1000=Lea run tailscale-hook
{ [[ "${status}" == 0 ]] && ran "^(tailscale|recorded)" "tailscale set --operator=1000
recorded tailscale privileged 1"; } && ok || fail "tailscale: ${output}"
FAILING=tailscale PKEXEC_UID=1000 GECOS_1000=Lea run tailscale-hook
{ [[ "${status}" != 0 ]] && ran "^recorded"; } && ok || fail "tailscale, not running: ${output}"
DONE="tailscale privileged 1" PKEXEC_UID=1000 GECOS_1000=Lea run tailscale-hook
{ [[ "${status}" == 0 && ! -s "${LOG}" ]]; } && ok || fail "tailscale, a second time: ${output}"

# --- The hooks of some computers, and what runs the hooks --------------------
# (their own ways to a test's folder: $SYSROOT, $LIBSETUP, $HOOKRUNNER)
export SYSROOT="${T}/pc" LIBSETUP="${T}/libsetup.sh"
for name in 10-framework 11-asus; do hook "${name#*-}-hook" "system-setup.hooks.d/${name}.sh"; done
mkdir -p "${SYSROOT}"/{proc,sys/devices/virtual/dmi/id,etc/modprobe.d,etc/udev/rules.d}
dmi() { printf '%s\n' "$2" > "${SYSROOT}/sys/devices/virtual/dmi/id/$1"; }
pc() { # chassis vendor, product, BIOS, processor
    dmi chassis_vendor "$1"
    dmi product_name "$2"
    dmi bios_version "$3"
    printf 'processor : %s\nvendor_id : '"$4"'\n' 0 1 > "${SYSROOT}/proc/cpuinfo"
}
framework() { # what it is, commands expected, words expected
    run framework-hook
    { [[ "${status}" == 0 ]] && says "${3:-}" && ran "" "${2:+$2
}recorded framework system 5"; } && ok || fail "framework, $1: ${output}, ran: $(cat "${LOG}")"
}
sleep_rule="${SYSROOT}/etc/udev/rules.d/20-suspend-fixes.rules"
sound="${SYSROOT}/etc/modprobe.d/alsa.conf"
has() { [[ -f "$1" ]] && ok || fail "framework, $2: $(basename "$1") is not there"; }
has_not() { [[ ! -e "$1" ]] && ok || fail "framework, $2: $(basename "$1") is there"; }

# A kernel option that is no longer needed, on Framework's Intel computers. The
# version that runs loses it where it is: writing it again would push the
# earlier one off the disk
option=module_blacklist=hid_sensor_hub
starts_with() { echo "root=UUID=1 $* quiet" > "${SYSROOT}/proc/cmdline"; }
pc Framework "Laptop 13 (12th Gen Intel Core)" 03.08 GenuineIntel
starts_with "${option}"
DONE="framework system 2" OPTIONS="quiet ${option}" framework "Intel, the old option" "$(without "${option}")" "Without ${option}"
# Installed in "Basic Graphics Mode": the versions before did not put it right
starts_with nomodeset
for before in 2 4; do
    DONE="framework system ${before}" OPTIONS="quiet nomodeset" \
        framework "Intel, basic graphics, after version ${before}" "${away}" "Without nomodeset"
done
# Asked for by a person, on a computer that had none of this
framework "Intel, a new computer" "$(without "${option}")" "Framework Laptop 13 detected"
# Tried again at the next start
FAILING=boot-names run framework-hook
{ [[ "${status}" != 0 ]] && ran "" "$(without "${option}")"; } && ok || fail "framework, the option stays: ${output}"
starts_with "${option}"
pc Framework "Laptop 16 (AMD Ryzen 7040 Series)" 03.08 AuthenticAMD
framework "AMD"
has_not "${sleep_rule}" "a Laptop 16"
pc Other "Laptop 13 (AMD Ryzen 7040Series)" 03.05 GenuineIntel
framework "another maker"
has_not "${sleep_rule}" "another maker"
# The sound setting that an earlier version wrote goes, not a person's own
pc Framework "Laptop 13 (AMD Ryzen AI 300 Series)" 03.05 AuthenticAMD
echo "options snd-hda-intel index=1,0 model=auto,dell-headset-multi" > "${sound}"
framework "the old sound setting" "" "Removing obsolete 3.5mm audio jack fix"
has_not "${sound}" "the old sound setting"
echo "options snd-hda-intel model=dell-headset-multi" > "${sound}"
framework "a person's sound setting"
has "${sound}" "a person's sound setting"
# Its keyboard wakes the Ryzen 7040 up, before BIOS 3.09
pc Framework "Laptop 13 (AMD Ryzen 7040Series)" 03.05 AuthenticAMD
framework "BIOS 3.05" "" "with BIOS 03.05 < 3.09"
grep -qx 'ACTION=="add", SUBSYSTEM=="serio", DRIVERS=="atkbd", ATTR{power/wakeup}="disabled"' "${sleep_rule}" \
    && ok || fail "framework: no rule for the keyboard"
echo "# changed by hand" > "${sleep_rule}"
pc Framework "Laptop 13 (AMD Ryzen 7040Series)" 03.08 AuthenticAMD
framework "BIOS 3.08, the rule there"
grep -qx "# changed by hand" "${sleep_rule}" && ok || fail "framework: the rule there was written again"
pc Framework "Laptop 13 (AMD Ryzen 7040Series)" 03.09 AuthenticAMD
framework "BIOS 3.09" "" "Removing old suspend workaround"
has_not "${sleep_rule}" "BIOS 3.09"
echo "# old" > "${sleep_rule}"
pc Framework "Laptop 13 (AMD Ryzen AI 300 Series)" 03.05 AuthenticAMD
framework "Ryzen AI 300"
has_not "${sleep_rule}" "Ryzen AI 300"
# A virtual machine without these descriptions
rm "${SYSROOT}"/sys/devices/virtual/dmi/id/*
framework "no description"
DONE="framework system 5" run framework-hook
{ [[ "${status}" == 0 && ! -s "${LOG}" ]]; } && ok || fail "framework, a second time: ${output}"

# ASUS laptops: the service that a person installed starts by itself
stub systemctl '[[ "|${BROKEN:-}|" != *"|$*|"* ]]'
stub udevadm '[[ "|${BROKEN:-}|" != *"|$*|"* ]]'
asks="systemctl list-unit-files asusd.service"
starts="systemctl enable --now asusd.service
systemctl list-unit-files asus-shutdown.service"
devices="udevadm control --reload
udevadm trigger"
asus() { # what it is, commands expected, words expected
    run asus-hook
    { [[ "${status}" == 0 ]] && says "${3:-}" && ran "" "${2:-}"; } && ok || fail "asus, $1: ${output}, ran: $(cat "${LOG}")"
}
asus "no description"
dmi sys_vendor "ASUSTeK COMPUTER INC."
for chassis in 10 30; do
    dmi chassis_type "${chassis}"
    asus "a laptop (${chassis})" "${asks}
${starts}
systemctl enable --now asus-shutdown.service
${devices}
recorded asus system 1" "ASUS hardware detected"
    says "ASUS system setup complete" && ok || fail "asus: ${output}"
done
DONE="asus system 1" asus "a second time" "${asks}"
BROKEN="list-unit-files asusd.service" asus "nothing installed" "${asks}" "asusd.service not present yet"
BROKEN="list-unit-files asus-shutdown.service" asus "without its second service" "${asks}
${starts}
${devices}
recorded asus system 1" "asus-shutdown.service not present"
# Tried again at the next start
for broken in "enable --now asusd.service" "enable --now asus-shutdown.service" "control --reload" trigger; do
    BROKEN="${broken}" asus "${broken} fails" "${asks}
${starts}
systemctl enable --now asus-shutdown.service
${devices}" "setup incomplete"
done
dmi chassis_type 3
asus "a desktop computer"
dmi sys_vendor "LENOVO"
dmi chassis_type 10
asus "another maker"

# What the services and pkexec start: each hook of its folder, in order, even
# after one that fails
export HOOKRUNNER="${setup}/hookrunner.sh"
export SETUP_CONFIG_FILE="${T}/setup.json"
for kind in system privileged; do
    cp "system_files/usr/bin/ublue-${kind}-setup" "${T}/${kind}-setup"
    mkdir -p "${T}/${kind} hooks"
    printf 'echo "%s one $(umask)" >> "${LOG}"\nexit 1\n' "${kind}" > "${T}/${kind} hooks/10-one.sh"
    printf 'echo "%s two" >> "${LOG}"\n' "${kind}" > "${T}/${kind} hooks/20-two.sh"
done
jq -n --arg folder "${T}" '{"system-hooks-directory": "\($folder)/system hooks",
    "privileged-hooks-directory": "\($folder)/privileged hooks"}' > "${SETUP_CONFIG_FILE}"
(umask 022 && run system-setup && quiet && ran "" "system one 0022
system two") && ok || fail "system-setup: $(cat "${LOG}")"
(umask 077 && run privileged-setup && quiet && ran "" "privileged one 0022
privileged two") && ok || fail "privileged-setup: $(cat "${LOG}")"
echo '{"system-hooks-directory": "/nowhere"}' > "${SETUP_CONFIG_FILE}"
run system-setup
{ quiet && ran ""; } && ok || fail "system-setup, no folder: ${output}"
mkdir "${T}/none"
jq -n --arg folder "${T}/none" '{"system-hooks-directory": $folder}' > "${SETUP_CONFIG_FILE}"
run system-setup
{ quiet && ran ""; } && ok || fail "system-setup, an empty folder: ${output}"
# Without these settings, the folder of the image. They can ask for each command
printf '#!/usr/bin/bash\numask 022\nsource "${HOOKRUNNER}"\nrun_setup_hooks system-hooks-directory "${T}/system hooks"\n' > "${T}/runner"
chmod +x "${T}/runner"
for settings in "" "{" "{}" '{"verbose": true}'; do
    rm -f "${SETUP_CONFIG_FILE}"
    [[ -z "${settings}" ]] || echo "${settings}" > "${SETUP_CONFIG_FILE}"
    run runner
    { ran "" "system one 0022
system two" && if [[ "${settings}" == *verbose* ]]; then says "+ bash"; else quiet; fi; } \
        && ok || fail "the hooks, settings '${settings}': ${output}"
done

finish
