#!/usr/bin/env python3
"""Compares the files of a family before and after a change of version, for
the update test (tests/vm-family.sh): what people set up or wrote must still
be there. A file that is gone or changed is an error, unless ALLOWED says who
rewrites it. A JSON file may gain keys, not lose what it held.

Usage: kept-files.py <before.tar.gz> <after.tar.gz> [folder...]
         folder: only the files under it, for example var/home/marie
       kept-files.py --self-test
"""
import difflib
import fnmatch
import io
import json
import sys
import tarfile

# Where a family's files are
ROOTS = ("etc", "var/home", "var/lib/sterenn", "var/lib/AccountsService")
# One line per account: lines may be added, not lost
LINES = ("etc/passwd", "etc/group", "etc/shadow", "etc/gshadow", "etc/subuid", "etc/subgid")
# What the system rewrites by itself, and what for. * matches "/" too
ALLOWED = {
    "etc/*-": "The copy before the last change of the accounts",
    "etc/.updated": "systemd's date of the last update",
    "etc/brave/policies/managed/zz-sterenn-child-*": "Browsers' rules, written again by the service",
    "etc/ld.so.cache": "The list of the libraries",
    "etc/opt/chrome/policies/managed/zz-sterenn-child-*": "Browsers' rules, written again by the service",
    "etc/pki/ca-trust/extracted/*": "Made from the certificates by update-ca-trust",
    "var/lib/sterenn/accounts.json*": "The accounts of each version",
    "var/lib/sterenn/backup/state.json": "Where the backup stands",
    "var/lib/sterenn/backup/ended": "Where the backup stands",
    "var/lib/sterenn/backup/pruned": "When the backup last dropped old copies",
    "var/lib/sterenn/browser-rules/*": "Browsers' rules, written again by the service",
    "var/lib/sterenn/parental-controls/*": "The time used, counted all along",
    "var/lib/sterenn/starts/*": "The starts of each version",
    "var/lib/sterenn/update-*": "The versions seen",
}
# What the system takes away by itself, and why
GONE = {
    "etc/sterenn/parental-controls/*": "Moved to /var, which the update test checks itself",
    "var/lib/sterenn/starts/tried": "The version being tried, until its login screen shows",
    "var/lib/sterenn/update-dropped": "The version not to install again, until a newer one",
    "var/lib/sterenn/update-hold": "The version set aside, until a newer one",
}


def files(path):
    """{path: bytes or the target of a link}"""
    found = {}
    with tarfile.open(path) as archive:
        for member in archive:
            name = member.name.removeprefix("./")
            if member.isfile():
                found[name] = archive.extractfile(member).read()
            elif member.issym():
                found[name] = f"-> {member.linkname}".encode()
    return found


def holds(new, old):
    """Whether a JSON value still has all that the old one had"""
    if isinstance(old, dict):
        return isinstance(new, dict) and all(key in new and holds(new[key], old[key]) for key in old)
    if isinstance(old, list):
        return isinstance(new, list) and len(new) >= len(old) and all(any(holds(n, o) for n in new) for o in old)
    return new == old


def same(name, old, new):
    if old == new:
        return True
    if name in LINES:
        return set(old.splitlines()) <= set(new.splitlines())
    try:
        return holds(json.loads(new), json.loads(old))
    except ValueError:
        return False


def shown(old, new):
    """What changed in a text, on one line"""
    try:
        lines = difflib.ndiff(old.decode().splitlines(), new.decode().splitlines())
    except UnicodeDecodeError:
        return ""
    return ": " + " | ".join(line for line in lines if line[0] in "+-")[:600]


def compare(before, after, *folders):
    """(errors, what was allowed)"""
    errors, allowed = [], []
    for name, old in sorted(before.items()):
        if folders and not name.startswith(tuple(f"{folder.rstrip('/')}/" for folder in folders)):
            continue
        new = after.get(name)
        if new is not None and same(name, old, new):
            continue
        what, expected = ("is gone", GONE) if new is None else ("has changed", ALLOWED)
        why = next((why for pattern, why in expected.items() if fnmatch.fnmatchcase(name, pattern)), None)
        if why:
            allowed.append(f"{name} {what} ({why})")
            continue
        errors.append(f"{name} {what}{'' if new is None else shown(old, new)}")
    return errors, allowed


def self_test():
    before = {
        "etc/hostname": b"family",
        "etc/passwd-": b"a",
        "etc/passwd": b"marie\nlea",
        "etc/group": b"marie\nlea",
        "etc/sterenn/parental-controls/lea.json": b"{}",
        "var/home/marie/letter.txt": b"kept",
        "var/home/marie/lost.txt": b"kept",
        "var/lib/sterenn/parental-controls/lea/2026-12.json": b"{}",
        "var/lib/sterenn/parental-controls/tom.json": b'{"today": 60}',
        "var/lib/sterenn/parental-rules/lea.json": b'{"limit": {"weekdays": 60}, "sites": ["a.org"]}',
        "var/lib/sterenn/parental-rules/tom.json": b'{"limit": {"weekdays": 60}}',
    }
    after = {
        "etc/hostname": b"sterenn",
        "etc/passwd-": b"b",
        "etc/passwd": b"root\nmarie\nlea",
        "etc/group": b"root\nmarie",
        "var/home/marie/letter.txt": b"kept",
        "var/lib/sterenn/parental-controls/tom.json": b'{"today": 90}',
        "var/lib/sterenn/parental-rules/lea.json": b'{"v": 2, "limit": {"weekdays": 60, "on": true}, "sites": ["b.org", "a.org"]}',
        "var/lib/sterenn/parental-rules/tom.json": b'{"limit": {"weekdays": 120}}',
    }
    errors, allowed = compare(before, after)
    assert [error.split()[0] for error in errors] == [
        "etc/group", "etc/hostname", "var/home/marie/lost.txt",
        "var/lib/sterenn/parental-controls/lea/2026-12.json", "var/lib/sterenn/parental-rules/tom.json"], errors
    assert [line.split(" (")[0] for line in allowed] == [
        "etc/passwd- has changed", "etc/sterenn/parental-controls/lea.json is gone",
        "var/lib/sterenn/parental-controls/tom.json has changed"], allowed
    assert [error.split()[0] for error in compare(before, after, "var/home/marie")[0]] == ["var/home/marie/lost.txt"]
    archive = io.BytesIO()
    with tarfile.open(fileobj=archive, mode="w:gz") as made:
        member = tarfile.TarInfo("./etc/hostname")
        member.size = 6
        made.addfile(member, io.BytesIO(b"family"))
    archive.seek(0)
    with tarfile.open(fileobj=archive) as made:
        assert made.getnames() == ["./etc/hostname"]
    print("kept-files.py: self-test OK")


def main():
    if sys.argv[1:] == ["--self-test"]:
        self_test()
        return
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    before, after = files(sys.argv[1]), files(sys.argv[2])
    errors, allowed = compare(before, after, *sys.argv[3:])
    for line in allowed:
        print(f"Expected: {line}")
    for line in errors:
        print(f"::error::{line}")
    counts = ", ".join(f"{sum(name.startswith(root) for name in before)} in {root}" for root in ROOTS)
    print(f"Files before: {counts}. {len(errors)} lost or changed, {len(allowed)} rewritten as expected")
    # Nothing to compare would pass for all kept
    empty = [folder for folder in sys.argv[3:] or ROOTS if not any(name.startswith(folder) for name in before)]
    for folder in empty:
        print(f"::error::Nothing was kept of {folder} before the update: nothing compared")
    if errors or empty:
        sys.exit(1)


if __name__ == "__main__":
    main()
