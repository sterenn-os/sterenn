#!/usr/bin/env python3
"""npm audit from a lock file alone (nothing is installed or run), except for
the advisories accepted below with a reason, as deny.toml does for Rust.

Usage: tests/check-npm-audit.py <folder of the package-lock.json>
"""
import json
import subprocess
import sys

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


def main():
    audit = subprocess.run(["npm", "audit", "--package-lock-only", "--json"], cwd=sys.argv[1],
                           capture_output=True, text=True, check=False)
    report = json.loads(audit.stdout)
    if "vulnerabilities" not in report:
        sys.exit(f"npm audit failed: {audit.stdout}{audit.stderr}")
    # A package that only depends on a flawed one names it, not an advisory
    found = {via["url"].rsplit("/", 1)[1]: f"{name}, {via['severity']}: {via['title']}"
             for name, package in report["vulnerabilities"].items()
             for via in package["via"] if isinstance(via, dict)}
    for advisory in sorted(set(ACCEPTED) - set(found)):
        print(f"::warning::{advisory} is fixed: remove it from ACCEPTED ({__file__})")
    for advisory in sorted(set(ACCEPTED) & set(found)):
        print(f"Accepted: {advisory} {found[advisory]} ({ACCEPTED[advisory]})")
    problems = sorted(set(found) - set(ACCEPTED))
    for advisory in problems:
        print(f"::error::{advisory} {found[advisory]} (https://github.com/advisories/{advisory})")
    print(f"npm audit: {len(problems)} problem(s) found")
    return bool(problems)


if __name__ == "__main__":
    sys.exit(main())
