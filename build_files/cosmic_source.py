"""Changes to the sources of a COSMIC program, for its patch.py, whose only
argument is their folder. A change whose place is not found once stops the
build: a new upstream version changed this code.
"""

import pathlib
import sys

src = pathlib.Path(sys.argv[1])


def replace(rels, old, new):
    """Replaces old in the file rels, or in the one file of the list rels that
    holds it."""
    rels = [rels] if isinstance(rels, str) else rels
    found = [rel for rel in rels if (src / rel).exists() and old in (src / rel).read_text()]
    if len(found) != 1:
        sys.exit(f"{', '.join(rels)}: expected 1 file with a match, found {len(found)}:\n{old}")
    path = src / found[0]
    text = path.read_text()
    count = text.count(old)
    if count != 1:
        sys.exit(f"{found[0]}: expected 1 match, found {count}:\n{old}")
    path.write_text(text.replace(old, new))


def append(rel, text):
    """Adds text at the end of the file rel, which must exist."""
    path = src / rel
    if not path.exists():
        sys.exit(f"{rel}: not found")
    path.write_text(path.read_text().rstrip("\n") + "\n\n" + text)
