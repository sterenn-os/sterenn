#!/usr/bin/env python3
"""Checks the pages that website/render.py writes. Every link to a page or a
part ("#updates") leads to one that exists, from the image's programs too
("?" of Tools and the apps, tours, guide launcher, terminal tips), in every
language. A language menu's entry has its language's name and leads to the
same page in it. In every language, a page has the same parts (id), the same
commands, and as many paragraphs, notes, steps, list items, links, pictures
and titles: a line missing in one shows there. Every picture has an alt text,
empty when it says no more than the text beside it. One described on a page is
described as in the guide.

website/build.sh checks the images. Run by tests/lint.sh.
"""
import re
import sys
from collections import Counter
from html.parser import HTMLParser
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "website"))
import render  # noqa: E402

sys.path.insert(0, str(ROOT / "website/guide"))
import build as guide  # noqa: E402

ADDRESS = "https://sterenn-os.org/"
# The folders of the languages ("" is English, at the root), and each
# language's name in the language menu, with its folder
LANGUAGES = [lang.prefix for lang in render.languages().values()]
LANGUAGE_NAMES = {lang.code: (lang.name, lang.prefix) for lang in render.languages().values()}
# Files the build adds or copies (website/build.sh checks the images)
ASSETS = re.compile(r"\.(css|js|svg|webp|png|jpe?g|gif|ico|woff2?|xml|txt|json)$")
# Where the programs of the image write addresses of the site
PROGRAMS = ["build_files", "system_files"]
# What a page holds the same number of in every language
SAME = ("h1", "h2", "h3", "h4", "p", "p note", "p note warn", "ol", "ul", "li", "details", "tr", "pre", "code", "a",
        "img")
# The names that the commands give as examples, by the English one
EXAMPLES = {
    "NAME": ("NAAM", "NAZWA", "NOM", "NOMBRE", "NOME"),
    "home": ("casa", "dom", "maison", "thuis", "zuhause"),
    "Leas-laptop": ("Laptop-Lucji", "Leas-Laptop", "Notebook-da-Lea", "Portable-de-Lea", "Portatil-de-Lea",
                    "Portatile-di-Lea"),
}
PROGRAM_FILES = re.compile(r"\.(rs|sh|toml|txt|desktop|json|just|py|policy)$")


def command(text):
    """A command without its comments, its example names in English"""
    text = re.sub(r"(?m)(^|\s)#.*", "", text)
    for english, others in EXAMPLES.items():
        text = re.sub(rf"\b({'|'.join(others)})\b", english, text)
    return " ".join(text.split())


class Page(HTMLParser):
    """The parts (id) and the links of a page."""

    def __init__(self, text):
        super().__init__(convert_charrefs=True)
        self.ids = set()
        self.links = []
        # How many of each tag, alone and with its class
        self.tags = Counter()
        # What each <code> holds
        self.code = []
        self.in_code = False
        # The lines of the pictures without an alt attribute
        self.no_alt = []
        # The guide's pictures: (name, alt text, line)
        self.pictures = []
        # The language menu's entries: (hreflang, href, name, line)
        self.languages = []
        self.in_language = False
        self.in_menu = False
        self.feed(text)

    def handle_starttag(self, tag, attrs):
        attrs = dict(attrs)
        # (the line that says in which language the pictures are is the
        # translations' own)
        if attrs.get("class") != "shots-lang":
            self.tags[tag] += 1
        self.tags[f"{tag} {attrs.get('class')}"] += 1
        if tag == "code":
            self.code.append("")
            self.in_code = True
        if tag == "img" and "alt" not in attrs:
            self.no_alt.append(self.getpos()[0])
        if attrs.get("id"):
            self.ids.add(attrs["id"])
        picture = re.search(r"img/guide/([a-z0-9-]+)\.webp", attrs.get("src") or "")
        if tag == "img" and picture:
            self.pictures.append((picture[1], attrs.get("alt", ""), self.getpos()[0]))
        if tag in ("a", "link") and attrs.get("href"):
            self.links.append((attrs["href"], self.getpos()[0]))
        if tag == "details" and "lang" in (attrs.get("class") or "").split():
            self.in_menu = True
        if tag == "a" and attrs.get("hreflang") and self.in_menu:
            self.languages.append([attrs["hreflang"], attrs.get("href", ""), "", self.getpos()[0]])
            self.in_language = True

    def handle_data(self, data):
        if self.in_language:
            self.languages[-1][2] += data
        if self.in_code:
            self.code[-1] += data

    def handle_endtag(self, tag):
        if tag == "a":
            self.in_language = False
        if tag == "code":
            self.in_code = False
        if tag == "details":
            self.in_menu = False


def main():
    pages = {path: Page(text) for path, text in sorted(render.render(render.languages()).items())}
    errors = []

    def target(folder, link):
        """The page and the part a link leads to, from a page's folder
        ("fr/docs/"): (page, part), or None for what is not a page of the
        site. The page is "" when it does not exist."""
        if link.startswith(ADDRESS):
            folder, link = "", link[len(ADDRESS):]
        elif re.match(r"[a-zA-Z][a-zA-Z0-9+.-]*:|//|@", link):
            # Another site, mailto:, or a placeholder the build fills (@ISO_URL@)
            return None
        link, _, part = link.partition("#")
        link = link.partition("?")[0]
        if ASSETS.search(link):
            return None
        parts = []
        for name in (folder + link).split("/"):
            if name == "..":
                if not parts:
                    return ("", part)
                parts.pop()
            elif name not in ("", "."):
                parts.append(name)
        path = "/".join(parts)
        if not path.endswith(".html"):
            path = f"{path}/index.html".lstrip("/")
        return (path if path in pages else "", part)

    def check(where, folder, link):
        if link.startswith("//"):
            errors.append(f"{where}: {link} leads to another site, or nowhere")
        found = target(folder, link)
        if found is None:
            return
        page, part = found
        if not page:
            errors.append(f"{where}: {link} leads to no page of the site")
        elif part and part not in pages[page].ids:
            errors.append(f"{where}: {link} leads to a part (#{part}) that {page} does not have")

    links = 0
    for name, page in pages.items():
        folder = name.rpartition("/")[0]
        folder = f"{folder}/" if folder else ""
        for link, line in page.links:
            links += 1
            check(f"{name}:{line}", folder, link)

    # The language menus: the same page, in the language each entry names
    for name, page in pages.items():
        folder = name.rpartition("/")[0]
        folder = f"{folder}/" if folder else ""
        language = next((lang for lang in LANGUAGES[1:] if name.startswith(lang)), "")
        for hreflang, link, shown, line in page.languages:
            where = f"{name}:{line}"
            own_name, own_folder = LANGUAGE_NAMES.get(hreflang, (None, None))
            if own_name is None:
                errors.append(f"{where}: unknown language {hreflang}")
                continue
            if shown.strip() != own_name:
                errors.append(f"{where}: the {hreflang} entry reads “{shown.strip()}”, not “{own_name}”")
            found = target(folder, link)
            # (the page of an address that has none: to each language's home)
            wanted = own_folder + ("index.html" if name == "404.html" else name[len(language):])
            if found and found[0] != wanted:
                errors.append(f"{where}: the {hreflang} entry leads to {found[0] or link}, not {wanted}")

    for name, page in pages.items():
        language = next((lang for lang in LANGUAGES[1:] if name.startswith(lang)), "")
        errors += [f"{name}:{line}: a picture without an alt text" for line in page.no_alt]
        english = pages.get(name[len(language):]) if language else None
        if english is None:
            continue
        for tag in SAME:
            if page.tags[tag] != english.tags[tag]:
                errors.append(f"{name}: {page.tags[tag]} <{tag}>, {english.tags[tag]} on the English page")
        # (a sentence may give its commands in another order)
        here, there = (Counter(map(command, one.code)) for one in (page, english))
        errors += [f"{name}: the command “{text}” is not on the English page (a translated example name goes in EXAMPLES, "
                   "tests/check-site-links.py)" for text in here - there]
        errors += [f"{name}: no command “{text}”, which the English page has" for text in there - here]
        for part in sorted(english.ids - page.ids):
            errors.append(f"{name}: no part #{part}, which the English page has")
        for part in sorted(page.ids - english.ids):
            errors.append(f"{name}: part #{part} is not on the English page")

    described = {}
    for path in sorted((ROOT / "website/guide/en").glob("*.txt")):
        for line in path.read_text(encoding="utf-8").splitlines():
            if line.startswith("!shot "):
                name, alt, _ = (part.strip() for part in line[6:].split(" | "))
                described[name] = guide.typographic(alt, "en")
    for name, page in pages.items():
        if "docs/" in name or any(name.startswith(lang) for lang in LANGUAGES[1:]):
            continue
        for picture, alt, line in page.pictures:
            if picture in described and not alt.startswith("Screenshot: ") and alt != described[picture]:
                errors.append(f"{name}:{line}: {picture} is described otherwise in the guide: "
                              f"“{described[picture]}”")

    # The programs: addresses written in full, and the pages the apps open
    # in the session language (open_guide("docs/kids/#for-you"), the tours'
    # install_url())
    opened = 0
    files = [
        path
        for top in PROGRAMS
        for path in sorted((ROOT / top).rglob("*"))
        if path.is_file() and (PROGRAM_FILES.search(path.name) or "/usr/bin/" in path.as_posix()
                               or "/usr/libexec/" in path.as_posix())
    ]
    for path in files:
        try:
            text = path.read_text(encoding="utf-8")
        except UnicodeDecodeError:
            continue
        where = path.relative_to(ROOT).as_posix()
        for number, line in enumerate(text.splitlines(), 1):
            for link in re.findall(re.escape(ADDRESS) + r"[A-Za-z0-9/_#.-]*", line):
                opened += 1
                check(f"{where}:{number}", "", link)
            if path.suffix != ".rs":
                continue
            for link in re.findall(r'"((?:docs|install|why|screenshots)/[A-Za-z0-9/_#-]*)"', line):
                for language in LANGUAGES:
                    opened += 1
                    check(f"{where}:{number}", language, link)
            # install_url("disk"): a step of the install guide
            for step in re.findall(r'install_url\("([a-z0-9-]+)"\)', line):
                for language in LANGUAGES:
                    opened += 1
                    check(f"{where}:{number}", language, f"install/#{step}")

    for error in errors:
        print(error, file=sys.stderr)
    print(f"website: {len(pages)} pages, {links} links, {opened} addresses in the programs, "
          f"{len(errors)} errors")
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
