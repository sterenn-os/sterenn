#!/usr/bin/env python3
"""The known flaws of the crates in our programs that have a fixed version,
added to the lists that fedora-fixes.py reads.

The crates of an image are those of the apps' Cargo.lock at the commit the
image was built from. The flaws come from the OSV database, which holds
RustSec's and GitHub's. A flaw counts from the day it is public and has a
fixed version, whichever is later. Left out: notices that are no flaw (a crate
no longer maintained), a flaw without a fixed version (the lint and the weekly
check stop on those) and what deny.toml accepts by name.

Usage: crate-fixes.py RESULTS --images NAME...
       crate-fixes.py --self-test
RESULTS holds, for each image and channel (stable, testing), NAME.CHANNEL.json
(the list to complete) and NAME.CHANNEL.commit. An image without a list, which
could not be read, is passed over: fedora-fixes.py tells.
"""
import argparse
import io
import json
import sys
import tempfile
import time
import tomllib
import urllib.error
import urllib.request
import zipfile
from datetime import datetime
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
OSV = "https://osv-vulnerabilities.storage.googleapis.com/crates.io/all.zip"
LOCK = "https://raw.githubusercontent.com/sterenn-os/sterenn/{}/build_files/first_steps/Cargo.lock"
INDEX = "https://index.crates.io/{}/{}"
REGISTRY = "registry+https://github.com/rust-lang/crates.io-index"
CHANNELS = ("stable", "testing")
# GitHub's words for a severity, in Fedora's
SEVERITY = {"CRITICAL": "Critical", "HIGH": "Important", "MODERATE": "Moderate", "LOW": "Low"}


def fetch(url):
    request = urllib.request.Request(url, headers={"User-Agent": "sterenn-crate-fixes"})
    for wait in (10, 30, 0):
        try:
            with urllib.request.urlopen(request, timeout=60) as answer:
                return answer.read()
        except OSError as error:
            if not wait or isinstance(error, urllib.error.HTTPError) and error.code < 500:
                sys.exit(f"::error::{url}: {error}")
            time.sleep(wait)


def order(version):
    """A version as something to compare (semver.org, point 11)"""
    numbers, _, before = version.partition("+")[0].partition("-")
    parts = [(0, int(part), "") if part.isdigit() else (1, 0, part) for part in before.split(".") if part]
    return tuple(int(number) for number in numbers.split(".")), not parts, parts


def fixed_in(flaw, crate, version):
    """The version that fixes a flaw for this one. None when this version is
    not affected, or has no fix."""
    for affected in flaw.get("affected", []):
        if (affected["package"]["ecosystem"], affected["package"]["name"]) != ("crates.io", crate):
            continue
        for span in affected.get("ranges", []):
            open_since = False
            for event in span["events"] if span["type"] == "SEMVER" else []:
                [(kind, bound)] = event.items()
                bound = order("0.0.0-0" if bound == "0" else bound)
                if kind == "introduced":
                    open_since = order(version) >= bound
                elif kind == "fixed" and open_since:
                    if order(version) < bound:
                        return event["fixed"]
                    open_since = False
    return None


def flaws(database, accepted):
    """The flaws of each crate, once each: RustSec's record rather than
    GitHub's of the same flaw, whose severity it takes"""
    known = {flaw["id"]: flaw for flaw in database if not flaw.get("withdrawn")}
    severities = {}
    for flaw in known.values():
        severity = SEVERITY.get((flaw.get("database_specific") or {}).get("severity"))
        for name in [flaw["id"], *flaw.get("aliases", [])] if severity else []:
            severities[name] = severity
    crates = {}
    for name, flaw in known.items():
        names = {name, *flaw.get("aliases", [])}
        if names & accepted or not name.startswith("RUSTSEC-") and any(
                each.startswith("RUSTSEC-") and each in known for each in names):
            continue
        for affected in flaw.get("affected", []):
            if (affected["package"]["ecosystem"] == "crates.io"
                    and not (affected.get("database_specific") or {}).get("informational")):
                crates.setdefault(affected["package"]["name"], {})[name] = (
                    flaw, next((severities[each] for each in sorted(names) if each in severities), "Unknown"))
    return crates


def seconds(when):
    return int(datetime.fromisoformat(when).timestamp())


def missing(lock, crates, released):
    """An entry for each fix that the crates of a lock file lack, in the form
    of dnf's lists. `released` gives the day a version of a crate came out."""
    entries = []
    for package in tomllib.loads(lock)["package"]:
        crate, version = package["name"], package["version"]
        if package.get("source") != REGISTRY:
            continue
        for name, (flaw, severity) in sorted(crates.get(crate, {}).items()):
            if fixed := fixed_in(flaw, crate, version):
                entries.append({
                    "name": name, "type": "security", "severity": severity, "ours": True,
                    "nevra": f"{crate}-{version}-crate",
                    "buildtime": max(seconds(flaw["published"]), seconds(released(crate, fixed)))})
    return entries


def released(crate, version):
    folder = f"{len(crate)}/{crate[0]}" if len(crate) == 3 else str(len(crate)) if len(crate) < 3 \
        else f"{crate[:2]}/{crate[2:4]}"
    for line in fetch(INDEX.format(folder.lower(), crate.lower())).splitlines():
        entry = json.loads(line)
        if entry["vers"] == version and entry.get("pubtime"):
            return entry["pubtime"]
    # Not told: the flaw's own day counts
    return "1970-01-01T00:00:00Z"


def self_test():
    def flaw(name, crate, *events, aliases=(), **more):
        return {"id": name, "published": "2027-01-05T12:00:00Z", "aliases": list(aliases), "affected": [{
            "package": {"name": crate, "ecosystem": "crates.io", "purl": f"pkg:cargo/{crate}"},
            "ranges": [{"type": "SEMVER", "events": list(events)}],
            "database_specific": {"informational": more.pop("informational", None)}}], **more}

    since, until = {"introduced": "0.0.0-0"}, {"fixed": "1.4.2"}
    database = [
        flaw("RUSTSEC-2027-0001", "inflate", since, until, aliases=["GHSA-a"]),
        flaw("GHSA-a", "inflate", since, until, aliases=["RUSTSEC-2027-0001"],
             database_specific={"severity": "HIGH"}),
        flaw("RUSTSEC-2027-0002", "inflate", since, {"fixed": "1.0.0"}, {"introduced": "1.4.0"}, {"fixed": "2.0.0-rc.2"}),
        flaw("RUSTSEC-2027-0003", "inflate", since, informational="unmaintained"),
        flaw("RUSTSEC-2027-0004", "inflate", since),
        flaw("RUSTSEC-2027-0005", "inflate", since, until),
        flaw("RUSTSEC-2027-0006", "inflate", since, until, withdrawn="2027-01-06T00:00:00Z"),
        flaw("GHSA-b", "other", {"introduced": "0"}, {"fixed": "0.2.0"}, database_specific={"severity": "LOW"}),
    ]
    crates = flaws(database, {"RUSTSEC-2027-0005"})
    lock = "\n".join(f'[[package]]\nname = "{name}"\nversion = "{version}"\n{source}' for name, version, source in (
        ("inflate", "1.4.1", f'source = "{REGISTRY}"'), ("inflate", "2.0.0", f'source = "{REGISTRY}"'),
        ("other", "0.1.9", f'source = "{REGISTRY}"'), ("other", "0.1.0", ""),
        ("other", "0.1.0", 'source = "git+https://github.com/o/other"')))
    days = {"1.4.2": "2027-01-01T00:00:00Z", "2.0.0-rc.2": "2027-01-09T00:00:00Z", "0.2.0": "2026-12-01T00:00:00Z"}
    found = missing(lock, crates, lambda _, version: days[version])
    assert [(each["name"], each["severity"], each["nevra"]) for each in found] == [
        ("RUSTSEC-2027-0001", "Important", "inflate-1.4.1-crate"),
        ("RUSTSEC-2027-0002", "Unknown", "inflate-1.4.1-crate"),
        ("GHSA-b", "Low", "other-0.1.9-crate")], found
    # Public after the fix, then fixed after it was public
    assert [each["buildtime"] for each in found[:2]] == [seconds("2027-01-05T12:00:00Z"), seconds(days["2.0.0-rc.2"])]
    ordered = ["1.0.0-0", "1.0.0-alpha", "1.0.0-alpha.1", "1.0.0-alpha.beta", "1.0.0-beta.2", "1.0.0-beta.11",
               "1.0.0-rc.1", "1.0.0", "1.2.0", "1.10.0"]
    assert sorted(ordered, key=order) == ordered and order("1.0.0+a") == order("1.0.0+b")
    with tempfile.TemporaryDirectory() as tmp:
        folder = Path(tmp)
        (folder / "a.stable.json").write_text('[{"name": "FEDORA-1"}]')
        (folder / "a.stable.commit").write_text("c1\n")
        (folder / "a.testing.error").write_text("pull failed")
        complete(folder, ["a"], crates, lambda commit: {"c1": lock}[commit], lambda _, version: days[version])
        assert len(json.loads((folder / "a.stable.json").read_text())) == 4
        assert not (folder / "a.testing.json").exists()
    print("crate-fixes.py: self-test passed")


def complete(folder, images, crates, lock_of, day_of):
    for image in images:
        for channel in CHANNELS:
            path = folder / f"{image}.{channel}.json"
            if not path.exists() or (folder / f"{image}.{channel}.error").exists():
                continue
            commit = (folder / f"{image}.{channel}.commit").read_text().strip()
            found = missing(lock_of(commit), crates, day_of)
            path.write_text(json.dumps(json.loads(path.read_text()) + found))
            print(f"{image}:{channel} ({commit[:8]}): {len(found)} fixes of crates missing")


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n", 1)[0])
    parser.add_argument("results", nargs="?", type=Path)
    parser.add_argument("--images", nargs="+")
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    if args.self_test:
        return self_test()
    if not args.results or not args.images:
        parser.error("RESULTS and --images are needed")
    ignored = tomllib.loads((ROOT / "deny.toml").read_text())["advisories"].get("ignore", [])
    accepted = {each if isinstance(each, str) else each["id"] for each in ignored}
    with zipfile.ZipFile(io.BytesIO(fetch(OSV))) as archive:
        database = [json.loads(archive.read(name)) for name in archive.namelist()]
    complete(args.results, args.images, flaws(database, accepted),
             lambda commit: fetch(LOCK.format(commit)).decode(), released)


if __name__ == "__main__":
    main()
