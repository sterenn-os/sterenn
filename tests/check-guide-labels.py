#!/usr/bin/python3
"""The guide quotes our apps' buttons and pages as they read on screen: a
bold label of an English page that is a text of the apps' catalogs
(build_files/first_steps/po) is, in the same section of each translated
page, the translation the apps show, in bold. A renamed button or a new
translation then shows up here instead of on a reader's screen. COSMIC's own
labels are not checked: their catalogs are not in this repository. Any other
bold word of the English pages is in tests/guide-labels-elsewhere.txt.
Run by tests/lint.sh."""

import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
PO = ROOT / "build_files/first_steps/po"
GUIDE = ROOT / "website/guide"
# Each language: its guide folder, its catalogs' name (pt-br: pt_BR)
LANGS = {code.lower().replace("_", "-"): code
         for code in (PO / "LINGUAS").read_text().split() if not code.startswith("#")}
CATALOGS = ["{}.po", "tools/{}.po", "parental/{}.po", "sky/{}.po", "capsule/{}.po",
            "downloads/{}.po", "boot/{}.po"]
TEMPLATES = ["sterenn-tour.pot", "tools/sterenn-tools.pot", "parental/sterenn-parental-controls.pot",
             "sky/sterenn-sky.pot", "capsule/sterenn-capsule.pot", "downloads/sterenn-downloads.pot",
             "boot/sterenn-boot-names.pot"]
ELSEWHERE = ROOT / "tests/guide-labels-elsewhere.txt"
ENTRY = re.compile(
    r'^msgid "((?:[^"\\]|\\.)*)"\n((?:"(?:[^"\\]|\\.)*"\n)*)'
    r'msgstr "((?:[^"\\]|\\.)*)"\n((?:"(?:[^"\\]|\\.)*"\n)*)',
    re.M,
)
# Bold words of the English pages that are texts of our apps too, but quote
# another app or are not a button there: (page, section, words)
NOT_OURS = {
    ("accessibility", "screen-reader", "Screen reader"),  # COSMIC Settings
    ("devices", "wifi", "Sound"),  # COSMIC Settings
    ("troubleshooting", "no-sound", "Sound"),  # COSMIC Settings
    ("switch", "files", "Desktop"),  # the old computer's folders
    ("switch", "files", "Videos"),
    ("files", "where", "Videos"),  # the home folder's own (xdg-user-dirs)
    ("files", "restore", "Restore"),  # Déjà Dup
    ("devices", "drawing-tablets", "Save"),  # OpenTabletDriver, in English only
    ("troubleshooting", "apps", "Updates"),  # COSMIC Store
    ("devices", "nvidia", "Continue"),  # the key enrolment screen, in English
    ("updates", "devices", "Firmware"),  # GNOME's Firmware app
    ("devices", "nvidia", "Yes"),  # the key enrolment screen, in English
    ("devices", "phone", "Downloads"),  # the folder
    ("files", "where", "Downloads"),  # the folder
    # Words of the text, not buttons
    ("privacy", "sends", "Updates"),
    ("privacy", "sends", "Firmware"),
    ("start", "windows", "Workspaces"),
    ("start", "windows", "Go from one window to the next"),
    ("troubleshooting", "slow", "Restart"),
}
SECTION = re.compile(r"^## .*\{#([a-z0-9-]+)", re.M)
BOLD = re.compile(r"\*\*(.+?)\*\*")


def unquote(first, rest):
    parts = [first] + re.findall(r'^"(.*)"$', rest, re.M)
    return "".join(parts).replace('\\"', '"').replace("\\n", "\n").replace("\\\\", "\\")


def same(text):
    """Apostrophes are typographic in some pages and catalogs, not others.
    The pages get their no-break spaces when built"""
    return text.replace("’", "'").replace("\u00a0", " ")


def quotes(bold, wanted):
    """A bold text quotes a label as is, or declined (Kontrollzentrums)"""
    return any(b == w or (b.startswith(w) and re.fullmatch(r"[a-zäöüß]{1,2}", b[len(w):]))
               for b in bold for w in wanted)


def catalog(code):
    """Each text of the apps: its translations in one language"""
    texts = {}
    for name in CATALOGS:
        for m in ENTRY.finditer((PO / name.format(code)).read_text(encoding="utf-8")):
            msgid, msgstr = unquote(m[1], m[2]), unquote(m[3], m[4])
            if msgid and msgstr:
                texts.setdefault(same(msgid), set()).add(same(msgstr))
    return texts


def english():
    """The apps' texts in English, and the start of those that end with a
    value ("More time for {}")"""
    texts = set()
    for name in TEMPLATES:
        for m in ENTRY.finditer((PO / name).read_text(encoding="utf-8")):
            msgid = same(unquote(m[1], m[2]))
            texts.add(msgid)
            if "{}" in msgid:
                texts.add(msgid.split("{}")[0].rstrip(" :"))
    return texts


def unknown():
    """Bold words of the English pages that are no text of the apps and not
    listed, and listed words the pages no longer have"""
    listed = {same(line) for line in ELSEWHERE.read_text(encoding="utf-8").splitlines()
              if line and not line.startswith("#")}
    apps = english()
    errors, found = [], set()
    for page in sorted((GUIDE / "en").glob("*.txt")):
        for label in dict.fromkeys(BOLD.findall(page.read_text(encoding="utf-8"))):
            found.add(same(label))
            if same(label) not in apps | listed:
                errors.append(f"{page.relative_to(ROOT)}: **{label}** is no text of the apps"
                              f" (another program's label goes in {ELSEWHERE.relative_to(ROOT)})")
    errors += [f'{ELSEWHERE.relative_to(ROOT)}: "{label}" is in no English page'
               for label in sorted(listed - found)]
    return errors


def sections(path):
    """The text of each section of a page, by its id ("" before the first)"""
    text = path.read_text(encoding="utf-8")
    parts = SECTION.split(text)
    return {"": parts[0], **dict(zip(parts[1::2], parts[2::2]))}


def main():
    errors = unknown()
    for lang, code in LANGS.items():
        texts = catalog(code)
        for english in sorted((GUIDE / "en").glob("*.txt")):
            page = GUIDE / lang / english.name
            theirs = sections(page)
            for section, body in sections(english).items():
                bold = {same(b) for b in BOLD.findall(theirs.get(section, ""))}
                for label in dict.fromkeys(BOLD.findall(body)):
                    wanted = texts.get(same(label))
                    if (english.stem, section, label) in NOT_OURS:
                        continue
                    if wanted and not quotes(bold, wanted):
                        where = f"{page.relative_to(ROOT)} #{section or 'top'}"
                        errors.append(f'{where}: "{label}" reads **{" or ".join(sorted(wanted))}** in the apps')
    for error in errors:
        print(error)
    if errors:
        print("Quote the label the apps show, or change the English page if the button changed")
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
