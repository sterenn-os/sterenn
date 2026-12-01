#!/usr/bin/env python3
"""Screenshots as fast as QEMU takes them while a window opens, and when the
window changed once it showed.

The toolbox of Sterenn OS Tools said one thing, then another, in its tiles as
it read them (rpm-ostree, flatpak, fwupd... take a moment). Opened again, it
shows what its tiles said the last time from its first frame, so it must not
change once shown (unless something changed in the meantime).

The caller opens the window a moment after this starts. Changes are looked
for between the top panel (its clock) and the dock (the app's running dot).
A frame is a new state when more than NOISE pixels changed since the state
before. The first new state is the window showing; it may take a few frames
to draw. A change that comes after the window stood still for STILL ms is
"late": what people see change once the window is there.

Usage: tests/window-frames.py <QMP socket> <work dir> <strip.png> <seconds>
Prints one line per state after the window showed ("<ms after it showed>
<changed pixels>"), then "late changes <n>" ("shown none" when the window did
not show). The strip shows the window in each state, side by side.
"""
import json
import socket
import sys
import time
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageFont

# Rows of the panel at the top, and of the dock at the bottom
PANEL = 48
DOCK = 120
# Pixels (at half size) that must change for a new state: a caption is
# several hundred
NOISE = 16
# A change of a pixel smaller than this (in one color) does not count
STEP = 24
# How long the window stands still before a change counts as late (ms)
STILL = 300
# States shown in the strip, at most
STRIP = 8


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


def strip(states, box, output):
    """The window in each state given, two by two, with its time."""
    try:
        font = ImageFont.load_default(size=22)
    except TypeError:  # Pillow before 10.1: one size
        font = ImageFont.load_default()
    left, top, right, bottom = box
    crops = []
    for label, image in states:
        crop = image.crop((max(left - 16, 0), max(top - 16, 0), right + 16, bottom + 16))
        draw = ImageDraw.Draw(crop)
        draw.rectangle((0, 0, 300, 34), fill=(12, 18, 38))
        draw.text((10, 5), label, fill=(255, 255, 255), font=font)
        crops.append(crop)
    gap = 16
    width, height = crops[0].size
    rows = (len(crops) + 1) // 2
    sheet = Image.new(
        "RGB",
        (width * min(len(crops), 2) + gap, height * rows + gap * (rows - 1)),
        (12, 18, 38),
    )
    for i, crop in enumerate(crops):
        sheet.paste(crop, ((i % 2) * (width + gap), (i // 2) * (height + gap)))
    sheet.save(output)


def main():
    qmp_path, work, output, seconds = sys.argv[1:5]
    work = Path(work)
    work.mkdir(parents=True, exist_ok=True)
    qmp = Qmp(qmp_path)
    count = 0

    def frame():
        # Read and dropped at once (a screenshot is 6 MB)
        nonlocal count
        path = work / f"window-{count:04d}.ppm"
        count += 1
        qmp.command("screendump", filename=str(path))
        image = Image.open(path).convert("RGB")
        path.unlink()
        return image

    start = time.monotonic()
    first = frame()
    band = (0, PANEL, first.width, first.height - DOCK)

    def small(image):
        return image.crop(band).reduce(2)

    # (ms since the start, changed pixels, image) of each state
    states = [(0, 0, first)]
    known = small(first)
    image = first
    while time.monotonic() - start < float(seconds):
        image = frame()
        ms = int((time.monotonic() - start) * 1000)
        now = small(image)
        pixels = changed(known, now)
        if pixels > NOISE:
            states.append((ms, pixels, image))
            known = now
    print(f"frames {count} in {seconds} s")
    if len(states) < 2:
        print("shown none")
        return
    shown = states[1][0]
    print(f"shown {shown} ms after the start")
    late = 0
    for (before, _, _), (ms, pixels, _) in zip(states[1:], states[2:]):
        if ms - before >= STILL:
            late += 1
        print(f"{ms - shown} {pixels}")
    # The window: where the last frame differs from the first
    diff = ImageChops.difference(first.crop(band), image.crop(band)).convert("L")
    box = diff.point(lambda v: 255 if v >= STEP else 0).getbbox() or (0, 0, *first.size)
    box = (box[0], box[1] + PANEL, box[2], box[3] + PANEL)
    shots = [
        ("shown" if ms == shown else f"{ms - shown} ms after", image)
        for ms, _, image in states[1:]
    ]
    if len(shots) > STRIP:
        shots = shots[:1] + shots[-(STRIP - 1) :]
    strip(shots, box, output)
    print(f"late changes {late}")


if __name__ == "__main__":
    main()
