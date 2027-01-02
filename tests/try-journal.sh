#!/usr/bin/bash
# Essai de l'ISO Sterenn OS : garde le journal de la session sur la clé où se
# trouve ce fichier, seconde par seconde, pour qu'il survive à un blocage.
# Usage, dans le Terminal de la session d'essai : sudo bash journal.sh
set -u

key="$(cd "$(dirname "$(readlink -f "$0")")" && pwd)"
if [[ "${EUID}" != 0 ]]; then
    echo "Il manque sudo : sudo bash $0"
    exit 1
fi
if [[ "${1:-}" != --run ]]; then
    n=1
    while [[ -e "${key}/essai-${n}" ]]; do n=$((n + 1)); done
    out="${key}/essai-${n}"
    if ! mkdir "${out}" || ! echo test > "${out}/debut.txt"; then
        echo "Impossible d'écrire sur la clé (${key})."
        exit 1
    fi
    cp "$(readlink -f "$0")" /run/sterenn-journal.sh
    systemctl stop sterenn-journal.service 2>/dev/null
    systemctl reset-failed sterenn-journal.service 2>/dev/null
    # Hors du terminal : le fermer n'arrête rien
    systemd-run --quiet --collect --unit=sterenn-journal -p CPUWeight=1000 -p MemoryMin=32M \
        /usr/bin/bash /run/sterenn-journal.sh --run "${out}" || exit 1
    sleep 4
    if systemctl is-active --quiet sterenn-journal.service && [[ -s "${out}/journal.txt" ]]; then
        echo "C'est bon : le journal s'écrit dans ${out##*/} sur ta clé."
        echo "Tu peux fermer ce terminal et commencer l'essai."
    else
        echo "Le journal ne s'écrit pas."
        exit 1
    fi
    exit 0
fi

out="$2"
{
    date
    grep VERSION /etc/os-release
    uname -r
    cat /proc/cmdline
    systemd-analyze
    lspci -nnk | grep -A3 -E 'VGA|Display|3D'
    for c in /sys/class/drm/card*-*; do
        echo "${c##*/} $(cat "${c}/status") $(head -n 1 "${c}/modes" 2>/dev/null)"
    done
} > "${out}/debut.txt" 2>&1
journalctl -b -f -n all --no-pager -o short-monotonic > "${out}/journal.txt" 2>&1 &

# La mémoire libre, et la clé de l'ISO répond-elle ? À part : une lecture sur une
# clé perdue ne rend pas la main
live="$(findmnt -no SOURCE /run/initramfs/live)" || live=/dev/disk/by-label/Sterenn_OS
while sleep 5; do
    read -r up _ < /proc/uptime
    read -r free < <(grep MemAvailable /proc/meminfo)
    echo "${up} ${free}"
    if timeout 4 dd if="${live}" of=/dev/null bs=4k count=1 skip=$((RANDOM * 20)) iflag=direct status=none; then
        echo "${up} clé de l'ISO lue"
    else
        echo "${up} CLÉ DE L'ISO ILLISIBLE"
    fi
done > "${out}/etat.txt" 2>&1 &

# Le bureau répond-il ? La même commande que la page Écrans des Paramètres
desktop() {
    local pid
    pid="$(pgrep -u liveuser -x cosmic-panel | head -n 1)"
    [[ -n "${pid}" ]] || return 0
    wayland="$(tr '\0' '\n' < "/proc/${pid}/environ" | sed -n 's/^WAYLAND_DISPLAY=//p')"
    runuser -u liveuser -- env XDG_RUNTIME_DIR="/run/user/$(id -u liveuser)" \
        WAYLAND_DISPLAY="${wayland:-wayland-1}" timeout 8 cosmic-randr list
}
# Ce que fait chaque partie du bureau au moment du blocage
threads() {
    local t
    for t in /proc/"$(pgrep -u liveuser -x cosmic-comp | head -n 1)"/task/*; do
        echo "-- ${t##*/} $(cat "${t}/comm") $(sed -n 's/^State:\s*//p' "${t}/status") $(cat "${t}/wchan")"
        cat "${t}/syscall" "${t}/stack"
    done
}
blocked=0
turn=0
while sleep 1; do
    sync -f "${out}"
    turn=$((turn + 1))
    (( turn % 5 == 0 )) || continue
    if screens="$(desktop 2>&1)"; then
        [[ "${screens}" == "${last:-}" ]] || { date; cat /proc/uptime; echo "${screens}"; } >> "${out}/ecrans.txt"
        last="${screens}"
        blocked=0
    elif (( blocked < 3 )); then
        blocked=$((blocked + 1))
        {
            echo "== LE BUREAU NE RÉPOND PLUS ($(date), $(cat /proc/uptime))"
            threads
            ps -eo pid,stat,wchan:32,pcpu,args --sort=-pcpu | head -n 40
            cat /proc/pressure/*
            free -m
        } >> "${out}/blocage.txt" 2>&1
        # Les tâches bloquées, écrites par le noyau dans le journal
        echo w > /proc/sysrq-trigger
        sync -f "${out}"
    fi
done
