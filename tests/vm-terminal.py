#!/usr/bin/python3 -I
"""What a new terminal shows: an interactive shell in a pseudo-terminal, the
commands given typed one after the other.

Usage: vm-terminal.py [COMMAND...]   (SUDO_PASSWORD: typed when sudo asks)
"""
import os
import pty
import re
import select
import sys
import time

os.environ["SUDO_PROMPT"] = "rehearsal-password:"
pid, terminal = pty.fork()
if pid == 0:
    os.environ["TERM"] = "xterm-256color"
    os.execvp("bash", ["bash", "-i"])
password = os.environ.get("SUDO_PASSWORD", "")
seen = b""
# What a terminal answers when a program asks: its colours, where the cursor
# is, what it is. A program left without an answer reads what is typed next.
ANSWERS = {
    b"\x1b]10;?": b"\x1b]10;rgb:ffff/ffff/ffff\x1b\\",
    b"\x1b]11;?": b"\x1b]11;rgb:0000/0000/0000\x1b\\",
    b"\x1b[6n": b"\x1b[1;1R",
    b"\x1b[c": b"\x1b[?62;c",
    b"\x1b[0c": b"\x1b[?62;c",
}


def read(quiet, most):
    """Reads until nothing comes for `quiet` seconds, `most` seconds at most."""
    global seen
    started = last = time.monotonic()
    asked = seen.count(b"rehearsal-password:")
    while time.monotonic() - last < quiet and time.monotonic() - started < most:
        if not select.select([terminal], [], [], 0.5)[0]:
            continue
        try:
            data = os.read(terminal, 65536)
        except OSError:
            return False
        if not data:
            return False
        seen += data
        for question, answer in ANSWERS.items():
            for _ in range(data.count(question)):
                os.write(terminal, answer)
        last = time.monotonic()
        if seen.count(b"rehearsal-password:") > asked:
            asked += 1
            os.write(terminal, password.encode() + b"\n")
    return True


# A shell that still loads its tools drops what is typed: until it answers
read(2, 30)
for turn in range(20):
    os.write(terminal, f"echo ready''-{turn}\n".encode())
    read(1.5, 10)
    if b"ready-" in seen:
        break
else:
    print("NO ANSWER from the shell")
for command in sys.argv[1:]:
    mark = f"done-{os.getpid()}-{len(seen)}"
    os.write(terminal, f"{command}; echo {mark[:4]}''{mark[4:]} $?\n".encode())
    started = time.monotonic()
    while mark.encode() not in seen and read(2, 30):
        if time.monotonic() - started > (1200 if "bootc" in command or "distrobox" in command else 60):
            print(f"NO END: {command}")
            break
os.write(terminal, b"exit\n")
read(2, 10)
text = seen.decode(errors="replace")
text = re.sub(r"\x1b\][^\x07\x1b]*(\x07|\x1b\\)|\x1b\[[0-9;?>=]*[ -/]*[@-~]|\x1b[()][A-Z0-9]|\x1b[=>78]", "", text)
print("\n".join(line.rsplit("\r", 1)[-1] for line in text.replace("\r\n", "\n").split("\n")))
