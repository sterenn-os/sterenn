#!/usr/bin/python3
"""What GRUB finds on a disk, read with GRUB's own file system code
(grub-mount, which like GRUB leaves the journal alone): one line of JSON.

  boot_view.py <folder of /boot as grub-mount shows it> <folder of the EFI partition>
"""
import hashlib
import json
import os
import re
import sys


# (a kernel in full when --whole is asked, else 64 pieces of it)
WHOLE = "--whole" in sys.argv


def digest(path):
    found = hashlib.sha256()
    try:
        size = os.path.getsize(path)
        with open(path, "rb") as file:
            if WHOLE or size < 1 << 20:
                while block := file.read(1 << 20):
                    found.update(block)
            else:
                for piece in range(64):
                    file.seek((size - 4096) * piece // 63)
                    found.update(file.read(4096))
    except OSError as error:
        return f"unreadable ({error.strerror})"
    return found.hexdigest()[:12]


def entry(boot, folder, name):
    path = os.path.join(folder, name)
    try:
        with open(path, "rb") as file:
            text = file.read().decode("utf-8", "replace")
    except OSError as error:
        return {"name": name, "fault": f"unreadable ({error.strerror})"}
    fields = dict(line.split(None, 1) for line in text.splitlines() if len(line.split(None, 1)) == 2)
    found = {"name": name, "title": fields.get("title", ""), "text": hashlib.sha256(text.encode()).hexdigest()[:8]}
    link = re.search(r"ostree=(\S+)", fields.get("options", ""))
    found["ostree"] = link[1] if link else None
    for key in ("linux", "initrd"):
        file = fields.get(key, "")
        # (paths from the partition's top, or from the system's)
        places = [boot + file, boot + file.removeprefix("/boot")]
        place = next((place for place in places if file and os.path.isfile(place)), None)
        found[key] = f"{os.path.getsize(place)} {digest(place)}" if place else f"missing: {file}"
    return found


def view(boot, esp):
    found = {"loader": None, "entries": [], "others": [], "esp": {}}
    loader = os.path.join(boot, "loader")
    try:
        found["loader"] = [name for name in sorted(os.listdir(boot)) if name.startswith("loader.")]
        names = sorted(os.listdir(os.path.join(loader, "entries")))
    except OSError as error:
        found["fault"] = f"no list of the versions ({error.strerror})"
        names = []
    entries = [name for name in names if name.endswith(".conf")]
    found["others"] = [name for name in names if not name.endswith(".conf")]
    # (the highest number starts by itself)
    number = lambda name: [int(part) for part in re.findall(r"\d+", name)] or [0]
    for name in sorted(entries, key=number, reverse=True):
        found["entries"].append(entry(boot, os.path.join(loader, "entries"), name))
    for name in ("grub2/grub.cfg", "grub2/user.cfg"):
        path = os.path.join(boot, name)
        found[name] = digest(path) if os.path.exists(path) else None
    for folder, _, files in os.walk(esp):
        for name in files:
            path = os.path.join(folder, name)
            found["esp"][os.path.relpath(path, esp)] = digest(path)
    return found


print(json.dumps(view(sys.argv[1], sys.argv[2]), sort_keys=True))
