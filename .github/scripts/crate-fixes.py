#!/usr/bin/env python3
"""The known flaws of the crates in our programs, added to the lists that
fedora-fixes.py reads.

The crates of an image are those that the apps' Cargo.lock takes from
crates.io, at the commit the image was built from. The flaws come from the OSV
database, which holds RustSec's and GitHub's. A flaw counts from the day it is
public and has a fixed version, whichever is later. Left out: notices that are
no flaw (a crate no longer maintained) and what deny.toml accepts by name,
unless a compatible version fixes it.

Usage: crate-fixes.py RESULTS --images NAME...
       crate-fixes.py --self-test
RESULTS holds, for each image and channel (stable, testing), NAME.CHANNEL.json
(the list to complete) and NAME.CHANNEL.commit. An image without a list, which
could not be read, is passed over: fedora-fixes.py tells. When the crates
cannot be checked, crates.error says why, and Fedora's lists stay as they are.
"""
import argparse
import contextlib
import http.client
import io
import json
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
# RustSec's notices that are no flaw. "unsound" is one: a memory error
NO_FLAW = {"unmaintained", "notice"}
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
        except (OSError, http.client.HTTPException) as error:
            refused = isinstance(error, urllib.error.HTTPError) and error.code < 500 and error.code != 429
            if not wait or refused:
                raise OSError(f"{url}: {error!r}") from error
            time.sleep(wait)


def order(version):
    """A version as something to compare (semver.org, point 11)"""
    numbers, _, before = version.partition("+")[0].partition("-")
    parts = [(0, int(part), "") if part.isdigit() else (1, 0, part) for part in before.split(".") if part]
    return tuple(int(number) for number in f"{numbers}.0.0".split(".")[:3]), not parts, parts


def fixed_in(flaw, crate, version):
    """The version that fixes a flaw for this one, "" when there is none yet.
    None when this version is not affected."""
    fix = None
    for affected in flaw.get("affected", []):
        if (affected["package"]["ecosystem"], affected["package"]["name"]) != ("crates.io", crate):
            continue
        if version in affected.get("versions", []):
            fix = ""
        for span in affected.get("ranges", []):
            inside = False
            for event in span["events"] if span["type"] != "GIT" else []:
                [(kind, bound)] = event.items()
                bound = order("0.0.0-0" if bound == "0" else bound)
                if kind == "introduced":
                    inside = inside or order(version) >= bound
                elif kind == "fixed" and inside:
                    if order(version) < bound:
                        return event["fixed"]
                    inside = False
                elif kind == "last_affected" and inside:
                    inside = order(version) <= bound
            if inside:
                fix = ""
    return fix


def flaws(database):
    """The flaws of each crate, once each: RustSec's record rather than
    GitHub's of the same flaw, whose severity it takes"""
    def concerned(flaw):
        return {affected["package"]["name"] for affected in flaw.get("affected", [])
                if affected["package"]["ecosystem"] == "crates.io"}
    known = {flaw["id"]: flaw for flaw in database if not flaw.get("withdrawn")}
    severities = {}
    for flaw in known.values():
        severity = SEVERITY.get((flaw.get("database_specific") or {}).get("severity"))
        for name in [flaw["id"], *flaw.get("aliases", [])] if severity else []:
            severities[name] = severity
    crates = {}
    for name, flaw in known.items():
        names = {name, *flaw.get("aliases", [])}
        # (GitHub can name more crates than RustSec does)
        told = set() if name.startswith("RUSTSEC-") else set().union(*(
            concerned(known[each]) for each in names if each.startswith("RUSTSEC-") and each in known))
        for affected in flaw.get("affected", []):
            if (affected["package"]["ecosystem"] == "crates.io" and affected["package"]["name"] not in told
                    and (affected.get("database_specific") or {}).get("informational") not in NO_FLAW):
                crates.setdefault(affected["package"]["name"], {})[name] = (
                    flaw, next((severities[each] for each in sorted(names) if each in severities), "Unknown"))
    return crates


def seconds(when):
    return int(datetime.fromisoformat(when).timestamp())


def compatible(version, fixed):
    """Whether `cargo update` can go from `version` to `fixed`: the numbers up
    to the first one that is not 0 are the same (cargo's semver rule)."""
    numbers, fixed_numbers = order(version)[0], order(fixed)[0]
    kept = next((index for index, number in enumerate(numbers) if number), 2) + 1
    return numbers[:kept] == fixed_numbers[:kept]


def missing(lock, crates, released, accepted=frozenset()):
    """An entry for each flaw of the crates of a lock file, in the form of
    dnf's lists. `released` gives the day a version of a crate came out. A flaw
    accepted by name (deny.toml) is left out, unless a drop-in fix exists for
    this version: then a channel without it is still waiting, so it stays in.
    That keeps a stuck version quiet, while a version that is only an update
    away is still reported for stable."""
    entries = []
    for package in tomllib.loads(lock)["package"]:
        crate, version = package["name"], package["version"]
        if package.get("source") != REGISTRY:
            continue
        for name, (flaw, severity) in sorted(crates.get(crate, {}).items()):
            fixed = fixed_in(flaw, crate, version)
            if fixed is None:
                continue
            if {name, *flaw.get("aliases", [])} & accepted and not (fixed and compatible(version, fixed)):
                continue
            days = [flaw["published"], *([released(crate, fixed)] if fixed else [])]
            entries.append({
                "name": name, "type": "security", "severity": severity, "ours": True, "fixed": bool(fixed),
                "nevra": f"{crate}-{version}-crate", "buildtime": max(map(seconds, days))})
    return entries


def released(crate, version):
    folder = f"{len(crate)}/{crate[0]}" if len(crate) == 3 else str(len(crate)) if len(crate) < 3 \
        else f"{crate[:2]}/{crate[2:4]}"
    for line in fetch(INDEX.format(folder.lower(), crate.lower())).splitlines():
        entry = json.loads(line)
        if order(entry["vers"]) == order(version) and entry.get("pubtime"):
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
        flaw("RUSTSEC-2027-0004", "inflate", since, {"last_affected": "1.4.1"}, informational="unsound"),
        flaw("RUSTSEC-2027-0005", "inflate", since, until),
        flaw("RUSTSEC-2027-0006", "inflate", since, until, withdrawn="2027-01-06T00:00:00Z"),
        flaw("GHSA-b", "other", {"introduced": "0"}, {"fixed": "0.2"}, database_specific={"severity": "LOW"}),
        flaw("GHSA-c", "other", since, {"fixed": "0.2"}, aliases=["RUSTSEC-2027-0001"]),
        flaw("MAL-2027-1", "other"),
    ]
    database[-3]["affected"][0]["ranges"][0]["type"] = "ECOSYSTEM"
    database[-1]["affected"][0]["versions"] = ["0.1.9"]
    crates = flaws(database)
    lock = "\n".join(f'[[package]]\nname = "{name}"\nversion = "{version}"\n{source}' for name, version, source in (
        ("inflate", "1.4.1", f'source = "{REGISTRY}"'), ("inflate", "2.0.0", f'source = "{REGISTRY}"'),
        ("other", "0.1.9", f'source = "{REGISTRY}"'), ("other", "0.1.0", ""),
        ("other", "0.1.0", 'source = "git+https://github.com/o/other"')))
    days = {"1.4.2": "2027-01-01T00:00:00Z", "2.0.0-rc.2": "2027-01-09T00:00:00Z", "0.2": "2026-12-01T00:00:00Z"}
    found = missing(lock, crates, lambda _, version: days[version])
    assert [(each["name"], each["severity"], each["nevra"]) for each in found] == [
        ("RUSTSEC-2027-0001", "Important", "inflate-1.4.1-crate"),
        ("RUSTSEC-2027-0002", "Unknown", "inflate-1.4.1-crate"),
        ("RUSTSEC-2027-0004", "Unknown", "inflate-1.4.1-crate"),
        ("RUSTSEC-2027-0005", "Unknown", "inflate-1.4.1-crate"),
        ("GHSA-b", "Low", "other-0.1.9-crate"),
        ("GHSA-c", "Important", "other-0.1.9-crate"),
        ("MAL-2027-1", "Unknown", "other-0.1.9-crate")], found
    assert [each["fixed"] for each in found] == [True, True, False, True, True, True, False], found
    # A flaw accepted by name is left out, unless a drop-in fix exists for this
    # version, when a channel without it is still waiting: 0002 only moves to
    # the next major, so it goes, and 0005 is a patch away, so it stays
    scoped = missing(lock, crates, lambda _, version: days[version], {"RUSTSEC-2027-0002", "RUSTSEC-2027-0005"})
    assert [(each["name"], each["fixed"]) for each in scoped] == [
        ("RUSTSEC-2027-0001", True), ("RUSTSEC-2027-0004", False), ("RUSTSEC-2027-0005", True),
        ("GHSA-b", True), ("GHSA-c", True), ("MAL-2027-1", False)], scoped
    assert compatible("6.5.0", "6.9.0") and not compatible("5.19.0", "6.9.0")
    assert compatible("0.8.0", "0.8.4") and not compatible("0.8.0", "0.9.11")
    assert not compatible("0.0.3", "0.0.4")
    # Public after the fix, then fixed after it was public
    assert [each["buildtime"] for each in found[:2]] == [seconds("2027-01-05T12:00:00Z"), seconds(days["2.0.0-rc.2"])]
    ordered = ["1.0.0-0", "1.0.0-alpha", "1.0.0-alpha.1", "1.0.0-alpha.beta", "1.0.0-beta.2", "1.0.0-beta.11",
               "1.0.0-rc.1", "1.0.0", "1.2.0", "1.10.0"]
    assert sorted(ordered, key=order) == ordered and order("1.0.0+a") == order("1.0.0+b") == order("1.0")
    with tempfile.TemporaryDirectory() as tmp, contextlib.redirect_stdout(io.StringIO()):
        folder = Path(tmp)
        (folder / "a.stable.json").write_text('[{"name": "FEDORA-1"}]')
        (folder / "a.stable.commit").write_text("c1\n")
        (folder / "a.testing.error").write_text("pull failed")
        complete(folder, ["a"], crates, lambda commit: {"c1": lock}[commit], lambda _, version: days[version])
        assert len(json.loads((folder / "a.stable.json").read_text())) == 8
        assert not (folder / "a.testing.json").exists() and not (folder / "crates.error").exists()
        # An image that does not say its commit: Fedora's list stays
        (folder / "a.stable.json").write_text('[{"name": "FEDORA-1"}]')
        (folder / "a.stable.commit").write_text("\n")
        complete(folder, ["a"], crates, lambda commit: {"c1": lock}[commit], lambda _, version: days[version])
        assert json.loads((folder / "a.stable.json").read_text()) == [{"name": "FEDORA-1"}]
        assert "a:stable" in (folder / "crates.error").read_text()
    print("crate-fixes.py: self-test passed")


def not_checked(folder, why):
    """Whatever goes wrong here, fedora-fixes.py still reports Fedora's fixes"""
    print(f"::error::The crates of our programs could not be checked: {why}")
    (folder / "crates.error").write_text(f"{why}\n")


def complete(folder, images, crates, lock_of, day_of, accepted=frozenset()):
    for image in images:
        for channel in CHANNELS:
            path = folder / f"{image}.{channel}.json"
            if not path.exists() or (folder / f"{image}.{channel}.error").exists():
                continue
            try:
                commit = (folder / f"{image}.{channel}.commit").read_text().strip()
                if not commit:
                    raise ValueError("the image does not say its commit")
                lock = lock_of(commit)
                found = missing(lock, crates, day_of, accepted)
            except Exception as error:
                not_checked(folder, f"{image}:{channel}: {error!r}")
                return
            path.write_text(json.dumps(json.loads(path.read_text()) + found))
            others = lock.count('source = "git+')
            print(f"{image}:{channel} ({commit[:8]}): {len(found)} flaws of crates, "
                  f"{others} crates from git not looked up")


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
    try:
        ignored = tomllib.loads((ROOT / "deny.toml").read_text())["advisories"].get("ignore", [])
        accepted = {each if isinstance(each, str) else each.get("id") for each in ignored}
        with zipfile.ZipFile(io.BytesIO(fetch(OSV))) as archive:
            crates = flaws([json.loads(archive.read(name)) for name in archive.namelist()])
    except Exception as error:
        not_checked(args.results, repr(error))
        return
    complete(args.results, args.images, crates,
             lambda commit: fetch(LOCK.format(commit)).decode(), released, accepted)


if __name__ == "__main__":
    main()
