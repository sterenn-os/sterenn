#!/usr/bin/env python3
"""Pack the Sterenn Download Manager extension for the Chrome Web Store.

The same files as Firefox's (build_files/downloads_extension, only read
here: a change there is sent to Mozilla), without the manifest keys that
only Firefox reads. The store's listing is listing.json: a description in
each language of the extension, and the answers of the dashboard's privacy
tab. Uploads are made by hand on the dashboard (docs/maintaining.md).

Usage: python3 build.py pack OUTPUT.zip
       python3 build.py listing [LANGUAGE]   (what the dashboard asks)
       python3 build.py --lint               (the listing)
"""
import importlib.util
import json
import pathlib
import re
import sys
import zipfile

HERE = pathlib.Path(__file__).resolve().parent
SOURCE = HERE.parent / "downloads_extension"
# The store's limit for a description
MOST_DESCRIPTION = 16_000


def extension():
    """The extension's own build.py: its files and languages"""
    spec = importlib.util.spec_from_file_location("extension_build", SOURCE / "build.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def manifest_for_chrome(text):
    manifest = json.loads(text)
    manifest.pop("browser_specific_settings", None)
    manifest["background"].pop("scripts", None)
    manifest.get("action", {}).pop("default_area", None)
    return manifest


def pack(output):
    files = extension().files()
    files["manifest.json"] = (json.dumps(manifest_for_chrome(files["manifest.json"]), indent=2) + "\n").encode()
    with zipfile.ZipFile(output, "w", zipfile.ZIP_DEFLATED) as package:
        for name in sorted(files, key=lambda name: (name != "manifest.json", name)):
            # Fixed dates: the same sources give the same package
            entry = zipfile.ZipInfo(name, date_time=(2026, 1, 1, 0, 0, 0))
            entry.compress_type = zipfile.ZIP_DEFLATED
            package.writestr(entry, files[name])


def listing():
    return json.loads((HERE / "listing.json").read_text())


def show(language=None):
    data = listing()
    for code, text in data["description"].items():
        if language in (None, code):
            print(f"== Description ({code})\n{text}\n")
    if language is None:
        print("== Privacy")
        for key in ("single_purpose", "remote_code", "data", "privacy_policy", "homepage", "category"):
            print(f"{key}: {data[key]}")
        for permission, reason in data["permissions"].items():
            print(f"{permission}: {reason}")


def lint():
    problems = []
    data = listing()
    built = extension()
    manifest = json.loads((SOURCE / "manifest.json").read_text())
    if set(data["permissions"]) != set(manifest["permissions"]):
        problems.append(f"permissions: a reason for each of {manifest['permissions']}, no more")
    wanted = built.languages()
    have = list(data["description"])
    if sorted(have) != sorted(wanted):
        problems.append(f"description: one for each language of the extension {wanted}, not {have}")
    for code, text in data["description"].items():
        if not text.strip() or len(text) > MOST_DESCRIPTION:
            problems.append(f"description ({code}): empty or over {MOST_DESCRIPTION} characters")
        if code == "fr" and re.search(r" [:;?!]", text):
            problems.append("description (fr): a no-break space goes before : ; ? !")
    for key in ("single_purpose", "remote_code", "data", "privacy_policy", "homepage", "category"):
        if not data.get(key):
            problems.append(f"{key}: missing")
    stripped = manifest_for_chrome((SOURCE / "manifest.json").read_text())
    if "service_worker" not in stripped.get("background", {}):
        problems.append("manifest.json: Chrome needs background.service_worker")
    for problem in problems:
        print(f"build_files/downloads_chrome/listing.json: {problem}")
    return not problems


def main():
    args = sys.argv[1:]
    if args == ["--lint"]:
        sys.exit(0 if lint() else 1)
    if len(args) == 2 and args[0] == "pack":
        pack(args[1])
        return
    if args[:1] == ["listing"] and len(args) <= 2:
        show(args[1] if len(args) == 2 else None)
        return
    sys.exit(__doc__)


if __name__ == "__main__":
    main()
