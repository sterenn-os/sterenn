// The programs' state files carry the version of their format ("v": 1).
// After "Go back", an older program can find a file that a newer version
// wrote: it reads what it knows and does not write the file again, so that
// the newer version finds it whole once it is back. A change that an older
// version would lose takes a new version number. A key it can do without
// does not.

use serde_json::Value;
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
