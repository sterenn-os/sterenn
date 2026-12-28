"""The screen, the mouse and the keyboard of a virtual machine, for a test
that uses it as a person does: it reads the words on the screen (tesseract)
and clicks on them."""
import importlib.util
import os
import subprocess
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from PIL import Image, ImageChops, ImageFilter, ImageOps, ImageStat

TESTS = Path(__file__).resolve().parent.parent
# How much larger the screen is read: tesseract misses letters of 14 px. Each
# size reads a few words that the other misses
SCALES = (2, 3)
# The blue of our main buttons (red, green and blue, the least and the most),
# with dark letters in the dark theme, white ones in the light theme
ACCENT = ((40, 120), (110, 175), (225, 255))
LIGHT_ACCENT = ((15, 50), (55, 85), (180, 215))
# tesseract's name of each language
READS = {
    "de": "deu", "en": "eng", "es": "spa", "fr": "fra", "it": "ita", "nl": "nld", "pl": "pol", "pt_BR": "por",
}
# Seconds between two looks at the screen
PAUSE = 0.4
# Characters that are not a key's name (QEMU's qcodes, a US keyboard)
KEYS = {" ": "spc", ".": "dot", "/": "slash", "-": "minus", ",": "comma", "'": "apostrophe"}
SHIFTED = {":": "semicolon", "_": "minus", "@": "2", "!": "1"}


def script(name):
    """One of the other tests' scripts, as a module."""
    spec = importlib.util.spec_from_file_location(name.replace("-", "_"), TESTS / f"{name}.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


wait_still = script("wait-still")
pictures = script("check-site-pictures")


class Missing(Exception):
    """What a person would look for on the screen does not show."""


def filled(image, color):
    """Where the buttons of a color are, as a mask."""
    masks = [channel.point(lambda v, least=least, most=most: 255 if least <= v <= most else 0)
             for channel, (least, most) in zip(image.split(), color)]
    mask = ImageChops.darker(ImageChops.darker(masks[0], masks[1]), masks[2])
    # The letters filled in, then the thin lines (a window's border) left out
    for size, first, second in ((9, ImageFilter.MaxFilter, ImageFilter.MinFilter),
                                (5, ImageFilter.MinFilter, ImageFilter.MaxFilter)):
        mask = mask.filter(first(size)).filter(second(size))
    # And the letters of a link: a button is higher
    high = mask.reduce(4).point(lambda v: 255 if v > 200 else 0)
    high = high.filter(ImageFilter.MinFilter(5)).filter(ImageFilter.MaxFilter(9)).resize(mask.size)
    return ImageChops.darker(mask, high)


def readable(image):
    """In grey, its main buttons like the rest: tesseract does not read their
    dark letters on blue among light letters on dark, nor the opposite."""
    light = image.convert("L")
    # The windows of the light theme and what is just beside: a wallpaper has
    # the same blue
    window = light.reduce(4).point(lambda v: 255 if v > 150 else 0)
    window = window.filter(ImageFilter.MinFilter(5)).filter(ImageFilter.MaxFilter(17)).resize(light.size)
    # Their edge as the rest: a bright ring reads as letters
    for blue, rest, channel in ((filled(image, ACCENT), 0, "B"),
                                (ImageChops.darker(filled(image, LIGHT_ACCENT), window), 255, "R")):
        light.paste(rest, mask=blue.filter(ImageFilter.MaxFilter(5)))
        light.paste(ImageOps.invert(image.getchannel(channel)), mask=blue.filter(ImageFilter.MinFilter(5)))
    return ImageOps.invert(light)


def tesseract(path, scale, lang, *options):
    """What is written on a picture, line by line: [[(word, box, as read)...]...]"""
    result = subprocess.run(
        ["tesseract", str(path), "-", "-l", READS[lang], "--psm", "11", *options, "tsv"],
        capture_output=True, text=True, check=True, env={**os.environ, "OMP_THREAD_LIMIT": "1"},
    )
    lines = {}
    for row in result.stdout.splitlines()[1:]:
        cells = row.split("\t")
        if len(cells) < 12 or not cells[11].strip():
            continue
        left, top, width, height = (int(cell) // scale for cell in cells[6:10])
        box = (left, top, left + width, top + height)
        # (a word of the screen can be several of ours: "Wi-Fi")
        for word in pictures.words(cells[11]):
            lines.setdefault(tuple(cells[1:5]), []).append((word, box, cells[11]))
    return list(lines.values())


def around(boxes):
    return (min(b[0] for b in boxes), min(b[1] for b in boxes),
            max(b[2] for b in boxes), max(b[3] for b in boxes))


def places(phrase, lines, control=False):
    """Where a phrase shows. First where it is read as is, starts with the same
    capital and is alone on its line, as a button is. A control's name only
    counts with its capital: "Not set up yet" is not "Set up"."""
    want = pictures.words(phrase)
    capital = next((letter.isupper() for letter in phrase if letter.isalpha()), False)
    found = []
    for line in lines:
        # (tesseract can miss a space, or see one more: "Add achild account")
        for size in (len(want), len(want) - 1, len(want) + 1):
            for start in range(len(line) - size + 1 if size else 0):
                part = line[start:start + size]
                read = [word for word, _, _ in part]
                if size == len(want):
                    same_words = pictures.found(phrase, read)
                else:
                    same_words = "".join(read) == "".join(want)
                if not same_words:
                    continue
                same_capital = any(letter.isupper() for letter in part[0][2][:2]) == capital
                # (a button's symbol reads as a digit or two: "Report 7")
                others = [word for word, _, _ in line[:start] + line[start + size:]]
                alone = all(word.isdigit() for word in others)
                if same_capital or not control:
                    rank = (read != want, not same_capital, not alone)
                    found.append((rank, around([box for _, box, _ in part])))
    return [box for _, box in sorted(found)]


class Screen:
    def __init__(self, qmp, lang, folder, shots):
        self.qmp = qmp
        self.lang = lang
        self.folder = Path(folder)
        self.folder.mkdir(parents=True, exist_ok=True)
        self.shots = Path(shots)
        self.shots.mkdir(parents=True, exist_ok=True)
        self.taken = 0
        self.pool = ThreadPoolExecutor(max_workers=2)
        self.last = None
        # A window on a black screen: letters are told from what is around
        # them, as nothing on it differs from the black one
        self.on_black = False

    # --- What it shows

    def frame(self):
        path = self.folder / "frame.ppm"
        self.qmp.command("screendump", filename=str(path))
        image = Image.open(path).convert("RGB")
        path.unlink()
        return image

    def still(self, most=10):
        """The screen once it stands still for a moment."""
        end = time.monotonic() + most
        before = self.frame()
        while True:
            time.sleep(PAUSE)
            now = self.frame()
            if wait_still.changed(before, now) <= wait_still.NOISE or time.monotonic() > end:
                return now
            before = now

    def shot(self, name):
        """Keeps a screenshot, numbered in the order they are taken."""
        self.taken += 1
        self.still().save(self.shots / f"{self.taken:02}-{name}.png")

    def lines(self, image):
        """What is written on it."""
        if self.last and wait_still.changed(self.last[0], image) <= wait_still.NOISE:
            return self.last[1]
        clear = readable(image)
        read = []
        options = ("-c", "thresholding_method=2") if self.on_black else ()
        for scale in SCALES:
            path = self.folder / f"read-{scale}.png"
            clear.resize((clear.width * scale, clear.height * scale), Image.LANCZOS).save(path, compress_level=1)
            read.append(self.pool.submit(tesseract, path, scale, self.lang, *options))
        lines = [line for passed in read for line in passed.result()]
        self.last = (image, lines)
        return lines

    def text(self):
        return " / ".join(" ".join(raw for _, _, raw in line) for line in self.last[1]) if self.last else ""

    def shows(self, phrase, control=False):
        """Whether it shows now."""
        return bool(places(phrase, self.lines(self.still()), control))

    def see(self, *phrases, within=30, control=False):
        """Waits for one of the phrases to show, and gives its box."""
        end = time.monotonic() + within
        while True:
            lines = self.lines(self.still())
            for phrase in phrases:
                found = places(phrase, lines, control)
                if found:
                    return found[0]
            if time.monotonic() > end:
                wanted = "” or “".join(phrases)
                raise Missing(f"“{wanted}” does not show after {within} s. The screen says: {self.text()}")
            time.sleep(PAUSE)

    def reads(self, sentence, within=30):
        """Waits for a sentence that can go over several lines: all of its
        words show."""
        end = time.monotonic() + within
        while True:
            read = {word for line in self.lines(self.still()) for word, _, _ in line}
            missing = [word for word in pictures.words(sentence) if word not in read]
            if not missing:
                return
            if time.monotonic() > end:
                raise Missing(f"“{sentence}” does not show after {within} s, without {missing}. The screen says: {self.text()}")
            time.sleep(PAUSE)

    def light_behind(self, phrase):
        """Whether the window is light around a phrase it shows."""
        left, top, right, bottom = self.see(phrase)
        beside = self.last[0].crop((left - 8, top - 8, right + 8, bottom + 8)).convert("L")
        return ImageStat.Stat(beside).median[0] > 127

    # --- What a person does

    def move(self, x, y):
        size = self.last[0].size if self.last else (1920, 1080)
        self.qmp.command("input-send-event", events=[
            {"type": "abs", "data": {"axis": axis, "value": value * 32767 // (most - 1)}}
            for axis, value, most in (("x", x, size[0]), ("y", y, size[1]))
        ])

    def click_at(self, x, y):
        self.move(x, y)
        time.sleep(0.3)
        for down in (True, False):
            self.qmp.command("input-send-event",
                             events=[{"type": "btn", "data": {"down": down, "button": "left"}}])
            time.sleep(0.1)

    def click(self, phrase, within=30, right=0, up=0, down=0, control=True):
        """Clicks on a phrase, or beside it: so many pixels after its end,
        above or under its middle."""
        left, top, end, bottom = self.see(phrase, within=within, control=control)
        self.click_at(end + right if right else (left + end) // 2, (top + bottom) // 2 - up + down)
        # (what the pointer lights up is read less well)
        time.sleep(0.3)
        self.move(self.last[0].width - 1, self.last[0].height - 1)

    def press(self, *keys):
        """Keys pressed together, by their QEMU names."""
        self.qmp.command("send-key", keys=[{"type": "qcode", "data": key} for key in keys])
        time.sleep(0.2)

    def type(self, text):
        for letter in text:
            if letter in SHIFTED:
                self.press("shift", SHIFTED[letter])
            elif letter.isupper():
                self.press("shift", letter.lower())
            else:
                self.press(KEYS.get(letter, letter))
