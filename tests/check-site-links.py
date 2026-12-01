#!/usr/bin/env python3
"""Checks the links between the pages of the website, and from the image's
programs to the website.

- Every link of a page to another page of the site, or to a part of a page
  ("#updates"), leads to a page and a part that exist. The site's own
  address written in full (the links between languages, the address given to
  search engines) is checked the same way.
- Every page of the site that a program of the image opens exists, with its
  part: the "?" buttons of Sterenn OS Tools, the tours, the Documentation
  launcher, the tips of the terminal. The apps open the page of the session
  language, so it must be there in every language.

website/build.sh checks the rest: the images, and that the pages of every
language have the same parts. Run by tests/lint.sh.
"""
import re
import sys
from html.parser import HTMLParser
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SITE = ROOT / "website"
ADDRESS = "https://sterenn-os.github.io/sterenn/"
# The folders of the languages ("" is English, at the root)
LANGUAGES = ["", "fr/", "de/", "es/", "it/", "pt-br/"]
# Files the build adds or copies (website/build.sh checks the images)
ASSETS = re.compile(r"\.(css|js|svg|webp|png|jpe?g|gif|ico|woff2?|xml|txt|json)$")
# Where the programs of the image write addresses of the site
PROGRAMS = ["build_files", "system_files"]
PROGRAM_FILES = re.compile(r"\.(rs|sh|toml|txt|desktop|json|just|py|policy)$")


class Page(HTMLParser):
    """The parts (id) and the links of a page."""

    def __init__(self, path):
        super().__init__(convert_charrefs=True)
        self.ids = set()
        self.links = []
        self.feed(path.read_text(encoding="utf-8"))

    def handle_starttag(self, tag, attrs):
        attrs = dict(attrs)
        if attrs.get("id"):
            self.ids.add(attrs["id"])
        if tag in ("a", "link") and attrs.get("href"):
            self.links.append((attrs["href"], self.getpos()[0]))
        # The page's own address, for link previews
        if tag == "meta" and attrs.get("property") == "og:url" and attrs.get("content"):
            self.links.append((attrs["content"], self.getpos()[0]))


def main():
    pages = {
        path.relative_to(SITE).as_posix(): Page(path) for path in sorted(SITE.rglob("*.html"))
    }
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
        found = target(folder, link)
        if found is None:
            return
        page, part = found
        if not page:
            errors.append(f"{where}: {link} leads to no page of the site")
        elif part and part not in pages[page].ids:
            errors.append(f"{where}: {link} leads to a part (#{part}) that website/{page} does not have")

    links = 0
    for name, page in pages.items():
        folder = name.rpartition("/")[0]
        folder = f"{folder}/" if folder else ""
        for link, line in page.links:
            links += 1
            check(f"website/{name}:{line}", folder, link)

    # The programs: addresses written in full, and the pages the apps open
    # in the session language (site_url("docs/#updates") in Tools, the
    # tours' docs_url() and install_url())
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
