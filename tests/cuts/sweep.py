#!/usr/bin/python3
"""What GRUB would find after a cut at each moment of a recording: the disk is
put back write after write, and each time something changed on the EFI partition
or on /boot, both are read with GRUB's own code (boot_view.py).

  sweep.py <log> <base disk> <work folder> <from> <to> [<random cuts for each epoch>]

A line for each thing seen that differs from the one before, then the list of
the moments to start a machine from: "start <name> <entry> <seed or none>".
"""
import hashlib
import json
import os
import shutil
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from writes import DISCARD, Log  # noqa: E402

log_path, base, work, first, last = sys.argv[1:4] + [int(number) for number in sys.argv[4:6]]
draws = int(sys.argv[6]) if len(sys.argv) > 6 else 2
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


def grub(path):
    for folder, part in zip(folders, ("gpt2", "gpt1")):
        subprocess.run(["grub-mount", "-r", f"loop0,{part}", path, folder], check=False)
    try:
        seen = subprocess.run(
            [sys.executable, "-I", os.path.join(os.path.dirname(os.path.abspath(__file__)), "boot_view.py"), *folders],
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


def look(path, entry, seed):
    global before, views
    views += 1
    found = grub(path)
    line = json.dumps(short(found), sort_keys=True)
    name = known.get(line)
    if name is None:
        name = known[line] = f"v{len(known) + 1}"
        print(f"{name} first at {entry} seed {seed}: {json.dumps(short(found), indent=1)}", flush=True)
        print(f"start {name} {entry} {seed}", flush=True)
    if name != before:
        print(f"at {entry} seed {seed}: {name}", flush=True)
    before = name


look(disk, first, "none")
at = first
for end in [end for end in log.epochs() if first < end <= last]:
    if touched(at, end):
        if end - at > 2:
            for seed in range(1, draws + 1):
                copy(disk, other)
                log.put(other, at, end - 1, seed + 1000 * (at % 1000))
                look(other, end - 1, seed + 1000 * (at % 1000))
        log.put(disk, at, end)
        look(disk, end, "none")
    else:
        log.put(disk, at, end)
    at = end
print(f"{views} views of {len(known)} kinds, {last - first} writes")
for path in (disk, other):
    if os.path.exists(path):
        os.remove(path)
