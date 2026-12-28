#!/usr/bin/bash
# What a system holds that runs or gives rights by itself, one sorted line
# each: its packages and the keys they are signed with, the units it starts
# (system and user), its setuid and setgid files, its file capabilities, its
# polkit actions and rules, its D-Bus system services and policies, its
# kernel arguments and the keys its Flatpak repositories are signed with (a
# new key means a changed repository). 02-desktop-base.sh writes the one of
# the base. 99-tests.sh compares it with build_files/image-diff/base.txt, and
# what the later steps changed in it with build_files/image-diff/<image>.txt.
set -euo pipefail

# Each repository file's key, by fingerprint ("none": the file has no key)
flatpak_keys() {
    local repo fingerprint home
    home="$(mktemp -d)"
    for repo in /etc/flatpak/remotes.d/*.flatpakrepo /usr/share/flatpak/remotes.d/*.flatpakrepo \
            /usr/share/sterenn/flatpak/*.flatpakrepo; do
        [[ -f "${repo}" ]] || continue
        fingerprint="$(sed -n 's/^GPGKey=//p' "${repo}" | base64 -d 2>/dev/null \
            | gpg --homedir "${home}" --show-keys --with-colons 2>/dev/null \
            | awk -F: '$1 == "fpr" { print $10; exit }')" || true
        echo "flatpak-key ${repo} ${fingerprint:-none}"
    done
    gpgconf --homedir "${home}" --kill all 2>/dev/null || true
    rm -rf "${home}"
}

{
    rpm -qa --qf 'package %{NAME}\n'
    # A new signing key means a new or changed package source
    rpm -qa --qf '%|RSAHEADER?{%{RSAHEADER:pgpsig}}:{%|DSAHEADER?{%{DSAHEADER:pgpsig}}|}|\n' \
        | sed -n 's/.*Key ID \([0-9a-fA-F]*\).*/package-key \1/p'
    systemctl list-unit-files --state=enabled --no-legend --no-pager | awk '{ print "unit " $1 }'
    systemctl --global list-unit-files --state=enabled --no-legend --no-pager \
        | awk '{ print "user-unit " $1 }'
    find /usr /etc -xdev -type f -perm /6000 -printf 'setuid %p %m\n'
    if command -v getcap >/dev/null; then
        getcap -r /usr 2>/dev/null | awk '{ print "capability " $0 }'
    fi
    find /usr/share/polkit-1/actions /usr/share/polkit-1/rules.d /etc/polkit-1/rules.d \
        -xdev -type f -printf 'polkit %p\n' 2>/dev/null || true
    find /usr/share/dbus-1/system-services /usr/share/dbus-1/system.d /etc/dbus-1/system.d \
        -xdev -type f -printf 'dbus-system %p\n' 2>/dev/null || true
    for file in /usr/lib/bootc/kargs.d/*.toml; do
        [[ -f "${file}" ]] || continue
        echo "kargs ${file} $(grep -v '^[[:space:]]*#' "${file}" | tr -s '[:space:]' ' ' | sed 's/^ //; s/ $//')"
    done
    flatpak_keys
} | LC_ALL=C sort -u
