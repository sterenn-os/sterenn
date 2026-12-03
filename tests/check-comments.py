#!/usr/bin/env python3
"""A comment stays short enough to be read: more than LIMIT lines in a row
is a page of documentation, which belongs in docs/ or in a script's --help.
A block that has to be longer (a table, a file format) says why on a line
of its own: "long comment: <reason>".
A comment describes the code as it is: words that tell its history
(HISTORY) are refused, git keeps it.

Usage: tests/check-comments.py, from the root of the repository (tests/lint.sh)
"""
import re
import subprocess
import sys

LIMIT = 12
MARK = "long comment:"
HISTORY = re.compile(r"\b(formerly|previously|the former|until now|used to be|in the past"
                     r"|(was|were) renamed|renamed from|the old (name|version|code|page|layout|way)"
                     r"|celenn|cosmic[- ]blue)\b", re.IGNORECASE)
# Not code: translations, pages, pictures, data
SKIPPED = (".po", ".pot", ".patch", ".md", ".html", ".css", ".svg", ".json",
           ".lock", ".txt", ".list", ".ftl", ".xml", ".policy")


def comment_start(path):
    return "//" if path.endswith((".rs", ".js", ".frag", ".rules")) else "#"


def blocks(path, lines):
    """The comment blocks of a file: (first line number, its lines)."""
    start = comment_start(path)
    block, first = [], 0
    for number, line in enumerate(lines + [""], 1):
        text = line.strip()
        if text.startswith(start) and not text.startswith(("#!", "#[")):
            if not block:
                first = number
            block.append(text)
        elif block:
            yield first, block
            block = []


def main():
    files = subprocess.run(["git", "ls-files"], capture_output=True, text=True,
                           check=True).stdout.splitlines()
    problems = 0
    for path in files:
        if path.endswith(SKIPPED):
            continue
        try:
            with open(path, encoding="utf-8") as source:
                lines = source.read().split("\n")
        except (UnicodeDecodeError, OSError):
            continue
        for first, block in blocks(path, lines):
            if len(block) > LIMIT and not any(MARK in line for line in block):
                print(f"{path}:{first}: a comment of {len(block)} lines, more than {LIMIT}: "
                      "shorten it, or move it to docs/ or to --help")
                problems += 1
            for number, line in enumerate(block, first):
                if match := HISTORY.search(line):
                    print(f"{path}:{number}: \"{match.group(0)}\" tells history: describe "
                          "the code as it is (git keeps the history)")
                    problems += 1
    print(f"comments: {problems} problem(s) found")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
