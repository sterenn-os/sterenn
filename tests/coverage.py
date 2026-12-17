#!/usr/bin/env python3
"""Line coverage of the apps' windowless code, whose target is 70 %, from
the summary of `cargo llvm-cov --json` on standard input. A module is
windowless when it names nothing of the toolkit (cosmic::, iced::,
Element<, widget::); the test files (*_tests.rs) are left out.

Prints the windowless modules under the target, the lowest first, then the
total of the windowless code and of the whole workspace.

Usage: cargo llvm-cov --workspace --summary-only --json | tests/coverage.py
"""
import json
import re
import sys
from pathlib import Path

TARGET = 70.0
WINDOW = re.compile(r"\b(cosmic|iced)::|\bElement<|\bwidget::")


def percent(covered, count):
    return 100.0 * covered / count if count else 100.0


def main():
    files = json.load(sys.stdin)["data"][0]["files"]
    rows, covered, count, all_covered, all_count = [], 0, 0, 0, 0
    for entry in files:
        path = Path(entry["filename"])
        lines = entry["summary"]["lines"]
        all_covered += lines["covered"]
        all_count += lines["count"]
        if path.name.endswith("_tests.rs") or WINDOW.search(path.read_text(encoding="utf-8")):
            continue
        covered += lines["covered"]
        count += lines["count"]
        rows.append((percent(lines["covered"], lines["count"]), path.stem, lines["count"]))
    for share, name, lines in sorted(rows):
        if share < TARGET:
            print(f"{share:5.1f} %  {name} ({lines} lines)")
    print(f"Windowless code: {percent(covered, count):.2f} % of {count} lines, "
          f"{len(rows)} modules (target {TARGET:.0f} %)")
    print(f"Whole workspace: {percent(all_covered, all_count):.2f} % of {all_count} lines")


if __name__ == "__main__":
    main()
