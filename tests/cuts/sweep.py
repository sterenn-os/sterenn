#!/usr/bin/python3
"""What GRUB would find after a cut at each moment of a recording: the disk is
put back write after write, and each time something changed on the EFI partition
or on /boot, both are read with GRUB's own code (boot_view.py).

  sweep.py <log> <base disk> <work folder> <from> <to> <draws> <more draws> [<ticks>]

Between two flushes, a part of the writes is lost at random: <draws> times, and
<more draws> where what GRUB finds changes, with the time between these flushes
(ticks.py). A line for each thing seen that differs from the one before, then
the moments to start a machine from: "start <name> <entry> <seed or none>".
"""
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from writes import DISCARD, Log  # noqa: E402

log_path, base, work, first, last = sys.argv[1:4] + [int(number) for number in sys.argv[4:6]]
draws, more = int(sys.argv[6]), int(sys.argv[7])
ticks = [line.split() for line in open(sys.argv[8])] if len(sys.argv) > 8 else []
log = Log(log_path)
last = min(last, len(log.entries))
table = json.loads(subprocess.check_output(["sfdisk", "--json", base]))["partitiontable"]["partitions"]
parts = [(part["start"] * 512, (part["start"] + part["size"]) * 512) for part in table[:2]]
disk, other = os.path.join(work, "sweep.raw"), os.path.join(work, "sweep-random.raw")
folders = [os.path.join(work, name) for name in ("grub-boot", "grub-esp")]
for folder in folders:
    os.makedirs(folder, exist_ok=True)


FUSERMOUNT = shutil.which("fusermount3") or "fusermount"


def copy(source, target):
    subprocess.run(["cp", "--reflink=always", source, target], check=True)


def moment(entry):
    """When this entry was written, in seconds."""
    at = log.entries[entry][3]
    return next((float(time) for time, size in ticks if int(size) > at), 0.0)


def grub(path, whole=False):
    for folder, part in zip(folders, ("gpt2", "gpt1")):
        subprocess.run(["grub-mount", "-r", f"loop0,{part}", path, folder], check=False)
    try:
        seen = subprocess.run(
            [sys.executable, "-I", os.path.join(os.path.dirname(os.path.abspath(__file__)), "boot_view.py"), *folders]
            + (["--whole"] if whole else []),
            capture_output=True, text=True, timeout=120)
        return json.loads(seen.stdout) if seen.returncode == 0 else {"fault": seen.stderr[-300:]}
    except subprocess.TimeoutExpired:
        return {"fault": "reading never ends"}
    finally:
        for folder in folders:
            subprocess.run([FUSERMOUNT, "-u", folder], check=False, stderr=subprocess.DEVNULL)


def short(seen):
    """The view in a line: what starts by itself, then the other versions."""
    lines = [f"{entry.get('title', '?')} | {entry.get('ostree')} | linux {entry.get('linux')} | initrd {entry.get('initrd')}"
             + (f" | {entry['fault']}" if "fault" in entry else "") for entry in seen.get("entries", [])]
    esp = hashlib.sha256(json.dumps(seen.get("esp"), sort_keys=True).encode()).hexdigest()[:8]
    return {"loader": seen.get("loader"), "fault": seen.get("fault"), "entries": lines, "others": seen.get("others"),
            "grub.cfg": seen.get("grub2/grub.cfg"), "user.cfg": seen.get("grub2/user.cfg"), "esp": f"{len(seen.get('esp', {}))} files {esp}"}


def touched(start, end):
    return any(length and not flags & DISCARD and any(at < stop and at + length > begin for begin, stop in parts)
               for at, length, flags, _ in log.entries[start:end])


copy(base, disk)
log.put(disk, 0, first)
known, before, views = {}, None, 0


def starts(found):
    """Whether GRUB has a version to start, with the files that it had when written."""
    entry = (found.get("entries") or [{}])[0]
    return all(entry.get(key) in files for key in ("linux", "initrd"))


def look(path, entry, seed):
    global before, views
    views += 1
    found = grub(path)
    for one in found.get("entries", []) if seed == "none" else []:
        files.update(one.get(key) for key in ("linux", "initrd") if re.match(r"\d+ [0-9a-f]{12}$", one.get(key) or ""))
    line = json.dumps(short(found), sort_keys=True)
    name = known.get(line)
    if name is None:
        name = known[line] = f"v{len(known) + 1}"
        print(f"{name} first at {entry} seed {seed}: {json.dumps(short(found), indent=1)}", flush=True)
        print(f"start {name} {entry} {seed}", flush=True)
    if name != before:
        print(f"at {entry} seed {seed}: {name}", flush=True)
    before = name
    return name, starts(found)


def lose(at, end, seeds):
    """The cuts between two flushes, each with its own writes lost."""
    bad = []
    for seed in seeds:
        copy(disk, other)
        log.put(other, at, end - 1, seed + 1000 * (at % 1000))
        name, good = look(other, end - 1, seed + 1000 * (at % 1000))
        if not good:
            bad.append((name, seed + 1000 * (at % 1000)))
    return bad


files, none = set(), 0
name, _ = look(disk, first, "none")
at = first
for end in [end for end in log.epochs() if first < end <= last]:
    if not touched(at, end):
        log.put(disk, at, end)
        at = end
        continue
    held, ready = (os.path.join(work, f"sweep-{name}.raw") for name in ("before", "after"))
    copy(disk, held)
    log.put(disk, at, end)
    after, good = look(disk, end, "none")
    if not good:
        print(f"NOTHING TO START after the flush at {end}")
    if end - at > 2:
        copy(disk, ready)
        copy(held, disk)
        bad = lose(at, end, range(1, draws + 1))
        tried = draws
        if after != name or bad:
            tried += more
            bad += lose(at, end, range(draws + 1, tried + 1))
        copy(ready, disk)
        if after != name or bad:
            print(f"from {name} to {after}, writes {at} to {end}, {moment(end - 1) - moment(at):.3f} s: "
                  f"nothing to start in {len(bad)} cuts of {tried}", flush=True)
        for place, seed in bad[:2]:
            none += 1
            print(f"start none-{none} {end - 1} {seed}", flush=True)
    name, at = after, end
print(f"{views} views of {len(known)} kinds, {last - first} writes")
for path in [disk, other] + [os.path.join(work, f"sweep-{name}.raw") for name in ("before", "after")]:
    if os.path.exists(path):
        os.remove(path)
