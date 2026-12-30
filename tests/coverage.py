#!/usr/bin/env python3
"""Line coverage of the apps by their unit tests, from the lcov report of
`cargo llvm-cov` on standard input, against four floors:

- the code the root programs are built from (core/: the shared library and
  the programs it builds, keys/, pam/), 90%.
- the rest of the windowless code, 70%: a module is windowless when it names
  nothing of the toolkit (cosmic::, iced::, Element<, widget::).
- each of these modules on its own, 50%, or the share LOW gives it.
- the whole code, windows included, 80%.

Each share is worth what it was measured on, so it has a least number of
lines too. The tests' own lines (*_tests.rs, HANDS, #[cfg(test)] modules) are left out.
Prints the modules under their floor, then the shares.

Usage: cargo llvm-cov --workspace --lcov | tests/coverage.py [--check]
(--check: exits with 1 when a floor is not met)
"""
import re
import sys
from pathlib import Path

ROOT = 90.0
WINDOWLESS = 70.0
MODULE_FLOOR = 50.0
WHOLE = 80.0
# A tenth less than what there was: code is missing from a shorter report. To
# lower when as much code is removed on purpose
LINES = {"root": 9600, "windowless": 15400, "all": 55700}
# These mostly start programs, follow the session or talk to the network,
# which the tests in a virtual machine check (tests/vm-lib.sh), or hold texts
# only. None may go under the share it has here
LOW = {
    "backup_status": 45, "devtools": 25, "downloads_relay": 35, "downloads_sandbox": 45,
    "downloads_tool": 25, "downloads_video": 5, "extract": 35, "family_link_avahi": 25,
    "flatpaks": 40, "missions_data": 0, "more_jobs": 45, "multicall": 15, "parental_agent": 45,
    "parental_agent_asks": 30, "parental_texts": 0, "session_watch": 10,
    "sky_sights": 5, "watch_board": 30, "webapp_icons": 45, "webapp_launcher": 40,
}
# What the tests use the windows with
HANDS = {"fits_check", "people_check", "press_check", "use_check", "use_hands"}
WINDOW = re.compile(r"\b(cosmic|iced)::|\bElement<|\bwidget::")
APPS = Path(__file__).resolve().parent.parent / "build_files/first_steps"
# A module item, with the file a #[path] gives it
MODULE = re.compile(r'(?:#\[path = "([^"]+)"\]\s*)?(?:pub(?:\([^)]*\))?\s+)?mod\s+(\w+);')
# A module of tests inside a file, or of the tests' stand-in for the system:
# its attributes, then its first line
TESTS = re.compile(r'#\[cfg\((?:test|any\(test, feature = "stand-in"\))\)\]\n'
                   r"(?: *#\[.*\]\n)* *(?:pub )?mod \w+ \{\n")
RAW_STRING = re.compile(r'r(#+)".*?"\1', re.S)


def percent(covered, count):
    """A module without a line of its own has nothing to cover"""
    return 100.0 * covered / count if count else 100.0


def files_of_packages(*packages):
    """The source files of these packages: their crate roots and the modules
    they name, those modules' too"""
    todo = []
    for package in packages:
        manifest = (package / "Cargo.toml").read_text(encoding="utf-8")
        todo += [(package / path).resolve() for path in re.findall(r'^path = "([^"]+)"', manifest, re.M)]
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


def test_lines(text):
    """The numbers of the lines inside #[cfg(test)] modules (rustfmt closes a
    module where its line starts, and leaves raw strings as they are)"""
    text = RAW_STRING.sub(lambda raw: "\n" * raw[0].count("\n"), text)
    lines, inside = text.split("\n"), set()
    for found in TESTS.finditer(text):
        first = text.count("\n", 0, found.start())
        opening = text.count("\n", 0, found.end()) - 1
        closing = re.match(" *", lines[opening])[0] + "}"
        last = next((n for n in range(opening, len(lines)) if lines[n] == closing), len(lines) - 1)
        inside.update(range(first + 1, last + 2))
    return inside


def files_of(report):
    """Each source file of an lcov report, with its lines: number, covered"""
    file, lines = None, {}
    for row in report:
        kind, _, value = row.rstrip("\n").partition(":")
        if kind == "SF":
            file, lines = Path(value).resolve(), {}
        elif kind == "DA":
            number, count = value.split(",")[:2]
            lines[int(number)] = lines.get(int(number), False) or int(count) > 0
        elif kind == "end_of_record" and file:
            yield file, lines


def main():
    root = files_of_packages(APPS / "core", APPS / "keys", APPS / "pam")
    # (what the apps share is no app's own)
    apps = {app.name: files_of_packages(app) for app in sorted((APPS / "apps").iterdir())}
    shared = root | files_of_packages(APPS / "shared")
    totals = {kind: [0, 0] for kind in ("root", "windowless", "all", *apps)}
    rows, low, gone = [], [], 0
    for path, lines in files_of(sys.stdin):
        if not path.exists():
            gone += 1
            continue
        if path.name.endswith("_tests.rs") or path.stem in HANDS:
            continue
        text = path.read_text(encoding="utf-8")
        tests = test_lines(text)
        ours = [covered for number, covered in lines.items() if number not in tests]
        kind = "root" if path in root else None if WINDOW.search(text) else "windowless"
        own = [app for app, files in apps.items() if path in files - shared]
        for total in ("all", kind, *own):
            if total:
                totals[total][0] += sum(ours)
                totals[total][1] += len(ours)
        share = percent(sum(ours), len(ours))
        if kind and share < (ROOT if kind == "root" else WINDOWLESS):
            rows.append((share, path.stem, len(ours), kind))
        if kind and share < LOW.get(path.stem, MODULE_FLOOR):
            low.append(path.stem)
    if gone:
        print(f"Left out: {gone} files of the report that are not in this copy of the repository")
    for share, name, count, kind in sorted(rows):
        print(f"{share:5.1f} %  {name} ({count} lines, {kind})")
    short = bool(low)
    if low:
        print(f"Under the floor of a module: {', '.join(sorted(low))}")
    for app in apps:
        print(f"{app}: {percent(*totals[app]):.2f} % of {totals[app][1]} lines")
    for kind, floor, label in [
        ("root", ROOT, "Root programs' code (core/, keys/, pam/)"),
        ("windowless", WINDOWLESS, "Other windowless code"),
        ("all", WHOLE, "Whole workspace"),
    ]:
        share, count = percent(*totals[kind]), totals[kind][1]
        short |= share < floor or count < LINES[kind]
        print(f"{label}: {share:.2f} % of {count} lines (floor {floor:.0f} % of {LINES[kind]} lines)")
    if "--check" in sys.argv[1:] and short:
        sys.exit(1)


if __name__ == "__main__":
    main()
