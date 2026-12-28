#!/usr/bin/env python3
"""The start of each of our windows, against its last value (starts.toml).

Usage: starts.py <file>, with a line for each window, "<name>=<ms> <ms>...",
                 and one for the machine's own speed, "machine=<ms>..."
       starts.py --self-test

Fails over the limit, or more than a fifth over the last value.
"""
import sys
import tomllib
from pathlib import Path
from statistics import median

MORE = 1.2


def compare(known, lines):
    """What each window takes, and what is wrong"""
    times, said, wrong = {}, [], []
    for line in lines:
        name, _, values = line.strip().rpartition("=")
        values = [int(value) for value in values.split() if value.isdigit()]
        if name and len(values) < 3:
            wrong.append(f"{name} did not open")
        elif name:
            times[name] = median(values)
    speed = known["machine"] / times.pop("machine")
    for name, time in times.items():
        time, last = round(time * speed), known["last"].get(name)
        limit = known["own_limit"].get(name, known["limit"])
        said.append(f"{name}: {time} ms (last {last}, limit {limit})")
        if last is None:
            wrong.append(f"{name} has no line in starts.toml: {time} ms")
        elif time > last * MORE:
            wrong.append(f"{name} opens slower: {time} ms, {last} before")
        if time > limit:
            wrong.append(f"{name} is slow: {time} ms, {limit} at most")
    wrong += [f"{name} was not measured" for name in known["last"] if name not in times]
    return said, wrong


def self_test():
    known = {"machine": 700, "limit": 600, "own_limit": {"tour": 900}, "last": {"sky": 400, "tour": 800}}
    good = ["machine=1400 1300 1500", "sky=900 800 810 ? 800", "tour=1600 1600 1700"]
    assert compare(known, good)[1] == []
    for line, times in ((1, "sky=1000 1000 1000"), (2, "tour=1900 1900 1900"), (1, "sky=? ? ? ? 800"), (1, "")):
        changed = [*good]
        changed[line] = times
        assert compare(known, changed)[1], times
    assert len(compare(known, [*good, "new=300 300 300"])[1]) == 1
    print("starts.py: self-test OK")


def main():
    if sys.argv[1:] == ["--self-test"]:
        return self_test()
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    known = tomllib.loads(Path(__file__).with_suffix(".toml").read_text(encoding="utf-8"))
    said, wrong = compare(known, Path(sys.argv[1]).read_text(encoding="utf-8").splitlines())
    print("\n".join(said + wrong))
    return sys.exit(bool(wrong))


if __name__ == "__main__":
    main()
