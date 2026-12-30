#!/usr/bin/python3
"""Every place that names the languages names all of them: the languages of
build_files/first_steps/po/LINGUAS (English is the source, not listed).
A new language is added to LINGUAS, then this check lists what it misses.
Run by tests/lint.sh."""

import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
APPS = ROOT / "build_files/first_steps"
LINGUAS = [line.strip() for line in (APPS / "po/LINGUAS").read_text().splitlines()
           if line.strip() and not line.startswith("#")]


def names(code):
    """How a language is written in each kind of place: pt_BR is pt in a
    shell's locale match, pt-br on the website, pt-BR in COSMIC"""
    return {"code": code, "short": code.split("_")[0], "site": code.lower().replace("_", "-"),
            "cosmic": code.replace("_", "-")}


# Files every language has
FILES = [
    "build_files/first_steps/po/{code}.po",
    "build_files/first_steps/po/tools/{code}.po",
    "build_files/first_steps/po/parental/{code}.po",
    "build_files/first_steps/po/sky/{code}.po",
    "build_files/first_steps/po/capsule/{code}.po",
    "build_files/first_steps/po/downloads/{code}.po",
    "build_files/first_steps/po/boot/{code}.po",
    "build_files/downloads_extension/_locales/{code}/messages.json",
    "system_files/usr/share/sterenn/tips/{code}.txt",
    "system_files/usr/share/sterenn/command-not-found/{code}.txt",
    "website/i18n/{site}.po",
    "website/guide/{site}",
]
# Places with a line for each language: (file, the line, as a regular
# expression)
LINES = [
    ("build_files/first_steps/src/i18n.rs", r'code: "{code}",'),
    ("build_files/first_steps/src/family_folder.rs", r'Some\("{short}"\) => "'),
    ("build_files/filemanager/patch.py", r'Some\("{short}"\) => "'),
    ("system_files/usr/libexec/sterenn-games-folder", r"^\s*{short}\*\) name="),
    ("system_files/usr/bin/sterenn-tips", r"^\s*{short}\*\) docs="),
    ("system_files/usr/bin/sterenn-docs", r"^\s*{short}\*\) folder="),
    ("tests/check-scripts.sh", r'^docs "{site}/" '),
    ("build_files/store/patch.py", r'^append\("i18n/{cosmic}(?:-\w+)?/cosmic_store\.ftl"'),
    ("build_files/greeter/user-switch.patch", r"^\+\+\+ b/i18n/{cosmic}(?:-\w+)?/"),
    ("build_files/applets/power-switch-user.patch",
     r"^\+\+\+ b/cosmic-applet-power/i18n/{cosmic}(?:-\w+)?/"),
    ("build_files/osd/session-language.patch", r"^\+\+\+ b/i18n/{cosmic}(?:-\w+)?/"),
    # The apps' tests (they also check that each language of i18n.rs has
    # its line) and what the image build copies for them
    ("build_files/first_steps/src/quick_tests.rs", r'^\s*\("{site}", "{code}", \'.\', \'.\'\),'),
    ("build_files/first_steps/src/quick_tests.rs", r'^\s*"{code}",\n\s*&\['),
    ("build_files/first_steps/src/overview_search_tests.rs", r'^\s*\("{code}", "[^"]+", "[^"]+"\),'),
    ("Containerfile.helpers", r"^COPY website/guide/{site}/start\.txt "),
    # The live session's keyboards and countries
    ("build_files/first_steps/src/live_locale.rs", r'^\s*"{code}" => &\['),
    ("build_files/first_steps/src/live_locale.rs", r'^\s*"[A-Z" |]+ => "{code}",'),
    ("build_files/32-app-translations.sh", r"\bComment\[{code}\]=\w"),
    # The search of the guide: the little words of a question, and its tests
    ("website/site.js", r'^\s*"?{cosmic}"?: "[^"]+",'),
    ("tests/site-search.json", r'^  "{cosmic}": \['),
    # The website's words that differ from the apps' ones
    ("tests/check-translations.py", r'^\s*"{site}": r"'),
]
# Lines that list the languages: (file, how to find the line, as a regular
# expression). Each language is in each line found
LISTS = [
    ("build_files/99-tests.sh", r"^for locale in .*\bfr_FR\b"),
    ("build_files/app_translations/apply.py", r"^LANGUAGES = "),
    ("build_files/english_only.py", r"^LANGUAGES = "),
    ("build_files/first_steps/sky/make.py", r"^LANGS = "),
    ("build_files/first_steps/src/sky_data.rs", r"^const NAME_LANGUAGES\b"),
    ("build_files/first_steps/sky/towns.txt", r"^# countries: code, then the name in "),
    ("iso_files/configure_live_iso.sh", r"--set languages '"),
]

problems = []
for code in LINGUAS:
    name = names(code)
    for pattern in FILES:
        if not (ROOT / pattern.format(**name)).exists():
            problems.append(f"{pattern.format(**name)}: missing")
    for file, pattern in LINES:
        if not re.search(pattern.format(**name), (ROOT / file).read_text(), re.M):
            problems.append(f"{file}: no line for {code}")
    for file, pattern in LISTS:
        lines = [line for line in (ROOT / file).read_text().splitlines() if re.search(pattern, line)]
        if not lines:
            problems.append(f"{file}: the list of languages is gone ({pattern})")
        for line in lines:
            if not re.search(rf"\b{name['short']}(?:[_-][A-Za-z]+)?\b", line):
                problems.append(f"{file}: {code} missing in {line.strip()[:70]!r}")

# The texts that our patches add to COSMIC: each English one is in every
# language, with the same variables
for file in sorted((ROOT / "build_files").glob("*/*.patch")):
    texts = {}
    language = None
    for line in file.read_text().splitlines():
        if line.startswith("+++ "):
            found = re.search(r"/i18n/([\w-]+)/\w+\.ftl$", line)
            language = found and found[1]
        elif language and (found := re.match(r"\+([a-z][a-z0-9-]*) = (.*)", line)):
            texts.setdefault(language, {})[found[1]] = set(re.findall(r"\$\w+", found[2]))
    for code in LINGUAS if texts else []:
        cosmic = names(code)["cosmic"]
        for text, variables in texts["en"].items():
            if not any(ours.get(text) == variables for language, ours in texts.items()
                       if re.fullmatch(rf"{cosmic}(-\w+)?", language)):
                problems.append(f"{file.relative_to(ROOT)}: no {text} in {code}")

# Launchers: a key translated in French is translated in every language
for file in sorted([*(ROOT / "system_files").rglob("*.desktop"), *(ROOT / "iso_files").rglob("*.desktop")]):
    text = file.read_text()
    for key in sorted(set(re.findall(r"^(\w+)\[fr\]=", text, re.M))):
        for code in LINGUAS:
            if not re.search(rf"^{key}\[{code}\]=", text, re.M):
                problems.append(f"{file.relative_to(ROOT)}: no {key}[{code}]")
# Password prompts: each French text is in every language
for file in sorted((ROOT / "system_files").rglob("*.policy")):
    text = file.read_text()
    french = len(re.findall(r'xml:lang="fr"', text))
    for code in LINGUAS:
        if len(re.findall(rf'xml:lang="{code}"', text)) != french:
            problems.append(f"{file.relative_to(ROOT)}: not every text in {code}")
# The note on a backup drive: one part for each language, English first
note = APPS / "src/backup_read_me.txt"
parts = note.read_text().split("\n----\n")
if len(parts) != len(LINGUAS) + 1:
    problems.append(f"{note.relative_to(ROOT)}: {len(parts)} parts for {len(LINGUAS) + 1} languages")

for problem in problems:
    print(problem)
print(f"languages: {len(LINGUAS)} languages, {len(problems)} problem(s) found")
sys.exit(1 if problems else 0)
