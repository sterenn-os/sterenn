#!/usr/bin/env python3
"""What a family does with the computer, from beginning to end, in a virtual
machine (tests/vm-journeys-test.sh): each journey reads the screen, clicks and
types as a person does, then checks on the system what it changed. A journey
that stops keeps a screenshot, says why, is tried once more, and the next one
starts.

Usage: tests/journeys/journeys.py <language> <work dir> <output dir> <SSH port> [part...]
  A part is one of PARTS below. All of them when none is named.
"""
import re
import sys
import time
from pathlib import Path

from computer import Computer, Words, Wrong, on_a_us_keyboard
from screen import Missing, Screen, wait_still

# The parent, made by the shell script, and the child whom the parent adds.
# Letters only: they are typed on a US keyboard
PARENT, PARENT_NAME, PARENT_PASSWORD = "demo", "Alex", "sterennos"
CHILD, CHILD_NAME, CHILD_PASSWORD = "tom", "Tom", "sterenntom"
BACKUP_PASSWORD = "polaris"
OURS = "io.github.sterenn_os"
SITE = "127.0.0.1:8000"
NOTE = "dinner is at seven"
LETTER = "a letter to keep"


# COSMIC Store's first page, in each language ("Explorer" and "Explorar" are
# read alike)
STORE = "Explore", "Entdecken", "Esplora", "Ontdek", "Odkrywaj"


def start(phrase):
    """Its first words: a long title takes two lines."""
    return " ".join([word for word in phrase.split() if any(map(str.isalnum, word))][:4])


class Person:
    """Someone in front of the computer."""

    def __init__(self, screen, computer, t):
        self.screen = screen
        self.computer = computer
        self.t = t

    def opens(self, app):
        """An app, found by its name in the launcher."""
        name = self.computer.name_of(app, self.t.lang)
        self.screen.press("meta_l")
        self.screen.still()
        self.searches(name)

    def opens_from_library(self, app):
        """An app of the App Library's first page, found by its name there."""
        name = self.computer.name_of(app, self.t.lang)
        self.screen.press("meta_l", "a")
        self.screen.see(name)
        self.screen.shot("app-library")
        self.searches(name)

    def searches(self, name):
        """An app's name typed in a search, then its app."""
        # (without its letters that a US keyboard lacks)
        self.screen.type(max(re.split(r"[^a-zA-Z ]", name), key=len).strip().lower())
        self.screen.click(name)

    def fills(self, label, text, right=0, down=0):
        """The field beside or under a label."""
        self.screen.click(label, right=right, down=down)
        self.screen.type(text)

    def gives_password(self, action, then, within=60):
        """The parent's password, asked for by the system, and what shows
        next."""
        self.screen.see(start(self.t.asks(action)))
        self.screen.shot("password")
        self.screen.type(PARENT_PASSWORD)
        self.screen.press("ret")
        self.screen.see(then, within=within)

    def logs_in(self, name, user, password):
        """From a login screen that lists several people."""
        # (their picture, above the name)
        self.screen.click(name, up=50, within=60)
        self.screen.still()
        self.screen.type(password)
        self.screen.press("ret")
        self.computer.expects(f"{name} has no session", f"pgrep -u {user} -x cosmic-panel", 120)

    def switches_user(self):
        self.screen.press("meta_l", "ctrl", "esc")
        self.computer.expects("no login screen to switch user", "pgrep -u cosmic-greeter -x cosmic-greeter", 60)

    def back_in_the_dark(self, title, within=15):
        """An open window follows the return to the dark theme."""
        end = time.monotonic() + within
        while self.screen.light_behind(title):
            if time.monotonic() > end:
                raise Wrong(f"the window of “{title}” stays light in the dark theme")

    def closes_everything(self):
        """The windows of the last journey, a dialog or a menu first."""
        self.screen.press("esc")
        for _ in range(3):
            self.screen.press("meta_l", "q")
            time.sleep(0.5)


def first_steps(person):
    """The first login, and the tour to its last page."""
    screen, computer, t = person.screen, person.computer, person.t
    screen.see(PARENT_NAME, within=60)
    screen.shot("login-screen")
    screen.type(PARENT_PASSWORD)
    screen.press("ret")
    computer.expects("no session", f"pgrep -u {PARENT} -x cosmic-panel", 120)
    screen.click("Windows", within=90)
    pages = 0
    while not screen.shows(t("Get started")):
        screen.shot(f"first-steps-{pages + 1}")
        if screen.shows(t("Wallpaper"), control=True):
            dark = f"/home/{PARENT}/.config/cosmic/com.system76.CosmicTheme.Mode/v1/is_dark"
            screen.click(t("Light"))
            computer.expects("the light theme is not set", f"grep -qx false {dark}")
            screen.shot("first-steps-light")
            screen.click(t("Dark"))
            computer.expects("the dark theme is not set again", f"grep -qx true {dark}")
            person.back_in_the_dark(t("Wallpaper"))
        pages += 1
        if pages > 10:
            raise Wrong("the tour has no last page")
        screen.click(t("Next"))
    screen.shot("first-steps-end")
    screen.click(t("Get started"))
    computer.expects("the tour is still open", f"! pgrep -u {PARENT} -f '^/usr/libexec/sterenn-tour$'")


def control_center(person):
    """A setting found by its name, changed, then given back."""
    screen, computer, t = person.screen, person.computer, person.t
    person.opens(f"{OURS}.Tools")
    screen.see(t("The essentials"))
    screen.shot("control-center")
    screen.click(t("What do you want to do?"))
    screen.type(on_a_us_keyboard(t("Dark")).lower())
    screen.press("ret")
    screen.see(t("Make it yours"))
    dark = f"/home/{PARENT}/.config/cosmic/com.system76.CosmicTheme.Mode/v1/is_dark"
    screen.click(t("Light"))
    computer.expects("the light theme is not set", f"grep -qx false {dark}")
    screen.shot("control-center-light")
    screen.press("ctrl", "z")
    computer.expects("Ctrl + Z does not give the dark theme back", f"grep -qx true {dark}")
    person.back_in_the_dark(t("Make it yours"))


def quick_menu(person):
    """The menu stays open while its search is typed, and opens what it found."""
    screen, computer, t = person.screen, person.computer, person.t
    screen.press("meta_l", "alt", "spc")
    screen.see(t("Lock the screen"))
    screen.shot("quick-menu")
    words = t("See the keyboard shortcuts")
    screen.type(on_a_us_keyboard(words).lower())
    screen.see(words)
    screen.shot("quick-menu-typed")
    screen.press("ret")
    computer.expects("the menu did not open the shortcuts", f"pgrep -u {PARENT} -f 'sterenn-tour --shortcuts'")
    screen.see(t("Keyboard shortcuts"))
    screen.shot("shortcuts")


def downloads(person):
    """A link typed in Downloads arrives in the folder."""
    screen, computer, t = person.screen, person.computer, person.t
    person.opens(f"{OURS}.Downloads")
    screen.click(t("Add links…"))
    screen.see(t("Add links"))
    screen.type(f"http://{SITE}/letter.txt")
    screen.shot("downloads-link")
    screen.click(t("Download"), within=60)
    screen.see("letter.txt")
    computer.expects("the file did not arrive", f"grep -rqx --include=letter.txt '{LETTER}' /home/{PARENT}", 60)
    screen.shot("downloads-done")


def other_apps(person):
    """The apps that come with the system open, a Windows program leads to
    COSMIC Store, and Firefox shows a page."""
    screen, computer, t = person.screen, person.computer, person.t
    computer.does(f"cd /home/{PARENT} && printf MZ > inkscape.exe && chown {PARENT}: inkscape.exe")
    screen.press("meta_l", "e")
    screen.see(computer.does(f"basename \"$(runuser -u {PARENT} -- xdg-user-dir PICTURES)\""))
    screen.shot("files")
    screen.click("inkscape.exe")
    screen.press("ret")
    screen.see(start(t("“{}” does not install here", "inkscape.exe")))
    screen.shot("windows-program")
    screen.click(start(t("Search for “{}” in COSMIC Store", "inkscape")))
    computer.expects("COSMIC Store did not open", f"pgrep -u {PARENT} -f '(^|/)cosmic-store inkscape$'")
    screen.see(*STORE, within=90)
    screen.shot("store")
    person.closes_everything()
    person.opens("com.system76.CosmicSettings")
    screen.see("Bluetooth")
    screen.shot("settings")
    person.closes_everything()
    person.opens_from_library("org.mozilla.firefox")
    screen.still(20)
    time.sleep(5)
    screen.press("ctrl", "l")
    screen.type(f"{SITE}/index.html")
    screen.press("ret")
    screen.see("A page of the test", within=60)
    screen.shot("firefox")


def report_a_problem(person):
    """The way to report a problem leads to the project's page."""
    screen, t = person.screen, person.t
    person.opens(f"{OURS}.Tools")
    screen.click(t("When something is wrong"))
    screen.shot("something-is-wrong")
    screen.click(t("Get help"))
    screen.see(t("Report a problem"))
    screen.shot("help")
    screen.click(t("Report"))
    # (the page itself, or the sign-in that GitHub asks for first: its title,
    # or the end of the page, whichever is read)
    screen.see("Sign in to GitHub", "New issue", "Contact GitHub Support", within=90)
    screen.shot("report")


def backup(person):
    """The family backup set up on a USB drive, then a lost file found again."""
    screen, computer, t = person.screen, person.computer, person.t
    letter = f"/home/{PARENT}/Documents/letter.txt"
    computer.does(f"runuser -u {PARENT} -- sh -c 'mkdir -p ~/Documents && echo {LETTER} > {letter}'")
    drive = Path(screen.folder) / "family.raw"
    with open(drive, "wb") as file:
        file.truncate(32 << 30)
    computer.plugs_in("family", drive)
    computer.expects("the drive did not show up", "test -b /dev/sda")
    computer.does("mkfs.exfat -L FAMILY /dev/sda && udevadm settle")

    person.opens(f"{OURS}.Tools")
    screen.click(t("Protect your files"))
    screen.click(t("Set up"))
    screen.see("FAMILY")
    screen.shot("backup-form")
    person.fills(t("Password"), BACKUP_PASSWORD, right=350)
    person.fills(t("Once more"), BACKUP_PASSWORD, right=350)
    screen.shot("backup-form-filled")
    screen.click(t("Start the first copy"))
    person.gives_password(f"{OURS}.backup.set-up", t("Get files back"), within=600)
    computer.expects("the first copy did not end", "jq -e '.last != null' /var/lib/sterenn/backup/state.json", 600)
    screen.shot("backup-done")

    computer.does(f"rm {letter}")
    screen.click(t("Get back…"))
    # (the newest copy, under the heading)
    screen.click(t("From when?"), down=45)
    screen.shot("backup-dates")
    screen.click(t("Open in Files"))
    screen.see("Documents", within=60)
    screen.shot("backup-open")
    computer.expects("the lost file is not in the copy",
                     f"grep -rqx --include=letter.txt '{LETTER}' /run/sterenn-backup/open")


def add_a_child(person):
    """A child's account made in the window, with the rules it starts with."""
    screen, computer, t = person.screen, person.computer, person.t
    person.opens(f"{OURS}.ParentalControls")
    screen.click(t("Add…"))
    screen.see(t("Add a child account"))
    person.fills(t("Name"), CHILD_NAME, right=350)
    screen.press("tab")
    screen.type(CHILD_PASSWORD)
    screen.shot("child-account")
    screen.click(t("Next"))
    screen.see(t("Create"))
    screen.shot("child-rules")
    screen.click(t("Create"))
    person.gives_password(f"{OURS}.parental.manage", t("Limit screen time"), within=90)
    screen.shot("child-page")
    computer.does(f"id {CHILD}")
    computer.expects("the child has no rules", f"/usr/libexec/sterenn-parental-daemon status | grep -q '^{CHILD}: .*allowed'")


def leave_a_note(person):
    """A note on the family board, for the child."""
    screen, t = person.screen, person.t
    person.opens(f"{OURS}.Board")
    screen.click(t("Write a note…"))
    screen.see(t("Who is it for?"))
    screen.click(CHILD_NAME, up=40)
    person.fills(t("The note"), NOTE, down=50)
    screen.shot("note")
    screen.click(t("Leave the note"))
    screen.see(t("Write a note…"))
    screen.shot("note-left")


def child_logs_in(person):
    """The child's first login: the tour, then the note on the board."""
    screen, computer, t = person.screen, person.computer, person.t
    person.switches_user()
    screen.see(CHILD_NAME, within=60)
    screen.shot("login-screen-family")
    person.logs_in(CHILD_NAME, CHILD, CHILD_PASSWORD)
    pages = 0
    screen.see(t("Next"), within=90)
    while not screen.shows(t("Get started")):
        pages += 1
        screen.shot(f"child-tour-{pages}")
        if pages > 5:
            raise Wrong("the child's tour has no last page")
        screen.click(t("Next"))
    screen.shot("child-tour-end")
    screen.click(t("Get started"))
    computer.expects("the child's tour is still open", f"! pgrep -u {CHILD} -f '^/usr/libexec/sterenn-tour$'")
    # (the board opens by itself from the next login on)
    person.opens(f"{OURS}.Board")
    screen.see(NOTE)
    screen.shot("child-note")
    # ("Já li" can be read "já li")
    screen.click(t("Mark as read"), control=False)
    screen.see(t("Family board|Already read"))


def more_time(person):
    """More time, asked for on the child's account and given by the parent."""
    screen, computer, t = person.screen, person.computer, person.t
    allowed = f"/usr/libexec/sterenn-parental-daemon status | sed -n 's/^{CHILD}: .*allowed \\([0-9]*\\)s.*/\\1/p'"
    before = int(computer.does(allowed))
    screen.press("meta_l", "alt", "spc")
    screen.click(t("Ask for more time…"))
    screen.see(t("More time for {}", CHILD_NAME))
    screen.shot("more-time")
    screen.click(t("Give {}", "30 min"))
    # (its field has the keyboard)
    screen.see(start(t("A parent’s password")))
    screen.type(PARENT_PASSWORD)
    screen.shot("more-time-password")
    screen.click(t("Confirm"))
    computer.expects("the child did not get 30 min more", f'test "$({allowed})" = {before + 1800}', 60)
    screen.shot("more-time-given")


def back_to_the_parent(person):
    """The parent finds the session again, with the child's page."""
    screen, t = person.screen, person.t
    person.switches_user()
    person.logs_in(PARENT_NAME, PARENT, PARENT_PASSWORD)
    person.opens(f"{OURS}.ParentalControls")
    screen.see(CHILD_NAME)
    screen.shot("parent-again")
    screen.click(CHILD_NAME)
    screen.see(t("Limit screen time"))
    screen.shot("child-page-again")


# In the order of the day, each with the ones it cannot do without
# The journeys of each part, in order. A part can run alone, in a machine of
# its own. All begin with the first login
PARTS = {
    "apps": [control_center, quick_menu, downloads, other_apps, report_a_problem],
    "backup": [backup],
    "family": [add_a_child, leave_a_note, child_logs_in, more_time, back_to_the_parent],
}
# What each one needs, besides the first login
NEEDS = {
    leave_a_note: [add_a_child],
    child_logs_in: [add_a_child, leave_a_note],
    more_time: [add_a_child, leave_a_note, child_logs_in],
    back_to_the_parent: [add_a_child, leave_a_note, child_logs_in],
}
# The sites out of our hands that some look at
SITES = {
    other_apps: "https://dl.flathub.org/repo/flathub.flatpakrepo",
    report_a_problem: "https://github.com/",
}


class Run:
    """The journeys one after the other. One that fails is tried once more
    from a state of the machine kept before it: a defect fails twice."""

    def __init__(self, person):
        self.person = person
        # What the machine went through since the state kept
        self.done = []
        self.failed = []
        self.crashed = False
        self.returns = 0

    def tries(self, journey):
        """What went wrong, None if all went well."""
        screen, start = self.person.screen, time.monotonic()
        name = name_of(journey)
        problem = None
        try:
            journey(self.person)
        except (Missing, Wrong, KeyError) as wrong:
            problem = wrong
            screen.shot(f"failed-{name.replace(' ', '-')}")
        print(f"{name}: {'failed' if problem else 'done'} in {time.monotonic() - start:.0f} s", flush=True)
        self.person.closes_everything()
        return problem

    def goes_back(self, state, after):
        """The machine as it was, once its journal is read: that goes too."""
        self.returns += 1
        name = name_of(after).replace(" ", "-")
        label = f"journeys-{self.person.t.lang}-{self.returns}-{name}"
        self.crashed |= not self.person.computer.reads_journal(label)
        self.person.computer.goes_back(state)
        self.done = []

    def goes_through(self, journey):
        """The same, with what it needs and the machine did not do yet."""
        for step in [*NEEDS.get(journey, []), journey]:
            if step in self.done:
                continue
            problem = self.tries(step)
            if problem:
                return problem
            self.done.append(step)
        return None

    def runs(self, journey, state):
        """A journey, twice at most. Whether it went well."""
        name = name_of(journey)
        lost = [other for other in [first_steps, *NEEDS.get(journey, [])] if other in self.failed]
        if lost:
            self.failed.append(journey)
            print(f"::warning::{name}: not tried, {name_of(lost[0])} failed")
            return False
        first = self.goes_through(journey)
        if not first:
            return True
        site = SITES.get(journey)
        if site and not self.person.computer.reaches(site):
            print(f"::warning::{name}: not judged, {site} does not answer. {first}")
            self.goes_back(state, journey)
            return True
        print(f"{name}: once more, from the start", flush=True)
        self.goes_back(state, journey)
        second = self.goes_through(journey)
        if not second:
            print(f"::warning::{name}: went well the second time only. The first time: {first}")
            return True
        self.failed.append(journey)
        print(f"::error::{name}: {second}")
        if str(first) != str(second):
            print(f"::error::{name}, the first time: {first}")
        self.goes_back(state, journey)
        return False


def name_of(journey):
    return journey.__name__.replace("_", " ")


def main():
    lang, work, out, port, *parts = sys.argv[1:]
    unknown = [part for part in parts if part not in PARTS]
    if unknown:
        sys.exit(f"No part “{unknown[0]}” of the journeys: {', '.join(PARTS)}")
    work = Path(work)
    screen = Screen(wait_still.Qmp(str(work / "qmp.sock")), lang, work / "screen", Path(out) / "screenshots")
    computer = Computer(str(work / "id_ed25519"), port, screen.qmp)
    run = Run(Person(screen, computer, Words(lang)))
    computer.keeps("login")
    if run.runs(first_steps, "login"):
        computer.keeps("desktop")
    for part in parts or PARTS:
        for journey in PARTS[part]:
            run.runs(journey, "desktop")
    return 1 if run.failed or run.crashed else 0


if __name__ == "__main__":
    sys.exit(main())
