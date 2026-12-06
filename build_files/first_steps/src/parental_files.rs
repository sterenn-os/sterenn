// Parental controls: reading their files. The service and the parents
// read them where they are (only root, the parents and each child for its
// own files can). Another adult's window reads them after a parent typed
// their password: the helper hands them over in one go
// (sterenn-parental-helper read), and they stay in memory until the window
// closes or locks again.

use std::collections::BTreeMap;
use std::io::{Error, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::RwLock;

use crate::parental_rules::{CONFIG_DIR, STATE_DIR};

/// The files handed over by the helper, by path; None: read them on disk
static GIVEN: RwLock<Option<BTreeMap<PathBuf, String>>> = RwLock::new(None);

/// A file's text
pub fn read(path: &Path) -> std::io::Result<String> {
    match GIVEN.read().as_deref() {
        Ok(Some(files)) => files
            .get(path)
            .cloned()
            .ok_or_else(|| Error::from(ErrorKind::NotFound)),
        _ => std::fs::read_to_string(path),
    }
}

/// The files of a folder
pub fn list(dir: &Path) -> Vec<PathBuf> {
    if let Ok(Some(files)) = GIVEN.read().as_deref() {
        return files
            .keys()
            .filter(|path| path.parent() == Some(dir))
            .cloned()
            .collect();
    }
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .collect()
}

/// Whether the files were handed over
pub fn given() -> bool {
    matches!(GIVEN.read().as_deref(), Ok(Some(_)))
}

/// Keeps what the helper printed: for each file, "<path> <bytes>" on a
/// line, then its bytes. Only the parental controls' files are kept.
pub fn give(output: &[u8]) {
    let files = parse(output);
    if let Ok(mut given) = GIVEN.write() {
        *given = Some(files);
    }
}

/// A file changed by this window (the rules just saved), so that reading
/// it again finds the change
pub fn update(path: &Path, text: String) {
    if let Ok(mut given) = GIVEN.write()
        && let Some(files) = given.as_mut()
    {
        files.insert(path.to_owned(), text);
    }
}

/// Back to the files on disk, which this window cannot read: locked again
pub fn forget() {
    if let Ok(mut given) = GIVEN.write() {
        *given = None;
    }
}

fn parse(mut output: &[u8]) -> BTreeMap<PathBuf, String> {
    let mut files = BTreeMap::new();
    while let Some(end) = output.iter().position(|&byte| byte == b'\n') {
        let line = String::from_utf8_lossy(&output[..end]);
        let Some((path, size)) = line.rsplit_once(' ') else {
            break;
        };
        let Ok(size) = size.parse::<usize>() else {
            break;
        };
        let rest = &output[end + 1..];
        if rest.len() < size {
            break;
        }
        let path = PathBuf::from(path);
        let ours = [CONFIG_DIR, STATE_DIR]
            .iter()
            .any(|dir| path.starts_with(dir))
            && !path.components().any(|part| part.as_os_str() == "..");
        if ours {
            files.insert(path, String::from_utf8_lossy(&rest[..size]).into_owned());
        }
        output = &rest[size..];
    }
    files
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_the_helper_printed() {
        let rules = format!("{CONFIG_DIR}/lea.json");
        let month = format!("{STATE_DIR}/lea.history/2026-12.json");
        let output = format!(
            "{rules} 12\n{{\"a\": \"é\"}}\n{month} 3\n[]\n/etc/shadow 4\nroot{CONFIG_DIR}/../x 2\nhi"
        );
        let files = parse(output.as_bytes());
        // A size in bytes: "é" is two
        assert_eq!(files[Path::new(&rules)], "{\"a\": \"é\"}\n");
        assert_eq!(files[Path::new(&month)], "[]\n");
        // Nothing outside the parental controls' folders
        assert_eq!(files.len(), 2);
    }

    #[test]
    fn stops_at_a_cut_output() {
        let rules = format!("{CONFIG_DIR}/lea.json");
        let output = format!("{rules} 2\n{{}}{rules}2 40\n{{}}");
        let files = parse(output.as_bytes());
        assert_eq!(files.len(), 1);
        assert!(parse(b"").is_empty());
        assert!(parse(b"no size\n").is_empty());
    }
}
