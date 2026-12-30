#!/usr/bin/env python3
"""What the images are built from and that has stopped moving.

- The images, whatever digest we have pinned, and the package repositories
  outside Fedora's: their last change, against the days it may take.
- The tool that makes the ISO, held back like that of projectbluefin/iso.
- The kernel of the stable and testing images: how long Fedora has had a newer
  one. Fedora's advisories do not tell: a kernel that fixes a serious flaw can
  come with none, and a new one takes the place of the last, whose age is lost.

With --issue, the issue TITLE names them, with a comment only for the ones it
did not name yet, and closes once none is left. What to do:
docs/maintaining.md, "An upstream that stopped".

Usage: upstream-ages.py RESULTS --images NAME... [--issue] [--now EPOCH]
       upstream-ages.py --self-test
RESULTS holds, for each image and channel, NAME.CHANNEL.kernels (fedora-fixes.yml):
the version of the image's kernel, then one line for each kernel of Fedora,
its version and its build time. --issue needs GH_TOKEN and GITHUB_REPOSITORY.
Exit status: 1 when something could not be read.
"""
import argparse
import calendar
import json
import os
import re
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from unittest import mock

HERE = Path(__file__).resolve().parent
CONTAINERFILE = HERE.parent.parent / "Containerfile"
ISO_WORKFLOW = HERE.parent / "workflows/build-live-iso.yml"
TITLE = "Upstreams that stopped moving"
# Days between two builds, with a margin. By their name in the Containerfile:
# the base image is built every day, Homebrew's every week at least
IMAGES = {"BASE_IMAGE": 4, "BREW_IMAGE": 21}
# The others, built every day: what compiles our programs
# (Containerfile.helpers) and NVIDIA's modules (35-nvidia.sh)
OTHER_IMAGES = {
    "registry.fedoraproject.org/fedora:{release}": 7,
    "ghcr.io/ublue-os/akmods-nvidia-open:main-{release}": 10,
}
# Days between two changes: Mesa and the codecs, NVIDIA's driver, Tailscale
REPOSITORIES = {
    "https://negativo17.org/repos/multimedia/fedora-{release}/x86_64": 14,
    "https://negativo17.org/repos/nvidia/fedora-{release}/x86_64": 45,
    "https://pkgs.tailscale.com/stable/fedora/x86_64": 45,
}
# Where projectbluefin/iso names the commit of titanoboa it builds with
ISO_TOOL = "https://raw.githubusercontent.com/projectbluefin/iso/main/.github/workflows/reusable-build-iso-anaconda.yml"
# Days since the build of the first newer kernel: Fedora tests one for a day
# or two, NVIDIA's modules and the daily build take another. The weekly
# promotion takes a testing build of 3 days before. Fedora can test a new series
# for longer: the issue then opens some days too soon
KERNEL_DAYS = {"testing": 6, "stable": 17}
DAY = 86400
NAMED = re.compile(r"<!-- named: (.*) -->")


def run(*args):
    try:
        return subprocess.run(args, check=True, capture_output=True, text=True).stdout
    except subprocess.CalledProcessError as err:
        print(err.stderr, file=sys.stderr)
        raise


def references(text):
    """{"BASE_IMAGE": "quay.io/fedora/fedora-bootc:45"}: without the digest"""
    found = {name: re.search(rf'^ARG {name}="([^"@]+)', text, re.M) for name in IMAGES}
    if missing := [name for name, match in found.items() if not match]:
        raise ValueError(f"not in the Containerfile: {', '.join(missing)}")
    return {name: match[1] for name, match in found.items()}


def watched(text):
    """[(image or repository, how to read its age, days it may take)], given
    the text of the Containerfile"""
    images = references(text)
    release = images["BASE_IMAGE"].rpartition(":")[2]
    return ([(images[name], built, days) for name, days in IMAGES.items()]
            + [(name.format(release=release), built, days) for name, days in OTHER_IMAGES.items()]
            + [(name.format(release=release), changed, days) for name, days in REPOSITORIES.items()])


def built(reference):
    """The day an image was built, in UNIX time"""
    created = json.loads(run("skopeo", "inspect", "--retry-times", "3", "--no-tags",
                             f"docker://{reference}"))["Created"]
    return calendar.timegm(time.strptime(created[:19], "%Y-%m-%dT%H:%M:%S"))


def changed(repository):
    """The day a package repository last changed, in UNIX time"""
    return last_change(fetch(f"{repository}/repodata/repomd.xml"))


def last_change(repomd):
    found = re.findall(r"<timestamp>(\d+)", repomd)
    if not found:
        raise ValueError("no date in its repomd.xml")
    return max(map(int, found))


def fetch(url):
    return run("curl", "-fsSL", "--retry", "3", "--retry-all-errors", "--max-time", "60", url)


def old_iso_tool(ours, theirs):
    """The same as old() for the tool of the ISO, given our workflow and the
    other project's"""
    commit = re.search(r'TITANOBOA_REF: "([0-9a-f]{40})"', ours)
    if not commit or "ublue-os/titanoboa" not in theirs:
        raise ValueError("its commit is not where it was")
    if commit[1] in theirs:
        return []
    return [("`ublue-os/titanoboa`", f"projectbluefin/iso no longer builds with {commit[1][:12]}, as we do", "-", "-")]


def epoch(value):
    """dnf's build time: UNIX time, or a date and time in UTC"""
    if value.isdigit():
        return int(value)
    return calendar.timegm(time.strptime(value[:16], "%Y-%m-%d %H:%M"))


def order(version):
    """7.3.11-300.fc45 after 7.3.9-300.fc45"""
    return [int(part) for part in re.findall(r"\d+", version)]


def old(what, when, limit, now):
    """[(what, last change, days, limit)] when it is over its limit, or []"""
    days = (now - when) // DAY
    return [(f"`{what}`", f"last changed {day(when)}", days, limit)] if days > limit else []


def old_kernels(text, image, channel, now):
    """The same for the kernel of an image, from its .kernels file"""
    lines = text.split("\n")
    ours = lines[0].strip()
    kernels = [line.split(None, 1) for line in lines[1:] if line.strip()]
    if not re.fullmatch(r"[0-9][\w.~-]*", ours) or not kernels:
        raise ValueError("no kernel in the list")
    newer = sorted((epoch(when.strip()), version) for version, when in kernels if order(version) > order(ours))
    if not newer:
        return []
    days = (now - newer[0][0]) // DAY
    if days <= KERNEL_DAYS[channel]:
        return []
    newest = max((version for _, version in newer), key=order)
    return [(f"Kernel of `{image}:{channel}`", f"{ours}, Fedora has {newest}, "
             f"and a newer one than ours since {day(newer[0][0])}", days, KERNEL_DAYS[channel])]


def day(when):
    return time.strftime("%Y-%m-%d", time.gmtime(when))


def table(late):
    return "\n".join(["| What | State | Days | Limit |", "| --- | --- | --- | --- |"]
                     + [f"| {what} | {state} | {days} | {limit} |" for what, state, days, limit in late])


def issue_body(late, named, run_url):
    return "\n".join([
        "What the images are built from has not moved for longer than it should. Its fixes reach "
        "nobody meanwhile. What to do: docs/maintaining.md, \"An upstream that stopped\". This "
        "issue closes once everything moves again.", "", table(late), "", f"Last checked: {run_url}",
        f"<!-- named: {', '.join(sorted(named))} -->"])


def plan_issue(issue, late, problems, run_url):
    """What to do with the issue, given the open one (None, or its number and
    body): a list of (action, number, text). Nobody is told of an edit, so what
    it did not name yet gets a comment."""
    if not late:
        # It closes only when everything was read
        return [("close", issue["number"], f"Everything moves again: {run_url}")] if issue and not problems else []
    names = {what for what, *_ in late}
    if not issue:
        return [("create", None, issue_body(late, names, run_url))]
    match = NAMED.search(issue["body"] or "")
    before = set(match[1].split(", ")) if match else set()
    # What moves again is new the next time, unless it could just not be read
    edit = ("edit", issue["number"], issue_body(late, names | before if problems else names, run_url))
    if new := [line for line in late if line[0] not in before]:
        # (the comment first: a run that fails in between says it again)
        return [("comment", issue["number"], "New:\n\n" + table(new)), edit]
    return [edit]


def update_issue(late, problems):
    repo = os.environ["GITHUB_REPOSITORY"]
    run_url = (f"{os.environ.get('GITHUB_SERVER_URL', 'https://github.com')}/{repo}"
               f"/actions/runs/{os.environ.get('GITHUB_RUN_ID', '')}")
    issues = str(HERE.parent / "actions/failure-issue/issue.sh")
    number = run(issues, "number", TITLE).strip()
    issue = {"number": number, "body": run(issues, "body", TITLE)} if number else None
    for action, _, text in plan_issue(issue, late, problems, run_url):
        with tempfile.NamedTemporaryFile("w", suffix=".md") as body:
            body.write(text)
            body.flush()
            if action == "create":
                print(run(issues, "open", TITLE, body.name))
            elif action == "close":
                run("gh", "issue", "close", number, "--repo", repo, "--comment", text)
            else:
                run("gh", "issue", action, number, "--repo", repo, "--body-file", body.name)


def read_all(folder, names, now):
    """([(what, state, days, limit)], [what could not be read])"""
    late, problems = [], []

    def read(what, lines):
        try:
            late.extend(lines())
        except (OSError, ValueError, KeyError, subprocess.CalledProcessError) as err:
            problems.append(f"{what}: {getattr(err, 'stderr', '') or err}".strip())

    for what, age, limit in watched(CONTAINERFILE.read_text()):
        read(what, lambda: old(what, age(what), limit, now))
    read("ublue-os/titanoboa", lambda: old_iso_tool(ISO_WORKFLOW.read_text(), fetch(ISO_TOOL)))
    for image in names:
        for channel in KERNEL_DAYS:
            read(f"kernel of {image}:{channel}", lambda: old_kernels(
                (folder / f"{image}.{channel}.kernels").read_text(), image, channel, now))
    return late, problems


def self_test():
    now = 1_800_000_000

    def kernels(ours, *others):
        return "\n".join([ours] + [f"{version} {now - days * DAY - 60}" for version, days in others]) + "\n"

    found = references('ARG BASE_IMAGE="ghcr.io/a/base:45"\nARG BREW_IMAGE="ghcr.io/b/brew:latest@sha256:00"\n')
    assert found == {"BASE_IMAGE": "ghcr.io/a/base:45", "BREW_IMAGE": "ghcr.io/b/brew:latest"}, found
    try:
        references('ARG BASE_IMAGE="ghcr.io/a/base:45"\n')
        raise AssertionError("an image missing from the Containerfile went unseen")
    except ValueError:
        pass
    # Every image of the Containerfile, and what it takes from elsewhere
    text = CONTAINERFILE.read_text()
    assert set(re.findall(r"^ARG (\w+_IMAGE)=", text, re.M)) == set(IMAGES)
    names = {what: days for what, _, days in watched('ARG BASE_IMAGE="a/base:45"\nARG BREW_IMAGE="b/brew:latest"\n')}
    assert names["a/base:45"] == 4 and names["ghcr.io/ublue-os/akmods-nvidia-open:main-45"] == 10, names

    assert old("base:45", now - 4 * DAY - 60, 4, now) == []
    [late] = old("base:45", now - 5 * DAY - 60, 4, now)
    assert late[0] == "`base:45`" and late[2:] == (5, 4), late
    # A repository's date is its newest list's
    multimedia, limit = next((what, days) for what, days in names.items() if "/multimedia/" in what)
    assert multimedia == "https://negativo17.org/repos/multimedia/fedora-45/x86_64", multimedia
    for age, expected in ((limit, 0), (limit + 1, 1)):
        changes = [f"<timestamp>{now - days * DAY}</timestamp>" for days in (age + 30, age, age + 2)]
        assert len(old(multimedia, last_change("".join(changes)), limit, now)) == expected, age
    try:
        last_change("<html>")
        raise AssertionError("a repository without a date passes")
    except ValueError:
        pass
    ours, theirs = f'TITANOBOA_REF: "{"a1" * 20}"', "clone ublue-os/titanoboa, checkout "
    assert old_iso_tool(ours, theirs + "a1" * 20) == []
    assert "a1a1a1a1a1a1" in old_iso_tool(ours, theirs + "b2" * 20)[0][1]
    for unread in (("", theirs), (ours, "404: Not Found")):
        try:
            old_iso_tool(*unread)
        except ValueError:
            continue
        raise AssertionError(f"a commit that moved elsewhere passes: {unread}")

    # The age is the first missed kernel's: newer ones do not start it again
    missed = kernels("7.3.8-300.fc45", ("7.3.11-300.fc45", 1), ("7.3.9-300.fc45", 9), ("7.3.10-300.fc45", 4),
                     ("7.3.8-300.fc45", 15), ("7.2.12-300.fc45", 40))
    [late] = old_kernels(missed, "sterenn", "testing", now)
    assert late[2:] == (9, 6) and "Fedora has 7.3.11-300.fc45" in late[1], late
    assert old_kernels(missed, "sterenn", "stable", now) == []
    assert old_kernels(kernels("7.3.11-300.fc45", ("7.3.11-300.fc45", 90), ("7.3.9-300.fc45", 99)),
                       "sterenn", "testing", now) == []
    assert old_kernels(kernels("7.3.9-300.fc45", ("7.4.0-300.fc45", 7)), "sterenn", "testing", now)
    assert old_kernels("7.3.8-300.fc45\n7.3.9-300.fc45 2027-01-01 10:00:00\n", "sterenn", "testing", now)[0][2] == 13
    for unread in ("", "\n", "7.3.8-300.fc45\n7.3.9-300.fc45\n", "7.3.8-300.fc45\n", "error: no such file\n7.3.9-300.fc45 1\n"):
        try:
            old_kernels(unread, "sterenn", "testing", now)
        except ValueError:
            continue
        raise AssertionError(f"an unread list passes: {unread!r}")

    # Each of them is read, and one that cannot be hides none of the others
    def stopped(_):
        return now - 99 * DAY

    with tempfile.TemporaryDirectory() as folder, mock.patch.dict(
            globals(), built=stopped, changed=stopped, fetch=lambda _: "clone ublue-os/titanoboa, checkout main"):
        (Path(folder) / "sterenn.testing.kernels").write_text(missed)
        found, problems = read_all(Path(folder), ["sterenn"], now)
    expected = ("/fedora-bootc:", "/brew:", "/fedora:", "/akmods-nvidia-open:", "/multimedia/", "/nvidia/", "tailscale",
                "titanoboa", "sterenn:testing")
    assert all(part in what for part, (what, *_) in zip(expected, found, strict=True)), found
    assert len(problems) == 1 and "sterenn:stable" in problems[0], problems

    # The issue: opened, edited in place, a comment for what it did not name
    base = ("`base:45`", "last built 2027-01-01", 5, 4)
    [(action, _, body)] = plan_issue(None, [base], [], "url")
    assert action == "create" and "| `base:45` |" in body and "<!-- named: `base:45` -->" in body, body
    issue = {"number": "7", "body": body}
    assert [a[0] for a in plan_issue(issue, [base], [], "url")] == ["edit"]
    [comment, edit] = plan_issue(issue, [base, late], [], "url")
    assert edit[0] == "edit" and comment[0] == "comment", (edit, comment)
    assert "| Kernel of `sterenn:testing` |" in comment[2] and "base:45" not in comment[2], comment
    issue["body"] = edit[2]
    assert [a[0] for a in plan_issue(issue, [late, base], [], "url")] == ["edit"]
    # The kernel moves again, then stops once more. Not read is not moving
    for problems, told in (([], ["comment", "edit"]), (["kernel of sterenn:testing"], ["edit"])):
        [(action, _, body)] = plan_issue(issue, [base], problems, "url")
        assert action == "edit"
        assert [a[0] for a in plan_issue({"number": "7", "body": body}, [base, late], [], "url")] == told
    assert plan_issue(issue, [], [], "url")[0][0] == "close"
    assert plan_issue(issue, [], ["base:45"], "url") == plan_issue(None, [], [], "url") == []
    print("upstream-ages.py: self-test passed")


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n", 1)[0])
    parser.add_argument("results", nargs="?", type=Path)
    parser.add_argument("--images", nargs="+")
    parser.add_argument("--issue", action="store_true")
    parser.add_argument("--now", type=int, default=None)
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    if args.self_test:
        self_test()
        return 0
    if not args.results or not args.images:
        parser.error("RESULTS and --images are needed")
    now = args.now if args.now is not None else int(time.time())
    late, problems = read_all(args.results, args.images, now)
    print("## What the images are built from\n")
    print(table(late) if late else "Everything read moves as it should.")
    for problem in problems:
        print(f"- Could not check {problem}")
    # What is late is said even when the rest could not be read
    if args.issue:
        update_issue(late, problems)
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
