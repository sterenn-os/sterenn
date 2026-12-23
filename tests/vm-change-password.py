#!/usr/bin/python3
"""Changes the password of the account that runs this, with passwd, and
prints what passwd said. Usage: vm-change-password.py <old> <new>"""

import os
import pty
import select
import sys
import time

old, new = sys.argv[1:]
pid, terminal = pty.fork()
if pid == 0:
    os.environ["LC_ALL"] = "C"
    os.execvp("passwd", ["passwd"])
said = ""
answers = [old, new, new]
pending = ""
end = time.monotonic() + 60
while time.monotonic() < end:
    if not select.select([terminal], [], [], 1)[0]:
        continue
    try:
        text = os.read(terminal, 4096).decode(errors="replace")
    except OSError:
        break
    if not text:
        break
    said += text
    pending += text
    if pending.rstrip().endswith("assword:") and answers:
        time.sleep(0.5)
        os.write(terminal, (answers.pop(0) + "\n").encode())
        pending = ""
else:
    os.kill(pid, 9)
_, status = os.waitpid(pid, 0)
print("passwd said:", repr(said), "status", status)
print("changed" if not answers and status == 0 else "not changed")
