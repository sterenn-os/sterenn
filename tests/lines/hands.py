"""What the two scripts of this folder share: the machine, its line, and
what is kept of each step."""
import os
import sys
import time
import traceback
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "journeys"))
from computer import Computer, Words  # noqa: E402
from person import Person  # noqa: E402
from screen import Screen, wait_still  # noqa: E402

WORK, SEEN, PORT = Path(sys.argv[1]), Path(sys.argv[2]), sys.argv[3]
screen = Screen(wait_still.Qmp(str(WORK / "qmp.sock")), "en", WORK / "screen", SEEN / "pictures")
computer = Computer(str(WORK / "id_ed25519"), PORT, screen.qmp)
t = Words("en")
person = Person(screen, computer, t)
BEGAN = time.monotonic()
DEV = "$(ip -o -4 route show default | awk '{print $5; exit}')"


def say(*words):
    print(f"[{time.monotonic() - BEGAN:6.0f}]", *words, flush=True)


def ask(command):
    """What a command of root's says, kept"""
    worked, said = computer.run(command)
    say(f"$ {command[:200]}\n{said[-2500:]}" + ("" if worked else "\n(failed)"))
    return said


def look(name):
    """The screen, in a picture and in words"""
    try:
        screen.shot(name)
        screen.lines(screen.frame())
        say(f"screen {name}: {screen.text()[:1500]}")
    except Exception as wrong:  # a look never stops the rest
        say(f"screen {name}: {wrong}")


def cut():
    computer.monitor("set_link cable off")
    say("LINE cut")


def back():
    computer.monitor("set_link cable on")
    computer.run("nft delete table inet lines 2>/dev/null")
    say("LINE back")


def drop_inbound(match):
    """An inbound rule on the line's interface. DHCP and the test's own ssh
    stay, so the line looks dead to the apps while we keep the controls."""
    computer.does(
        f"D={DEV}\nnft -f - <<X\n"
        "table inet lines {\nchain i {\ntype filter hook input priority -300;\n"
        f'iifname "$D" udp sport 67 accept\niifname "$D" tcp dport 22 accept\niifname "$D" {match}\n'
        "}\n}\nX")


def silent():
    """Nothing answers any more, the cable stays in"""
    drop_inbound("drop")
    say("LINE silent")


def slow(kilobytes):
    drop_inbound(f"limit rate over {kilobytes} kbytes/second burst 60 kbytes drop")
    say(f"LINE slow, {kilobytes} kB/s")


def online(within=60):
    """Until NetworkManager says so"""
    for _ in range(within):
        if computer.run("nmcli networking connectivity check")[1] == "full":
            say("online")
            return
        time.sleep(1)
    say("still not online")


def desk(command, name="lines"):
    """A program on the desktop, started by the session's own manager"""
    computer.does(
        "P=$(pgrep -u demo -x cosmic-panel | head -n 1); W=$(ls /run/user/$(id -u demo) | grep -m1 -E '^wayland-[0-9]+$');"
        " D=$(tr '\\0' '\\n' < /proc/$P/environ | sed -n 's/^XDG_DATA_DIRS=//p' | head -n 1);"
        " systemd-run -q --collect --user -M demo@.host --setenv=WAYLAND_DISPLAY=$W --setenv=XDG_CURRENT_DESKTOP=COSMIC"
        f" --setenv=XDG_SESSION_TYPE=wayland --setenv=XDG_DATA_DIRS=$D -p SyslogIdentifier={name} --working-directory=/home/demo {command}")


def closes():
    computer.run("pkill -u demo -f '^/usr/libexec/sterenn-(tools|updates|downloads)( |$)'")
    person.closes_everything()


def step(function):
    say(f"=== {function.__name__}")
    online(30)
    try:
        function()
    except BaseException:  # the next one still runs
        say(traceback.format_exc()[-1500:])
        look(f"stopped-{function.__name__}")
    finally:
        try:
            back()
            closes()
        except BaseException:
            say(traceback.format_exc()[-500:])
