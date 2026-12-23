// Tonight's sky: what each person keeps. The notebook
// (~/.local/share/sterenn/sky/notebook.json, the date of the evening each
// sight was seen), the settings (~/.config/sterenn/sky.json: a town chosen,
// the special evenings' switch) and the last evening told
// (~/.local/state/sterenn/sky-told).

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use sterenn_apps::system::{config_dir, write_whole, xdg};

#[derive(Default, Deserialize, Serialize)]
struct NotebookFile {
    v: u32,
    /// Sight id: the evening's date, "2026-12-14"
    seen: BTreeMap<String, String>,
}

fn notebook_path() -> PathBuf {
    xdg("XDG_DATA_HOME", ".local/share").join("sterenn/sky/notebook.json")
}

fn settings_path() -> PathBuf {
    config_dir().join("sterenn/sky.json")
}

fn told_path() -> PathBuf {
    xdg("XDG_STATE_HOME", ".local/state").join("sterenn/sky-told")
}

/// (a file of a newer version stays as it is: state_files)
fn save(path: &Path, text: &str) -> std::io::Result<()> {
    if sterenn_apps::state_files::newer_on_disk(path, "v", 1) {
        return Ok(());
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    write_whole(path, text)
}

/// The sights seen, and the evening of each
pub fn notebook() -> BTreeMap<String, String> {
    std::fs::read_to_string(notebook_path())
        .ok()
        .and_then(|text| serde_json::from_str::<NotebookFile>(&text).ok())
        .map(|file| file.seen)
        .unwrap_or_default()
}

pub fn save_notebook(seen: &BTreeMap<String, String>) -> std::io::Result<()> {
    let file = NotebookFile {
        v: 1,
        seen: seen.clone(),
    };
    let text = serde_json::to_string_pretty(&file).map_err(std::io::Error::other)?;
    save(&notebook_path(), &(text + "\n"))
}

/// A town chosen in the settings
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct Chosen {
    /// In English, as the list names it, and its country's code
    pub name: String,
    pub country: String,
    pub lat: f64,
    pub lon: f64,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct Settings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub town: Option<Chosen>,
    #[serde(default = "on")]
    pub special: bool,
}

fn on() -> bool {
    true
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            town: None,
            special: true,
        }
    }
}

pub fn settings() -> Settings {
    std::fs::read_to_string(settings_path())
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

pub fn save_settings(settings: &Settings) -> std::io::Result<()> {
    let text = serde_json::to_string_pretty(settings).map_err(std::io::Error::other)?;
    save(&settings_path(), &(text + "\n"))
}

/// The last evening a notification told about, "2026-12-14"
pub fn told() -> String {
    std::fs::read_to_string(told_path())
        .map(|text| text.trim().to_owned())
        .unwrap_or_default()
}

pub fn save_told(date: &str) {
    if let Err(error) = save(&told_path(), &format!("{date}\n")) {
        eprintln!("Tonight's sky: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_each_person_keeps() {
        let host = sterenn_apps::host::Host::new("sky-store");
        host.set_env("HOME", &host.path("/home/lea").to_string_lossy());
        assert!(notebook().is_empty());
        assert_eq!(settings(), Settings::default());
        assert_eq!(told(), "");
        let seen = BTreeMap::from([("saturn".to_owned(), "2026-12-14".to_owned())]);
        save_notebook(&seen).unwrap();
        assert_eq!(notebook(), seen);
        let chosen = Settings {
            town: Some(Chosen {
                name: "Luxembourg".into(),
                country: "LU".into(),
                lat: 49.61,
                lon: 6.13,
            }),
            special: false,
        };
        save_settings(&chosen).unwrap();
        assert_eq!(settings(), chosen);
        save_told("2026-12-14");
        assert_eq!(told(), "2026-12-14");
        assert!(host.exists("/home/lea/.local/share/sterenn/sky/notebook.json"));
        assert!(host.exists("/home/lea/.config/sterenn/sky.json"));
        assert!(host.exists("/home/lea/.local/state/sterenn/sky-told"));
    }

    /// After "Go back": the newer version finds its files whole
    #[test]
    fn a_newer_version_s_files_stay() {
        let _host = sterenn_apps::host::Host::new("sky-newer");
        for (file, theirs) in [
            (notebook_path(), r#"{"v":2,"seen":{"saturn":{"by":"eye"}}}"#),
            (settings_path(), r#"{"v":2,"special":true,"towns":[]}"#),
        ] {
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(&file, theirs).unwrap();
            save_notebook(&BTreeMap::new()).unwrap();
            save_settings(&Settings::default()).unwrap();
            assert_eq!(std::fs::read_to_string(&file).unwrap(), theirs);
        }
    }

    #[test]
    fn files() {
        let notebook: NotebookFile =
            serde_json::from_str(r#"{"v":1,"seen":{"saturn":"2026-12-14"}}"#).unwrap();
        assert_eq!(notebook.seen["saturn"], "2026-12-14");
        // The switch is on unless the file says otherwise
        let settings: Settings = serde_json::from_str("{}").unwrap();
        assert!(settings.special && settings.town.is_none());
        let settings: Settings = serde_json::from_str(r#"{"special":false}"#).unwrap();
        assert!(!settings.special);
    }
}
