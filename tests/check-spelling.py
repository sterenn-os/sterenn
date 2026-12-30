#!/usr/bin/env python3
"""The spelling of what a person reads, in the eight languages: the texts of
the apps (build_files/first_steps/po), of the website and of its guide.

hunspell reads each language with its own dictionary. A word that is right and
that it does not know goes in tests/spelling/<language>.txt, or in names.txt
when it is a name, the same in every language. A line that no text needs any
more is an error too: a list kept in vain hides the next mistake.

Usage: check-spelling.py [language...], or --list to print only the words.
Needs: hunspell and the dictionaries of DICTIONARIES.
"""
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LISTS = ROOT / "tests/spelling"
PO = ROOT / "build_files/first_steps/po"
WEBSITE = ROOT / "website"
DICTIONARIES = {"en": "en_US", "de": "de_DE", "es": "es_ES", "fr": "fr", "it": "it_IT", "nl": "nl", "pl": "pl_PL",
                "pt_BR": "pt_BR"}
# A word that no dictionary has, to know that each one is really read
NONSENSE = "qwxzkj"
# A text of a catalog: its name (msgid, msgid_plural, msgstr or msgstr[1]) and
# its lines
ENTRY = re.compile(r'^(msg\w+)(?:\[\d\])? "(.*)"\n?((?:".*"\n?)*)', re.M)
# What is not a language's own words: commands and code, addresses, files,
# names of variables, tags, the marks of a page's sections
NOT_WORDS = [re.compile(pattern, re.S | re.M) for pattern in (
    r"```.*?```", r"`[^`]*`", r"<code>[^<]*</code>", r"\{\{.*?\}\}", r"\{%.*?%\}", r"\{#[^}|]*", r"\{[a-z_]*\}", r"<[^>]*>", r"&[a-z]+;", r"&#?\w+;",
    r"\bhttps?://[^\s)]+", r"\]\([^)]*\)", r"[\w.+-]+@[\w.-]+", r"\b(?:[\w-]+\.)+(?:org|com|net|gov|edu|io|dev|de|fr|nl|md|txt|pub|iso|exe|msi)\b(?:/[\w./-]*)?",
    r"(?<![\w])[~/][\w.~-]+(?:/[\w.~-]+)+/?", r"\b\w*[_\d]\w*\b", r"^!shot \S+", r"\bsterenn-[a-z-]+",
    r"^(?:[a-z]+:|::: \w+|> \w+:|[a-z]+ \|)")]


def unquote(first, rest):
    parts = [first] + re.findall(r'^"(.*)"$', rest, re.M)
    return "".join(parts).replace('\\"', '"').replace("\\n", "\n").replace("\\\\", "\\")


def catalog(path, *names):
    """The texts of a catalog: in English (msgid, msgid_plural) or translated
    (msgstr)"""
    texts = (unquote(m[2], m[3]) for m in ENTRY.finditer(path.read_text(encoding="utf-8")) if m[1] in names)
    # (the first one is the catalog's own header, what comes before a "|" is
    # for the translators, and "Mon" or "min" alone is an abbreviation)
    return [text for text in (text.rpartition("|")[2] for text in list(texts)[1:]) if not re.fullmatch(r"\w{1,3}", text)]


def texts(language):
    code = language.lower().replace("_", "-")
    english = language == "en"
    # In English, the texts are those that a translation starts from
    catalogs = sorted(PO.rglob("fr.po" if english else f"{language}.po"))
    kinds = ("msgid", "msgid_plural") if english else ("msgstr",)
    catalogs.append(WEBSITE / f"i18n/{'fr' if english else code}.po")
    found = {str(path.relative_to(ROOT)): "\n".join(catalog(path, *kinds)) for path in catalogs}
    for page in sorted((WEBSITE / "guide" / code).glob("*.txt")):
        found[str(page.relative_to(ROOT))] = page.read_text(encoding="utf-8")
    return found


def words(language, text):
    for pattern in NOT_WORDS:
        text = pattern.sub(" ", text)
    # The typographic apostrophe is the dictionaries' plain one, and the
    # marks of bold words and keys are no letters
    text = re.sub(r"[*\[\]|#_]+", " ", text.replace("’", "'").replace("\u00ad", ""))
    if language == "it":
        # (its dictionary does not know what comes before an apostrophe)
        text = re.sub(r"[^\W\d_]+'(?=[^\W\d_])", " ", text)
    return set(re.findall(r"[^\W\d_]+(?:['-][^\W\d_]+)*", text))


def spelled_wrong(language, asked):
    said = subprocess.run(["hunspell", "-i", "utf-8", "-d", DICTIONARIES[language], "-l"], input="\n".join(sorted(asked)),
                          capture_output=True, text=True, check=True)
    if "Can't open" in said.stderr:
        sys.exit(said.stderr)
    return set(said.stdout.split())


def unknown(language, asked, known):
    """The words that neither the dictionary nor the lists have, each with the
    part of it that is wrong. In a compound (Flatpak-Apps) or after an elided
    word (dell'app), each part counts alone"""
    wrong = spelled_wrong(language, asked | {NONSENSE}) - known
    if NONSENSE not in wrong:
        sys.exit(f"hunspell finds everything right in {language}")
    parts = {word: set(re.split("['-]", word)) - known for word in wrong - {NONSENSE}}
    misspelled = spelled_wrong(language, {part for found in parts.values() for part in found if len(part) > 1})
    return {word: found & misspelled for word, found in parts.items() if found & misspelled}


def listed(name):
    path = LISTS / f"{name}.txt"
    return {line for line in path.read_text(encoding="utf-8").splitlines() if line and not line.startswith("#")} \
        if path.exists() else set()


def main():
    only_words = "--list" in sys.argv
    languages = [arg for arg in sys.argv[1:] if arg != "--list"] or list(DICTIONARIES)
    names, here, wrong = listed("names"), set(), 0
    for language in languages:
        known = listed(language)
        asked = {where: words(language, text) for where, text in texts(language).items()}
        every = set().union(*asked.values())
        missing = unknown(language, every, names | known)
        for where, found in asked.items():
            for word in sorted({part for word in found & missing.keys() for part in missing[word]}):
                wrong += 1
                print(word if only_words else f"::error file={where}::{language}: \"{word}\" is not in the dictionary"
                      f" (a mistake, or a line for tests/spelling/{language}.txt)")
        every |= {part for word in every for part in re.split("['-]", word)}
        here |= every
        for word in sorted(known - every):
            wrong += 1
            print(f"::error::tests/spelling/{language}.txt: no text has \"{word}\" any more")
    for word in sorted(names - here if len(languages) == len(DICTIONARIES) else ()):
        wrong += 1
        print(f"::error::tests/spelling/names.txt: no text has \"{word}\" any more")
    print(f"{len(languages)} languages, {wrong} problem(s)", file=sys.stderr)
    return bool(wrong)


if __name__ == "__main__":
    sys.exit(main())
