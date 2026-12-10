"""Where the release wallpapers (release.py) put "Sterenn OS" and their
name: the letters of the horizontal logo, in the bottom right corner, whole
on every common screen shape."""
from pathlib import Path

W, H = 5120, 2880
LOGO = (Path(__file__).parent / "../logo/sterenn-os-logo-horizontal-dark.svg").read_text()
# the horizontal logo's text runs from x 118 to its width less 6, and from
# y 19 to 81, in logo units
TEXT_RIGHT = float(LOGO.split('viewBox="0 0 ')[1].split()[0]) - 6
# COSMIC scales the wallpaper to fill the screen and crops the rest. The name
# of a release wallpaper sits close to the bottom right corner, just above the dock, as far right as
# it can while staying whole on these screen shapes (4:3, 5:4 and 21:9
# screens cut part of it).
RATIOS = {"16:9": 16 / 9, "16:10": 16 / 10, "3:2": 3 / 2}
BOTTOM = 0.075 * H  # from the bottom edge
RIGHT = 20  # from the right edge of the narrowest shape (3:2)


def visible(ratio):
    """The part of the wallpaper (x0, y0, x1, y1) a screen of this ratio shows."""
    w, h = min(W, H * ratio), min(H, W / ratio)
    return (W - w) / 2, (H - h) / 2, (W + w) / 2, (H + h) / 2


def safe_box():
    """The part every ratio in RATIOS shows."""
    boxes = [visible(r) for r in RATIOS.values()]
    return (max(b[0] for b in boxes), max(b[1] for b in boxes),
            min(b[2] for b in boxes), min(b[3] for b in boxes))


# The name: its letters as tall as those of a 559.7 units wide logo drawn
# 760 px wide
NAME_K = 760 / (559.7 - 118)
NAME_WIDTH = (TEXT_RIGHT - 118) * NAME_K
_right, _bottom = safe_box()[2] - RIGHT, H - BOTTOM
NAME_BOX = (_right - NAME_WIDTH, _bottom - 62 * NAME_K, _right, _bottom)
