#!/usr/bin/env python3
"""Pack the Sterenn Download Manager extension, or check a packed one.

One extension for the browsers based on Firefox and on Chrome: its files are
in this folder. Firefox installs it only once Mozilla signed it (unlisted):
sign-downloads-extension.yml, started by a push that changes them, has the
packed files signed.

Usage: python3 build.py pack OUTPUT.xpi   (unsigned: for the boot test,
                                           which installs it for a session)
       python3 build.py --lint            (manifest and texts)
       python3 build.py --check XPI       (fails unless XPI is signed by
       Mozilla and holds exactly these files)
"""
import difflib
import json
import pathlib
import sys
import zipfile

HERE = pathlib.Path(__file__).resolve().parent
# What goes in the package, and nothing else
FILES = ["manifest.json", "background.js", "icons/16.png", "icons/32.png", "icons/48.png",
         "icons/96.png", "icons/128.png"]
KEYS = {"extensionName", "extensionDescription", "menu", "downloading"}
# The Chrome Web Store's limit, which Firefox shares
MOST_DESCRIPTION = 132


def languages():
    linguas = HERE.parent / "first_steps" / "po" / "LINGUAS"
    codes = [line.split("#")[0].strip() for line in linguas.read_text().splitlines()]
    return ["en"] + [code for code in codes if code]


def files():
    names = FILES + [f"_locales/{code}/messages.json" for code in languages()]
    return {name: (HERE / name).read_bytes() for name in names}


def lint():
    problems = []
    manifest = json.loads((HERE / "manifest.json").read_text())
    gecko = manifest["browser_specific_settings"]["gecko"]
    if gecko["id"] != "downloads@sterenn-os.github.io":
        problems.append("manifest.json: not the extension's id (the relay's card allows only it)")
    if set(manifest["permissions"]) != {"downloads", "nativeMessaging", "storage", "contextMenus", "alarms"}:
        problems.append(f"manifest.json: permissions changed: {manifest['permissions']}")
    for key in ("host_permissions", "content_scripts", "externally_connectable", "web_accessible_resources"):
        if key in manifest:
            problems.append(f"manifest.json: {key}: the extension reaches no page, and no page reaches it")
    # Its button only opens the Downloads window: no page of its own
    if "default_popup" in manifest.get("action", {}):
        problems.append("manifest.json: action: no popup, the button opens the Downloads window")
    for code in languages():
        path = HERE / "_locales" / code / "messages.json"
        if not path.exists():
            problems.append(f"{path.relative_to(HERE)}: missing")
            continue
        messages = json.loads(path.read_text())
        if set(messages) != KEYS:
            problems.append(f"{path.relative_to(HERE)}: keys {sorted(messages)}, not {sorted(KEYS)}")
            continue
        if len(messages["extensionDescription"]["message"]) > MOST_DESCRIPTION:
            problems.append(f"{path.relative_to(HERE)}: description over {MOST_DESCRIPTION} characters")
    for problem in problems:
        print(problem)
    return not problems


def pack(output):
    with zipfile.ZipFile(output, "w", zipfile.ZIP_DEFLATED) as archive:
        for name, data in sorted(files().items()):
            info = zipfile.ZipInfo(name, date_time=(2026, 1, 1, 0, 0, 0))
            info.external_attr = 0o644 << 16
            archive.writestr(info, data, zipfile.ZIP_DEFLATED)


def same(name, signed, ours):
    """Mozilla's signing writes manifest.json again, indented its own way:
    the same manifest is the same JSON."""
    if name == "manifest.json":
        return json.loads(signed) == json.loads(ours)
    return signed == ours


def check(xpi):
    """Fail unless xpi is signed and holds exactly the extension's files."""
    problems = []
    with zipfile.ZipFile(xpi) as archive:
        names = set(archive.namelist())
        signature = {name for name in names if name.startswith("META-INF/")}
        if not {"META-INF/cose.sig", "META-INF/mozilla.rsa"} & signature:
            problems.append("not signed by Mozilla (no META-INF/cose.sig or mozilla.rsa)")
        wanted = files()
        for name in sorted(set(wanted) | (names - signature)):
            if name not in names:
                problems.append(f"{name}: missing")
            elif name not in wanted:
                problems.append(f"{name}: not one of the extension's files")
            elif not same(name, archive.read(name), wanted[name]):
                problems.append(f"{name}: differs from {HERE.name}/{name}")
                if not name.endswith(".png"):
                    problems += difflib.unified_diff(
                        wanted[name].decode().splitlines(), archive.read(name).decode().splitlines(),
                        f"{HERE.name}/{name}", f"signed {name}", lineterm="")
    for problem in problems:
        print(f"{xpi}: {problem}")
    if not problems:
        print(f"{xpi}: signed, same files as {HERE.name}")
    return not problems


def main():
    if len(sys.argv) == 3 and sys.argv[1] == "pack":
        pack(sys.argv[2])
    elif sys.argv[1:] == ["--lint"]:
        sys.exit(0 if lint() else 1)
    elif len(sys.argv) == 3 and sys.argv[1] == "--check":
        sys.exit(0 if check(sys.argv[2]) else 1)
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main()
