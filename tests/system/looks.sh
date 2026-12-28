# shellcheck shell=bash
# How fast each of our windows opens, and how the panel, the dock and their
# words stand out on each wallpaper. For tests/vm-system-test.sh.

# A tablet, to take the pointer out of the pictures
# shellcheck disable=SC2034 # Read by vm_start
before_start() { VM_EXTRA_ARGS=(-device virtio-tablet-pci); }

# Usage: wallpaper_set <file> <dark|light>, as Settings writes it
wallpaper_set() {
    local mode folder text
    text="(output: \"all\", source: Path(\"$1\"), filter_by_theme: true, rotation_frequency: 300,
        filter_method: Lanczos, scaling_mode: Zoom, sampling_method: Alphanumeric)"
    for folder in "" .Dark .Light; do
        demo_cosmic_write "com.system76.CosmicBackground${folder}/v1/all" "${text}" || return 1
    done
    mode=true
    [[ "$2" == dark ]] || mode=false
    [[ "$(vm "cat ~${DEMO_USER}/.config/cosmic/com.system76.CosmicTheme.Mode/v1/is_dark" 2>/dev/null)" == "${mode}" ]] \
        || demo_dark_theme "${mode}" || return 1
    sleep 4
}

# Usage: starts_measure: "<command>=<milliseconds>..." of each app of ours,
#   from the processor time that it takes until its window, five times
starts_measure() {
    local command said name times
    while read -r command <&3; do
        times=""
        for _ in 1 2 3 4 5; do
            said="$(window_of 30 0 "${command}")" || true
            vm "pkill -u ${DEMO_USER} -f '^${command}'; sleep 0.5" || true
            times+="$(jq -r 'if .window then .cpu // "?" else "?" end' <<< "${said}" 2>/dev/null) "
        done
        name="${command#/usr/libexec/sterenn-}"
        echo "${name}=${times}"
    done 3<<< "$1"
}

part_run() {
    local commands wallpaper mode
    desktop_ready
    sleep 30
    vm "pkill -u ${DEMO_USER} -f /usr/libexec/sterenn-tour" || true

    log "Processor time of each of our windows, until its first picture"
    commands="$(vm 'sed -n "s|^Exec=\(/usr/libexec/sterenn-[^%]*[^ %]\)\( %.*\)\?$|\1|p" /usr/share/applications/io.github.sterenn_os.*.desktop' \
        | grep -v -e --panel -e --open | sort -u)"
    vm "python3 -c 'import time
start = time.process_time()
sum(i * i for i in range(10_000_000))
print(\"machine\", round((time.process_time() - start) * 1000))'"
    starts_measure "${commands}" | tee "${OUT}/starts.txt"

    log "The panel and the dock on each wallpaper"
    for wallpaper in $(vm 'ls /usr/share/backgrounds/*/*.jpg /usr/share/backgrounds/*/*.png'); do
        for mode in dark light; do
            wallpaper_set "${wallpaper}" "${mode}" || { problem "the wallpaper could not be set"; continue; }
            park_pointer
            screenshot "${SHOTS}/${mode}-$(basename "${wallpaper%.*}")"
        done
    done
    python3 -I "${SYSTEM}/looks.py" "${OUT}/${SHOTS}" || problem "the panel, the dock or a text does not stand out (above)"
}
