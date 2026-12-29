#!/usr/bin/env python3
"""Starts a program in a COSMIC session and waits for its window.

Usage, in the machine, as the account of the session and with its settings:
    windows.py <seconds> <seconds more> <command> [arguments...]
Prints, in JSON: whether a new window came (`window`, its app's name and its
title), after how long (`after`), the processor time that the command had
used by then in milliseconds (`cpu`), and once the seconds more are over,
whether a new window is still there (`stays`). The program goes on.

The compositor tells of each window that has drawn its first picture
(ext_foreign_toplevel_list_v1).
"""
import json
import os
import select
import socket
import struct
import subprocess
import sys
import time

LIST = "ext_foreign_toplevel_list_v1"
REGISTRY, CALLBACK, WINDOWS = 2, 3, 4


def text(value):
    data = value.encode() + b"\0"
    return struct.pack("<I", len(data)) + data + bytes(-len(data) % 4)


class Windows:
    """The windows of the session, from its Wayland socket"""

    def __init__(self):
        self.socket = socket.socket(socket.AF_UNIX)
        self.socket.connect(os.path.join(os.environ["XDG_RUNTIME_DIR"], os.environ["WAYLAND_DISPLAY"]))
        self.data = b""
        self.open = {}
        self.bound = self.answered = False
        self.ask(1, 1, struct.pack("<I", REGISTRY))
        self.wait_answer()
        if not self.bound:
            sys.exit(f"the compositor has no {LIST}")
        self.wait_answer()

    def ask(self, target, request, arguments):
        self.socket.sendall(struct.pack("<II", target, (len(arguments) + 8) << 16 | request) + arguments)

    def wait_answer(self):
        """Everything that the compositor has to say for now"""
        self.answered = False
        self.ask(1, 0, struct.pack("<I", CALLBACK))
        while not self.answered:
            self.read(10)

    def read(self, seconds):
        """What the compositor says within so many seconds"""
        if not select.select([self.socket], [], [], max(0, seconds))[0]:
            return
        said = self.socket.recv(65536)
        if not said:
            sys.exit("the session has ended")
        self.data += said
        while len(self.data) >= 8:
            target, size = struct.unpack("<II", self.data[:8])
            size, event = size >> 16, size & 0xFFFF
            if len(self.data) < size:
                return
            self.event(target, event, self.data[8:size])
            self.data = self.data[size:]

    def event(self, target, event, said):
        def word(at=0):
            return said[at + 4:at + 3 + struct.unpack("<I", said[at:at + 4])[0]].decode("utf-8", "replace")
        if target == 1 and event == 0:
            sys.exit(f"the compositor refuses: {said!r}")
        elif target == REGISTRY and event == 0 and word(4) == LIST:
            self.bound = True
            self.ask(REGISTRY, 0, said[:4] + text(LIST) + struct.pack("<II", 1, WINDOWS))
        elif target == CALLBACK:
            self.answered = True
        elif target == WINDOWS and event == 0:
            self.open[struct.unpack("<I", said)[0]] = {"app": "", "title": "", "shown": False}
        elif target in self.open:
            if event == 0:
                del self.open[target]
            elif event == 1:
                self.open[target]["shown"] = True
            elif event in (2, 3):
                self.open[target]["title" if event == 2 else "app"] = word()

    def shown(self, before=()):
        return {number: {key: value[key] for key in ("app", "title")}
                for number, value in self.open.items() if value["shown"] and number not in before}


def used(process):
    """The processor time of a program and of those it waited for, in ms"""
    with open(f"/proc/{process}/stat", encoding="utf-8") as file:
        fields = file.read().rpartition(")")[2].split()
    return sum(map(int, fields[11:15])) * 1000 // os.sysconf("SC_CLK_TCK")


def main():
    if len(sys.argv) < 4:
        sys.exit(__doc__)
    limit, more, command = float(sys.argv[1]), float(sys.argv[2]), sys.argv[3:]
    os.chdir(os.path.expanduser("~"))
    windows = Windows()
    before = set(windows.shown())
    start = time.monotonic()
    # Its words go to the journal, under its name
    words = [word for word in command if not word.startswith("-")]
    name = os.path.basename(words[2 if command[0] == "flatpak" else 0])
    # pylint: disable-next=consider-using-with # it goes on
    program = subprocess.Popen(["systemd-cat", "-t", name, "--", *command], stdin=subprocess.DEVNULL,
                               start_new_session=True)
    while not windows.shown(before) and (left := start + limit - time.monotonic()) > 0:
        windows.read(left)
    said = {"window": next(iter(windows.shown(before).values()), None),
            "after": round(time.monotonic() - start, 1)}
    if program.poll() is None:
        said["cpu"] = used(program.pid)
    end = time.monotonic() + more
    while (left := end - time.monotonic()) > 0:
        windows.read(left)
    said["stays"] = list(windows.shown(before).values())
    print(json.dumps(said), flush=True)


if __name__ == "__main__":
    main()
