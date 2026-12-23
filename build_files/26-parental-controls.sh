#!/usr/bin/bash
# Parental controls (the Parental controls app, built with the tour in
# Containerfile.helpers; see build_files/first_steps/src/parental*.rs):
# what its service and its login check need from the system.
set -euox pipefail

# dnsmasq: the web filter of each child account (sterenn-family-dns@.service;
# its nftset option fills the addresses allowed with "Only allowed sites");
# nftables: sends the child accounts' DNS queries to it; acl (setfacl): closes
# systemd-resolved's socket to them; libnotify (notify-send): the warnings
# before the session closes
dnf5 -y install acl dnsmasq libnotify nftables

# SELinux: dnsmasq may fill those nftables sets (Fedora's policy only lets
# it with the dnsmasq_use_ipset boolean, off by default), and every program
# that logs in may read the rules (the login check below)
for module in sterenn_parental_dns sterenn_parental_login; do
    semodule --noreload -i "/usr/share/selinux/packages/sterenn/${module}.cil"
    semodule -l | grep -qx "${module}"
done

# The login check: during bedtime, or once the day's screen time is used up,
# a child account is refused with a message saying when it can log in again.
# A text console and SSH ("login" and "sshd") also refuse a child who may use
# no terminal. Accounts without rules are not affected.
# The login screen logs in through greetd with the PAM service named in
# /etc/greetd/cosmic-greeter.toml ("cosmic-greeter"; "greetd" is greetd's
# default, covered too). Fedora ships these PAM files in /usr/lib/pam.d: a
# copy in /etc/pam.d takes precedence.
# pam_sterenn_parental.so (build_files/first_steps/src/pam_parental.rs)
# runs `sterenn-parental-daemon login-check` and shows its message
for service in cosmic-greeter greetd login sshd; do
    line='account    required     pam_sterenn_parental.so'
    # The consoles are where a computer is repaired: only a refusal closes
    # them, not a module that does not load
    case "${service}" in
        login | sshd) line='account    [success=ok perm_denied=die default=ignore] pam_sterenn_parental.so' ;;
    esac
    pam="/etc/pam.d/${service}"
    if [[ ! -f "${pam}" ]]; then
        if [[ ! -f "/usr/lib/pam.d/${service}" ]]; then
            ls /etc/pam.d /usr/lib/pam.d || true
            echo "No PAM file for ${service}" >&2
            exit 1
        fi
        cp "/usr/lib/pam.d/${service}" "${pam}"
    fi
    if ! grep -qF 'pam_sterenn_parental.so' "${pam}"; then
        # Before the first account line, so that it runs whatever follows
        awk -v line="${line}" '!done && /^account/ { print line; done = 1 } { print }' "${pam}" > "${pam}.new"
        grep -qF 'pam_sterenn_parental.so' "${pam}.new"
        cat "${pam}.new" > "${pam}"
        rm -f "${pam}.new"
    fi
    cat "${pam}"
done
grep -qx 'service = "cosmic-greeter"' /etc/greetd/cosmic-greeter.toml \
    || { echo "The login screen's PAM service changed" >&2; exit 1; }
