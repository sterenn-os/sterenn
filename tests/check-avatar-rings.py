#!/usr/bin/env python3
"""Checks that a selected account picture's ring is round and centered on it.

Account pictures are discs, the one picked outlined by a 2 px ring in the
accent color: on the login screen (a ring 2 px outside the picture) and in
Parental controls' "Add a child account" (a ring over the picture's edge).
A picture drawn half a pixel off puts its ring a pixel beside it
(build_files/first_steps/src/whole_pixels.rs).

In each screenshot below, the ring is the hollow, square-sized patch of the
accent color. It must be:
- As wide as it is high, and as thick on each side.
- Round: each of its pixels lies at most its radius from its middle (the
  corners of a rounded square lie further out), all around.
- Centered: just outside it, left and right look alike, and top and bottom
  too (a ring a pixel off leaves a line of the picture on one side).

Usage: tests/check-avatar-rings.py <screenshot dir>
Exits 1 when a screenshot lacks its ring or the ring is off.
"""
import math
import sys
from pathlib import Path

from PIL import Image

ACCENT = (79, 141, 255)
SHOTS = ["09-login-users.png", "09-parental-add-child.png"]


def accent_mask(image):
    width, height = image.size
    pixels = image.load()
    near = lambda p: all(abs(p[i] - ACCENT[i]) <= 24 for i in range(3))
    return {(x, y) for y in range(height) for x in range(width) if near(pixels[x, y])}


def rings(mask):
    """The hollow, nearly square patches of the accent color, 30 to 90 px"""
    seen, found = set(), []
    for start in mask:
        if start in seen:
            continue
        patch, todo = [], [start]
        seen.add(start)
        while todo:
            x, y = todo.pop()
            patch.append((x, y))
            for dx in (-1, 0, 1):
                for dy in (-1, 0, 1):
                    n = (x + dx, y + dy)
                    if n in mask and n not in seen:
                        seen.add(n)
                        todo.append(n)
        xs = [p[0] for p in patch]
        ys = [p[1] for p in patch]
        box = (min(xs), min(ys), max(xs) + 1, max(ys) + 1)
        w, h = box[2] - box[0], box[3] - box[1]
        if 30 <= w <= 90 and abs(w - h) <= 3 and len(patch) < 0.35 * w * h:
            found.append((box, patch))
    return found


def check(image, mask, box, patch):
    """What is wrong with the ring in `box`, empty when nothing"""
    x0, y0, x1, y1 = box
    w, h = x1 - x0, y1 - y0
    pixels = image.load()
    problems = []
    if w != h:
        problems.append(f"{w}x{h} px, not round")
    cx, cy = (x0 + x1) // 2, (y0 + y1) // 2

    def run(points):
        count = 0
        for p in points:
            if p not in mask:
                break
            count += 1
        return count

    sides = {
        "left": run((x, cy) for x in range(x0, x1)),
        "right": run((x, cy) for x in range(x1 - 1, x0, -1)),
        "top": run((cx, y) for y in range(y0, y1)),
        "bottom": run((cx, y) for y in range(y1 - 1, y0, -1)),
    }
    if len(set(sides.values())) != 1:
        problems.append(f"uneven ring {sides}")
    # Round: no pixel further than the radius, and pixels all around
    radius = w / 2
    middle = ((x0 + x1) / 2, (y0 + y1) / 2)
    farthest = 0.0
    sectors = set()
    for x, y in patch:
        dx, dy = x + 0.5 - middle[0], y + 0.5 - middle[1]
        farthest = max(farthest, math.hypot(dx, dy))
        sectors.add(int((math.atan2(dy, dx) + math.pi) / (2 * math.pi) * 16) % 16)
    if farthest > radius + 0.5:
        problems.append(f"a pixel {farthest:.1f} px from the middle, radius {radius}: not round")
    if len(sectors) < 16:
        problems.append(f"ring broken ({len(sectors)} of 16 sectors)")
    # Centered: what lies just outside it, on opposite sides, looks alike
    def apart(a, b):
        return max(abs(a[i] - b[i]) for i in range(3))

    if apart(pixels[x0 - 1, cy], pixels[x1, cy]) > 40:
        problems.append(f"left {pixels[x0 - 1, cy]} and right {pixels[x1, cy]} differ: off center")
    if apart(pixels[cx, y0 - 1], pixels[cx, y1]) > 40:
        problems.append(f"top {pixels[cx, y0 - 1]} and bottom {pixels[cx, y1]} differ: off center")
    return problems


def main():
    folder = Path(sys.argv[1])
    failed = False
    for name in SHOTS:
        path = folder / name
        if not path.exists():
            # Its step did not run: that step's own check reports it
            print(f"{name}: missing, not checked")
            continue
        image = Image.open(path).convert("RGB")
        mask = accent_mask(image)
        found = rings(mask)
        if len(found) != 1:
            print(f"{name}: {len(found)} ring(s) of a picked picture, 1 expected")
            failed = True
            continue
        box, patch = found[0]
        problems = check(image, mask, box, patch)
        x0, y0, x1, y1 = box
        state = "; ".join(problems) if problems else "round and centered"
        print(f"{name}: ring {x1 - x0}x{y1 - y0} px at {x0},{y0}: {state}")
        failed |= bool(problems)
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
