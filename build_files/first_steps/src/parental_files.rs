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
        let ours = [CONFIG_DIR, STATE_DIR, crate::parental_links::DIR]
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
        let remote = format!(
            "{}/remote/0123456789abcdef.json",
            crate::parental_links::DIR
        );
        let output = format!(
            "{rules} 12\n{{\"a\": \"é\"}}\n{month} 3\n[]\n/etc/shadow 4\nroot{CONFIG_DIR}/../x 2\nhi{remote} 2\n{{}}"
        );
        let files = parse(output.as_bytes());
        // A size in bytes: "é" is two
        assert_eq!(files[Path::new(&rules)], "{\"a\": \"é\"}\n");
        assert_eq!(files[Path::new(&month)], "[]\n");
        assert_eq!(files[Path::new(&remote)], "{}");
        // Nothing outside the parental controls' folders
        assert_eq!(files.len(), 3);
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

    /// Runs handed_over as a program of its own (this test binary again):
    /// the files handed over are the whole program's
    #[test]
    fn a_parent_s_password_hands_them_over() {
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "parental_files::tests::handed_over",
                "--exact",
                "--nocapture",
            ])
            .env("STERENN_TEST_GIVEN", "1")
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&out.stdout);
        assert!(out.status.success() && said.contains("1 passed"), "{said}");
    }

    #[test]
    fn handed_over() {
        if std::env::var_os("STERENN_TEST_GIVEN").is_none() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("parental-files-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let on_disk = dir.join("lea.json");
        std::fs::write(&on_disk, "{}").unwrap();
        assert!(!given() && read(&on_disk).is_ok() && list(&dir) == [on_disk.clone()]);
        let rules = PathBuf::from(format!("{CONFIG_DIR}/lea.json"));
        let empty = PathBuf::from(format!("{CONFIG_DIR}/tom.json"));
        let month = format!("{STATE_DIR}/lea.history/2026-12.json");
        // (the last one empty, at the very end)
        give(
            format!(
                "{} 2\n{{}}{month} 2\n[]{} 0\n",
                rules.display(),
                empty.display()
            )
            .as_bytes(),
        );
        assert!(given());
        assert_eq!(read(&rules).unwrap(), "{}");
        assert_eq!(read(&empty).unwrap(), "");
        assert_eq!(read(&on_disk).unwrap_err().kind(), ErrorKind::NotFound);
        assert_eq!(list(Path::new(CONFIG_DIR)), [rules.clone(), empty]);
        assert!(list(&dir).is_empty());
        // The rules this window saves, read again
        update(&rules, "{\"limit\":{}}".to_owned());
        assert_eq!(read(&rules).unwrap(), "{\"limit\":{}}");
        // Locked again: the disk, where nothing is kept of them
        forget();
        update(&rules, "{}".to_owned());
        assert!(!given() && read(&on_disk).is_ok() && list(&dir) == [on_disk]);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
