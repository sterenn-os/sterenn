#!/usr/bin/env python3
"""The files that Sterenn OS copied from other projects (build_files/copied-files.txt).

Without an argument (tests/lint.sh): each one is where the list says, and a
changed one names its origin, as its license asks. With the folder of an image
of projectbluefin/common, whose files come from the same projects: which
originals changed since they were copied, or are gone (check-app-sources.yml,
every week).

Usage: tests/check-copied-files.py [FOLDER]
"""
import hashlib
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LIST = ROOT / "build_files/copied-files.txt"


def entries():
    """(hash of the original, its path, our path)"""
    for line in LIST.read_text().splitlines():
        if line and not line.startswith("#"):
            digest, path, *ours = line.split(" ")
            yield digest, path, ours[0] if ours else path


def start_of_hash(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()[:12]


def main():
    problems = []
    for digest, _, ours in entries():
        copy = ROOT / "system_files" / ours
        if not copy.is_file():
            problems.append(f"{ours}: named in {LIST.name}, not in system_files")
        elif start_of_hash(copy) != digest and b"# From projectbluefin/common, changed" not in copy.read_bytes():
            problems.append(f"{ours}: changed, without a line that says where it comes from")
    if len(sys.argv) > 1:
        trees = [Path(sys.argv[1]) / tree for tree in ("bluefin", "shared")]
        for digest, path, ours in entries():
            now = next((tree / path for tree in trees if (tree / path).is_file()), None)
            if now is None:
                problems.append(f"{path}: gone from the project it comes from. If {ours} still "
                                f"has a use, take its line out of {LIST.name}")
            elif start_of_hash(now) != digest:
                problems.append(f"{path}: its project changed it. Take what is useful into {ours}, "
                                f"then write {start_of_hash(now)} in {LIST.name}")
    for problem in problems:
        print(f"::error::{problem}")
    print(f"copied files: {len(list(entries()))}, {len(problems)} problem(s)")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
