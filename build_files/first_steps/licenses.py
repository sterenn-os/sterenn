#!/usr/bin/python3
"""Writes THIRD-PARTY.txt: the crates compiled into Sterenn OS's programs,
each with its licence, and the licence texts they ship. Run in the tour
helper stage (Containerfile.helpers) after the build:

  python3 licenses.py OUT_FILE

Only the crates the programs link on x86_64 Linux (normal dependencies, not
those of tests or build scripts). A text shipped by several crates is
written once, after the list of the crates that ship it.
"""

import json
import subprocess
import sys
import textwrap
from pathlib import Path

TARGET = "x86_64-unknown-linux-gnu"
# File names (lower case) that hold a licence or a notice
PREFIXES = ("license", "licence", "copying", "notice", "copyright", "unlicense")


def licence_files(folder: Path) -> list[Path]:
    return sorted(
        f for f in folder.iterdir() if f.is_file() and f.name.lower().startswith(PREFIXES)
    )


def files_of(package: dict) -> list[Path]:
    """The licence files of a crate. A crate from a Git repository often
    has them only at the repository's root: looked for up to there."""
    folder = Path(package["manifest_path"]).parent
    # Cargo checks repositories out in .../git/checkouts/<repo>/<revision>
    if "checkouts" not in folder.parts:
        return licence_files(folder)
    for parent in [folder, *folder.parents]:
        found = licence_files(parent)
        if found or parent.parents[1].name == "checkouts":
            return found
    return []


def linked(metadata: dict) -> list[dict]:
    """The packages reached from the workspace by normal dependencies"""
    packages = {p["id"]: p for p in metadata["packages"]}
    nodes = {n["id"]: n for n in metadata["resolve"]["nodes"]}
    seen, todo = set(), list(metadata["workspace_members"])
    while todo:
        package = todo.pop()
        if package in seen:
            continue
        seen.add(package)
        todo += [
            dep["pkg"]
            for dep in nodes[package]["deps"]
            if any(kind["kind"] is None for kind in dep["dep_kinds"])
        ]
    # Our own crates (path dependencies) are not third-party
    found = [packages[p] for p in seen if packages[p]["source"] is not None]
    return sorted(found, key=lambda p: (p["name"], p["version"]))


def main() -> None:
    out = Path(sys.argv[1])
    metadata = json.loads(
        subprocess.run(
            [
                "cargo", "metadata", "--locked", "--format-version", "1",
                "--filter-platform", TARGET,
                "--manifest-path", str(Path(__file__).parent / "Cargo.toml"),
            ],
            check=True,
            capture_output=True,
            text=True,
        ).stdout
    )
    crates = linked(metadata)
    # Text (spaces made even) -> its first form, and the crates that ship it
    texts: dict[str, tuple[str, list[str]]] = {}
    without = []
    for crate in crates:
        name = f"{crate['name']} {crate['version']}"
        files = files_of(crate)
        if not files:
            without.append(f"{name}: {crate['license'] or 'see its repository'}")
        for file in files:
            text = file.read_text(errors="replace").strip()
            key = " ".join(text.split())
            texts.setdefault(key, (text, []))[1].append(f"{name} ({file.name})")
    if len(crates) < 100 or len(texts) < 10:
        sys.exit(f"licenses.py: only {len(crates)} crates and {len(texts)} texts found")

    rule = "=" * 72
    parts = [
        "Third-party crates in Sterenn OS's programs",
        "",
        "The programs sterenn-tour, sterenn-tools, sterenn-parental-controls,",
        "sterenn-parental-daemon, sterenn-family-folder and",
        "pam_sterenn_parental.so are built with these Rust crates.",
        "",
        "Crates and licences:",
        "",
        *(f"  {c['name']} {c['version']}: {c['license'] or 'see its licence files'}" for c in crates),
    ]
    if without:
        parts += ["", "Crates whose package has no licence file, under the licence named:", ""]
        parts += [f"  {line}" for line in without]
    for text, names in texts.values():
        shipped = textwrap.fill("Shipped by: " + ", ".join(names), 72, break_on_hyphens=False)
        parts += ["", rule, shipped, rule, "", text]
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text("\n".join(parts) + "\n")
    print(f"licenses.py: {len(crates)} crates, {len(texts)} texts, {out.stat().st_size} bytes")


if __name__ == "__main__":
    main()
