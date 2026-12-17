#!/usr/bin/env python3
"""The share of the mutants of the root programs' code (core/) that the unit
tests notice, from the outcomes.json files cargo mutants writes (one per
shard), against its floor of 90 %. A mutant is a small change to the code
(an operator, a value returned); a test notices it when it fails, or when it
never ends (a timeout). Mutants that do not build are left out, and so are
those build_files/first_steps/.cargo/mutants.toml excludes, each with its
reason.

Prints the mutants no test noticed, the files under the floor, then the
total. With --check, exits with 1 under the floor.

Usage: tests/mutants.py [--check] <outcomes.json>...
"""
import json
import sys
from collections import Counter
from pathlib import Path

FLOOR = 90.0


def main():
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
    for file in sorted(set(noticed) | set(missed)):
        share = 100.0 * noticed[file] / (noticed[file] + missed[file])
        if share < FLOOR:
            print(f"{share:5.1f} %  {file} ({missed[file]} missed of {noticed[file] + missed[file]})")
    total = sum(noticed.values()) + sum(missed.values())
    share = 100.0 * sum(noticed.values()) / total if total else 100.0
    print(f"Root programs' code (core/): {share:.2f} % of {total} mutants noticed (floor {FLOOR:.0f} %)")
    if "--check" in sys.argv[1:] and share < FLOOR:
        sys.exit(1)


if __name__ == "__main__":
    main()
