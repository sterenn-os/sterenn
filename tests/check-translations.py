#!/usr/bin/python3
"""Checks the apps' translations beyond each program's own `--check`:
- Every tr("...") and tr_n text is in the template of each program that
  compiles it, once, and once in each translation.
- A text two programs share reads the same in both.
- English, French and Italian use ’, French a no-break space before ? ! : ;
  and inside « », no space before "…", launchers, prompts and tips included.
- A translation keeps the places its text fills ({}, {name}), its numbers
  (the guide's too) and the keys' names, is not twice as long, one "you".
- A text shown on one line in a narrow place fits there (ONE_LINE).
- A thing keeps its name (NAMED), the website's too. No text has a ";".
- The English texts have no British spelling.
Run by tests/lint.sh."""

import pathlib
import re
import sys

TEST_MODULE = re.compile(r"#\[cfg\(test\)\]\s*mod\s+\w+\s*\{")

CRATE = pathlib.Path(__file__).resolve().parent.parent / "build_files/first_steps"
# Each program: its source root and its template
PROGRAMS = {
    "src/main.rs": "po/sterenn-tour.pot",
    "src/tools.rs": "po/tools/sterenn-tools.pot",
    "src/parental.rs": "po/parental/sterenn-parental-controls.pot",
    "src/parental_daemon.rs": "po/parental/sterenn-parental-controls.pot",
    "src/sky.rs": "po/sky/sterenn-sky.pot",
    "src/capsule.rs": "po/capsule/sterenn-capsule.pot",
    "src/downloads.rs": "po/downloads/sterenn-downloads.pot",
    "src/downloads_engine.rs": "po/downloads/sterenn-downloads.pot",
    "src/boot_names.rs": "po/boot/sterenn-boot-names.pot",
}
TR = re.compile(r'\btr\(\s*"((?:[^"\\]|\\.)*)"\s*\)', re.S)
# Any text of a source file
STRING = re.compile(r'"((?:[^"\\]|\\.)*)"', re.S)
# A counted text: tr_n("{} app", "{} apps", n), its two English texts
TR_N = re.compile(r'\btr_n\(\s*"((?:[^"\\]|\\.)*)"\s*,\s*"((?:[^"\\]|\\.)*)"\s*,', re.S)
# Its start, for a text chosen inside: tr(if day == today { "a" } else { "b" }),
# tr(match step { "disk" => "a", _ => "b" }). Then what is in it, and what is
# only compared with ("disk")
TR_START = re.compile(r"\btr\(")
CODE_OR_STRING = re.compile(r'"(?:[^"\\]|\\.)*"|[()]', re.S)
COMPARED = re.compile(r'[=!]=\s*"(?:[^"\\]|\\.)*"|"(?:[^"\\]|\\.)*"(?=\s*(?:=>|\|(?!\|)|if\b))', re.S)
# A module declaration, with the file named by #[path = "..."] when it has one
MOD = re.compile(
    r'^\s*(?:#\[path\s*=\s*"([^"]+)"\]\s*)?(?:pub(?:\([^)]*\))?\s+)?mod\s+(\w+)\s*;', re.M
)
# The modules a program takes from the libraries the programs share
# (sterenn_apps: lib.rs, sterenn_core: core.rs): `use sterenn_apps::{a, b};`,
# `use sterenn_core::a::...;`, and the modules those use (crate::a)
SHARED_LIST = re.compile(r"\bsterenn_(?:apps|core)::\{([^}]*)\}")
SHARED_ONE = re.compile(r"\b(?:sterenn_(?:apps|core)|crate)::(\w+)")
# One line of a .po file: its keyword (msgid, msgid_plural, msgstr,
# msgstr[1]...) and its quoted text, or a continuation line (no keyword)
PO_LINE = re.compile(r'^(?:(msgid|msgid_plural|msgstr(?:\[\d+\])?) )?"((?:[^"\\]|\\.)*)"$')
# The catalogs of one language, by program
CATALOGS = {
    "tour": "po/{}.po",
    "tools": "po/tools/{}.po",
    "parental": "po/parental/{}.po",
    "sky": "po/sky/{}.po",
    "capsule": "po/capsule/{}.po",
    "downloads": "po/downloads/{}.po",
    "boot": "po/boot/{}.po",
}
# Shared texts that may read differently in some programs, on purpose:
# (text, language): the programs whose translation differs, alike among them
SHARED_EXCEPTIONS = {
    # The tour's "Back" goes to the previous step of a wizard (Précédent).
    # The other apps' goes back to their main page (Retour)
    ("Back", "fr"): {"tour"},
    # The tour invites to try (imperative). The Tools menus name an action
    # (infinitive), like every other entry there
    ("Lock the screen", "it"): {"tour"},
    ("Take a screenshot", "it"): {"tour"},
    # A star not seen yet (Tonight's sky), a linked computer (Parental
    # controls): a different gender
    ("Not seen yet", "pl"): {"parental"},
}
# Parental controls links two computers of the home, Tools links a phone:
# two words in some languages
for _text, _langs in {
    "Link": ["de", "fr", "pt_BR"],
    "Link…": ["de", "fr", "pt_BR"],
    "Unlink": ["pt_BR"],
    "Unlink…": ["pt_BR"],
    "Unlink “{}”?": ["pt_BR"],
    # More screen time, not more of a list
    "{} more": ["nl", "pl", "pt_BR"],
}.items():
    for _lang in _langs:
        SHARED_EXCEPTIONS[(_text, _lang)] = {"parental"}
# Tonight's sky and Capsule of the day say du / tu, the other windows Sie /
# vous: the failure card's texts that speak to the person (failure.rs)
for _text in [
    "No internet connection. Connect to a network, then try again. Nothing was changed.",
    "The disk is full ({} free). Free up space with Control Center, then try again.",
    "The server does not answer. Try again in a few minutes.",
    "The report opens in your browser, filled in: the Sterenn OS version, the hardware and this "
    "error. No files or personal data. You read it before sending it. Write in your own language. "
    "Sending needs a GitHub account.",
]:
    for _lang in ["de", "fr"]:
        SHARED_EXCEPTIONS[(_text, _lang)] = {"sky", "capsule"}
STRAIGHT_APOSTROPHE = re.compile(r"(?<=[^\W\d_]|})'(?=[^\W_])")
# A space that can break a line before French ? ! : ; or inside « »
FRENCH_SPACE = re.compile(r" [?!:;»]|« ")
# A place the app fills: {} or {name}
FILLED = re.compile(r"\{[a-z]*\}")
# A number, its thousands apart or not ("6,000", "6 000"), a decimal, a time
NUMBER = re.compile(r"\d+(?:[.,:\u202f\u00a0 ]\d{3}(?!\d))*(?:[.,:]\d+)?")
# ... not in what is filled, an address or a code: nobody reads those as text
NOT_SAID = re.compile(r"\{#[\w-]*|\{[^}|]*\}|https?://\S+|`[^`]*`|\]\([^)]*\)")
# Texts whose numbers a language writes in another way: (text, language)
OTHER_NUMBERS = {
    # "one more", spelled out
    ("1 more to reach Polaris.", "de"), ("1 more to reach Polaris.", "fr"),
    ("1 more to complete the Little Bear.", "de"), ("1 more to complete the Little Bear.", "fr"),
    # The hour alone
    ("{}:00", "de"), ("{}:00", "fr"), ("{}:00", "pt_BR"),
    # "six billion kilometres" is 6000 millones
    ("See the tiny dot in the ray of light? It is the Earth, photographed in 1990 by the Voyager 1 "
     "probe from 6 billion kilometers away.", "es"),
    # Its example of a site is g1.com.br
    ("For example wikipedia.org", "pt_BR"),
    ("This address does not look right. Type it as in the address bar, for example wikipedia.org.", "pt_BR"),
    # The guide's example of a keyboard is ABNT2
    ("2. Under **Input Sources**, click **Add input source**, then pick your keyboard, for example "
     "*French (Switzerland)*.", "pt_BR"),
}
# A percent sign: after a no-break space in these languages, else none
PERCENT = {"de": "\u00a0%", "es": "\u00a0%", "fr": "\u00a0%"}
# A text shown keeps to two sentences rather than one with a ";" (an HTML
# name, &nbsp;, and code do not count)
SEMICOLON = re.compile(r"(?:&#?\w+;|`[^`]*`|<code>.*?</code>)|(;)")
# A translation longer than this, and than twice its text, does not fit where
# the text does (search words, written without a capital, are not shown)
LONG = 90
# The formal "you", in the languages whose texts all say the familiar one
FORMAL = {
    "es": r"\b[Uu]sted(?:es)?\b",
    "it": r"\bLei\b",
    "nl": r"\bU\b|\b[Uu]w\b|(?<![}\d] )\bu\b",
    "pl": r"\b(?:Pan|Pani|Pana|Panu|Państw\w*)\b",
    "pt_BR": r"\b[Oo] senhor\b|\b[Aa] senhora\b",
}
# German and French have both: Sie / vous, and du / tu in the windows a child
# opens. Never both in one text, and never the first in these programs, nor
# in what these modules of the others say to a child
FAMILIAR_PROGRAMS = {"sky", "capsule"}
FAMILIAR_MODULES = [
    "tour_child", "missions", "missions_data", "missions_progress", "missions_view",
    "parental_agent", "parental_ask", "parental_told",
]
# Read by adults and by children: neither the formal "you" nor the familiar one
SHARED_MODULES = ["quick", "board", "board_view"]
# (in German, "Sie" at the start of a sentence can be "they")
POLITE = {"de": r"\b\w+en Sie\b|\bIhnen\b|(?<=[\w,] )(?:Sie|Ihre?[nmrs]?)\b", "fr": r"\b(?:[Vv]ous|[Vv]otre|[Vv]os)\b"}
FAMILIAR = {"de": r"\b(?:[Dd]u|[Dd]ich|[Dd]ir|[Dd]eine?[nmrs]?)\b", "fr": r"\b(?:[Tt]u|[Tt]oi|[Tt]es|[Tt]on)\b"}
ANY_YOU = {"de": rf"{POLITE['de']}|\bIhr\w*\b|{FAMILIAR['de']}", "fr": rf"{POLITE['fr']}|{FAMILIAR['fr']}"}
# A thing that a text names keeps its name: {its English name: each language's}
# (the "Screen time" tab has a short one where the whole does not fit)
NAMED = {
    r"\bpasswords?\b": {
        "de": r"passw[oö]rt|\bPIN\b", "es": "contraseña", "fr": "mots? de passe", "it": "password",
        "nl": "wachtwoord", "pl": "has[elł]|haśle", "pt_BR": "senha",
    },
    r"\blogin screen\b": {
        "de": "anmeldebildschirm", "es": "pantalla de inicio de sesión", "fr": "écran de connexion",
        "it": "schermata di accesso", "nl": "aanmeldscherm", "pl": r"ekran\w* logowania", "pt_BR": "tela de login",
    },
    r"\bpublishers?\b": {
        "de": "herausgeber", "es": "editor", "fr": "éditeur", "it": "editor", "nl": "uitgever", "pl": "wydawc",
        "pt_BR": "editor",
    },
    r"\bscreen time\b": {
        "de": "bildschirmzeit", "es": r"tiempos? de pantalla|^tiempo$|\*\*tiempo\*\*", "fr": "temps d[’']écran",
        "it": r"temp[oi] di utilizzo|^tempo$|\*\*tempo\*\*", "nl": "schermtijd", "pl": r"czas\w* ekranow", "pt_BR": "tempos? de tela",
    },
}
# British spellings: the English texts are in American English
BRITISH = re.compile(
    r"\b(?:(?:colou|favou|behaviou|neighbou|honou|humou|flavou)r\w*|(?:cent|met|lit|theat|fib)res?|centred"
    r"|\w*(?:organ|recogn|custom|personal|synchron|optim|summar|minim|maxim|initial|normal|real|visual)is(?:e[ds]?|ing|ation)"
    r"|(?:analy|paraly)s(?:e[ds]|ing)|(?:cancel|travel|label|model|signal)l(?:ed|ing)|catalogues?|programmes?"
    r"|licences?|defences?|grey\w*|tyres?|whilst|jewellery|artefacts?|learnt|spelt)\b",
    re.IGNORECASE,
)
# The quick menu's captions, on one line: a longer one is cut with "…".
# The most characters that fit in every language ({} counted as 2). Tools
# tiles are measured with the font, overview.rs's tile_captions_fit
QUICK = 42
ONE_LINE = {
    "The whole screen, a window or an area": QUICK,
    "Every key on one page": QUICK,
    "Your windows stay open": QUICK,
}


def said(source):
    """(position, text) of each text that the source gives to tr and tr_n"""
    for match in [*TR.finditer(source), *TR_N.finditer(source)]:
        for text in match.groups():
            yield match.start(), text
    for start in TR_START.finditer(source):
        depth = 1
        for piece in CODE_OR_STRING.finditer(source, start.end()):
            depth += {"(": 1, ")": -1}.get(piece[0], 0)
            if depth == 0:
                break
        inside = source[start.end():piece.start()].strip()
        if not STRING.fullmatch(inside):
            for text in STRING.findall(COMPARED.sub("", inside)):
                yield start.start(), text


for _source, _texts in {
    'tr("One")': ["One"],
    'tr(if day == "one" { "Two" } else { &f("Three") })': ["Two", "Three"],
    'tr(match step { "one" | "two" => "Three", "four" if x => "Five", _ => "Six (6)" })':
        ["Three", "Five", "Six (6)"],
    'tr(name) + "One"': [],
    'tr_n("One", "Two", n)': ["One", "Two"],
}.items():
    if [text for _, text in said(_source)] != _texts:
        sys.exit(f"said() does not read {_source}")


def unescape(text):
    return re.sub(r"\\(.)", lambda m: {"n": "\n", "t": "\t"}.get(m.group(1), m.group(1)), text)


def rust_unescape(text):
    # A backslash at the end of a line joins it to the next, without the
    # next line's indentation
    text = re.sub(r"\\\n\s*", "", text)
    return unescape(text)


def entries(path):
    """The entries of a .po file, in order: (text, plural text or None,
    translations, one per form). The header is the entry with no text"""
    found = []
    entry = None
    key = None
    for line in path.read_text().splitlines():
        match = PO_LINE.match(line.strip())
        if not match:
            key = None
            continue
        keyword, text = match.groups()
        if keyword == "msgid":
            entry = {"msgid": "", "msgid_plural": None, "forms": {}}
            found.append(entry)
        if keyword:
            key = keyword
            if keyword.startswith("msgstr"):
                entry["forms"][keyword] = ""
            elif keyword == "msgid_plural":
                entry["msgid_plural"] = ""
        if entry is None or key is None:
            continue
        if key.startswith("msgstr"):
            entry["forms"][key] += text
        else:
            entry[key] += text
    return [
        (
            unescape(entry["msgid"]),
            None if entry["msgid_plural"] is None else unescape(entry["msgid_plural"]),
            [unescape(form) for form in entry["forms"].values()],
        )
        for entry in found
    ]


def msgids(path):
    """The texts a catalog defines, a counted text's plural one included"""
    ids = []
    for text, plural, _ in entries(path):
        ids.append(text)
        if plural is not None:
            ids.append(plural)
    return ids


def template(path):
    return set(msgids(path))


def translations(path):
    """{text: its translations, one per form} of a .po file, its header left
    out"""
    return {text: (plural, forms) for text, plural, forms in entries(path) if text}


def pairs(found):
    """(English text, translation) of each form: a counted text's first form
    translates its singular text, the others its plural one"""
    for text, (plural, forms) in found.items():
        for number, translation in enumerate(forms):
            yield (plural if plural is not None and number else text), translation


def numbers(text):
    """The numbers of a text, their digits alone, sorted"""
    return sorted(re.sub(r"\D", "", number) for number in NUMBER.findall(NOT_SAID.sub("", text)))


def semicolon(text):
    return any(SEMICOLON.findall(text))


# What each language writes on its keyboards: {language: {key: its name}}
KEY_NAMES = {
    po.stem: {key: name for key, name in pairs(translations(po)) if key in ("Ctrl", "Enter", "Escape", "Shift") and name != key}
    for po in (CRATE / "po").glob("*.po")
}


def wording(where, lang, text, translation, long=LONG, familiar=False):
    """What is wrong in how a translation reads: its numbers, its length, its
    signs, its keys, the way it speaks to the person"""
    if not translation:
        return
    if numbers(text) != numbers(translation) and (text, lang) not in OTHER_NUMBERS:
        yield f"{where}: not the numbers of {text!r}: {translation!r}"
    if any(sign != PERCENT.get(lang, "%") for sign in re.findall(r"(?<=[\d}])[ \u00a0\u202f]?%", translation)):
        yield f"{where}: write {PERCENT.get(lang, '%')!r} after the number: {translation!r}"
    if semicolon(translation):
        yield f"{where}: a “;”, make it two sentences: {translation!r}"
    for key, name in KEY_NAMES.get(lang, {}).items():
        if re.search(rf"\b{key}\b", translation):
            yield f"{where}: the {key} key is {name!r} there: {translation!r}"
    if len(translation) > max(long, 2 * len(text)) and text != text.lower():
        yield f"{where}: more than twice as long as {text!r}: {translation!r}"
    # (a bold word is a label it quotes)
    said = re.sub(r"\*\*.*?\*\*", "", translation)
    polite = re.search(POLITE.get(lang, "$^"), said)
    if re.search(FORMAL.get(lang, "$^"), said) or (polite and familiar):
        yield f"{where}: a formal “you”, the other texts say the familiar one: {translation!r}"
    for name, own in NAMED.items():
        if re.search(name, NOT_SAID.sub("", text), re.I) and not re.search(own[lang], NOT_SAID.sub("", translation), re.I):
            yield f"{where}: does not name the same thing as {text!r}: {translation!r}"
    if polite and re.search(FAMILIAR.get(lang, "$^"), said):
        yield f"{where}: two ways of saying “you”: {translation!r}"


errors = 0
tools_texts = template(CRATE / "po/tools/sterenn-tools.pot")
for text, most in ONE_LINE.items():
    if text not in tools_texts:
        print(f"ONE_LINE: not a text of Tools any more: {text!r}")
        errors += 1
    elif len(text.replace("{}", "99")) > most:
        print(f"ONE_LINE: longer than {most} characters, cut on screen: {text!r}")
        errors += 1
for po in sorted(CRATE.glob("po/**/*.po*")):
    seen = set()
    for text in msgids(po):
        if text and text in seen:
            print(f"{po.relative_to(CRATE)}: defined twice: {text!r}")
            errors += 1
        seen.add(text)
        if po.suffix == ".pot" and semicolon(text):
            print(f"{po.relative_to(CRATE)}: a “;”, make it two sentences: {text!r}")
            errors += 1
        if po.suffix == ".pot" and BRITISH.search(text):
            print(f"{po.relative_to(CRATE)}: a British spelling: {text!r}")
            errors += 1
        if po.suffix == ".pot" and STRAIGHT_APOSTROPHE.search(text):
            print(f"{po.relative_to(CRATE)}: straight apostrophe, use ’: {text!r}")
            errors += 1


def said_by(modules):
    """The texts written in these modules"""
    sources = [(CRATE / f"src/{name}.rs").read_text() for name in modules]
    return {rust_unescape(text) for source in sources for text in STRING.findall(source)}


said_to_children = said_by(FAMILIAR_MODULES)
said_to_everyone = said_by(SHARED_MODULES)
languages = sorted(po.stem for po in CRATE.glob("po/*.po"))
for lang in languages:
    catalogs = {
        name: translations(CRATE / pattern.format(lang))
        for name, pattern in CATALOGS.items()
        if (CRATE / pattern.format(lang)).exists()
    }
    for name, found in catalogs.items():
        where = CATALOGS[name].format(lang)
        for text, translation in pairs(found):
            if STRAIGHT_APOSTROPHE.search(translation):
                print(f"{where}: straight apostrophe, use ’: {translation!r}")
                errors += 1
            if lang == "fr" and FRENCH_SPACE.search(translation):
                print(f"{where}: breakable space, use a no-break space (U+00A0): {translation!r}")
                errors += 1
            if " …" in translation:
                print(f"{where}: space before …: {translation!r}")
                errors += 1
            if translation and sorted(FILLED.findall(text)) != sorted(FILLED.findall(translation)):
                print(f"{where}: not the same {{}} as {text!r}: {translation!r}")
                errors += 1
            familiar = name in FAMILIAR_PROGRAMS or text in said_to_children
            for problem in wording(where, lang, text, translation, familiar=familiar):
                print(problem)
                errors += 1
            if text in said_to_everyone and re.search(ANY_YOU.get(lang, "$^"), translation):
                print(f"{where}: a child reads it too, say it without a “you”: {translation!r}")
                errors += 1
            most = ONE_LINE.get(text) if name == "tools" else None
            if most and len(translation.replace("{}", "99")) > most:
                print(f"{where}: longer than {most} characters, cut on screen: {translation!r}")
                errors += 1
    shared = set()
    for found in catalogs.values():
        shared |= {text for text in found if sum(text in other for other in catalogs.values()) > 1}
    for text in sorted(shared):
        apart = SHARED_EXCEPTIONS.get((text, lang), set())
        for aside in (False, True):
            versions = {
                name: tuple(found[text][1])
                for name, found in catalogs.items()
                if text in found and (name in apart) == aside
            }
            if len(set(versions.values())) > 1:
                print(f"{lang}: {text!r} reads differently: {versions}")
                errors += 1
for root, pot in PROGRAMS.items():
    known = template(CRATE / pot)
    # The program's modules, and theirs (src/ is flat: a module's own
    # modules are files next to it, or the file its #[path] names), and
    # the modules of the shared libraries that it uses, and theirs
    files = [CRATE / root]
    for file in files:
        source = file.read_text()
        names = [path or f"{name}.rs" for path, name in MOD.findall(source)]
        for listed in SHARED_LIST.findall(source):
            names += [f"{name.strip()}.rs" for name in listed.split(",") if name.strip()]
        names += [f"{name}.rs" for name in SHARED_ONE.findall(source)]
        for name in names:
            module = CRATE / "src" / name
            if module.exists() and module not in files and not name.endswith("_tests.rs"):
                files.append(module)
    for file in files:
        source = file.read_text()
        # Not the unit tests (their module, not any line marked for tests)
        source = TEST_MODULE.split(source, maxsplit=1)[0]
        for start, text in said(source):
            text = rust_unescape(text)
            if text not in known:
                line = source.count("\n", 0, start) + 1
                print(f"{file.relative_to(CRATE)}:{line}: not in {pot}: {text!r}")
                errors += 1
# The translated texts of the launchers and the password prompts, installed
# or on the live ISO (Keywords stay as people type them: a search with '
# finds them)
SYSTEM_TEXT = re.compile(
    r'^(?:Name|GenericName|Comment)\[[a-z]{2}(?:_[A-Z]{2})?\]=(.*)$|xml:lang="[a-z]{2}(?:_[A-Z]{2})?">([^<]*)<', re.M
)
ROOT = CRATE.parent.parent
system_files = [*(ROOT / "system_files").rglob("*"), *(ROOT / "iso_files").rglob("*")]
for file in sorted(system_files):
    if file.suffix not in (".desktop", ".policy") or not file.is_file():
        continue
    for match in SYSTEM_TEXT.finditer(file.read_text()):
        text = match.group(1) or match.group(2) or ""
        if STRAIGHT_APOSTROPHE.search(text):
            print(f"{file.relative_to(ROOT)}: straight apostrophe, use ’: {text!r}")
            errors += 1
# The tips the terminal shows and its message about a missing command, in
# every language
SHARE = ROOT / "system_files/usr/share/sterenn"
for texts in sorted([*SHARE.glob("tips/*.txt"), *SHARE.glob("command-not-found/*.txt")]):
    for number, line in enumerate(texts.read_text().splitlines(), 1):
        if texts.stem != "en" and STRAIGHT_APOSTROPHE.search(line):
            print(f"{texts.relative_to(ROOT)}:{number}: straight apostrophe, use ’")
            errors += 1
        if texts.stem == "fr" and FRENCH_SPACE.search(line):
            print(f"{texts.relative_to(ROOT)}:{number}: breakable space, use a no-break space")
            errors += 1
# The website in each language, its pages (website/render.py) and the
# guide's sources: one thing has one name, the apps' own, and a list item
# has no ";"
SITE = CRATE.parent.parent / "website"
SITE_PAGES = ["index.html", "install/index.html", "screenshots/index.html", "why/index.html", "apps/index.html",
              "legal/index.html"]
TWINS = {
    "fr": r"\b(?:[Ll]e|[Cc]e|[Dd]u|[Aa]u|[Uu]n|[Tt]on|[Ss]on) tour\b",  # la visite
    "de": r"\bLayout\b",  # Anordnung
    # el recorrido, la terminal, tiempo de pantalla
    "es": r"\b(?:[Ll]a|[Uu]na) visita\b|\b(?:[Ee]l|[Uu]n) terminal\b|\btiempos? de uso\b",
    "it": r"\b(?:[Ll]a|[Uu]na) visita\b|\btempo d(?:i |[’'])uso\b",  # il tour, tempo di utilizzo
    "pt-br": r"(?i)\bpen drive\b",  # pendrive
    # videokaart, kinderaccount, VPN
    "nl": r"\b[Gg]rafische kaart|\b[Kk]indaccount|\bvpn\b",
    "pl": r"\bkod(?:u|em)? rodzica\b|\b\d+ godz\.",  # kod rodzicielski, 2 h
}
sys.path.insert(0, str(SITE))
import render  # noqa: E402

for po in sorted((SITE / "i18n").glob("*.po")):
    lang = po.stem.replace("-br", "_BR")
    texts = translations(po)
    for text in filter(BRITISH.search, texts if lang == "fr" else []):
        print(f"website: a British spelling: {text!r}")
        errors += 1
    for text, translation in pairs(texts):
        if lang == "fr" and FRENCH_SPACE.search(translation):
            print(f"{po.relative_to(ROOT)}: breakable space, use a no-break space: {translation!r}")
            errors += 1
        for problem in wording(po.relative_to(ROOT), lang, text, translation):
            print(problem)
            errors += 1


def guide_lines(page):
    """The lines of a guide page after its header (title, lead...)"""
    return page.read_text().partition("\n\n")[2].split("\n")


for page in sorted((SITE / "guide/en").glob("*.txt")):
    for line in filter(BRITISH.search, page.read_text().split("\n")):
        print(f"{page.relative_to(ROOT)}: a British spelling: {line[:200]!r}")
        errors += 1
    for line in filter(semicolon, guide_lines(page)):
        print(f"{page.relative_to(ROOT)}: a “;”, make it two sentences: {line[:200]!r}")
        errors += 1
    for folder in sorted(SITE.glob("guide/*/")):
        translated = folder / page.name
        if folder.name == "en" or not translated.exists():
            continue
        where, lines, own = translated.relative_to(ROOT), guide_lines(page), guide_lines(translated)
        if len(lines) != len(own):
            print(f"{where}: {len(own)} lines after its header, the English page has {len(lines)}")
            errors += 1
            continue
        lang = folder.name.replace("-br", "_BR")
        for text, translation in zip(lines, own):
            # (a page may say more in a language: what a screen in English asks)
            for problem in wording(where, lang, text, translation, long=1000, familiar=page.name == "kids.txt"):
                print(problem[:300])
                errors += 1
site_langs = render.languages()
rendered = render.render(site_langs)
for lang in site_langs.values():
    files = [(f"{lang.prefix}{page}", rendered[f"{lang.prefix}{page}"]) for page in SITE_PAGES]
    files += [(file.relative_to(SITE.parent).as_posix(), file.read_text())
              for file in sorted((SITE / "guide" / lang.folder).glob("*.txt"))]
    for where, text in files:
        if where.endswith(".html"):
            items = re.findall(r"<li\b[^>]*>(.*?)</li>", text, re.S)
            items = [re.sub(r"<(pre|code)>.*?</\1>|<[^>]+>|&#?\w+;", "", item, flags=re.S) for item in items]
            text = re.sub(r"<[^>]+>", " ", text)
        else:
            items = [re.sub(r"`[^`]*`|\]\([^)]*\)", "", line) for line in text.split("\n") if line.startswith("- ")]
        for item in items:
            if ";" in item:
                print(f"{where}: \";\" in a list item: {item.strip()[:80]!r}")
                errors += 1
        if lang.folder in TWINS:
            for word in sorted(set(re.findall(TWINS[lang.folder], NOT_SAID.sub("", text)))):
                print(f"{where}: {word!r}, not the word the apps use")
                errors += 1
print(f"translations: {errors} problem(s) found")
sys.exit(1 if errors else 0)
