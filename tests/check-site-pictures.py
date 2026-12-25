#!/usr/bin/env python3
"""Checks that each screenshot of the website shows what its texts say.

website/guide/shows.txt gives, for each screenshot the website, its guide
and the README show (check-site-shots.py), a few phrases of the screen that
back what the captions, the alt texts and the lines beside it say, and the
phrases it must not show. The boot test reads its screenshots with tesseract
and compares: a picture that shows a child with no limits under "A child's
settings", or a test build's version, fails the image build before it can
reach the site at the next stable. A few screens that the site does not show
are read too (a + before their name there).

Usage: tests/check-site-pictures.py <screenshot dir>
       tests/check-site-pictures.py --list   (the list alone, without OCR)
"""
import importlib.util
import os
import re
import subprocess
import sys
import tempfile
import unicodedata
from concurrent.futures import ThreadPoolExecutor
from difflib import SequenceMatcher
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SHOWS = ROOT / "website/guide/shows.txt"
# A test build's version (45.20261206-dev.3f3c4ec): a stable computer never
# shows one. The comma: how tesseract sometimes reads the dot.
TEST_VERSION = re.compile(r"\d{8}(?:[.,]\d+)?-dev", re.IGNORECASE)
# How close a long word read by OCR must be to the one written (1: the same)
CLOSE = 0.8


def site_shots():
    spec = importlib.util.spec_from_file_location("site_shots", ROOT / "tests/check-site-shots.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module.site_shots()


def read_list():
    """{screenshot: (phrases it shows, phrases it must not show)}, those that
    the site does not show, errors"""
    shows, others, errors = {}, [], []
    for number, line in enumerate(SHOWS.read_text(encoding="utf-8").splitlines(), 1):
        if not line.strip() or line.startswith("#"):
            continue
        name, _, rest = line.partition(" ")
        if name.startswith("+"):
            name = name[1:]
            others.append(name)
        if name in shows:
            errors.append(f"shows.txt:{number}: {name} twice")
        phrases = [p.strip() for p in rest.split(";") if p.strip()]
        if not phrases:
            errors.append(f"shows.txt:{number}: {name} has no phrase (- when there is nothing to read)")
        phrases = [p for p in phrases if p != "-"]
        shows[name] = ([p for p in phrases if not p.startswith("!")],
                       [p[1:].strip() for p in phrases if p.startswith("!")])
    return shows, others, errors


def words(text):
    """Lower case, without accents, curly quotes as straight ones"""
    text = unicodedata.normalize("NFKD", text.replace("’", "'").replace("‘", "'"))
    text = "".join(c for c in text if not unicodedata.combining(c)).lower()
    # OCR often drops the apostrophe: "What's" and "Whats" read the same
    text = text.replace("'", "")
    return re.findall(r"[a-z0-9+]+", text)


def found(phrase, text, close=CLOSE):
    """The phrase's words, one after the other in the text. A long word may
    be read with a letter wrong (OCR). A short one must match: "on" is not
    "off"."""
    want = words(phrase)
    for start in range(len(text) - len(want) + 1):
        if all(w == t or (close < 1 and len(w) >= 5 and SequenceMatcher(None, w, t).ratio() >= close)
               for w, t in zip(want, text[start:start + len(want)])):
            return True
    return not want


def ocr(path, mode="3", scale=2):
    """The text of a screenshot: grey, light on dark turned dark on light, and
    larger, which tesseract reads far better at 14 px. Mode 3 reads the
    screen as a page. Mode 11 finds the scattered labels it can miss."""
    from PIL import Image, ImageOps
    image = Image.open(path).convert("L")
    image = ImageOps.invert(image).resize((image.width * scale, image.height * scale), Image.LANCZOS)
    with tempfile.TemporaryDirectory() as folder:
        png = Path(folder) / f"{path.stem}.png"
        image.save(png)
        # One thread each: the screenshots are read side by side
        result = subprocess.run(["tesseract", str(png), "-", "--psm", mode], capture_output=True,
                                text=True, check=True, env={**os.environ, "OMP_THREAD_LIMIT": "1"})
    return result.stdout


def main():
    shows, others, errors = read_list()
    names = [*site_shots(), *others]
    for name in names:
        if name not in shows:
            errors.append(f"shows.txt: no line for {name}, a screenshot the site shows")
    for name in shows:
        if name not in names:
            errors.append(f"shows.txt: {name} is not a screenshot the site shows (+{name} to read it all the same)")
    errors += [f"shows.txt: +{name}: the site shows it, without the +" for name in others if names.count(name) > 1]
    if errors or sys.argv[1:] == ["--list"]:
        print("\n".join(errors) or f"shows.txt: {len(shows)} screenshots, each with its line")
        return 1 if errors else 0

    directory = Path(sys.argv[1])
    paths = {}
    for name in names:
        # The screenshots are numbered by the step that takes them
        matches = sorted(directory.glob(f"[0-9][0-9]-{name}.png"))
        if matches:
            paths[name] = matches[0]
        else:
            errors.append(f"{name}: no screenshot")
    with ThreadPoolExecutor(max_workers=os.cpu_count() or 2) as pool:
        texts = dict(zip(paths, pool.map(ocr, paths.values())))
        unread = [n for n in texts if any(not found(p, words(texts[n])) for p in shows[n][0])]
        again = dict(zip(unread, pool.map(lambda n: ocr(paths[n], "11"), unread)))
        # A small label, such as an app's age, is read best larger still
        unread = [n for n in unread if any(not found(p, words(texts[n])) and not found(p, words(again[n]))
                                           for p in shows[n][0])]
        larger = dict(zip(unread, pool.map(lambda n: ocr(paths[n], "11", 3), unread)))
    for name, text in sorted(texts.items()):
        read = words(text)
        show, hide = shows[name]
        missing = [p for p in show
                   if not any(found(p, words(t)) for t in (text, again.get(name, ""), larger.get(name, "")))]
        shown = [p for p in hide if found(p, read, close=1)]
        if TEST_VERSION.search(text):
            shown.append(TEST_VERSION.search(text).group(0) + "… (a test build's version)")
        if missing or shown:
            errors.append(f"{name}: " + "; ".join(
                [f"does not show “{p}”" for p in missing] + [f"shows “{p}”" for p in shown]))
            print(f"{name}, as read: {' '.join(text.split())[:600]}")
    print("\n".join(errors) or f"{len(texts)} screenshots show what the site says of them")
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
