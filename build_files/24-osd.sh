#!/usr/bin/bash
# Replaces Fedora's cosmic-osd binary with the one rebuilt from the same
# source package, whose password dialog speaks the language of the session
# (see build_files/osd/build.sh).
set -euox pipefail

installed="$(rpm -q --qf '%{VERSION}-%{RELEASE}\n' cosmic-osd)"
built="$(cat /ctx/osd/version)"
if [ "${installed}" != "${built}" ]; then
    echo "cosmic-osd ${installed} installed, but ${built} was rebuilt" >&2
    exit 1
fi

install -m 0755 /ctx/osd/cosmic-osd /usr/bin/cosmic-osd
