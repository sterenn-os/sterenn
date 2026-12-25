#!/usr/bin/bash
# What a running image holds, for a review of the whole system: prints a tar
# of text files. Run as root in the boot test's virtual machine, with the
# paths of the files to keep whole on standard input (vm-boot-test.sh gives
# those that come from Bluefin's shared trees). Only the image's own files:
# nothing of /var, of an account or of a key is read.
set -uo pipefail
facts="$(mktemp -d)"
trap 'rm -rf "${facts}"' EXIT

# The inherited files, as they are on the system
mkdir "${facts}/inherited"
while IFS= read -r path; do
    [[ -f "${path}" ]] && cp --parents "${path}" "${facts}/inherited/"
done
# Every program, unit and setting, with its rights and its owner
find /etc /usr/bin /usr/libexec /usr/lib/systemd /usr/lib/udev/rules.d /usr/lib/tmpfiles.d \
    /usr/share/polkit-1 /usr/share/dbus-1 /usr/share/ublue-os -xdev \
    -printf '%M %u:%g %p\n' 2>/dev/null | LC_ALL=C sort -k 3 > "${facts}/files.txt"
getcap -r /usr 2>/dev/null | LC_ALL=C sort > "${facts}/capabilities.txt"
rpm -qa --qf '%{NAME} %{EVR} %{ARCH} %{VENDOR}\n' | LC_ALL=C sort > "${facts}/packages.txt"
{
    systemctl list-unit-files --no-legend --no-pager --state=enabled,enabled-runtime,masked
    systemctl --global list-unit-files --no-legend --no-pager --state=enabled,enabled-runtime,masked \
        | sed 's/^/user: /'
} > "${facts}/units.txt" 2>/dev/null
{
    echo "SELinux: $(getenforce)"
    echo "Kernel: $(uname -r)"
    echo "Command line: $(cat /proc/cmdline)"
    systemctl --failed --no-legend --no-pager
    ss -Hltunp 2>/dev/null | awk '{ print "Listens:", $1, $5, $7 }'
    sysctl -a 2>/dev/null | grep -E '^(kernel|fs|net\.(core|ipv4\.conf\.all|ipv6\.conf\.all))\.' \
        | grep -vE 'random|nr|state|sched_domain|hostname|boot_id|uuid'
} > "${facts}/system.txt"
tar -C "${facts}" -cf - .
