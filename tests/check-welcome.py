#!/usr/bin/env python3
"""Tests of sterenn-welcome, the welcome message of a terminal, in a terminal
of its own (a pty) of several widths. Every language has the same texts. Each
tip is whole, no line is wider than the terminal and no command is cut in two.
The message shows an update that waits for a restart, and stays off once
turned off. Run by tests/lint.sh.
"""
import fcntl
import os
import pty
import re
import struct
import sys
import tempfile
import termios
from pathlib import Path

IMAGE = Path(__file__).resolve().parent.parent / "system_files"
PROGRAM = IMAGE / "usr/bin/sterenn-welcome"
TEXTS = IMAGE / "usr/share/sterenn/welcome"
ESCAPES = re.compile(r"\x1b\]8;;[^\x1b]*\x1b\\|\x1b\[[0-9;]*m")
failures = []


def check(right, problem):
    if not right:
        failures.append(problem)


def show(home, *arguments, width=80, texts=TEXTS, **variables):
    """What the program prints in a terminal of that width"""
    child, terminal = pty.fork()
    if child == 0:
        # Waits for the width
        sys.stdin.readline()
        os.execve(PROGRAM, [PROGRAM, *arguments], {
            "PATH": os.environ["PATH"], "HOME": str(home), "TERM": "xterm-256color", "LC_ALL": "C.UTF-8",
            "STERENN_WELCOME_DIR": str(texts), "STERENN_STAGED": str(home / "staged"), **variables})
    settings = termios.tcgetattr(terminal)
    settings[3] &= ~termios.ECHO
    termios.tcsetattr(terminal, termios.TCSANOW, settings)
    fcntl.ioctl(terminal, termios.TIOCSWINSZ, struct.pack("HHHH", 24, width, 0, 0))
    os.write(terminal, b"\n")
    said = b""
    while True:
        try:
            part = os.read(terminal, 65536)
        except OSError:
            break
        if not part:
            break
        said += part
    os.close(terminal)
    status = os.waitstatus_to_exitcode(os.waitpid(child, 0)[1])
    check(status == 0, f"{arguments} ends with {status}: {said.decode()}")
    return said.decode().replace("\r\n", "\n")


def flat(text):
    """On one line, without colors"""
    return re.sub("[ \n]+", " ", ESCAPES.sub("", text))


def languages(home):
    english = (TEXTS / "en.txt").read_text().splitlines()
    for file in sorted(TEXTS.glob("*.txt")):
        lines = file.read_text().splitlines()
        check([bool(line) for line in lines] == [bool(line) for line in english] and not lines[6],
              f"{file.name}: not the same lines as en.txt")
        # One tip at a time, in place of a random one
        one = home / file.stem
        one.mkdir()
        for tip in lines[7:]:
            (one / file.name).write_text("\n".join([*lines[:7], tip, ""]))
            for width in (40, 80, 200):
                said = show(home, width=width, texts=one, LANGUAGE=file.stem)
                plain = ESCAPES.sub("", said)
                wide = [line for line in plain.split("\n") if len(line) > min(width, 80)]
                check(not wide, f"{file.name}, {width} columns: too wide: {wide}")
                commands = re.findall(r"`([^`]*)`", tip)
                check(all(f"\x1b[1;34m{command}\x1b[0m" in said for command in commands),
                      f"{file.name}, {width} columns: a command of {tip!r} is cut or has no color")
                whole = f"{lines[4]} {tip.replace('`', '').replace('**', '')}"
                check(whole in flat(plain), f"{file.name}, {width} columns: not whole: {tip!r}: {plain}")


def states(home):
    greeting = "Welcome to Sterenn OS"
    waiting = "● Update ready: restart to install it."
    said = show(home)
    check(greeting in said and waiting not in flat(said), f"first message: {said}")
    (home / "staged").touch()
    check(waiting in flat(show(home)), "the update that waits is not shown")
    # Without colors, a tip's commands are between `
    tips = home / "tip"
    tips.mkdir()
    (tips / "en.txt").write_text("\n".join([*(TEXTS / "en.txt").read_text().splitlines()[:7], "Run `a b` **now**.", ""]))
    for variables in ({"NO_COLOR": "1"}, {"TERM": "dumb"}):
        said = show(home, texts=tips, **variables)
        check("\x1b" not in said and "Tip: Run `a b` now." in said, f"{variables}: {said!r}")
    # The logo needs our font, which only the computer's own terminals have
    check("\U0010cb00" not in show(home), "the logo is shown on a text console")
    for locale in ("C.UTF-8", "C"):
        check("\U0010cb00" in show(home, WAYLAND_DISPLAY="wayland-1", LC_ALL=locale), f"no logo with {locale}")
    # A terminal that does not say its width, and a variable that is wrong
    for columns in ("", "0", "-5", "08", "abc"):
        said = show(home, width=0, COLUMNS=columns)
        check(greeting in said and "  Hide this message   " in ESCAPES.sub("", said), f"COLUMNS={columns}: {said}")

    former = home / ".config/uwelcome/disabled"
    former.parent.mkdir(parents=True)
    former.touch()
    check(show(home) == "", "shown though it was turned off with uwelcome")
    check(greeting in show(home, "on") and greeting in show(home), "not shown once turned on")
    for turned_off, turned_on in (("off", "on"), ("toggle", "toggle")):
        check(show(home, turned_off) == "" and show(home) == "", f"shown after {turned_off}")
        check(greeting in show(home, turned_on) and greeting in show(home), f"not shown after {turned_on}")


with tempfile.TemporaryDirectory() as folder:
    states(Path(folder))
    (Path(folder) / "staged").unlink()
    languages(Path(folder))
for failure in failures:
    print(f"sterenn-welcome: {failure}", file=sys.stderr)
print(f"sterenn-welcome: {len(failures)} problem(s) found")
sys.exit(bool(failures))
