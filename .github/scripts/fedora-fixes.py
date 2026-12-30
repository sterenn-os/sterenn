#!/usr/bin/env python3
"""The security fixes that the stable and testing images lack.

Reads what dnf lists inside each image (`dnf5 advisory list --security
--json`), completed by crate-fixes.py with the crates of our programs. Fedora's
fix needs a person when stable has lacked it for LATE_DAYS, when it is critical
or important and testing already has it, or when testing has lacked it for more
than TESTING_DAYS. No daily build brings a crate's: it needs one at
once. With --issue, the issue TITLE lists those fixes: edited in place, a
comment only for the ones it did not name yet, closed once none is left. An
image that could not be read is reported as such, never as up to date: the
issue then stays as it is. What to do: docs/maintaining.md.

Usage: fedora-fixes.py RESULTS --images NAME... [--issue] [--now EPOCH]
       fedora-fixes.py --self-test
RESULTS holds, for each image and channel (stable, testing), NAME.CHANNEL.json
(dnf's list) and NAME.CHANNEL.version, or NAME.CHANNEL.error with the reason
it could not be read, and crates.error when the crates could not be checked.
--issue needs GH_TOKEN and GITHUB_REPOSITORY.
Exit status: 1 when an image or the crates could not be read.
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

TITLE = "Security fixes waiting for stable"
CHANNELS = ("stable", "testing")
# The weekly promotion brings a fix to stable 4 to 11 days after Fedora
# ships it (SECURITY.md), the daily build to testing within a day or two
STABLE_DAYS = 15
TESTING_DAYS = 3
# That promotion missed it: a few days are left to promote by hand
LATE_DAYS = 12
# From here on, a build that enters testing may miss the last weekly
# promotion before STABLE_DAYS
PROMOTE_DAYS = STABLE_DAYS - 7
# A severity nobody gave counts as a high one until someone reads the flaw
URGENT = {"critical", "important", "unknown"}
NAMED = re.compile(r"<!-- named: ([A-Za-z0-9, -]*) -->")
DAY = 86400


def package_name(nevra):
    """kernel-core-0:6.17.5-300.fc45.x86_64 -> kernel-core"""
    return nevra.rsplit("-", 2)[0]


def epoch(value, now):
    """dnf's build time: UNIX time, or a date and time in UTC"""
    try:
        return int(value)
    except (TypeError, ValueError):
        try:
            return calendar.timegm(time.strptime(str(value)[:19], "%Y-%m-%d %H:%M:%S"))
        except ValueError:
            return now


def read_results(folder, images):
    """The advisories each image lacks, its version and the images that
    could not be read: ({(image, channel): [entries]}, {(image, channel):
    version}, [problems])."""
    lists, versions, problems = {}, {}, []
    for image in images:
        for channel in CHANNELS:
            error = folder / f"{image}.{channel}.error"
            if error.exists():
                problems.append(f"{image}:{channel}: {error.read_text().strip() or 'unknown error'}")
                continue
            try:
                entries = json.loads((folder / f"{image}.{channel}.json").read_text())
                if not isinstance(entries, list):
                    raise ValueError("not a list")
                versions[(image, channel)] = (folder / f"{image}.{channel}.version").read_text().strip()
            except (OSError, ValueError) as err:
                problems.append(f"{image}:{channel}: unreadable result ({err})")
                continue
            lists[(image, channel)] = [e for e in entries if e.get("type", "security") == "security"]
    crates = folder / "crates.error"
    if crates.exists():
        problems.append(f"the crates of our programs: {crates.read_text().strip()}")
    return lists, versions, problems


def advisories(lists, now):
    """One entry per advisory: its severity, age, packages and where it is
    missing, with the reasons it needs a person (none: the next promotions
    bring it)."""
    found = {}
    for (image, channel), entries in lists.items():
        for entry in entries:
            adv = found.setdefault(entry["name"], {
                "name": entry["name"],
                "severity": (entry.get("severity") or "None").capitalize(),
                "since": epoch(entry.get("buildtime"), now),
                "ours": entry.get("ours", False),
                "fixed": False,
                "packages": set(),
                "missing": set(),
            })
            if adv["ours"]:
                # Two versions of a crate: the one whose fix came out first
                adv["since"] = min(adv["since"], epoch(entry.get("buildtime"), now))
                adv["fixed"] |= entry["fixed"]
            adv["packages"].add(package_name(entry["nevra"]))
            adv["missing"].add((image, channel))
    for adv in found.values():
        days = (now - adv["since"]) // DAY
        due = "stable needs it by " + time.strftime("%Y-%m-%d", time.gmtime(adv["since"] + STABLE_DAYS * DAY))
        if days > STABLE_DAYS:
            due = f"stable lacks it for {days} days"
        stable = any(channel == "stable" for _, channel in adv["missing"])
        testing = any(channel == "testing" for _, channel in adv["missing"])
        adv["why"] = []
        if adv["ours"]:
            if testing and not adv["fixed"]:
                adv["why"].append("no fixed version yet: accept it by name, or do without the crate")
            elif testing:
                adv["why"].append(f"update the crate: {due}")
            elif adv["severity"].lower() in URGENT or days >= PROMOTE_DAYS:
                adv["why"].append(f"testing has it: promote sooner, {due}")
            continue
        if stable and not testing and (adv["severity"].lower() in URGENT or days >= LATE_DAYS):
            adv["why"].append(f"testing has it: promote sooner, {due}")
        elif stable and days >= LATE_DAYS:
            adv["why"].append(due)
        if testing and days > TESTING_DAYS:
            adv["why"].append(f"testing lacks it for {days} days")
    return sorted(found.values(), key=lambda a: (not a["why"], a["since"], a["name"]))


def page(name):
    if name.startswith("RUSTSEC-"):
        return f"https://rustsec.org/advisories/{name}.html"
    if name.startswith("GHSA-"):
        return f"https://github.com/advisories/{name}"
    if name.startswith("MAL-"):
        return f"https://osv.dev/vulnerability/{name}"
    return f"https://bodhi.fedoraproject.org/updates/{name}"


def row(adv, images):
    link = f"[{adv['name']}]({page(adv['name'])})"
    where = []
    for channel in CHANNELS:
        missing = [image for image in images if (image, channel) in adv["missing"]]
        if missing:
            where.append(f"{channel} ({', '.join(missing)})" if len(missing) < len(images) else channel)
    when = time.strftime("%Y-%m-%d", time.gmtime(adv["since"]))
    return (f"| {link} | {adv['severity']} | {', '.join(sorted(adv['packages']))} | {when} "
            f"| {', '.join(where)} | {'; '.join(adv['why']) or 'next promotions'} |")


HEAD = ("| Advisory | Severity | Packages | Out since | Missing from | Why |\n"
        "| --- | --- | --- | --- | --- | --- |")


def table(advs, images):
    return "\n".join([HEAD] + [row(adv, images) for adv in advs])


def report(advs, lists, versions, problems, images):
    lines = ["## Security fixes", "", "| Image | stable | testing |", "| --- | --- | --- |"]
    for image in images:
        cells = []
        for channel in CHANNELS:
            if (image, channel) in lists:
                count = len({e["name"] for e in lists[(image, channel)]})
                cells.append(f"{versions[(image, channel)]}: {count} missing")
            else:
                cells.append("**could not be read**")
        lines.append(f"| {image} | {cells[0]} | {cells[1]} |")
    lines.append("")
    for problem in problems:
        lines.append(f"- Could not check {problem}")
    if problems:
        lines += ["", "Nothing is known about those: they are not up to date until a run reads them.", ""]
    urgent = [a for a in advs if a["why"]]
    rest = [a for a in advs if not a["why"]]
    if urgent:
        lines += [f"### Fixes that need a person ({len(urgent)})", "", table(urgent, images), ""]
    else:
        lines += ["No fix needs a person.", ""]
    if rest:
        lines += ["<details><summary>Brought by the next promotions "
                  f"({len(rest)})</summary>", "", table(rest, images), "", "</details>", ""]
    return "\n".join(lines)


def checked(versions, images):
    """sterenn: stable 45.20261220, testing 45.20261222. Sterenn-nvidia: ..."""
    return "; ".join(f"{image}: " + ", ".join(f"{channel} {versions[(image, channel)]}" for channel in CHANNELS)
                     for image in images)


def issue_body(urgent, images, named, run_url, versions):
    return "\n".join([
        "Known flaws that the published images still have, in Fedora's packages or in the "
        "crates of our programs (both editions are checked every day). What to do: "
        "docs/maintaining.md, \"A security fix sooner\" and \"A vulnerable crate\". This "
        "issue closes once none is left.",
        "",
        table(urgent, images),
        "",
        f"Last checked: {checked(versions, images)} ({run_url})",
        f"<!-- named: {', '.join(sorted(named))} -->",
    ])


def plan_issue(issue, urgent, images, run_url, versions):
    """What to do with the issue, given the open one (None, or its number
    and body): a list of (action, number, text)."""
    names = {a["name"] for a in urgent}
    if not urgent:
        return [("close", issue["number"], f"No fix needs a person any more: {run_url}")] if issue else []
    if not issue:
        return [("create", None, issue_body(urgent, images, names, run_url, versions))]
    match = NAMED.search(issue["body"] or "")
    named = {n.strip() for n in match.group(1).split(",") if n.strip()} if match else set()
    actions = [("edit", issue["number"], issue_body(urgent, images, named | names, run_url, versions))]
    new = [a for a in urgent if a["name"] not in named]
    if new:
        actions.append(("comment", issue["number"], "New:\n\n" + table(new, images)))
    return actions


def gh(*args):
    return subprocess.run(["gh", *args], check=True, capture_output=True, text=True).stdout


def issues(*args):
    script = Path(__file__).parent.parent / "actions/failure-issue/issue.sh"
    return subprocess.run([script, *args], check=True, capture_output=True, text=True).stdout.strip()


def update_issue(urgent, images, versions):
    repo = os.environ["GITHUB_REPOSITORY"]
    run_url = (f"{os.environ.get('GITHUB_SERVER_URL', 'https://github.com')}/{repo}"
               f"/actions/runs/{os.environ.get('GITHUB_RUN_ID', '')}")
    number = issues("number", TITLE)
    issue = {"number": int(number), "body": issues("body", TITLE)} if number else None
    for action, number, text in plan_issue(issue, urgent, images, run_url, versions):
        with tempfile.NamedTemporaryFile("w", suffix=".md") as body:
            body.write(text)
            body.flush()
            if action == "create":
                print(issues("open", TITLE, body.name))
            elif action == "edit":
                gh("issue", "edit", str(number), "--repo", repo, "--body-file", body.name)
            elif action == "comment":
                gh("issue", "comment", str(number), "--repo", repo, "--body-file", body.name)
            else:
                gh("issue", "close", str(number), "--repo", repo, "--comment", text)
        print(f"Issue: {action} {number or ''}".strip())


def self_test():
    now = 1_800_000_000
    images = ["sterenn", "sterenn-nvidia"]

    def entry(name, severity, days, nevra):
        return {"name": name, "type": "security", "severity": severity,
                "nevra": nevra, "buildtime": now - days * DAY - 60}

    important = entry("FEDORA-2027-a", "Important", 2, "openssl-libs-1:3.5.4-1.fc45.x86_64")
    moderate = entry("FEDORA-2027-b", "Moderate", 5, "glib2-2.86.1-1.fc45.x86_64")
    old = entry("FEDORA-2027-c", "Low", 16, "libtiff-4.7.1-1.fc45.x86_64")
    lagging = entry("FEDORA-2027-d", "Moderate", 4, "kernel-core-0:6.17.5-300.fc45.x86_64")
    nvidia = entry("FEDORA-2027-e", "Critical", 1, "egl-wayland-1.1.20-1.fc45.x86_64")
    with tempfile.TemporaryDirectory() as tmp:
        folder = Path(tmp)
        data = {
            ("sterenn", "stable"): [important, moderate, old, lagging],
            ("sterenn", "testing"): [lagging],
            ("sterenn-nvidia", "stable"): [important, moderate, old, lagging, nvidia],
            ("sterenn-nvidia", "testing"): [lagging, nvidia],
        }
        for (image, channel), entries in data.items():
            (folder / f"{image}.{channel}.json").write_text(json.dumps(entries))
            (folder / f"{image}.{channel}.version").write_text("45.20270101")
        lists, versions, problems = read_results(folder, images)
        assert not problems, problems
        advs = {a["name"]: a for a in advisories(lists, now)}
        assert advs["FEDORA-2027-a"]["why"] == ["testing has it: promote sooner, stable needs it by 2027-01-28"], advs["FEDORA-2027-a"]
        assert advs["FEDORA-2027-b"]["why"] == [], advs["FEDORA-2027-b"]
        assert advs["FEDORA-2027-c"]["why"] == ["testing has it: promote sooner, stable lacks it for 16 days"], advs["FEDORA-2027-c"]
        assert advs["FEDORA-2027-d"]["why"] == ["testing lacks it for 4 days"], advs["FEDORA-2027-d"]
        # Critical, but testing does not have it yet: nothing to promote
        assert advs["FEDORA-2027-e"]["why"] == [], advs["FEDORA-2027-e"]
        assert advs["FEDORA-2027-d"]["packages"] == {"kernel-core"}
        assert epoch("2027-01-15 07:00:00", now) == now - 3600 and epoch(None, now) == now
        ordered = advisories(lists, now)
        urgent = [a for a in ordered if a["why"]]
        assert [a["name"] for a in urgent] == ["FEDORA-2027-c", "FEDORA-2027-d", "FEDORA-2027-a"], urgent
        text = report(ordered, lists, versions, problems, images)
        assert "| sterenn-nvidia | 45.20270101: 5 missing | 45.20270101: 2 missing |" in text, text
        assert "Fixes that need a person (3)" in text and "Brought by the next promotions (2)" in text, text
        assert "| stable (sterenn-nvidia), testing (sterenn-nvidia) |" in row(advs["FEDORA-2027-e"], images)
        assert "| stable, testing | testing lacks it for 4 days |" in row(advs["FEDORA-2027-d"], images)

        # The weekly promotion missed it: named before stable has lacked it too long
        def late(days, *channels):
            fix = entry("FEDORA-2027-f", "Moderate", days, "kernel-core-0:6.17.6-300.fc45.x86_64")
            [adv] = advisories({("sterenn", channel): [fix] for channel in channels}, now)
            return adv["why"]
        assert late(LATE_DAYS - 1, "stable") == [], late(LATE_DAYS - 1, "stable")
        assert late(12, "stable") == ["testing has it: promote sooner, stable needs it by 2027-01-18"], late(12, "stable")
        assert late(12, "stable", "testing") == ["stable needs it by 2027-01-18", "testing lacks it for 12 days"]
        assert late(16, "stable", "testing") == ["stable lacks it for 16 days", "testing lacks it for 16 days"]

        # A crate of our programs: from the first day, with the day it is due
        def crate(days, severity, *channels, more=()):
            fix = {**entry("RUSTSEC-2027-0001", severity, days, "inflate-1.4.1-crate"), "ours": True, "fixed": True}
            [adv] = advisories({("sterenn", channel): [fix, *more] for channel in channels}, now)
            return adv
        assert crate(0, "Low", "stable", "testing")["why"] == ["update the crate: stable needs it by 2027-01-30"]
        assert crate(1, "Important", "stable")["why"] == ["testing has it: promote sooner, stable needs it by 2027-01-29"]
        assert crate(1, "Unknown", "stable")["why"] and crate(PROMOTE_DAYS, "Low", "stable")["why"]
        assert not crate(PROMOTE_DAYS - 1, "Low", "stable")["why"]
        earlier = {**entry("RUSTSEC-2027-0001", "Low", 5, "inflate-2.0.0-crate"), "ours": True, "fixed": True}
        assert crate(0, "Low", "testing", more=[earlier])["why"] == ["update the crate: stable needs it by 2027-01-25"]
        [none] = advisories({("sterenn", "testing"): [{**earlier, "fixed": False}]}, now)
        assert none["why"] == ["no fixed version yet: accept it by name, or do without the crate"], none
        assert "[RUSTSEC-2027-0001](https://rustsec.org/advisories/RUSTSEC-2027-0001.html) | Low | inflate |" in row(
            crate(0, "Low", "stable"), images)

        # The issue: opened, then edited with a comment only for new fixes,
        # then closed
        run = "https://github.com/o/r/actions/runs/1"
        [(action, _, body)] = plan_issue(None, urgent[:2], images, run, versions)
        assert action == "create" and "<!-- named: FEDORA-2027-c, FEDORA-2027-d -->" in body, body
        assert "Last checked: sterenn: stable 45.20270101, testing 45.20270101; sterenn-nvidia:" in body, body
        actions = plan_issue({"number": 7, "body": body}, urgent, images, run, versions)
        assert [a[0] for a in actions] == ["edit", "comment"], actions
        assert "FEDORA-2027-a" in actions[1][2] and "FEDORA-2027-c" not in actions[1][2], actions[1][2]
        assert "<!-- named: FEDORA-2027-a, FEDORA-2027-c, FEDORA-2027-d -->" in actions[0][2], actions[0][2]
        again = plan_issue({"number": 7, "body": actions[0][2]}, urgent[1:], images, run, versions)
        assert [a[0] for a in again] == ["edit"], again
        assert plan_issue({"number": 7, "body": body}, [], images, run, versions)[0][0] == "close"
        assert plan_issue(None, [], images, run, versions) == []

        # An image that could not be read is never up to date
        (folder / "sterenn.testing.json").unlink()
        (folder / "sterenn-nvidia.stable.error").write_text("pull failed")
        lists, versions, problems = read_results(folder, images)
        assert len(problems) == 2 and "pull failed" in problems[1], problems
        text = report(advisories(lists, now), lists, versions, problems, images)
        assert "**could not be read**" in text and "not up to date" in text, text
        (folder / "crates.error").write_text("no answer")
        problems = read_results(folder, images)[2]
        assert problems[2:] == ["the crates of our programs: no answer"], problems
    print("fedora-fixes.py: self-test passed")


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
    lists, versions, problems = read_results(args.results, args.images)
    advs = advisories(lists, now)
    print(report(advs, lists, versions, problems, args.images))
    if problems:
        return 1
    if args.issue:
        update_issue([a for a in advs if a["why"]], args.images, versions)
    return 0


if __name__ == "__main__":
    sys.exit(main())
