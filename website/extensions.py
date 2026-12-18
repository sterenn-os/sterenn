#!/usr/bin/env python3
"""Publish the updates of the Sterenn add-ons for Firefox on the site.

Firefox and the browsers based on it ask, once a day, the address an
add-on's manifest names (browser_specific_settings.gecko.update_url) for a
newer version: the site answers with updates.json, in Mozilla's update
manifest format, and each signed file the image ships, named by its
version. An add-on without that address publishes nothing.

Usage: extensions.py XPI... OUTPUT_FOLDER SITE   (SITE: https://…/, with the /)
"""
import hashlib
import json
import pathlib
import re
import sys
import zipfile


def update(xpi, out, site):
    """The update entry of one signed add-on, its file copied to OUT."""
    with zipfile.ZipFile(xpi) as package:
        manifest = json.loads(package.read("manifest.json"))
    gecko = manifest["browser_specific_settings"]["gecko"]
    version = manifest["version"]
    asked = gecko.get("update_url")
    if not asked:
        print(f"{xpi.name} {version} names no update address: no updates published")
        return None
    if asked != f"{site}extensions/updates.json":
        sys.exit(f"::error::{xpi.name}: update_url {asked} is not this site's list ({site}extensions/)")
    if not re.fullmatch(r"\d+(\.\d+){0,3}", version):
        sys.exit(f"::error::{xpi.name}: odd version {version}")
    data = xpi.read_bytes()
    file = f"{xpi.stem}-{version}.xpi"
    out.mkdir(parents=True, exist_ok=True)
    (out / file).write_bytes(data)
    entry = {
        "version": version,
        "update_link": f"{site}extensions/{file}",
        "update_hash": "sha256:" + hashlib.sha256(data).hexdigest(),
    }
    if "strict_min_version" in gecko:
        entry["applications"] = {"gecko": {"strict_min_version": gecko["strict_min_version"]}}
    print(f"extensions/updates.json: {gecko['id']} {version}")
    return gecko["id"], entry


def main():
    if len(sys.argv) < 4:
        sys.exit(__doc__)
    *xpis, out, site = sys.argv[1:]
    out = pathlib.Path(out)
    addons = {}
    for xpi in map(pathlib.Path, xpis):
        found = update(xpi, out, site)
        if found:
            if found[0] in addons:
                sys.exit(f"::error::{xpi.name}: {found[0]} is listed twice")
            addons[found[0]] = {"updates": [found[1]]}
    if addons:
        (out / "updates.json").write_text(json.dumps({"addons": addons}, indent=2) + "\n")


if __name__ == "__main__":
    main()
