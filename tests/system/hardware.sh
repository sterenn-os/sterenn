# shellcheck shell=bash
# What a computer is made of, as far as a virtual one goes: a second screen,
# larger displays, sound, a printer, sleep, the memory and the disk that the
# site asks for, a slow disk, and 3D. For tests/vm-system-test.sh.

# The windows that a person opens first (windows.py starts them)
WINDOWS=(cosmic-files cosmic-settings cosmic-store cosmic-edit /usr/libexec/sterenn-tools /usr/libexec/sterenn-downloads)

# shellcheck disable=SC2034,SC2054 # Read by vm_start, and commas part QEMU's options
before_start() {
    # (4 GB of memory and a disk of 40 GB, vm-lib.sh's own, are what the
    # site asks for)
    VM_EXTRA_ARGS=(-device virtio-tablet-pci -device virtio-gpu-pci,id=second,xres=1280,yres=1024
        -audiodev "wav,id=sound,path=${WORK}/sound.wav"
        -device ich9-intel-hda -device hda-output,audiodev=sound)
}

randr() { as_demo cosmic-randr "$@"; }

# Usage: windows_open <label>: each opens and stays, with a picture
windows_open() {
    local command name
    for command in "${WINDOWS[@]}"; do
        name="$(basename "${command}")"
        window_stays 60 3 "${command}" || problem "$1: ${name} shows no window"
        screenshot "${SHOTS}/$1-${name}"
        # (cosmic-settings, not cosmic-settings-daemon)
        close_app "^(/usr/(bin|libexec)/)?${name}( |\$)"
    done
}

screens_check() {
    local names
    log "Two screens"
    randr list --kdl | tee "${OUT}/screens.kdl"
    mapfile -t names < <(sed -n 's/^output "\([^"]*\)" enabled=#\?true.*/\1/p' "${OUT}/screens.kdl")
    (( ${#names[@]} == 2 )) || { problem "${#names[@]} screens of 2 are on"; return 0; }
    qmp '{"execute":"screendump","arguments":{"filename":"'"${OUT}/${SHOTS}/second-screen.png"'","format":"png","device":"second"}}'
    sleep 2
    # (the wallpaper has thousands of colors, a screen left black has one)
    python3 -I -c 'import sys
from PIL import Image
sys.exit(len(set(Image.open(sys.argv[1]).convert("RGB").getdata())) < 100)' "${OUT}/${SHOTS}/second-screen.png" \
        || problem "nothing is drawn on the second screen"
    local scale
    for scale in 1.5 2; do
        log "The display at ${scale}"
        randr mode "${names[0]}" 1920 1080 --scale "${scale}" || { problem "the scale ${scale} is refused"; continue; }
        sleep 3
        windows_open "scale-${scale}"
    done
    randr mode "${names[0]}" 1920 1080 --scale 1 || true
}

# The password typed and Enter, with two screens: which one has the keyboard
# is not the same at each start of the login screen
logins_check() {
    local turn missed=0
    log "Six logins with two screens"
    for turn in 1 2 3 4 5 6; do
        vm 'systemctl restart cosmic-greeter.service'
        wait_for 60 'pgrep -x cosmic-greeter' || { problem "the login screen did not come back"; return 0; }
        sleep 20
        type_text "${DEMO_PASSWORD}"
        monitor "sendkey ret"
        if wait_for 40 "pgrep -u ${DEMO_USER} -x cosmic-panel"; then
            # (what still starts would lose the screen, and an app that is open
            # then crashes in wl_proxy_destroy, see vm_check_crashes)
            sleep 10
            close_app /usr/libexec/sterenn-tour
            continue
        fi
        missed=$(( missed + 1 ))
        screenshot "${SHOTS}/login-${turn}"
        vm 'journalctl --no-pager -b --since -70s _UID=$(id -u cosmic-greeter) | cut -c 1-300 | tail -n 60' || true
    done
    (( missed == 0 )) || problem "${missed} logins of 6 did not open the session"
}

sound_check() {
    log "Sound"
    vm "runuser -u ${DEMO_USER} -- env ${DEMO_ENV} sh -c 'wpctl set-mute @DEFAULT_AUDIO_SINK@ 0; wpctl set-volume @DEFAULT_AUDIO_SINK@ 0.8
        pw-play /usr/share/sounds/freedesktop/stereo/alarm-clock-elapsed.oga'" || problem "no sound can be played"
    sleep 2
    python3 -I - "${WORK}/sound.wav" <<'EOF_SOUND' || problem "the sound does not reach the speakers"
import array, sys
data = open(sys.argv[1], "rb").read()[44:]
samples = array.array("h", data[:len(data) // 2 * 2])
print("Loudest:", loudest := max(map(abs, samples), default=0))
sys.exit(loudest < 1000)
EOF_SOUND
}

printer_check() {
    log "A printer of the network"
    mkdir -p "${WORK}/prints"
    ippeveprinter -k -d "${WORK}/prints" -p 8631 -r off "Test printer" > "${OUT}/printer.log" 2>&1 &
    sleep 3
    vm "lpadmin -p test -E -v ipp://10.0.2.2:8631/ipp/print -m everywhere && runuser -u ${DEMO_USER} -- lp -d test /etc/os-release" \
        || problem "the printer cannot be added"
    for _ in $(seq 60); do
        [[ -z "$(find "${WORK}/prints" -type f -size +1k -print -quit)" ]] || break
        sleep 1
    done
    ls -l "${WORK}/prints"
    [[ -n "$(find "${WORK}/prints" -type f -size +1k -print -quit)" ]] \
        || { problem "nothing came out of the printer"; vm "lpstat -t; journalctl -b --no-pager -u cups | tail -n 20" || true; }
}

sleep_check() {
    local panel before after
    log "Sleep"
    panel="$(vm "pgrep -u ${DEMO_USER} -x cosmic-panel")"
    before="$(date +%s)"
    # (a moment later: the connection would wait for the wake)
    vm "cat /sys/power/mem_sleep; systemd-run --quiet --on-active=3 --timer-property=AccuracySec=1 systemctl suspend" \
        || problem "the computer does not go to sleep"
    sleep 28
    if vm true; then problem "the computer does not sleep"; fi
    # (as a person wakes it)
    monitor "sendkey shift"
    for _ in $(seq 20); do vm true && break; sleep 3; done
    if ! vm true; then
        problem "the computer does not wake up, or has no network then"
        screenshot "${SHOTS}/no-wake"
        tail -n 20 "${OUT}/serial.log"
        # (the other checks need it)
        sudo kill "$(cat "${WORK}/qemu.pid")"
        sleep 5
        vm_start
        vm_wait_ssh
        demo_user && demo_login no-login || fail "No desktop"
        return 0
    fi
    vm 'journalctl -b -k --no-pager -o short-monotonic -g "PM: suspend"' \
        || problem "the kernel says nothing of a sleep"
    after=$(( $(vm 'date +%s') - $(date +%s) ))
    (( after > -3 && after < 3 )) || problem "the clock is ${after} s off after $(( $(date +%s) - before )) s with a sleep"
    [[ "$(vm "pgrep -u ${DEMO_USER} -x cosmic-panel")" == "${panel}" ]] || problem "the session did not outlive the sleep"
    wait_for 30 'curl -fsS -m 5 -o /dev/null https://fedoraproject.org/static/hotspot.txt' \
        || problem "no network after the sleep"
    screenshot "${SHOTS}/after-sleep"
}

# Everything that the dock starts at once, then our windows one after the other
memory_check() {
    local app
    log "4 GB of memory with the default apps open"
    for app in org.mozilla.firefox org.mozilla.thunderbird org.gnome.Papers org.gnome.Loupe org.gnome.Calculator; do
        window_stays 90 5 "flatpak run ${app}" || problem "${app} does not start with the others"
    done
    for app in cosmic-store cosmic-files cosmic-edit cosmic-term; do
        window_stays 90 3 "${app}" || problem "${app} does not start with the others"
    done
    vm 'free -m; ps -eo rss,args --sort=-rss | head -n 12 | cut -c1-120'
    # (those open already show no second window)
    for app in cosmic-settings /usr/libexec/sterenn-downloads /usr/libexec/sterenn-tools; do
        window_stays 60 3 "${app}" || problem "no window for ${app} with the others open"
        close_app "^${app}( |\$)"
    done
    screenshot "${SHOTS}/memory"
    # As a person who opens it again
    window_stays 30 0 /usr/libexec/sterenn-tools || true
    jq -e '.after <= 2' <<< "${WINDOW}" >/dev/null || problem "Control Center takes long to open with the others: ${WINDOW}"
    close_app /usr/libexec/sterenn-tools
    ! vm "journalctl -b --no-pager -g 'Out of memory|oom-kill|Killed .* due to memory'" \
        || problem "something was stopped for lack of memory"
}

# The program for the buttons of Bluetooth headsets stops at once: a log out
# and a power off wait for it
headset_check() {
    local state
    in_image /usr/lib/systemd/user/mpris-proxy.service.d/10-sterenn-stop.conf || return 0
    log "The buttons of Bluetooth headsets"
    as_demo systemctl --user is-active -q mpris-proxy.service || problem "mpris-proxy does not run in the session"
    as_demo timeout 10 systemctl --user stop mpris-proxy.service || problem "mpris-proxy takes long to stop"
    state="$(as_demo systemctl --user show -p Result -p KillSignal mpris-proxy.service | sort | xargs)"
    [[ "${state}" == "KillSignal=1 Result=success" ]] || problem "mpris-proxy does not stop as asked (${state})"
    as_demo systemctl --user start mpris-proxy.service
}

# A keyboard plugged in, with a key that the account changed in Input Remapper
remap_check() {
    log "A keyboard with a changed key"
    vm "python3 -I - settings ${DEMO_USER}" < "${SYSTEM}/remap.py"
    # (from the session itself, as at the login: the service asks whose it is)
    as_demo systemd-run --user --quiet --wait --pipe input-remapper-control --command autoload \
        || problem "Input Remapper does not take the settings of the account"
    vm 'python3 -I - press' < "${SYSTEM}/remap.py" || {
        problem "the changed key of a keyboard just plugged in is not applied"
        vm 'journalctl -b --no-pager -u input-remapper.service | tail -n 30' || true
    }
    vm "rm -r /var/home/${DEMO_USER}/.config/input-remapper-2; systemctl restart input-remapper.service"
}

restart() {
    vm 'systemctl poweroff' || true
    for _ in $(seq 60); do vm_running || break; sleep 2; done
    vm_start
}

slow_disk_check() {
    local start unit failed
    log "A hard disk: 200 requests a second, 100 MB/s"
    restart
    qmp '{"execute":"block_set_io_throttle","arguments":{"device":"virtio0","bps":100000000,"bps_rd":0,"bps_wr":0,"iops":200,"iops_rd":0,"iops_wr":0}}'
    start="${SECONDS}"
    vm_wait_ssh
    demo_user || problem "no login screen with a slow disk"
    echo "The login screen, after $(( SECONDS - start )) s"
    demo_login slow-disk || problem "no desktop with a slow disk"
    echo "The desktop, after $(( SECONDS - start )) s"
    # (at full speed they take a few hundredths of a second)
    start="$(vm 's=$(date +%s%N); dd if=/dev/vda of=/dev/null bs=4k count=400 skip=100000 iflag=direct status=none
        echo $(( ($(date +%s%N) - s) / 1000000 ))')"
    echo "400 requests take ${start} ms"
    (( start > 1000 )) || problem "the test did not slow the disk"
    failed="$(vm_failed_units)" || problem "no list of the failed units with a slow disk"
    for unit in $(awk '{ print $1 }' <<< "${failed}"); do
        problem "${unit} fails with a slow disk"
        vm "journalctl -b --no-pager -u ${unit} | tail -n 20" || true
    done
}

# The desktop drawn by a graphics card, as on a computer that has one
gpu_check() {
    local renderer
    log "3D"
    graphics_card || { warning "3D not tested: there is no graphics device here"; return 0; }
    if ! restart; then
        warning "3D not tested: QEMU cannot draw with ${VM_DISPLAY}"
        VM_GPU="" VM_DISPLAY="" vm_start
        vm_wait_ssh
        return 0
    fi
    vm_wait_ssh
    demo_user && demo_login 3d-login || { problem "no desktop with a graphics card"; return 0; }
    renderer="$(as_demo glxinfo -B 2>&1 | grep -iE 'renderer|error' || true)"
    echo "${renderer}"
    [[ "${renderer}" == *virgl* ]] || problem "the graphics card is not used"
    windows_open 3d
}

part_run() {
    demo_user || fail "No login screen"
    logins_check
    desktop_ready
    close_app /usr/libexec/sterenn-tour
    screens_check
    sound_check
    headset_check
    printer_check
    remap_check
    sleep_check
    memory_check
    slow_disk_check
    gpu_check
}
