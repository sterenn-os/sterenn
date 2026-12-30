#!/usr/bin/env python3
"""Tests of sterenn-command-not-found, what a terminal says of a missing
command, with a list that homebrew_commands.py (image build) writes here from
a few formulas. What is offered, to the account that Homebrew belongs to, to
the others and to children, in every language, and what is not. The shells
that call it are tested in the image (99-tests.sh). Run by tests/lint.sh.
"""
import json
import os
import pwd
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import terminal  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
SHARE = ROOT / "system_files/usr/share/sterenn"
TEXTS = SHARE / "command-not-found"
failures = []


def check(right, problem):
    if not right:
        failures.append(problem)


def formula(name, *commands, bottle="x86_64_linux", keg_only=None, disabled=False, needs=(), linux=None):
    """A formula as in formula.json, and what is of Linux alone (`linux`)"""
    return {
        "name": name, "disabled": disabled, "executables": list(commands),
        "requirements": [{"name": need, "specs": specs} for need, specs in needs],
        "bottle": {"stable": {"files": {"arm64_tahoe": {}, bottle: {}}}} if bottle else {},
        "keg_only": keg_only is not None,
        "keg_only_reason": {"reason": keg_only, "explanation": ""} if keg_only else None,
        "variations": {"x86_64_linux": linux} if linux else {}}


FORMULAS = [
    formula("ncdu", "ncdu"), formula("a-fork", "ncdu"),
    formula("ripgrep", "rg"),
    formula("two", "many"), formula("four", "many"), formula("three", "many"), formula("one", "many"),
    formula("goose", "goose"), formula("assistant", "goose"),
    formula("dash", "a-b"), formula("dot", "a.b"),
    formula("script", "script-only", bottle="all"),
    formula("apart-on-macos", "found", keg_only=":shadowed_by_macos"),
    formula("free-on-linux", "free", needs=[("macos", ["stable"])], linux={"requirements": []}),
    formula("needy", "needy", needs=[("arch", ["stable"]), ("macos", ["head"])]),
    # Nothing to offer: not in the PATH once installed, not for this
    # computer, given up, of another system, no name of a command
    formula("apart", "missing-1", keg_only="it conflicts with another"),
    formula("apart-on-linux", "missing-2", linux={"keg_only": True, "keg_only_reason": {"reason": "it conflicts"}}),
    formula("macos", "missing-3", bottle="arm64_linux"),
    formula("source", "missing-4", bottle=None),
    formula("old", "missing-5", disabled=True),
    formula("script-of-macos", "missing-6", bottle="all", needs=[("macos", ["stable", "head"])]),
    formula("old-macos", "missing-7", bottle="all", needs=[("maximum_macos", ["stable"])]),
    formula("apt", "apt"), formula("dpkg", "dpkg"), formula("makepkg", "makepkg", "pacman"), formula("snap", "snap"),
    *(formula(name, f"g-{name}") for name in (
        "findutils", "gnu-indent", "gnu-sed", "gnu-time", "gnu-units", "grep", "make")),
    formula("odd", "../odd", "[", "-odd", "odd\nname"),
    {key: value for key, value in formula("library").items() if key != "executables"},
]
LIST = """a-b dash
a.b dot
found apart-on-macos
free free-on-linux
goose assistant goose
many four one three
ncdu ncdu
needy needy
rg ripgrep
script-only script
"""


def installed(folder):
    """The program, its texts and the list, as in the image, with an account's
    rules in `folder`, and commands that say who Homebrew belongs to"""
    share = folder / "usr/share/sterenn"
    shutil.copytree(TEXTS, share / TEXTS.name)
    shutil.copy(SHARE / "terminal-texts.sh", share)
    made = subprocess.run([sys.executable, "-I", ROOT / "build_files/homebrew_commands.py"], check=True, text=True,
                          input=json.dumps(FORMULAS), capture_output=True).stdout
    check(made == LIST, f"homebrew_commands.py: not the right list:\n{made}")
    (share / "homebrew-commands.txt").write_text(made)
    program = folder / "usr/libexec/sterenn-command-not-found"
    code = (ROOT / "system_files/usr/libexec" / program.name).read_text()
    rules = "/var/lib/sterenn/parental-rules/"
    check(rules in code, f"{program.name}: does not read {rules}")
    for file, text in ((program, code.replace(rules, f"{folder}/rules/")),
                       (folder / "brew/bin/brew", ""),
                       (folder / "stubs/stat", '#!/usr/bin/bash\necho "${OWNER}"\n'),
                       (folder / "stubs/getent",
                        '#!/usr/bin/bash\n[[ "$*" == "passwd ${OWNER}" ]] && echo "camille:x:1:1:${NAME}:/:"\n')):
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_text(text)
        file.chmod(0o755)
    (folder / "rules").mkdir()
    return program


with tempfile.TemporaryDirectory() as made:
    home = Path(made)
    program = installed(home)
    rules = home / "rules" / f"{pwd.getpwuid(os.geteuid()).pw_name}.json"
    OTHER = {"OWNER": str(os.geteuid() + 1), "NAME": "Camille Martin,,,"}

    def said(command, **variables):
        """What it says in a terminal: its status first when it is not 0"""
        text, status = terminal.run([program, command], {
            "PATH": f"{home}/stubs:{os.environ['PATH']}", "STERENN_BREW_PREFIX": f"{home}/brew",
            "OWNER": str(os.geteuid()), **variables})
        return f"{status}: {text}" if status else text

    def offers(command, *lines, account=None, **variables):
        plain = terminal.ESCAPES.sub("", said(command, **variables))
        whose = f"The account {account} can add it" if account else "To add it"
        several = (" with" if account else ",") + " one of these" if len(lines) > 1 else ""
        install = "".join(f"    {line}\n" for line in lines)
        want = f"\n  {command} is not installed. {whose}{several}:\n{install}\n"
        check(plain == want, f"{command} {variables}: {plain!r}, not {want!r}")

    def nothing(command, **variables):
        text = said(command, **variables)
        check(text == "1: ", f"{command!r} {variables}: says {text!r}, not nothing")

    offers("ncdu", "brew install ncdu")
    offers("rg", "brew install ripgrep")
    offers("a.b", "brew install dot")
    offers("many", "brew install four", "brew install one", "brew install three")
    for command in ("code", "codium", "docker", "docker-compose", "zed"):
        offers(command, "ujust install-dev-tools")
    for command in ("ncd", "cdu", "ncdu2", "n.du", ".*", "", "ncdu ncdu", "-m", "pacman", "../odd", "[", "missing-1"):
        nothing(command)
    nothing("ncdu", PATH=str(home))

    offers("ncdu", "brew install ncdu", account="Camille Martin", **OTHER)
    offers("many", "brew install four", "brew install one", "brew install three", account="Camille Martin", **OTHER)
    offers("ncdu", "brew install ncdu", account="camille", **OTHER | {"NAME": ""})
    offers("ncdu", "brew install ncdu", account="Tom & Zoé", **OTHER | {"NAME": "Tom & Zoé"})
    nothing("ncd", **OTHER)
    # A child: its rules, or rules that cannot be read
    for free in ('{"apps": {"enabled": false}}', "{}"):
        rules.write_text(free)
        offers("ncdu", "brew install ncdu", account="Camille Martin", **OTHER)
    for wrong in ('{"apps": {"enabled": true}}', "{"):
        rules.write_text(wrong)
        for whose in ({}, OTHER):
            nothing("ncdu", **whose)
            nothing("code", **whose)
    rules.unlink()

    # Colors, and none
    text = said("ncdu", **OTHER)
    check("\x1b[1mncdu\x1b[0m" in text and "\x1b[1mCamille Martin\x1b[0m" in text
          and "\x1b[1;34mbrew install ncdu\x1b[0m" in text, f"colors: {text!r}")
    for variables in ({"NO_COLOR": "1"}, {"TERM": "dumb"}):
        text = said("ncdu", **variables)
        check("brew install ncdu" in text and "\x1b" not in text, f"{variables}: {text!r}")

    english = (TEXTS / "en.txt").read_text().splitlines()
    for file in sorted(TEXTS.glob("*.txt")):
        lines = file.read_text().splitlines()
        places = [sorted(re.findall(r"{\w*}", line)) for line in lines]
        check(places == [["{command}"], ["{command}"], ["{account}", "{command}"], ["{account}", "{command}"]],
              f"{file.name}: not the same lines as en.txt")
        check(file.stem == "en" or not set(lines) & set(english), f"{file.name}: a line in English")
        for line, command, variables in zip(lines, ("ncdu", "many") * 2, ({}, {}, OTHER, OTHER), strict=False):
            want = line.replace("{command}", command).replace("{account}", "Camille Martin")
            text = terminal.ESCAPES.sub("", said(command, LC_ALL=f"{file.stem}.UTF-8", **variables))
            check(f"\n  {want}\n" in text, f"{file.name}: {text!r}, not {want!r}")

    # The language, as gettext chooses it
    for language, variables in (
            ("de", {"LC_ALL": "de_CH.UTF-8"}), ("pt_BR", {"LC_ALL": "pt_PT.UTF-8@euro"}),
            ("en", {"LC_ALL": "ja_JP.UTF-8", "LANG": "fr_FR.UTF-8"}),
            ("en", {"LC_ALL": "C.UTF-8", "LANG": "fr_FR.UTF-8", "LANGUAGE": "fr"}),
            ("fr", {"LC_ALL": "", "LANG": "fr_FR.UTF-8"}), ("en", {"LC_ALL": "", "LANG": ""}),
            ("it", {"LC_ALL": "", "LC_MESSAGES": "it_IT", "LANG": "fr_FR.UTF-8"}),
            ("es", {"LC_ALL": "es_ES.UTF-8", "LC_MESSAGES": "it_IT.UTF-8"}),
            ("nl", {"LANGUAGE": "ja:nl:fr", "LC_ALL": "de_DE.UTF-8"}),
            ("en", {"LANGUAGE": "en_GB:fr", "LC_ALL": "de_DE.UTF-8"}),
            ("en", {"LANGUAGE": "C:fr", "LC_ALL": "de_DE.UTF-8"}), ("en", {"LANGUAGE": "ja", "LC_ALL": "de_DE.UTF-8"})):
        want = (TEXTS / f"{language}.txt").read_text().splitlines()[0].replace("{command}", "ncdu")
        check(want in terminal.ESCAPES.sub("", said("ncdu", **variables)), f"{variables}: not in {language}")

    # Nothing in what a command gives to another, nor outside a terminal, nor
    # before Homebrew is there
    text, _ = terminal.run(["/usr/bin/bash", "-c", 'echo "[$("$0" ncdu)]"', str(program)], {
        "STERENN_BREW_PREFIX": f"{home}/brew"})
    check("brew install ncdu" in text and text.endswith("\n[]\n"), f"in a command's output: {text!r}")
    quiet = subprocess.run([program, "ncdu"], capture_output=True, text=True,
                           env={**os.environ, "STERENN_BREW_PREFIX": f"{home}/brew"}, check=False)
    check((quiet.returncode, quiet.stdout, quiet.stderr) == (1, "", ""), f"outside a terminal: {quiet}")
    (home / "brew/bin/brew").unlink()
    nothing("ncdu")
    nothing("code")

for failure in failures:
    print(f"sterenn-command-not-found: {failure}", file=sys.stderr)
print(f"sterenn-command-not-found: {len(failures)} problem(s) found")
sys.exit(bool(failures))
