#!/usr/bin/python3
"""The guide quotes our apps' buttons and pages as they read on screen: a
bold label of an English page that is a text of the apps' catalogs
(build_files/first_steps/po) is, in the same section of each translated
page, the translation the apps show, in bold. A renamed button or a new
translation then shows up here instead of on a reader's screen. COSMIC's own
labels are not checked: their catalogs are not in this repository.
Run by tests/lint.sh."""

import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
PO = ROOT / "build_files/first_steps/po"
GUIDE = ROOT / "website/guide"
LANGS = {"fr": "fr", "de": "de", "es": "es", "it": "it", "pt-br": "pt_BR"}
CATALOGS = ["{}.po", "tools/{}.po", "parental/{}.po"]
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
    ("switch", "files", "Desktop"),  # the old computer's folder
    ("files", "restore", "Restore"),  # Déjà Dup
    ("troubleshooting", "apps", "Updates"),  # COSMIC Store
    # Words of the text, not buttons
    ("privacy", "sends", "Updates"),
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
    """Apostrophes are typographic in some pages and catalogs, not others;
    the pages get their no-break spaces when built"""
    return text.replace("’", "'").replace("\u00a0", " ")


def quotes(bold, wanted):
    """A bold text quotes a label as is, or declined (Sterenn OS Werkzeugen)"""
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


def sections(path):
    """The text of each section of a page, by its id ("" before the first)"""
    text = path.read_text(encoding="utf-8")
    parts = SECTION.split(text)
    return {"": parts[0], **dict(zip(parts[1::2], parts[2::2]))}


def main():
    errors = []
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
