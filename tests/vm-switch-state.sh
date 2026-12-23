#!/usr/bin/bash
# Runs in the virtual machine, as root: what a switch to another image can
# change, one text file per subject, as a tar.gz on the standard output.
set -uo pipefail
cd /
D="$(mktemp -d)"
H="$(getent passwd "${DEMO_USER}" | cut -d: -f6)"
U="$(id -u "${DEMO_USER}")"
user() { runuser -u "${DEMO_USER}" -- env HOME="${H}" XDG_RUNTIME_DIR="/run/user/${U}" DBUS_SESSION_BUS_ADDRESS="unix:path=/run/user/${U}/bus" bash -lc "$1" 2>&1; }

{ grep -E '^(NAME|VERSION|IMAGE_VERSION|VARIANT_ID)=' /etc/os-release; uname -r; bootc status; rpm-ostree status -v; ostree admin status; cat /proc/cmdline; mokutil --sb-state; } > "${D}/status.txt" 2>&1
{ df -h / /boot /boot/efi /var; du -sh /boot/ostree/* /sysroot/ostree/deploy/*/deploy/* ; ls -l /boot/loader/entries; cat /boot/loader/entries/*.conf; efibootmgr; bootupctl status; grub2-editenv - list; find /boot/efi/EFI -type f -exec sha256sum {} +; } > "${D}/boot.txt" 2>&1
{ systemctl --failed --no-legend --plain; echo "-- user"; user 'systemctl --user --failed --no-legend --plain'; echo "-- enabled user units"; user 'systemctl --user list-unit-files --state=enabled --no-legend --no-pager | awk "{print \$1}"'; } > "${D}/failed.txt"
{ id "${DEMO_USER}"; getent passwd; echo --; getent group; echo --; cut -d: -f1 /etc/shadow; echo --; cat /etc/passwd; echo --; cat /etc/group; } > "${D}/accounts.txt"
ostree admin config-diff 2>/dev/null | sort > "${D}/etc.txt"
{ localectl status; timedatectl show -p Timezone; hostnamectl hostname; nmcli -t -f NAME,TYPE con show; firewall-cmd --list-all; systemctl list-unit-files --state=enabled,masked --no-legend --no-pager | awk '{print $1, $2}'; } > "${D}/settings.txt" 2>&1
runuser -u "${DEMO_USER}" -- env HOME="${H}" dbus-run-session dconf dump / > "${D}/dconf.txt" 2>/dev/null
{ flatpak remotes --columns=name,url,options,priority; echo --; flatpak list --columns=application,branch,origin,installation | sort; echo --; user 'flatpak list --user --columns=application,branch,origin | sort; flatpak remotes --user --columns=name; flatpak override --user --show; ls ~/.local/share/flatpak/overrides'; echo -- ; ls -la /var/lib/flatpak/overrides /var/lib/flatpak/extension; flatpak override --show; } > "${D}/flatpak.txt" 2>&1
{ user 'brew list --versions; brew doctor 2>&1 | tail -n 5'; ls -ld /home/linuxbrew /home/linuxbrew/.linuxbrew; } > "${D}/brew.txt" 2>&1
{ podman --version; user 'podman info --format "{{.Store.GraphDriverName}} {{.Host.DatabaseBackend}}"; podman ps -a --format "{{.Names}} {{.Image}} {{.Status}}"; podman volume ls -q; podman start db >/dev/null; podman exec db cat /data/file; distrobox list; timeout 180 distrobox enter box -- cat /etc/alpine-release'; systemctl is-active docker; docker ps -a; echo '-- docker, as the user'; user 'docker context ls; timeout 60 docker ps -a; cat ~/.docker/config.json'; } > "${D}/containers.txt" 2>&1
{ virsh -c qemu:///system list --all; user 'virsh -c qemu:///session list --all'; ls -laZ /var/lib/libvirt /var/lib/libvirt/images; ls -R "${H}/.config/libvirt" "${H}/.local/share/libvirt"; ls -la /etc/libvirt/qemu; } > "${D}/vms.txt" 2>&1
cat > /tmp/portal-secret.py <<'PY'
# The secret the portal keeps for a Flatpak app, which encrypts what the app saves
import hashlib, os
from gi.repository import Gio, GLib
bus = Gio.bus_get_sync(Gio.BusType.SESSION)
loop = GLib.MainLoop()
read, write = os.pipe()
fds = Gio.UnixFDList.new()
index = fds.append(write)
os.close(write)
bus.signal_subscribe("org.freedesktop.portal.Desktop", "org.freedesktop.portal.Request", "Response", None, None, 0,
                     lambda *a: (print("portal answer", a[5].unpack()[0]), loop.quit()))
bus.call_with_unix_fd_list_sync("org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop", "org.freedesktop.portal.Secret",
                                "RetrieveSecret", GLib.Variant("(ha{sv})", (index, {})), None, 0, 30000, fds, None)
GLib.timeout_add_seconds(30, loop.quit)
loop.run()
os.set_blocking(read, False)
data = os.read(read, 4096)
print("portal secret", len(data), hashlib.sha256(data).hexdigest()[:16])
PY
{ user 'for s in secret sterenn; do echo "$s: $(timeout 30 secret-tool lookup rehearsal $s 2>&1)"; done'
  user 'busctl --user status org.freedesktop.secrets | grep -E "^(PID|Comm|CommandLine|UserUnit)="; systemctl --user list-units --all --no-legend --plain "*oo7*" "*keyring*" "*secret*"; systemctl --user list-unit-files --no-legend "*oo7*" "*keyring*"'
  user 'for c in $(busctl --user tree --list org.freedesktop.secrets 2>/dev/null | grep -E "collection/[^/]+$"); do echo "$c $(busctl --user get-property org.freedesktop.secrets $c org.freedesktop.Secret.Collection Label Locked 2>&1 | tr "\n" " ")"; done'
  timeout 90 runuser -u "${DEMO_USER}" -- env HOME="${H}" XDG_RUNTIME_DIR="/run/user/${U}" DBUS_SESSION_BUS_ADDRESS="unix:path=/run/user/${U}/bus" flatpak run --user --command=python3 org.gnome.clocks -c "$(cat /tmp/portal-secret.py)"
  ls -laR "${H}/.local/share/keyrings"; pgrep -a 'gnome-keyring|oo7'; ls /usr/share/dbus-1/services | grep -i secret; grep -H Exec /usr/share/dbus-1/services/*secret*; grep -rH Secret /usr/share/xdg-desktop-portal/*.conf /usr/share/xdg-desktop-portal/portals/*.portal
  journalctl -b --no-pager -o short-monotonic | grep -i -E 'oo7|gnome-keyring|kwallet' | tail -n 40; } > "${D}/keyring.txt" 2>&1
# The home folder: every file with its rights, and the content's hash for
# the small ones, without caches and containers
( cd "${H}" && find . -xdev \( -path ./.cache -o -path ./.local/share/containers -o -path ./.local/share/flatpak/repo -o -path ./.local/share/flatpak/runtime -o -path ./.local/share/flatpak/app -o -path './.var/app/*/cache' \) -prune -o -printf '%M %u %g %l\t%p\n' | LC_ALL=C sort -t$'\t' -k2 ) > "${D}/home.txt"
( cd "${H}" && find . -xdev \( -path ./.cache -o -path ./.local/share/containers -o -path ./.local/share/flatpak -o -path './.var/app/*/cache' \) -prune -o -type f -size -1024k -print0 | LC_ALL=C sort -z | xargs -0 sha256sum ) > "${D}/home-hashes.txt" 2>/dev/null
mkdir -p "${D}/home"
for f in .config/gtk-3.0 .config/gtk-4.0 .config/mimeapps.list .config/user-dirs.dirs .config/monitors.xml .config/autostart .config/environment.d .config/libvirt .config/systemd .config/xdg-desktop-portal .config/fontconfig .profile .bashrc .bash_profile .zshrc .config/kdeglobals .config/qt5ct .config/qt6ct .config/Kvantum .icons .themes .config/containers .docker/config.json .gtkrc-2.0; do
    [[ -e "${H}/${f}" || -L "${H}/${f}" ]] && ( cd "${H}" && cp -a --parents "${f}" "${D}/home/" )
done
( cd "${H}" && find .config/cosmic -type f 2>/dev/null | head -n 400 ) > "${D}/cosmic-files.txt"
# /var: owners, rights and labels outside the big trees
find /var -xdev \( -path /var/home -o -path /var/lib/flatpak/repo -o -path /var/lib/flatpak/runtime -o -path /var/lib/flatpak/app -o -path /var/lib/flatpak/appstream -o -path /var/lib/containers -o -path /var/lib/docker -o -path /var/cache -o -path /var/log/journal -o -path /var/tmp -o -path /var/lib/systemd/coredump \) -prune -o -printf '%M %u:%g(%U:%G) %Z %p\n' 2>/dev/null | sort -k4 > "${D}/var.txt"
find /var /home -xdev \( -path /var/lib/containers -o -path "*/.local/share/containers" -o -path /var/lib/docker \) -prune -o \( -nouser -o -nogroup \) -printf '%U:%G %p\n' 2>/dev/null | head -n 200 > "${D}/orphans.txt"
restorecon -nvR /var/lib /var/log /var/roothome 2>/dev/null | grep -v '/var/lib/containers' | head -n 200 > "${D}/labels.txt"
{ journalctl -b -p err --no-pager -o short-monotonic | tail -n 150; echo "-- crashes"; coredumpctl list --no-pager --no-legend 2>/dev/null; echo "-- denials"; journalctl -b _TRANSPORT=audit --no-pager -o cat | grep -E 'avc: *denied' | sort | uniq -c | sort -rn | head -n 40; } > "${D}/journal.txt"
{ ls -la /var/lib/sterenn /var/lib/ublue /var/lib/ublue-os /etc/ublue* /etc/sterenn /var/lib/AccountsService/users; cat /var/lib/AccountsService/users/*; } > "${D}/services.txt" 2>&1
tar -C "${D}" -cz .
rm -rf "${D}"
