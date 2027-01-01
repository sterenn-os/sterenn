#!/usr/bin/env python3
"""On the desktop: what each thing that uses the line does when it is cut,
silent, slow or metered, and once it is back."""
import time

from hands import (ask, back, closes, computer, cut, desk, look, online, person, say, screen, silent, slow, step, t)
from screen import Missing

TOOLS = "/usr/libexec/sterenn-tools"


def shown(*phrases, within=60):
    try:
        screen.see(*phrases, within=within)
        say("shows", phrases)
        return True
    except Missing as missing:
        say(str(missing)[:900])
        return False


def waits_until(command, within, every=5):
    start = time.monotonic()
    while time.monotonic() - start < within:
        if computer.run(command)[0]:
            say(f"after {time.monotonic() - start:.0f} s: {command[:90]}")
            return True
        time.sleep(every)
    say(f"not after {within} s: {command[:90]}")
    return False


# --- Updates


def check_cut():
    desk(f"{TOOLS} --tool update")
    shown(t("Check now"))
    look("update-before")
    cut()
    time.sleep(4)
    screen.click(t("Check now"))
    time.sleep(6)
    look("update-check-cut")
    time.sleep(60)
    look("update-check-cut-later")
    ask("cat /run/sterenn/update-error; systemctl status sterenn-update-check --no-pager | head -n 8")
    back()
    online()
    look("update-check-back-by-itself")
    if not shown(t("Check now"), within=5):
        shown(t("Try again"), within=5)
    try:
        screen.click(t("Check now"), within=5)
    except Missing:
        screen.click(t("Try again"), within=5)
    time.sleep(40)
    look("update-check-after-back")


def check_silent():
    desk(f"{TOOLS} --tool update")
    shown(t("Check now"))
    silent()
    screen.click(t("Check now"))
    began = time.monotonic()
    time.sleep(8)
    look("update-check-silent")
    waits_until("! systemctl is-active -q sterenn-update-check && test \"$(systemctl show -P ActiveState sterenn-update-check)\" != activating", 420, 5)
    say(f"the check ended after {time.monotonic() - began:.0f} s")
    time.sleep(4)
    look("update-check-silent-end")
    ask("cat /run/sterenn/update-error; journalctl -b -u sterenn-update-check --no-pager -o short-precise | tail -n 12")


def automatic_metered():
    ask("nmcli -t -f NAME,DEVICE connection show --active")
    computer.does("C=$(nmcli -t -f NAME,DEVICE,TYPE connection show --active | awk -F: '$3 ~ /ethernet/ {n=$1} END {print n}');"
                  " for c in $(nmcli -t -f UUID connection show --active); do nmcli connection modify $c connection.metered yes; done;"
                  " for d in $(nmcli -t -f DEVICE,TYPE device | awk -F: '$2==\"ethernet\" {print $1}'); do nmcli device reapply $d; done; sleep 2")
    ask("busctl get-property org.freedesktop.NetworkManager /org/freedesktop/NetworkManager org.freedesktop.NetworkManager Metered")
    desk(f"{TOOLS} --tool update")
    time.sleep(6)
    look("update-metered")
    ask("R0=$(cat /sys/class/net/*/statistics/rx_bytes | paste -sd+ | bc); timeout 280 systemctl start uupd.service; echo rc $?;"
        " R1=$(cat /sys/class/net/*/statistics/rx_bytes | paste -sd+ | bc); echo $(( (R1-R0)/1000000 )) MB received;"
        " journalctl -b -u uupd --no-pager -o cat | tail -n 25")
    ask("timeout 100 systemctl start flatpak-appstream-refresh; echo rc $?; journalctl -b -u flatpak-appstream-refresh --no-pager -o cat | tail -n 4")
    look("update-metered-after")
    computer.does("for c in $(nmcli -t -f UUID connection show --active); do nmcli connection modify $c connection.metered no; done;"
                  " for d in $(nmcli -t -f DEVICE,TYPE device | awk -F: '$2==\"ethernet\" {print $1}'); do nmcli device reapply $d; done; sleep 2")
    closes()
    desk(f"{TOOLS} --tool update")
    time.sleep(6)
    look("update-not-metered")
    ask("busctl get-property org.freedesktop.NetworkManager /org/freedesktop/NetworkManager org.freedesktop.NetworkManager Metered")


def version_cut():
    """Another edition, asked for in the window, and the line goes while it
    downloads"""
    computer.does("d=/run/journeys-pci/0000:07:00.0 && mkdir -p $d && echo 0x10de > $d/vendor"
                  " && echo 0x030000 > $d/class && echo 0x2786 > $d/device"
                  " && mount --bind /run/journeys-pci /sys/bus/pci/devices")
    desk(f"{TOOLS} --tool nvidia")
    screen.click(t("Use it"), within=60)
    screen.click(t("Switch"))
    person.gives_password("io.github.sterenn_os.updates.manage", t("NVIDIA driver"))
    time.sleep(45)
    look("version-downloads")
    ask("cat /run/sterenn/update-progress* 2>/dev/null | head -c 400; ls /run/sterenn; pgrep -af 'bootc|updates-helper' | cut -c1-160")
    cut()
    for when in (20, 60, 90, 130):
        time.sleep(when if when == 20 else 40)
        look(f"version-cut-{when}")
    ask("pgrep -af 'bootc|updates-helper' | cut -c1-160; journalctl -b --no-pager -o short-precise -t sterenn-bootc -t bootc -t sterenn-updates-helper | tail -n 15")
    back()
    online()
    time.sleep(30)
    look("version-back")
    waits_until("! pgrep -f '^/usr/bin/bash./usr/libexec/sterenn-updates-helper' ", 300, 10)
    look("version-end")
    ask("bootc status --json | sed -n '/^{/,$p' | jq -c '[.status.staged.image.image.image, .status.booted.image.image.image, .spec.image.image]'")
    try:
        screen.click(t("Try again"), within=5)
        time.sleep(3)
        look("version-again")
        if shown("Password", within=10):
            screen.type("sterennos")
            screen.press("ret")
        time.sleep(40)
        look("version-again-downloads")
    except Missing as missing:
        say(str(missing)[:300])
    # Stopped there: the rest of the download is another test's
    ask("pkill -f '^/usr/bin/bash./usr/libexec/sterenn-updates-helper'; pkill -x bootc; sleep 3; umount /sys/bus/pci/devices; bootc status | head -n 20")


# --- Apps


def app_cut():
    desk(f"{TOOLS} --found apps:0")
    screen.click("OnlyOffice", within=60)
    screen.click(t("Apply"))
    time.sleep(25)
    look("app-downloads")
    cut()
    for when in (15, 60, 120):
        time.sleep(15 if when == 15 else 50)
        look(f"app-cut-{when}")
    ask("pgrep -af '^flatpak|/flatpak ' | cut -c1-160; journalctl -b --no-pager -o short-precise -u flatpak-system-helper | tail -n 8")
    back()
    online()
    time.sleep(10)
    look("app-back")
    try:
        screen.click(t("Try again"), within=5)
        say("tried again")
    except Missing:
        say("no Try again")
    waits_until("flatpak info org.onlyoffice.desktopeditors", 420, 10)
    time.sleep(5)
    look("app-end")


def app_silent():
    desk(f"{TOOLS} --found apps:0")
    screen.click("PDF Arranger", within=60)
    silent()
    screen.click(t("Apply"))
    began = time.monotonic()
    time.sleep(20)
    look("app-silent")
    waits_until("! pgrep -u demo -x flatpak", 400, 10)
    say(f"flatpak ended after {time.monotonic() - began:.0f} s")
    time.sleep(3)
    look("app-silent-end")


# --- Downloads


def adds(link):
    desk("/usr/libexec/sterenn-downloads")
    screen.click(t("Add links…"), within=60)
    screen.see(t("Add links"))
    screen.type(link)
    time.sleep(6)
    look("downloads-link")
    screen.click(t("Download"), within=90)


def file_cut():
    adds("https://download.sterenn-os.org/sterenn-live-amd64.iso")
    time.sleep(12)
    look("file-runs")
    cut()
    for when in (10, 70, 100):
        time.sleep(10 if when == 10 else 35)
        look(f"file-cut-{when}")
    back()
    online()
    for when in (5, 30, 70):
        time.sleep(5 if when == 5 else 30)
        look(f"file-back-{when}")
    silent()
    time.sleep(100)
    look("file-silent")
    back()
    time.sleep(60)
    look("file-silent-back")
    slow(40)
    time.sleep(90)
    look("file-slow")
    back()
    time.sleep(15)
    look("file-fast-again")
    ask("ls -la /home/demo/*/ 2>/dev/null | grep -iE 'sterenn|part' ; journalctl -b --no-pager -o short-precise _COMM=sterenn-downloa | tail -n 12")
    # Taken away: 9 GB are not wanted
    computer.run("pkill -u demo -f sterenn-downloads; sleep 1; runuser -u demo -- sh -c 'rm -f ~/Downloads/sterenn-live* ~/Downloads/.*part*; rm -rf ~/.local/share/sterenn/downloads*'")


def video_cut():
    """The first video: its tool comes first"""
    cut()
    time.sleep(4)
    try:
        adds("https://commons.wikimedia.org/wiki/File:Big_Buck_Bunny_4K.webm")
    except Missing as missing:
        say(str(missing)[:500])
    time.sleep(20)
    look("video-tool-cut")
    ask("journalctl -b --no-pager -o short-precise -u 'sterenn-video-tool@*' | tail -n 10; ls -la /var/lib/sterenn/video-tool* 2>/dev/null")
    back()
    online()
    time.sleep(45)
    look("video-tool-back")
    try:
        screen.click(t("Try again"), within=5)
        time.sleep(45)
        look("video-again")
    except Missing:
        pass
    ask("journalctl -b --no-pager -o short-precise -u 'sterenn-video-tool@*' | tail -n 10")


# --- The rest


def web_app_cut():
    cut()
    time.sleep(3)
    desk(f"{TOOLS} --tool web-apps")
    time.sleep(8)
    look("web-apps-cut")
    try:
        screen.click("WhatsApp", within=10)
        time.sleep(12)
        look("web-app-added-cut")
    except Missing as missing:
        say(str(missing)[:400])
    back()
    online()
    time.sleep(5)
    look("web-app-back")
    ask("ls -la /home/demo/.local/share/applications /home/demo/.local/share/icons 2>/dev/null | tail -n 20")


def pages_cut():
    """The other pages that need the line, opened without it"""
    cut()
    time.sleep(3)
    for page in ("remote-help", "help", "inside", "repair", "advanced"):
        desk(f"{TOOLS} --tool {page}")
        time.sleep(9)
        look(f"page-{page}-cut")
        closes()
    desk("/usr/libexec/sterenn-docs")
    time.sleep(25)
    look("guide-cut")
    computer.run("flatpak kill org.mozilla.firefox")
    back()
    online()
    desk("/usr/libexec/sterenn-docs")
    time.sleep(25)
    look("guide-back")
    computer.run("flatpak kill org.mozilla.firefox")


def assistant_cut():
    desk(f"{TOOLS} --tool inside")
    cut()
    time.sleep(3)
    closes()
    ask("runuser -u demo -- timeout 100 /usr/libexec/sterenn-ai-assistant setup 2>&1 | tail -n 8")
    back()


def filter_cut():
    """A child's filter, before, during and after"""
    rules = ('{"limit":{"enabled":false,"weekdays":120,"weekend":120},"bedtime":{"enabled":false,"start":1230,"end":420},'
             '"web_filter":true,"sites":{"blocked":["example.org"]}}')
    computer.does("/usr/libexec/sterenn-parental-helper add-child lea Lea", f"leasterenn\n{rules}\n")
    waits_until("systemctl is-active -q sterenn-family-dns@$(id -u lea).service", 60, 2)
    resolves = ("for s in sterenn-os.org example.org example.com; do echo \"$s: $(runuser -u lea -- timeout 15 getent ahosts $s"
                " | awk '{print $1}' | sort -u | tr '\\n' ' ')\"; done")
    ask(resolves)
    cut()
    time.sleep(3)
    ask(resolves)
    back()
    online()
    ask(resolves)
    silent()
    ask(resolves)
    back()
    time.sleep(3)
    ask(resolves)
    ask("systemctl status 'sterenn-family-dns@*' --no-pager | head -n 20")


def signed_updates_cut():
    ask("systemctl status sterenn-signed-updates --no-pager | head -n 12; cat /var/lib/sterenn/signed* 2>/dev/null; bootc status --json | sed -n '/^{/,$p' | jq -c .spec.image")
    computer.run("systemctl start --no-block sterenn-signed-updates.service")
    time.sleep(15)
    cut()
    waits_until("test \"$(systemctl show -P ActiveState sterenn-signed-updates)\" != activating", 400, 10)
    ask("systemctl status sterenn-signed-updates --no-pager | head -n 14; journalctl -b -u sterenn-signed-updates --no-pager -o cat | tail -n 10")
    back()
    online()
    ask("systemctl list-timers sterenn-signed-updates.timer --no-pager")


for one in (check_cut, check_silent, app_cut, app_silent, file_cut, video_cut, web_app_cut, pages_cut, filter_cut,
            assistant_cut, automatic_metered, signed_updates_cut, version_cut):
    step(one)
