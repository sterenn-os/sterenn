#!/usr/bin/env python3
"""The files that Sterenn OS copied from other projects (build_files/copied-files.txt).

Without an argument (tests/lint.sh): each one is where the list says, and a
changed one names its origin, as its license asks. With a folder that holds a
checkout of each project, by its name: which originals changed since they were
copied, or are gone (check-app-sources.yml, every week). A project without a
checkout is a problem, and hides none of the others.

Usage: tests/check-copied-files.py [FOLDER | --projects]
  --projects: only prints the address of each project
"""
import hashlib
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LIST = ROOT / "build_files/copied-files.txt"
# Where a project keeps the files that the list names as its own
TREES = ("", "system_files/bluefin", "system_files/shared")


def entries():
    """(address of the project, hash of the original, its path, our path)"""
    project = None
    for line in LIST.read_text().splitlines():
        if line.startswith("# https://"):
            project = line.split()[1]
        elif line and not line.startswith("#"):
            digest, path, *ours = line.split(" ")
            yield project, digest, path, ours[0] if ours else path


def start_of_hash(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()[:12]


def main():
    argument = sys.argv[1] if len(sys.argv) > 1 else None
    projects = sorted({project for project, *_ in entries()})
    if argument == "--projects":
        print("\n".join(projects))
        return 0
    checkouts = {project: Path(argument, project.rpartition("/")[2]) for project in projects} if argument else {}
    problems = [f"{project} could not be read" for project, folder in checkouts.items() if not folder.is_dir()]
    for project, digest, path, ours in entries():
        copy = ROOT / "system_files" / ours
        if not copy.is_file():
            problems.append(f"{ours}: named in {LIST.name}, not in system_files")
        elif start_of_hash(copy) != digest and f"# From {project.split('/', 3)[3]}, changed".encode() not in copy.read_bytes():
            problems.append(f"{ours}: changed, without a line that says where it comes from")
        if project not in checkouts or not checkouts[project].is_dir():
            continue
        now = next((file for tree in TREES if (file := checkouts[project] / tree / path).is_file()), None)
        if now is None:
            problems.append(f"{path}: gone from {project}. If {ours} still has a use, take its line out of {LIST.name}")
        elif start_of_hash(now) != digest:
            problems.append(f"{path}: {project} changed it. Take what is useful into {ours}, "
                            f"then write {start_of_hash(now)} in {LIST.name}")
    for problem in problems:
        print(f"::error::{problem}")
    print(f"copied files: {len(list(entries()))}, {len(problems)} problem(s)")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
