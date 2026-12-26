"""The virtual machine a journey runs on: commands over SSH, to check what a
window did, its states kept, and the words its programs show in the language
of the test."""
import subprocess
import sys
import time
import unicodedata
import xml.etree.ElementTree as ElementTree

from screen import TESTS, script

POLICIES = TESTS.parent / "system_files/usr/share/polkit-1/actions"
XML_LANG = "{http://www.w3.org/XML/1998/namespace}lang"

labels = script("check-guide-labels")


class Wrong(Exception):
    """The system is not as the journey should have left it."""


class Computer:
    def __init__(self, key, port, qmp):
        self.qmp = qmp
        self.plugged = []
        self.ssh = [
            "ssh", "-q", "-i", key, "-p", str(port),
            "-o", "StrictHostKeyChecking=no", "-o", "UserKnownHostsFile=/dev/null",
            "-o", "ConnectTimeout=5", "-o", "BatchMode=yes", "root@127.0.0.1",
        ]

    def run(self, command, given=None):
        """A command as root: whether it worked, and what it said."""
        result = subprocess.run([*self.ssh, command], input=given, capture_output=True,
                                text=True, timeout=300)
        return result.returncode == 0, result.stdout.strip()

    def does(self, command, given=None):
        """A command of the test itself, which has to work."""
        worked, said = self.run(command, given)
        if not worked:
            raise Wrong(f"`{command}` failed: {said}")
        return said

    def expects(self, what, command, within=30):
        """Waits for a command to succeed: what the journey changed."""
        end = time.monotonic() + within
        while not self.run(command)[0]:
            if time.monotonic() > end:
                raise Wrong(f"{what} (`{command}`)")
            time.sleep(1)

    def reaches(self, site):
        """Whether a site on the internet answers it."""
        return self.run(f"curl -fsSL -m 20 --retry 2 -o /dev/null {site}")[0]

    def reads_journal(self, label):
        """What the machine's journal says so far: whether nothing crashed."""
        # (a function of tests/vm-journeys-test.sh)
        reads = ["bash", "-c", 'read_journal "$1"', "bash", label]
        try:
            return subprocess.run(reads, check=False, timeout=300).returncode == 0
        except subprocess.TimeoutExpired:
            print(f"::error::{label}: the machine did not give its journal in 5 minutes", flush=True)
            return False

    def plugs_in(self, name, image):
        """A USB drive."""
        self.qmp.command("blockdev-add", **{
            "driver": "raw", "node-name": name, "file": {"driver": "file", "filename": str(image)}})
        self.qmp.command("device_add", driver="usb-storage", id=name, bus="xhci.0", drive=name, removable=True)
        self.plugged.append(name)

    def monitor(self, command):
        """A command of QEMU's monitor, which says nothing when it worked."""
        said = self.qmp.command("human-monitor-command", **{"command-line": command}).strip()
        if said:
            sys.exit(f"QEMU, {command}: {said}")

    def keeps(self, state):
        """The whole machine as it is now, its memory too."""
        self.monitor(f"savevm {state}")

    def goes_back(self, state):
        """The machine as it was. (a drive plugged in since then has no state)"""
        for name in self.plugged:
            self.qmp.command("device_del", id=name)
            time.sleep(1)
            self.qmp.command("blockdev-del", **{"node-name": name})
        self.plugged = []
        self.monitor(f"loadvm {state}")

    def name_of(self, app, lang):
        """The name of an app in a language, as the launcher shows it."""
        said = self.does(f"cat /usr/share/applications/{app}.desktop 2>/dev/null"
                         f" || cat /var/lib/flatpak/exports/share/applications/{app}.desktop")
        entry = said.split("\n[", 1)[0].splitlines()
        names = dict(line.split("=", 1) for line in entry if line.startswith("Name"))
        return names.get(f"Name[{lang}]", names["Name"])


class Words:
    """What our programs show, in one language."""

    def __init__(self, lang):
        self.lang = lang
        self.known = {}
        for catalog in labels.CATALOGS if lang != "en" else []:
            entries = labels.ENTRY.findall((labels.PO / catalog.format(lang)).read_text(encoding="utf-8"))
            for text, more, translation, rest in entries:
                self.known.setdefault(labels.unquote(text, more), labels.unquote(translation, rest))

    def __call__(self, text, *filled):
        """A text of our programs, its {} filled."""
        # (what comes before a "|" is for the translators)
        said = text.rpartition("|")[2] if self.lang == "en" else self.known[text]
        for value in filled:
            said = said.replace("{}", value, 1)
        return said

    def asks(self, action):
        """What the system's password dialog says for one of our actions."""
        for path in POLICIES.glob("*.policy"):
            for found in ElementTree.parse(path).iter("action"):
                if found.get("id") != action:
                    continue
                messages = {m.get(XML_LANG, "en"): m.text for m in found.iter("message")}
                return messages[self.lang]
        raise KeyError(action)


def on_a_us_keyboard(text):
    """The text without its accents, as the test's keyboard can type it."""
    text = unicodedata.normalize("NFKD", text.replace("’", "'"))
    return "".join(c for c in text if not unicodedata.combining(c))
