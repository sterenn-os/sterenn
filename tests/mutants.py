#!/usr/bin/env python3
"""The share of the mutants of the root programs' code (core/, keys/, pam/)
and of the linked computers' service (link/) that the unit tests notice, from
the outcomes.json files of cargo mutants, against a floor of 90%, for each
file as well (LOW names the others). A mutant is a small change to the code. A
test notices it when it fails or never ends. Those that do not build, or that
.cargo/mutants.toml excludes, do not count.

Prints the mutants missed, the files under 90%, then the total. With --check,
exits with 1 under a floor, or when mutants are missing. With --exclusions,
reads the list of every mutant and names the lines of mutants.toml that match
none any more.

Usage: tests/mutants.py [--check] <outcomes.json>...
       cargo mutants --list --no-config -p <package>... | tests/mutants.py --exclusions
"""
import json
import re
import sys
import tomllib
from collections import Counter
from pathlib import Path

FLOOR = 90.0
# None of these files may go under the share it has here
LOW = {
    "downloads_place.rs": 50, "family_link_control.rs": 85, "family_link_sync.rs": 85, "hours.rs": 80,
    "parental_links.rs": 80, "parental_news.rs": 85, "parental_outbox.rs": 70, "process.rs": 80,
}
# A tenth less than what there was. To lower when as much code is removed on purpose
LEAST = 3700
CONFIG = Path(__file__).resolve().parent.parent / "build_files/first_steps/.cargo/mutants.toml"


def exclusions(mutants):
    """Exits with 1 when a line of mutants.toml matches no mutant"""
    lines = tomllib.loads(CONFIG.read_text(encoding="utf-8"))["exclude_re"]
    stale = [line for line in lines if not any(re.search(line, mutant) for mutant in mutants)]
    for line in stale:
        print(f"mutants.toml: no mutant any more for {line}")
    print(f"mutants.toml: {len(lines)} lines, {len(stale)} to look at, {len(mutants)} mutants")
    sys.exit(1 if stale or not mutants else 0)


def main():
    if sys.argv[1:] == ["--exclusions"]:
        exclusions(sys.stdin.read().splitlines())
    check = "--check" in sys.argv[1:]
    paths = [arg for arg in sys.argv[1:] if arg != "--check"]
    noticed, missed, names = Counter(), Counter(), []
    for path in paths:
        for outcome in json.loads(Path(path).read_text(encoding="utf-8"))["outcomes"]:
            scenario = outcome["scenario"]
            if not isinstance(scenario, dict):
                continue
            mutant = scenario["Mutant"]
            file = Path(mutant["file"]).name
            if outcome["summary"] in ("CaughtMutant", "Timeout"):
                noticed[file] += 1
            elif outcome["summary"] == "MissedMutant":
                missed[file] += 1
                names.append(mutant["name"].split("/src/")[-1])
    for name in sorted(names):
        print(f"missed: {name}")
    low = []
    for file in sorted(set(noticed) | set(missed)):
        share = 100.0 * noticed[file] / (noticed[file] + missed[file])
        if share < FLOOR:
            print(f"{share:5.1f} %  {file} ({missed[file]} missed of {noticed[file] + missed[file]})")
        if share < LOW.get(file, FLOOR):
            low.append(file)
    total = sum(noticed.values()) + sum(missed.values())
    if not total:
        print("No mutant was tested")
        sys.exit(1 if check else 0)
    share = 100.0 * sum(noticed.values()) / total
    print(f"Root programs and linked computers: {share:.2f} % of {total} mutants noticed (floor {FLOOR:.0f} %)")
    if not check:
        return
    if low:
        print(f"Under the floor of a file: {', '.join(low)}")
    if total < LEAST:
        print(f"Too few mutants: {LEAST} at least")
    if low or total < LEAST or share < FLOOR:
        sys.exit(1)


if __name__ == "__main__":
    main()
