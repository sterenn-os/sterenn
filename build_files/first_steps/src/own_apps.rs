// Sterenn OS's own apps that a person may put away (Control Center, Install
// apps): Tonight's sky and Capsule of the day. Put away, the app leaves the
// person's apps (a hidden launcher of the same id in their own applications
// folder) and its notice at sign-in says nothing. What it keeps, the
// notebook or the album, stays. The choice is each person's own:
// ~/.config/sterenn/own-apps.json, {"v":1,"away":["sky"]}.

use crate::system::{config_dir, write_whole, xdg};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OwnApp {
    /// Its name in the settings file
    pub key: &'static str,
    /// Its launcher's id
    pub id: &'static str,
}

pub const SKY: OwnApp = OwnApp {
    key: "sky",
    id: "io.github.sterenn_os.Sky",
};
pub const CAPSULE: OwnApp = OwnApp {
    key: "capsule",
    id: "io.github.sterenn_os.Capsule",
};
pub const ALL: [OwnApp; 2] = [SKY, CAPSULE];

/// The line that says a hidden launcher is ours: one without it is the
/// person's own, and is left alone
const MARK: &str = "X-Sterenn-Away=true";

fn settings_path() -> PathBuf {
    config_dir().join("sterenn/own-apps.json")
}

fn applications() -> PathBuf {
    xdg("XDG_DATA_HOME", ".local/share").join("applications")
}

fn read_away(path: &Path) -> BTreeSet<String> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .and_then(|value| {
            value.get("away")?.as_array().map(|keys| {
                keys.iter()
                    .filter_map(|key| key.as_str().map(str::to_owned))
                    .collect()
            })
        })
        .unwrap_or_default()
}

/// Whether the person put this app away
pub fn is_away(app: OwnApp) -> bool {
    read_away(&settings_path()).contains(app.key)
}

/// Puts the app away, or brings it back
pub fn set_away(app: OwnApp, away: bool) -> Result<(), String> {
    set_away_in(app, away, &settings_path(), &applications())
}

fn set_away_in(app: OwnApp, away: bool, settings: &Path, launchers: &Path) -> Result<(), String> {
    let mut keys = read_away(settings);
    if away {
        keys.insert(app.key.to_owned());
    } else {
        keys.remove(app.key);
    }
    let text = serde_json::json!({ "v": 1, "away": keys }).to_string() + "\n";
    let error = |path: &Path, error: std::io::Error| format!("{}: {error}", path.display());
    if let Some(dir) = settings.parent() {
        std::fs::create_dir_all(dir).map_err(|e| error(dir, e))?;
    }
    // (a file of a newer version stays as it is: state_files)
    if !crate::state_files::newer_on_disk(settings, "v", 1) {
        write_whole(settings, text).map_err(|e| error(settings, e))?;
    }
    let launcher = launchers.join(format!("{}.desktop", app.id));
    let ours = std::fs::read_to_string(&launcher)
        .ok()
        .map(|text| text.lines().any(|line| line.trim() == MARK));
    // (a launcher of the person's own stays as it is)
    match (away, ours) {
        (true, None) => {
            std::fs::create_dir_all(launchers).map_err(|e| error(launchers, e))?;
            let entry = format!(
                "[Desktop Entry]\nType=Application\nName={}\nHidden=true\n{MARK}\n",
                app.id
            );
            write_whole(&launcher, entry).map_err(|e| error(&launcher, e))
        }
        (false, Some(true)) => std::fs::remove_file(&launcher).map_err(|e| error(&launcher, e)),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn away_and_back() {
        let dir = std::env::temp_dir().join(format!("own-apps-{}", std::process::id()));
        let settings = dir.join("config/own-apps.json");
        let launchers = dir.join("applications");
        set_away_in(SKY, true, &settings, &launchers).unwrap();
        assert!(read_away(&settings).contains("sky"));
        let hidden = std::fs::read_to_string(launchers.join("io.github.sterenn_os.Sky.desktop"));
        assert!(hidden.unwrap().contains("Hidden=true"));
        set_away_in(SKY, false, &settings, &launchers).unwrap();
        assert!(read_away(&settings).is_empty());
        assert!(!launchers.join("io.github.sterenn_os.Sky.desktop").exists());
        // A launcher of the person's own is never touched
        let own = launchers.join("io.github.sterenn_os.Capsule.desktop");
        std::fs::write(&own, "[Desktop Entry]\nName=Mine\n").unwrap();
        set_away_in(CAPSULE, true, &settings, &launchers).unwrap();
        set_away_in(CAPSULE, false, &settings, &launchers).unwrap();
        assert_eq!(
            std::fs::read_to_string(&own).unwrap(),
            "[Desktop Entry]\nName=Mine\n"
        );
        // A newer version's list stays as it is, the launcher follows
        let theirs = r#"{"v":2,"away":["sky"],"since":"2027-04-01"}"#;
        std::fs::write(&settings, theirs).unwrap();
        set_away_in(SKY, true, &settings, &launchers).unwrap();
        set_away_in(SKY, false, &settings, &launchers).unwrap();
        assert_eq!(std::fs::read_to_string(&settings).unwrap(), theirs);
        assert!(!launchers.join("io.github.sterenn_os.Sky.desktop").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
