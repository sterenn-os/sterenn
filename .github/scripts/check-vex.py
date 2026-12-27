#!/usr/bin/env python3
"""Checks docs/sterenn.openvex.json, which tells the scanners why a known flaw
of a component does not affect Sterenn OS (OpenVEX 0.2.0):

- it has a statement for each flaw accepted by name (deny.toml, and ACCEPTED
  in tests/check-npm-audit.py). The Scorecard's list (osv-scanner.toml) names
  the same ones, beside the crates that are only no longer maintained.
- the statement of a flaw that is no longer accepted says that it is fixed.
- each statement gives what OpenVEX asks for with its status.
- the crates it names are still at that version in a Cargo.lock, until then.

Usage: check-vex.py
"""
import copy
import importlib.util
import json
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CRATES = ROOT / "build_files"
IMAGES = {f"pkg:oci/{name}?repository_url=ghcr.io/sterenn-os/{name}" for name in ("sterenn", "sterenn-nvidia")}
# What a statement must say, by status
NEEDED = {
    "fixed": (),
    "not_affected": ("justification", "impact_statement"),
    "affected": ("action_statement",),
    "under_investigation": ("status_notes",),
}
JUSTIFICATIONS = {
    "component_not_present", "vulnerable_code_not_present", "vulnerable_code_not_in_execute_path",
    "vulnerable_code_cannot_be_controlled_by_adversary", "inline_mitigations_already_exist"}
UNMAINTAINED = "no longer maintained, no known flaw"


def problems(vex, accepted, scorecard, locked):
    """What is wrong with the document, for the flaws accepted by name, those
    the Scorecard leaves out and the crates in use (addresses)"""
    found = [f"no {key}" for key in ("@context", "@id", "author", "timestamp", "version") if not vex.get(key)]
    if not vex.get("@context", "").startswith("https://openvex.dev/ns/"):
        found.append("not an OpenVEX document")
    names = [statement["vulnerability"]["name"] for statement in vex["statements"]]
    waiting = {statement["vulnerability"]["name"] for statement in vex["statements"] if statement.get("status") != "fixed"}
    found += [f"{name} is there {names.count(name)} times" for name in sorted(set(names)) if names.count(name) > 1]
    found += [f"no statement for {name}, accepted by name" for name in sorted(accepted - waiting)]
    found += [f"{name} is no longer accepted by name: is it fixed?" for name in sorted(waiting - accepted)]
    found += [f"osv-scanner.toml leaves {name} out, and it is not accepted by name" for name in sorted(scorecard - accepted)]
    for statement in vex["statements"]:
        name, status = statement["vulnerability"]["name"], statement.get("status")
        found += [f"{name}: {status} needs {key}" for key in NEEDED.get(status, ("a known status",)) if not statement.get(key)]
        if status == "not_affected" and statement.get("justification") not in JUSTIFICATIONS:
            found.append(f"{name}: OpenVEX has no justification {statement.get('justification')}")
        products = statement.get("products", [])
        if {product["@id"] for product in products} != IMAGES:
            found.append(f"{name}: not for both images")
        parts = {part["@id"] for product in products for part in product.get("subcomponents", [])}
        found += [f"{name}: {part} is in no Cargo.lock" for part in sorted(parts)
                  if part.startswith("pkg:cargo/") and part not in locked and name in waiting]
        if not parts:
            found.append(f"{name}: no component named")
    return found


def self_test():
    """Each rule finds what it is there for"""
    crate = "pkg:cargo/lru@0.16.4"
    statement = {"vulnerability": {"name": "RUSTSEC-2026-0253"}, "status": "not_affected",
                 "justification": "component_not_present", "impact_statement": "Not used",
                 "products": [{"@id": image, "subcomponents": [{"@id": crate}]} for image in sorted(IMAGES)]}
    vex = {"@context": "https://openvex.dev/ns/v0.2.0", "@id": "https://a", "author": "a", "timestamp": "t", "version": 1,
           "statements": [statement]}
    sound = (vex, {"RUSTSEC-2026-0253"}, {"RUSTSEC-2026-0253"}, {crate})
    assert not problems(*sound), problems(*sound)

    def refused(what, change):
        changed = copy.deepcopy(sound)
        change(changed[0]["statements"], *changed[1:])
        assert problems(*changed), f"accepted: {what}"
    refused("a flaw accepted without a statement", lambda says, accepted, *_: accepted.add("RUSTSEC-0000-0000"))
    refused("a statement left behind", lambda says, accepted, scorecard, _: (accepted.clear(), scorecard.clear()))
    refused("the same flaw twice", lambda says, *_: says.append(says[0]))
    refused("a flaw that only the Scorecard leaves out", lambda says, _, scorecard, __: scorecard.add("RUSTSEC-0000-0000"))
    refused("no reason", lambda says, *_: says[0].pop("impact_statement"))
    refused("a reason of our own", lambda says, *_: says[0].update(justification="harmless"))
    refused("another status", lambda says, *_: says[0].update(status="harmless"))
    refused("a flaw still accepted, as fixed", lambda says, *_: says[0].update(status="fixed"))
    refused("one image", lambda says, *_: says[0]["products"].pop())
    refused("a crate updated since", lambda says, _, __, locked: locked.clear())
    fixed = {"vulnerability": statement["vulnerability"], "status": "fixed", "products": statement["products"]}
    assert not problems(vex | {"statements": [fixed]}, set(), set(), set())


def main():
    self_test()
    vex = json.loads((ROOT / "docs/sterenn.openvex.json").read_text(encoding="utf-8"))
    accepted = {each["id"] for each in tomllib.loads((ROOT / "deny.toml").read_text())["advisories"]["ignore"]}
    spec = importlib.util.spec_from_file_location("npm_audit", ROOT / "tests/check-npm-audit.py")
    npm_audit = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(npm_audit)
    accepted |= set(npm_audit.ACCEPTED)
    ignored = tomllib.loads((CRATES / "first_steps/osv-scanner.toml").read_text())["IgnoredVulns"]
    scorecard = {each["id"] for each in ignored if not each["reason"].endswith(UNMAINTAINED)}
    locked = {f"pkg:cargo/{crate['name']}@{crate['version']}" for lock in sorted(CRATES.glob("*/Cargo.lock"))
              for crate in tomllib.loads(lock.read_text())["package"]}
    found = problems(vex, accepted, scorecard, locked)
    for problem in found:
        print(f"docs/sterenn.openvex.json: {problem}")
    if not found:
        print(f"VEX: {len(accepted)} flaws accepted by name, each with its statement")
    return bool(found)


if __name__ == "__main__":
    sys.exit(main())
