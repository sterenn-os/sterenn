#!/usr/bin/env python3
"""The share of small faults, put one at a time in the Shell scripts that run
as root, that their tests notice (they fail, or never end), against a floor of
90% for each script. The floor leaves room for the few that change nothing.
tests/mutants.py does the same for the programs in Rust.

Each fault runs in its own copy, never as root: the tests replace what
changes the system with stubs, a faulty script could get past them.

The scripts and their tests are in tests/shell-mutants.toml. See --help.
"""
import argparse
import collections
import concurrent.futures
import contextlib
import os
import re
import signal
import subprocess
import sys
import tempfile
import threading
import time
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
IMAGE = ROOT / "system_files"
CONFIG = ROOT / "tests/shell-mutants.toml"
FLOOR = 90.0

# What a fault puts in place of what, in the shell's code
SWAPS = [
    (r" == ", " != "), (r" != ", " == "),
    (r" -eq ", " -ne "), (r" -ne ", " -eq "),
    (r" -(?:lt|le) ", " -gt "), (r" -(?:gt|ge) ", " -lt "),
    (r"(?<=\[\[ )-n ", "-z "), (r"(?<=\[\[ )-z ", "-n "),
    (r"(?<=\[\[ )(?=-[bdefrwx] )", "! "), (r"(?<=[ (])! (?=[^=])", ""),
    # (after "|| true", "&& true" changes nothing: bash goes on in both)
    (r" && ", " || "), (r" \|\| (?!(?:true|:)(?:\W|$))", " && "),
    (r"\btrue\b", "false"), (r"\bfalse\b", "true"), (r"(?<=\|\| ):(?=\W|$)", "false"),
    (r"\b(exit|return) [1-9]\d*\b", r"\1 0"), (r"\b(exit|return) 0\b", r"\1 1"),
    (r"\bcontinue\b", "break"), (r"\bbreak\b", "continue"),
]
# In (( )), and in the programs given to jq and awk
MATHS = [(r" (?:<|<=) ", " > "), (r" (?:>|>=) ", " < "), (r" < ", " <= "), (r" > ", " >= "),
         (r" <= ", " < "), (r" >= ", " > ")]
PROGRAM = [(r" == ", " != "), (r" != ", " == "), (r" and ", " or "), (r" or ", " and "),
           (r" && ", " || "), (r" \|\| ", " && "), (r"\btrue\b", "false"), (r"\bfalse\b", "true"),
           (r"(?<=[ (])!(?=[^=])", ""), *MATHS]
# Lines that are no command of their own
KEYWORDS = re.compile(
    r"^(if|then|else|elif|fi|for|while|until|do|done|case|esac|function|\{|\}|\(|\)|;;|local|declare|readonly|set)\b|^[{}();]")
MESSAGE = re.compile(r"^(echo|printf)\b.*>&2$|^(warn|usage)\b")


def places(text):
    """For each character: c (code), p (a program for jq or awk), or . (words,
    comments, texts)"""
    kinds, stack, here, i = [], ["c"], [], 0
    word = ""
    while i < len(text):
        char, top = text[i], stack[-1]
        if top == "'":
            if char == "#" and text[i - 1] in " \n":
                end = min(text.find("\n", i), text.find("'", i))
                kinds += ["."] * (end - i)
                i = end
                continue
            if char == '"' and word:
                end = re.compile(r'"(?:[^"\\]|\\.)*"').match(text, i)
                kinds += ["."] * len(end[0])
                i = end.end()
                continue
            kinds.append("p" if word else ".")
            if char == "'":
                stack.pop()
        elif char == "\\" and i + 1 < len(text):
            kinds += [".", "."]
            i += 2
            continue
        elif top == '"' and char == '"':
            kinds.append(".")
            stack.pop()
        elif text.startswith("$(", i):
            kinds += ["c", "c"]
            stack.append("(")
            i += 2
            continue
        elif top == '"':
            kinds.append(".")
        elif char == "'" and top != '"':
            start = max(text.rfind(sep, 0, i) for sep in ("\n", "|", ";", "$("))
            while start > 0 and text[start] == "\n" and text[start - 1] == "\\":
                start = max(text.rfind(sep, 0, start - 1) for sep in ("\n", "|", ";", "$("))
            word = re.search(r"\b(jq|awk)\b", text[max(start, 0):i])
            kinds.append(".")
            stack.append("'")
        elif char == '"':
            kinds.append(".")
            stack.append('"')
        elif char == "#" and (i == 0 or text[i - 1] in " \t\n;"):
            end = text.find("\n", i)
            end = len(text) if end < 0 else end
            kinds += ["."] * (end - i)
            i = end
            continue
        elif char == "(":
            kinds.append("c")
            stack.append("(")
        elif char == ")" and top == "(":
            kinds.append("c")
            stack.pop()
        elif match := re.compile(r"<<-?'?\"?([A-Z]+)'?\"?").match(text, i):
            here.append(match[1])
            kinds += ["c"] * len(match[0])
            i += len(match[0])
            continue
        elif char == "\n" and here:
            end = re.compile(rf"^{here.pop(0)}$", re.M).search(text, i)
            kinds += ["."] * (end.end() - i)
            i = end.end()
            continue
        else:
            kinds.append("c")
        i += 1
    return "".join(kinds)


def statements(text, kinds):
    """The commands that stand on their own, one or more whole lines each"""
    start, position, items = None, 0, False
    for line in text.split("\n"):
        end, code = position + len(line), line.strip()
        # A list written on several lines holds no command
        items = code != ")" if items else bool(re.search(r"\b\w+=\($", code))
        if items:
            position = end + 1
            continue
        first = end - len(line.lstrip())
        if start is None and code and code[0] != "#":
            start = first
        # Not over inside quotes or a text, nor after a line that calls for more
        over = end >= len(text) or kinds[end] == "c"
        if start is not None and over and not re.search(r"(\\|&&|\|\||\|)$", code):
            yield start, end
            start = None
        position = end + 1


def path(name):
    """Where a script is, from the root of the image"""
    return name if "/" in name else f"usr/libexec/{name}"


def faults(name):
    """(start, end, new text, what changes) for each fault of a script"""
    text = (IMAGE / path(name)).read_text(encoding="utf-8")
    kinds = places(text)
    found = []
    for kind, swaps in (("c", SWAPS), ("p", PROGRAM)):
        for old, new in swaps:
            for match in re.finditer(old, text):
                at = match.start() + (match[0][:1] == " ")
                if at < len(kinds) and kinds[at] == kind:
                    found.append((match.start(), match.end(), match.expand(new)))
    for match in re.finditer(r"\(\((.*?)\)\)", text):
        if kinds[match.start()] == "c":
            for old, new in MATHS:
                for swap in re.compile(old).finditer(text, match.start(1), match.end(1)):
                    found.append((swap.start(), swap.end(), new))
    for start, end in statements(text, kinds):
        command = text[start:end]
        if not (KEYWORDS.search(command) or MESSAGE.search(command) or re.match(r"^\w+\(\) ?[({]", command)
                or command.endswith(("{", ";;", "then", "do")) or re.match(r"^[A-Z_]+=", command)
                or re.match(r"^[^ ]*\)( |$)", command) or command == ":"):
            found.append((start, end, ":"))
    result, seen = [], collections.Counter()
    for start, end, new in sorted(set(found)):
        first = text.rfind("\n", 0, start) + 1
        last = text.find("\n", start)
        line = text[first:last].strip()
        change = f"{text[start:end].strip() or '(nothing)'} -> {new.strip() or '(nothing)'}" if new != ":" else "taken out"
        seen[line, change] += 1
        order = f" ({seen[line, change]})" if seen[line, change] > 1 else ""
        result.append({"start": start, "end": end, "new": new, "line": line, "number": text.count("\n", 0, start) + 1,
                       "change": change + order})
    return text, result


def tree(folder, name, content):
    """The repository through links, with one script of its own"""
    place = folder
    source = ROOT
    script = IMAGE.relative_to(ROOT) / path(name)
    for part in script.parts:
        for entry in source.iterdir():
            if entry.name != part and entry.name != ".git":
                (place / entry.name).symlink_to(entry)
        place, source = place / part, source / part
        if part != script.name:
            place.mkdir()
    place.write_text(content, encoding="utf-8")
    place.chmod(0o755)


def stop(session):
    """Ends all that a test started. By session: `timeout` puts what it runs in
    a group of its own, and a faulty script left alone would go on without the
    stubs"""
    left = True
    while left:
        left = False
        for file in Path("/proc").glob("[0-9]*/stat"):
            # (gone in the meantime, or root since then: nothing to end)
            with contextlib.suppress(OSError):
                state, _, _, of = file.read_text(errors="replace").rpartition(")")[2].split()[:4]
                if int(of) == session and state not in "ZX":
                    os.kill(int(file.parent.name), signal.SIGKILL)
                    left = True
        time.sleep(0.01 if left else 0)


def notices(folder, test, limit):
    """Whether a test fails (its first failure ends it) or never ends"""
    process = subprocess.Popen(["bash", *test.split()], cwd=folder, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                               stderr=subprocess.PIPE, text=True, errors="replace", start_new_session=True,
                               env={**os.environ, "TMPDIR": str(folder)})
    timer = threading.Timer(limit, stop, [process.pid])
    timer.start()
    failed = False
    for line in process.stderr:
        if line.startswith("FAIL:"):
            failed = True
            break
    if failed:
        stop(process.pid)
    process.stderr.close()
    status = process.wait()
    timer.cancel()
    stop(process.pid)
    return failed or status != 0


def run(name, tests, limits, text, fault):
    content = text if fault is None else text[:fault["start"]] + fault["new"] + text[fault["end"]:]
    if subprocess.run(["bash", "-n"], input=content, text=True, capture_output=True, check=False).returncode:
        return None
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder:
        tree(Path(folder), name, content)
        return any(notices(Path(folder), test, limits.get(test, 300)) for test in tests)


def code_of(file):
    """A file without its lines of comments"""
    return re.sub(r"^\s*#.*", "", file.read_text(encoding="utf-8", errors="replace"), flags=re.M)


def sourced(script):
    """The files of the image whose code a script runs as its own (`source`)"""
    code = code_of(script)
    for word in re.findall(r"^\s*(?:source|\.) +\"?([^\s\"]+)", code, re.M):
        # (from a variable: the path it has unless a test gives another one)
        if name := re.fullmatch(r"\$\{?(\w+)\}?", word):
            value = re.search(rf"^{name[1]}=\"?(?:\$\{{{name[1]}:-)?(/[\w./-]+)", code, re.M)
            word = value[1] if value else word
        if not word.startswith("/"):
            sys.exit(f"{script.relative_to(IMAGE)}: tests/shell-mutants.py cannot tell which file `source {word}` reads")
        yield IMAGE / word.lstrip("/")


def root_scripts():
    """The Shell scripts of the image that the system starts as root: through
    pkexec, from a service or a device's rule, or at a start of the system. And
    the files these read as code"""
    started = set()
    for folder in ("polkit-1/actions", "dbus-1/system-services", "../lib/systemd/system", "../lib/udev/rules.d"):
        for file in (IMAGE / "usr/share" / folder).rglob("*"):
            if file.is_file():
                started |= {IMAGE / script for script in re.findall(r"/(usr/(?:libexec|bin)/[\w.-]+)", code_of(file))}
    for folder in ("lib/systemd/system-generators", "share/ublue-os/system-setup.hooks.d", "share/ublue-os/privileged-setup.hooks.d"):
        started |= set((IMAGE / "usr" / folder).glob("*"))
    scripts, left = set(), started
    while left:
        left = {script for script in left - scripts if script.is_file()
                and re.match(r"#!.*\b(ba)?sh\b", script.read_text(encoding="utf-8", errors="replace"))}
        scripts |= left
        left = {file for script in left for file in sourced(script)}
    return sorted(str(script.relative_to(IMAGE)) for script in scripts)


def check_scripts(config):
    """Exits with 1 when a script that runs as root is missing from the file"""
    listed, wrong = config["tests"], 0
    for script in root_scripts():
        if script not in map(path, listed):
            print(f"shell-mutants.toml: {script} runs as root: add it with its tests")
            wrong += 1
    for name, tests in listed.items():
        for file in (f"system_files/{path(name)}", *(test.split()[0] for test in tests)):
            if not (ROOT / file).is_file():
                print(f"shell-mutants.toml: {name}: no {file}")
                wrong += 1
    print(f"shell-mutants.toml: {len(listed)} scripts, {wrong} to look at")
    sys.exit(1 if wrong else 0)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--check", action="store_true", help="exits with 1 under the floor")
    parser.add_argument("--list", action="store_true", help="prints the faults, tries none")
    parser.add_argument("--scripts", action="store_true", help="names the scripts run as root that have no tests listed")
    parser.add_argument("-j", type=int, default=os.cpu_count(), help="faults tried at once")
    parser.add_argument("script", nargs="*", help="only these scripts")
    options = parser.parse_args()
    config = tomllib.loads(CONFIG.read_text(encoding="utf-8"))
    names = [name for name in config["tests"] if not options.script or path(name) in map(path, options.script)]
    if len(names) < len(set(map(path, options.script))):
        parser.error("a script is not in tests/shell-mutants.toml")
    if options.scripts:
        check_scripts(config)
    if not names:
        sys.exit("shell-mutants.py: tests/shell-mutants.toml lists no script")
    if options.list:
        for name in names:
            for fault in faults(name)[1]:
                print(f"{name}:{fault['number']}: {fault['change']}: {fault['line']}")
        return
    if os.geteuid() == 0:
        sys.exit("shell-mutants.py: not as root, a faulty script could change this computer")
    under = False
    with concurrent.futures.ThreadPoolExecutor(options.j) as pool:
        for name in names:
            tests, limits = config["tests"][name], {}
            text, found = faults(name)
            for test in tests:
                start = time.monotonic()
                if run(name, [test], {}, text, None):
                    sys.exit(f"shell-mutants.py: {test} fails on the unchanged {name}")
                limits[test] = 20 + 5 * (time.monotonic() - start)
            # The unchanged script now and then among the faults: a computer too
            # slow for the tests would make every fault look noticed
            tries = [entry for number, fault in enumerate(found) for entry in ([None, fault] if number % 25 == 0 else [fault])]
            results = list(pool.map(lambda fault: run(name, tests, limits, text, fault), tries))
            slow = sum(fault is None and result for fault, result in zip(tries, results))
            if slow > 1 or 0 < slow == tries.count(None):
                sys.exit(f"shell-mutants.py: the unchanged {name} failed {slow} times: try fewer faults at once (-j)")
            results = [(fault, result) for fault, result in zip(tries, results) if fault is not None]
            missed = [fault for fault, result in results if result is False]
            total = sum(result is not None for _, result in results)
            for fault in missed:
                print(f"missed: {name}:{fault['number']}: {fault['change']}: {fault['line']}")
            if not total:
                sys.exit(f"shell-mutants.py: no fault was tried in {name}")
            share = 100.0 * (total - len(missed)) / total
            under |= share < FLOOR
            print(f"{name}: {share:.1f} % of {total} faults noticed (floor {FLOOR:.0f} %)"
                  + (f", {len(results) - total} more that bash refuses" if len(results) > total else ""), flush=True)
    if options.check and under:
        sys.exit(1)


if __name__ == "__main__":
    main()
