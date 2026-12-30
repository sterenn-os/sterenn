#!/usr/bin/env python3
"""Write the release notes of a stable image in Markdown.

The notes describe the system people install: what changed in
Sterenn OS between the two builds and the package changes
(`rpm -qa --qf '%{NAME}\t%{EVR}\t%{SOURCERPM}\n'` of both images). The
website, the docs, the build and the tests stay out: the link to every
change covers them. A line is the "Release note" section of its pull
request when it has one (docs/maintaining.md), its title otherwise.
"Security" adds the Fedora advisories the new image brings, from dnf's
lists of both (docs/maintaining.md). It also writes README.md's
"Versions" block, the main components of the new image (--versions-block).

Usage: release-notes.py --new new.tsv [--old old.tsv] --title TITLE
       [--image REF] [--commits commits.tsv] [--pulls pulls.jsonl]
       [--compare-url URL] [--previous-release TAG] [--site URL]
       [--repository URL] [--nvidia EVR] [--nvidia-old EVR]
       [--nvidia-kernel EVR]
       [--highlights FILE] [--keep-highlights FILE]
       [--advisories-old FILE --advisories-new FILE]
       [--versions-block FILE --version VERSION]
       release-notes.py --check   (the sorting rules on sample commits)

commits.tsv: one commit per line, newest first:
SHA <tab> author login <tab> subject <tab> space-separated changed files
pulls.jsonl: one pull request per line, [number, author's permission, body]
--keep-highlights: a published release's text, whose highlights stay when
--highlights gives none
"""
import argparse
import json
import re
import sys
import tempfile
from collections import defaultdict
from pathlib import Path
from urllib.parse import quote

# Main components: badges at the top of the notes and in README.md
# (label, package)
VERSIONS = [
    ("Fedora", "fedora-release-common"), ("Kernel", "kernel"),
    ("COSMIC", "cosmic-settings"), ("Mesa", "mesa-dri-drivers"),
]
# "Main packages" table: (label, package), what the system is built on and
# what people who know it look for first. NVIDIA comes from --nvidia.
MAIN_PACKAGES = [
    ("COSMIC", "cosmic-settings"), ("Kernel", "kernel"),
    ("Mesa", "mesa-dri-drivers"), ("NVIDIA driver", None),
    ("Firmware", "linux-firmware"), ("systemd", "systemd"),
    ("bootc", "bootc"), ("rpm-ostree", "rpm-ostree"), ("Flatpak", "flatpak"),
    ("Podman", "podman"), ("Distrobox", "distrobox"), ("PipeWire", "pipewire"),
    ("FFmpeg", "ffmpeg"), ("NetworkManager", "NetworkManager"),
]
BADGE_COLOR = "4f8dff"
# Not packages: imported signing keys
IGNORED = {"gpg-pubkey", "gpg-pubkey-release"}
# Commits that change what is installed: the image or the live ISO
# (branding/ holds sources: what the image gets from it is in system_files/)
IMAGE_PATHS = re.compile(
    r"^(Containerfile$|build_files/|system_files/|cosign\.pub$|iso_files/)")
# ... except the checks run while the image builds, and the apps' unit tests
CHECK_PATHS = re.compile(
    r"^build_files/(99-tests\.sh$|image-diff/|image-state\.sh$|[^/]*-test\.sh$)"
    r"|_tests?\.rs$|/tests/")
# Commits that only change the website or the documentation, never listed
SITE_PATHS = re.compile(r"^(website/|docs/|[A-Z_]+\.md$)")
# Titles about the project's own tooling ("CI: retry every download")
INTERNAL = re.compile(r"^(CI|Tests?|Docs?|Documentation|Website|Build|Lint|Chore|Refactor)\b")
# The kinds of change, in the order and with the names of Keep a Changelog
# (https://keepachangelog.com), and the known issues. A line says its kind
# first ("Added: ...", "Fix: ...", "Small fixes: ..."). "Changed" otherwise.
KINDS = {"added": "Added", "changed": "Changed", "deprecated": "Deprecated",
         "removed": "Removed", "fixed": "Fixed", "security": "Security",
         "known": "Known issues"}
KIND = re.compile(r"^(Added|New|Changed|Deprecated|Removed|Small fixes|Bug fixes|Fix(es|ed)?|"
                  r"Security|Known issues?)\s*:\s*", re.I)
# A title such as "Fix the dock" is a fix, and stays whole
FIX = re.compile(r"^Fix(es|ed)?\b", re.I)
# Otherwise the verb that starts a title's summary ("Files: add ...", the
# form CONTRIBUTING.md asks for) gives its kind. The line stays whole
VERB_KINDS = {"add": "added", "fix": "fixed", "remove": "removed", "deprecate": "deprecated"}
# Areas about the look alone (pictures, wallpapers, icons, themes, layout):
# a version's notes say what people can do, not how it looks
APPEARANCE = re.compile(
    r"^(Avatars?|Account pictures?|Wallpapers?|Icons?|Logos?|Picture pickers?|UI harmony|"
    r"(Shared )?(app )?look|Style|Fonts?|Colou?rs?|Layout|Animations?)\b|\btheme\b", re.I)
# Areas about the website ("Image and site: ..."): a version's notes describe
# the system, never the site
SITE_AREA = re.compile(r"\b(web ?site|site)\b", re.I)
# The README's versions block, committed by the release itself
README_BOT = "github-actions[bot]"
# The subjects its commits have
README_SUBJECTS = ("README: Update versions", "Update README versions")
# Dependency updates: one line under the packages when they change the image
UPDATE_BOT = "renovate[bot]"
# ... also when a person merged them, which makes that person their author
UPDATE_SUBJECT = re.compile(r"^((chore|fix)\(deps[^)]*\): |Update dependency )")
# A pull request's "Release note" section, read only when its author can
# write to the repository: a description can change after the merge
NOTE_HEADING = re.compile(r"^#{2,3}[ \t]*Release notes?[ \t]*$", re.I | re.M)
TRUSTED = {"admin", "write"}
# "none", alone or with its reason after it ("None. Tests only.")
NO_NOTE = re.compile(r"(none|n/a|nothing)\s*([.,:(].*)?$", re.I)
ADDRESS = re.compile(r"<?https?://\S+")
MAX_NOTE_LINES, MAX_NOTE_LENGTH = 12, 300
# Around the highlights, so that a release written again keeps them
HIGHLIGHTS = ("<!-- highlights:start -->", "<!-- highlights:end -->")
# GitHub release bodies are limited to 125000 characters
MAX_LENGTH = 120000
STATUS = {"added": "✨", "updated": "🔄", "removed": "❌"}
# Fedora's advisories, the most severe first, each with its Bodhi page
SEVERITIES = ("critical", "important", "moderate", "low")
BODHI = "https://bodhi.fedoraproject.org/updates/"


def read_packages(path):
    """{name: (evr, source package)} from an rpm -qa listing."""
    evrs, sources = defaultdict(set), {}
    with open(path, encoding="utf-8") as f:
        for line in f:
            parts = line.rstrip("\n").split("\t")
            if len(parts) < 2 or not parts[0] or parts[0] in IGNORED:
                continue
            evrs[parts[0]].add(parts[1])
            # kernel-7.3.4-200.fc44.src.rpm -> kernel
            src = parts[2] if len(parts) > 2 else ""
            sources[parts[0]] = src.rsplit("-", 2)[0] if src.count("-") >= 2 else parts[0]
    return {name: (", ".join(sorted(v)), sources[name]) for name, v in evrs.items()}


def evr_of(packages, name):
    return packages[name][0] if name in packages else None


def short(evr):
    """Version for people: no epoch, no Fedora dist tag (1:26.2.7-2.fc44 -> 26.2.7-2),
    the version really shipped (1.19.0^really1.18.6-1 -> 1.18.6-1)."""
    if not evr:
        return None
    return ", ".join(re.sub(r"\.fc\d+$", "", v.split(":")[-1].split("^really")[-1])
                     for v in evr.split(", "))


def upstream(evr):
    """Upstream version from an EVR (without epoch and release)."""
    if not evr:
        return None
    return evr.split(", ")[0].split(":")[-1].rsplit("-", 1)[0]


def badge(label, value):
    """shields.io badge in the Sterenn OS accent color."""
    def escape(text):
        return quote(text.replace("-", "--").replace("_", "__"), safe="")
    return (f"![{label} {value}](https://img.shields.io/badge/"
            f"{escape(label)}-{escape(value)}-{BADGE_COLOR})")


def change_groups(old, new):
    """Package changes, one row per source package and change:
    [(status, name, count, before, after)], sorted by status then name."""
    groups = defaultdict(list)
    for name in set(old) | set(new):
        before, after = evr_of(old, name), evr_of(new, name)
        if before == after:
            continue
        status = "added" if before is None else "removed" if after is None else "updated"
        source = (new.get(name) or old.get(name))[1]
        groups[(status, source, short(before), short(after))].append(name)
    order = list(STATUS)
    rows = []
    for (status, source, before, after), names in groups.items():
        # A single binary package keeps its own name, and so do packages
        # whose source has a package of its name that changed otherwise (the
        # kernel's tools moved, the kernel did not)
        label = names[0] if len(names) == 1 else source
        if len(names) > 1 and source not in names and (source in old or source in new):
            names.sort()
            label = ", ".join(names[:3]) + (" …" if len(names) > 3 else "")
        rows.append((status, label, len(names), before, after))
    return sorted(rows, key=lambda r: (order.index(r[0]), r[1].lower()))


def other_kernel(new, nvidia_kernel):
    """The kernel of the NVIDIA image when it is not the standard image's:
    it waits for the modules of the driver (build_files/06-kernel.sh)"""
    kernel = short(nvidia_kernel)
    return kernel if kernel and kernel != short(evr_of(new, "kernel")) else None


def main_table(old, new, nvidia_old, nvidia_new, nvidia_kernel=None):
    lines = ["| | Package | Version |", "| :-: | --- | --- |"]
    for label, name in MAIN_PACKAGES:
        if name is None:
            before, after = short(nvidia_old), short(nvidia_new)
        else:
            before, after = short(evr_of(old, name)), short(evr_of(new, name))
        if name == "cosmic-settings":
            # COSMIC is released as a whole: its upstream version is enough
            before, after = upstream(evr_of(old, name)), upstream(evr_of(new, name))
        if not after:
            continue
        if old and before != after:
            icon = STATUS["added"] if before is None else STATUS["updated"]
            version = f"{before} ➡️ **{after}**" if before else f"**{after}**"
            lines.append(f"| {icon} | **{label}** | {version} |")
        else:
            lines.append(f"| | {label} | {after} |")
        if name == "kernel" and (kernel := other_kernel(new, nvidia_kernel)):
            lines.append(f"| | Kernel, for NVIDIA graphics cards | {kernel} |")
    return lines


def release_note(body):
    """Lines of the "Release note" section of a pull request description:
    None without one (the title is used), [] for "none" (nothing to say)."""
    found = NOTE_HEADING.search(body)
    if not found:
        return None
    section = body[found.end():]
    # The section ends at the next heading or at a rule (a signature after it)
    following = re.search(r"^(#{1,3}\s|(-{3,}|\*{3,}|_{3,})[ \t]*$)", section, re.M)
    if following:
        section = section[:following.start()]
    section = re.sub(r"<!--.*?-->", "", section, flags=re.S)
    lines = [re.sub(r"^[-*]\s+", "", line.strip()) for line in section.splitlines()]
    # (an address alone says nothing about the change)
    lines = [line for line in lines if line and not ADDRESS.fullmatch(line)]
    lines = [line[:MAX_NOTE_LENGTH] for line in lines][:MAX_NOTE_LINES]
    if not lines:
        return None
    if NO_NOTE.match(lines[0]):
        # (only a line that names its kind of change still counts)
        return [line for line in lines[1:] if KIND.match(line)]
    return lines


def entry(text, ref):
    """(kind, area, text, ref) of a line: its kind of change (KINDS), and
    "Area: text" names what it is about."""
    kind = "changed"
    prefix = KIND.match(text)
    if prefix:
        word = prefix[1].lower()
        kind = ("fixed" if "fix" in word else "added" if word == "new"
                else "known" if word.startswith("known") else word)
        text = text[prefix.end():]
    elif FIX.match(text):
        kind = "fixed"
    area, colon, rest = text.partition(": ")
    if colon and rest and len(area) <= 40 and ". " not in area:
        if not prefix and kind == "changed":
            kind = VERB_KINDS.get(rest.split(maxsplit=1)[0].lower(), kind)
        return kind, area, rest, ref
    return kind, "", text, ref


def component(subject):
    """What a dependency update names: "Update dependency a/b to v2" -> "b v2"."""
    text = re.sub(r"^((chore|fix)\([^)]*\): )?update (dependency )?", "", subject, flags=re.I)
    text = re.sub(r"\S*/([^/\s]+?)(\.git)?(?=\s|$)", r"\1", text)
    return re.sub(r" (docker )?(tag |digest )?to ", " ", text)


def classify(commits, pulls=None):
    """The commits that change the system, oldest first: the changes as
    (kind, area, text, ref), and the components updated. The others stay out.
    pulls: {number: (author's permission, description)}."""
    pulls = pulls or {}
    changes, components = [], []
    for sha, author, subject, files in reversed(commits):
        files = files.split()
        number = re.search(r"\s*\(#(\d+)\)$", subject)
        ref = f"#{number[1]}" if number else sha[:7]
        if number:
            subject = subject[:number.start()]
        if author == README_BOT or subject.startswith(README_SUBJECTS):
            continue
        if files and all(SITE_PATHS.match(f) for f in files):
            continue
        in_image = any(IMAGE_PATHS.match(f) and not CHECK_PATHS.search(f) for f in files)
        permission, body = pulls.get(int(number[1]), ("", "")) if number else ("", "")
        note = release_note(body) if permission in TRUSTED else None
        if note is not None:
            lines = note
        elif author == UPDATE_BOT or UPDATE_SUBJECT.match(subject):
            if in_image:
                components.append(("component", "", component(subject), ref))
            continue
        elif in_image and not INTERNAL.match(subject):
            lines = [subject]
        else:
            continue
        for line in lines:
            item = entry(line, ref)
            if not APPEARANCE.search(item[1]) and not SITE_AREA.search(item[1]):
                changes.append(item)
    return changes, components


def sentence(text, ref):
    """A line of the notes: a capital first, a full stop last."""
    return f"{text[:1].upper()}{text[1:].removesuffix('.')} ({ref})."


def grouped(entries):
    """Markdown list: the lines of one area under its name, the areas with
    the most lines first, the others in the order they were merged."""
    groups = {}
    for position, (_, area, text, ref) in enumerate(entries):
        groups.setdefault(area.lower() or position, (area, []))[1].append((text, ref))
    lines = []
    for area, items in sorted(groups.values(), key=lambda group: -len(group[1])):
        if len(items) > 1:
            lines.append(f"- **{area}**")
            lines += [f"  - {sentence(*item)}" for item in items]
        else:
            lines.append("- " + (f"**{area}:** " if area else "") + sentence(*items[0]))
    return lines


def read_pulls(path):
    """{number: (author's permission, description)} from pulls.jsonl."""
    pulls = {}
    with open(path, encoding="utf-8") as f:
        for line in f:
            if line.strip():
                number, permission, body = json.loads(line)
                pulls[int(number)] = (permission or "", body or "")
    return pulls


def highlights_of(path):
    """The highlights kept in a published release's text, empty if none."""
    with open(path, encoding="utf-8") as f:
        text = f.read()
    start, end = text.find(HIGHLIGHTS[0]), text.find(HIGHLIGHTS[1])
    return text[start + len(HIGHLIGHTS[0]):end].strip() if 0 <= start < end else ""


def read_advisories(path):
    """{advisory: (severity, {package names})} from dnf's JSON list, None
    if it cannot be read."""
    try:
        with open(path, encoding="utf-8") as f:
            entries = json.load(f)
    except (OSError, ValueError):
        return None
    if not isinstance(entries, list):
        return None
    found = {}
    for entry in entries:
        if entry.get("type", "security") != "security" or not entry.get("name"):
            continue
        severity, packages = found.setdefault(
            entry["name"], ((entry.get("severity") or "none").lower(), set()))
        packages.add(entry.get("nevra", "").rsplit("-", 2)[0])
    return found


def fixed_advisories(old, new):
    """Markdown lines: the advisories missing before and not now."""
    fixed = [(name, severity, packages) for name, (severity, packages) in old.items()
             if name not in new]
    rank = {severity: n for n, severity in enumerate(SEVERITIES)}
    fixed.sort(key=lambda a: (rank.get(a[1], len(SEVERITIES)), a[0]))
    return [f"- [{name}]({BODHI}{quote(name)})"
            + (f" ({severity.capitalize()})" if severity in rank else "") + ": "
            + ", ".join(sorted(p for p in packages if p)) for name, severity, packages in fixed]


def security_section(entries, old_path, new_path, kernel=None):
    """The "Security" section: Sterenn's own changes, then Fedora's fixes.
    Empty when there is nothing to say and no lists to compare. The lists are
    the standard image's: `kernel` is the NVIDIA image's when it differs."""
    lines = grouped(entries)
    fedora = []
    if old_path and new_path:
        old, new = read_advisories(old_path), read_advisories(new_path)
        if old is None or new is None:
            fedora = ["Fedora's security advisories could not be listed for this version: "
                      "the package changes below include every update."]
        elif fixed := fixed_advisories(old, new):
            fedora = ["Fedora security updates in this version:", ""] + fixed
            if kernel:
                fedora += ["", f"The version for NVIDIA graphics cards has the kernel {kernel}: "
                           "a newer kernel comes to it once the driver is ready for it."]
        elif not lines:
            fedora = ["No security update in this version."]
    if lines and fedora:
        lines.append("")
    lines += fedora
    return ["## Security", ""] + lines + [""] if lines else []


def check():
    """The sorting rules on sample commits: exits with an error if one is
    listed where it does not belong (tests/lint.sh)."""
    writer = "write"
    commits = [  # newest first, as release-notes.yml writes them
        ("9" * 39 + "8", "dev", "Updates: fix the progress row (#16)", "build_files/x.rs"),
        ("9" * 40, "dev", "Files: add .rar archives (#15)", "build_files/x.sh"),
        ("a" * 40, "dev", "Login screen: bigger pictures (#9)", "build_files/greeter/x.rs"),
        ("b" * 40, "dev", "Website: a new page (#8)", "website/a.html docs/b.md"),
        ("c" * 40, "dev", "CI: retry downloads (#7)", ".github/workflows/build.yml build_files/x.sh"),
        ("d" * 40, "dev", "Small fixes: the dock, a typo (#6)", "system_files/usr/bin/x"),
        ("e" * 40, "renovate[bot]", "Update dependency ublue-os/uupd to v1.5.10 (#5)",
         "build_files/uupd/build.sh"),
        ("e" * 39 + "1", "dev", "chore(deps): update dependency starship/starship to v1.28.1 (#20)",
         "build_files/starship.sh"),
        ("f" * 40, "renovate[bot]", "Update GitHub Actions (#4)", ".github/workflows/lint.yml"),
        ("0" * 40, "dev", "Compositor: linear buffers on virgl (#3)", "build_files/compositor/build.sh"),
        ("1" * 40, "dev", "Image check after a Fedora update (#2)", "build_files/image-diff/a.txt"),
        ("2" * 40, "dev", "Login screen: a row of 4 (#1)", "build_files/greeter/y.rs"),
        ("3" * 40, "github-actions[bot]", "Update README versions for stable-1", "README.md"),
        ("3" * 39 + "1", "dev", "README: Update versions for stable-2 (#19)", "README.md"),
        ("4" * 40, "dev", "Theme sources only (#10)", "branding/firefox-theme/x.json"),
        ("5" * 40, "dev", "Project organization: lint (#11)", "build_files/x.sh"),
        ("6" * 40, "dev", "Store: shown first (#12)", "build_files/store/x.py"),
        ("7" * 40, "dev", "Wallpapers: a finer finish (#13)", "build_files/wallpapers/x.svg"),
        ("8" * 40, "dev", "Firefox theme 2.0: new colours (#14)", "system_files/usr/x.xpi"),
        ("9" * 39 + "7", "dev", "Image and site: smaller updates (#17)", "build_files/x.sh website/a.css"),
        ("9" * 39 + "6", "dev", "Sites: an allow list (#18)", "build_files/x.rs website/a.css"),
    ]
    pulls = {
        3: (writer, "## What\n\nText.\n\n## Release note\n"
                    "- Fix: Virtual machines: VS Code opens with 3D\n- Icons: one style\n\n"
                    "## Tests\nAll."),
        11: (writer, "## Release note\nnone"),
        12: ("read", "## Release note\n- Anything at all"),
        13: (writer, "## Release note\n- Added: Wallpapers: a new one"),
        2: (writer, "## Release note\n- Added: Printing: a new driver"),
        18: (writer, "## Release note\n- Website: wider pages\n- Sites: an allow list"),
    }
    changes, components = classify(commits, pulls)
    got = {kind: [(a, t, r) for k, a, t, r in changes if k == kind] for kind in ("added", "changed", "fixed")}
    got["components"] = [t for *_, t, _ in components]
    want = {
        "added": [("Printing", "a new driver", "#2"), ("Files", "add .rar archives", "#15")],
        "changed": [("Sites", "an allow list", "#18"), ("Store", "shown first", "#12"),
                    ("Login screen", "a row of 4", "#1"), ("Login screen", "bigger pictures", "#9")],
        "fixed": [("Virtual machines", "VS Code opens with 3D", "#3"), ("", "the dock, a typo", "#6"),
                  ("Updates", "fix the progress row", "#16")],
        "components": ["starship v1.28.1", "uupd v1.5.10"],
    }
    lines = grouped([c for c in changes if c[0] == "changed"])
    if got != want or lines != ["- **Login screen**", "  - A row of 4 (#1).", "  - Bigger pictures (#9).",
                                "- **Sites:** An allow list (#18).", "- **Store:** Shown first (#12)."]:
        sys.exit(f"release-notes.py --check: expected {want}, got {got}, lines {lines}")
    if (release_note("## Release notes\n<!-- one line -->\n") is not None
            or release_note("No section") is not None):
        sys.exit("release-notes.py --check: an empty or missing section must give the title")
    if release_note("## Release note\n\nnone\n\n---\n_Signed_\n") != []:
        sys.exit("release-notes.py --check: a rule must end the section")
    if (release_note("## Release note\n- None. Tests only, nothing in the image.\n") != []
            or release_note("## Release note\nNone of the apps starts twice\n") == []):
        sys.exit('release-notes.py --check: "none" can have its reason after it')
    address = "\n\nhttps://example.org/a_1\n"
    if (release_note(f"## Release note\n- None\n\nWritten with a tool\n{address}") != []
            or release_note("## Release note\nNone (docs).\n- Fix: Files: opens") != ["Fix: Files: opens"]
            or release_note(f"## Release note\n{address}") is not None
            or release_note(f"## Release note\n- See https://example.org\n{address}") != ["See https://example.org"]):
        sys.exit("release-notes.py --check: an address alone is no line of the notes")
    if component("chore(deps): update dependency a/b to v1.2") != "b v1.2":
        sys.exit("release-notes.py --check: a component must come without its commit prefix")
    if short("1.19.0^really1.18.6-1.fc45") != "1.18.6-1":
        sys.exit("release-notes.py --check: a ^really version must show what is shipped")
    check_security()
    print("release-notes.py: sorting rules OK")


def check_security():
    """The "Security" section on sample dnf lists."""
    old = [
        {"name": "FEDORA-2026-b", "type": "security", "severity": "Moderate",
         "nevra": "curl-0:8.17.0-2.fc45.x86_64"},
        {"name": "FEDORA-2026-b", "type": "security", "severity": "Moderate",
         "nevra": "libcurl-0:8.17.0-2.fc45.x86_64"},
        {"name": "FEDORA-2026-a", "type": "security", "severity": "Important",
         "nevra": "dbus-1:1.16.2-1.fc45.x86_64"},
        {"name": "FEDORA-2026-c", "type": "security", "severity": "Low",
         "nevra": "vim-2:9.1.1-1.fc45.x86_64"},
        {"name": "FEDORA-2026-d", "type": "bugfix", "severity": "None",
         "nevra": "mesa-0:25.3.1-1.fc45.x86_64"},
        {"name": "FEDORA-2026-e", "type": "security", "severity": "None",
         "nevra": "expat-0:2.7.3-1.fc45.x86_64"},
    ]
    new = [old[4]]
    with tempfile.TemporaryDirectory() as folder:
        paths = {}
        for name, entries in (("old", old), ("new", new), ("same", old)):
            paths[name] = Path(folder, f"{name}.json")
            paths[name].write_text(json.dumps(entries), encoding="utf-8")
        paths["bad"] = Path(folder, "bad.json")
        paths["bad"].write_text("dnf failed", encoding="utf-8")
        got = security_section([], paths["old"], paths["new"])
        want = ["## Security", "", "Fedora security updates in this version:", "",
                f"- [FEDORA-2026-a]({BODHI}FEDORA-2026-a) (Important): dbus",
                f"- [FEDORA-2026-b]({BODHI}FEDORA-2026-b) (Moderate): curl, libcurl",
                f"- [FEDORA-2026-c]({BODHI}FEDORA-2026-c) (Low): vim",
                f"- [FEDORA-2026-e]({BODHI}FEDORA-2026-e): expat", ""]
        if got != want:
            sys.exit(f"release-notes.py --check: expected {want}, got {got}")
        ours = [("security", "Family link", "only TLS 1.3 is accepted.", "#20")]
        got = security_section(ours, paths["old"], paths["new"])
        if got[2:4] != ["- **Family link:** Only TLS 1.3 is accepted (#20).", ""] or got[4] != want[2]:
            sys.exit(f"release-notes.py --check: Sterenn's changes come first, got {got}")
        if security_section([], paths["same"], paths["old"]) != [
                "## Security", "", "No security update in this version.", ""]:
            sys.exit("release-notes.py --check: no fix must say so")
        if "could not be listed" not in security_section([], paths["bad"], paths["new"])[2]:
            sys.exit("release-notes.py --check: an unreadable list must say so")
        if security_section([], None, None) != []:
            sys.exit("release-notes.py --check: no list, no section")
        # The NVIDIA image waits for its driver: the lists are not about it
        packages = {"kernel": ("7.3.11-300.fc45", "kernel")}
        for evr, said in (("7.3.10-300.fc45", True), ("7.3.11-300.fc45", False), (None, False)):
            text = "\n".join(security_section([], paths["old"], paths["new"], other_kernel(packages, evr))
                             + main_table(packages, packages, None, None, evr))
            if (text.count("7.3.10") == 2) != said or ("NVIDIA graphics cards" in text) != said:
                sys.exit(f"release-notes.py --check: kernel of the NVIDIA image {evr}, got {text}")


def main():
    if sys.argv[1:] == ["--check"]:
        check()
        return
    parser = argparse.ArgumentParser()
    parser.add_argument("--new", required=True)
    parser.add_argument("--old")
    parser.add_argument("--title", required=True)
    parser.add_argument("--image", help="Image reference of this exact build")
    parser.add_argument("--commits")
    parser.add_argument("--pulls", help="pulls.jsonl: author's permission and description by number")
    parser.add_argument("--compare-url")
    parser.add_argument("--previous-release", help="Tag of the previous stable release")
    parser.add_argument("--site", help="Website URL")
    parser.add_argument("--repository", help="Repository URL, to report a problem")
    parser.add_argument("--highlights", help="File with hand-written highlights (Markdown)")
    parser.add_argument("--keep-highlights", help="Published release text with highlights to keep")
    parser.add_argument("--nvidia", help="EVR of the NVIDIA driver in the NVIDIA image")
    parser.add_argument("--nvidia-old", help="EVR of the NVIDIA driver before")
    parser.add_argument("--nvidia-kernel", help="EVR of the kernel in the NVIDIA image")
    parser.add_argument("--advisories-old",
                        help="dnf's JSON list of the security advisories the previous image lacks")
    parser.add_argument("--advisories-new",
                        help="The same list for the new image, with the same metadata")
    parser.add_argument("--versions-block", help="Write the README versions block here")
    parser.add_argument("--version",
                        help="Sterenn OS version as shown (F45.20261130.1), for the versions block")
    args = parser.parse_args()

    new = read_packages(args.new)
    if not new:
        sys.exit(f"No packages in {args.new}")
    old = read_packages(args.old) if args.old else {}

    versions = [(label, upstream(evr_of(new, name))) for label, name in VERSIONS]
    versions.append(("NVIDIA", upstream(args.nvidia)))
    badges = " ".join(badge(label, value) for label, value in versions if value)

    if args.versions_block:
        about = f" (Sterenn OS {args.version})" if args.version else ""
        block = [f"In the current `stable` image{about}:", "",
                 # No badge for a version not found (e.g. no NVIDIA image)
                 "\n".join(badge(label, value) for label, value in versions if value)]
        with open(args.versions_block, "w", encoding="utf-8") as f:
            f.write("\n".join(block) + "\n")

    out = [f"# {args.title}", "", badges, ""]
    if old or args.previous_release:
        since = f" since `{args.previous_release}`" if args.previous_release else ""
        out += [f"The stable update of Sterenn OS{since}. Installed systems "
                "download it on their own: it is used after the next restart.", ""]
    else:
        out += ["The first stable release of Sterenn OS.", ""]

    highlights = ""
    if args.highlights:
        with open(args.highlights, encoding="utf-8") as f:
            highlights = f.read().strip()
    if not highlights and args.keep_highlights:
        highlights = highlights_of(args.keep_highlights)
    if highlights:
        out += ["## Highlights", "", HIGHLIGHTS[0], highlights, HIGHLIGHTS[1], ""]

    commits = []
    if args.commits:
        with open(args.commits, encoding="utf-8") as f:
            for line in f:
                if line.strip():
                    parts = line.rstrip("\n").split("\t")
                    commits.append((parts + ["", "", ""])[:4])
    pulls = read_pulls(args.pulls) if args.pulls else {}
    changes, components = classify(commits, pulls)

    rows = change_groups(old, new) if old else []
    if args.commits and not changes:
        out += ["No new feature or fix of Sterenn OS itself in this version"
                + (", only the package updates below." if rows or components or not old
                   else ", and no package changed."), ""]
    for kind, heading in KINDS.items():
        entries = [change for change in changes if change[0] == kind]
        if kind == "security":
            out += security_section(entries, args.advisories_old, args.advisories_new,
                                    other_kernel(new, args.nvidia_kernel))
        elif entries:
            out += [f"## {heading}", ""] + grouped(entries) + [""]

    out += ["## Main packages", ""]
    out += main_table(old, new, args.nvidia_old, args.nvidia, args.nvidia_kernel) + [""]
    if components:
        out += ["Also updated: " + ", ".join(f"{text} ({ref})" for *_, text, ref in components)
                + ".", ""]

    if old:
        counts = {s: sum(1 for r in rows if r[0] == s) for s in STATUS}
        summary = ", ".join(f"{n} {s}" for s, n in counts.items() if n) or "no change"
        out += ["<details>", f"<summary><b>All package changes</b> ({summary})</summary>", ""]
        if rows:
            out += ["| | Package | Previous | New |", "| :-: | --- | --- | --- |"]
            for status, label, count, before, after in rows:
                name = f"{label} <sub>×{count}</sub>" if count > 1 else label
                out.append(f"| {STATUS[status]} | {name} | {before or ''} | {after or ''} |")
        else:
            out.append("No package changed.")
        out += ["", "</details>", ""]
    else:
        out += [f"{len(new)} packages, no previous version to compare with.", ""]

    out += ["## Install or upgrade", ""]
    if old or args.previous_release:
        out.append("- **Already installed:** nothing to do. To get it sooner: **Control Center**, "
                   "then **Update** (or `ujust update`).")
    if args.site:
        out.append(f"- **New install:** download the live ISO from the [website]({args.site}). "
                   f"[How to check it]({args.site.rstrip('/')}/docs/privacy/#verify).")
    if args.image:
        repo_image = args.image.rsplit(":", 1)[0]
        out += ["- **From another bootc system** (Bluefin, Aurora, Bazzite, Fedora Atomic…):", "",
                "  ```bash",
                f"  sudo bootc switch {repo_image}:stable",
                "  sudo systemctl reboot",
                "  ```", ""]
        if args.site:
            out += [f"  NVIDIA graphics cards: `{repo_image}-nvidia:stable`, see the "
                    f"[install guide]({args.site.rstrip('/')}/#install) for Secure Boot.", ""]
    if args.site and (old or args.previous_release):
        wrong = ("- **Something wrong since the update?** [Go back to the previous version]"
                 f"({args.site.rstrip('/')}/docs/updates/#go-back): your files stay as they are.")
        if args.repository:
            wrong += f" Then [report the problem]({args.repository.rstrip('/')}/issues/new/choose)."
        out += [wrong, ""]
    if args.image:
        out += [f"This exact build: `{args.image}`", ""]
    # Every change, the website and the build included
    if args.compare_url:
        out += [f"**Full Changelog**: {args.compare_url}", ""]
    if args.site:
        out += [f"**Documentation**: {args.site.rstrip('/')}/docs/", ""]

    text = "\n".join(out)
    if len(text) > MAX_LENGTH:
        cut = text.rfind("\n", 0, MAX_LENGTH)
        text = text[:cut] + "\n\n*(list cut: too many changes for a release page)*\n"
    sys.stdout.write(text)


if __name__ == "__main__":
    main()
