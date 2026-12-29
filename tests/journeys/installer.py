#!/usr/bin/env python3
"""From the USB stick to the first login, as the install page of the site tells
it, in a virtual machine that started from the ISO (tests/system/installer.sh):
the language screen, the live desktop, the installer, and the account it makes.

Usage: tests/journeys/installer.py <work dir> <output dir> <SSH port>
"""
import sys
import time
from pathlib import Path

from computer import Computer, Words, Wrong
from person import PARENT_NAME, PARENT_PASSWORD, Person
from screen import Missing, Screen, wait_still

IMAGE = "ghcr.io/sterenn-os/sterenn:stable"
# The site says about half an hour, on a computer like this one
INSTALL_TAKES = 50 * 60


def tries_it(person):
    """The language screen, then the live desktop."""
    screen, computer = person.screen, person.computer
    computer.expects("no language screen", "pgrep -f '^/usr/libexec/sterenn-tour --live-start'", 300)
    screen.on_black = True
    # (English is the one chosen at first, as is its keyboard)
    screen.see("Choose your language", within=60)
    screen.shot("language")
    screen.press("ret")
    computer.expects("no live desktop", "pgrep -u liveuser -x cosmic-panel", 300)
    screen.on_black = False
    # (the welcome of the live session)
    screen.still(30)
    screen.shot("live-session")
    person.closes_everything()


def installs_it(person):
    """The installer, with the disk and the account it asks for."""
    screen, computer = person.screen, person.computer
    person.opens("liveinst")
    # Its language is the one chosen at first
    screen.see("Continue", "Installation Destination", within=240)
    screen.shot("installer")
    if not screen.shows("Installation Destination"):
        screen.click("Continue")
    screen.click("Installation Destination", within=180)
    screen.see("Automatic")
    screen.shot("disk")
    screen.click("Done")
    screen.click("User Creation", within=120)
    # The first field has the keyboard, and the name of the account follows
    screen.see("Full name")
    screen.type(PARENT_NAME)
    screen.click("Password", right=120)
    screen.type(PARENT_PASSWORD)
    screen.press("tab")
    screen.press("tab")
    screen.type(PARENT_PASSWORD)
    screen.shot("account")
    screen.click("Done")
    # (a password that it finds weak: once more)
    if screen.shows("Full name"):
        screen.click("Done")
    screen.see("Begin Installation", within=60)
    screen.shot("summary")
    screen.click("Begin Installation")
    began = time.monotonic()
    screen.see("Installation Progress", within=120)
    screen.click("Finish Installation", within=INSTALL_TAKES)
    print(f"Installed in {(time.monotonic() - began) / 60:.0f} minutes", flush=True)
    if not computer.reads_journal("live-session"):
        raise Wrong("a program crashed in the live session (above)")
    computer.restarts(lambda: computer.run("systemctl reboot"))


def logs_in_to_it(person):
    """The computer that starts from its disk, and the account made."""
    screen, computer = person.screen, person.computer
    if computer.run("findmnt -n /run/rootfsbase")[0]:
        raise Wrong("the ISO started again, not the system installed")
    user = PARENT_NAME.lower()
    computer.expects("the account is not an administrator's", f"id -nG {user} | grep -qw wheel", 5)
    if (follows := computer.version()[0]) != IMAGE:
        raise Wrong(f"its updates come from {follows}")
    screen.see(PARENT_NAME, within=120)
    screen.shot("login-screen")
    screen.type(PARENT_PASSWORD)
    screen.press("ret")
    computer.expects("no session", f"pgrep -u {user} -x cosmic-panel", 120)
    computer.expects("the tour does not open", f"pgrep -u {user} -f sterenn-tour", 120)
    screen.still(30)
    screen.shot("first-login")


def main():
    work, out, port = sys.argv[1:]
    work = Path(work)
    screen = Screen(wait_still.Qmp(str(work / "qmp.sock")), "en", work / "screen", Path(out) / "screenshots")
    person = Person(screen, Computer(str(work / "id_ed25519"), port, screen.qmp), Words("en"))
    for step in (tries_it, installs_it, logs_in_to_it):
        print(f"{step.__name__}: {step.__doc__}", flush=True)
        try:
            step(person)
        except (Missing, Wrong) as error:
            screen.shot("stopped")
            print(f"::error::{step.__name__}: {error}", flush=True)
            return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
