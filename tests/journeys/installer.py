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
# The live tour says ten to thirty minutes, for a common computer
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
    screen.see("Welcome to Sterenn OS", within=120)
    screen.shot("live-session")
    person.closes_everything()


def goes_on(screen):
    """The main button of each step, just before "Quit": dark letters on a
    blue that is not ours, which are not read."""
    screen.click("Quit", right=-121)


def installs_it(person):
    """The installer, with the disk and the account it asks for."""
    screen, computer = person.screen, person.computer
    person.opens("liveinst")
    # Its language is the one chosen at first
    screen.see("Welcome. Let's install", within=240)
    screen.shot("installer")
    goes_on(screen)
    screen.see("Timezone", "Time zone", within=60)
    goes_on(screen)
    screen.see("Use entire disk", within=120)
    screen.shot("disk")
    goes_on(screen)
    screen.see("Encrypt my data", within=60)
    goes_on(screen)
    screen.click("Full name", within=60, right=200)
    screen.type(PARENT_NAME)
    screen.click("Passphrase", right=200)
    screen.type(PARENT_PASSWORD)
    screen.click("Confirm passphrase", right=200)
    screen.type(PARENT_PASSWORD)
    screen.shot("account")
    goes_on(screen)
    screen.see("Hostname", "Storage", within=60)
    screen.shot("summary")
    goes_on(screen)
    began = time.monotonic()
    screen.still()
    screen.shot("progress")
    screen.see("Successfully installed", within=INSTALL_TAKES)
    screen.shot("installed")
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
    # (its panel, whose date is read better than a name of four letters)
    screen.see(PARENT_NAME, computer.does("date +%A"), within=120)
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
