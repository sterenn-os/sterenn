#!/usr/bin/bash
# What a system holds that runs or gives rights by itself, one sorted line
# each: its packages, the units it starts (system and user), its setuid and
# setgid files, its file capabilities and the keys its Flatpak repositories
# are signed with (a new key means a changed repository). build.sh writes the
# base image's before any change, and 99-tests.sh compares what the build
# changed in it with build_files/image-diff/<image>.txt.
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
    systemctl list-unit-files --state=enabled --no-legend --no-pager | awk '{ print "unit " $1 }'
    systemctl --global list-unit-files --state=enabled --no-legend --no-pager \
        | awk '{ print "user-unit " $1 }'
    find /usr /etc -xdev -type f -perm /6000 -printf 'setuid %p %m\n'
    if command -v getcap >/dev/null; then
        getcap -r /usr 2>/dev/null | awk '{ print "capability " $0 }'
    fi
    flatpak_keys
} | LC_ALL=C sort -u
