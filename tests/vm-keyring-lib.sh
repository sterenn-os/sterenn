#!/usr/bin/bash
# Helpers of the two password checks (vm-keyring-existing.sh,
# vm-keyring-switch.sh). Source it after vm-switch-lib.sh.

PROBLEMS=0
check() { # what, found, expected
    if [[ "$2" == "$3" ]]; then
        echo "CHECK ok: $1: $2"
    else
        echo "CHECK WRONG: $1: found '$2', expected '$3'"
        echo "::error::$1: found '$2', expected '$3'"
        PROBLEMS=$((PROBLEMS + 1))
    fi
}

# In an account's session, with the environment of its apps
as_user() { # account commands
    printf 'cd\n%s\n' "$2" | vm "cat > /tmp/as-$1.sh; chmod 644 /tmp/as-$1.sh; cd /
        runuser -u $1 -- env HOME=/home/$1 XDG_RUNTIME_DIR=/run/user/\$(id -u $1) DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/\$(id -u $1)/bus \
            timeout 900 systemd-run --user --wait --pipe --quiet --collect bash -l /tmp/as-$1.sh < /dev/null 2>&1"
}

# An app's passwords, by a name
save() { # account name value
    local said
    said="$(as_user "$1" "printf %s '$3' | timeout 60 secret-tool store --label='Rehearsal $2' rehearsal '$2' && echo stored")" || true
    check "$1 saves '$2'" "${said}" stored
}
saved() { as_user "$1" "timeout 60 secret-tool lookup rehearsal '$2' || true" | tr -d '\n'; }
cookie() { as_user "$1" 'python3 -I /var/tmp/vm-chrome-cookie.py get' | sed -n "s/^cookie //p"; }
portal() { as_user "$1" "timeout 90 flatpak run --user --command=python3 org.gnome.clocks -c \"\$(cat /var/tmp/portal-secret.py)\"" | sed -n 's/^portal secret //p'; }
store_owner() { as_user "$1" 'busctl --user status org.freedesktop.secrets | sed -n "s/^Comm=//p"'; }

# Frees the disk of the runner. The registry stays: the virtual machine asks it.
images_away() {
    sudo podman rmi -f localhost:5000/sterenn:base localhost:5000/sterenn:fixed >/dev/null || true
    curl -fsS http://localhost:5000/v2/sterenn/tags/list
}

tools_in_vm() {
    local tool
    for tool in vm-chrome-cookie.py vm-change-password.py; do
        vm "cat > /var/tmp/${tool}" < "${TESTS_DIR}/${tool}"
    done
    sed -n "/^cat > \/tmp\/portal-secret.py <<'PY'/,/^PY/p" "${TESTS_DIR}/vm-switch-state.sh" | sed '1d;$d' | vm 'cat > /var/tmp/portal-secret.py'
    vm 'chmod 644 /var/tmp/*.py; mkdir -p /etc/containers/registries.conf.d
        printf "[[registry]]\nlocation = \"10.0.2.2:5000\"\ninsecure = true\n" > /etc/containers/registries.conf.d/99-rehearsal.conf'
}

# Chrome, and an app that asks the portal for its secret
apps_in() { # account
    vm 'flatpak remote-add --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
        flatpak install --system -y --noninteractive flathub com.google.Chrome 2>&1 | tail -n 2'
    as_user "$1" 'flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
        flatpak info --user org.gnome.clocks >/dev/null 2>&1 || flatpak install --user -y --noninteractive flathub org.gnome.clocks 2>&1 | tail -n 2'
}

keyring_report() { # label account
    echo "::group::Keyrings of $2: $1"
    vm "cd /home/$2/.local/share/keyrings 2>/dev/null && ls -la . v1; sha256sum v1/* *.keyring; ls -la /home/$2/.local/state/sterenn /home/$2/.config/sterenn; ls /run/user/\$(id -u $2) | grep -i -E 'keyring|oo7'
        journalctl -b --no-pager -o short-monotonic _UID=\$(id -u $2) | grep -i -E 'keyring-import|passwords from|keyring is locked|oo7|gnome-keyring' | tail -n 25; journalctl -b --no-pager -o cat | grep 'avc:  denied' | sort | uniq -c | sort -rn | head -n 12" 2>&1 || true
    as_user "$2" 'systemctl --user show sterenn-keyring-import.service -p LoadState -p ConditionResult -p Result -p ExecMainStatus -p ExecMainStartTimestampMonotonic -p ExecMainExitTimestampMonotonic
        for c in $(busctl --user tree --list org.freedesktop.secrets | grep -E "collection/[^/]+$"); do echo "$c $(busctl --user get-property org.freedesktop.secrets $c org.freedesktop.Secret.Collection Label Locked | tr "\n" " ")"; done
        timeout 60 secret-tool search --all --unlock rehearsal nothing 2>&1 | tail -n 1
        echo "SSH_AUTH_SOCK=$SSH_AUTH_SOCK"' || true
    echo "::endgroup::"
}
imported() { # account: whether the copy ran at this sign-in
    as_user "$1" 'systemctl --user show sterenn-keyring-import.service -p ConditionResult --value'
}
# How long the copy took, on each start of this session's service manager
import_time() { as_user "$1" 'systemctl --user show sterenn-keyring-import.service -p ExecMainStartTimestampMonotonic -p ExecMainExitTimestampMonotonic -p Result --value | tr "\n" " "' | awk '{for (i = 1; i <= NF; i++) if ($i ~ /^[0-9]+$/) t[++n] = $i; else r = $i; printf "%s, %.2f s\n", r, ((t[1] > t[2] ? t[1] - t[2] : t[2] - t[1]) / 1000000)}'; }
import_said() { vm "journalctl -b --no-pager -o cat _UID=\$(id -u $1) | grep -E '^(Passwords from|This session|oo7.s login)' | tail -n ${2:-1}" || true; }
first_window() { # account: the tour, COSMIC's assistant, or neither
    local seen
    seen="$(vm "pgrep -u $1 -a -f 'sterenn-tour|cosmic-initial-setup' | grep -v -E 'autostart|pgrep' | sed -E 's/^[0-9]+ //' | sort -u | tr '\n' '|'" || true)"
    echo "${seen:-none}"
}

# A sign-in on COSMIC's login screen, with that account shown first
cosmic_login() { # account password label
    vm "for u in demo marie lea paul; do loginctl terminate-user \$u 2>/dev/null; done; sleep 4
        uid=\$(id -u $1); d=~cosmic-greeter/.config/cosmic/com.system76.CosmicGreeter/v1
        runuser -u cosmic-greeter -- sh -c \"mkdir -p \$d; printf 'Some(%s)' \$uid > \$d/last_user\"
        systemctl restart cosmic-greeter.service" || true
    wait_for 120 'pgrep -x cosmic-greeter' || true
    sleep 20
    mkdir -p "${OUT}/${SHOTS}"
    screenshot "${SHOTS}/$3-$1-login"
    if DEMO_USER="$1" DEMO_PASSWORD="$2" demo_login "$3-$1-failed"; then
        sleep "${4:-30}"
        screenshot "${SHOTS}/$3-$1-desktop"
        return 0
    fi
    check "$3: a COSMIC session for $1" no yes
}
switch_to() { # image label
    vm "bash -c 'time bootc switch $1' 2>&1 | tail -n 8"
    systems "$2-staged"
    vm_reboot "$2"
    systems "$2"
    [[ "$(booted_image)" == "$1" ]] || { check "$2: the system" "$(booted_image)" "$1"; exit 1; }
}
back_to_previous() { # label
    vm 'if [ -x /usr/libexec/sterenn-updates-helper ]; then /usr/libexec/sterenn-updates-helper rollback; else bootc rollback; fi'
    vm_reboot "$1"
    systems "$1"
}
finish() {
    vm_check_crashes end || true
    log "Finished with ${PROBLEMS} problem(s)"
    (( PROBLEMS == 0 ))
}
