"""Someone in front of the computer: the parent or the child of the journeys,
and what both do in each of them."""
import re
import time

from computer import Wrong

# The parent, made by the shell script, and the child whom the parent adds.
# Letters only: they are typed on a US keyboard
PARENT, PARENT_NAME, PARENT_PASSWORD = "demo", "Alex", "sterennos"
CHILD, CHILD_NAME, CHILD_PASSWORD = "tom", "Tom", "sterenntom"
BACKUP_PASSWORD = "polaris"
PARENTAL_CODE = "2846"
OURS = "io.github.sterenn_os"
SITE = "127.0.0.1:8000"
NOTE = "dinner is at seven"
LETTER = "a letter to keep"
# Firefox's first page in each language. The first window ever can show it in
# English: the page opens before its translation is there
NEW_TAB = {"en": "New Tab", "de": "Neuer Tab", "es": "Nueva pestaña", "fr": "Nouvel onglet", "it": "Nuova scheda",
           "nl": "Nieuw tabblad", "pl": "Nowa karta", "pt_BR": "Nova aba"}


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
        # (the panel of a session left open runs before the screen is theirs)
        self.computer.expects(
            f"{name} has no session",
            f'pgrep -u {user} -x cosmic-panel && test "$(loginctl show-user {user} -p State --value)" = active',
            120,
        )

    def switches_user(self):
        self.screen.press("meta_l", "ctrl", "esc")
        self.computer.expects("no login screen to switch user", "pgrep -u cosmic-greeter -x cosmic-greeter", 60)

    def back_in_the_dark(self, title, within=15):
        """An open window follows the return to the dark theme."""
        end = time.monotonic() + within
        while self.screen.light_behind(title):
            if time.monotonic() > end:
                raise Wrong(f"the window of “{title}” stays light in the dark theme")

    def goes_to(self, site):
        """A site, in Firefox that was just opened (what is typed before its
        window shows is lost)."""
        self.screen.see(*NEW_TAB.values(), within=90)
        self.screen.still(30)
        self.screen.press("ctrl", "l")
        self.screen.type(site)
        self.screen.press("ret")

    def closes_everything(self):
        """The windows of the last journey, a dialog or a menu first."""
        self.screen.press("esc")
        for _ in range(3):
            self.screen.press("meta_l", "q")
            time.sleep(0.5)
