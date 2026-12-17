#!/usr/bin/env python3
"""Line coverage of the apps by their unit tests, from the summary of
`cargo llvm-cov --json` on standard input, against two floors:

- the windowless code, 75 %: a module is windowless when it names nothing
  of the toolkit (cosmic::, iced::, Element<, widget::);
- the code the root programs are built from (core/: the shared library and
  the programs it builds), 90 %.

The test files (*_tests.rs) are left out. Prints the modules under their
floor, the lowest first, then the totals. With --check, exits with 1 when a
total is under its floor.

Usage: cargo llvm-cov --workspace --summary-only --json | tests/coverage.py
"""
import json
import re
import sys
from pathlib import Path

WINDOWLESS = 75.0
ROOT = 90.0
WINDOW = re.compile(r"\b(cosmic|iced)::|\bElement<|\bwidget::")
CORE = Path(__file__).resolve().parent.parent / "build_files/first_steps/core"
# A module item, with the file a #[path] gives it
MODULE = re.compile(r'(?:#\[path = "([^"]+)"\]\s*)?(?:pub(?:\([^)]*\))?\s+)?mod\s+(\w+);')


def percent(covered, count):
    return 100.0 * covered / count if count else 100.0


def core_files():
    """The source files core/ builds: its crate roots and the modules they
    name, those modules' too"""
    manifest = (CORE / "Cargo.toml").read_text(encoding="utf-8")
    todo = [(CORE / path).resolve() for path in re.findall(r'^path = "([^"]+)"', manifest, re.M)]
    roots, files = set(todo), set()
    while todo:
        file = todo.pop()
        if file in files or not file.exists():
            continue
        files.add(file)
        for path, name in MODULE.findall(file.read_text(encoding="utf-8")):
            folder = file.parent if file in roots else file.parent / file.stem
            todo.append(file.parent / path if path else folder / f"{name}.rs")
    return files


def main():
    files = json.load(sys.stdin)["data"][0]["files"]
    core = core_files()
    totals = {"windowless": [0, 0], "root": [0, 0], "all": [0, 0]}
    rows = []
    for entry in files:
        path = Path(entry["filename"]).resolve()
        lines = entry["summary"]["lines"]
        totals["all"][0] += lines["covered"]
        totals["all"][1] += lines["count"]
        if path.name.endswith("_tests.rs"):
            continue
        share = percent(lines["covered"], lines["count"])
        if path in core:
            totals["root"][0] += lines["covered"]
            totals["root"][1] += lines["count"]
            if share < ROOT:
                rows.append((share, path.stem, lines["count"], "root"))
        if not WINDOW.search(path.read_text(encoding="utf-8")):
            totals["windowless"][0] += lines["covered"]
            totals["windowless"][1] += lines["count"]
            if share < WINDOWLESS and path not in core:
                rows.append((share, path.stem, lines["count"], "windowless"))
    for share, name, count, kind in sorted(rows):
        print(f"{share:5.1f} %  {name} ({count} lines, {kind})")
    short = False
    for kind, floor, label in [
        ("windowless", WINDOWLESS, "Windowless code"),
        ("root", ROOT, "Root programs' code (core/)"),
    ]:
        share = percent(*totals[kind])
        short |= share < floor
        print(f"{label}: {share:.2f} % of {totals[kind][1]} lines (floor {floor:.0f} %)")
    print(f"Whole workspace: {percent(*totals['all']):.2f} % of {totals['all'][1]} lines")
    if "--check" in sys.argv[1:] and short:
        sys.exit(1)


if __name__ == "__main__":
    main()
