#!/usr/bin/env python3
"""Every commit of a pull request carries a "Signed-off-by:" line, the
Developer Certificate of Origin (CONTRIBUTING.md, Sign your work): from the
commit's author, or from the person who opened the pull request. Merge
commits are left out: they bring commits that are checked on their own.

Usage: check-sign-off.py BASE..HEAD [PULL_REQUEST_AUTHOR]
       check-sign-off.py --self-test
"""

import re
import subprocess
import sys

SIGN_OFF = re.compile(r"^(?P<name>[^<>]*\S)\s*<(?P<email>[^<>\s]+@[^<>\s]+)>$")
DCO = "https://developercertificate.org/"


def signers(trailers):
    """The email addresses of the well-formed "Signed-off-by:" values."""
    found = []
    for value in trailers:
        match = SIGN_OFF.match(value.strip())
        if match:
            found.append(match["email"].lower())
    return found


def accepted(email, author_email, pr_author):
    """A sign-off by the commit's author, or by the pull request's author
    with their GitHub noreply address."""
    if email == author_email.lower():
        return True
    if not pr_author:
        return False
    login = re.escape(pr_author.lower())
    return re.fullmatch(rf"(\d+\+)?{login}@users\.noreply\.github\.com", email) is not None


def problems(commits, pr_author):
    """The commits without an accepted sign-off: [(sha, why)]."""
    found = []
    for sha, author_email, trailers in commits:
        emails = signers(trailers)
        if not emails:
            found.append((sha, "no Signed-off-by line"))
        elif not any(accepted(e, author_email, pr_author) for e in emails):
            found.append((sha, "signed off by neither its author nor the pull request's author"))
    return found


def read_commits(commit_range):
    """(sha, author's email, Signed-off-by values) of each non-merge commit."""
    log = subprocess.run(
        ["git", "log", "-z", "--no-merges",
         "--format=%H%x1f%ae%x1f%(trailers:key=Signed-off-by,valueonly,separator=%x1e)",
         commit_range],
        check=True, capture_output=True, text=True).stdout
    commits = []
    for record in log.split("\0"):
        if record.strip():
            sha, email, trailers = record.strip("\n").split("\x1f")
            commits.append((sha, email, [t for t in trailers.split("\x1e") if t.strip()]))
    return commits


def self_test():
    njal = "311764334+Njal57@users.noreply.github.com"
    commits = [
        ("a1", "dev@example.org", ["Dev <dev@example.org>"]),
        ("a2", "noreply@anthropic.com", [f"Njal57 <{njal}>"]),
        ("a3", "dev@example.org", []),
        ("a4", "dev@example.org", ["Someone <someone@example.org>"]),
        ("a5", "dev@example.org", ["dev@example.org"]),
        ("a6", "41898282+github-actions[bot]@users.noreply.github.com",
         ["github-actions[bot] <41898282+github-actions[bot]@users.noreply.github.com>"]),
        ("a7", "dev@example.org", ["Njal <1+Njal57x@users.noreply.github.com>"]),
        ("a8", "Dev@Example.org", ["Dev <dev@example.org>", "Other <other@example.org>"]),
    ]
    got = [sha for sha, _ in problems(commits, "Njal57")]
    if got != ["a3", "a4", "a5", "a7"]:
        sys.exit(f"check-sign-off.py --self-test: expected a3 a4 a5 a7, got {got}")
    if [sha for sha, _ in problems(commits[1:2], "")] != ["a2"]:
        sys.exit("check-sign-off.py --self-test: without a pull request author, only the commit's")
    print("check-sign-off.py: sign-off rules OK")


def main():
    if sys.argv[1:] == ["--self-test"]:
        self_test()
        return
    if len(sys.argv) not in (2, 3):
        sys.exit(__doc__)
    pr_author = sys.argv[2] if len(sys.argv) == 3 else ""
    commits = read_commits(sys.argv[1])
    found = problems(commits, pr_author)
    for sha, why in found:
        print(f"::error::Commit {sha[:12]}: {why}")
    if found:
        sys.exit(f"{len(found)} of {len(commits)} commits not signed off. Sign each commit "
                 f"with `git commit -s` (the Developer Certificate of Origin, {DCO}), then "
                 "`git rebase --signoff origin/main` to add the line to the commits already made.")
    print(f"Every commit signed off ({len(commits)})")


if __name__ == "__main__":
    main()
