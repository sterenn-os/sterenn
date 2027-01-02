#!/usr/bin/env python3
"""Code written twice drifts apart: one copy is corrected, the other is not.
What this refuses in a program, its unit tests left out:
- RUN lines in a row that are elsewhere too, in our Rust, Bash and Python
  (blank lines, comments, imports, lone brackets, the toolkit's widget traits
  and what an app says it is made of do not count),
- in the apps' Rust, what a shared function or module already holds (RULES).

What stays is in tests/shared-code.toml, a number for each file, with its
reason when it is no copy. Fewer places than the number fail too: it goes
down with them.

Usage: check-shared-code.py    from the root of the repository (tests/lint.sh)
       check-shared-code.py --self-test
"""
import re
import subprocess
import sys
import tomllib
from collections import defaultdict
from pathlib import Path

RUN = 8
KEPT = "tests/shared-code.toml"
APPS = "build_files/first_steps/src/"
NUMBER = r"(?:\w+::)*(?:c_u?(?:int|long|short)|[iu](?:16|32|64))"

# Each rule: what it looks for, the file that may hold it, what to use. With
# "why", every place that stays gives its reason in KEPT.
RULES = {
    "kernel": {
        "find": r'\bextern "C" \{|#\[repr\(C\b'
                r"|\bconst (?:(?:AF|CLONE|CN|EXT4|F|IN|MS|NETLINK|NLMSG|O|PR|PROC|RENAME|SO|SOCK|SOL|SYS)_[A-Z0-9_]+"
                rf"|AT_(?:EMPTY|FD|REMOVE|SYMLINK)[A-Z_]*|SIG[A-Z]+|POLL[A-Z]+): {NUMBER} =",
        "home": "kernel.rs", "why": True,
        "use": "the kernel's values, structures and calls of kernel.rs, or add it there and to kernel_tests.rs",
    },
    "accounts": {
        "find": r"\b1_?000 ?\.\.(?:=? ?[56]\d_?\d{3}\b|\)\.contains\()"
                r"|\b(?:\w+_|[ers])?[ug]id(?:\(\))? *(?:<=?|>=?) *(?:999|1_?000|59_?999|60_?000)(?:_?u32)?\b"
                r"|\bUID_M(?:IN|AX)\b|nologin\b",
        "home": "accounts.rs", "why": True,
        "use": "people(), logs_in() or IDS of accounts.rs, which tell people's accounts from the system's",
    },
    # (no program that has the libc crate runs as root)
    "theirs": {
        "find": r"\bcustom_flags\((?!\s*libc::)|\b(?:fs::read(?:_to_string)?|File::open)\([^;)]*\bhome\b",
        "home": "state_files.rs", "why": True,
        "use": "read_theirs() of state_files.rs: root never follows a link nor waits on a pipe put in a file's place",
    },
    "write": {
        "find": r"(?:\bfs::write|\bwrite_all|\bFile::create)\("
                r"(?:(?!\n *(?:pub(?:\([^)]*\))? )?(?:async |const |unsafe )*fn ).)*?\bfs::rename\(",
        "home": "state_files.rs",
        "use": "write_whole() or write_for_admins() of state_files.rs, or add there the rights or the bytes you need",
    },
    "clock": {
        "find": r"\bSystemTime::now\(\)\s*\.duration_since\([\w:]*\bUNIX_EPOCH\)|\bUNIX_EPOCH\s*\.elapsed\(",
        "use": "now() of downloads_list.rs, in the core library",
    },
    "random": {
        "find": r"/dev/urandom",
        "use": "new_id() of parental_requests.rs, or make random() of family_keys.rs the core library's",
    },
    "hex": {
        # (not a color, "#{:02x}{:02x}{:02x}")
        "find": r"(?<![#}])\{\w*:02x\}",
        "home": "family_messages.rs",
        "use": "hex() of family_messages.rs, in the core library (an app reaches it once lib.rs lists its module)",
    },
    "fill": {
        "find": r'\.replacen?\(\s*"\{\}"',
        "home": "i18n.rs",
        "use": "fill() of i18n.rs",
    },
}
COPIES = "copies"
# A module up to its name, then one that only the tests are built with
MODULE = r"^(?:#\[[^\n]*\]\n)*(?:pub(?:\([a-z]+\))? )?mod (\w+)"
TESTS = r"^#\[cfg\(test\)\]\n" + MODULE[1:]


def blank(found):
    """Nothing but its line ends: the lines after keep their numbers"""
    return "\n" * found[0].count("\n")


def code(path, text):
    """The text of a program without its tests nor its comments"""
    if not path.endswith(".rs"):
        return re.sub(r"(?m)^[ \t]*#.*", "", text)
    # (a "}" that starts a line of a test's text has no blank line after it)
    text = re.sub(rf"(?ms){TESTS} \{{\n.*?^\}}(?=\n\n|\n#\[|\n?\Z)", blank, text)
    return re.sub(r"(?m)^[ \t]*//.*", "", text)


def test_files(sources):
    """The files that only the tests are built with"""
    found, left = set(), [(path, rf"(?m){TESTS};") for path in sources]
    while left:
        path, modules = left.pop()
        for module in re.finditer(modules, sources.get(path, "")):
            named = re.search(r'#\[path = "(.*?)"\]', module[0])
            file = str(Path(path).with_name(named[1] if named else f"{module[1]}.rs"))
            if file not in found:
                found.add(file)
                # Its own modules are for the tests too
                left.append((file, rf"(?m){MODULE};"))
    return found


def copies(sources):
    """{path: {line: (path, line, whether a run starts) of the same RUN lines elsewhere}}"""
    kept = {}
    for path, text in sources.items():
        # What the toolkit's traits ask for: a widget hands its parent's calls
        # to its child, an app says what it is made of
        text = re.sub(r"(?ms)^impl\b[^\n]*\b(?:Widget|Overlay)<.*?^\}|^    type Executor\b.*?^    fn init\(", blank, text)
        text = re.sub(r"(?ms)^ *(?:pub(?:\([a-z]+\))? )?use \w+::[^;]*;|^(?:from \S+ )?import \([^)]*\)", blank, text)
        kept[path] = [(number, line.strip()) for number, line in enumerate(text.split("\n"), 1)
                      if re.search(r"\w", line)
                      and not re.match(r"\s*(?:mod |#\[|import |from |(?:fi|done|esac|else|then|do)$)", line)]
    places = defaultdict(list)
    for path, lines in kept.items():
        for at in range(len(lines) - RUN + 1):
            places[tuple(line for _, line in lines[at:at + RUN])].append((path, at))
    found = defaultdict(dict)
    for same in places.values():
        for path, at in same:
            others = [other for other in same if other[0] != path or abs(other[1] - at) >= RUN]
            if others:
                there, first = others[0]
                for step in range(RUN):
                    found[path].setdefault(kept[path][at + step][0], (there, kept[there][first + step][0], not step))
    return found


def look(sources):
    """{rule: {path: [(line, what is there or "")]}}, for {path: text}"""
    tests = test_files(sources)
    programs = {path: code(path, text) for path, text in sources.items() if path not in tests}
    found = {rule: defaultdict(list) for rule in RULES}
    for path, text in programs.items():
        if not path.startswith(APPS):
            continue
        for rule, about in RULES.items():
            if Path(path).name == about.get("home"):
                continue
            for hit in re.finditer(about["find"], text, re.DOTALL):
                found[rule][path].append((text.count("\n", 0, hit.start()) + 1, " ".join(hit[0].split())[:60]))
    found[COPIES] = {}
    for path, lines in copies(programs).items():
        listed, last = [], ("", 0)
        for line, (there, other, starts) in sorted(lines.items()):
            # The first line of a run says where the same lines are
            starts = starts or there != last[0] or other < last[1]
            listed.append((line, f"as {there}:{other}" if starts else ""))
            last = (there, other)
        found[COPIES][path] = listed
    return found


def compare(found, kept):
    """What to say, for the places found and those that stay"""
    for rule in sorted(set(kept) - set(found)):
        yield f"{KEPT}: [{rule}] is no rule of this check"
    for rule, files in found.items():
        about = RULES.get(rule, {"use": "one function for both, where each of them can reach it"})
        listed = kept.get(rule, {})
        for path in sorted(set(files) | set(listed)):
            entry, places = listed.get(path, 0), files.get(path, [])
            if path in listed and not places:
                yield f"{KEPT}: [{rule}] {path} has none now: take it out"
                continue
            if isinstance(entry, dict) or (entry and about.get("why")):
                if not isinstance(entry, dict) or not entry.get("why") or not entry.get("places"):
                    yield f"{KEPT}: [{rule}] {path} needs {{ places = {len(places)}, why = \"...\" }}"
                    continue
                entry = entry["places"]
            if len(places) > entry:
                what = "lines that are elsewhere too" if rule == COPIES else "place(s)"
                yield (f"{path}: {len(places)} {what}, {entry} at most [{rule}]. Use {about['use']}. "
                       f"If it is right as it is, say why in {KEPT}")
                yield from (f"    {path}:{line}: {text}" for line, text in places if text)
            elif len(places) < entry:
                yield f"{KEPT}: [{rule}] {path} has {len(places)} now, not {entry}: lower its number"


def sources():
    listed = subprocess.run(["git", "ls-files", "-z"], capture_output=True, text=True, check=True).stdout
    for path in filter(None, listed.split("\0")):
        file = Path(path)
        if file.is_symlink() or not file.is_file():
            continue
        if file.suffix not in (".rs", ".sh", ".py"):
            if file.suffix or not path.startswith(("system_files/", "iso_files/")):
                continue
            with file.open("rb") as start:
                if not re.match(rb"#!.*\b(?:(?:ba)?sh|python3)\b", start.readline()):
                    continue
        yield path, file.read_text(encoding="utf-8", errors="replace")


def self_test():
    """Each rule sees a program that breaks it, and lets the usual ones"""
    refused = {
        "kernel": ["const O_NOFOLLOW: i32 = 0o400_000;", "pub const SIGTERM: std::ffi::c_int = 15;",
                   'unsafe extern "C" {\n    fn umask(mask: u32) -> u32;\n}', "#[repr(C)]\nstruct Flock {}"],
        "accounts": ["if uid >= 1000 && uid < 60_000 {}", "const IDS: Range<u32> = 1000..60000;",
                     'let out = shell.ends_with("/nologin");', "let person = file.uid() >= 1000;",
                     "let system = uid <= 999;", "const UID_MIN: u32 = 1000;", "if (1000..).contains(&uid) {}"],
        "theirs": [".custom_flags(O_NOFOLLOW | O_NONBLOCK)", ".custom_flags(0o400_000)",
                   "let text = std::fs::read_to_string(home.join(STATE)).ok()?;",
                   'std::fs::read(format!(\n    "{}/progress.json",\n    person.home\n))'],
        "write": ["fn save() {\n    fs::write(&new, text)?;\n    fs::rename(new, path)\n}",
                  "fn save() {\n    Write::write_all(&mut file, text)?;\n    file.sync_all()?;\n    fs::rename(new, path)\n}"],
        "clock": ["std::time::SystemTime::now()\n        .duration_since(std::time::UNIX_EPOCH)"],
        "random": ['File::open("/dev/urandom")?;'],
        "hex": ['bytes.iter().map(|b| format!("{b:02x}")).collect()'],
        "fill": ['tr("Until {}").replacen("{}", &time, 1)', 'tr("Until {}").replacen(\n    "{}",\n    &time,\n    1)'],
    }
    usual = """
        const ONCE: usize = 1; const SIGNED: &[u8] = b"x"; const FORMAT: u64 = 2; const SIGN_IN: Duration = MINUTE;
        pub unsafe extern "C" fn pam_sm_acct_mgmt() {}
        if bytes >= 1000 * GB {}  Size::new(1000.0, 760.0)  from_millis(60_000)  &text[1000..]  if width > 1000 {}
        .custom_flags(libc::O_NOFOLLOW)  .custom_flags(
            libc::O_CLOEXEC)
        format!("#{:02x}{:02x}{:02x}", red, green, blue)
        // (at least 1000: /dev/urandom, UID >= 1000)
        changed.duration_since(UNIX_EPOCH)
        fn one() { fs::write(path, text) }
        async fn two() { fs::rename(old, new) }
        #[cfg(test)]
        mod tests {
            fn random() { File::open("/dev/urandom") }
        }""".replace("\n        ", "\n")
    same = "\n\n".join(f"let part_{n} = read({n});  " for n in range(RUN))
    cut = same.replace("part_3", "other")
    wrong = [f"[{rule}] in: {usual}" for rule, files in look({APPS + "a.rs": usual}).items() if files]
    if set(refused) != set(RULES):
        wrong.append("a rule without a sample")
    for rule, texts in refused.items():
        for text in texts:
            found = look({APPS + "a.rs": f"\n// Why\n{text}\n"})
            if [name for name, files in found.items() if files] != [rule]:
                wrong.append(f"[{rule}] in: {text}")
            # As many places as the number that stays, more, and none
            count = len(found[rule][APPS + "a.rs"])
            kept = {APPS + "a.rs": {"places": count, "why": "PAM's own"} if RULES[rule].get("why") else count}
            more = {rule: {APPS + "a.rs": found[rule][APPS + "a.rs"] * 2}}
            if (not list(compare(found, {})) or list(compare(found, {rule: kept}))
                    or not list(compare(more, {rule: kept})) or not list(compare({rule: {}}, {rule: kept}))):
                wrong.append(f"the number of [{rule}]")
        # Its own file may hold it, and a test's
        home = RULES[rule].get("home", "tests.rs")
        if look({APPS + home: texts[0], APPS + "lib.rs": "#[cfg(test)]\nmod tests;"})[rule]:
            wrong.append(f"[{rule}] in {home}")
    # A program goes on after its tests
    between = "#[cfg(test)]\nmod tests {\n    const A: &str = \"\n}\n\";\n}\n\n" + refused["random"][0]
    if look({APPS + "a.rs": between})["random"] != {APPS + "a.rs": [(8, "/dev/urandom")]}:
        wrong.append("what follows a module of tests")
    one = {"a.rs": [(1, "")]}
    if not (list(compare({"kernel": one}, {"kernel": {"a.rs": 1}})) and list(compare({"hex": one}, {"hex": {"a.rs": {"why": "x"}}}))):
        wrong.append("an exception without its reason or its number")
    if list(compare({"hex": one}, {"hex": {"a.rs": {"places": 1, "why": "x"}}})):
        wrong.append("an exception with its reason")
    if len(look({"a.sh": same, "b.sh": f"# Why\n{same}"})[COPIES]) != 2 or look({"a.sh": same, "b.sh": cut})[COPIES]:
        wrong.append("the same lines in two files")
    # Two runs, one after the other: both are named
    more = "\n".join(f"let more_{n} = read({n});" for n in range(RUN))
    two = look({"a.sh": f"{same}\nlet own = 1;\n{more}", "b.sh": f"{same}\nuse other\n{more}"})[COPIES]
    if [sum(1 for _, text in lines if text) for lines in two.values()] != [2, 2]:
        wrong.append("two runs of the same lines")
    if len(look({"a.py": same + "\nx = 1\n" + same})[COPIES]["a.py"]) != 2 * RUN:
        wrong.append("the same lines twice in a file")
    if wrong:
        sys.exit("check-shared-code.py --self-test: wrong answer for " + "\n".join(wrong))
    print("check-shared-code.py: self-test OK")


def main():
    if sys.argv[1:] == ["--self-test"]:
        self_test()
        return 0
    programs = dict(sources())
    if not any(path.startswith(APPS) for path in programs):
        sys.exit(f"No program in {APPS}: run it from the root of the repository")
    with open(KEPT, "rb") as listed:
        kept = tomllib.load(listed)
    problems = list(compare(look(programs), kept))
    print("\n".join([*problems, f"shared code: {len(programs)} files read"]))
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
