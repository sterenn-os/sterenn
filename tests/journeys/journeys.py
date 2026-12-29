#!/usr/bin/env python3
"""What a family does with the computer, from beginning to end, in a virtual
machine (tests/vm-journeys-test.sh): each journey reads the screen, clicks and
types as a person does, then checks on the system what it changed. A journey
that stops keeps a screenshot, says why, is tried once more, and the next one
starts.

Usage: tests/journeys/journeys.py <language> <work dir> <output dir> <SSH port> [part...]
  A part is one of PARTS below, or of weekly.py's. All of PARTS below when
  none is named.
"""
import sys
import time
from pathlib import Path

import weekly
from computer import Computer, Words, Wrong, on_a_us_keyboard
from person import (BACKUP_PASSWORD, CHILD, CHILD_NAME, CHILD_PASSWORD, LETTER, NEW_TAB, NOTE, OURS, PARENT,
                    PARENT_NAME, PARENT_PASSWORD, PARENTAL_CODE, SITE, Person, start)
from screen import Missing, Screen, wait_still

# COSMIC Store's first page, in each language ("Explorer" and "Explorar" are
# read alike)
STORE = "Explore", "Entdecken", "Esplora", "Ontdek", "Odkrywaj"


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
    COSMIC Store, and Firefox shows a page, then speaks the session's
    language when it opens again."""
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
    person.goes_to(f"{SITE}/index.html")
    screen.see("A page of the test", within=60)
    screen.shot("firefox")
    person.closes_everything()
    person.opens("org.mozilla.firefox")
    screen.see(NEW_TAB[t.lang], within=90)
    screen.shot("firefox-again")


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


def day_of_the_child(what):
    """The command that gives the screen time "allowed" or "remaining" today,
    in seconds."""
    return f"/usr/libexec/sterenn-parental-daemon status | sed -n 's/^{CHILD}: .*{what} \\([0-9]*\\)s.*/\\1/p'"


def closes_in(t, minutes):
    """What the child reads about the end of the session."""
    hours, minutes = divmod(minutes, 60)
    if not minutes:
        left = t("{h} h").replace("{h}", str(hours))
    elif not hours:
        left = t("{m} min").replace("{m}", str(minutes))
    else:
        left = t("{h} h {m} min").replace("{h}", str(hours)).replace("{m}", f"{minutes:02}")
    return t("The session closes in {}.", left)


def gets_more_time(person, asked, secret, name):
    """Half an hour more, on the child's account: a parent types what the
    window asks for."""
    screen, computer, t = person.screen, person.computer, person.t
    allowed = day_of_the_child("allowed")
    before = int(computer.does(allowed))
    screen.press("meta_l", "alt", "spc")
    screen.click(t("Ask for more time…"))
    screen.see(t("More time for {}", CHILD_NAME))
    screen.shot(name)
    # (minutes go by meanwhile)
    left = int(computer.does(day_of_the_child("remaining"))) // 60
    screen.see(*(closes_in(t, left + more) for more in (0, 1, 2, -1)))
    screen.click(t("Give {}", "30 min"))
    # (its field has the keyboard)
    screen.see(asked)
    screen.type(secret)
    screen.shot(f"{name}-asked")
    screen.click(t("Confirm"))
    computer.expects("the child did not get 30 min more", f'test "$({allowed})" = {before + 1800}', 60)
    screen.shot(f"{name}-given")


def more_time(person):
    """More time, asked for on the child's account and given by the parent."""
    gets_more_time(person, start(person.t("A parent’s password")), PARENT_PASSWORD, "more-time")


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


def limit_and_code(person):
    """What the parent sets next: the same screen time every day, typed in
    the child's page, and a code that gives more of it. The child's day
    follows it at once, with the time already given."""
    screen, computer, t = person.screen, person.computer, person.t
    rules = f"/var/lib/sterenn/parental-rules/{CHILD}.json"
    allowed = day_of_the_child("allowed")
    today = int(computer.does(f'jq ".limit.days[$(date +%u) - 1]" {rules}'))
    given = int(computer.does(allowed)) - today * 60
    person.opens(f"{OURS}.ParentalControls")
    screen.see(CHILD_NAME)
    screen.click(t("Choose…"))
    screen.see(t("Choose a parental code"))
    # (its first field has the keyboard)
    screen.type(PARENTAL_CODE)
    screen.press("tab")
    screen.type(PARENTAL_CODE)
    screen.shot("parental-code")
    screen.click(t("Save"))
    person.gives_password(f"{OURS}.parental.manage", start(t("Chosen. It gives more time without your password.")))
    screen.shot("parental-code-chosen")
    screen.click(CHILD_NAME)
    screen.click(t("All week"))
    # (the field, as long as the days picked have different times)
    screen.click(t("Varies"))
    screen.type("1h30")
    screen.press("ret")
    # (the system does not ask the same window for the password again)
    computer.expects("the days do not have the screen time typed",
                     f"jq -e '.limit.days == [range(7) | 90]' {rules}")
    computer.expects("the child's day does not follow that time", f'test "$({allowed})" = {90 * 60 + given}')
    screen.shot("screen-time")


def more_time_with_the_code(person):
    """More time on the child's account, given with the code this time."""
    person.switches_user()
    person.logs_in(CHILD_NAME, CHILD, CHILD_PASSWORD)
    gets_more_time(person, person.t("A parent types their code."), PARENTAL_CODE, "more-time-code")


# In the order of the day, each with the ones it cannot do without
# The journeys of each part, in order. A part can run alone, in a machine of
# its own. All begin with the first login
PARTS = {
    "apps": [control_center, quick_menu, downloads, other_apps, report_a_problem],
    "backup": [backup],
    "family": [add_a_child, leave_a_note, child_logs_in, more_time, back_to_the_parent,
               limit_and_code, more_time_with_the_code],
}
# What each one needs, besides the first login
NEEDS = {
    **weekly.NEEDS,
    leave_a_note: [add_a_child],
    child_logs_in: [add_a_child, leave_a_note],
    more_time: [add_a_child, leave_a_note, child_logs_in],
    back_to_the_parent: [add_a_child, leave_a_note, child_logs_in],
    limit_and_code: [add_a_child],
    more_time_with_the_code: [add_a_child, limit_and_code, leave_a_note, child_logs_in],
}
# The sites out of our hands that some look at
SITES = {
    **weekly.SITES,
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
    known = {**PARTS, **weekly.PARTS}
    unknown = [part for part in parts if part not in known]
    if unknown:
        sys.exit(f"No part “{unknown[0]}” of the journeys: {', '.join(known)}")
    work = Path(work)
    screen = Screen(wait_still.Qmp(str(work / "qmp.sock")), lang, work / "screen", Path(out) / "screenshots")
    computer = Computer(str(work / "id_ed25519"), port, screen.qmp)
    run = Run(Person(screen, computer, Words(lang)))
    computer.keeps("login")
    if run.runs(first_steps, "login"):
        computer.keeps("desktop")
    for part in parts or PARTS:
        for journey in known[part]:
            run.runs(journey, "desktop")
    return 1 if run.failed or run.crashed else 0


if __name__ == "__main__":
    sys.exit(main())
