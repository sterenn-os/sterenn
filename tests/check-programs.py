#!/usr/bin/env python3
"""The protections that the compiler and the linker give our programs, in a
published image: each is placed at random in memory, its tables become
read-only before it starts, no memory is both written and run, and it takes no
library from a folder of its own.

Usage: check-programs.py <folder>    ELF files, taken from the image
       check-programs.py --self-test (needs gcc)
Needs: readelf (binutils).
"""
import re
import subprocess
import sys
import tempfile
from pathlib import Path


def read(program):
    """What readelf says of its header, its segments and its links"""
    # (its warnings on build notes say nothing here)
    return subprocess.run(["readelf", "-W", "-h", "-l", "-d", str(program)], capture_output=True, text=True,
                          check=True).stdout


def faults(said):
    segments = dict(re.findall(r"^ +(GNU_RELRO|GNU_STACK) .*? (R[W ][E ]) +0x", said, re.M))
    linked = "Dynamic section" in said
    found = {
        "is not placed at random (PIE)": not re.search(r"^ +Type: +DYN ", said, re.M),
        "keeps its tables writable (RELRO)": "GNU_RELRO" not in segments,
        "links its functions as it runs (BIND_NOW)": linked and not re.search(r"\b(BIND_NOW|Flags: .*\bNOW)\b", said),
        "runs what is on its stack": "GNU_STACK" not in segments or "E" in segments["GNU_STACK"],
        "has memory both written and run": re.search(r"^ +LOAD .* RWE +0x", said, re.M),
        "changes its own code as it starts (TEXTREL)": "TEXTREL" in said,
        "takes libraries from a folder of its own (RPATH)": re.search(r"\((RPATH|RUNPATH)\)", said),
    }
    return [fault for fault, there in found.items() if there]


def programs(folder):
    for path in sorted(folder.rglob("*")):
        if path.is_file() and not path.is_symlink():
            with path.open("rb") as file:
                if file.read(4) == b"\x7fELF":
                    yield path


def self_test():
    good = ["-pie", "-fPIE", "-Wl,-z,relro,-z,now"]
    with tempfile.TemporaryDirectory() as made:
        source = Path(made, "a.c")
        source.write_text("int main(void) { return 0; }\n", encoding="utf-8")
        for flags, wrong in ((good, 0), (["-no-pie", *good[2:]], 1), (["-pie", "-fPIE", "-Wl,-z,norelro,-z,now"], 1),
                             (["-pie", "-fPIE", "-Wl,-z,relro,-z,lazy"], 1), ([*good, "-Wl,-z,execstack"], 1),
                             ([*good, "-Wl,-rpath,/tmp"], 1)):
            subprocess.run(["gcc", *flags, "-o", f"{made}/a", str(source)], check=True)
            found = faults(read(f"{made}/a"))
            assert len(found) == wrong, (flags, found)
    print("check-programs.py: self-test OK")


def main():
    if sys.argv[1:] == ["--self-test"]:
        return self_test()
    seen, wrong = 0, 0
    for program in programs(Path(sys.argv[1])):
        seen += 1
        for fault in faults(read(program)):
            wrong += 1
            print(f"::error::{program.name} {fault}")
    print(f"{seen} programs, {wrong} problem(s)")
    return wrong > 0 or seen < 10


if __name__ == "__main__":
    sys.exit(main())
