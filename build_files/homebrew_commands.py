#!/usr/bin/python3
"""Writes the commands that Homebrew's formulas add, for the terminal's
message about a missing command (sterenn-command-not-found): one line per
command, with the formulas to choose from.
Usage: homebrew_commands.py < formula.json > the list
(https://formulae.brew.sh/api/formula.json, see https://formulae.brew.sh/docs/api/)
"""

import collections
import json
import re
import sys

# The package tools of other systems have no packages for this one
LEFT_OUT = {"apt", "dpkg", "makepkg", "snap"}
# For these, the data has the names of macOS alone: gnu-sed adds gsed there,
# and sed on Linux
LEFT_OUT |= {"findutils", "gnu-indent", "gnu-sed", "gnu-time", "gnu-units", "grep", "make"}
# Not offered alone: this formula is a database tool, and an AI assistant has
# the same command
SHARED = {"goose"}
# A formula "keg only" for one of these reasons is so on macOS alone
MACOS_REASONS = {":provided_by_macos", ":shadowed_by_macos"}
MOST = 3

commands = collections.defaultdict(set)
for formula in json.load(sys.stdin):
    # The values are macOS's, except where Linux has its own
    formula |= formula["variations"].get("x86_64_linux", {})
    bottles = formula["bottle"].get("stable", {}).get("files", {})
    # ("maximum_macos" too. Not when only the development version, "head", does)
    needs_macos = any(need["name"].endswith("macos") and "stable" in need["specs"] for need in formula["requirements"])
    installs = bottles.keys() & {"x86_64_linux", "all"} and not formula["disabled"] and not needs_macos
    # The commands of a keg only formula are not in the PATH once installed
    keg_only = formula["keg_only"] and formula["keg_only_reason"]["reason"] not in MACOS_REASONS
    if not installs or keg_only or formula["name"] in LEFT_OUT:
        continue
    for command in formula.get("executables", []):
        if re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9._+-]*", command):
            commands[command].add(formula["name"])

for command, formulas in sorted(commands.items()):
    offered = [command] if command in formulas - SHARED else sorted(formulas)[:MOST]
    print(command, *offered)
