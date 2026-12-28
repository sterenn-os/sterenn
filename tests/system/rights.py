#!/usr/bin/env python3
"""What each kind of account may do on the image, against tests/system/rights.toml.

rights.py collect <kind>=<account>...
    in the machine, as root: a session on screen is opened for each account,
    then what it may do is tried, in JSON:
    - every action of polkit, without a password or with the account's own,
    - what it may run with sudo, and its groups,
    - the files and sockets it may write outside its folders,
    - the other accounts' folders and our own state it may read,
    - the programs that run with the rights of another account, for all.
rights.py compare <file>
    says what the list does not have, and what it has in vain.
rights.py --self-test
"""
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
         "sterenn-parental-controls.service", "sshd.service"]
# What changes from one start, account or file to the next
CHANGES = [(r"/user/\d+", "/user/UID"), (r"\b[0-9a-f]{8,}\b", "ID"), (r"\d{3,}", "N"),
           (r"(?<=systemd-private-)\S*?(?=/|$)", "ID")]


def run(*command, **options):
    return subprocess.run(command, capture_output=True, text=True, check=False, **options)


class Session:
    """A session on screen, as the login screen opens one, with a program
    that waits in it"""
    def __init__(self, kind, account, terminal):
        self.kind, self.account, self.terminal = kind, account, terminal
        self.unit = f"rights-{kind}.service"
        made = run("systemd-run", "--quiet", f"--unit={self.unit}", f"--property=User={account}",
                   "--property=PAMName=cosmic-greeter", f"--property=TTYPath=/dev/tty{terminal}",
                   "--property=StandardInput=tty-force", "--setenv=XDG_SESSION_TYPE=wayland",
                   "--setenv=XDG_SESSION_CLASS=user", "--setenv=XDG_SEAT=seat0",
                   f"--setenv=XDG_VTNR={terminal}", "/usr/bin/sleep", "infinity")
        if made.returncode:
            sys.exit(f"no session for {account}: {made.stderr}")
        time.sleep(2)
        self.process = run("systemctl", "show", "-P", "MainPID", self.unit).stdout.strip()

    def shows(self):
        run("chvt", str(self.terminal))
        for _ in range(20):
            said = run("loginctl", "show-user", self.account, "-P", "State").stdout.strip()
            if said == "active":
                return
            time.sleep(0.5)
        sys.exit(f"the session of {self.account} is not on screen: {said}")

    def may(self, action, *details):
        """What polkit answers: yes, own (its own password), or nothing"""
        asked = [word for key, value in details for word in ("--detail", key, value)]
        answer = run("pkcheck", "--action-id", action, "--process", self.process, *asked)
        if answer.returncode == 0:
            return "yes"
        return "own" if re.search(r"result=auth_self", answer.stdout.replace("\\56", ".")) else None

    def run(self, *command):
        return run("setpriv", f"--reuid={self.account}", f"--regid={self.account}", "--init-groups", *command,
                   cwd="/").stdout


def general(path):
    for changing, name in CHANGES:
        path = re.sub(changing, name, path)
    return path


def found(session, *tests):
    """The paths outside the account's folders that pass the tests of find"""
    home = os.path.realpath(os.path.expanduser(f"~{session.account}"))
    own = run("id", "-u", session.account).stdout.strip()
    away = ["/proc", "/sys", "/dev", "/sysroot", "/ostree", home, f"/run/user/{own}"]
    skipped = [word for path in away for word in ("-path", path, "-prune", "-o")]
    lines = session.run("find", "/", *skipped, *tests, "-print").splitlines()
    return sorted({general(line) for line in lines})


def collect(accounts):
    actions = run("pkaction").stdout.split()
    if len(actions) < 100:
        sys.exit(f"only {len(actions)} actions of polkit")
    asked = [(action,) for action in actions] + [
        ("org.freedesktop.systemd1.manage-units", ("unit", unit), ("verb", verb))
        for unit in UNITS for verb in ("start", "stop")]
    rights = {name: {} for name in ("polkit", "sudo", "groups", "writes", "reads")}
    sessions = [Session(kind, account, 7 + i) for i, (kind, account) in enumerate(accounts)]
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
        homes = [os.path.expanduser(f"~{other}") for _, other in accounts if other != account]
        own = session.run("find", *homes, "/var/lib/sterenn", "/run/sterenn", "/etc/shadow", "/var/log/journal",
                          "/var/lib/AccountsService", "/etc/NetworkManager/system-connections",
                          "!", "-type", "d", "-readable", "-print", "-o", "-path", homes[0], "-readable", "-print",
                          "-o", "-path", homes[-1], "-readable", "-print")
        for path in sorted({general(line) for line in own.splitlines()}):
            rights["reads"].setdefault(path, []).append(kind)
    others = run("find", "/usr", "/etc", "/var", "/opt", "/run", "-xdev", "-type", "f", "-perm", "/6000").stdout
    held = run("sh", "-c", "getcap -r /usr /etc /var/lib 2>/dev/null").stdout
    rights["raised"] = sorted({general(line) for line in others.splitlines() + held.splitlines()})
    print(json.dumps(rights, indent=1))
    for session in sessions:
        run("systemctl", "stop", session.unit)


def differences(known, now):
    """What an account may do that the list does not say, and the list's
    lines nothing answers any more"""
    lines = []
    for part in ("polkit", "writes", "reads"):
        have = dict(now[part])
        for name, who in known[part].items():
            seen = {found: have.pop(found) for found in list(have) if re.fullmatch(name, found)}
            if not seen:
                lines.append(f"{part}: {name} is no longer there: take it off the list")
            lines += [f"{part}: {found}: {answer}, not {who}" for found, answer in seen.items() if answer != who]
        lines += [f"{part}: {name}: {who}, not on the list" for name, who in have.items()]
    for part in ("sudo", "groups"):
        lines += [f"{part}: {kind}: {may}, not {known[part].get(kind)}" for kind, may in now[part].items()
                  if may != known[part].get(kind)]
    lines += [f"raised: {name}: not on the list" for name in now["raised"] if name not in known["raised"]]
    lines += [f"raised: {name} is no longer there: take it off the list" for name in known["raised"]
              if name not in now["raised"]]
    return lines


def self_test():
    known = {"polkit": {r"a\.b": {"parent": "yes"}}, "writes": {"/tmp/.*": ["parent", "child"]}, "reads": {},
             "sudo": {"parent": ["(ALL) ALL"], "child": []}, "groups": {"parent": ["wheel"], "child": []},
             "raised": ["/usr/bin/su"]}
    now = {"polkit": {"a.b": {"parent": "yes"}}, "writes": {"/tmp/x": ["parent", "child"]}, "reads": {},
           "sudo": {"parent": ["(ALL) ALL"], "child": []}, "groups": {"parent": ["wheel"], "child": []},
           "raised": ["/usr/bin/su"]}
    assert differences(known, now) == []
    for part, change in (("polkit", {"a.b": {"parent": "yes", "child": "yes"}}), ("polkit", {}),
                         ("writes", {"/tmp/x": ["parent", "child"], "/etc/x": ["child"]}),
                         ("reads", {"/home/demo": ["child"]}), ("raised", ["/usr/bin/su", "/var/x"]), ("raised", []),
                         ("sudo", {"parent": ["(ALL) ALL"], "child": ["(ALL) ALL"]}),
                         ("groups", {"parent": ["wheel"], "child": ["wheel"]})):
        assert len(differences(known, dict(now, **{part: change}))) == 1, (part, change)
    assert general("/run/user/1001/bus") == "/run/user/UID/bus"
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
