#!/usr/bin/python3
"""Writes THIRD-PARTY.txt: the crates compiled into Sterenn OS's programs,
each with its license, and the license texts they ship. Run in the tour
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
# File names (lower case) that hold a license or a notice
PREFIXES = ("license", "licence", "copying", "notice", "copyright", "unlicense")
# Notices of crates published without a license file, taken from their
# repositories: notices/<crate>.txt
NOTICES = Path(__file__).parent / "notices"
# Licenses whose terms are met without a copy of the crate's own notice (or
# whose text another crate already ships, as for Apache-2.0)
NO_OWN_NOTICE = {"Apache-2.0", "Apache-2.0 WITH LLVM-exception", "Unlicense", "CC0-1.0",
                 "0BSD", "Zlib", "BSL-1.0"}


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


def needs_notice(expression: str | None) -> bool:
    """True when no licence the crate offers can be met without its own
    notice (MIT, BSD, ISC alone)"""
    if not expression:
        return True
    choices = expression.replace("/", " OR ").replace("(", "").replace(")", "").split(" OR ")
    return not any(choice.strip() in NO_OWN_NOTICE for choice in choices)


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
    without, missing = [], []
    for crate in crates:
        name = f"{crate['name']} {crate['version']}"
        files = files_of(crate)
        if not files:
            without.append(f"{name}: {crate['license'] or 'see its repository'}")
            notice = NOTICES / f"{crate['name']}.txt"
            if notice.is_file():
                files = [notice]
            elif needs_notice(crate["license"]):
                missing.append(f"{name} ({crate['license']})")
        for file in files:
            text = file.read_text(errors="replace").strip()
            key = " ".join(text.split())
            texts.setdefault(key, (text, []))[1].append(f"{name} ({file.name})")
    if len(crates) < 100 or len(texts) < 10:
        sys.exit(f"licenses.py: only {len(crates)} crates and {len(texts)} texts found")
    if missing:
        sys.exit(
            "licenses.py: no licence file nor notice for " + ", ".join(missing)
            + f": add the notice from the crate's repository to {NOTICES.name}/<crate>.txt"
        )

    rule = "=" * 72
    parts = [
        "Third-party crates in Sterenn OS's programs",
        "",
        "The programs sterenn-apps (the apps sterenn-tour, sterenn-tools,",
        "sterenn-parental-controls, sterenn-sky, sterenn-capsule and",
        "sterenn-downloads), sterenn-parental-daemon, sterenn-family-folder,",
        "sterenn-backup, sterenn-boot-names, sterenn-downloads-engine,",
        "sterenn-downloads-relay, sterenn-torrent-gate, sterenn-family-keys,",
        "sterenn-family-link and pam_sterenn_parental.so are built with these",
        "Rust crates.",
        "",
        "Crates and licences:",
        "",
        *(f"  {c['name']} {c['version']}: {c['license'] or 'see its licence files'}" for c in crates),
    ]
    if without:
        parts += ["", "Crates whose package has no licence file, under the licence named",
                  "(notices taken from their repositories are below):", ""]
        parts += [f"  {line}" for line in without]
    for text, names in texts.values():
        shipped = textwrap.fill("Shipped by: " + ", ".join(names), 72, break_on_hyphens=False)
        parts += ["", rule, shipped, rule, "", text]
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text("\n".join(parts) + "\n")
    print(f"licenses.py: {len(crates)} crates, {len(texts)} texts, {out.stat().st_size} bytes")


if __name__ == "__main__":
    main()
