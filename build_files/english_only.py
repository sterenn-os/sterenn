#!/usr/bin/python3
"""Says which texts a COSMIC program has in English only, in the languages of
Sterenn OS. Said, not refused: an update of COSMIC does not wait for them. The
missing ones go to the patch of the program.
Usage: english_only.py <the program's i18n folder>
"""

import pathlib
import re
import sys

LANGUAGES = ["de", "es", "fr", "it", "nl", "pl", "pt-BR"]


def names(path):
    text = path.read_text() if path.exists() else ""
    return set(re.findall(r"^[a-z][a-z0-9-]*(?= *=)", text, re.M))


folder = pathlib.Path(sys.argv[1])
files = sorted((folder / "en").glob("*.ftl"))
if not files:
    sys.exit(f"{folder}/en: no texts")
for file in files:
    for language in LANGUAGES:
        missing = names(file) - names(folder / language / file.name)
        if missing:
            print(f"::warning::{file.name}, in English only ({language}): {' '.join(sorted(missing))}")
