#!/usr/bin/env python3
"""What each kind of account may do on the image, against tests/system/rights.toml.

rights.py collect <kind>=<account>=<terminal>...
    in the machine, as root: what each account may do, in JSON, tried from
    its session on that terminal (session_open in tests/vm-system-test.sh):
    - every action of polkit, without a password or with its own,
    - what it may run with sudo, its groups,
    - the files and sockets it may write outside its folders,
    - the other accounts' folders and our own state it may read,
    - the programs that run with the rights of another account, for all.
rights.py compare <file>: what the list lacks, and what it has in vain.
rights.py --self-test
"""
import fnmatch
import json
import os
import re
import subprocess
import sys
import time
import tomllib
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

# Units of ours that polkit's rules name: the others are asked for with none
UNITS = ["sterenn-switch-user.service", "sterenn-update-check.service", "uupd-manual.service",
         "uupd.service", "sterenn-parental-controls.service", "sshd.service"]
# What changes from one start, account or file to the next
CHANGES = [(r"\b[0-9a-f]{8,}\b", "ID"), (r"\d{3,}", "N"),
           (r"(?<=systemd-private-)\S*?(?=/|$)", "ID")]


# Homebrew's own programs, that the first administrator changes: only the
# folder above is looked at
BREW = "/var/home/linuxbrew/.linuxbrew"


def run(*command, **options):
    return subprocess.run(command, capture_output=True, text=True, check=False, **options)


class Session:
    """An account, and its session that a terminal shows"""
    def __init__(self, kind, account, terminal):
        self.kind, self.account, self.terminal = kind, account, terminal
        self.process = run("systemctl", "show", "-P", "MainPID", f"session-{account}.service").stdout.strip()

    def shows(self):
        run("chvt", self.terminal)
        for _ in range(20):
            said = run("loginctl", "show-user", self.account, "-P", "State").stdout.strip()
            if said == "active":
                # (polkit reads it in a file that logind writes just after)
                time.sleep(1)
                return
            time.sleep(0.5)
        sys.exit(f"the session of {self.account} is not on screen: {said}")

    def may(self, action, *details):
        """What polkit answers: yes, own (its own password), or nothing"""
        asked = [word for key, value in details for word in ("--detail", key, value)]
        for _ in range(5):
            answer = run("pkcheck", "--action-id", action, "--process", self.process, *asked)
            if answer.returncode != 127:  # polkit gave no answer
                break
            time.sleep(1)
        else:
            sys.exit(f"polkit does not answer about {action}: {answer.stderr}")
        if answer.returncode == 0:
            return "yes"
        return "own" if re.search(r"result=auth_self", answer.stdout.replace("\\56", ".")) else None

    def run(self, *command):
        return run("setpriv", f"--reuid={self.account}", f"--regid={self.account}", "--init-groups", *command,
                   cwd="/").stdout


def general(path, own=None):
    """The path without what changes, nor the account's own number"""
    if own:
        path = re.sub(rf"\b{own}\b", "OWN", path)
    for changing, name in CHANGES:
        path = re.sub(changing, name, path)
    return path


def found(session, *tests):
    """The paths outside the account's folders that pass the tests of find"""
    home = os.path.realpath(os.path.expanduser(f"~{session.account}"))
    own = run("id", "-u", session.account).stdout.strip()
    away = ["/proc", "/sys", "/dev", "/sysroot", "/ostree", BREW, home, f"/run/user/{own}"]
    skipped = [word for path in away for word in ("-path", path, "-prune", "-o")]
    lines = session.run("find", "/", *skipped, *tests, "-print").splitlines()
    return sorted({general(line, own) for line in lines})


def collect(accounts):
    actions = run("pkaction").stdout.split()
    if len(actions) < 100:
        sys.exit(f"only {len(actions)} actions of polkit")
    asked = [(action,) for action in actions] + [
        ("org.freedesktop.systemd1.manage-units", ("unit", unit), ("verb", verb))
        for unit in UNITS for verb in ("start", "stop", "restart")]
    rights = {name: {} for name in ("polkit", "sudo", "groups", "writes", "reads")}
    sessions = [Session(*account) for account in accounts]
    with ThreadPoolExecutor(8) as pool:
        for session in sessions:
            session.shows()
            for question, answer in zip(asked, pool.map(lambda words, it=session: it.may(*words), asked)):
                if answer:
                    name = " ".join([question[0], *(f"{key}={value}" for key, value in question[1:])])
                    rights["polkit"].setdefault(name, {})[session.kind] = answer
    for session in sessions:
        kind, account = session.kind, session.account
        sudo = run("sudo", "-n", "-l", "-U", account).stdout
        rights["sudo"][kind] = [line.strip() for line in sudo.splitlines() if line.startswith("    (")]
        rights["groups"][kind] = [name for name in run("id", "-nG", account).stdout.split() if name != account]
        for path in found(session, "!", "-type", "l", "-writable"):
            rights["writes"].setdefault(path, []).append(kind)
        homes = [os.path.expanduser(f"~{other}") for _, other, _ in accounts if other != account]
        own = session.run("find", *homes, "/var/lib/sterenn", "/run/sterenn", "/etc/shadow", "/var/log/journal",
                          "/var/lib/AccountsService", "/etc/NetworkManager/system-connections",
                          "!", "-type", "d", "-readable", "-print", "-o", "-path", homes[0], "-readable", "-print",
                          "-o", "-path", homes[-1], "-readable", "-print")
        number = run("id", "-u", account).stdout.strip()
        for path in sorted({general(line, number) for line in own.splitlines()}):
            rights["reads"].setdefault(path, []).append(kind)
    others = run("find", "/usr", "/etc", "/var", "/opt", "/run", "-xdev", "-type", "f", "-perm", "/6000").stdout
    held = run("sh", "-c", "getcap -r /usr /etc /var/lib 2>/dev/null").stdout
    rights["raised"] = sorted({general(line) for line in others.splitlines() + held.splitlines()})
    print(json.dumps(rights, indent=1))


def listed(part):
    """Each name of a part, with who has it: the list groups them by who"""
    return {name: who for who, names in part.items() for name in names}


def who(answer):
    """parent adult child, those who need their own password last"""
    if isinstance(answer, list):
        return " ".join(answer)
    groups = [" ".join(kind for kind, how in answer.items() if how == wanted) for wanted in ("yes", "own")]
    return " ".join(filter(None, (groups[0], f"(own password: {groups[1]})" if groups[1] else "")))


def differences(known, now):
    """What an account may do that the list does not say, and the list's
    lines nothing answers any more"""
    lines = []
    for part in ("polkit", "writes", "reads"):
        have = {name: who(answer) for name, answer in now[part].items()}
        for name, wanted in listed(known[part]).items():
            seen = {found: have.pop(found) for found in fnmatch.filter(list(have), name)}
            # What a program writes may not be there yet for each account
            later = name.startswith(("/run/", "/var/"))
            if not seen and not later:
                lines.append(f"{part}: {name} is no longer there: take it off the list")
            lines += [f"{part}: {found}: {answer}, not {wanted}" for found, answer in seen.items()
                      if answer != wanted and not (later and set(answer.split()) < set(wanted.split()))]
        lines += [f"{part}: {name}: {answer}, not on the list" for name, answer in have.items()]
    for part in ("sudo", "groups"):
        lines += [f"{part}: {kind}: {may}, not {known[part].get(kind)}" for kind, may in now[part].items()
                  if sorted(may) != sorted(known[part].get(kind, []))]
    raised = listed(known["raised"])
    lines += [f"raised: {name}: not on the list" for name in now["raised"] if name not in raised]
    lines += [f"raised: {name} is no longer there: take it off the list" for name in raised
              if name not in now["raised"]]
    return lines


def self_test():
    known = {"polkit": {"parent": ["a.b"], "parent (own password: child)": ["a.c"]},
             "writes": {"parent child": ["/tmp/*"]}, "reads": {"parent child": ["/var/log/*", "/run/a"]},
             "sudo": {"parent": ["(ALL) ALL"], "child": []}, "groups": {"parent": ["wheel"], "child": []},
             "raised": {"shadow-utils": ["/usr/bin/su"]}}
    now = {"polkit": {"a.b": {"parent": "yes"}, "a.c": {"parent": "yes", "child": "own"}},
           "writes": {"/tmp/x": ["parent", "child"]}, "reads": {"/var/log/x": ["child"]},
           "sudo": {"parent": ["(ALL) ALL"], "child": []}, "groups": {"parent": ["wheel"], "child": []},
           "raised": ["/usr/bin/su"]}
    assert differences(known, now) == []
    owned = now["polkit"]["a.c"]
    for part, change in (("polkit", {"a.b": {"parent": "yes", "child": "yes"}, "a.c": owned}),
                         ("polkit", {"a.b": {"parent": "yes"}, "a.c": {"parent": "yes", "child": "yes"}}),
                         ("polkit", {"a.c": owned}),
                         ("writes", {"/tmp/x": ["parent", "child"], "/etc/x": ["child"]}),
                         ("reads", {"/home/demo": ["child"]}), ("reads", {"/var/log/x": ["adult"]}), ("raised", ["/usr/bin/su", "/var/x"]), ("raised", []),
                         ("sudo", {"parent": ["(ALL) ALL"], "child": ["(ALL) ALL"]}),
                         ("groups", {"parent": ["wheel"], "child": ["wheel"]})):
        assert len(differences(known, dict(now, **{part: change}))) == 1, (part, change)
    assert general("/run/user/1001/bus") == "/run/user/N/bus"
    assert general("/var/log/journal/0123456789abcdef/user-1001.journal", "1001") \
        == "/var/log/journal/ID/user-OWN.journal"
    print("rights.py: self-test OK")


def main():
    match sys.argv[1:]:
        case ["collect", *accounts]:
            collect([account.split("=") for account in accounts])
        case ["compare", file]:
            known = tomllib.loads(Path(__file__).with_name("rights.toml").read_text(encoding="utf-8"))
            lines = differences(known, json.loads(Path(file).read_text(encoding="utf-8")))
            print("\n".join(lines) or "The accounts may do what the list says")
            sys.exit(bool(lines))
        case ["--self-test"]:
            self_test()
        case _:
            sys.exit(__doc__)


if __name__ == "__main__":
    main()
