#!/usr/bin/env python3
"""Compares the screens of our apps with those of main, so that a pull request
changes only the screens it means to change.

The unit tests draw them, in English on the dark theme and in French on the
light one, for a parent's account and for another, with the clock stopped
(build_files/first_steps/src/fits_check.rs). The same sources give the same
pictures to the pixel: any difference is a change.

compare writes in <out dir> report.md (for the run summary), screens.jpg
(each changed screen before and after) and changed.txt, one "app/screen" a
line. named checks that the pull request's description names each line of
changed.txt, in its "Screens" section: `tools/Backup`, `tools/*` or `*`.

Usage: app-screens.py compare <main's screens> <new screens> <out dir> [title]
       app-screens.py named <changed.txt>       (reads GITHUB_EVENT_PATH)
       app-screens.py --self-test
"""
import fnmatch
import importlib.util
import json
import os
import re
import sys
import tempfile
from collections import defaultdict
from pathlib import Path

# A pixel changed when one of its channels moved by more than this
THRESHOLD = 4
# Screens listed one by one for an app in the report
LISTED = 15


def screens(directory):
    """{"tools/Backup": {"en-parent": path}} from <app>/<screen>.<who>.webp"""
    found = defaultdict(dict)
    for path in Path(directory).glob("*/*.webp"):
        screen, who = path.stem.rsplit(".", 1)
        found[f"{path.parent.name.removeprefix('sterenn-')}/{screen}"][who] = path
    return found


def differ(before, after):
    from PIL import Image, ImageChops  # Not needed by "named"

    if before.read_bytes() == after.read_bytes():
        return False
    old, new = (Image.open(path).convert("RGB") for path in (before, after))
    if old.size != new.size:
        return True
    channels = ImageChops.difference(old, new).split()
    return any(channel.getextrema()[1] > THRESHOLD for channel in channels)


def compare(reference, new):
    """{screen: (status, [who])}, status changed, new or gone. A screen drawn
    for one more account or language, or for one less, is changed too."""
    old, new = screens(reference), screens(new)
    results = {}
    for name in sorted(old.keys() | new.keys()):
        if name not in old:
            results[name] = ("new", sorted(new[name]))
        elif name not in new:
            results[name] = ("gone", sorted(old[name]))
        else:
            whos = [
                who
                for who in sorted(old[name].keys() | new[name].keys())
                if who not in old[name] or who not in new[name] or differ(old[name][who], new[name][who])
            ]
            if whos:
                results[name] = ("changed", whos)
    return results, old, new


def to_name(results):
    """The screens the description must name: not the new ones, which are
    compared with nothing"""
    return [name for name, (status, _) in results.items() if status != "new"]


def report(results, total):
    if not results:
        return f"No change on the {total} screens of our apps.\n"
    lines = []
    for status, title in (("changed", "Changed"), ("gone", "No longer drawn"), ("new", "New")):
        apps = defaultdict(list)
        for name, (its, whos) in results.items():
            if its == status:
                apps[name.split("/", 1)[0]].append((name, whos))
        if not apps:
            continue
        lines += [f"**{title}**", ""]
        for app, found in apps.items():
            for name, whos in found[:LISTED]:
                lines.append(f"- `{name}` ({', '.join(whos)})")
            if len(found) > LISTED:
                lines.append(f"- `{app}/*`: {len(found) - LISTED} more")
        lines.append("")
    if to_name(results):
        lines.append(
            "The description names the ones this pull request means to change, in a \"Screens\" section "
            "(docs/maintaining.md, \"The screens of our apps\"). A screen that is not there is a regression to fix."
        )
    return "\n".join(lines) + "\n"


def sheet(results, old, new, out, title):
    """Each changed screen before and after, its areas framed, by the
    functions that do it for the virtual machine's screenshots"""
    spec = importlib.util.spec_from_file_location("screenshot_diff", Path(__file__).with_name("screenshot-diff.py"))
    diff = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(diff)
    diff.caption = str  # The name to write in the description, as it is
    shown = {}
    for name, (status, whos) in results.items():
        # One picture for each screen: the changes of the others are alike
        who = whos[0]
        before, after = old.get(name, {}).get(who), new.get(name, {}).get(who)
        its = "new" if before is None else "gone" if after is None else "changed"
        areas = []
        if its == "changed":
            pictures = [diff.Image.open(path).convert("RGB") for path in (before, after)]
            if pictures[0].size != pictures[1].size:
                its = "size"
            else:
                areas = diff.changed_areas(*pictures, [])
        shown[f"{name} ({who})"] = (its, areas, before, after)
    return diff.sheet(shown, out, title)


def compare_command(reference, new, out, title):
    out = Path(out)
    out.mkdir(parents=True, exist_ok=True)
    results, old, now = compare(reference, new)
    (out / "report.md").write_text(report(results, len(now)))
    (out / "changed.txt").write_text("".join(f"{name}\n" for name in to_name(results)))
    sheet(results, old, now, out / "screens.jpg", title)
    for name, (status, whos) in results.items():
        print(f"{name}: {status} ({', '.join(whos)})")
    print(f"{len(results)} of {len(old.keys() | now.keys())} screens differ")


def patterns(body):
    """What the "Screens" section names, between backquotes. The template's
    comments, which give examples, do not count."""
    body = re.sub(r"<!--.*?-->", "", (body or "").replace("\r\n", "\n"), flags=re.DOTALL)
    section = re.search(r"^## Screens[ \t]*$(.*?)(?=^#{1,2} |\Z)", body, flags=re.DOTALL | re.MULTILINE)
    return re.findall(r"`([^`\n]+)`", section[1]) if section else []


def unnamed(changed, body):
    named = patterns(body)
    return [name for name in changed if not any(fnmatch.fnmatchcase(name, pattern) for pattern in named)]


def named_command(changed_file):
    changed = Path(changed_file).read_text().splitlines()
    event = json.loads(Path(os.environ["GITHUB_EVENT_PATH"]).read_text())
    missing = unnamed(changed, event["pull_request"]["body"])
    if not missing:
        print(f"Changed screens: {len(changed)}, all named in the description")
        return
    print(f"::error::{len(missing)} screen(s) changed that the description does not name: {', '.join(missing[:8])}")
    print("Look at them in the run \"Build container image\" (job \"Screens of our apps\"), then fix the ones that")
    print("should not change and name the others in the description:\n\n## Screens\n")
    for name in missing:
        print(f"- `{name}`")
    sys.exit(1)


def self_test_pictures():
    from PIL import Image

    with tempfile.TemporaryDirectory() as folder:
        before, after = Path(folder, "before", "sterenn-tools"), Path(folder, "after", "sterenn-tools")
        for side in (before, after):
            side.mkdir(parents=True)
            for name in ("Same.en", "Same.fr", "Blended.en", "Moved.en", "Moved.fr"):
                Image.new("RGB", (640, 480), (20, 20, 20)).save(side / f"{name}.webp", lossless=True)
        Image.new("RGB", (640, 480), (22, 20, 20)).save(after / "Blended.en.webp", lossless=True)
        moved = Image.new("RGB", (640, 480), (20, 20, 20))
        moved.paste((200, 200, 200), (100, 100, 180, 140))
        moved.save(after / "Moved.fr.webp", lossless=True)
        moved.save(after / "Added.en.webp", lossless=True)
        moved.save(before / "Removed.en.webp", lossless=True)
        out = Path(folder, "out")
        compare_command(before.parent, after.parent, out, "Self-test")
        assert (out / "changed.txt").read_text() == "tools/Moved\ntools/Removed\n"
        assert "`tools/Added` (en)" in (out / "report.md").read_text()
        assert Image.open(out / "screens.jpg").height > 480
        # The same screens again: nothing to say, no picture
        same = Path(folder, "same")
        compare_command(after.parent, after.parent, same, "Self-test")
        assert (same / "changed.txt").read_text() == ""
        assert not (same / "screens.jpg").exists()


def self_test():
    # The lint has no Pillow, the job that compares the screens has it
    if importlib.util.find_spec("PIL"):
        self_test_pictures()
    changed = ["tools/Backup", "tools/Menu, page 2", "sky/A sight"]
    template = "## Changes\n\n- `sky/*`\n\n## Screens\n\n<!-- `*` for all of them -->\n"
    for body, missing in (
        (None, changed),
        (template, changed),
        ("## Screens\r\n\r\n- `tools/Backup`: a button more\r\n", changed[1:]),
        ("## Screens\n\n- `tools/*`\n\n## Release note\n\n- `sky/*`\n", ["sky/A sight"]),
        ("## Screens\n\nThe new font: `*`\n", []),
    ):
        assert unnamed(changed, body) == missing, body
    print("app-screens.py: self-test OK")


def main():
    match sys.argv[1:]:
        case ["--self-test"]:
            self_test()
        case ["compare", reference, new, out, *title] if len(title) <= 1:
            compare_command(reference, new, out, title[0] if title else "Screens of our apps")
        case ["named", changed]:
            named_command(changed)
        case _:
            sys.exit(__doc__)


if __name__ == "__main__":
    main()
