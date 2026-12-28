#!/usr/bin/env python3
"""The hardening of the system, against the rules of Fedora's security guide.

Usage: hardening.py <results of oscap xccdf eval>
       hardening.py --profile    the profile that the results are of
       hardening.py --self-test

tests/system/hardening.toml holds the rules that the system does not follow,
each with its reason. Says which rules fail that it does not have, and which
of its lines no longer fail.
"""
import io
import sys
import tomllib
import xml.etree.ElementTree as ElementTree
from pathlib import Path

RESULT = "{http://checklists.nist.gov/xccdf/1.2}"
RULE = "xccdf_org.ssgproject.content_rule_"


def results(file):
    """What the scan says of each rule"""
    found = {}
    for _, node in ElementTree.iterparse(file):
        if node.tag == f"{RESULT}rule-result":
            found[node.get("idref").removeprefix(RULE)] = (node.findtext(f"{RESULT}result"), node.get("severity"))
    return found


def compare(found, accepted):
    lines = []
    for rule, (result, severity) in sorted(found.items()):
        if result in ("fail", "error", "unknown") and rule not in accepted:
            lines.append(f"{rule}: {result}s, {severity}" if result == "fail" else f"{rule}: {result}, {severity}")
        elif result == "pass" and rule in accepted:
            lines.append(f"{rule} now passes: take it off the list")
    lines += [f"{rule} is not in the profile: take it off the list" for rule in accepted if rule not in found]
    return lines


def self_test():
    line = '<rule-result idref="{}{}" severity="high"><result>{}</result></rule-result>'
    results_of = {"one": "pass", "two": "fail", "three": "notapplicable"}
    text = f'<TestResult xmlns="{RESULT[1:-1]}">' \
        + "".join(line.format(RULE, *each) for each in results_of.items()) + "</TestResult>"
    found = results(io.StringIO(text))
    assert compare(found, {"two": "a reason"}) == []
    assert compare(found, {}) == ["two: fails, high"]
    assert compare(found, {"one": "", "two": "", "four": ""}) == [
        "one now passes: take it off the list", "four is not in the profile: take it off the list"]
    print("hardening.py: self-test OK")


def main():
    if sys.argv[1:] == ["--self-test"]:
        return self_test()
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    settings = tomllib.loads(Path(__file__).with_name("hardening.toml").read_text(encoding="utf-8"))
    if sys.argv[1] == "--profile":
        return print(settings["profile"])
    found = results(sys.argv[1])
    counts = {result: sum(1 for each, _ in found.values() if each == result) for result, _ in found.values()}
    print(", ".join(f"{count} {result}" for result, count in sorted(counts.items())))
    if counts.get("pass", 0) < 30:
        sys.exit("Few rules were looked at")
    accepted = {rule: reason for reason, rules in settings["accepted"].items() for rule in rules}
    lines = compare(found, accepted)
    print("\n".join(lines) or "The hardening is what the list says")
    return sys.exit(bool(lines))


if __name__ == "__main__":
    main()
