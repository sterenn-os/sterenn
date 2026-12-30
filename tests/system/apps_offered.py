#!/usr/bin/env python3
"""The apps that the tour, Control Center and Parental Controls offer to
install, one Flatpak id per line, read in their source.

Usage: tests/system/apps_offered.py [--flathub]
  --flathub: without those of another repository
"""
import re
import sys
from pathlib import Path

SOURCE = Path(__file__).resolve().parent.parent.parent / "build_files/first_steps/src"
IDENT = r'"([a-z][\w-]*(?:\.[\w-]+){2,})"'

lists = {name: (SOURCE / name).read_text(encoding="utf-8")
         for name in ("apps.rs", "devtools.rs", "parental_kids.rs", "tools_remote.rs")}
found = {app for name in ("apps.rs", "devtools.rs")
         for app in re.findall(rf'(?:flatpak\(\s*"[^"]*",|Flatpak\()\s*{IDENT}', lists[name])}
kids = lists["parental_kids.rs"]
found |= set(re.findall(IDENT, kids[:kids.index("];")]))
found |= set(re.findall(rf"RUSTDESK: &str = {IDENT}", lists["tools_remote.rs"]))
# (from its maker's own repository)
elsewhere = set(re.findall(rf"GEFORCE_NOW_APP: &str = {IDENT}", lists["apps.rs"]))
if len(found) < 40 or not elsewhere:
    sys.exit(f"only {len(found)} apps found, {len(elsewhere)} from another repository")
print("\n".join(sorted(found if "--flathub" in sys.argv[1:] else found | elsewhere)))
