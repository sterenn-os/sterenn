#!/usr/bin/python3
"""Completes the translations of packaged apps in Sterenn OS's languages.

Some apps that Sterenn OS installs from Fedora have a translation that lags
behind their texts: Déjà Dup's French translation misses its home screen
buttons, Input Remapper has no German or Spanish one. Each
<domain>/<language>.po next to this file holds only the texts that the
app's own translation lacks (or gets wrong). At build time they are merged
into the app's compiled translation (.mo), and ours win over the app's.

The build fails when, after the merge, a text that the app's reference
translations (complete ones, REFERENCE below) translate is still missing in
one of Sterenn OS's languages: a new version of the app brought texts that
our .po files lack. Add them there, from the English texts that the error
lists. A text that the reference translations leave in English (a name, a
shortcut) does not count, nor does the copyright line of an about window.

Usage:
    apply.py SOURCE_DIR           merge into the image's files (image build)
    apply.py --check SOURCE_DIR   only check our .po files (tests/lint.sh)
"""

import pathlib
import re
import struct
import sys

LANGUAGES = ["fr", "de", "es", "it", "pt_BR"]
# The apps: where their translations are, and the languages whose
# translation is complete upstream, which tell which texts must be translated
DOMAINS = {
    "deja-dup": {
        "localedir": "/usr/share/locale",
        "reference": ["de", "pt_BR"],
    },
    # Input Remapper reads its own folder (inputremapper/gui/gettext.py)
    "input-remapper": {
        "localedir": "/usr/share/input-remapper/lang",
        "reference": ["pt_BR"],
    },
}
MO_MAGIC = 0x950412DE


def unescape(text, where):
    out = []
    i = 0
    while i < len(text):
        c = text[i]
        if c == "\\":
            i += 1
            n = text[i : i + 1]
            if n not in {"n": 1, "t": 1, '"': 1, "\\": 1}:
                raise SystemExit(f"{where}: unknown escape \\{n}")
            out.append({"n": "\n", "t": "\t", '"': '"', "\\": "\\"}[n])
        else:
            out.append(c)
        i += 1
    return "".join(out)


def read_po(path):
    """The entries of a .po file: [{ctx, id, plural, strs, line}], header apart."""
    entries = []
    entry = None
    field = None
    fuzzy = False
    for number, raw in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        where = f"{path}:{number}"
        line = raw.strip()
        if line.startswith("#,") and "fuzzy" in line:
            fuzzy = True
        if not line or line.startswith("#"):
            if line.startswith("#~"):
                raise SystemExit(f"{where}: remove obsolete entries")
            continue
        m = re.fullmatch(r'(msgctxt|msgid|msgid_plural|msgstr(?:\[(\d)\])?)\s+"(.*)"', line)
        if m:
            key, index, value = m.group(1), m.group(2), unescape(m.group(3), where)
            if key in ("msgctxt", "msgid") and (entry is None or "strs" in entry):
                if entry is not None:
                    entries.append(entry)
                if fuzzy:
                    raise SystemExit(f"{where}: fuzzy entry, check it and drop the flag")
                entry = {"line": number}
            if key.startswith("msgstr"):
                entry.setdefault("strs", {})[int(index or 0)] = value
                field = ("strs", int(index or 0))
            else:
                name = {"msgctxt": "ctx", "msgid": "id", "msgid_plural": "plural"}[key]
                entry[name] = value
                field = (name, None)
            fuzzy = False if key.startswith("msgstr") else fuzzy
            continue
        m = re.fullmatch(r'"(.*)"', line)
        if m and entry is not None and field is not None:
            name, index = field
            if index is None:
                entry[name] += unescape(m.group(1), where)
            else:
                entry["strs"][index] += unescape(m.group(1), where)
            continue
        raise SystemExit(f"{where}: cannot read this line")
    if entry is not None:
        entries.append(entry)
    header = None
    if entries and entries[0].get("id") == "" and "ctx" not in entries[0]:
        header = entries.pop(0)["strs"][0]
    return header, entries


def nplurals(header):
    m = re.search(r"nplurals\s*=\s*(\d+)", header or "")
    return int(m.group(1)) if m else None


def mo_key(entry):
    key = entry["id"]
    if "plural" in entry:
        key += "\0" + entry["plural"]
    if "ctx" in entry:
        key = entry["ctx"] + "\x04" + key
    return key.encode()


def mo_value(entry):
    strs = entry["strs"]
    return "\0".join(strs[i] for i in range(len(strs))).encode()


def read_mo(path):
    data = path.read_bytes()
    for order in "<>":
        magic, _revision, count, originals, translations = struct.unpack_from(order + "5I", data)
        if magic == MO_MAGIC:
            break
    else:
        raise SystemExit(f"{path}: not a .mo file")
    pairs = {}
    for i in range(count):
        length, offset = struct.unpack_from(order + "2I", data, originals + 8 * i)
        key = data[offset : offset + length]
        length, offset = struct.unpack_from(order + "2I", data, translations + 8 * i)
        pairs[key] = data[offset : offset + length]
    return pairs


def write_mo(path, pairs):
    """A .mo file without hash table: gettext then looks the sorted texts up."""
    keys = sorted(pairs)
    head = 7 * 4
    originals = head
    translations = originals + 8 * len(keys)
    data_offset = translations + 8 * len(keys)
    tables = [b"", b""]
    blob = b""
    for column, items in enumerate((keys, [pairs[k] for k in keys])):
        for item in items:
            tables[column] += struct.pack("<2I", len(item), data_offset + len(blob))
            blob += item + b"\0"
    header = struct.pack("<7I", MO_MAGIC, 0, len(keys), originals, translations, 0, data_offset)
    if path.is_symlink():
        path.unlink()
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(header + tables[0] + tables[1] + blob)


# printf directives (%s, %d, %.2d, %1$s) and Python's {} fields
DIRECTIVE = re.compile(r"%(?:\d+\$)?[-+ #0']*\d*(?:\.\d+)?(?:hh|h|ll|l|z|j|t)?[sdiuxXfgcp%]|\{[^{}]*\}")


def check_entry(path, entry, plurals):
    where = f"{path}:{entry['line']}"
    errors = []
    strs = entry.get("strs", {})
    english = [entry["id"], entry.get("plural", entry["id"])]
    if "plural" in entry and plurals is not None and sorted(strs) != list(range(plurals)):
        errors.append(f"{where}: {plurals} plural forms expected")
    for index, text in strs.items():
        source = english[min(index, 1)]
        if not text:
            errors.append(f"{where}: empty translation")
            continue
        if sorted(DIRECTIVE.findall(text)) != sorted(DIRECTIVE.findall(source)):
            errors.append(f"{where}: the placeholders differ from the English text")
        for test, name in ((str.startswith, "starts"), (str.endswith, "ends")):
            for edge in ("\n", " "):
                if test(source, edge) != test(text, edge):
                    errors.append(f"{where}: {name} with {edge!r} unlike the English text")
        # A mnemonic (_F in _Folders) stays one mnemonic, and KEY_A stays
        if len(re.findall(r"_\w", text)) != len(re.findall(r"_\w", source)):
            errors.append(f"{where}: needs as many _ before a letter (mnemonic) as the English text")
    return errors


def check_sources(source_dir):
    """Our .po files: readable, and each translation keeps the English text's
    placeholders, line breaks and mnemonic. Returns {domain: {language: po}}."""
    errors = []
    found = {}
    for domain in DOMAINS:
        for path in sorted((source_dir / domain).glob("*.po")):
            language = path.stem
            if language not in LANGUAGES:
                errors.append(f"{path}: not one of Sterenn OS's languages {LANGUAGES}")
            header, entries = read_po(path)
            if not header or "charset=UTF-8" not in header:
                errors.append(f"{path}: needs a header with charset=UTF-8")
            seen = set()
            for entry in entries:
                key = mo_key(entry)
                if key in seen:
                    errors.append(f"{path}:{entry['line']}: text already translated above")
                seen.add(key)
                errors += check_entry(path, entry, nplurals(header))
            found.setdefault(domain, {})[language] = (header, entries)
    unknown = sorted({path.parent.name for path in source_dir.glob("*/*.po")} - set(DOMAINS))
    errors += [f"{source_dir / name}: not in DOMAINS" for name in unknown]
    if errors:
        raise SystemExit("\n".join(errors))
    return found


def label(key):
    ctx, _, text = key.decode().rpartition("\x04")
    text = text.split("\0")[0]
    return repr(text) + (f" (context {ctx!r})" if ctx else "")


def apply(source_dir):
    sources = check_sources(source_dir)
    errors = []
    for domain, config in DOMAINS.items():
        localedir = pathlib.Path(config["localedir"])
        installed = {
            path.parent.parent.name: path
            for path in sorted(localedir.glob(f"*/LC_MESSAGES/{domain}.mo"))
        }
        if not installed:
            errors.append(f"{domain}: no translations in {localedir}, did the package move them?")
            continue
        every = set()
        for path in installed.values():
            every |= set(read_mo(path))
        required = {}
        for language in config["reference"]:
            if language not in installed:
                errors.append(f"{domain}: no {language} translation (a reference) in {localedir}")
                continue
            for key, value in read_mo(installed[language]).items():
                english = key.split(b"\0")[0].rpartition(b"\x04")[2]
                if key and value.split(b"\0")[0] != english and not english.startswith("©".encode()):
                    required[key] = value
        ours_by_language = sources.get(domain, {})
        for language in LANGUAGES:
            # The app's translation for the language, or for one country of it
            # (Input Remapper's fr_FR)
            base_name = language if language in installed else None
            variants = [n for n in installed if "_" not in language and n.startswith(language + "_")]
            if base_name is None and len(variants) == 1:
                base_name = variants[0]
            pairs = read_mo(installed[base_name]) if base_name else {}
            if language in ours_by_language:
                header, entries = ours_by_language[language]
                if b"" in pairs:
                    app_plurals = nplurals(pairs[b""].decode())
                    if "charset=UTF-8" not in pairs[b""].decode():
                        errors.append(f"{domain}/{language}: the app's .mo is not UTF-8")
                    if app_plurals is not None and nplurals(header) != app_plurals:
                        errors.append(f"{domain}/{language}.po: nplurals differs from the app's ({app_plurals})")
                else:
                    pairs[b""] = header.encode()
                replaced = []
                for entry in entries:
                    key = mo_key(entry)
                    if key not in every and key not in required:
                        print(f"::warning::{domain}/{language}.po:{entry['line']}: "
                              f"{label(key)} is no longer a text of the app, remove it")
                    if key in pairs and pairs[key] != mo_value(entry):
                        replaced.append(label(key))
                    pairs[key] = mo_value(entry)
                targets = [language] + [n for n in variants if n != language]
                for name in targets:
                    write_mo(localedir / name / "LC_MESSAGES" / f"{domain}.mo", pairs)
                print(f"{domain}: {language}: {len(entries)} texts merged into the app's "
                      f"{base_name or 'missing'} translation, written for {', '.join(targets)}"
                      + "".join(f"\n    replaces the app's {text}" for text in replaced))
            missing = sorted(key for key in required if not pairs.get(key))
            if missing:
                errors.append(
                    f"{domain}: {len(missing)} texts not translated in {language}, add them to "
                    f"build_files/app_translations/{domain}/{language}.po:\n    "
                    + "\n    ".join(label(key) for key in missing)
                )
    if errors:
        raise SystemExit("\n".join(errors))


def main():
    args = sys.argv[1:]
    if args[:1] == ["--check"]:
        check_sources(pathlib.Path(args[1]))
        print("app translations: our .po files are fine")
    elif len(args) == 1:
        apply(pathlib.Path(args[0]))
    else:
        raise SystemExit(__doc__)


if __name__ == "__main__":
    main()
