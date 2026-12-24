#!/usr/bin/env python3
"""Every picture, font and data file of the repository is in
branding/assets.txt: ours, or credited by the words given there, which the
file they name holds ({name} and {stem} stand for the asset's own).

Usage: tests/check-assets.py, from the root of the repository (tests/lint.sh)
"""
import fnmatch
import re
import subprocess
import sys
from pathlib import Path

LIST = "branding/assets.txt"
ASSET = re.compile(r"\.(png|jpe?g|svg|webp|avif|ico|gif|cur|woff2?|ttf|otf|xpi|crx|og[ga]|opus|wav|mp[34]|webm"
                   r"|bin|db|csv|tsv|asc|gpg|rar|zip|gz|xz|dat)$", re.IGNORECASE)


def main():
    listing = ["git", "ls-files", "--cached", "--others", "--exclude-standard"]
    files = subprocess.run(listing, capture_output=True, text=True, check=True).stdout.splitlines()
    assets = [file for file in files if ASSET.search(file) and Path(file).exists()]
    lines = [line.split(None, 1) for line in Path(LIST).read_text(encoding="utf-8").splitlines()
             if line.strip() and not line.startswith("#")]
    problems, used = [], set()
    for asset in assets:
        found = next((line for line in lines if fnmatch.fnmatchcase(asset, line[0])), None)
        if not found:
            problems.append(f"{asset}: in no line of {LIST}: say whose it is, and credit it if it is not ours")
            continue
        used.add(found[0])
        if found[1].strip() == "ours":
            continue
        where, _, words = found[1].partition(": ")
        words = words.strip().replace("{name}", Path(asset).name).replace("{stem}", Path(asset).stem)
        if words not in Path(where).read_text(encoding="utf-8"):
            problems.append(f"{asset}: {where} does not hold “{words}”")
    problems += [f"{LIST}: {pattern} matches no file" for pattern, _ in lines if pattern not in used]
    print("\n".join(problems + [f"assets: {len(assets)} files, {len(problems)} problem(s)"]))
    return 1 if problems or not assets else 0


if __name__ == "__main__":
    sys.exit(main())
