#!/usr/bin/env python3
"""A pull request that fixes something changes a test too, one that would have
seen the defect. A "Fix:" line of its Release note (docs/maintaining.md) tells
that it does. With several of them, its Tests section has one line for each:
"Test: ..." with a file or a function of a test that changes, between `. When
no test can see a fix, its line says why: "No test: ...".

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

# (the lists that tests read, as words or packages, are no tests. An input that
# made a program stop is one, and so are a search and a right lost for good)
TEST_FILES = re.compile(r"^tests/(?:.+\.(?:sh|py|js|rs)|fuzz/seeds/.+|system/rights\.toml|site-search\.json)$|(?:^|/)99-tests\.sh$|_(?:tests?|check)\.rs$|-test\.(?:sh|py)$")
# Among the added lines, a test written beside the code it tests, or more in one
ADDED_TEST = re.compile(r"^\+\s*(?:#\[test\]|assert(?:_eq|_ne)?!\()", re.MULTILINE)
COMMENT = re.compile(r"<!--.*?-->", re.DOTALL)


def section(body, name):
    found = re.search(rf"^## {name}[ \t]*$(.*?)(?=^## |\Z)", COMMENT.sub("", body), re.DOTALL | re.MULTILINE)
    return found[1] if found else ""


def fixes(body):
    return re.findall(r"^\s*[-*] Fix: *(.+)$", section(body, "Release note"), re.MULTILINE)


def lines(body, start):
    return re.findall(rf"^\s*(?:[-*] )?{start}: *(\S.*)$", section(body, "Tests"), re.MULTILINE)


def reasons(body):
    return [why.strip() for why in lines(body, "No test") if len(why.strip()) > 9]


def tests_of(files):
    return [file for file in files if file["status"] != "removed"
            and (TEST_FILES.search(file["filename"]) or ADDED_TEST.search(file.get("patch") or ""))]


def touched(patch):
    """Each part of a patch up to its last added line, without the lines
    removed: what is new, and the function that it is in"""
    held = "\n".join(line for line in patch.split("\n") if not line.startswith("-"))
    parts = re.split(r"^(?=@@ )", held, flags=re.MULTILINE)
    return "\n".join(found[0] for part in parts if (found := re.match(r"(?:.*\n)*\+.*", part)))


def named(line, tests):
    """Whether a "Test:" line names one of these files, or a function there
    that is new or gains a line"""
    names = filter(None, (name.removesuffix("()").split("::")[-1] for name in re.findall(r"`([^`\s]+)`", line)))
    return any(
        re.search(rf"(?:^|/){re.escape(name)}$", file["filename"])
        or re.search(rf"(?<![\w-]){re.escape(name)}(?![\w-])", touched(file.get("patch") or ""))
        for name in names for file in tests)


def missing(body, files):
    """What the pull request lacks, nothing when each fix has its test"""
    count, tests, whys = len(fixes(body)), tests_of(files), reasons(body)
    if not count or count == 1 and (tests or whys):
        return ""
    if count == 1:
        return "This pull request fixes something and changes no test (tests/, *_tests.rs, #[test]). Add one that sees " \
               "the defect without the fix, or say in the Tests section why there is none, on a line \"No test: ...\""
    unknown = [line for line in lines(body, "Test") if not named(line, tests)]
    if unknown:
        return f"No test that this pull request changes is named in \"Test: {unknown[0]}\": give its file or its function, between `"
    if (given := len(lines(body, "Test")) + len(whys)) < count:
        return f"{count} fixes and {given} lines about their tests: in the Tests section, each fix has a line \"Test: ...\" with " \
               "a file or a function of a test that sees the defect without it, between `, or a line \"No test: ...\" with the reason"
    return ""


def self_test():
    body = "## Changes\n\n- One\n\n## Tests\n\n- cargo test\n{}\n## Release note\n\n- Fix: Tour: It opens\n"
    code = {"filename": "build_files/first_steps/src/tour.rs", "status": "modified", "patch": "+let a = 1;"}
    assert fixes(body) == ["Tour: It opens"]
    assert fixes("## Release note\n\n- Added: Tour: A page\n") == []
    assert fixes("## Release note\n\n<!-- - Fix: an example -->\nnone\n") == []
    assert reasons(body.format("- No test: only a real printer shows it")) == ["only a real printer shows it"]
    assert reasons(body.format("- No test: no")) == [] and reasons(body.format("")) == []
    assert not tests_of([code])
    assert not tests_of([{**code, "filename": "tests/old.sh", "status": "removed"}])
    assert not tests_of([{**code, "filename": "tests/spelling/en.txt"}, {**code, "filename": "tests/system/network.toml"}])
    for name in ("tests/vm-lib.sh", "tests/fuzz/seeds/answers/long", "tests/system/rights.toml", "tests/site-search.json"):
        assert tests_of([code, {**code, "filename": name}])
    assert tests_of([{**code, "filename": "build_files/first_steps/src/tour_tests.rs"}])
    assert tests_of([{**code, "patch": "+    #[test]\n+    fn opens() {}"}])
    assert tests_of([{**code, "patch": "+        assert_eq!(name(), \"a\");"}])
    # GitHub leaves the patch out of a long file
    assert not tests_of([{"filename": "a.rs", "status": "modified"}])

    files = [code, {"filename": "tests/vm-lib.sh", "status": "modified"},
             {**code, "filename": "src/sky_tests.rs", "patch": "+    fn stars_show() {\n fn old() {}\n"
              "@@ -9,2 +9,3 @@ fn moon_shows() {\n-    gone();\n+    assert!(moon());\n fn last() {\n@@ -20 +21 @@ fn other() {\n-    a();"}]
    assert "changes no test" in missing(body, [code]) and not missing(body, files)
    assert not missing(body.format("- No test: only a real printer shows it"), [code])
    three = body + "- Fix: Sky: The stars show\n- Fix: Backup: It ends\n"
    for tests, wanted in (
            ("", "3 fixes and 0 lines"),
            ("- Test: `vm-lib.sh`, a second start\n- Test: `stars_show`\n", "3 fixes and 2 lines"),
            ("- Test: `vm-lib.sh`\n- Test: `stars_show`\n- No test: only a real printer shows it\n", ""),
            ("- Test: `tests/vm-lib.sh`\n- Test: `sky_tests.rs`\n- Test: `lib.sh`\n", "`lib.sh`"),
            ("- Test: `vm-lib.sh`\n- Test: `sky_tests::stars_show`\n- Test: `moon_shows()`\n", ""),
            *((f"- Test: `{name}`\n", f"`{name}`") for name in ("old", "stars", "gone", "last", "other", "()", "sky_tests::")),
            ("- Test: vm-lib.sh\n", "vm-lib.sh"), ("- Test: `tour.rs`\n", "`tour.rs`")):
        said = missing(three.format(tests), files)
        assert wanted in said and bool(wanted) == bool(said), (tests, said)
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
    if not fixes(body):
        print("No fix in the Release note")
        return
    if fault := missing(body, files):
        sys.exit(f"::error title=Fix without a test::{fault}")
    for why in reasons(body):
        print(f"::notice title=Fix without a test::{why}")
    print(f"Fixes in the Release note: {len(fixes(body))}, each with its test or the reason why it has none")


if __name__ == "__main__":
    main()
