#!/usr/bin/env python3
"""Keeps personal information out of this public repository: email addresses,
home folders, phone numbers, picture metadata, and commits not made with a
noreply address. PERSONAL_TERMS (a secret, one word per line) adds private
words. A match shows where, never the word.

In a pull request's run, its title and description are read from the event's
file, so that the log never shows them.

Usage: tests/check-personal-info.py [BASE..HEAD]
       tests/check-personal-info.py --self-test
"""
import json
import os
import re
import struct
import subprocess
import sys
import unicodedata

EMAIL = re.compile(r"[A-Za-z0-9._%+-]+@[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)*\.[A-Za-z]{2,}")
HOME = re.compile(r"(?:/var)?/home/([^/\s\"'`)\\:;,]+)|/Users/([^/\s\"'`)]+)"
                  r"|[A-Za-z]:\\{1,2}Users\\{1,2}([^\\\s\"'`)]+)")
PHONE = re.compile(r"(?<![\w.+])\+[1-9]\d{0,2}[ .-]?\(?\d{1,4}\)?(?:[ .-]?\d{2,4}){2,5}(?!\d)")
# What a coding assistant may add to a commit or a description: the account it
# works for, in a hidden comment, and a link to a page of that account (any
# but the assistant's own, claude.ai/code)
ASSISTANT = re.compile(r"\bgithub_login\b|\bclaude\.ai/(?!code(?![\w/-]))\w")
SVG_EDITOR = re.compile(r"sodipodi:docname|inkscape:export-filename|<dc:(?:creator|rights|publisher)>")

# vscode: the account of dev containers (.devcontainer)
TEST_ACCOUNTS = {"a", "admin", "alex", "demo", "family", "gone", "lea", "linuxbrew",
                 "marie", "max", "me", "nora", "paul", "runner", "tom", "user", "vscode",
                 "zoe"}
# The project's own address, for everyone to write to
PROJECT_ADDRESS = "contact@sterenn-os.org"
# Not anyone's address: an add-on id and URLs from the site filter's tests
NOT_ADDRESSES = {"ublock0@raymondhill.net", "user@m.youtube.com", "evil.com@laposte.fr"}
# What follows "@" in the names of systemd's units and of the journal's files
SYSTEMD_NAMES = {"service", "socket", "timer", "path", "target", "mount", "slice", "scope",
                 "journal"}
EXAMPLE_DOMAINS = ("example.com", "example.org", "example.net", "localhost", ".example",
                   ".test", ".invalid", ".localhost", "sterenn-os.github.io")


def noreply(address):
    address = address.lower()
    return (address.endswith("@users.noreply.github.com")
            or address in ("noreply@github.com", "noreply@anthropic.com"))


def allowed_address(address):
    if noreply(address) or address.lower() in NOT_ADDRESSES | {PROJECT_ADDRESS}:
        return True
    domain = address.rsplit("@", 1)[1].lower()
    kind = domain.rsplit(".", 1)[-1]  # sterenn-login-screen@7.service
    return kind in SYSTEMD_NAMES or domain.endswith(EXAMPLE_DOMAINS)


def fold(text):
    """Lower case without accents: "Zoé" matches "zoe"."""
    text = unicodedata.normalize("NFKD", text)
    return "".join(c for c in text if not unicodedata.combining(c)).casefold()


def private_terms(words):
    """One pattern for the private words, alone or joined as in an account's
    name ("zoemartin", "zoe_martin7"), but not inside another word."""
    words = sorted({fold(w.strip()) for w in words} - {""}, key=len, reverse=True)
    if not words:
        return None
    word = "(?:" + "|".join(map(re.escape, words)) + ")"
    return re.compile(r"(?<![^\W_])" + word + r"(?:_?" + word + r")*\d*(?![^\W_])")


def text_problems(text, terms):
    """(line number, what) for each piece of personal information in a text."""
    for number, line in enumerate(text.split("\n"), 1):
        for address in EMAIL.findall(line):
            if not allowed_address(address):
                yield number, "an email address"
        for match in HOME.finditer(line):
            name = next(g for g in match.groups() if g is not None)
            # ${USER}, <user>, * and the like are placeholders
            if name[0].isalnum() and name.lower() not in TEST_ACCOUNTS:
                yield number, "a home folder of an account that is not a test one (TEST_ACCOUNTS)"
        if PHONE.search(line):
            yield number, "a phone number"
        if terms and terms.search(fold(line)):
            yield number, "a private term (PERSONAL_TERMS)"


def message_problems(text, terms):
    """The same for a commit message or a pull request's text."""
    for number, line in enumerate(text.split("\n"), 1):
        if ASSISTANT.search(line):
            yield number, "an assistant's private link or account: remove it"
    yield from text_problems(text, terms)


def picture_metadata(data):
    """Whether a PNG, JPEG or WebP picture holds text, EXIF, XMP or IPTC data,
    content credentials, a color profile or the time it was made."""
    if data.startswith(b"\x89PNG\r\n\x1a\n"):
        position = 8
        while position + 8 <= len(data):
            length, kind = struct.unpack(">I4s", data[position:position + 8])
            if kind in (b"tEXt", b"iTXt", b"zTXt", b"eXIf", b"tIME", b"caBX", b"iCCP"):
                return True
            if kind == b"IEND":
                break
            position += 12 + length
    elif data.startswith(b"\xff\xd8"):
        position = 2
        while position + 4 <= len(data) and data[position] == 0xFF:
            marker = data[position + 1]
            # EXIF or XMP, color profile, content credentials, IPTC, comment
            if marker in (0xE1, 0xE2, 0xEB, 0xED, 0xFE):
                return True
            if marker == 0xDA:  # the image itself
                break
            position += 2 + struct.unpack(">H", data[position + 2:position + 4])[0]
    elif data[:4] == b"RIFF" and data[8:12] == b"WEBP":
        position = 12
        while position + 8 <= len(data):
            kind, length = struct.unpack("<4sI", data[position:position + 8])
            if kind in (b"EXIF", b"XMP ", b"ICCP"):
                return True
            position += 8 + length + length % 2
    return False


def check_files(terms):
    files = subprocess.run(["git", "ls-files", "-z"], capture_output=True, check=True,
                           text=True).stdout.split("\0")
    for path in filter(None, files):
        try:
            with open(path, "rb") as source:
                data = source.read()
        except OSError:
            continue
        if picture_metadata(data):
            yield f"{path}: a picture with metadata: strip it (exiftool -all= or mogrify -strip)"
        try:
            text = data.decode("utf-8")
        except UnicodeDecodeError:
            text = data.decode("latin-1")
            if terms and terms.search(fold(text)):
                yield f"{path}: a private term (PERSONAL_TERMS)"
            continue
        if path.endswith(".svg") and SVG_EDITOR.search(text):
            yield f"{path}: an editor's metadata (file path or author): save it as plain SVG"
        for number, what in text_problems(text, terms):
            yield f"{path}:{number}: {what}"


def check_commits(span, terms):
    log = subprocess.run(["git", "log", "--format=%h%x00%an%x00%ae%x00%cn%x00%ce%x00%B%x01", span],
                         capture_output=True, check=True, text=True).stdout
    for entry in filter(str.strip, log.split("\x01")):
        commit, author, author_mail, committer, committer_mail, message = entry.strip().split("\0", 5)
        for role, mail in (("author", author_mail), ("committer", committer_mail)):
            if not noreply(mail):
                yield (f"commit {commit}: the {role}'s address is not a noreply one: commit with "
                       "your GitHub noreply address (github.com/settings/emails)")
        if terms and terms.search(fold(f"{author}\n{committer}")):
            yield f"commit {commit}: a private term (PERSONAL_TERMS) in the author or committer name"
        for number, what in message_problems(message, terms):
            yield f"commit {commit}, message line {number}: {what}"


def pull_request_text(event):
    """The title and description of a run's pull request. A bot's quotes
    upstream release notes, with their authors: not read."""
    pull_request = event.get("pull_request") or {}
    if (pull_request.get("user") or {}).get("type") == "Bot":
        return ""
    return f"{pull_request.get('title') or ''}\n{pull_request.get('body') or ''}"


def self_test():
    terms = private_terms(["Zoé", "Martin", ""])
    texts = {
        "Zoe": 1, "by zoémartin": 1, "zoe_martin7": 1, "@martin-zoe": 1, "Zoe Martin": 1,
        "martinet": 0, "a zoetrope": 0, "smartin": 0,
        # In two pieces: this file is checked too
        "write to someone" + "@example.com": 0, "write to someone" + "@mail.example.co": 1,
        PROJECT_ADDRESS: 0, "someone" + "@sterenn-os.org": 1,
        "/home/" + "jane/x": 1, "/home/lea/x": 0,
    }
    failed = [t for t, count in texts.items() if len(list(text_problems(t, terms))) != count]
    links = {
        "Claude-Session: https://claude.ai/code/session_01Ab": 1, "https://claude.ai/code/project/1a?x=y": 1,
        "https://claude.ai/chat/1a": 1, "claude.ai/artifacts/1a": 1, "https://claude.ai/code/": 1, "See claude.ai/code.": 0,
        "_Generated by [Claude Code](https://claude.ai/code)_": 0,
    }
    failed += [t for t, count in links.items() if len(list(message_problems(t, terms))) != count]
    event = {"pull_request": {"title": "Files: open archives", "user": {"type": "User"},
                              "body": '<!-- note: {"github_login":"someone"} -->\nText.'}}
    if len(list(message_problems(pull_request_text(event), terms))) != 1:
        failed.append("an account in a hidden comment")
    event["pull_request"]["user"]["type"] = "Bot"
    if pull_request_text(event) or private_terms([" "]) or list(text_problems("Zoe", None)):
        failed.append("a bot's text, or no private words")
    if failed:
        sys.exit("check-personal-info.py --self-test: wrong answer for " + ", ".join(failed))
    print("check-personal-info.py: self-test OK")


def main():
    if sys.argv[1:] == ["--self-test"]:
        self_test()
        return 0
    terms = private_terms(os.environ.get("PERSONAL_TERMS", "").splitlines())
    problems = list(check_files(terms))
    if len(sys.argv) > 1:
        problems += check_commits(sys.argv[1], terms)
    if os.environ.get("GITHUB_EVENT_NAME") == "pull_request":
        with open(os.environ["GITHUB_EVENT_PATH"], encoding="utf-8") as event:
            text = pull_request_text(json.load(event))
        problems += [f"pull request text, line {number}: {what}" for number, what in message_problems(text, terms)]
    for problem in problems:
        print(problem)
    print(f"personal info: {len(problems)} problem(s) found"
          + ("" if terms else " (no PERSONAL_TERMS given)"))
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
