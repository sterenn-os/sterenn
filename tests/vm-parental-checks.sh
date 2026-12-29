#!/usr/bin/bash
# Checks that a child's account stays within its rules: the ports its web
# filter closes, the browsers' VPNs, programs on a USB stick, text logins,
# and what asks a parent's password. Run as root in the test virtual machine,
# once parental_checks (vm-lib.sh) has made both children:
#   bash -s -- <child> <child with a desktop open> < tests/vm-parental-checks.sh
# <child> has the web filter on and may only use some apps, no terminal.
# The other one has no web filter.
# Prints one "FAIL <reason>" line per problem. Always exits 0.
# No -e: every check runs and prints its own FAIL line
set -uo pipefail
export LC_ALL=C.UTF-8
child="$1"
desktop_child="$2"
service=sterenn-parental-controls.service
rules="/var/lib/sterenn/parental-rules/${child}.json"
stick="/run/media/${child}/STICK"
# In a folder of the system: a child's account runs no script of its own
probe=/usr/local/share/sterenn-tests/ports.py
home="$(getent passwd "${child}" | cut -d: -f6)"
work="$(mktemp -d)"
since="$(date '+%F %T')"

cp "${rules}" "${work}/rules.json" || { echo "FAIL ${child} has no rules"; exit 0; }
clean() {
    kill "${LISTEN_PID:-}" 2>/dev/null
    pkill -KILL -u "${child}" -x stick-game
    pkill -KILL -u "${child}" -f '^sleep 30[12]$'
    rm -rf "${probe}" "${stick}" "${home}/.ssh" "${home}/brought"
    [[ ! -e "${work}/bashrc" ]] || cat "${work}/bashrc" > "${home}/.bashrc"
    rmdir --ignore-fail-on-non-empty "${stick%/*}"
    /usr/libexec/sterenn-parental-helper set "${child}" < "${work}/rules.json" >/dev/null \
        || echo "FAIL could not give ${child} its rules back"
    rm -rf "${work}"
}
trap clean EXIT

logged() { # <pattern>: whether the journal gets it within 5 seconds
    local _
    for _ in {1..10}; do
        journalctl --no-pager -q --since "${since}" -g "$1" >/dev/null && return 0
        sleep 0.5
    done
    return 1
}

# The browsers' VPNs, on the account with a desktop open: its Firefox is as
# on any other account until it has the web filter, is closed when the filter
# comes, then opens with the rules and stays. While the other checks run
firefox=org.mozilla.firefox
in_session() { # <command...>: in the open session
    local runtime
    runtime="/run/user/$(id -u "${desktop_child}")"
    timeout 60 runuser -u "${desktop_child}" -- env -C / HOME="$(getent passwd "${desktop_child}" | cut -d: -f6)" \
        XDG_RUNTIME_DIR="${runtime}" DBUS_SESSION_BUS_ADDRESS="unix:path=${runtime}/bus" "$@"
}
vpn_blocked() { # what its Firefox reads: no VPN, no extension with one
    in_session flatpak run --command=cat "${firefox}" /app/etc/firefox/policies/policies.json 2>/dev/null \
        | jq -e '.policies | .IPProtectionAvailable == false and .Proxy.Locked
            and (.ExtensionSettings | length > 1 and all(.[]; .blocked_permissions == ["proxy"]))' >/dev/null
}
# (Firefox takes a profile's folder that exists, in its own)
firefox_profile="$(getent passwd "${desktop_child}" | cut -d: -f6)/.var/app/${firefox}/browser-checks"
open_firefox() {
    in_session mkdir -p "${firefox_profile}"
    in_session setsid -f flatpak run "${firefox}" --headless --no-remote --profile "${firefox_profile}" \
        >/dev/null 2>&1 </dev/null
    within 20 firefox_runs || echo "FAIL Firefox did not start for ${desktop_child}"
}
firefox_runs() { pgrep -u "${desktop_child}" -f '^/app/lib/firefox/firefox .*browser-checks' >/dev/null; }
firefox_closed() { ! firefox_runs; }
vpn_allowed() { ! vpn_blocked; }
within() { # <seconds> <command...>
    local end=$((SECONDS + $1))
    shift
    until "$@"; do
        ((SECONDS < end)) || return 1
        sleep 1
    done
}
browser_rules() {
    local before before_file file opened
    before="$(cat "/var/lib/sterenn/parental-rules/${desktop_child}.json")" || return
    vpn_blocked && echo "FAIL Firefox has a child's rules on an account without the web filter"
    open_firefox
    jq -c '.web_filter = true' <<<"${before}" \
        | /usr/libexec/sterenn-parental-helper set "${desktop_child}" >/dev/null \
        || echo "FAIL could not change the rules of ${desktop_child}"
    within 40 vpn_blocked || echo "FAIL Firefox does not get the rules of a child with the web filter"
    within 60 firefox_closed || echo "FAIL Firefox stays open without the rules of a child"
    logged "${desktop_child}: stopped /app/lib/firefox/" || echo "FAIL the service did not close Firefox"
    # Brave's, for that child and no other account
    file="/etc/brave/policies/managed/zz-sterenn-child-$(id -u "${desktop_child}").json"
    in_session cat "${file}" 2>/dev/null | jq -e '.TorDisabled' >/dev/null \
        || echo "FAIL Brave has no rules on the account of a child with the web filter"
    runuser -u "${child}" -- cat "${file}" >/dev/null 2>&1 \
        && echo "FAIL Brave has the rules of a child on another account"
    # (the service tells the same thing once in 10 seconds)
    sleep 10
    opened="$(date '+%F %T')"
    open_firefox
    before_file="$(stat -c %i "${file}")"
    sleep 20
    firefox_runs || echo "FAIL Firefox is closed although it has its rules"
    # (its pages have processes of their own)
    ! journalctl --no-pager -q --since "${opened}" -g "${desktop_child}: .*/app/lib/firefox/" \
        || echo "FAIL the service closes a part of Firefox although it has its rules"
    [[ "$(stat -c %i "${file}")" == "${before_file}" ]] \
        || echo "FAIL the service writes Brave's rules again although they are right"
    in_session flatpak kill "${firefox}"
    within 20 firefox_closed || echo "FAIL Firefox does not close"
    in_session rm -rf "${firefox_profile}"
    /usr/libexec/sterenn-parental-helper set "${desktop_child}" <<<"${before}" >/dev/null \
        || echo "FAIL could not give ${desktop_child} its rules back"
    within 40 vpn_allowed || echo "FAIL Firefox keeps a child's rules without the web filter"
    rules_gone() { [[ ! -e "${file}" ]]; }
    within 20 rules_gone || echo "FAIL Brave keeps a child's rules without the web filter"
    echo "browsers' rules done"
}
browser_rules >"${work}/browsers" 2>&1 &
BROWSERS_PID=$!

# The usual ports of encrypted DNS and VPNs, and the DNS servers other than
# the child's own. Without the filter each would go out: TCP finds a server
# here, UDP to an address nobody has (RFC 5737) is sent without an answer
coproc LISTEN { exec python3 -c '
import signal, socket
servers = [socket.create_server(("127.0.0.2", port)) for port in (853, 1723)]
print("ready", flush=True)
signal.pause()'; }
read -r -t 20 _ <&"${LISTEN[0]}" || echo "FAIL no server to try the TCP ports with"
install -d "${probe%/*}"
cat > "${probe}" <<'PROBE'
import errno
import socket

HERE = "127.0.0.2"
NOBODY = "203.0.113.1"
PORTS = [
    ("tcp", HERE, 853, "DNS over TLS"),
    ("udp", NOBODY, 853, "DNS over QUIC"),
    ("udp", "1.1.1.1", 443, "DNS over HTTP/3"),
    ("udp", NOBODY, 53, "another DNS server"),
    ("udp", "127.100.255.254", 53, "another child's filter"),
    ("udp", NOBODY, 51820, "WireGuard"),
    ("udp", NOBODY, 1194, "OpenVPN"),
    ("udp", NOBODY, 500, "IPsec"),
    ("udp", NOBODY, 4500, "IPsec behind a router"),
    ("udp", NOBODY, 1701, "L2TP"),
    ("tcp", HERE, 1723, "PPTP"),
    ("udp", "2606:4700:4700::1111", 443, "DNS over HTTP/3 (IPv6)"),
    ("udp", "2001:4860:4860::8888", 53, "another DNS server (IPv6)"),
]
# What the filter's refusal gives, for TCP and for UDP
REFUSED = {"tcp": errno.ECONNREFUSED, "udp": errno.EPERM}

for kind, host, port, name in PORTS:
    family = socket.AF_INET6 if ":" in host else socket.AF_INET
    with socket.socket(family, socket.SOCK_STREAM if kind == "tcp" else socket.SOCK_DGRAM) as s:
        s.settimeout(3)
        try:
            s.connect((host, port))
            s.send(b"test")
            error = 0
        except OSError as problem:
            error = problem.errno
    if error == REFUSED[kind]:
        print(f"{name}: refused")
    elif error == errno.ENETUNREACH and ":" in host:
        print(f"{name}: not tested, no IPv6 here")
    else:
        print(f"FAIL {name} is not refused to a child ({errno.errorcode.get(error, error)})")
print("ports done")
PROBE
ports="$(timeout 60 runuser -u "${child}" -- python3 "${probe}" 2>&1)"
echo "${ports}"
[[ "${ports}" == *"ports done" ]] || echo "FAIL the ports could not all be tried as ${child}"

# A program on a USB stick: root owns it here, so that the folder alone
# makes the service stop it
install -d "${stick}"
install -m 0755 /usr/bin/sleep "${stick}/stick-game"
runuser -u "${child}" -- setsid -f "${stick}/stick-game" 300 >/dev/null 2>&1 </dev/null
logged "${child}: stopped ${stick}/stick-game" \
    || echo "FAIL the service did not stop a program on a USB stick"
! pgrep -u "${child}" -x stick-game >/dev/null \
    || echo "FAIL a program on a USB stick still runs on a child's account"

# A library and a module of the child's in programs of the system, brought by
# a line of ~/.bashrc, which a session reads as it opens. Without that line,
# the same programs run
brought="${home}/brought"
install -d -o "${child}" "${brought}"
install -m 0755 -o "${child}" /usr/lib64/libz.so.1 "${brought}/game.so"
[[ -e "${home}/.bashrc" ]] || install -m 0644 -o "${child}" /dev/null "${home}/.bashrc"
cp "${home}/.bashrc" "${work}/bashrc"
as_login() { runuser -l "${child}" -c "setsid -f $* >/dev/null 2>&1 </dev/null" 2>/dev/null; }
as_login sleep 301
sleep 3
pgrep -u "${child}" -f '^sleep 301' >/dev/null || echo "FAIL the service stops a program of the system"
echo "export PYTHONPATH=${brought}" >> "${home}/.bashrc"
as_login python3 "${probe}"
logged "${child}: stopped /usr/bin/python3.*brought" \
    || echo "FAIL the service did not stop a script of the system with a module of the child"
echo "export LD_PRELOAD=${brought}/game.so" >> "${home}/.bashrc"
as_login sleep 302
logged "${child}: stopped .*game.so" \
    || echo "FAIL the service did not stop a program of the system with a library of the child"
! pgrep -u "${child}" -f '^sleep 302' >/dev/null \
    || echo "FAIL a program of the system runs with a library of the child"
cat "${work}/bashrc" > "${home}/.bashrc"

# No terminal among the child's apps: a text console and SSH refuse it, also
# when it may use the computer (no time limit nor bedtime for this check)
if jq -c '.limit.enabled = false | .bedtime.enabled = false' "${work}/rules.json" \
    | /usr/libexec/sterenn-parental-helper set "${child}" >/dev/null; then
    login_check() { # <PAM service>
        env -i LANG=C.UTF-8 PAM_USER="${child}" PAM_SERVICE="$1" \
            /usr/libexec/sterenn-parental-daemon login-check 2>/dev/null
    }
    login_check cosmic-greeter >/dev/null || echo "FAIL the login screen refuses a child with time left"
    for name in login sshd; do
        answer="$(login_check "${name}")" && echo "FAIL ${name} lets in a child who may use no terminal"
        [[ "${answer}" == "No terminal is allowed"* ]] \
            || echo "FAIL ${name} does not tell a child why it refuses: ${answer}"
    done
    # SSH for real, with a key: the login check comes after it is accepted
    ssh-keygen -q -t ed25519 -N '' -f "${work}/key"
    install -d -m 0700 -o "${child}" "${home}/.ssh"
    install -m 0600 -o "${child}" "${work}/key.pub" "${home}/.ssh/authorized_keys"
    restorecon -R "${home}/.ssh" 2>/dev/null
    ! timeout 20 ssh -q -i "${work}/key" -o BatchMode=yes -o StrictHostKeyChecking=no \
        -o UserKnownHostsFile=/dev/null "${child}@127.0.0.1" true </dev/null \
        || echo "FAIL SSH opens a shell to a child who may use no terminal"
    logged "pam_sterenn_parental\\(sshd:account\\): login refused for ${child}" \
        || echo "FAIL SSH does not run the login check"
else
    echo "FAIL could not change the rules of ${child}"
fi

# A parent's password, asked each time (auth_admin, not remembered), for the
# clock and a network connection such as a VPN. For a program of the graphical
# session, as in parental_checks for the time zone
panel="$(pgrep -u "${desktop_child}" -x cosmic-panel | head -n 1)"
if [[ -n "${panel}" ]]; then
    asks() { # <action> <expected answer> <what is wrong otherwise>
        local answer
        answer="$(pkcheck --action-id "$1" --process "${panel}" 2>&1)"
        grep -qE "result=$2\$" <<<"${answer}" || echo "FAIL $1 $3: ${answer:-allowed}"
    }
    for action in org.freedesktop.timedate1.set-time org.freedesktop.timedate1.set-ntp \
        org.freedesktop.NetworkManager.settings.modify.own \
        org.freedesktop.NetworkManager.settings.modify.system; do
        asks "${action}" auth_admin "does not ask a parent each time"
    done
    # Remembered for a few minutes: "Switch user" and "Check now" use it too
    # (build_files/55-parental-polkit.sh)
    asks org.freedesktop.systemd1.manage-units 'auth_admin(_keep)?' "does not ask a parent"
else
    echo "FAIL ${desktop_child} has no desktop open"
fi
runuser -u "${child}" -- systemctl --no-ask-password stop "${service}" >/dev/null 2>&1 \
    && echo "FAIL a child's account can stop ${service}"
systemctl -q is-active "${service}" || echo "FAIL ${service} does not run"
wait "${BROWSERS_PID}"
cat "${work}/browsers"
grep -qx "browsers' rules done" "${work}/browsers" || echo "FAIL the browsers' rules could not be checked"
echo "Checked in ${SECONDS} s"
exit 0
