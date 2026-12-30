#!/usr/bin/python3 -I
"""Checks an image of Fedora's before a build starts from it.

Fedora signs its packages, not its images. So, with nothing of it running:
- each package in its database carries a signature of Fedora's key,
- each file of these packages is there, as the package has it (content, link,
  rights that count, owner, capabilities),
- what else it has or lacks is in its list, with the content when it matters,
- so is its configuration, which a build runs or takes (ONBUILD, ENV).

verify-base.py ROOT KEY LIST CONFIG (as root: some files are root's alone)
"""
import base64
import concurrent.futures
import functools
import glob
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
# The certificates to trust, from the package ca-certificates
CERTIFICATES = "usr/share/pki/ca-trust-source/ca-bundle.trust.p11-kit"
MAGIC = bytes.fromhex("8eade80100000000")

# rpm's tags (rpmtag.h)
IMMUTABLE = 63
PUBKEYS, RSAHEADER, OPENPGP = 266, 268, 278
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
    for path in (os.path.join(ROOT, folder, name) for folder in ("usr/lib", "etc")):
        if not os.path.exists(path):  # (/usr/lib has them in a bootable image)
            continue
        with open(path, encoding="utf-8") as file:
            for line in file:
                fields = line.split(":")
                table[fields[0].encode()] = int(fields[2])
    return table


def configuration(expected):
    """What an image's configuration has and that its list does not."""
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
    for name in sorted(inside.keys() | expected.keys()):
        if inside.get(name) != expected.get(name):
            yield f"unknown configuration: config {name} {json.dumps(inside.get(name), separators=(',', ':'))}"
    known = {"architecture", "author", "created", "history", "os", "rootfs"}
    yield from (f"unknown configuration: {name}" for name in config.keys() - known)


def main():
    known = read_list()
    problems, paths = list(configuration(known["config"])), [""]
    database = sqlite3.connect(f"file:{ROOT}/usr/lib/sysimage/rpm/rpmdb.sqlite?mode=ro&immutable=1", uri=True)
    entries = [signed_part(blob) for (blob,) in database.execute("SELECT blob FROM Packages")]
    # (the keys that dnf accepts are there too, as packages without files)
    keys = [tags for _, tags, _ in entries if tags[NAME][0] == b"gpg-pubkey"]
    packages = [entry for entry in entries if entry[1][NAME][0] != b"gpg-pubkey"]
    with tempfile.TemporaryDirectory() as folder, concurrent.futures.ThreadPoolExecutor() as pool:
        keyring = os.path.join(folder, "keyring.gpg")
        subprocess.run(["gpg", "--homedir", folder, "--quiet", "--yes", "--dearmor", "-o", keyring, KEY], check=True)
        with open(keyring, "rb") as file:
            fedora = file.read()
        problems += ["another package key than Fedora's" for tags in keys
                     if [base64.b64decode(key) for key in tags.get(PUBKEYS, [])] != [fedora]]
        good = list(pool.map(lambda one: is_signed(one[0], one[2], keyring, folder), packages))
    for (_, tags, _), one in zip(packages, good):
        if not one:
            problems.append(f"package without Fedora's signature: {tags[NAME][0].decode()}")

    # What the packages say of each path (several may have the same one). A
    # path that a package names without giving the file is none of its files,
    # but where a link leads is said there too.
    users, groups = ids("passwd"), ids("group")
    owned, links = {}, set()
    for _, tags, _ in packages:
        if any(tags.get(DIGESTS, [])) and tags.get(ALGORITHM, (0,))[0] != SHA256:
            problems.append(f"package with other checksums than SHA-256: {tags[NAME][0].decode()}")
        for number, base in enumerate(tags.get(BASENAMES, [])):
            path = place((tags[DIRNAMES][tags[DIRINDEXES][number]] + base).decode())
            if stat.S_ISLNK(tags[MODES][number]):
                links.add((path, tags[LINKS][number].decode()))
            if tags[FLAGS][number] & GHOST:
                continue
            owned.setdefault(path, []).append((
                tags[MODES][number], tags[DIGESTS][number].decode(),
                users.get(tags[USERS][number]), groups.get(tags[GROUPS][number]),
                bool(CAPS in tags and tags[CAPS][number])))

    for folder, folders, files in os.walk(ROOT):
        here = os.path.relpath(folder, ROOT) if folder != ROOT else ""
        if here == "sysroot/ostree":  # (02-desktop-base.sh takes it out)
            folders.clear()
            continue
        paths += [os.path.join(here, name) for name in folders + files]
    with concurrent.futures.ThreadPoolExecutor() as pool:
        problems += [found for found in pool.map(lambda path: problem(path, owned, links, known), paths) if found]
    problems += [f"file of a package that is not there: missing /{path}" for path in owned.keys() - set(paths)
                 if not listed("/" + path, known["missing"])]
    image = os.path.basename(LIST)
    for found in sorted(problems):
        print(f"::error::{image}: {found}")
    print(f"{image}: {len(packages)} packages, {len(paths)} files, {len(problems)} problems")
    return 1 if problems else 0


def read_list():
    """The image's list: its lines by their first word."""
    known = {"config": {}, "written": [], "certificates": [], "missing": [], "links": [], "folders": set(), "file": set(), "link": set()}
    with open(LIST, encoding="utf-8") as file:
        for line in file:
            kind, *rest = line.split("#")[0].split() or [""]
            if kind == "config":
                known[kind][rest[0]] = json.loads(" ".join(rest[1:]))
            elif kind in ("written", "certificates", "missing"):
                known[kind].append(re.compile(glob.translate(rest[0], recursive=True, include_hidden=True)))
            elif kind == "links":
                known[kind].append(re.compile(" ".join(rest)))
            elif kind == "folders":
                known[kind].add(rest[0])
            elif kind:
                known[kind].add(tuple(rest))
    return known


def listed(name, patterns):
    return any(pattern.fullmatch(name) for pattern in patterns)


def problem(path, owned, links, known):
    """What is wrong with a file of the image, if anything."""
    info = os.lstat(os.path.join(ROOT, path))
    kind = stat.S_IFMT(info.st_mode)
    claims = [claim for claim in owned.get(path, []) if stat.S_IFMT(claim[0]) == kind]
    if stat.S_ISLNK(kind):
        target = os.readlink(os.path.join(ROOT, path))
        if (path, target) in links or ("/" + path, target) in known["link"]:
            return None
        # (a pattern is for the links that no package has: it lets none take
        # the place of a package's file)
        if path not in owned and (listed(f"/{path} {target}", known["links"]) or (
                listed("/" + path, known["written"]) and os.path.exists(os.path.join(ROOT, resolve(path))))):
            return None
        return f"unknown link: link /{path} {target}"
    found = rights(path, info)
    given = {(mode & SPECIAL, user, group if mode & GROUP else 0, capabilities)
             for mode, _, user, group, capabilities in claims}
    if found not in given | {(0, 0, 0, False)}:
        return f"rights that its package does not give: /{path} {found}"
    if stat.S_ISDIR(kind):
        return None if claims or path not in owned else f"a folder in place of a package's file: /{path}"
    if not stat.S_ISREG(kind):
        return f"neither a file, a folder nor a link: /{path}"
    if listed("/" + path, known["certificates"]) and certificates(path):
        return None if certificates(path) <= certificates(CERTIFICATES) else f"a certificate that no package has: /{path}"
    if listed("/" + path, known["written"]):
        return None
    if "/" + path in known["folders"]:
        with open(os.path.join(ROOT, path), encoding="utf-8") as file:
            return next((f"more than folders of /var: /{path}: {line.strip()}" for line in file
                         if not re.match(r"#|[dL] /var/", line)), None)
    digest = sha256(path)
    if digest in {claim[1] for claim in claims} or (digest, "/" + path) in known["file"]:
        return None
    return f"unknown content: file {digest} /{path}"


@functools.cache
def certificates(path):
    """The certificates of a file of the image, with the kind of each."""
    with open(os.path.join(ROOT, path), "rb") as file:
        return {(kind, b"".join(one.split())) for kind, one in re.findall(b"-----BEGIN (.+?)-----(.+?)-----END", file.read(), re.S)}


def rights(path, info):
    """What a file gives to who runs it, and who may change it."""
    try:
        capabilities = os.getxattr(os.path.join(ROOT, path), "security.capability", follow_symlinks=False)
    except OSError:
        capabilities = b""
    return (info.st_mode & SPECIAL, info.st_uid, info.st_gid if info.st_mode & GROUP else 0, bool(capabilities))


if __name__ == "__main__":
    sys.exit(main())
