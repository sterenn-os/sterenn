#!/usr/bin/bash
# Replaces Fedora's cosmic-applets binary (all the panel applets, one program)
# with the one rebuilt from the same source package with "Switch user" in the
# power menu (see build_files/applets/build.sh).
set -euox pipefail

installed="$(rpm -q --qf '%{VERSION}-%{RELEASE}\n' cosmic-applets)"
built="$(cat /ctx/applets/version)"
if [ "${installed}" != "${built}" ]; then
    echo "cosmic-applets ${installed} installed, but ${built} was rebuilt" >&2
    exit 1
fi

# The applets (cosmic-applet-power...) are links to this one program, or
# copies of it: each copy is replaced too
program=/usr/bin/cosmic-applets
mapfile -t copies < <(rpm -ql cosmic-applets | grep '^/usr/bin/' | while IFS= read -r file; do
    if [[ "${file}" != "${program}" && ! -L "${file}" ]] && cmp -s "${file}" "${program}"; then
        echo "${file}"
    fi
done)
install -m 0755 /ctx/applets/cosmic-applets "${program}"
for copy in "${copies[@]}"; do
    install -m 0755 /ctx/applets/cosmic-applets "${copy}"
done
cmp "$(readlink -f /usr/bin/cosmic-applet-power)" /ctx/applets/cosmic-applets
