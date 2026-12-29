# shellcheck shell=bash
# Two computers of a home on the same network: linked for the parental
# controls, a file sent with LocalSend, and the family backup of one opened
# on the other. For tests/vm-system-test.sh.

OTHER="${WORK}/other"
LINK=/var/lib/sterenn/family-link
HELPER=/usr/libexec/sterenn-parental-helper
HERE_IP=192.168.77.1
THERE_IP=192.168.77.2
LINK_PORT=48621

# The network between the two, beside the one to the Internet
# Usage: home_network <1|2> <listen|connect>
home_network() {
    # shellcheck disable=SC2034 # Read by vm_start
    VM_EXTRA_ARGS=(-netdev "socket,id=home,$2=127.0.0.1:9177"
        -device "virtio-net-pci,netdev=home,mac=52:54:00:77:00:0$1"
        -device "qemu-xhci,id=xhci")
}

before_start() {
    # Another computer, not a copy of one that started already
    mkdir -p "${OTHER}"
    cp --sparse=always "${WORK}/disk.raw" "${OTHER}/disk.raw"
    cp "${WORK}/id_ed25519" "${OTHER}/"
    home_network 1 listen
    trap 'sudo kill "$(cat "${OTHER}/qemu.pid" 2>/dev/null)" 2>/dev/null; cleanup' EXIT
}

# Usage: there <command>: a function of these tests, on the second computer
there() (
    # shellcheck disable=SC2030,SC2034 # Only for that command, read by vm()
    WORK="${OTHER}" SSH_PORT=2223
    "$@"
)
there_start() {
    home_network 2 connect
    # shellcheck disable=SC2034 # Read by vm_start
    VM_SERIAL=serial-there.log
    vm_start
}

# Usage: joins_home <name> <address>: names the computer, and gives it an
#   address on the home network
joins_home() {
    vm "hostnamectl set-hostname $1
        card=\$(ip -o link | sed -n 's/^[0-9]*: \([^:]*\):.*52:54:00:77:00.*/\1/p')
        nmcli -w 30 connection add type ethernet ifname \"\${card}\" con-name home ipv4.method manual \
            ipv4.addresses $2/24 ipv4.never-default yes ipv6.method link-local connection.autoconnect-priority 10 >/dev/null
        nmcli -w 30 connection up home >/dev/null && systemctl restart avahi-daemon.service"
}

child_add() { # <account> <minutes a day>
    vm "printf '%s\n%s\n' ${DEMO_PASSWORD} '$(rules_of "$2")' | ${HELPER} add-child $1 ${1^}"
}
rules_of() {
    echo "{\"limit\":{\"enabled\":true,\"weekdays\":$1,\"weekend\":$1},\"bedtime\":{\"enabled\":false,\"start\":1230,\"end\":420},\"web_filter\":false}"
}
# What the linked computer says of its children: <jq filter> [seconds]
told() {
    local start=${SECONDS}
    until vm "cat ${LINK}/remote/*.json 2>/dev/null" | jq -e "$1" >/dev/null 2>&1; do
        (( SECONDS - start < ${2:-90} )) || return 1
        sleep 2
    done
    echo "Told after $(( SECONDS - start )) s: $1"
}
port_open() { # <address> <port>
    vm "timeout 5 bash -c '</dev/tcp/$1/$2'" 2>/dev/null
}

link_both() {
    local code="" i here="${WORK}/link-here" away="${WORK}/link-there"
    log "Linking the two computers with a code"
    port_open "${HERE_IP}" "${LINK_PORT}" && problem "the link's port answers before any link"
    mkfifo "${here}.in" "${away}.in"
    exec 5<>"${here}.in" 6<>"${away}.in"
    vm "${HELPER} link" <&5 > "${here}" 2>&1 &
    for (( i = 0; i < 60; i++ )); do
        code="$(sed -n 's/^code \([0-9]\{6\}\)$/\1/p' "${here}")"
        [[ -z "${code}" ]] || break
        sleep 1
    done
    [[ -n "${code}" ]] || { problem "no code to link: $(cat "${here}")"; return 1; }
    there vm "${HELPER} link" <&6 > "${away}" 2>&1 &
    for (( i = 0; i < 60; i++ )); do
        ! grep -qx 'found living-room' "${away}" || break
        sleep 1
    done
    grep -qx 'found living-room' "${away}" \
        || { problem "the second computer does not find the first: $(cat "${away}")"; return 1; }
    echo "Found after ${i} s"
    echo "${code}" >&6
    for (( i = 0; i < 60; i++ )); do
        ! grep -q '^linked ' "${here}" || ! grep -q '^linked ' "${away}" || break
        sleep 1
    done
    exec 5>&- 6>&-
    grep -qx 'linked bedroom' "${here}" && grep -qx 'linked living-room' "${away}" \
        || { problem "not linked: here $(tail -n 1 "${here}"), there $(tail -n 1 "${away}")"; return 1; }
}

# A child of one computer, seen and answered from the other
link_check() {
    local id request uid
    told '.name == "bedroom" and any(.children[]; .user == "tom" and .rules.limit.days[0] == 90)' \
        || problem "the parent here does not see Tom's time there"
    # shellcheck disable=SC2031 # (there changes its own only)
    there told '.children[] | select(.user == "lea") | .rules.limit.days[0] == 120' \
        || problem "the parent there does not see Léa's time here"
    there vm "PKEXEC_UID=\$(id -u tom) /usr/libexec/sterenn-parental-ask tom time 30" \
        || problem "Tom could not ask for more time"
    told '.children[] | select(.user == "tom") | .waiting | length == 1' \
        || { problem "Tom's request does not come here"; return; }
    id="$(vm "jq -r .id ${LINK}/remote/*.json")"
    request="$(vm "jq -r '.children[] | select(.user == \"tom\") | .waiting[0].id' ${LINK}/remote/*.json")"
    uid="$(vm "id -u ${DEMO_USER}")"
    vm "PKEXEC_UID=${uid} ${HELPER} answer-remote ${id} ${request} tom time 30 today" \
        || problem "the answer could not be given from here"
    told '.children[] | select(.user == "tom") | (.waiting | length == 0) and (.extra | length == 1)' \
        || problem "the answer does not reach Tom: $(there vm '/usr/libexec/sterenn-parental-daemon status' | grep ^tom)"
}

# Something on the network takes every place of the link service: the linked
# computer still gets through
crowd_check() {
    log "A device that holds many connections"
    # (twenty addresses, each with as many connections as it may have)
    there vm 'cat > /run/crowd.py; card=$(nmcli -g GENERAL.DEVICES connection show home)
        for i in $(seq 100 119); do ip address add 192.168.77.$i/24 dev "${card}"; done
        systemd-run --quiet --unit=crowd python3 /run/crowd.py' <<PYTHON
import socket
import time
held = {}
while True:
    for place in ((address, turn) for address in range(100, 120) for turn in range(4)):
        old = held.get(place)
        if old:
            try:
                if old.recv(1, socket.MSG_DONTWAIT):
                    continue
            except BlockingIOError:
                continue
            except OSError:
                pass
            old.close()
        try:
            held[place] = socket.create_connection(("${HERE_IP}", ${LINK_PORT}), 2, (f"192.168.77.{place[0]}", 0))
        except OSError:
            held.pop(place, None)
    time.sleep(0.05)
PYTHON
    sleep 10
    echo "Connections held: $(vm "ss -Htn state established sport = :${LINK_PORT} | wc -l")"
    there vm "${HELPER} set tom <<< '$(rules_of 60)'"
    told '.children[] | select(.user == "tom") | .rules.limit.days[0] == 60' 120 \
        || problem "a device that holds connections keeps the linked computer out"
    there vm 'systemctl stop crowd.service'
    # The test has to see a computer that is kept out
    vm "firewall-cmd -q --add-rich-rule='rule family=ipv4 source address=${THERE_IP} drop'
        firewall-cmd -q --add-rich-rule='rule family=ipv6 source address=fe80::/10 drop'"
    vm 'systemctl stop sterenn-family-link.service'
    there vm "${HELPER} set tom <<< '$(rules_of 75)'"
    told '.children[] | select(.user == "tom") | .rules.limit.days[0] == 75' 30 \
        && problem "the test does not see a computer that is kept out"
    vm 'firewall-cmd -q --reload; systemctl start sterenn-family-link.service'
    told '.children[] | select(.user == "tom") | .rules.limit.days[0] == 75' 180 \
        || problem "the link does not come back"
}

unlink_check() {
    local id
    id="$(vm "jq -r .id ${LINK}/remote/*.json")"
    vm "${HELPER} unlink ${id}" || problem "the link could not be taken away"
    sleep 5
    there port_open "${HERE_IP}" "${LINK_PORT}" && problem "the link's port still answers once nothing is linked"
    vm "ls ${LINK}/remote" | grep -q . && problem "the list of the other computer is kept once unlinked"
    return 0
}

# LocalSend, open here: a file sent from there, and nothing answers once closed
localsend_check() {
    local app=org.localsend.localsend_app settings
    log "A file sent with LocalSend"
    there port_open "${HERE_IP}" 53317 && problem "LocalSend's port answers before it opens"
    settings="/home/${DEMO_USER}/.var/app/${app}/data/${app}/shared_preferences.json"
    window_stays 60 10 "flatpak run ${app}" || problem "LocalSend does not open"
    screenshot "${SHOTS}/localsend"
    as_demo flatpak kill "${app}" || problem "LocalSend was not open any more"
    wait_for 20 "! ss -Hltn sport = :53317 | grep -q ." || problem "LocalSend's port stays open once it is closed"
    # A person says yes to each file: here, once for all
    vm "jq '.[\"flutter.ls_quick_save\"] = \"on\"' ${settings} > /run/settings && cat /run/settings > ${settings}"
    demo_start flatpak run "${app}"
    if ! wait_for 60 "ss -Hltn sport = :53317 | grep -q ."; then
        problem "LocalSend does not listen once it is opened again"
        screenshot "${SHOTS}/localsend-again"
        portal_works "${app}"
        vm "journalctl -b --no-pager -t flatpak | tail -n 40; ss -Hltnp; jq keys ${settings}; pgrep -fa localsend" || true
    fi
    # (each one shows a certificate of its own, whose print is its name)
    there vm "openssl req -x509 -newkey rsa:2048 -nodes -days 30 -subj '/CN=LocalSend User' \
        -keyout /run/localsend.key -out /run/localsend.crt"
    there vm "python3 - ${HERE_IP}" <<'PYTHON' || problem "the file could not be sent"
import hashlib
import json
import ssl
import sys
import urllib.request
trust = ssl._create_unverified_context()
trust.load_cert_chain("/run/localsend.crt", "/run/localsend.key")
with open("/run/localsend.crt", encoding="ascii") as file:
    fingerprint = hashlib.sha256(ssl.PEM_cert_to_DER_cert(file.read())).hexdigest().upper()
server = f"https://{sys.argv[1]}:53317/api/localsend/v2"
def post(where, data):
    asked = urllib.request.Request(f"{server}/{where}", data, {"Content-Type": "application/json"})
    return urllib.request.urlopen(asked, timeout=60, context=trust).read()
content = b"sent from the bedroom\n"
info = {"alias": "bedroom", "version": "2.1", "deviceModel": None, "deviceType": "desktop",
        "fingerprint": fingerprint, "port": 53317, "protocol": "https", "download": False}
file = {"id": "one", "fileName": "from-the-bedroom.txt", "size": len(content), "fileType": "text/plain"}
print(urllib.request.urlopen(f"{server}/info", timeout=20, context=trust).read().decode())
said = json.loads(post("prepare-upload", json.dumps({"info": info, "files": {"one": file}}).encode()))
post(f"upload?sessionId={said['sessionId']}&fileId=one&token={said['files']['one']}", content)
PYTHON
    screenshot "${SHOTS}/localsend-received"
    wait_for 20 "grep -rqs 'sent from the bedroom' /home/${DEMO_USER}/Downloads" \
        || problem "the file sent did not come: $(vm "ls /home/${DEMO_USER} /home/${DEMO_USER}/Downloads")"
    as_demo flatpak kill "${app}" || true
    sleep 3
    there port_open "${HERE_IP}" 53317 && problem "LocalSend's port answers once it is closed"
    return 0
}

# The backup made here, opened on the other computer with its password
restore_check() {
    # shellcheck disable=SC2034 # disk and uuid: from backup_set_up
    local uid disk="" uuid="" id shown backup=/usr/libexec/sterenn-backup
    log "The family backup, opened on another computer"
    uid="$(vm "id -u ${DEMO_USER}")"
    vm "runuser -u ${DEMO_USER} -- sh -c 'mkdir -p ~/Documents && echo from the living room > ~/Documents/letter.txt'"
    backup_set_up "${uid}" || { problem "no backup of the first computer"; return 0; }
    qmp '{"execute":"device_del","arguments":{"id":"backup"}}'
    sleep 5
    qmp '{"execute":"blockdev-del","arguments":{"node-name":"backup"}}'
    # shellcheck disable=SC2031 # (there changes its own only)
    there qmp '{"execute":"blockdev-add","arguments":{"driver":"raw","node-name":"backup","file":{"driver":"file","filename":"'"${WORK}/backup.raw"'"}}}'
    there qmp '{"execute":"device_add","arguments":{"driver":"usb-storage","id":"backup","bus":"xhci.0","drive":"backup","removable":true}}'
    there wait_for 30 "blkid -U ${uuid}" || { problem "the drive does not show there"; return; }
    uid="$(there vm "id -u ${DEMO_USER}")"
    there vm "printf wrong-password | PKEXEC_UID=${uid} ${backup} set-up ${uuid} password family" \
        && problem "the copies open with a wrong password"
    there vm "printf sterenn-test | PKEXEC_UID=${uid} ${backup} set-up ${uuid} password family" \
        || { problem "the drive is refused there, with its password"; return; }
    there wait_for 600 "jq -e '.last != null' /var/lib/sterenn/backup/state.json" \
        || problem "no copy of the second computer"
    there vm "PKEXEC_UID=${uid} ${backup} dates :others" | tee "${WORK}/others"
    # (<date> <copy> <computer>_<number> account-<name>)
    id="$(awk -v name="account-${DEMO_USER}" '$3 ~ /^living-room_/ && $4 == name { print $2; exit }' "${WORK}/others")"
    [[ -n "${id}" ]] || { problem "the copies of the first computer are not listed there"; return; }
    shown="$(there vm "PKEXEC_UID=${uid} ${backup} open :others ${id}")" \
        || { problem "the copy of the first computer does not open there"; return; }
    [[ "$(there vm "runuser -u ${DEMO_USER} -- cat '${shown}/Documents/letter.txt'")" == "from the living room" ]] \
        || problem "the letter is not in the copy opened there (${shown})"
    there vm "PKEXEC_UID=${uid} ${backup} close" || true
}

part_run() {
    log "The second computer"
    there there_start
    there vm_wait_ssh there || fail "The second computer does not start"
    there vm "useradd -m -c Alex -G wheel ${DEMO_USER} && echo ${DEMO_USER}:${DEMO_PASSWORD} | chpasswd"
    joins_home living-room "${HERE_IP}" || fail "The first computer is not on the home network"
    there joins_home bedroom "${THERE_IP}" || fail "The second computer is not on the home network"
    vm "ping -c 1 -W 5 ${THERE_IP}" >/dev/null || fail "The two computers do not reach each other"
    child_add lea 120 || fail "No account for Léa"
    there child_add tom 90 || fail "No account for Tom"
    if link_both; then
        link_check
        crowd_check
        unlink_check
    fi
    restore_check
    desktop_ready
    localsend_check
    there vm 'journalctl -b --no-pager' > "${OUT}/journal-there.log" || true
    there vm_check_crashes there || problem "programs crashed on the second computer"
}
