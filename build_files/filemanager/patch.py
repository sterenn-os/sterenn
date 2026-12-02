#!/usr/bin/python3
"""Patches COSMIC Files for Sterenn OS: special folder icons under /var/home.

COSMIC Files gives the XDG user folders (Documents, Downloads, Music, ...)
their own icons (folder-documents, folder-download, ...) by looking up each
folder's path in a table built from the user's folders ($HOME/Documents...).
But it opens every location by its canonical path, and on Sterenn OS, as on
every Fedora Atomic system, $HOME is /home/<user> while /home is a link to
/var/home: the folders are shown as /var/home/<user>/Documents, never found in
the table, and all get the plain folder icon.

The patch also puts the canonical path of each user folder in the table,
and two folders the table does not know: Projects (xdg-user-dirs, its
XDG_PROJECTS_DIR) and Games (made by /usr/libexec/sterenn-games-folder, its
XDG_GAMES_DIR), read from the user's user-dirs.dirs, with the icons of the
Sterenn OS icon theme (branding/icons/build.py). The Family folder shared
by the accounts (/var/home/Family, made by /usr/libexec/sterenn-family-folder)
gets its icon too, and its name in the user's language in the path bar,
where it is a place of its own, like the home.

It also keeps the desktop icons from panicking when the scale changes in a
session drawn without a graphics card (see the end of this file).
Each replacement must match exactly once, so the build fails loudly when a
new upstream version changes this code. Usage: patch.py <source dir>
"""

import hashlib
import json
import pathlib
import sys

src = pathlib.Path(sys.argv[1])


def replace(rels, old, new):
    """Replaces old in the one file of rels (tried in turn) that holds it."""
    found = [rel for rel in rels if (src / rel).exists() and old in (src / rel).read_text()]
    if len(found) != 1:
        sys.exit(f"{', '.join(rels)}: expected 1 file with a match, found {len(found)}:\n{old}")
    path = src / found[0]
    text = path.read_text()
    count = text.count(old)
    if count != 1:
        sys.exit(f"{found[0]}: expected 1 match, found {count}:\n{old}")
    path.write_text(text.replace(old, new))


# The table is in src/tab.rs up to COSMIC 1.11, in src/item/mod.rs since 1.12
replace(
    ["src/tab.rs", "src/item/mod.rs"],
    """        special_dirs.insert(dir, "user-home");
    }
    special_dirs
});
""",
    r"""        special_dirs.insert(dir, "user-home");
    }
    // Sterenn OS: the Projects and Games folders, which the dirs crate does
    // not know, from user-dirs.dirs (lines like XDG_GAMES_DIR="$HOME/Games",
    // the path shell-escaped). A folder set to the home itself means none.
    if let (Some(config), Some(home)) = (dirs::config_dir(), dirs::home_dir()) {
        let text = fs::read_to_string(config.join("user-dirs.dirs")).unwrap_or_default();
        for (key, icon) in [
            ("XDG_PROJECTS_DIR=", "folder-projects"),
            ("XDG_GAMES_DIR=", "folder-games"),
        ] {
            let Some(value) = text.lines().find_map(|line| line.trim().strip_prefix(key)) else {
                continue;
            };
            let value = value.trim();
            let Some(value) = value.strip_prefix('"').and_then(|v| v.strip_suffix('"')) else {
                continue;
            };
            let (base, rest) = match value.strip_prefix("$HOME") {
                Some(rest) => (home.clone(), rest),
                None if value.starts_with('/') => (PathBuf::from("/"), value),
                None => continue,
            };
            let mut unescaped = String::new();
            let mut chars = rest.chars();
            while let Some(c) = chars.next() {
                unescaped.push(if c == '\\' { chars.next().unwrap_or(c) } else { c });
            }
            let dir = base.join(unescaped.trim_start_matches('/'));
            if dir != home {
                special_dirs.insert(dir, icon);
            }
        }
    }
    // Sterenn OS: the Family folder shared by the accounts
    special_dirs.insert(PathBuf::from("/var/home/Family"), "folder-family");
    // Sterenn OS: locations are opened by their canonical path (/home is a
    // link to /var/home on Fedora Atomic systems), so find them by it too
    let canonical: Vec<_> = special_dirs
        .iter()
        .filter_map(|(dir, icon)| {
            fs::canonicalize(dir)
                .ok()
                .filter(|path| path != dir)
                .map(|path| (path, *icon))
        })
        .collect();
    special_dirs.extend(canonical);
    special_dirs
});
""",
)


# The path bar's names, in src/item/mod.rs since COSMIC 1.12, src/tab.rs before
replace(
    ["src/tab.rs", "src/item/mod.rs"],
    """            if path == crate::home_dir() {
                found_home = true;
                fl!("home")
            } else {
""",
    r"""            if path == crate::home_dir() {
                found_home = true;
                fl!("home")
            } else if path == std::path::Path::new("/var/home/Family") {
                // Sterenn OS: the Family folder shared by the accounts, a
                // place of its own like the home (no "/ > var > home" before
                // it), named in the user's language like its sidebar entry
                // (/usr/libexec/sterenn-family-folder)
                found_home = true;
                let language = ["LC_ALL", "LC_MESSAGES", "LANG"]
                    .iter()
                    .find_map(|name| std::env::var(name).ok().filter(|v| !v.is_empty()))
                    .unwrap_or_default();
                match language.get(..2) {
                    Some("fr") => "Famille",
                    Some("de") => "Familie",
                    Some("es") => "Familia",
                    Some("it") => "Famiglia",
                    Some("pt") => "Família",
                    _ => "Family",
                }
                .to_string()
            } else {
""",
)


# A frame drawn without a graphics card (tiny-skia, as in a VM without 3D)
# panicked ("Create pixel map") when it came between a scale change and the
# new size of the window's buffer: the desktop icons (cosmic-files-applet)
# closed as "Large" was chosen. iced's own answer to that case, "Outdated",
# makes it set the buffer's size again and draw the next frame.
TINY_SKIA = "vendor/iced_tiny_skia"
replace(
    [f"{TINY_SKIA}/src/window/compositor.rs"],
    """        .expect("Create pixel map");
""",
    """        .ok_or(compositor::SurfaceError::Outdated)?;
""",
)
# cargo checks the files of a vendored crate against its checksums
checksums = src / TINY_SKIA / ".cargo-checksum.json"
data = json.loads(checksums.read_text())
data["files"]["src/window/compositor.rs"] = hashlib.sha256(
    (src / TINY_SKIA / "src/window/compositor.rs").read_bytes()
).hexdigest()
checksums.write_text(json.dumps(data))
