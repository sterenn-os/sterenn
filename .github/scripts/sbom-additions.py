#!/usr/bin/env python3
"""Adds to the image's SBOM (SPDX, made by Syft) what it does not find in the
image's files:

- the Rust crates built into our programs, as THIRD-PARTY.txt lists them
  (build_files/first_steps/licenses.py).
- what the build scripts take from GitHub at a pinned version: a script that
  names X_REPO="https://github.com/..." with X_VERSION or X_COMMIT.

It also makes the SBOM a valid one (`valid`).

Usage: sbom-additions.py <sbom.spdx.json> <THIRD-PARTY.txt>
       sbom-additions.py --self-test
"""
import json
import re
import sys
import tomllib
from pathlib import Path
from urllib.parse import quote

SCRIPTS = Path(__file__).resolve().parents[2] / "build_files"
LOCK = SCRIPTS / "first_steps/Cargo.lock"
REPO = re.compile(r'^([A-Z_]+)_REPO="https://github\.com/([\w.-]+)/([\w.-]+?)(?:\.git)?"', re.M)
CRATE = re.compile(r"^  ([\w-]+) (\d+\.\d+\.\d+\S*): (.+)$")
# A license as SPDX writes it, not a sentence that sends to a file
LICENCE = re.compile(r"[A-Za-z0-9.+-]+(?: (?:OR|AND|WITH) [A-Za-z0-9.+-]+)*")
OWN_LICENSE = re.compile(r"LicenseRef-[A-Za-z0-9.-]+")


def crates(text):
    """The crates of THIRD-PARTY.txt's list: name, version, licence"""
    listed = text.partition("\nCrates and licences:\n")[2]
    for line in listed.lstrip("\n").splitlines():
        found = CRATE.match(line)
        if not found:
            break
        yield found.groups()


def from_git():
    """The crates taken from a Git repository, not crates.io: where, by name
    and version (Cargo.lock)"""
    lock = tomllib.loads(LOCK.read_text(encoding="utf-8"))
    places = {}
    for crate in lock["package"]:
        found = re.match(r"(git\+https://[^?#]+)[^#]*#(\w+)$", crate.get("source", ""))
        if found:
            places[crate["name"], crate["version"]] = f"{found[1]}@{found[2]}"
    return places


def fetched(folder):
    """What the build scripts take from GitHub: owner, name, version"""
    for script in sorted(folder.glob("**/*.sh")):
        text = script.read_text(encoding="utf-8")
        for what, owner, name in REPO.findall(text):
            version = re.search(rf'^{what}_(?:VERSION|COMMIT)="([^"$]+)"', text, re.M)
            if not version:
                sys.exit(f"{script}: {what}_REPO has no {what}_VERSION nor {what}_COMMIT")
            yield owner, name, version[1]


def package(number, name, version, address, purl, licence="NOASSERTION"):
    return {
        "SPDXID": f"SPDXRef-Sterenn-{number}",
        "name": name,
        "versionInfo": version,
        "supplier": "NOASSERTION",
        "downloadLocation": address,
        "filesAnalyzed": False,
        "licenseConcluded": "NOASSERTION",
        "licenseDeclared": licence,
        "copyrightText": "NOASSERTION",
        "externalRefs": [{
            "referenceCategory": "PACKAGE-MANAGER",
            "referenceType": "purl",
            "referenceLocator": purl,
        }],
    }


def additions(third_party, folder):
    packages, places = [], from_git()
    for name, version, licence in crates(third_party):
        licence = licence.replace("/", " OR ")
        place, purl = places.get((name, version)), f"pkg:cargo/{name}@{version}"
        packages.append(package(
            len(packages), name, version, place or f"https://crates.io/crates/{name}/{version}",
            f"{purl}?vcs_url={quote(place, safe='/:')}" if place else purl,
            licence if LICENCE.fullmatch(licence) else "NOASSERTION"))
    built_in = len(packages)
    for owner, name, version in fetched(folder):
        packages.append(package(
            len(packages), name, version, f"git+https://github.com/{owner}/{name}@{version}",
            f"pkg:github/{owner.lower()}/{name.lower()}@{version}"))
    return packages, built_in


def valid(sbom):
    """The SBOM with what SPDX asks for: no relation to a file that it does
    not list (build-image.yml leaves the files out), and an entry for each
    license that is not on SPDX's list, which Syft writes for some only"""
    listed = {"SPDXRef-DOCUMENT", *(each["SPDXID"] for each in sbom["packages"])}
    licenses = list(sbom.get("hasExtractedLicensingInfos", []))
    used = {name for each in sbom["packages"] for key in ("licenseConcluded", "licenseDeclared")
            for name in OWN_LICENSE.findall(each.get(key, ""))}
    for name in sorted(used - {each["licenseId"] for each in licenses}):
        licenses.append({"licenseId": name, "name": name.removeprefix("LicenseRef-"), "extractedText": "NOASSERTION"})
    return sbom | {
        "hasExtractedLicensingInfos": licenses,
        "relationships": [each for each in sbom["relationships"]
                          if {each["spdxElementId"], each["relatedSpdxElement"]} <= listed],
    }


def self_test():
    text = ("Third-party crates\n\nCrates and licences:\n\n  serde 1.0.230: MIT OR Apache-2.0\n"
            "  cosmic-config 1.0.0: see its licence files\n\nCrates whose package has no licence file\n\n"
            "  zbus 5.1.0: MIT\n")
    packages, built_in = additions(text, SCRIPTS)
    assert built_in == 2, packages[:3]
    assert [p["licenseDeclared"] for p in packages[:2]] == ["MIT OR Apache-2.0", "NOASSERTION"]
    assert packages[0]["externalRefs"][0]["referenceLocator"] == "pkg:cargo/serde@1.0.230"
    assert packages[1]["downloadLocation"].startswith("git+https://github.com/pop-os/libcosmic")
    names = {p["name"] for p in packages[2:]}
    assert {"starship", "7zip", "nerd-fonts", "uupd", "uwelcome"} <= names, names
    assert len({p["SPDXID"] for p in packages}) == len(packages)

    def relation(one, other):
        return {"spdxElementId": one, "relationshipType": "OTHER", "relatedSpdxElement": other}
    described = relation("SPDXRef-DOCUMENT", "SPDXRef-Sterenn-0")
    packages[0]["licenseDeclared"] = "MIT AND LicenseRef-a AND (LicenseRef-B-1.0 OR MIT)"
    known = {"licenseId": "LicenseRef-a", "name": "a", "extractedText": "The text"}
    whole = valid({"packages": packages, "hasExtractedLicensingInfos": [known],
                   "relationships": [described, relation("SPDXRef-Sterenn-0", "SPDXRef-File-usr-bin-a")]})
    assert whole["relationships"] == [described], whole["relationships"]
    assert whole["hasExtractedLicensingInfos"] == [
        known, {"licenseId": "LicenseRef-B-1.0", "name": "B-1.0", "extractedText": "NOASSERTION"}]
    print(f"sbom-additions: {len(names)} pieces taken from GitHub: {', '.join(sorted(names))}")


def main():
    if sys.argv[1:] == ["--self-test"]:
        return self_test()
    file, third_party = map(Path, sys.argv[1:])
    sbom = json.loads(file.read_text(encoding="utf-8"))
    packages, built_in = additions(third_party.read_text(encoding="utf-8"), SCRIPTS)
    if built_in < 100:
        sys.exit(f"{third_party}: only {built_in} crates found")
    sbom["packages"] += packages
    file.write_text(json.dumps(valid(sbom), separators=(",", ":")), encoding="utf-8")
    print(f"SBOM: {built_in} crates and {len(packages) - built_in} pieces from GitHub added")
    return None


if __name__ == "__main__":
    main()
