#!/usr/bin/env python3
"""A comment stays short enough to be read: more than LIMIT lines in a row
is a page of documentation, which belongs in docs/ or in a script's --help.
Python docstrings count too, up to their "Usage" text, which is the help.
A block that has to be longer (a table, a file format) says why on a line
of its own: "long comment: <reason>".
A comment describes the code as it is: words that tell its history
(HISTORY) are refused, git keeps it. Sentences end with a full stop, not with
a semicolon, there and in the documentation (*.md).
What a comment block names is there: a .rs, .py or .sh file, a name "in" one,
module::name and name(). Names of other projects are in OTHERS.

Usage: tests/check-comments.py, from the root of the repository (tests/lint.sh)
       tests/check-comments.py --self-test
"""
import ast
import collections
import hashlib
import pathlib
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
# What a comment names: a file, a name in it, a module's, a function
FILE = re.compile(r"(?<![\w/.*<>{}$~-])(?:[\w.-]+/)*[\w-]+\.(?:rs|py|sh)\b")
IN_FILE = re.compile(r"\b(\w+(?:\(\))?) (?:in|of) (?:[\w.-]+/)*([\w-]+\.(?:rs|py|sh))\b")
IN_MODULE = re.compile(r"\b(?!(?:core|crate)::)([a-z]\w+)::(\w+)")
FUNCTION = re.compile(r"\b([a-z]\w+)\(\)")
# A name of the code, not a word: SOME_NAME, some_name, SomeName, name()
A_NAME = re.compile(r"_|[a-z][A-Z]|^[A-Z]{3,}|\(")
# Files of COSMIC and of the live ISO's base, a system call, a macro of PAM
OTHERS = {"app_group.rs", "config.rs", "polkit_agent.rs", "src/item/mod.rs", "src/tab.rs",
          "iso_files/configure_iso_anaconda.sh", "clone3", "pam_error"}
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


def names(text, comments):
    """The names in a file's code, without its comments."""
    left_out = {number for first, block in comments for number in range(first, first + len(block))}
    return {name for number, line in enumerate(text.split("\n"), 1) if number not in left_out
            for name in re.findall(r"\w+", line)}


def unknown(block, code, paths):
    """What a comment names that is nowhere. code: {file name: the names in it},
    paths: the ends of our files' paths, and "folder/" for each folder"""
    text = " ".join(re.sub(r"^\s*(//[/!]?|#+)?\s*", "", line) for line in block)
    for name in FILE.findall(text):
        folder, _, rest = name.partition("/")
        # (in a folder that is not ours: another project's)
        if name not in paths and (not rest or f"{folder}/" in paths):
            yield name
    for name, file in IN_FILE.findall(text):
        if A_NAME.search(name) and file in code and name.removesuffix("()") not in code[file]:
            yield f"{name} in {file}"
    for module, name in IN_MODULE.findall(text):
        # (style::mark is in style_marks.rs)
        files = [there for file, there in code.items()
                 if file == f"{module}.rs" or file.startswith(f"{module}_")]
        if f"{module}.rs" in code and not any(name in there for there in files):
            yield f"{module}::{name}"
    for name in FUNCTION.findall(text):
        if not any(name in there for there in code.values()):
            yield f"{name}()"


def self_test():
    code = {"style.rs": {"button"}, "style_marks.rs": {"mark"}, "disks.rs": {"REASONS", "read"},
            "core.rs": set()}
    paths = {*code, "src/", "src/disks.rs", "etc/"}
    for good in ("// see disks.rs", "# (REASONS in disks.rs)", "/// style::mark, style::button",
                 "// read() first", "// std::fs::read of /etc/x.sh", "// the disks in style.rs",
                 "// core::mem", "// src/disks.rs", "// theirs/src/disk.rs", "# /etc/x.sh"):
        assert not [*unknown([good], code, paths)], good
    for bad in ("// disk.rs", "# disk.py", "# disk.sh", "// src/disk.rs", "# (DISK_REASONS in disks.rs)",
                "// REASON in src/disks.rs", "// read_all of disks.rs", "// ReadAll in disks.rs",
                "// button() in disks.rs", "/// style::tile", "// crate::style::tile", "// write() first",
                "// self.write()"):
        assert len([*unknown([bad], code, paths)]) == 1, bad
    assert [*unknown(["# DISK_REASONS in", "# disks.rs"], code, paths)] == ["DISK_REASONS in disks.rs"]
    assert names("// one\nlet two = 3;", [(1, ["// one"])]) == {"let", "two", "3"}
    print("check-comments.py: self-test OK")


def main():
    if sys.argv[1:] == ["--self-test"]:
        self_test()
        return 0
    # (with a new file that git does not know yet)
    listing = ["git", "ls-files", "--cached", "--others", "--exclude-standard"]
    files = subprocess.run(listing, capture_output=True, text=True, check=True).stdout.splitlines()
    files = [path for path in files if pathlib.Path(path).exists()]
    paths = set()
    for parts in (path.split("/") for path in files):
        paths |= {"/".join(parts[i:]) for i in range(len(parts))} | {f"{folder}/" for folder in parts[:-1]}
    copied = originals()
    problems = 0
    code, read = collections.defaultdict(set), []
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
        comments = [*blocks(path, text.split("\n")), *docstrings(path, text)]
        code[pathlib.PurePath(path).name] |= names(text, comments)
        # Still as its project wrote it: its changes stay easy to follow
        if not hashlib.sha256(data).hexdigest().startswith(copied.get(path, "none")):
            read.append((path, comments))
    for path, comments in read:
        for first, block in comments:
            for name in unknown(block, code, paths):
                if name.removesuffix("()") not in OTHERS:
                    print(f"{path}:{first}: {name} is nowhere: name what is there, or add "
                          "another project's to OTHERS (tests/check-comments.py)")
                    problems += 1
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
