// The programs' state files carry the version of their format ("v": 1).
// After "Go back", an older program can find a file that a newer version
// wrote: it reads what it knows and does not write the file again, so that
// the newer version finds it whole once it is back. A change that an older
// version would lose takes a new version number. A key it can do without
// does not.

use serde_json::Value;
use std::io::Write;
use std::path::Path;

/// Whether a state file's content is in a newer format than `known`, by
/// its version under `key` ("v", "version" in the downloads' list)
pub fn newer(value: &Value, key: &str, known: u64) -> bool {
    value
        .get(key)
        .and_then(Value::as_u64)
        .is_some_and(|version| version > known)
}

/// Whether the state file at `path` is in a newer format than `known`: it
/// is then not written over
pub fn newer_on_disk(path: &Path, key: &str, known: u64) -> bool {
    std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .is_some_and(|value| newer(&value, key, known))
}

/// Reads a state file. One that is there and that `read` makes nothing of
/// is kept beside it (<name>.unreadable): the next save would write over
/// what may still be repaired. One of a newer format than `known` stays.
pub fn read_or_set_aside<T>(
    path: &Path,
    known: u64,
    read: impl FnOnce(&str) -> Option<T>,
) -> Option<T> {
    use std::io::ErrorKind::{NotFound, PermissionDenied};
    let bytes = match std::fs::read(path) {
        Ok(bytes) if bytes.is_empty() => return None,
        Ok(bytes) => bytes,
        Err(error) if matches!(error.kind(), NotFound | PermissionDenied) => return None,
        // (a disk that fails)
        Err(_) => Vec::new(),
    };
    let text = String::from_utf8_lossy(&bytes);
    let value = read(&text);
    let newer = || serde_json::from_str(&text).is_ok_and(|value| newer(&value, "v", known));
    if value.is_none() && !newer() {
        let mut aside = path.as_os_str().to_owned();
        aside.push(".unreadable");
        eprintln!("{}: unreadable, kept aside", path.display());
        let _ = std::fs::rename(path, aside);
    }
    value
}

/// Reads, as root, a small file that its owner can put anything in place
/// of: neither a link, nor a pipe that would keep root waiting, nor more
/// than `most` bytes
pub fn read_theirs(path: &Path, most: u64) -> std::io::Result<String> {
    use std::io::Read;
    use std::os::unix::fs::OpenOptionsExt;
    // (Linux's values, no libc crate here)
    const O_NOCTTY: i32 = 0o400;
    const O_NONBLOCK: i32 = 0o4_000;
    const O_NOFOLLOW: i32 = 0o400_000;
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(O_NOFOLLOW | O_NONBLOCK | O_NOCTTY)
        .open(path)?;
    let about = file.metadata()?;
    if !about.is_file() || about.len() > most {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    let mut text = String::new();
    file.take(most).read_to_string(&mut text)?;
    Ok(text)
}

/// Writes a file whole: a cut leaves the one before, never an empty one or
/// a part
pub fn write_whole(path: &Path, text: &str) -> std::io::Result<()> {
    write_ready(path, text, |_| Ok(()))
}

/// The same for root and the administrators alone
pub fn write_for_admins(path: &Path, text: &str) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    // (the number Fedora gives to the group wheel)
    const WHEEL: u32 = 10;
    write_ready(path, text, |file| {
        crate::host::fchown(file, None, Some(WHEEL))?;
        file.set_permissions(std::fs::Permissions::from_mode(0o640))
    })
}

/// Writes a file whole, once `ready` made it ready
fn write_ready(
    path: &Path,
    text: &str,
    ready: impl FnOnce(&std::fs::File) -> std::io::Result<()>,
) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut new = path.as_os_str().to_owned();
    new.push(".tmp");
    let mut file = std::fs::File::create(&new)?;
    ready(&file)?;
    file.write_all(text.as_bytes())?;
    file.sync_data()?;
    std::fs::rename(new, path)
}

/// `ours`, the content of the settings file at `path` as this version writes
/// it, with the keys it does not know: a newer version's, for the files that
/// an older one still changes when it is asked to
pub fn with_unknown_keys(path: &Path, mut ours: Value) -> Value {
    let there = std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok());
    if let (Some(ours), Some(Value::Object(there))) = (ours.as_object_mut(), there) {
        for (key, value) in there {
            ours.entry(key).or_insert(value);
        }
    }
    ours
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_newer_version_added_stays() {
        let file = std::env::temp_dir().join(format!("sterenn-unknown-{}", std::process::id()));
        let ours = serde_json::json!({"family": false, "disk": "A1B2"});
        assert_eq!(with_unknown_keys(&file, ours.clone()), ours);
        std::fs::write(&file, r#"{"family":true,"v":2,"hours":[9]}"#).unwrap();
        assert_eq!(
            with_unknown_keys(&file, ours.clone()),
            serde_json::json!({"family": false, "disk": "A1B2", "v": 2, "hours": [9]})
        );
        std::fs::write(&file, "[1]").unwrap();
        assert_eq!(with_unknown_keys(&file, ours.clone()), ours);
        std::fs::remove_file(&file).unwrap();
    }

    #[test]
    fn what_cannot_be_read_is_kept_aside() {
        let dir = std::env::temp_dir().join(format!("sterenn-aside-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("notebook.json");
        let aside = dir.join("notebook.json.unreadable");
        let days = |text: &str| {
            let value: Value = serde_json::from_str(text).ok()?;
            Some(value["days"].as_array()?.len())
        };
        assert_eq!(read_or_set_aside(&file, 1, days), None);
        std::fs::write(&file, r#"{"v":1,"days":[3,4]}"#).unwrap();
        assert_eq!(read_or_set_aside(&file, 1, days), Some(2));
        // (empty: nothing to repair, a newer version's: its own to read)
        for text in ["", r#"{"v":2,"days":{"3":4}}"#] {
            std::fs::write(&file, text).unwrap();
            assert_eq!(read_or_set_aside(&file, 1, days), None);
            assert!(file.exists() && !aside.exists(), "{text}");
        }
        for text in [r#"{"v":1,"days":[3"#, r#"{"v":1}"#] {
            std::fs::write(&file, text).unwrap();
            assert_eq!(read_or_set_aside(&file, 1, days), None);
            assert_eq!(std::fs::read_to_string(&aside).unwrap(), text);
            assert!(!file.exists());
        }
        // (a read that fails: here a folder in its place. A file that is not
        // there is never handed to `read`)
        std::fs::remove_file(&aside).unwrap();
        std::fs::create_dir(&file).unwrap();
        assert_eq!(read_or_set_aside(&file, 1, days), None);
        assert!(aside.is_dir() && !file.exists());
        assert_eq!(read_or_set_aside(&file, 1, |_| Some(0)), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_file_of_someone_else() {
        let dir = std::env::temp_dir().join(format!("sterenn-theirs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("user-dirs.dirs");
        std::fs::write(&file, "XDG_GAMES_DIR=x").unwrap();
        assert_eq!(read_theirs(&file, 15).unwrap(), "XDG_GAMES_DIR=x");
        assert!(read_theirs(&file, 14).is_err());
        assert!(read_theirs(&dir, 100).is_err());
        let link = dir.join("link");
        for target in ["user-dirs.dirs", "/dev/zero"] {
            std::os::unix::fs::symlink(target, &link).unwrap();
            assert!(read_theirs(&link, 100).is_err(), "{target}");
            std::fs::remove_file(&link).unwrap();
        }
        let pipe = dir.join("pipe");
        let made = std::process::Command::new("mkfifo").arg(&pipe).status();
        assert!(made.unwrap().success());
        assert!(read_theirs(&pipe, 100).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_file_is_written_whole() {
        let dir = std::env::temp_dir().join(format!("sterenn-whole-{}", std::process::id()));
        let file = dir.join("deep/state.json");
        for text in ["{\"v\":1}", "{}"] {
            write_whole(&file, text).unwrap();
            assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
        }
        // Nothing is left beside it
        let count = std::fs::read_dir(dir.join("deep")).unwrap().count();
        assert_eq!(count, 1);
        // What it cannot write stays as it was
        std::fs::create_dir(dir.join("deep/state.json.tmp")).unwrap();
        assert!(write_whole(&file, "new").is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "{}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn only_a_higher_version_is_newer() {
        let dir = std::env::temp_dir().join(format!("sterenn-state-files-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("state.json");
        for (text, newer) in [
            (r#"{"v":2,"days":[{"day":"2026-12-10"}]}"#, true),
            (r#"{"v":1,"days":[]}"#, false),
            (r#"{"days":[]}"#, false),
            (r#"{"v":"2"}"#, false),
            ("not json", false),
        ] {
            std::fs::write(&file, text).unwrap();
            assert_eq!(newer_on_disk(&file, "v", 1), newer, "{text}");
        }
        assert!(!newer_on_disk(&dir.join("absent.json"), "v", 1));
        assert!(newer(&serde_json::json!({"version": 2}), "version", 1));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
