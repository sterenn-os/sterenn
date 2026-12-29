#!/usr/bin/env python3
"""A comment stays short enough to be read: more than LIMIT lines in a row
is a page of documentation, which belongs in docs/ or in a script's --help.
Python docstrings count too, up to their "Usage" text, which is the help.
A block that has to be longer (a table, a file format) says why on a line
of its own: "long comment: <reason>".
A comment describes the code as it is: words that tell its history
(HISTORY) are refused, git keeps it. Sentences end with a full stop, not with
a semicolon, there and in the documentation (*.md).

Usage: tests/check-comments.py, from the root of the repository (tests/lint.sh)
"""
import ast
import hashlib
import re
import subprocess
import sys

LIMIT = 12
MARK = "long comment:"
HISTORY = re.compile(r"\b(formerly|previously|the former|until now|used to be|in the past"
                     r"|(was|were) once|(its|the) earlier (program|name|code)|as before\b(?! a)"
                     r"|(was|were) renamed|renamed from|the old (name|version|code|page|layout|way)"
                     r"|(removed|added|moved|merged|dropped) on 20\d\d"
                     r"|after (the|a|our) (last )?(review|audit)|the (review|audit) of|reported by"
                     r"|celenn|cosmic[- ]blue)\b"
                     r"|\(#\d{2,5}\b", re.IGNORECASE)
# A semicolon of a sentence, not of an HTML entity nor of `code`
SEMICOLON = re.compile(r"(?<!\s)(?<!&nbsp)(?<!&lt)(?<!&gt)(?<!&amp);(?=\s|$)")
CODE = re.compile(r"`[^`]*`?")
# What Mozilla signs: a change there is a new version to sign
KEPT = ("branding/firefox-theme/", "build_files/downloads_extension/")
# Not code: translations, pages, pictures, data
SKIPPED = (".po", ".pot", ".patch", ".md", ".html", ".css", ".svg", ".json",
           ".lock", ".txt", ".list", ".ftl", ".xml", ".policy")


def originals():
    """The files that another project wrote (build_files/copied-files.txt):
    {our path: the start of the hash of the original}"""
    with open("build_files/copied-files.txt", encoding="utf-8") as listed:
        lines = [line.split() for line in listed if line.strip() and not line.startswith("#")]
    return {f"system_files/{line[-1]}": line[0] for line in lines}


def comment_start(path):
    return "//" if path.endswith((".rs", ".js", ".frag", ".glsl", ".rules")) else "#"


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


def docstrings(path, text):
    """The docstrings of a Python file, without their usage text and the
    blank lines before it: (first line number, their lines)."""
    if not (path.endswith(".py") or re.match(r"#!.*python", text)):
        return
    try:
        tree = ast.parse(text)
    except SyntaxError:
        return
    for node in ast.walk(tree):
        if isinstance(node, (ast.Module, ast.ClassDef, ast.FunctionDef, ast.AsyncFunctionDef)):
            doc = ast.get_docstring(node, clean=False)
            if doc is None:
                continue
            lines = doc.strip("\n").split("\n")
            usage = next((i for i, line in enumerate(lines) if line.strip().startswith("Usage")),
                         len(lines))
            lines = lines[:usage]
            while lines and not lines[-1].strip():
                lines.pop()
            yield node.body[0].lineno, lines


def prose(text):
    """The lines of a Markdown file outside its blocks of code."""
    fenced = False
    for number, line in enumerate(text.split("\n"), 1):
        if line.lstrip().startswith("```"):
            fenced = not fenced
        elif not fenced:
            yield number, line


def semicolons(path, first, lines):
    """How many lines end or cut a sentence with a semicolon, each told."""
    found = 0
    in_code = False
    for number, line in enumerate(lines, first):
        # `code` may go on over the next line
        text = CODE.sub("", "`" + line if in_code else line)
        if line.count("`") % 2:
            in_code = not in_code
        if SEMICOLON.search(text):
            print(f"{path}:{number}: a semicolon: end the sentence with a full stop, or use a comma")
            found += 1
    return found


def main():
    files = subprocess.run(["git", "ls-files"], capture_output=True, text=True,
                           check=True).stdout.splitlines()
    copied = originals()
    problems = 0
    for path in files:
        if path.endswith(".md") and not path.startswith(KEPT):
            with open(path, encoding="utf-8") as source:
                for number, line in prose(source.read()):
                    problems += semicolons(path, number, [line])
        if path.endswith(SKIPPED):
            continue
        try:
            with open(path, "rb") as source:
                data = source.read()
            text = data.decode("utf-8")
        except (UnicodeDecodeError, OSError):
            continue
        # Still as its project wrote it: its changes stay easy to follow
        if hashlib.sha256(data).hexdigest().startswith(copied.get(path, "none")):
            continue
        for first, block in [*blocks(path, text.split("\n")), *docstrings(path, text)]:
            if len(block) > LIMIT and not any(MARK in line for line in block):
                print(f"{path}:{first}: a comment of {len(block)} lines, more than {LIMIT}: "
                      "shorten it, or move it to docs/ or to --help")
                problems += 1
            for number, line in enumerate(block, first):
                if match := HISTORY.search(line):
                    print(f"{path}:{number}: \"{match.group(0)}\" tells history: describe "
                          "the code as it is (git keeps the history)")
                    problems += 1
            if not path.startswith(KEPT):
                problems += semicolons(path, first, block)
    print(f"comments: {problems} problem(s) found")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
