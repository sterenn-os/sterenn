// The programs' state files carry the version of their format ("v": 1).
// After "Go back", an older program can find a file that a newer version
// wrote: it reads what it knows and does not write the file again, so that
// the newer version finds it whole once it is back. A change that an older
// version would lose takes a new version number; a key it can do without
// does not.

use serde_json::Value;
use std::path::Path;

/// Whether a state file's content is in a newer format than `known`, by
/// its version under `key` ("v"; "version" in the downloads' list)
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

#[cfg(test)]
mod tests {
    use super::*;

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
