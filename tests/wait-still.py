#!/usr/bin/env python3
"""Waits until a window has opened on the virtual machine's screen and the
screen stands still.

For the desktop tour, between starting a program and its screenshot. A
window shows within a second or two and most pages are filled soon after, so
this waits for that rather than for a fixed time:
- for a window to show: a large change since the first frame, taken as the
  program starts;
- then for the screen to stand still for <still> seconds;
- and for <least> seconds in all, for what a page reads a little late.
After <most> seconds it stops waiting, for a screen that keeps moving or a
window that did not show.

Changes are looked for between the top panel (its clock) and the dock (the
app's running dot). A change of NOISE pixels or less does not count: a
blinking text cursor is smaller. A few frames a second are enough, and leave
the processor to the virtual machine.

Usage: tests/wait-still.py <QMP socket> <work dir> <least> <still> <most>
Prints "still after <s> s (window shown at <s> s, last change at <s> s)",
"not still after <s> s (...)" or "no window after <s> s".
"""
import json
import socket
import sys
import time
from pathlib import Path

from PIL import Image, ImageChops

# Rows of the panel at the top, and of the dock at the bottom
PANEL = 48
DOCK = 120
# Pixels (at half size) that must change for the screen to have moved: a
# caption is several hundred, a text cursor under ten
NOISE = 16
# Pixels (at half size) that must differ from the first frame for a window to
# be there: the smallest window of the tour is tens of thousands
WINDOW = 4000
# A change of a pixel smaller than this (in one color) does not count
STEP = 24
# Seconds between two frames
PAUSE = 0.25


class Qmp:
    """QEMU's machine protocol: one command at a time, events skipped."""

    def __init__(self, path):
        self.sock = socket.socket(socket.AF_UNIX)
        self.sock.connect(path)
        self.reader = self.sock.makefile("rb")
        self.read()  # the greeting
        self.command("qmp_capabilities")

    def read(self):
        line = self.reader.readline()
        if not line:
            sys.exit("QEMU closed the QMP connection")
        return json.loads(line)

    def command(self, name, **arguments):
        message = {"execute": name}
        if arguments:
            message["arguments"] = arguments
        self.sock.sendall(json.dumps(message).encode() + b"\n")
        while True:
            reply = self.read()
            if "error" in reply:
                sys.exit(f"QMP {name}: {reply['error']}")
            if "return" in reply:
                return reply["return"]


def changed(first, second):
    """How many pixels differ between two images of the same size."""
    diff = ImageChops.difference(first, second).convert("L")
    return diff.point(lambda v: 255 if v >= STEP else 0).histogram()[255]


def main():
    qmp_path, work = sys.argv[1:3]
    least, still, most = (float(value) for value in sys.argv[3:6])
    work = Path(work)
    work.mkdir(parents=True, exist_ok=True)
    qmp = Qmp(qmp_path)
    path = work / "still.ppm"

    def frame():
        # Read and dropped at once (a screenshot is 6 MB); between the panel
        # and the dock, at half size
        qmp.command("screendump", filename=str(path))
        image = Image.open(path).convert("RGB")
        path.unlink()
        return image.crop((0, PANEL, image.width, image.height - DOCK)).reduce(2)

    start = time.monotonic()
    first = frame()
    known = first
    shown = None
    last_change = 0.0
    while True:
        time.sleep(PAUSE)
        image = frame()
        now = time.monotonic() - start
        if changed(known, image) > NOISE:
            last_change = now
            known = image
        if shown is None and changed(first, image) > WINDOW:
            shown = now
        if shown is not None and now >= least and now - last_change >= still:
            print(
                f"still after {now:.1f} s (window shown at {shown:.1f} s, "
                f"last change at {last_change:.1f} s)"
            )
            return
        if now >= most:
            if shown is None:
                print(f"no window after {now:.1f} s")
            else:
                print(
                    f"not still after {now:.1f} s (window shown at {shown:.1f} s, "
                    f"last change at {last_change:.1f} s)"
                )
            return


if __name__ == "__main__":
    main()
