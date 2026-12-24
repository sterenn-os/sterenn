// Undo of "Move to the trash": the file goes back where it was, from the
// home trash of the freedesktop.org specification, where `gio trash` puts
// what is in the home folder (Trash/files, and its note in Trash/info).

use std::path::{Path, PathBuf};
use sterenn_apps::system::xdg;

/// Puts back the file last trashed from `path`
pub fn restore(path: &Path) -> Result<(), String> {
    restore_from(&xdg("XDG_DATA_HOME", ".local/share").join("Trash"), path)
}

fn restore_from(trash: &Path, path: &Path) -> Result<(), String> {
    if path.exists() {
        return Err(format!("{}: already there", path.display()));
    }
    let entries = std::fs::read_dir(trash.join("info")).map_err(|error| error.to_string())?;
    // (the same file trashed twice: the latest, the dates sort as text)
    let mut found: Option<(String, PathBuf)> = None;
    for entry in entries.flatten() {
        let note = entry.path();
        let Some(name) = note
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(|name| name.strip_suffix(".trashinfo"))
        else {
            continue;
        };
        let Ok(text) = std::fs::read_to_string(&note) else {
            continue;
        };
        let field = |key: &str| {
            text.lines()
                .find_map(|line| line.strip_prefix(key))
                .map(str::trim)
        };
        if field("Path=").map(unescape).as_deref() != Some(path.as_os_str().as_encoded_bytes()) {
            continue;
        }
        let date = field("DeletionDate=").unwrap_or_default().to_owned();
        if found.as_ref().is_none_or(|(latest, _)| date > *latest) {
            found = Some((date, PathBuf::from(name)));
        }
    }
    let (_, name) = found.ok_or_else(|| format!("{}: not in the trash", path.display()))?;
    std::fs::rename(trash.join("files").join(&name), path).map_err(|error| error.to_string())?;
    let mut note = name.into_os_string();
    note.push(".trashinfo");
    let _ = std::fs::remove_file(trash.join("info").join(note));
    Ok(())
}

/// A trash note's path, its %XX bytes decoded
fn unescape(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let hex = bytes
            .get(at + 1..at + 3)
            .and_then(|pair| std::str::from_utf8(pair).ok())
            .and_then(|pair| u8::from_str_radix(pair, 16).ok());
        match (bytes[at], hex) {
            (b'%', Some(byte)) => {
                out.push(byte);
                at += 3;
            }
            (byte, _) => {
                out.push(byte);
                at += 1;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_latest_copy_goes_back() {
        let root = std::env::temp_dir().join(format!("sterenn-trash-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let trash = root.join("Trash");
        std::fs::create_dir_all(trash.join("files")).unwrap();
        std::fs::create_dir_all(trash.join("info")).unwrap();
        let home = root.join("Downloads");
        std::fs::create_dir_all(&home).unwrap();
        let path = home.join("été 2026.iso");
        for (name, date, words) in [
            ("été 2026.iso", "2026-12-01T10:00:00", "old"),
            ("été 2026.2.iso", "2026-12-17T09:30:00", "new"),
        ] {
            std::fs::write(trash.join("files").join(name), words).unwrap();
            let note = format!(
                "[Trash Info]\nPath={}/%C3%A9t%C3%A9%202026.iso\nDeletionDate={date}\n",
                home.display()
            );
            std::fs::write(trash.join("info").join(format!("{name}.trashinfo")), note).unwrap();
        }
        restore_from(&trash, &path).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "new");
        assert!(!trash.join("info/été 2026.2.iso.trashinfo").exists());
        // Already back: nothing is overwritten
        assert!(restore_from(&trash, &path).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }
}
