#!/usr/bin/env python3
"""Build the Sterenn OS icon theme in /usr/share/icons/sterenn.

Everything comes from the dark Tela circle, in the Sterenn OS accent
(build_files/icon_theme/tela.sh). COSMIC's own themes (Cosmic, then Pop)
only add the symbolic icons Tela lacks (settings pages, applets).

In front of all that, the Sterenn OS layer (build_files/icon_theme/layer,
from branding/icons/build.py). Each layer icon also takes every name Tela
links to the icon it replaces, and a symbolic layer icon is never also
taken from Tela, Cosmic or Pop. Apart from the layer, only symlinks and an
index.theme are made: the icons themselves stay in their themes.
"""

import configparser
import os
import shutil
import sys

ICONS = os.environ.get("ICONS_DIR", "/usr/share/icons")
THEME = "sterenn"

TELA = "Tela-circle-4f8dff-dark"
# The full theme, where the scalable places and mimetypes of Tela are
TELA_FULL = "Tela-circle-4f8dff"
LAYER = os.environ.get("LAYER_DIR", os.path.join(os.path.dirname(os.path.abspath(__file__)), "layer"))
LAYER_CONTEXTS = {"places": "Places", "mimetypes": "MimeTypes", "apps": "Applications", "actions": "Actions"}
# Nominal size of the layer icons (the symbolic action icons are 16x16)
LAYER_SIZES = {"actions": "16"}
# Themes whose symbolic icons we take, in order of preference.
SYMBOLIC_SOURCES = [TELA, "Cosmic", "Pop"]
# Tela's "panel" icons are drawn for light-on-dark tray areas only.
SKIP_DIRS = ("/panel",)
# Full-color icons and fallback for any other name.
INHERITS = [TELA, "Cosmic", "Pop", "Adwaita", "hicolor"]

# Tela has no icons for the COSMIC applications (their IDs are
# com.system76.*). Point them to the matching Tela icon. COSMIC
# Files, Store and Settings have their own icons in the layer instead.
COSMIC_APPS = {
    "com.system76.CosmicEdit": "accessories-text-editor",
    # COSMIC Monitor: the round icon Tela draws for system monitors (GNOME
    # System Monitor's), not the square screen it ships with
    "com.system76.CosmicMonitor": "utilities-system-monitor",
    "com.system76.CosmicPlayer": "multimedia-video-player",
    "com.system76.CosmicScreenshot": "applets-screenshooter",
    "com.system76.CosmicTerm": "utilities-terminal",
}
# Apps the lists offer whose id Tela doesn't know, though it has their icon:
# GeForce NOW (NVIDIA's own Flatpak) takes Tela's NVIDIA one
OFFERED_APPS = {
    "com.nvidia.geforcenow": "nvidia",
}


def read_index(theme):
    parser = configparser.ConfigParser(interpolation=None, strict=False)
    parser.optionxform = str  # keys are case-sensitive
    parser.read(os.path.join(ICONS, theme, "index.theme"), encoding="utf-8")
    return parser


def section(parser, name):
    return {key: value for key, value in parser.items(name)}


def link(target, path):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    os.symlink(os.path.relpath(target, os.path.dirname(path)), path)


def resolve(directory, name):
    """Final file name of `name` in `directory`, following links inside it."""
    seen = set()
    while os.path.islink(os.path.join(directory, name)) and name not in seen:
        seen.add(name)
        target = os.readlink(os.path.join(directory, name))
        if "/" in target:
            return None  # points to another directory
        name = target
    return name if os.path.exists(os.path.join(directory, name)) else None


def add_layer(root, directories):
    """Copy the Sterenn OS icons and give them Tela's aliases."""
    count = aliases = 0
    for subdir, context in LAYER_CONTEXTS.items():
        source = os.path.join(LAYER, subdir)
        ours = os.path.join(root, "layer", subdir)
        shutil.copytree(source, ours, symlinks=True)
        provided = set(os.listdir(ours))
        count += sum(1 for name in provided if not os.path.islink(os.path.join(ours, name)))
        tela = os.path.join(ICONS, TELA_FULL, "scalable", subdir)
        for name in sorted(os.listdir(tela)) if os.path.isdir(tela) else []:
            if name in provided or not os.path.islink(os.path.join(tela, name)):
                continue
            final = resolve(tela, name)
            if final in provided:
                os.symlink(final, os.path.join(ours, name))
                aliases += 1
        directories[f"layer/{subdir}"] = {
            "Context": context, "Size": LAYER_SIZES.get(subdir, "64"), "MinSize": "16", "MaxSize": "512", "Type": "Scalable",
        }
    return count, aliases


def main():
    root = os.path.join(ICONS, THEME)
    if os.path.exists(root):
        sys.exit(f"{root} already exists")

    directories = {}  # directory in our theme -> its index.theme section
    # Symbolic icon names already provided by our theme, first the layer's
    taken = {os.path.splitext(name)[0] for name in os.listdir(os.path.join(LAYER, "actions"))}
    links = 0

    for source in SYMBOLIC_SOURCES:
        index = read_index(source)
        # A name comes from a single source theme, so that icons of another
        # size from the next source can't win the size match.
        before = set(taken)
        for subdir in index.get("Icon Theme", "Directories").split(","):
            subdir = subdir.strip()
            path = os.path.join(ICONS, source, subdir)
            if (not subdir or subdir.endswith(SKIP_DIRS) or not index.has_section(subdir)
                    or not os.path.isdir(path)):
                continue
            ours = f"{source.split('-')[0].lower()}/{subdir}"
            for name in sorted(os.listdir(path)):
                stem, _ = os.path.splitext(name)
                if not stem.endswith("-symbolic") or stem in before:
                    continue
                if not os.path.exists(os.path.join(path, name)):
                    continue  # dangling upstream link
                link(os.path.join(path, name), os.path.join(root, ours, name))
                taken.add(stem)
                links += 1
                directories[ours] = section(index, subdir)

    tela = read_index(TELA)
    count = 0
    for subdir in tela.get("Icon Theme", "Directories").split(","):
        subdir = subdir.strip()
        if not subdir.endswith("/apps") or "symbolic" in subdir:
            continue
        for app_id, icon in [*COSMIC_APPS.items(), *OFFERED_APPS.items()]:
            target = os.path.join(ICONS, TELA, subdir, f"{icon}.svg")
            if not os.path.exists(target):
                continue
            ours = f"tela/{subdir}"
            link(target, os.path.join(root, ours, f"{app_id}.svg"))
            directories[ours] = section(tela, subdir)
            count += 1

    layer, aliases = add_layer(root, directories)

    out = configparser.ConfigParser(interpolation=None)
    out.optionxform = str
    out["Icon Theme"] = {
        "Name": "Sterenn",
        "Comment": "Sterenn OS folders and file types on Tela circle, with COSMIC symbolic icons as fallback",
        "Inherits": ",".join(INHERITS),
        "Example": "folder",
        "Directories": ",".join(sorted(directories)),
    }
    for name in sorted(directories):
        out[name] = directories[name]
    with open(os.path.join(root, "index.theme"), "w", encoding="utf-8") as handle:
        out.write(handle, space_around_delimiters=False)

    print(f"{THEME}: {len(taken)} symbolic icons ({links} links), {count} COSMIC app icon links, "
          f"{layer} layer icons ({aliases} Tela aliases), {len(directories)} directories")


if __name__ == "__main__":
    main()
