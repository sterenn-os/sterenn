# Two screens, sourced at the end of the cut install test
user_env="XDG_RUNTIME_DIR=/run/user/$(vm 'id -u liveuser')"
wl="$(vm "tr '\\0' '\\n' < /proc/\$(pgrep -u liveuser -x cosmic-panel | head -n 1)/environ | sed -n 's/^WAYLAND_DISPLAY=//p'")"
as_user() { vm "runuser -u liveuser -- env ${user_env} WAYLAND_DISPLAY=${wl} $*"; }
heads() { # both screens as pictures
    if [[ -n "${DISPLAY:-}" ]]; then
        import -display "${DISPLAY}" -window root -resize 960x -quality 45 "${OUT}/$1.jpg" || true
        return 0
    fi
    # QEMU stops when asked for a screen it does not have
    for h in $(seq 0 $((OUTPUTS - 1))); do
        monitor "screendump ${OUT}/$1-$h.ppm video0 $h"; sleep 2
        python3 -c "from PIL import Image; import sys; Image.open(sys.argv[1]).convert('RGB').resize((960,540)).save(sys.argv[2], quality=45)" \
            "${OUT}/$1-$h.ppm" "${OUT}/$1-$h.jpg" || true
    done
}
comp() { vm 'pgrep -u liveuser -x cosmic-comp | head -n 1' || true; }
crash() {
    echo "::error::CRASH of cosmic-comp: $*"
    sleep 8
    vm 'coredumpctl info -1 --no-pager cosmic-comp | grep -vE "Module |^ *$" | cut -c1-230 | head -n 90' || true
}
alive() { as_user "timeout 15 cosmic-randr list" >/dev/null 2>&1; }
stuck() {
    echo "::error::STUCK: $*"
    vm 'p=$(pgrep -u liveuser -x cosmic-comp | head -n 1); for t in /proc/$p/task/*; do echo "-- ${t##*/} $(cat $t/comm) $(grep State $t/status) $(cat $t/wchan)"; cat $t/syscall $t/stack; done' || echo "no SSH either"
    vm 'journalctl -b --no-pager -o short-monotonic | tail -n 150' || true
    heads "stuck-$1"
}
echo "== screens"
as_user "cosmic-randr list" || true
vm 'for c in /sys/class/drm/card*-*; do echo "$c $(cat $c/status) $(head -n1 $c/modes)"; done; uname -r; cat /proc/cmdline; systemd-analyze; systemd-analyze blame | head -n 15; du -h /usr/lib/modules/*/initramfs.img' || true
heads start
echo "== what the console shows before the desktop"
vm 'fold -w "$(stty size -F /dev/tty1 | cut -d" " -f2)" /dev/vcs1 | grep -v "^ *$"' || true
vm 'journalctl -b --no-pager -o short-monotonic -g i18n | head -n 20' || true

echo "== crash of the language screen's compositor"
vm 'coredumpctl list --no-pager; coredumpctl info -1 --no-pager cosmic-comp | grep -vE "Module |^ *$" | cut -c1-230 | head -n 70' || true

if [[ "${SCENARIO}" == installer ]]; then
echo "== the key that keeps the log"
vm 'lsblk -o NAME,FSTYPE,LABEL,MOUNTPOINTS'
vm 'findmnt -rn -o TARGET -S LABEL=JOURNAL' || echo "key not opened by itself"
vm "systemd-run --user --machine=liveuser@.host --quiet --pipe --wait udisksctl mount -b /dev/disk/by-label/JOURNAL" || true
key="$(vm 'findmnt -rn -o TARGET -S LABEL=JOURNAL' || true)"; echo "key: ${key}"
open_terminal() { vm "systemd-run --user --machine=liveuser@.host --collect --quiet -E WAYLAND_DISPLAY=${wl} cosmic-term"; sleep 12; }
type_fr() { # as a person types, on a French keyboard
    local i c k
    for (( i = 0; i < ${#1}; i++ )); do
        c="${1:i:1}"
        case "$c" in
            a) k=q ;; m) k=semicolon ;; ' ') k=spc ;; /) k=shift-dot ;; '*') k=backslash ;; .) k=shift-comma ;; *) k="$c" ;;
        esac
        monitor "sendkey $k"; sleep 0.25
    done
}
open_terminal
type_fr "sudo bash /run/media/liveuser/*/journal.sh"; monitor "sendkey ret"; sleep 5
heads password; monitor "sendkey ret"; sleep 10; heads journal
vm "systemctl is-active sterenn-journal.service" || echo "::error::journal.sh failed"
# closing the terminal stops nothing
vm "pkill -x cosmic-term"; sleep 3; vm "systemctl is-active sterenn-journal.service" || echo "::error::journal.sh stopped with the terminal"
fi

crashes=0
swaps() { # <times> <label>
    local i x
    for i in $(seq "$1"); do
        was="$(comp)"
        for x in "${CHANGES[@]}"; do
            as_user "timeout 20 cosmic-randr mode ${x}" \
                || { [[ "$(comp)" != "${was}" ]] || alive || { stuck "$2"; return 1; }; echo "randr refused (${i}, ${x})"; }
            monitor "mouse_move $(( (RANDOM % 400) - 200 )) $(( (RANDOM % 300) - 150 ))"
        done
        sleep 0.5
        if [[ "$(comp)" != "${was}" ]]; then
            crashes=$((crashes + 1))
            crash "$2, swap ${i}"
            (( crashes < 2 )) || return 1
            sleep 20
            wl="$(vm "tr '\\0' '\\n' < /proc/\$(pgrep -u liveuser -x cosmic-panel | head -n 1)/environ | sed -n 's/^WAYLAND_DISPLAY=//p'")"
        fi
        alive || { stuck "$2"; return 1; }
    done
    echo "== $2: $1 swaps and back, the desktop answers"
}
as_user "cosmic-randr mode --scale 1 --refresh 60.000 Virtual-2 1920 1080" || true
sleep 3
list="$(as_user "cosmic-randr list" | sed 's/\x1b\[[0-9;]*m//g' || true)"
SECOND="$(grep -oE '^[A-Za-z]+-[0-9A-Za-z-]+ ' <<< "${list}" | sed -n 2p | tr -d ' ' || true)"
line="$(awk -v s="${SECOND}" '$1 == s { on = 1 } on && /\(current\)/ { print; exit }' <<< "${list}")"
SIZE="$(grep -oE '[0-9]+x[0-9]+' <<< "${line}" | head -n 1 | tr x ' ' || true)"
RATE="$(grep -oE '[0-9]+\.[0-9]+' <<< "${line}" | head -n 1 || true)"
echo "second screen: '${SECOND}' '${SIZE}' '${RATE}'"
if [[ "${SCENARIO}" == resize ]]; then
    CHANGES=("--refresh 59.870 Virtual-1 1280 768" "--refresh 59.885 Virtual-1 1920 1200"
        "--refresh 60.004 Virtual-1 1024 768" "--refresh 60.000 Virtual-1 1920 1080")
else
    [[ -n "${SECOND}" && -n "${SIZE}" && -n "${RATE}" ]] || fail "No second screen"
    CHANGES=("--pos-x -1920 --pos-y 0 --refresh ${RATE} ${SECOND} ${SIZE}" "--pos-x 1920 --pos-y 0 --refresh ${RATE} ${SECOND} ${SIZE}")
fi

open_settings() { vm "systemd-run --user --machine=liveuser@.host --collect --quiet -E WAYLAND_DISPLAY=${wl} cosmic-settings displays"; sleep 15; }
open_installer() { # from the launcher, as a person without a mouse would
    local k
    monitor "sendkey meta_l"; sleep 4
    for k in i n s t; do monitor "sendkey $k"; sleep 0.3; done
    sleep 4; heads launcher; monitor "sendkey ret"; sleep 20
    if ! vm 'pgrep -f "[l]iveinst|[a]naconda"' >/dev/null; then
        echo "the launcher did not open the installer: started directly"
        vm "grep Exec /usr/share/applications/liveinst.desktop; systemd-run --user --machine=liveuser@.host --collect --quiet --unit=try-liveinst -E WAYLAND_DISPLAY=${wl} -E DISPLAY=:0 liveinst" || true
        sleep 15
        vm 'journalctl -b --no-pager -o cat _SYSTEMD_USER_UNIT=try-liveinst.service | tail -n 20' || true
    fi
    vm 'pgrep -af "[l]iveinst|[a]naconda" | cut -c1-150' || true
}

ok=0
case "${SCENARIO}" in
    swap|resize)
        open_settings; heads settings
        swaps 60 "${SCENARIO}" || ok=1
        ;;
    installer)
        open_installer
        for i in $(seq 24); do sleep 10; alive || { stuck installer; ok=1; break; }; done
        heads installer
        vm 'pgrep -af "anaconda|liveinst" | cut -c1-150; tail -n 15 /tmp/anaconda.log' || true
        ;;
    both)
        open_settings
        open_installer
        swaps 60 both || ok=1
        heads both
        vm 'pgrep -af "anaconda|liveinst" | cut -c1-150' || true
        ;;
esac
sleep 7
echo "== every crash"
vm 'rpm -q mesa-dri-drivers cosmic-comp kernel; coredumpctl list --no-pager' || true
vm 'for p in $(coredumpctl list --no-legend --no-pager COREDUMP_COMM=cosmic-comp | grep -oE "[0-9]+ +1000 " | cut -d" " -f1); do coredumpctl info --no-pager $p | grep -E "Timestamp|#[0-4] " | head -n 6; done' || true
echo "== kernel and compositor messages"
vm 'journalctl -b --no-pager -o short-monotonic -p warning | grep -iE "cosmic-comp|drm|kernel" | tail -n 60' || true
key="${key:-/nothing}"
echo "== what the key holds"
vm "ls -lR ${key}; cat ${key}/essai-1/debut.txt; head -n 40 ${key}/essai-1/ecrans.txt; tail -n 12 ${key}/essai-1/etat.txt" || true
# The probe: a stopped compositor must leave its trace on the key
if (( ok == 0 )) && [[ "${SCENARIO}" == installer ]]; then
    vm 'kill -STOP $(pgrep -u liveuser -x cosmic-comp)'; sleep 25
    vm "head -n 25 ${key}/essai-1/blocage.txt; tail -n 5 ${key}/essai-1/journal.txt" || true
    monitor "quit" || true; sleep 2
    echo "== after a power cut, on the key:"
    mdir -i "${WORK}/key.img" -/ :: || true
    mcopy -n -i "${WORK}/key.img" ::/essai-1/blocage.txt - | head -n 5 || true
    mcopy -n -i "${WORK}/key.img" ::/essai-1/journal.txt - | tail -n 3 || true
fi
for f in "${OUT}"/*.jpg; do echo "== PICTURE ${f##*/}"; base64 -w 0 "$f"; echo; done
exit "${ok}"
