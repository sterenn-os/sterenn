#!/usr/bin/python3 -I
"""Checks Fedora's bootable image before the build starts from it.

Fedora does not sign that image, but signs each of its packages. So, with
nothing of the image running:
- each package in its database carries a signature of Fedora's key,
- each file of these packages is the one the package has (content, link,
  rights that count, owner, capabilities),
- each other file is in verify-base.txt, with its content when it matters,
- its configuration has nothing that a build runs or takes (ONBUILD, ENV).

verify-base.py ROOT KEY LIST CONFIG (as root: some files are root's alone)
"""
import base64
import concurrent.futures
import fnmatch
import hashlib
import json
import os
import re
import sqlite3
import stat
import struct
import subprocess
import sys
import tempfile

ROOT, KEY, LIST, CONFIG = sys.argv[1:5]
MAGIC = bytes.fromhex("8eade80100000000")

# rpm's tags (rpmtag.h)
IMMUTABLE = 63
RSAHEADER, OPENPGP = 268, 278
NAME, VERSION, RELEASE = 1000, 1001, 1002
MODES, DIGESTS, LINKS, FLAGS, USERS, GROUPS = 1030, 1035, 1036, 1037, 1039, 1040
DIRINDEXES, BASENAMES, DIRNAMES = 1116, 1117, 1118
CAPS, ALGORITHM = 5010, 5011
GHOST = 1 << 6
SHA256 = 8

# Setuid, setgid and writable by all, then the rights of a group that count
SPECIAL = stat.S_ISUID | stat.S_ISGID | stat.S_IWOTH
GROUP = stat.S_ISGID | stat.S_IWGRP


def values(kind, offset, count, data):
    """The values of one tag of a header."""
    if kind in (6, 8, 9):  # strings
        return data[offset:].split(b"\0", count)[:count] if count < 64 else strings(data, offset, count)
    if kind == 7:  # bytes
        return data[offset:offset + count]
    code = {2: "B", 3: "H", 4: "I", 5: "Q"}[kind]
    return struct.unpack_from(f">{count}{code}", data, offset)


def strings(data, offset, count):
    found = []
    for _ in range(count):
        end = data.index(b"\0", offset)
        found.append(data[offset:end])
        offset = end + 1
    return found


def signed_part(blob):
    """What the signature of a package covers, its tags, and the signatures.

    A header in the database holds the package's own region, which is signed,
    then what rpm added at the install: nothing is read there but the
    signatures.
    """
    entries, size = struct.unpack_from(">II", blob)
    index, data = blob[8:8 + 16 * entries], blob[8 + 16 * entries:]
    if len(data) != size:
        raise ValueError("header of the wrong size")
    tag, kind, offset, count = struct.unpack_from(">IIiI", index)
    if (tag, kind, count) != (IMMUTABLE, 7, 16):
        raise ValueError("header without a signed region")
    trailer = struct.unpack_from(">IIiI", data, offset)
    inside, length = -trailer[2] // 16, offset + 16
    if trailer[0] != IMMUTABLE or not 1 < inside <= entries:
        raise ValueError("header with a broken region")
    signed = MAGIC + struct.pack(">II", inside, length) + index[:16 * inside] + data[:length]
    tags, signatures = {}, []
    for number in range(1, entries):
        tag, kind, offset, count = struct.unpack_from(">IIiI", index, 16 * number)
        if number < inside:
            tags[tag] = values(kind, offset, count, data[:length])
        elif tag == RSAHEADER:
            signatures.append(bytes(values(kind, offset, count, data)))
        elif tag == OPENPGP:
            signatures += [base64.b64decode(one) for one in strings(data, offset, count)]
    return signed, tags, signatures


def is_signed(signed, signatures, keyring, folder):
    for signature in signatures:
        with tempfile.NamedTemporaryFile(dir=folder) as content, tempfile.NamedTemporaryFile(dir=folder) as sig:
            content.write(signed)
            sig.write(signature)
            content.flush()
            sig.flush()
            if subprocess.run(["gpgv", "--keyring", keyring, sig.name, content.name],
                              capture_output=True, check=False).returncode == 0:
                return True
    return False


resolved = {"": ""}


def resolve(path):
    """A path of the image without its links (/lib is usr/lib)."""
    path = path.strip("/")
    if path in resolved:
        return resolved[path]
    here = place(path)
    for _ in range(20):
        full = os.path.join(ROOT, here)
        if not os.path.islink(full):
            break
        here = place(os.path.normpath(os.path.join("/", os.path.dirname(here), os.readlink(full))))
    resolved[path] = here
    return here


def place(path):
    """The same, but for the last name, which stays the link that it is."""
    path = path.strip("/")
    if path.startswith("var/lib/selinux/"):  # (moved when the image is made)
        path = "etc" + path.removeprefix("var/lib")
    parent, _, name = path.rpartition("/")
    return os.path.join(resolve(parent), name).lstrip("/")


def sha256(path):
    with open(os.path.join(ROOT, path), "rb") as file:
        return hashlib.file_digest(file, "sha256").hexdigest()


def ids(name):
    """The numbers of the image's accounts or groups."""
    table = {}
    for folder in ("usr/lib", "etc"):
        with open(os.path.join(ROOT, folder, name), encoding="utf-8") as file:
            for line in file:
                fields = line.split(":")
                table[fields[0].encode()] = int(fields[2])
    return table


def configuration():
    """What an image's configuration has and that Fedora's has no use for."""
    def once(pairs):
        names = [name for name, _ in pairs]
        if len(names) != len(set(names)):
            raise ValueError("a name given twice")
        return dict(pairs)

    with open(CONFIG, encoding="utf-8") as file:
        try:
            config = json.load(file, object_pairs_hook=once)
        except ValueError as problem:
            yield f"configuration that cannot be read: {problem}"
            return
    inside = config.pop("config", {})
    inside.pop("Labels", None)
    if inside.pop("Cmd", None) != ["/sbin/init"]:
        yield "another command than /sbin/init in its configuration"
    known = {"architecture", "created", "history", "os", "rootfs"}
    yield from (f"unknown configuration: {name}" for name in [*inside, *(config.keys() - known)])


def main():
    problems, paths = list(configuration()), []
    database = sqlite3.connect(f"file:{ROOT}/usr/lib/sysimage/rpm/rpmdb.sqlite?mode=ro&immutable=1", uri=True)
    packages = [signed_part(blob) for (blob,) in database.execute("SELECT blob FROM Packages")]
    with tempfile.TemporaryDirectory() as folder, concurrent.futures.ThreadPoolExecutor() as pool:
        keyring = os.path.join(folder, "keyring.gpg")
        subprocess.run(["gpg", "--homedir", folder, "--quiet", "--yes", "--dearmor", "-o", keyring, KEY], check=True)
        good = list(pool.map(lambda one: is_signed(one[0], one[2], keyring, folder), packages))
    for (_, tags, _), one in zip(packages, good):
        if not one:
            problems.append(f"package without Fedora's signature: {tags[NAME][0].decode()}")

    # What the packages say of each path (several may have the same one). A
    # path that a package names without giving the file is none of its files.
    users, groups = ids("passwd"), ids("group")
    owned = {}
    for _, tags, _ in packages:
        if any(tags.get(DIGESTS, [])) and tags.get(ALGORITHM, (0,))[0] != SHA256:
            problems.append(f"package with other checksums than SHA-256: {tags[NAME][0].decode()}")
        for number, base in enumerate(tags.get(BASENAMES, [])):
            if tags[FLAGS][number] & GHOST:
                continue
            path = (tags[DIRNAMES][tags[DIRINDEXES][number]] + base).decode()
            owned.setdefault(place(path), []).append((
                tags[MODES][number], tags[DIGESTS][number].decode(), tags[LINKS][number].decode(),
                users.get(tags[USERS][number]), groups.get(tags[GROUPS][number]),
                bool(CAPS in tags and tags[CAPS][number])))

    known = read_list()
    for folder, folders, files in os.walk(ROOT):
        here = os.path.relpath(folder, ROOT) if folder != ROOT else ""
        if here == "sysroot/ostree":  # (02-desktop-base.sh takes it out)
            folders.clear()
            continue
        paths += [os.path.join(here, name) for name in folders + files]
    with concurrent.futures.ThreadPoolExecutor() as pool:
        problems += [found for found in pool.map(lambda path: problem(path, owned, known), paths) if found]
    for found in sorted(problems):
        print(f"::error::Base image: {found}")
    print(f"Base image: {len(packages)} packages, {len(paths)} files, {len(problems)} problems")
    return 1 if problems else 0


def read_list():
    """verify-base.txt: its lines by their first word."""
    known = {"written": [], "folders": set(), "file": set(), "link": set()}
    with open(LIST, encoding="utf-8") as file:
        for line in file:
            kind, *rest = line.split("#")[0].split() or [""]
            if kind == "written":
                known[kind].append(rest[0])
            elif kind == "folders":
                known[kind].add(rest[0])
            elif kind:
                known[kind].add(tuple(rest))
    return known


def problem(path, owned, known):
    """What is wrong with a file of the image, if anything."""
    info = os.lstat(os.path.join(ROOT, path))
    kind = stat.S_IFMT(info.st_mode)
    claims = [claim for claim in owned.get(path, []) if stat.S_IFMT(claim[0]) == kind]
    if stat.S_ISLNK(kind):
        # A link leads where its package says, or to a file of the image, which
        # is checked too
        target = os.readlink(os.path.join(ROOT, path))
        if target in {claim[2] for claim in claims} or ("/" + path, target) in known["link"]:
            return None
        if resolve(path) and os.path.exists(os.path.join(ROOT, resolve(path))):
            return None
        return f"unknown link: link /{path} {target}"
    found = rights(path, info)
    given = {(mode & SPECIAL, user, group if mode & GROUP else 0, capabilities)
             for mode, _, _, user, group, capabilities in claims}
    if found not in given | {(0, 0, 0, False)}:
        return f"rights that its package does not give: /{path} {found}"
    if stat.S_ISDIR(kind):
        return None
    if not stat.S_ISREG(kind):
        return f"neither a file, a folder nor a link: /{path}"
    if any(fnmatch.fnmatchcase("/" + path, pattern) for pattern in known["written"]):
        return None
    if "/" + path in known["folders"]:
        with open(os.path.join(ROOT, path), encoding="utf-8") as file:
            return next((f"more than folders of /var: /{path}: {line.strip()}" for line in file
                         if not re.match(r"#|[dL] /var/", line)), None)
    digest = sha256(path)
    if digest in {claim[1] for claim in claims} or (digest, "/" + path) in known["file"]:
        return None
    return f"unknown content: file {digest} /{path}"


def rights(path, info):
    """What a file gives to who runs it, and who may change it."""
    try:
        capabilities = os.getxattr(os.path.join(ROOT, path), "security.capability", follow_symlinks=False)
    except OSError:
        capabilities = b""
    return (info.st_mode & SPECIAL, info.st_uid, info.st_gid if info.st_mode & GROUP else 0, bool(capabilities))


if __name__ == "__main__":
    sys.exit(main())
