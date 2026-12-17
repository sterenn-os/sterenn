#!/usr/bin/env python3
"""Publish the Sterenn Download Manager extension's updates on the site.

Firefox and the browsers based on it ask, once a day, the address its
manifest names (browser_specific_settings.gecko.update_url) for a newer
version: the site answers with updates.json, in Mozilla's update manifest
format, and the signed file the image ships, named by its version. A
version without that address (before 1.2) publishes nothing.

Usage: extensions.py XPI OUTPUT_FOLDER SITE   (SITE: https://…/, with the /)
"""
import hashlib
import json
import pathlib
import re
import sys
import zipfile

NAME = "sterenn-downloads"


def main():
    if len(sys.argv) != 4:
        sys.exit(__doc__)
    xpi, out, site = pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2]), sys.argv[3]
    with zipfile.ZipFile(xpi) as package:
        manifest = json.loads(package.read("manifest.json"))
    gecko = manifest["browser_specific_settings"]["gecko"]
    version = manifest["version"]
    asked = gecko.get("update_url")
    if not asked:
        print(f"{xpi.name} {version} names no update address: no updates published")
        return
    if asked != f"{site}extensions/updates.json":
        sys.exit(f"::error::{xpi.name}: update_url {asked} is not this site's list ({site}extensions/)")
    if not re.fullmatch(r"\d+(\.\d+){0,3}", version):
        sys.exit(f"::error::{xpi.name}: odd version {version}")
    data = xpi.read_bytes()
    file = f"{NAME}-{version}.xpi"
    out.mkdir(parents=True, exist_ok=True)
    (out / file).write_bytes(data)
    update = {
        "version": version,
        "update_link": f"{site}extensions/{file}",
        "update_hash": "sha256:" + hashlib.sha256(data).hexdigest(),
    }
    if "strict_min_version" in gecko:
        update["applications"] = {"gecko": {"strict_min_version": gecko["strict_min_version"]}}
    updates = {"addons": {gecko["id"]: {"updates": [update]}}}
    (out / "updates.json").write_text(json.dumps(updates, indent=2) + "\n")
    print(f"extensions/updates.json: {gecko['id']} {version}")


if __name__ == "__main__":
    main()
