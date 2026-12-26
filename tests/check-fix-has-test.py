#!/usr/bin/env python3
"""A pull request that fixes something changes a test too, one that would have
seen the defect. A "Fix:" line of its Release note (docs/maintaining.md) tells
that it does. When no test can see it, its Tests section says why, on a line
"No test: ...".

Usage: check-fix-has-test.py <files>
         files: one JSON object per line, filename, status and patch, as
         GitHub's list of a pull request's files gives them. The description
         comes from the event (GITHUB_EVENT_PATH).
       check-fix-has-test.py --self-test
"""
import json
import os
import re
import sys

TEST_FILES = re.compile(r"^tests/|(?:^|/)99-tests\.sh$|_(?:tests?|check)\.rs$|-test\.(?:sh|py)$")
# Among the added lines, a test written beside the code it tests, or more in one
ADDED_TEST = re.compile(r"^\+\s*(?:#\[test\]|assert(?:_eq|_ne)?!\()", re.MULTILINE)
COMMENT = re.compile(r"<!--.*?-->", re.DOTALL)


def section(body, name):
    found = re.search(rf"^## {name}[ \t]*$(.*?)(?=^## |\Z)", COMMENT.sub("", body), re.DOTALL | re.MULTILINE)
    return found[1] if found else ""


def fixes(body):
    return re.findall(r"^\s*[-*] Fix: *(.+)$", section(body, "Release note"), re.MULTILINE)


def reason(body):
    found = re.search(r"^\s*(?:[-*] )?No test: *(\S.{9,})$", section(body, "Tests"), re.MULTILINE)
    return found[1].strip() if found else ""


def has_test(files):
    return any(file["status"] != "removed"
               and (TEST_FILES.search(file["filename"]) or ADDED_TEST.search(file.get("patch") or ""))
               for file in files)


def self_test():
    body = "## Changes\n\n- One\n\n## Tests\n\n- cargo test\n{}\n## Release note\n\n- Fix: Tour: It opens\n"
    code = {"filename": "build_files/first_steps/src/tour.rs", "status": "modified", "patch": "+let a = 1;"}
    assert fixes(body) == ["Tour: It opens"]
    assert fixes("## Release note\n\n- Added: Tour: A page\n") == []
    assert fixes("## Release note\n\n<!-- - Fix: an example -->\nnone\n") == []
    assert reason(body.format("- No test: only a real printer shows it")) == "only a real printer shows it"
    assert reason(body.format("- No test: no")) == "" and reason(body.format("")) == ""
    assert not has_test([code])
    assert not has_test([{**code, "filename": "tests/old.sh", "status": "removed"}])
    assert has_test([code, {**code, "filename": "tests/vm-lib.sh"}])
    assert has_test([{**code, "filename": "build_files/first_steps/src/tour_tests.rs"}])
    assert has_test([{**code, "patch": "+    #[test]\n+    fn opens() {}"}])
    assert has_test([{**code, "patch": "+        assert_eq!(name(), \"a\");"}])
    # GitHub leaves the patch out of a long file
    assert not has_test([{"filename": "a.rs", "status": "modified"}])
    print("check-fix-has-test.py: self-test OK")


def main():
    if sys.argv[1:] == ["--self-test"]:
        self_test()
        return
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    with open(os.environ["GITHUB_EVENT_PATH"], encoding="utf-8") as event:
        body = (json.load(event)["pull_request"]["body"] or "").replace("\r\n", "\n")
    with open(sys.argv[1], encoding="utf-8") as listed:
        files = [json.loads(line) for line in listed if line.strip()]
    fixed = fixes(body)
    if not fixed:
        print("No fix in the Release note")
    elif has_test(files):
        print(f"{len(fixed)} fixes, and a test changes with them")
    elif why := reason(body):
        print(f"::notice title=Fix without a test::{why}")
    else:
        sys.exit("::error title=Fix without a test::This pull request fixes something and changes no test "
                 "(tests/, *_tests.rs, #[test]). Add one that sees the defect without the fix, or say in the "
                 "Tests section why there is none, on a line \"No test: ...\"")


if __name__ == "__main__":
    main()
