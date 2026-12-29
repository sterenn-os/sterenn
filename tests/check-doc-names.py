#!/usr/bin/env python3
"""What the documents name exists: the files and folders of the repository
(`docs/...`, `.github/...`), the workflows, the relative links with their
heading, the recipes of `just`, and the `ujust` commands, those of the website
too: a recipe of the repository, or one that the image's own test
(build_files/99-tests.sh) looks for. The documents name the base that the
image starts from (BASE_IMAGE in the Containerfile).

Addresses of other sites need the network: .github/workflows/check-site.yml.

Usage: tests/check-doc-names.py, from the root of the repository (tests/lint.sh)
"""
import re
import subprocess
import sys
from pathlib import Path

CODE = re.compile(r"```.*?```|`[^`\n]+`|<code>.*?</code>", re.S)
LINK = re.compile(r"\]\(([^)\s]+)\)")
HEADING = re.compile(r"^#{1,6} +(.+?) *$", re.M)
RECIPE = re.compile(r"^@?([a-z][a-z0-9_-]*)(?: .*)?:(?!=)", re.M)
ALIAS = re.compile(r"^alias ([a-z0-9-]+) :=", re.M)
# Base images as a sentence names them, each with the address it has
BASES = {re.compile(r"Universal\s+Blue('s)?\s+base"): "ghcr.io/ublue-os/",
         re.compile(r"Fedora's\s+(own\s+)?bootable\s+image|quay\.io/repository/fedora/fedora-bootc"):
             "quay.io/fedora/"}


def anchor(title):
    """The address GitHub gives a heading"""
    title = re.sub(r"\[([^\]]*)\]\([^)]*\)", r"\1", title)
    return re.sub(r"[^\w\- ]", "", title.lower()).replace(" ", "-")


def recipes(*files):
    text = "\n".join(Path(file).read_text(encoding="utf-8") for file in files)
    return set(RECIPE.findall(text)) | set(ALIAS.findall(text))


def main():
    listing = ["git", "ls-files", "--cached", "--others", "--exclude-standard"]
    tracked = subprocess.run(listing, capture_output=True, text=True, check=True).stdout.splitlines()
    tracked = [file for file in tracked if Path(file).exists()]
    paths = set(tracked) | {str(folder) for file in tracked for folder in Path(file).parents}
    top = {file.split("/")[0] for file in tracked if "/" in file}
    just = recipes("Justfile")
    ujust = recipes(*(file for file in tracked if file.endswith(".just")))
    image_test = Path("build_files/99-tests.sh").read_text(encoding="utf-8")
    base = re.search(r'^ARG BASE_IMAGE="(.+)"$', Path("Containerfile").read_text(encoding="utf-8"), re.M)[1]
    problems = checked = 0
    for file in tracked:
        document = file.endswith(".md")
        if not document and not re.fullmatch(r"website/(guide/[a-z-]+/.+\.txt|templates/.+)", file):
            continue
        text = Path(file).read_text(encoding="utf-8")
        names = []
        for code in CODE.finditer(text):
            for command, name in re.findall(r"\b(u?just) ([a-z][a-z0-9-]*)", code[0]):
                known = ujust if command == "ujust" else just
                inherited = command == "ujust" and re.search(rf"(?<![\w-]){name}(?![\w-])", image_test)
                names.append((code, f"{command} {name}", name in known or bool(inherited)))
            path = re.split(r"[\s:*<{$]", code[0].strip("`"))[0].rstrip("/.,")
            # (NN is any number, and a name cut at a * or a placeholder is the start of an existing one)
            if document and "/" in path and path.split("/")[0] in top:
                cut = code[0].strip("`")[len(path):len(path) + 2].strip(".")[:1] in tuple("*<{$")
                names.append((code, path, path in paths or "NN" in path or cut and any(p.startswith(path) for p in paths)))
        for named, address in BASES.items() if document else []:
            names += [(match, f"“{' '.join(match[0].split())}” for {base}", base.startswith(address))
                      for match in named.finditer(text)]
        for link in LINK.finditer(text) if document else []:
            path, _, heading = link[1].partition("#")
            if re.match(r"[a-z]+:|/", link[1]):
                continue
            target = Path(file).parent.joinpath(path).resolve() if path else Path(file).resolve()
            found = target.exists()
            if found and heading and target.suffix == ".md":
                found = heading in map(anchor, HEADING.findall(target.read_text(encoding="utf-8")))
            names.append((link, link[1], found))
        checked += len(names)
        for match, name, found in names:
            if not found:
                line = text.count("\n", 0, match.start()) + 1
                print(f"{file}:{line}: {name} does not exist")
                problems += 1
    print(f"documents: {checked} files, links and commands named, {problems} missing")
    return 1 if problems or not checked else 0


if __name__ == "__main__":
    sys.exit(main())
