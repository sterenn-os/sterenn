#!/usr/bin/env python3
"""Keeps personal information out of what this repository makes public:
addresses, home folders, phone numbers, what a picture says of its maker, an
assistant's private links, and commits not made with a noreply address.
PERSONAL_TERMS (a secret, one word per line) adds private words. A match
shows where, never the word: the log is public too.

A run gives the text its event is about (personal-info.yml), and the earlier
versions that GitHub keeps of it in the file that VERSIONS names.

Usage: tests/check-personal-info.py                    the files
       tests/check-personal-info.py BASE..HEAD         the files, and all that these commits bring
       tests/check-personal-info.py BASE..HEAD --event ... and the text of the run's event
       tests/check-personal-info.py --event            that text alone
       tests/check-personal-info.py --text             a text about to be published, on standard input
       tests/check-personal-info.py --push             what git tells a pre-push hook, on standard input
       tests/check-personal-info.py --self-test
"""
import fnmatch
import io
import json
import os
import re
import struct
import subprocess
import sys
import tempfile
import unicodedata
import zipfile
import zlib

EMAIL = re.compile(r"(?<![\w.%+-])[\w.%+-]+@[\w-]+(?:\.[\w-]+)*\.[^\W\d_]{2,}")
HOME = re.compile(r"(?:/var)?/home/([^/\s\"'`)\\:;,]+)|/Users/([^/\s\"'`)]+)"
                  r"|[A-Za-z]:\\{1,2}Users\\{1,2}([^\\\s\"'`)]+)|/run/media/([^/\s\"'`)]+)/")
PHONE = re.compile(r"(?<![\w.+])\+[1-9]\d{0,2}[ .-]?\(?\d{1,4}\)?(?:[ .-]?\d{2,4}){2,5}(?!\d)")
# What a coding assistant may add to a text: a link to a page of the account
# it works for (any but the assistant's own, claude.ai/code), an identifier
# (a word, _01 and some twenty characters), and that account, in a hidden
# comment or in a line of its own
ASSISTANT = re.compile(r"(?i:\bclaude\.ai(?::\d+)?(?:\\?/)+(?!code(?![\w/\\-]|[?#]\w))\w)"
                       r"|(?<![A-Za-z0-9])[a-z]{2,10}_01[0-9A-Za-z]{18,}"
                       r"|\bgithub_login\b|(?i:(?<![a-z])requested by \*\*|^requested-by:)")
SVG_EDITOR = re.compile(r"sodipodi:docname|inkscape:export-filename"
                        r"|<dc:(?:creator|contributor|rights|publisher|title|date)>(?!</)")

# vscode: the account of dev containers (.devcontainer)
TEST_ACCOUNTS = {"a", "admin", "alex", "demo", "family", "gone", "lea", "linuxbrew",
                 "marie", "max", "me", "nora", "paul", "runner", "tom", "user", "vscode",
                 "zoe"}
# The project's own address, for everyone to write to
PROJECT_ADDRESS = "contact@sterenn-os.org"
# Not anyone's address: an add-on id, URLs from the site filter's tests, and
# where git clones from (git@github.com:owner/repository.git)
NOT_ADDRESSES = {"ublock0@raymondhill.net", "user@m.youtube.com", "evil.com@laposte.fr", "git@github.com"}
# What follows "@" in the names of systemd's units and of the journal's files,
# and in those of pictures drawn for a sharper screen (logo@2x.png)
FILE_NAMES = re.compile(r".*\.(?:service|socket|device|mount|automount|swap|target|path|timer|slice"
                        r"|scope|container|volume|pod|journal)|\dx\.[a-z]+")
EXAMPLE_DOMAINS = (".example.com", ".example.org", ".example.net", ".example", ".test", ".invalid",
                   ".localhost", ".sterenn-os.github.io")

# What makes a picture and says nothing of who made it, when or with what
PNG_PARTS = {b"IHDR", b"PLTE", b"IDAT", b"IEND", b"tRNS", b"bKGD", b"gAMA", b"cHRM", b"sRGB",
             b"sBIT", b"pHYs", b"acTL", b"fcTL", b"fdAT"}
JPEG_PARTS = {0xC0, 0xC1, 0xC2, 0xC4, 0xDA, 0xDB, 0xDD, 0xE0, 0xEE}
JPEG_PART = re.compile(rb"\xff{1,16}([^\x00\xff\xd0-\xd7])")
WEBP_PARTS = {b"VP8 ", b"VP8L", b"VP8X", b"ALPH", b"ANIM", b"ANMF"}
# Neither a text, a picture nor an archive: a person looked at who and what
# they name (a color profile's screen, Mozilla's signature...)
LOOKED_AT = ("system_files/etc/pki/akmods/certs/*.der", "system_files/usr/share/color/icc/colord/*.icc",
             "system_files/usr/share/fonts/sterenn/*.ttf", "website/fonts/*.woff2", "tests/homework.rar",
             "tests/fuzz/seeds/*", "*.xpi!META-INF/cose.sig", "*.xpi!META-INF/mozilla.rsa")
CONTROL = re.compile(rb"[\x00-\x08\x0e-\x1a\x1c-\x1f]")

# The part of an event that holds its text, the most precise first: a comment
# comes with the issue it is on
TEXTS = ("comment", "review", "discussion", "release", "issue", "pull_request")


def noreply(address):
    address = address.lower()
    return (address.endswith("@users.noreply.github.com")
            or address in ("noreply@github.com", "noreply@anthropic.com"))


def allowed_address(address):
    domain = address.lower().rpartition("@")[2]
    return (noreply(address) or address.lower() in NOT_ADDRESSES | {PROJECT_ADDRESS}
            or bool(FILE_NAMES.fullmatch(domain)) or f".{domain}".endswith(EXAMPLE_DOMAINS))


def fold(text):
    """Lower case without accents: "Zoé" matches "zoe"."""
    text = unicodedata.normalize("NFKD", text)
    return "".join(c for c in text if not unicodedata.combining(c)).casefold()


def private_terms(lines):
    """One pattern for the private words, alone or joined as in an account's
    name ("zoemartin", "zoe_martin7"), but not inside another word. The words
    of one line count together, however they are joined."""
    lines = {r"[\W_]*".join(re.findall(r"[^\W_]+", fold(line))) for line in lines} - {""}
    if not lines:
        return None
    word = "(?:" + "|".join(sorted(lines)) + ")"
    return re.compile(r"(?<![^\W_])" + word + r"(?:_?" + word + r")*\d*(?![^\W_])")


def private_word(text, terms):
    return bool(terms and terms.search(fold(text)))


def text_problems(text, terms):
    """(line number, what) for each piece of personal information in a text."""
    folded = fold(text) if terms else ""
    # The line where each one starts: a name can go on after its end
    private, line, start = set(), 1, 0
    for word in terms.finditer(folded) if terms else ():
        line += folded.count("\n", start, word.start())
        start = word.start()
        private.add(line)
    for number, line in enumerate(text.split("\n"), 1):
        if number in private:
            yield number, "a private term (PERSONAL_TERMS)"
        if not all(map(allowed_address, EMAIL.findall(line))):
            yield number, "an email address"
        # ${USER}, <user>, * and the like are placeholders
        if any(name[0].isalnum() and name.lower() not in TEST_ACCOUNTS
               for names in HOME.findall(line) for name in names if name):
            yield number, "a home folder of an account that is not a test one (TEST_ACCOUNTS)"
        if PHONE.search(line):
            yield number, "a phone number"
        if ASSISTANT.search(line):
            yield number, "an assistant's private link, identifier or account"


def git(*arguments, text=True):
    """What a git command answers. A name or a message in an old encoding
    must not stop the check."""
    answer = subprocess.run(["git", *arguments], stdout=subprocess.PIPE, check=True).stdout
    return answer.decode("utf-8", "replace") if text else answer


def shown(path, terms):
    """A path, with "…" in place of each name that says something personal."""
    kept = "/".join("…" if any(text_problems(part, terms)) else part for part in path.split("/"))
    return "…" if private_word(kept, terms) else kept


def bare_picture(data):
    """Whether a PNG, JPEG or WebP picture is only a picture: no text, EXIF,
    XMP, color profile or date, nothing after its end. None for another file."""
    if data.startswith(b"\x89PNG\r\n\x1a\n"):
        position = 8
        while position + 8 <= len(data):
            length, kind = struct.unpack(">I4s", data[position:position + 8])
            position += 12 + length
            if kind not in PNG_PARTS or kind == b"IEND":
                return kind == b"IEND" and position == len(data)
        return False
    if data.startswith(b"\xff\xd8"):
        position, pixels = 2, False
        while part := JPEG_PART.search(data, position):
            kind = part[1][0]
            if kind == 0xD9:
                return part.end() == len(data)
            if kind not in JPEG_PARTS or (part.start() != position and not pixels):
                return False
            pixels = kind == 0xDA
            position = part.end() + int.from_bytes(data[part.end():part.end() + 2], "big")
        return False
    if data[:4] == b"RIFF" and data[8:12] == b"WEBP":
        position = 12
        while position + 8 <= len(data):
            kind, length = struct.unpack("<4sI", data[position:position + 8])
            if kind not in WEBP_PARTS:
                return False
            position += 8 + length + length % 2
        return position == len(data)
    return None


def as_text(data):
    """The text a file holds, None when it holds something else."""
    if data.startswith((b"\xff\xfe", b"\xfe\xff")):
        return data.decode("utf-16", "replace")
    if data.startswith(b"%PDF") or CONTROL.search(data):
        return None
    try:
        return data.decode("utf-8")
    except UnicodeDecodeError:
        return data.decode("cp1252", "replace")


def file_problems(path, data, terms):
    """Where and what, for each piece of personal information in a file: its
    name, its text, a picture's metadata, the files of an archive."""
    name = shown(path, terms)
    if name != path:
        yield f"{name}: personal information in the name of a file or folder"
    if data.startswith(b"PK\x03\x04"):
        try:
            with zipfile.ZipFile(io.BytesIO(data)) as archive:
                for member in archive.namelist():
                    yield from file_problems(f"{path}!{member}", archive.read(member), terms)
        except (zipfile.BadZipFile, zlib.error, RuntimeError, ValueError, OSError, EOFError):
            yield f"{name}: an archive that cannot be read"
        return
    bare = bare_picture(data)
    if bare is not None:
        if not bare:
            yield f"{name}: a picture with metadata: strip it (exiftool -all= or mogrify -strip)"
        return
    text = as_text(data)
    if text is None:
        if not any(fnmatch.fnmatchcase(path, known) for known in LOOKED_AT):
            yield (f"{name}: a kind of file that this check cannot read. Look at what it says of its maker, "
                   "then add it to LOOKED_AT")
        raw = data.decode("latin-1")
        if private_word(raw, terms) or private_word(raw.replace("\0", ""), terms):
            yield f"{name}: a private term (PERSONAL_TERMS)"
        return
    if path.endswith(".svg") and SVG_EDITOR.search(text):
        yield f"{name}: an editor's metadata (file path or author): save it as plain SVG"
    for number, what in text_problems(text, terms):
        yield f"{name}:{number}: {what}"


def check_files(terms):
    for path in git("ls-files", "-z").split("\0"):
        if os.path.islink(path):
            yield from file_problems(path, os.fsencode(os.readlink(path)), terms)
        elif os.path.isfile(path):  # not one taken away and not committed yet
            with open(path, "rb") as source:
                yield from file_problems(path, source.read(), terms)
        elif "\ufffd" in path:  # what git() puts in place of what it cannot read
            yield f"{shown(path, terms)}: a name that is not in UTF-8: give the file another one"


def check_commits(span, terms, files=frozenset()):
    """What commits (span, as git log takes them) bring for good, even when a
    later one takes it out: messages, authors, names, and each version of each
    file. Not the versions in files (git's identifiers), checked already."""
    log = git("log", "--format=%h%x00%an%x00%ae%x00%cn%x00%ce%x00%B%x01", *span)
    for entry in filter(str.strip, log.split("\x01")):
        commit, author, author_mail, committer, committer_mail, message = entry.strip().split("\0", 5)
        for role, mail in (("author", author_mail), ("committer", committer_mail)):
            if not noreply(mail):
                yield (f"commit {commit}: the {role}'s address is not a noreply one: commit with "
                       "your GitHub noreply address (github.com/settings/emails)")
        if private_word(author, terms) or private_word(committer, terms):
            yield f"commit {commit}: a private term (PERSONAL_TERMS) in the author or committer name"
        for number, what in text_problems(message, terms):
            yield f"commit {commit}, message line {number}: {what}"
    names = git("log", "--format=", "--name-only", "--no-renames", "-z", *span).split("\0")
    for path in sorted(set(names)):
        if shown(path, terms) != path:
            yield f"in the commits, {shown(path, terms)}: personal information in the name of a file or folder"
    for line in git("rev-list", "--objects", "--filter=object:type=blob", "--filter-provided-objects",
                    *span).split("\n")[:-1]:
        blob, _, path = line.partition(" ")
        if blob not in files:
            for problem in file_problems(path, git("cat-file", "blob", blob, text=False), terms):
                yield f"in the commits, {problem}"


def check_push(lines, terms):
    """What a push is about to send. Git gives its hook a line for each branch
    and tag: the name here, the commit, the name there, the commit there."""
    for line in lines:
        _, commit, name, _ = line.rsplit(" ", 3)
        if not commit.strip("0"):  # taken away
            continue
        for _, what in text_problems(name, terms):
            yield f"the name of the branch or tag: {what}"
        if git("cat-file", "-t", commit).strip() == "tag":
            for number, what in text_problems(git("cat-file", "tag", commit), terms):
                yield f"the tag, line {number}: {what}"
        yield from check_commits([commit, "--not", "--remotes"], terms)


def event_problems(event, versions, terms):
    """The text that a run's event is about: its title, the name of its branch
    and its body, with the earlier versions that GitHub shows of it. Not the
    pull request of a bot, which quotes release notes with their authors."""
    kind = next(kind for kind in TEXTS if event.get(kind))
    written = event[kind]
    if kind == "pull_request" and written["user"]["type"] == "Bot":
        return
    parts = [("title", written.get("title") or written.get("name")),
             ("branch", (written.get("head") or {}).get("ref")), ("text", written.get("body"))]
    parts += [(f"version of {version['editedAt']}, to delete in the menu “edited” above the text", version["diff"])
              for version in versions if version["diff"] != written.get("body")]
    for part, text in parts:
        for number, what in text_problems(text or "", terms):
            yield f"{kind.replace('_', ' ')}, {part}, line {number}: {what}"


def self_test():
    """A "~" cuts each case in two pieces: this file is checked too."""
    def whole(text):
        return text.replace("~", "")

    def picture(kind, *parts, end=b""):
        if kind == "png":
            parts = [(b"IHDR", b""), *parts, (b"IDAT", b"x"), (b"IEND", b"")]
            return b"\x89PNG\r\n\x1a\n" + b"".join(
                struct.pack(">I", len(body)) + name + body + b"crc." for name, body in parts) + end
        parts = b"".join(bytes([0xFF, name]) + struct.pack(">H", len(body) + 2) + body for name, body in parts)
        return b"\xff\xd8" + parts + b"\xff\xda\x00\x02pixels\xff\x00\xff\xd0pixels\xff\xd9" + end

    def archive(name, text):
        with zipfile.ZipFile(written := io.BytesIO(), "w", zipfile.ZIP_DEFLATED) as made:
            made.writestr(name, text)
        return written.getvalue()

    terms = private_terms(["Zoé", "Martin Doe", " ", ""])
    address, home, link = map(whole, ("ann~@mail.example.co", "/ho~me/ann/x", "https://claude~.ai/chat/1a"))
    refused = [
        "Zoe", "by ZOÉ7", "@zoe-x", "github.com/zoe_x", "Martin Doe", "martin.doe", "martindoe7", "zoemartindoe", "by Martin\nDoe",
        address, "someone~@sterenn-os.org", "ann~@myexample.com", "rené~@exämple.fr", "ann~@pm.me",
        home, "/var/ho~me/ann", "file:///ho~me/ann/x.png", "/Us~ers/ann/x", r"C:\Us~ers\ann", "/run/me~dia/ann/USB",
        "+3~52 661 123 456", "+33~612345678",
        link, "Claude-Session: https://claude~.ai/code/session_1", "https://CLAUDE~.AI//chat/1a",
        "https://claude~.ai/code/", "https://claude~.ai/code?session=1", r"claude~.ai\/chat\/1a",
        "git~@mail.example.co", "session~_01AbCdEfGhIjKlMnOpQr", "in cmsg~_01AbCdEfGhIjKlMnOpQr.", '<!-- {"github~_login":"ann"} -->',
        "_Requested~ by **Ann**_", "Requested~-by: Ann",
    ]
    fine = [
        "a zoetrope", "Zoey", "Martin", "Doe, Martin",
        "ann@example.com", "ann@mail.example.org", PROJECT_ADDRESS, "1+ann@users.noreply.github.com",
        "git@github.com:owner/repository.git", "logo@2x.png", "sterenn-login-screen@7.service", "home@data.swap",
        "/home/lea/x", "/home/${USER}/x", "/home/<user>", "/run/media/lea/USB", "/run/media/copy", "+12 files",
        "_Generated by [Claude Code](https://claude.ai/code)_", "See claude.ai/code. Or claude.ai/code?",
        "image_0123456789", "Review requested by the maintainers",
    ]
    wrong = [text for text in refused if not any(text_problems(whole(text), terms))]
    wrong += [text for text in fine if any(text_problems(text, terms))]
    if len(list(text_problems(f"{address} {home}\n{link}", terms))) != 3 or private_terms([" "]):
        wrong.append("one line for each problem")

    refused = {
        "text.png": picture("png", (b"tEXt", b"Author\0Ann")), "date.png": picture("png", (b"tIME", b"")),
        "own.png": picture("png", (b"prVt", b"Ann")), "after.png": picture("png", end=b"Ann"),
        "exif.jpg": picture("jpeg", (0xE1, b"Exif")), "app.jpg": picture("jpeg", (0xEA, b"Ann")),
        "filled.jpg": b"\xff\xd8\xff" + picture("jpeg", (0xE1, b"Exif"))[2:], "after.jpg": picture("jpeg", end=b"Ann"),
        "exif.webp": b"RIFF....WEBPEXIF\x02\0\0\0..", "a.gif": b"GIF89a\0", "a.pdf": b"%PDF-1.7 /Author (Ann)",
        "a.gz": b"\x1f\x8b\x08\x08ann.txt", "a.woff2": b"wOF2\0", "utf-16-no-mark.txt": "text".encode("utf-16-le"),
        "utf-8.txt": address.encode(), "utf-16.txt": home.encode("utf-16"), "latin-1.txt": f"é {address}".encode("latin-1"),
        "a.docx": archive("docProps/core.xml", address), "b.zip": archive("zoe.txt", ""), "c.zip": b"PK\x03\x04",
        "website/fonts/a.woff2": b"wOF2\0Zoe", "website/fonts/b.woff2": "\0Zoe".encode("utf-16-be"),
        "a.svg": whole('<svg sodipodi~:docname="a.svg"/>').encode(), "b.svg": whole("<dc~:contributor>").encode(),
        "zoe/a.txt": b"", "martin/doe/a.txt": b"", whole("home/ann~@mail.example.co.txt"): b"",
    }
    fine = {
        "a.png": picture("png", (b"pHYs", b"")), "a.jpg": picture("jpeg", (0xE0, b"JFIF")), "a.txt": "é\x1b[0m".encode(),
        "a.webp": b"RIFF....WEBPVP8 \x01\0\0\0x\0", "a.xpi": archive("META-INF/mozilla.rsa", "\0"), "a.zip": archive("a.txt", "a"),
        "website/fonts/a.woff2": b"wOF2\0", whole("src/ho~me/mod.rs"): b"",
        "empty.svg": b"<svg><dc:title></dc:title></svg>",
    }
    wrong += [name for name, data in refused.items() if not any(file_problems(name, data, terms))]
    wrong += [name for name, data in fine.items() if any(file_problems(name, data, terms))]
    # Neither the word nor the name in what the log shows
    said = "\n".join(problem for name, data in refused.items() for problem in file_problems(name, data, terms))
    if private_word(said, terms) or any(text_problems(said, None)) or "home/…: " not in said:
        wrong.append("the log shows what is private")

    ann = {"type": "User"}
    events = {
        1: {"pull_request": {"title": "Files: open archives", "user": ann, "body": f"Text.\n{link}"}},
        2: {"pull_request": {"title": "Zoe", "user": ann, "body": None, "head": {"ref": "zoe/x"}}},
        3: {"pull_request": {"title": "Files: open archives", "user": ann, "body": "Text."}},
        4: {"comment": {"body": "Text.", "user": ann}, "issue": {"title": address, "body": address}},
        5: {"issue": {"title": address, "body": "Zoe", "user": ann}},
        6: {"release": {"name": address, "body": home, "author": {"type": "Bot"}}},
        7: {"pull_request": {"title": address, "body": link, "user": {"type": "Bot"}}},
    }
    versions = [{"editedAt": "2026-12-26T16:40:00Z", "diff": f"Text.\n{address}"}, {"editedAt": "", "diff": None},
                {"editedAt": "", "diff": f"Text.\n{link}"}]
    counts = {1: 1, 2: 2, 3: 0, 4: 0, 5: 2, 6: 2, 7: 0}
    wrong += [f"event {number}" for number, event in events.items()
              if len(list(event_problems(event, [], terms))) != counts[number]]
    # Today's version is read once, one that was deleted is empty
    said = list(event_problems(events[1], versions, terms))
    if len(said) != 2 or "version of 2026-12-26T16:40:00Z" not in said[1]:
        wrong.append("the earlier versions of a text")

    before = os.getcwd()
    with tempfile.TemporaryDirectory() as folder:
        os.chdir(folder)
        person = {f"GIT_{role}_{part}": value for role in ("AUTHOR", "COMMITTER")
                  for part, value in (("NAME", "Ann"), ("EMAIL", "noreply@github.com"))}
        # Git tells what it starts (a hook, a rebase) which repository it is in
        for name in [name for name in os.environ if name.startswith("GIT_")]:
            del os.environ[name]
        os.environ |= person | {"GIT_CONFIG_GLOBAL": os.devnull, "GIT_CONFIG_SYSTEM": os.devnull}

        def commit(message, **files):
            for name, text in files.items():
                with open(name, "w", encoding="utf-8") as made:
                    made.write(text)
            git("add", "--all")
            git("commit", "--quiet", "--allow-empty", "--message", message)

        git("init", "--quiet", "--initial-branch=main")
        commit("Start", kept="a")
        git("update-ref", "refs/remotes/origin/main", "HEAD")
        commit("Bring", **{"a\u2028zoe": f"a\n{address}"})
        git("rm", "--quiet", "a\u2028zoe")
        commit(f"Take out\n\n{link}")
        os.environ["GIT_AUTHOR_EMAIL"] = address
        os.environ["GIT_COMMITTER_NAME"] = "Zoe"
        commit("Sign")
        os.symlink(home, "link")
        with open(b"caf\xe9", "w", encoding="utf-8") as made:
            made.write(address)
        git("add", "--all")
        said = set(check_commits(["origin/main..HEAD"], terms))
        expected = ["message line 3: an assistant's", "in the author or committer name", "the author's address is not",
                    "in the commits, …: personal information in the name", "in the commits, …:2: an email address"]
        if len(said) != len(expected) or not all(any(part in problem for problem in said) for part in expected):
            wrong += ["what commits bring for good:", *said]
        if [problem.split(" ")[0] for problem in check_files(terms)] != ["caf\ufffd:", "link:1:"]:
            wrong.append("a link's target, or a name that is not in UTF-8")
        git("tag", "--annotate", "--message", link, "v1")
        push = [f"HEAD^{{/Take out}} {git('rev-parse', 'HEAD').strip()} refs/heads/zoe/x {'0' * 40}\n",
                f"refs/tags/v1 {git('rev-parse', 'v1').strip()} refs/tags/v1 {'0' * 40}\n",
                f"(delete) {'0' * 40} refs/heads/zoe {'0' * 40}\n"]
        if set(check_push(push, terms)) - said != {"the name of the branch or tag: a private term (PERSONAL_TERMS)",
                                                   "the tag, line 4: a private term (PERSONAL_TERMS)",
                                                   "the tag, line 6: an assistant's private link, identifier or account"}:
            wrong.append("a push")
        os.chdir(before)
    if wrong:
        sys.exit("check-personal-info.py --self-test: wrong answer for:\n" + "\n".join(wrong))
    print("check-personal-info.py: self-test OK")


def main():
    arguments = sys.argv[1:]
    if arguments == ["--self-test"]:
        self_test()
        return 0
    words = [line for line in os.environ.get("PERSONAL_TERMS", "").splitlines() if line.strip()]
    terms = private_terms(words)
    if arguments in (["--text"], ["--push"]):
        given = sys.stdin.buffer.read().decode("utf-8", "replace")
        found = (list(check_push(given.split("\n")[:-1], terms)) if arguments == ["--push"]
                 else [f"line {number}: {what}" for number, what in text_problems(given, terms)])
        if found:
            print("\n".join([*dict.fromkeys(found), "Refused, nothing was sent: take this out first"]), file=sys.stderr)
        return 1 if found else 0

    found = []
    if arguments != ["--event"]:
        found += check_files(terms)
        span = [argument for argument in arguments if argument != "--event"]
        if span:
            files = {line.split()[1] for line in git("ls-files", "--stage", "-z").split("\0")[:-1]}
            found += check_commits(span, terms, files)
    if "--event" in arguments:
        versions = []
        if os.environ.get("VERSIONS"):
            with open(os.environ["VERSIONS"], encoding="utf-8") as kept:
                versions = [json.loads(line) for line in kept]
        with open(os.environ["GITHUB_EVENT_PATH"], encoding="utf-8") as event:
            found += event_problems(json.load(event), versions, terms)
    # A secret that is lost must not look like a check that passes
    if not words and os.environ.get("WORDS_EXPECTED") == "true":
        found.append("no private words: the PERSONAL_TERMS secret is empty (docs/maintaining.md)")
    found = list(dict.fromkeys(found))
    print("\n".join([*found, f"personal info: {len(found)} problem(s) found, {len(words)} private word(s) looked for"]))
    return 1 if found else 0


if __name__ == "__main__":
    sys.exit(main())
