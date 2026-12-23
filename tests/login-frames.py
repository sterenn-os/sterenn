#!/usr/bin/env python3
"""Screenshots of the login screen as fast as QEMU takes them, around an
action (a click or a key), and where the login screen's panel stands in each.

Picking another account, or checking a password, must not move the panel:
the password field (and the avatars, while a password was checked) went away
a moment, so the panel got shorter and moved, then came back.

The panel is the 866-pixel-wide box in the middle of the screen. Its top and
bottom are the rows where the screen gets darker (top) or lighter (bottom)
across most of its width, so that what is inside it (text, pictures, lines)
does not count.

Usage: tests/login-frames.py <QMP socket> <work dir> <strip.png> <seconds> <action>
  action: click:<x>,<y> (on the 1920 x 1080 screen, through a virtio tablet)
          or key:<QEMU key code> (ret: Enter)
Prints one line per place the panel took ("<ms after the action> <top>
<bottom>", or "none" when no panel was found), then "moves <n>": how many
times it went from one place to another, and "changed yes|no": whether the
right half of the panel (the account, the field, the avatars, not the clock)
looks different at the end, so that an action that missed is seen. The strip
shows the panel in the first frame, in the first frame of each move and in
the last frame.
"""
import json
import socket
import sys
import time
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageFont

PANEL_WIDTH = 866
# Rows changing by this much (in one color) are an edge of the panel...
STEP = 20
# ...when this share of the panel's width changes at once
SHARE = 0.6
# A row moved by a fraction of a pixel may show one pixel up or down
SLACK = 1
# The action changed the screen when this share of the right half of the
# panel changed by more than STEP (another name and selection: about 1 %)
CHANGED = 0.002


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

    def events(self, *events):
        self.command("input-send-event", events=list(events))


def prepare(qmp, action):
    """For a click, the pointer on its target first (a hover does not move the panel)."""
    kind, _, value = action.partition(":")
    if kind == "click":
        x, y = (int(v) for v in value.split(","))
        qmp.events(
            {"type": "abs", "data": {"axis": "x", "value": x * 32767 // 1919}},
            {"type": "abs", "data": {"axis": "y", "value": y * 32767 // 1079}},
        )
        time.sleep(0.5)
    elif kind != "key":
        sys.exit(f"unknown action: {action}")


def act(qmp, action):
    """Runs the action. Returns when QEMU has sent it to the system."""
    kind, _, value = action.partition(":")
    if kind == "click":
        for down in (True, False):
            qmp.events({"type": "btn", "data": {"down": down, "button": "left"}})
            time.sleep(0.05)
    else:
        qmp.command("send-key", keys=[{"type": "qcode", "data": value}])


def edge_rows(changed, rows):
    """The row where the most of the width changed, if enough of it did."""
    # One column: the share of each row that changed
    shares = changed.resize((1, rows), Image.Resampling.BOX).tobytes()
    best = max(range(rows), key=lambda y: shares[y])
    return best if shares[best] >= SHARE * 255 else None


def panel(path):
    """The panel's top and bottom rows in a screenshot, or None."""
    image = Image.open(path)
    left = (image.width - PANEL_WIDTH) // 2
    # Inside the panel, away from its rounded corners. One column out of 8 is
    # enough for rows across it, and quick enough to keep up with QEMU
    band = image.crop((left + 30, 0, left + PANEL_WIDTH - 30, image.height))
    band = band.resize((band.width // 8, band.height), Image.Resampling.NEAREST).convert("RGB")
    width, height = band.size
    above = band.crop((0, 0, width, height - 1))
    below = band.crop((0, 1, width, height))

    def steps(first, second):
        # Rows whose next row is darker (or lighter) by STEP in a color
        diff = ImageChops.subtract(first, second)
        masks = [c.point(lambda v: 255 if v >= STEP else 0) for c in diff.split()]
        return ImageChops.lighter(ImageChops.lighter(masks[0], masks[1]), masks[2])

    top = edge_rows(steps(above, below), height - 1)
    bottom = edge_rows(steps(below, above), height - 1)
    if top is None or bottom is None or bottom <= top:
        return None
    return top + 1, bottom


def changed(first, last):
    """Whether the right half of the panel looks different at the end."""
    left = first.width // 2
    box = (left, 0, left + PANEL_WIDTH // 2, first.height)
    diff = ImageChops.difference(first.crop(box), last.crop(box)).convert("L")
    moved = diff.point(lambda v: 255 if v > STEP else 0).histogram()[255]
    return moved > CHANGED * diff.width * diff.height


def same_place(a, b):
    if a is None or b is None:
        return a is b
    return all(abs(x - y) <= SLACK for x, y in zip(a, b))


def strip(shots, output):
    """The panel in each frame given, side by side, with its time."""
    places = [p for _, p, _ in shots if p is not None]
    top = max(min(p[0] for p in places) - 24, 0) if places else 0
    bottom = max(p[1] for p in places) + 24 if places else 1080
    try:
        font = ImageFont.load_default(size=22)
    except TypeError:  # Pillow before 10.1: one size
        font = ImageFont.load_default()
    crops = []
    for ms, _, image in shots:
        left = (image.width - PANEL_WIDTH) // 2 - 16
        crop = image.crop((left, top, left + PANEL_WIDTH + 32, min(bottom, image.height)))
        label = "before" if ms is None else f"{ms} ms after"
        if ms is not None and ms == shots[-1][0] and len(shots) > 1:
            label += " (last)"
        ImageDraw.Draw(crop).text((12, 6), label, fill=(255, 255, 255), font=font)
        crops.append(crop)
    gap = 16
    sheet = Image.new(
        "RGB",
        (sum(c.width for c in crops) + gap * (len(crops) - 1), max(c.height for c in crops)),
        (12, 18, 38),
    )
    x = 0
    for crop in crops:
        sheet.paste(crop, (x, 0))
        x += crop.width + gap
    sheet.save(output)


def main():
    qmp_path, work, output, seconds, action = sys.argv[1:6]
    work = Path(work)
    work.mkdir(parents=True, exist_ok=True)
    qmp = Qmp(qmp_path)

    def frame(name):
        path = work / f"{name}.ppm"
        qmp.command("screendump", filename=str(path))
        return path

    # The frame before the action, then as many as QEMU takes: each one is
    # read and dropped at once (a screenshot is 6 MB), but the first one of
    # each place
    prepare(qmp, action)
    before = frame("before")
    places = [panel(before)]
    shots = [(None, places[0], Image.open(before).convert("RGB"))]
    before.unlink()
    print(f"before {places[0][0]} {places[0][1]}" if places[0] else "before none")
    act(qmp, action)
    start = time.monotonic()
    count = 0
    while time.monotonic() - start < float(seconds):
        path = frame(f"{count:04d}")
        ms = int((time.monotonic() - start) * 1000)
        place = panel(path)
        count += 1
        if not same_place(place, places[-1]):
            places.append(place)
            shots.append((ms, place, Image.open(path).convert("RGB")))
            print(f"{ms} {place[0]} {place[1]}" if place else f"{ms} none")
        path.unlink()
    print(f"frames {count} in {seconds} s")
    # The last frame, to see what the action did
    last = frame("last")
    ms = int((time.monotonic() - start) * 1000)
    shots.append((ms, panel(last), Image.open(last).convert("RGB")))
    last.unlink()
    strip(shots, output)
    print(f"moves {len(places) - 1}")
    print(f"changed {'yes' if changed(shots[0][2], shots[-1][2]) else 'no'}")


if __name__ == "__main__":
    main()
