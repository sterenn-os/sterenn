#!/usr/bin/python3
"""The apps for children that "Add a child account" offers are on Flathub,
rated, and for no age above LIMIT.

Reads the list of parental_kids.rs and the table of ages of
parental_ages.rs, and Flathub's catalog as Flatpak keeps it
(appstream.xml.gz, after `flatpak update --appstream`).

Usage: tests/check-kids-apps.py <appstream.xml.gz>
Run by check-app-sources.yml, tried by tests/check-scripts.sh."""

import gzip
import pathlib
import re
import sys
import xml.etree.ElementTree as ElementTree

SOURCES = pathlib.Path(__file__).resolve().parent.parent / "build_files/first_steps/src"
# One list for every child: what a first school year may use
LIMIT = 6


def rows(file, start):
    """The text of a Rust constant's list"""
    text = (SOURCES / file).read_text()
    return re.search(rf"{start}.*?= &\[(.*?)^\];", text, re.S | re.M)[1]


def kids_apps():
    return re.findall(r'\(\s*"([\w.-]+)",', rows("parental_kids.rs", r"const KIDS_APPS"))


def ages():
    """{attribute: the age for none, mild, moderate, intense}"""
    return {name: [int(age) for age in values.split(",")]
            for name, values in re.findall(r'\("([\w-]+)", \[([\d, ]+)\]\)',
                                           rows("parental_ages.rs", r"const AGES"))}


def ratings(catalog, wanted):
    """{app: its content rating, None without one}"""
    found = {}
    with gzip.open(catalog) as file:
        for _, component in ElementTree.iterparse(file):
            if component.tag != "component":
                continue
            app = (component.findtext("id") or "").removesuffix(".desktop")
            if app in wanted:
                found[app] = component.find("content_rating")
            component.clear()
    return found


def main(catalog):
    apps, table = kids_apps(), ages()
    levels = ["none", "mild", "moderate", "intense"]
    found = ratings(catalog, apps)
    problems = []
    for app in apps:
        rating = found.get(app)
        if app not in found:
            problems.append(f"Flathub has no {app}")
        elif rating is None:
            problems.append(f"{app} has no age rating on Flathub")
        else:
            asked = {item.get("id"): table[item.get("id")][levels.index(item.text.strip())]
                     for item in rating if item.get("id") in table}
            age = max(asked.values(), default=0)
            print(f"{app}: {age}+")
            if age > LIMIT:
                why = ", ".join(name for name, value in asked.items() if value > LIMIT)
                problems.append(f"{app} is for {age} and over ({why})")
    for problem in problems:
        print(f"::error::Apps for children: {problem}")
    return 1 if problems or not apps else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1]))
