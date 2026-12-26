#!/usr/bin/env python3
"""npm audit of every package-lock.json of the repository: known
vulnerabilities, and packages made to do harm. It reads the lock files alone
(nothing is installed or run). An advisory accepted below, with its reason,
does not fail it, as deny.toml does for Rust.

Usage: tests/check-npm-audit.py
"""
import json
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

# Advisory: why it does not matter here, and when to remove it
CHEERIO = ("domutils on nested pages: web-ext's linter only reads our own files. "
           "Until cheerio takes domutils 4.1")
ACCEPTED = {
    "GHSA-42h4-gpjh-8xhf": CHEERIO,
    "GHSA-5pwf-qwq7-cwxj": CHEERIO,
    "GHSA-67qx-9g9r-35qr": CHEERIO,
    "GHSA-f3vc-4w2g-4762": CHEERIO,
    "GHSA-pvqx-4ghw-x6gp": CHEERIO,
    "GHSA-qx47-vpjg-465w": CHEERIO,
}


def advisories(folder):
    """The advisories npm knows about the packages of a folder's lock file"""
    audit = subprocess.run(["npm", "audit", "--package-lock-only", "--json"], cwd=ROOT / folder,
                           capture_output=True, text=True, check=False)
    report = json.loads(audit.stdout)
    if "vulnerabilities" not in report:
        sys.exit(f"npm audit failed in {folder}: {audit.stdout}{audit.stderr}")
    # A package that only depends on a flawed one names it, not an advisory
    return {via["url"].rsplit("/", 1)[1]: f"{folder}: {name}, {via['severity']}: {via['title']}"
            for name, package in report["vulnerabilities"].items()
            for via in package["via"] if isinstance(via, dict)}


def main():
    locks = subprocess.run(["git", "ls-files", "*package-lock.json"], cwd=ROOT,
                           capture_output=True, text=True, check=True).stdout.split()
    found = {}
    for lock in locks:
        found |= advisories(str(Path(lock).parent))
    for advisory in sorted(set(ACCEPTED) - set(found)):
        print(f"::warning::{advisory} is fixed: remove it from ACCEPTED (tests/check-npm-audit.py)")
    for advisory in sorted(set(ACCEPTED) & set(found)):
        print(f"Accepted: {advisory} {found[advisory]} ({ACCEPTED[advisory]})")
    problems = sorted(set(found) - set(ACCEPTED))
    for advisory in problems:
        print(f"::error::{advisory} {found[advisory]} (https://github.com/advisories/{advisory})")
    print(f"npm audit: {len(locks)} lock files, {len(problems)} problem(s) found")
    return bool(problems) or not locks


if __name__ == "__main__":
    sys.exit(main())
