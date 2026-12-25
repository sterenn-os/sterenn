#!/usr/bin/env python3
"""Checks a pull request's title, the commit's subject on main once squashed
(CONTRIBUTING.md, Changes): "Area: Summary" in the imperative mood, at most
72 characters with " (#number)", no full stop, no comparison with other
systems. It refuses the usual forms that are not an order: a past tense,
"-ing", "adds", a determiner or a number first.

In a pull request's run (GITHUB_EVENT_PATH), it checks the description too:
no comparison either, no semicolon and no word only the team understands.

Usage: check-pr-title.py TITLE [NUMBER]
       check-pr-title.py --self-test
"""

import json
import os
import re
import sys

LIMIT = 72
AREA = re.compile(r"^(?P<area>[A-Za-z0-9][^:]{0,39}): (?P<summary>\S.*)$")
# Words that start a description rather than an order ("Downloads: ten
# browsers", "CI: more retries")
DETERMINERS = {
    "a", "an", "the", "one", "two", "three", "ten", "more", "less", "fewer", "new", "every",
    "each", "all", "no", "some", "its", "their", "our", "this", "these", "that", "those",
    "better", "faster",
}
# Verbs whose base form ends like a past tense or "-ing"
BASE = {
    "bleed", "bring", "embed", "exceed", "feed", "need", "proceed", "seed", "speed", "spring",
    "string", "succeed", "swing",
}
# Verbs whose third person ("adds") or past ("added") gives the form away
# even when "-s" or "-ed" alone could be a noun's ("Settings: ...")
VERBS = {
    "add", "align", "allow", "ask", "block", "build", "bump", "change", "check", "clean",
    "close", "create", "delete", "document", "drop", "explain", "extract", "fix", "follow",
    "give", "handle", "hide", "improve", "keep", "let", "limit", "list", "load", "make",
    "mark", "merge", "move", "open", "pin", "put", "raise", "read", "reduce", "remove",
    "rename", "replace", "restore", "retry", "rewrite", "run", "save", "send", "set", "show",
    "sign", "simplify", "skip", "sort", "split", "start", "stop", "support", "take", "test",
    "track", "translate", "update", "use", "wait", "warn", "wrap", "write",
}
COMPARISON = re.compile(
    r"\bother (?:distros?|distributions?|systems?)\b"
    r"|\b(?:like|as in|as does|as do|as \w+ as|than(?: in| on)?) (?:Ubuntu|Linux Mint|Mint|Pop!_OS|Bluefin|Aurora|Bazzite"
    r"|elementary OS|Zorin OS|Fedora Workstation|Windows|macOS|ChromeOS)\b",
    re.IGNORECASE,
)

# What only the people who prepared the change can understand
INTERNAL = re.compile(r"\b(?:approved|validated) (?:mock-?ups?|boards?|spec)\b|\baudit lot\b|\blot [A-Z0-9]\b",
                      re.IGNORECASE)
# Not prose: code, comments, quotes, links
NOT_PROSE = re.compile(r"^(```|~~~).*?^\1|<!--.*?-->|`[^`\n]*`|^>.*?$|https?://\S+|&\w+;",
                       re.DOTALL | re.MULTILINE)


def third_person(word: str) -> bool:
    if word.endswith("ies") and word[:-3] + "y" in VERBS:
        return True
    if word.endswith("es") and word[:-2] in VERBS:
        return True
    return word.endswith("s") and word[:-1] in VERBS


def problems(title: str, number: int = 999) -> list[str]:
    found = []
    subject = f"{title} (#{number})"
    if len(subject) > LIMIT:
        found.append(f"{len(subject)} characters with \" (#{number})\", at most {LIMIT}: shorten it")
    if title != title.strip() or "  " in title:
        found.append("extra spaces")
    if title.rstrip().endswith("."):
        found.append("no full stop at the end")
    if re.search(r"\(#\d+\)", title):
        found.append("no \"(#number)\": GitHub adds it when it merges")
    match = AREA.match(title.strip())
    if not match:
        found.append("\"Area: Summary\", for example \"Login screen: Show one row of 4 accounts\"")
    else:
        first = re.sub(r"[^\w'-]", "", match["summary"].split()[0]).lower()
        if match["summary"][:1].islower():
            found.append(f"a capital after the colon: \"{match['area']}: "
                         f"{match['summary'][:1].upper()}{match['summary'][1:]}\"")
        if first in DETERMINERS or first[:1].isdigit():
            found.append(f"the summary starts with \"{first}\": say what the change does, with a verb (\"Add …\")")
        elif first not in BASE and (first.endswith(("ed", "ing")) or third_person(first)):
            found.append(f"\"{first}\": the imperative (\"Add\", not \"Added\", \"Adding\" or \"Adds\")")
    if ";" in title:
        found.append("no semicolon: one change, or a comma")
    if INTERNAL.search(title):
        found.append(f"\"{INTERNAL.search(title)[0]}\": words any developer understands")
    if COMPARISON.search(title):
        found.append("say what the change does, without comparing Sterenn OS with other systems")
    return found


def description_problems(body: str) -> list[str]:
    found = []
    prose = NOT_PROSE.sub(lambda part: "\n" * part[0].count("\n"), body.replace("\r\n", "\n"))
    for number, line in enumerate(prose.split("\n"), 1):
        if ";" in line:
            found.append(f"line {number}: a semicolon: two sentences or a comma read better")
        if COMPARISON.search(line):
            found.append(f"line {number}: say what the change does, without comparing Sterenn OS with other systems")
        if INTERNAL.search(line):
            found.append(f"line {number}: \"{INTERNAL.search(line)[0]}\": words any developer understands")
    return found


def self_test() -> None:
    good = [
        "Login screen: Show one row of 4 accounts",
        "CI and tests: Add network retries, an All checks gate and tests",
        "Downloads: Add ten browsers and private windows",
        "Settings: Keep the wallpaper after an update",
        "Downloads: Speed up the queue",
        "COSMIC: Update to 1.13",
        "Fedora: Move to Fedora 46 (COSMIC 1.13)",
    ]
    bad = [
        "Downloads: Ten browsers, Connect…, private windows",
        "CI: More retries",
        "Login screen: Added one row",
        "Login screen: Adds one row",
        "Login screen: show one row of 4 accounts",
        "Updates: Fixes the progress row",
        "Website: Adding a 404 page",
        "Release notes: List changes like other distributions",
        "Dock: Zoom like macOS",
        "Updates: Make them as simple as Linux Mint",
        "Apps: Fix the toasts; clean up",
        "Apps: Finish lot D",
        "Small fixes.",
        "Parental controls: Add a way to ask a parent for more time before bedtime and at night",
        "Tools: Show the version (#12)",
        "No area here",
        "Update to COSMIC 1.13",
    ]
    failed = [t for t in good if problems(t, 168)] + [t for t in bad if not problems(t, 168)]
    clear = ("Adds a check.\n\n```\nfor i in a b; do echo; done\n```\n`a; b`\n<!-- a; b -->\n"
             "> quoted; text\n\nA lot of files, R&amp;D.")
    descriptions = {clear: 0, "It works; it is tested.": 1, "Zooms like macOS.": 1,
                    "As in the approved mockup.": 1, "Fixes of lot B.": 1}
    failed += [text for text, count in descriptions.items() if len(description_problems(text)) != count]
    if failed:
        sys.exit("check-pr-title.py --self-test: wrong answer for " + ", ".join(failed))
    print("check-pr-title.py: self-test OK")


def main() -> None:
    if sys.argv[1:] == ["--self-test"]:
        self_test()
        return
    if len(sys.argv) not in (2, 3):
        sys.exit(__doc__)
    title = sys.argv[1]
    number = int(sys.argv[2]) if len(sys.argv) == 3 else 999
    found = problems(title, number)
    for problem in found:
        print(f"::error::Pull request title: {problem}")
    if found:
        print(f"Title: {title}")
    if os.environ.get("GITHUB_EVENT_NAME") == "pull_request":
        with open(os.environ["GITHUB_EVENT_PATH"], encoding="utf-8") as event:
            body = json.load(event)["pull_request"]["body"] or ""
        for problem in description_problems(body):
            print(f"::error::Pull request description, {problem}")
            found.append(problem)
    if found:
        print("The rule: CONTRIBUTING.md, Changes")
        sys.exit(1)
    print(f"Pull request title OK: {title}")


if __name__ == "__main__":
    main()
