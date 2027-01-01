#!/usr/bin/env python3
"""The first start: the line goes while the first apps arrive, then comes
back. Nobody is logged in yet."""
import time

from hands import ask, back, computer, cut, online, say

STATE = ("for u in flatpak-preinstall sterenn-flatpak-catalog flatpak-appstream-refresh sterenn-signed-updates; do"
         " echo \"$u $(systemctl show -P ActiveState -P SubState -P Result -P NRestarts $u.service | tr '\\n' ' ')\"; done;"
         " echo \"$(du -sm /var/lib/flatpak/repo 2>/dev/null | cut -f1) MB, $(flatpak list --app --columns=application 2>/dev/null | wc -l) apps,"
         " $(nmcli networking connectivity)\"")


def watch(seconds, every=20, until=None):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        said = computer.run(STATE)[1]
        say(said.replace("\n", " | "))
        if until and until(said):
            return True
        time.sleep(every)
    return False


def main():
    ask("flatpak remotes; ls /usr/share/flatpak/preinstall.d /etc/flatpak/preinstall.d 2>/dev/null; nmcli -t device")
    # Until it downloads the first app
    for _ in range(150):
        said = computer.run("systemctl show -P ActiveState flatpak-preinstall.service; du -sm /var/lib/flatpak/repo | cut -f1;"
                            " journalctl -b -u flatpak-preinstall --no-pager -o cat | tail -n 1 | cut -c1-120")[1].split("\n")
        if said[0] != "activating" and said[0] != "inactive":
            say("already", said)
            break
        if said[0] == "activating" and len(said) > 1 and said[1].isdigit() and int(said[1]) > 90:
            say("downloads", said)
            break
        time.sleep(1)
    cut()
    # Longer than three tries
    watch(330, 25)
    ask("journalctl -b -u flatpak-preinstall -u sterenn-flatpak-catalog -u sterenn-signed-updates --no-pager -o short-monotonic | tail -n 40")
    back()
    online()
    came = watch(420, 30, lambda said: "flatpak-preinstall active" in said)
    say("the first apps came by themselves:", came)
    ask("flatpak list --app --columns=application,installation; systemctl status flatpak-preinstall.service --no-pager | head -n 12")
    if not came:
        ask("systemctl reset-failed flatpak-preinstall; systemctl start flatpak-preinstall; flatpak list --app --columns=application")
    ask("systemctl list-units --failed --no-legend --plain; systemctl list-timers --no-pager | head -n 20")


main()
