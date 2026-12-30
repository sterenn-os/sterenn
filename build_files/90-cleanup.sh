#!/usr/bin/bash
# Disable all third-party repos and clean up.
set -euox pipefail

shopt -s nullglob
for repo_file in \
    /etc/yum.repos.d/tailscale.repo \
    /etc/yum.repos.d/negativo17-*.repo \
    /etc/yum.repos.d/fedora-cisco-openh264.repo \
    /usr/share/dnf5/repos.d/*.repo; do
    [[ -f "${repo_file}" ]] || continue
    case "$(basename "${repo_file}")" in
        fedora-cisco-openh264.repo) ;;
        fedora*.repo) continue ;;  # official Fedora repos: leave them as they are
    esac
    sed -i -E 's@^enabled[[:space:]]*=[[:space:]]*(1|true)@enabled=0@' "${repo_file}"
done

# Fedora 45+ ships its repo files in /usr/share/dnf5/repos.d only. bootc-image-builder
# reads /etc/yum.repos.d to build the installer ISO, so expose the Fedora repos there
# too (a file in /etc/yum.repos.d overrides the same-named one in /usr/share).
for repo_file in /usr/share/dnf5/repos.d/fedora*.repo; do
    [[ -f "${repo_file}" ]] || continue
    [[ -f "/etc/yum.repos.d/$(basename "${repo_file}")" ]] || cp -a "${repo_file}" /etc/yum.repos.d/
done

# Any other repository still on: off too. 99-tests.sh checks the result.
while read -r repo; do
    case "${repo}" in
        fedora | updates | updates-archive | fedora-multimedia) ;;
        *) dnf5 config-manager setopt "${repo}.enabled=0" ;;
    esac
done < <(dnf5 repolist --enabled | awk 'NR > 1 { print $1 }')

# (02-desktop-base.sh: for the build alone)
dnf5 config-manager unsetopt fedora-multimedia.excludepkgs fedora-multimedia.skip_if_unavailable

dnf5 clean all
# The folders that the packages have in /var: an installed computer keeps its
# own /var, and systemd-tmpfiles makes there the ones it lacks. `bootc
# container lint` lists them, but not in /var/cache and /var/log, which are
# mounts during the build: rpm knows those. dnf, Flatpak and the login screen
# make theirs.
{
    echo "# Folders of the packages, written by 90-cleanup.sh"
    {
        bootc container lint --no-truncate 2>&1 \
            | sed -n 's@^  \(d /var/[^ ]* [0-7]* [^ ]* [^ ]* - -\)$@\1@p' \
            | grep -vE '^d /var/(cache|log)/'
        rpm -qa --qf '[%{FILEMODES:octal} %{FILENAMES} %{FILEUSERNAME} %{FILEGROUPNAME}\n]' \
            | awk '$1 ~ /^0?4[0-7]{4}$/ && $2 ~ /^\/var\/(cache|log)\// {
                       print "d", $2, substr($1, length($1) - 3), $3, $4, "- -" }' \
            | awk 'FILENAME != "-" { made[$2] = 1; next } !($2 in made)' /usr/lib/tmpfiles.d/*.conf -
    } | grep -vE '^d /var/(cache/libdnf5|lib/(dnf|flatpak/repo|greetd/))' | sort -u
} > /usr/lib/tmpfiles.d/sterenn-var.conf
rm -rf /var/lib/dnf /var/cache/* || true
# All of /tmp but the base image's state, which 99-tests.sh compares with
find /tmp -mindepth 1 -maxdepth 1 ! -name image-state -exec rm -rf {} + || true
