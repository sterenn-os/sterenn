#!/usr/bin/python3
"""How long each service takes to stop, from the journal of a virtual machine:
a log out, a restart or a power off waits for the slowest one.
Reads `journalctl -o json` on its standard input. Prints the services that
took 2 seconds or more, the slowest first. One that systemd had to kill at the
end of its time limit is printed with KILLED, and the exit status is then 3.
"""

import json
import sys

SLOW = 2.0
STOPPING = "de5b426a63be47a7b6ac3eaac82e2f6f"
STOPPED = "9d1aaa27d60140bd96365438aad20286"
# Fedora's systemd aborts first, for a trace of what blocked
KILLS = ("timed out. Killing", "timed out. Aborting")

since = {}
took = {}
killed = set()
for line in sys.stdin:
    try:
        entry = json.loads(line)
    except ValueError:
        continue
    # (a unit of a person's session, or of the system)
    unit = entry.get("USER_UNIT") or entry.get("UNIT")
    message = entry.get("MESSAGE")
    if not unit or not isinstance(message, str):
        continue
    key = (entry.get("_UID") if "USER_UNIT" in entry else "", unit)
    now = int(entry["__MONOTONIC_TIMESTAMP"]) / 1e6
    if entry.get("MESSAGE_ID") == STOPPING:
        since[key] = now
    elif entry.get("MESSAGE_ID") == STOPPED and key in since:
        took[key] = max(took.get(key, 0), now - since.pop(key))
    # (only a stop: nobody waits for a service that fails at the start)
    elif key in since and any(text in message for text in KILLS):
        killed.add(key)
# Never said to have stopped: killed once the journal had closed, or after it
for key in killed:
    took.setdefault(key, 0)

print(f"{len(took)} services stopped, {len(killed)} killed")
for key, seconds in sorted(took.items(), key=lambda item: -item[1]):
    if key in killed or seconds >= SLOW:
        print(f"{'KILLED ' if key in killed else ''}{key[1]} {seconds:.1f} s")
sys.exit(3 if killed else 0)
