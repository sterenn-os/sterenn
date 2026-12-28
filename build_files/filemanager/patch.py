#!/usr/bin/python3
"""Patches COSMIC Files for Sterenn OS.

- The user folders (Documents, Music...) keep their icons: COSMIC Files
  looks them up by the path $HOME gives (/home/<user>), but opens them by
  their real one (/var/home/<user> on Fedora Atomic). The table gets both.
- Projects, Games (sterenn-games-folder) and the shared Family folder
  (sterenn-family-folder) get the Sterenn OS icons. Family also its name in
  the user's language in the path bar, as a place of its own.
- The desktop icons no longer panic when the scale changes without a GPU.
- .7z and .rar archives are extracted too (`sterenn-tools --extract`).
- Item counts are translated, and the texts Spanish, Italian and Dutch lack.
Each replacement must match exactly once: a new upstream version fails the build.
Usage: patch.py <source dir>
"""

import hashlib
import json
import pathlib
import re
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


def append(rel, text):
    """Adds text at the end of the file rel, which must exist."""
    path = src / rel
    if not path.exists():
        sys.exit(f"{rel}: not found")
    path.write_text(path.read_text().rstrip("\n") + "\n\n" + text)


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
                    Some("nl") => "Familie",
                    Some("pl") => "Rodzina",
                    Some("pt") => "Família",
                    _ => "Family",
                }
                .to_string()
            } else {
""",
)


# .7z and .rar: Files offers to extract them (its menu, a double click) and
# names the new folder without the extension. The official 7-Zip does it,
# through `sterenn-tools --extract`, which says how far it got and why it
# failed in the session's language. Exit 2 opens the password dialog, as a
# zip archive's does.
SEVEN_ZIP_TYPES = """    "application/x-7z-compressed",
    "application/vnd.rar",
    "application/x-rar",
    "application/x-rar-compressed",
"""
replace(
    ["src/archive.rs"],
    """pub const SUPPORTED_ARCHIVE_TYPES: &[&str] = &[
""",
    """pub const SUPPORTED_ARCHIVE_TYPES: &[&str] = &[
    // Sterenn OS: extracted by 7-Zip (sterenn_extract below)
""" + SEVEN_ZIP_TYPES,
)
replace(
    ["src/archive.rs"],
    """    ".zip",
];
""",
    """    ".zip",
    // Sterenn OS
    ".7z",
    ".rar",
];
""",
)
replace(
    ["src/archive.rs"],
    """        _ => Err(OperationError::from_err(
            format!("unsupported mime type {mime:?}"),
""",
    """        // Sterenn OS
        "application/x-7z-compressed"
        | "application/vnd.rar"
        | "application/x-rar"
        | "application/x-rar-compressed" => sterenn_extract(path, new_dir, password, controller),
        _ => Err(OperationError::from_err(
            format!("unsupported mime type {mime:?}"),
""",
)
replace(
    ["src/archive.rs"],
    """// From https://docs.rs/zip/latest/zip/read/struct.ZipArchive.html#method.extract""",
    r"""// Sterenn OS: a .7z or .rar archive, extracted by `sterenn-tools --extract`
// (the official 7-Zip, in a sandbox). The password goes on its input, an
// empty line without one; it answers "progress <percent>" lines, and "error
// <text>" in the session's language when it fails. Exit 2: a password is
// needed or was wrong. It removes the new folder when it fails; when the
// extraction is cancelled, this does.
fn sterenn_extract(
    path: &Path,
    new_dir: &Path,
    password: Option<&str>,
    controller: &Controller,
) -> Result<(), OperationError> {
    use std::io::BufRead;
    use std::process::{Command, Stdio};
    let mut child = Command::new("/usr/libexec/sterenn-tools")
        .arg("--extract")
        .arg(path)
        .arg(new_dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| OperationError::from_err(e, controller))?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = writeln!(stdin, "{}", password.unwrap_or_default());
    }
    let (progress_tx, progress_rx) = std::sync::mpsc::channel();
    let stdout = child.stdout.take();
    let reader = std::thread::spawn(move || {
        let mut error = String::new();
        for line in stdout
            .map(io::BufReader::new)
            .into_iter()
            .flat_map(|stdout| stdout.lines().map_while(Result::ok))
        {
            if let Some(percent) = line.strip_prefix("progress ") {
                if let Ok(percent) = percent.trim().parse::<f32>() {
                    let _ = progress_tx.send(percent);
                }
            } else if let Some(text) = line.strip_prefix("error ") {
                error = text.to_string();
            }
        }
        error
    });
    let status = loop {
        while let Ok(percent) = progress_rx.try_recv() {
            controller.set_progress(percent / 100.0);
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {}
            Err(e) => return Err(OperationError::from_err(e, controller)),
        }
        if controller.is_cancelled() || controller.is_failed() {
            let _ = child.kill();
            let _ = child.wait();
            let _ = fs::remove_dir_all(new_dir);
            return Err(OperationError::from_state(controller.state(), controller));
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    };
    let error = reader.join().unwrap_or_default();
    match status.code() {
        Some(0) => Ok(()),
        Some(2) => Err(OperationError::from_kind(
            OperationErrorType::PasswordRequired,
            controller,
        )),
        _ if !error.is_empty() => Err(OperationError::from_err(error, controller)),
        _ => Err(OperationError::from_err(status, controller)),
    }
}

// From https://docs.rs/zip/latest/zip/read/struct.ZipArchive.html#method.extract""",
)


# A folder's item count, in the list view's Size column: upstream leaves it
# in English ("0 items"). The message is added to the languages of Sterenn
# OS. The others show it in English.
ITEMS = {
    "en": "{ $items ->\n    [one] item\n   *[other] items\n}",
    "fr": "{ $items ->\n    [one] élément\n   *[other] éléments\n}",
    "de": "{ $items ->\n    [one] Element\n   *[other] Elemente\n}",
    "es": "{ $items ->\n    [one] elemento\n   *[other] elementos\n}",
    "it": "{ $items ->\n    [one] elemento\n   *[other] elementi\n}",
    "nl": "{ $items ->\n    [one] item\n   *[other] items\n}",
    "pl": "{ $items ->\n    [one] element\n    [few] elementy\n   *[other] elementów\n}",
    "pt-BR": "{ $items ->\n    [one] item\n   *[other] itens\n}",
}
for language, words in ITEMS.items():
    append(f"i18n/{language}/cosmic_files.ftl", f"sterenn-items = {{ $items }} {words}\n")
for old, new in [
    (
        """                                //TODO: translate
                                if let Some(children) = children_opt {
                                    if *children == 1 {
                                        format!("{children} item")
                                    } else {
                                        format!("{children} items")
                                    }
                                } else {
""",
        """                                if let Some(children) = children_opt {
                                    fl!("sterenn-items", items = (*children))
                                } else {
""",
    ),
    (
        """                            TrashItemSize::Entries(entries) => {
                                //TODO: translate
                                if *entries == 1 {
                                    format!("{entries} item")
                                } else {
                                    format!("{entries} items")
                                }
                            }
""",
        """                            TrashItemSize::Entries(entries) => {
                                fl!("sterenn-items", items = (*entries))
                            }
""",
    ),
    (
        """                        ItemMetadata::SimpleDir { entries } => {
                            //TODO: translate
                            if *entries == 1 {
                                format!("{entries} item")
                            } else {
                                format!("{entries} items")
                            }
                        }
""",
        """                        ItemMetadata::SimpleDir { entries } => {
                            fl!("sterenn-items", items = (*entries))
                        }
""",
    ),
    (
        """                                    //TODO: translate
                                    Some(1) => "1 item".to_string(),
                                    Some(child_count) => format!("{child_count} items"),
""",
        """                                    Some(child_count) => fl!("sterenn-items", items = (*child_count)),
""",
    ),
]:
    replace(["src/tab.rs"], old, new)


# A frame drawn without a graphics card (tiny-skia, as in a VM without 3D)
# panicked ("Create pixel map") when it came between a scale change and the
# new size of the window's buffer: the desktop icons (cosmic-files-applet)
# closed as "Large" was chosen. iced's own answer to that case, "Outdated",
# makes it set the buffer's size again and draw the next frame. Goes once
# iced no longer panics there (this replacement then stops matching).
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


def translate(language, texts):
    """Adds the texts that COSMIC Files has in English only. Those it gets
    later are left as it writes them."""
    path = src / f"i18n/{language}/cosmic_files.ftl"
    known = set(re.findall(r"^[a-z][a-z-]*", path.read_text(), re.M))
    texts = [f"{name} = {text}\n" for name, text in texts.items() if name not in known]
    if texts:
        append(f"i18n/{language}/cosmic_files.ftl", "## Sterenn OS\n" + "".join(texts))


translate("es", {
    "context-action": "Acción contextual",
    "context-action-confirm-title": '¿Ejecutar "{ $name }"?',
    "context-action-confirm-warning": """Se ejecutará en { $items } { $items ->
    [one] elemento
   *[other] elementos
  }.""",
    "run": "Ejecutar",
    "copy-to": "Copiar a...",
    "copy-to-title": "Seleccionar el destino de la copia",
    "copy-to-button-label": "Copiar",
    "move-to": "Mover a...",
    "move-to-title": "Seleccionar el nuevo destino",
    "move-to-button-label": "Mover",
    "empty-trash-title": "¿Vaciar la papelera?",
    "rename-confirm": "Renombrar",
    "copy-path": "Copiar la ruta",
    "sidebar-label": "Nombre en la barra lateral",
    "change-sidebar-label": "Cambiar el nombre en la barra lateral",
    "show-recents": "Carpeta Reciente en la barra lateral",
    "clear-recents-history": "Borrar el historial de Reciente",
    "pasted-image": "Imagen pegada",
    "pasted-text": "Texto pegado",
    "pasted-video": "Vídeo pegado",
    "search-application": "Buscar por nombre de aplicación",
    "type-to-search-select": "Selecciona el primer archivo o carpeta que coincida",
    "checksum": "Suma de comprobación { $kind }",
    "calculate": "Calcular",
    "mixed": "Mixto",
    "error": "Error",
})
translate("it", {
    "context-action": "Azione contestuale",
    "context-action-confirm-title": 'Eseguire "{ $name }"?',
    "context-action-confirm-warning": """Verrà eseguita su { $items } { $items ->
    [one] elemento
   *[other] elementi
  }.""",
    "copy-to": "Copia in...",
    "copy-to-title": "Seleziona la destinazione della copia",
    "copy-to-button-label": "Copia",
    "move-to": "Sposta in...",
    "move-to-title": "Seleziona la destinazione dello spostamento",
    "move-to-button-label": "Sposta",
    "empty-trash-title": "Svuotare il cestino?",
    "rename-confirm": "Rinomina",
    "copy-path": "Copia il percorso",
    "sidebar-label": "Nome nella barra laterale",
    "change-sidebar-label": "Cambia il nome nella barra laterale",
    "show-recents": "Cartella Recenti nella barra laterale",
    "clear-recents-history": "Cancella la cronologia di Recenti",
    "pasted-image": "Immagine incollata",
    "pasted-text": "Testo incollato",
    "pasted-video": "Video incollato",
    "search-application": "Cerca per nome dell'applicazione",
    "type-to-search-select": "Seleziona il primo file o la prima cartella corrispondente",
    "checksum": "Checksum { $kind }",
    "calculate": "Calcola",
    "mixed": "Misto",
    "error": "Errore",
})
translate("nl", {
    "sidebar-label": "Naam in de zijbalk",
    "change-sidebar-label": "Naam in de zijbalk wijzigen",
    "show-recents": "Map Recente bestanden in de zijbalk",
    "clear-recents-history": "Geschiedenis van recente bestanden wissen",
})
