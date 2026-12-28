#!/usr/bin/env python3
"""What the images are built from and that has stopped moving.

- The images named in the Containerfile: the last build of each, whatever
  digest we have pinned, against the days it may take (IMAGES).
- The kernel of the stable and testing images: how long Fedora has had a newer
  one. Fedora's advisories do not tell: a kernel that fixes a serious flaw can
  come with none, and a new one takes the place of the last, whose age is lost.

With --issue, the issue TITLE names them: opened, edited in place with a
comment only for the ones it did not name yet, and closed once none is left. What could not be read is an error, never up to date.
What to do: docs/maintaining.md, "An upstream that stopped".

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

HERE = Path(__file__).resolve().parent
CONTAINERFILE = HERE.parent.parent / "Containerfile"
TITLE = "Upstreams that stopped moving"
# Days between two builds, with a margin: the base image is built every day,
# the two others every week at least
IMAGES = {"BASE_IMAGE": 4, "COMMON_IMAGE": 21, "BREW_IMAGE": 21}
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


def built(reference):
    """The day an image was built, in UNIX time"""
    created = json.loads(run("skopeo", "inspect", "--retry-times", "3", "--no-tags",
                             f"docker://{reference}"))["Created"]
    return calendar.timegm(time.strptime(created[:19], "%Y-%m-%dT%H:%M:%S"))


def epoch(value):
    """dnf's build time: UNIX time, or a date and time in UTC"""
    if value.isdigit():
        return int(value)
    return calendar.timegm(time.strptime(value[:16], "%Y-%m-%d %H:%M"))


def order(version):
    """7.3.11-300.fc45 after 7.3.9-300.fc45"""
    return [int(part) for part in re.findall(r"\d+", version)]


def old_images(ages, now):
    """[(what, last build, days, limit)] of the images over their limit"""
    late = []
    for name, (reference, when) in ages.items():
        days = (now - when) // DAY
        if days > IMAGES[name]:
            late.append((f"`{reference}`", "last built " + day(when), days, IMAGES[name]))
    return late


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
    late, problems, ages = [], [], {}
    for name, reference in references(CONTAINERFILE.read_text()).items():
        try:
            ages[name] = (reference, built(reference))
        except (OSError, ValueError, KeyError, subprocess.CalledProcessError) as err:
            problems.append(f"{reference}: {getattr(err, 'stderr', '') or err}".strip())
    late += old_images(ages, now)
    for image in names:
        for channel in KERNEL_DAYS:
            try:
                late += old_kernels((folder / f"{image}.{channel}.kernels").read_text(), image, channel, now)
            except (OSError, ValueError) as err:
                problems.append(f"kernel of {image}:{channel}: {err}")
    return late, problems


def self_test():
    now = 1_800_000_000

    def kernels(ours, *others):
        return "\n".join([ours] + [f"{version} {now - days * DAY - 60}" for version, days in others]) + "\n"

    found = references('ARG BASE_IMAGE="ghcr.io/a/base:45"\nARG COMMON_IMAGE="ghcr.io/b/c:latest@sha256:00"\n'
                       'ARG BREW_IMAGE="ghcr.io/a/brew:latest@sha256:00"\n')
    assert found == {"BASE_IMAGE": "ghcr.io/a/base:45", "COMMON_IMAGE": "ghcr.io/b/c:latest",
                     "BREW_IMAGE": "ghcr.io/a/brew:latest"}, found
    try:
        references('ARG BASE_IMAGE="ghcr.io/a/base:45"\n')
        raise AssertionError("an image missing from the Containerfile went unseen")
    except ValueError:
        pass
    assert set(references(CONTAINERFILE.read_text())) == set(IMAGES)

    ages = {"BASE_IMAGE": ("base:45", now - 4 * DAY - 60), "BREW_IMAGE": ("brew:latest", now - 9 * DAY)}
    assert old_images(ages, now) == []
    ages["BASE_IMAGE"] = ("base:45", now - 5 * DAY - 60)
    [late] = old_images(ages, now)
    assert late[0] == "`base:45`" and late[2:] == (5, 4), late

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
