// Explorer's missions: what lights a star. Each check looks at the child's
// own files and settings, and compares with what the mission's page saw
// when it first opened (its mark, kept in the state file), so that a star
// never lights by itself. Nothing of the child's is read beyond what a
// check names, and only the Missions folder's two pictures are written.

use super::data::{self, Check};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The two pictures the folder's missions use, drawn for Sterenn OS
/// (branding/missions/build.py): known by their content, whatever their name
pub const MYSTERY_PNG: &[u8] = include_bytes!("../res/missions/mystery-planet.png");
pub const COMET_PNG: &[u8] = include_bytes!("../res/missions/comet.png");

/// The mystery planet's names that light the star, in every language
const SATURN: [&str; 3] = ["saturn", "saturne", "saturno"];
/// How deep, and how many files, the Missions folder is looked through
const DEPTH: usize = 3;
const MOST_FILES: usize = 400;
/// A screenshot's name, as COSMIC gives it (Screenshot_2026-12-14_...)
const SCREENSHOT: &str = "screenshot";
/// A mark: the comet was seen in the trash
pub const TRASHED: &str = "trashed";

/// Where the checks look: the child's folders, or a test's
#[derive(Clone, Debug)]
pub struct Places {
    pub documents: PathBuf,
    pub pictures: PathBuf,
    /// COSMIC's settings (XDG_CONFIG_HOME/cosmic)
    pub cosmic: PathBuf,
    /// The files in the trash (XDG_DATA_HOME/Trash/files)
    pub trash: PathBuf,
    /// The account's picture, as the accounts service keeps it
    pub picture: PathBuf,
    /// XDG_SCREENSHOTS_DIR, when it is set
    pub screenshots: Option<PathBuf>,
}

impl Places {
    /// This session's
    pub fn here() -> Places {
        let home = crate::system::home();
        let user = std::env::var("USER").unwrap_or_default();
        let screenshots = std::env::var_os("XDG_SCREENSHOTS_DIR")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute());
        Places {
            documents: user_folder(&home, "XDG_DOCUMENTS_DIR")
                .unwrap_or_else(|| home.join("Documents")),
            pictures: user_folder(&home, "XDG_PICTURES_DIR")
                .unwrap_or_else(|| home.join("Pictures")),
            cosmic: crate::system::config_dir().join("cosmic"),
            trash: crate::system::xdg("XDG_DATA_HOME", ".local/share").join("Trash/files"),
            picture: sterenn_apps::host::file("/var/lib/AccountsService/icons").join(user),
            screenshots,
        }
    }

    /// The folder of the missions that need files, in the child's language
    pub fn missions(&self) -> PathBuf {
        self.documents.join(crate::i18n::tr(data::FOLDER))
    }
}

/// One of the account's folders in its language, from its user-dirs.dirs
fn user_folder(home: &Path, key: &str) -> Option<PathBuf> {
    let dirs = std::fs::read_to_string(home.join(".config/user-dirs.dirs")).ok()?;
    let value = dirs
        .lines()
        .find_map(|line| line.strip_prefix(key)?.strip_prefix('='))?
        .trim_matches('"');
    let relative = value.strip_prefix("$HOME/")?;
    (!relative.is_empty() && !relative.contains("..")).then(|| home.join(relative))
}

/// What the child's file keeps: whether the window was ever opened, the
/// missions done (when), the marks of the missions started
#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    pub opened: bool,
    pub done: BTreeMap<String, i64>,
    pub marks: BTreeMap<String, String>,
}

impl State {
    pub fn read(text: &str) -> State {
        let value: serde_json::Value = serde_json::from_str(text).unwrap_or_default();
        let strings = |key: &str| -> BTreeMap<String, String> {
            value
                .get(key)
                .and_then(|map| map.as_object())
                .map(|map| {
                    map.iter()
                        .filter_map(|(id, mark)| Some((id.clone(), mark.as_str()?.to_owned())))
                        .collect()
                })
                .unwrap_or_default()
        };
        State {
            opened: value.get("opened").and_then(|v| v.as_bool()) == Some(true),
            done: value
                .get("done")
                .and_then(|map| map.as_object())
                .map(|map| {
                    map.iter()
                        .filter_map(|(id, when)| Some((id.clone(), when.as_i64()?)))
                        .collect()
                })
                .unwrap_or_default(),
            marks: strings("marks"),
        }
    }

    pub fn to_json(&self) -> String {
        serde_json::json!({
            "v": 1,
            "opened": self.opened,
            "done": self.done,
            "marks": self.marks,
        })
        .to_string()
    }

    /// The child's own file (missions_progress.rs: the parental service
    /// reads it there)
    pub fn path() -> PathBuf {
        crate::system::home().join(sterenn_apps::missions_progress::STATE)
    }

    pub fn load() -> State {
        sterenn_apps::state_files::read_or_set_aside(&State::path(), 1, |text| {
            let value: serde_json::Value = serde_json::from_str(text).ok()?;
            value.is_object().then(|| State::read(text))
        })
        .unwrap_or_default()
    }

    /// Written in one go (a temporary file renamed). One of a newer
    /// version stays as it is (state_files)
    pub fn save(&self) -> Result<(), String> {
        let path = State::path();
        if sterenn_apps::state_files::newer_on_disk(&path, "v", 1) {
            return Ok(());
        }
        let tmp = path.with_extension("json.tmp");
        path.parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&tmp, self.to_json()))
            .and_then(|()| std::fs::rename(&tmp, &path))
            .map_err(|error| format!("{}: {error}", path.display()))
    }
}

/// A short fingerprint of some bytes (FNV-1a)
fn hash(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// The account's picture as it is now: chosen again, it is written again
fn picture_mark(places: &Places) -> String {
    let Ok(bytes) = std::fs::read(&places.picture) else {
        return "none".to_owned();
    };
    let written = std::fs::metadata(&places.picture)
        .and_then(|metadata| metadata.modified())
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |time| time.as_nanos());
    format!("{written}-{:x}", hash(&bytes))
}

/// COSMIC's wallpaper settings as they are now (the dark and the light
/// theme's, and the older setting COSMIC Settings may still write)
fn wallpaper_mark(places: &Places) -> String {
    let mut seen = Vec::new();
    for id in [
        "com.system76.CosmicBackground",
        "com.system76.CosmicBackground.Dark",
        "com.system76.CosmicBackground.Light",
    ] {
        let dir = places.cosmic.join(id).join("v1");
        let mut keys: Vec<PathBuf> = std::fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.is_file())
            .collect();
        keys.sort();
        for key in keys {
            seen.extend(key.to_string_lossy().bytes());
            seen.extend(std::fs::read(&key).unwrap_or_default());
        }
    }
    format!("{:x}", hash(&seen))
}

/// The files of a folder and of its folders, a few levels down, with how
/// deep each is (1: in the folder itself). Links are not followed.
fn files(dir: &Path) -> Vec<(PathBuf, usize)> {
    let mut found = Vec::new();
    let mut folders = vec![(dir.to_path_buf(), 1)];
    while let Some((folder, depth)) = folders.pop() {
        for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            if found.len() >= MOST_FILES {
                return found;
            }
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() && depth < DEPTH {
                folders.push((entry.path(), depth + 1));
            } else if kind.is_file() {
                found.push((entry.path(), depth));
            }
        }
    }
    found
}

/// Whether a file holds these bytes (its size first)
fn holds(path: &Path, bytes: &[u8]) -> bool {
    std::fs::metadata(path).is_ok_and(|metadata| metadata.len() == bytes.len() as u64)
        && std::fs::read(path).is_ok_and(|read| read == bytes)
}

/// Where a picture of ours is in the Missions folder (copied: each copy),
/// and how deep
fn find(places: &Places, bytes: &[u8]) -> Vec<(PathBuf, usize)> {
    files(&places.missions())
        .into_iter()
        .filter(|(path, _)| holds(path, bytes))
        .collect()
}

/// Whether the comet is in the trash (thrown away from anywhere)
fn in_trash(places: &Places) -> bool {
    std::fs::read_dir(&places.trash)
        .into_iter()
        .flatten()
        .flatten()
        .any(|entry| {
            entry.file_type().is_ok_and(|kind| kind.is_file()) && holds(&entry.path(), COMET_PNG)
        })
}

/// Puts a picture of ours in the Missions folder when it is in none of its
/// folders, under its name in the child's language
fn provide(places: &Places, bytes: &[u8], name: &'static str) -> std::io::Result<()> {
    if !find(places, bytes).is_empty() {
        return Ok(());
    }
    let dir = places.missions();
    std::fs::create_dir_all(&dir)?;
    let stem = crate::i18n::tr(name);
    let mut path = dir.join(format!("{stem}.png"));
    let mut n = 2;
    while path.exists() {
        path = dir.join(format!("{stem}-{n}.png"));
        n += 1;
    }
    std::fs::write(path, bytes)
}

/// What a mission's page does as it opens: the Missions folder and its
/// pictures made for the missions that use them, and the mark to keep when
/// the mission has none yet
pub fn start(check: Check, places: &Places, now: i64) -> Result<Option<String>, String> {
    let made = match check {
        Check::Rename | Check::Folder => provide(places, MYSTERY_PNG, data::MYSTERY),
        // (not again while it is in the trash: the mission brings it back)
        Check::Trash if !in_trash(places) => provide(places, COMET_PNG, data::COMET),
        _ => Ok(()),
    };
    made.map_err(|error| format!("{}: {error}", places.missions().display()))?;
    Ok(match check {
        Check::Picture => Some(picture_mark(places)),
        Check::Wallpaper => Some(wallpaper_mark(places)),
        Check::Screenshot => Some(now.to_string()),
        Check::Trash if in_trash(places) && find(places, COMET_PNG).is_empty() => {
            Some(TRASHED.to_owned())
        }
        _ => None,
    })
}

/// Whether the mission is done now. The trash's mark changes once the comet
/// was seen there. `locked`: whether the session says it is locked.
pub fn done(
    check: Check,
    places: &Places,
    mark: &mut Option<String>,
    locked: impl FnOnce() -> bool,
) -> bool {
    match check {
        Check::Picture => mark
            .as_deref()
            .is_some_and(|mark| mark != picture_mark(places)),
        Check::Wallpaper => mark
            .as_deref()
            .is_some_and(|mark| mark != wallpaper_mark(places)),
        Check::Screenshot => mark
            .as_deref()
            .and_then(|since| since.parse().ok())
            .is_some_and(|since| screenshot_since(places, since)),
        Check::Rename => find(places, MYSTERY_PNG).iter().any(|(path, _)| {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let stem = name
                .strip_suffix(".png")
                .unwrap_or(&name)
                .trim()
                .to_lowercase();
            SATURN.contains(&stem.as_str()) || stem == crate::i18n::tr("Saturn").to_lowercase()
        }),
        Check::Folder => find(places, MYSTERY_PNG)
            .iter()
            .any(|(_, depth)| *depth > 1),
        Check::Trash => {
            let here = !find(places, COMET_PNG).is_empty();
            if mark.as_deref() == Some(TRASHED) {
                return here;
            }
            if !here && in_trash(places) {
                *mark = Some(TRASHED.to_owned());
            }
            false
        }
        Check::Lock => locked(),
    }
}

/// A screenshot saved since then, where COSMIC saves them: Pictures (or
/// its Screenshots folder, or the folder XDG_SCREENSHOTS_DIR names), or
/// Documents
fn screenshot_since(places: &Places, since: i64) -> bool {
    let folders = [
        Some(places.pictures.clone()),
        Some(places.pictures.join("Screenshots")),
        places.screenshots.clone(),
        Some(places.documents.clone()),
    ];
    folders.into_iter().flatten().any(|folder| {
        std::fs::read_dir(folder)
            .into_iter()
            .flatten()
            .flatten()
            .any(|entry| {
                let name = entry.file_name().to_string_lossy().to_lowercase();
                let new = entry
                    .metadata()
                    .and_then(|metadata| metadata.modified())
                    .ok()
                    .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                    .is_some_and(|time| time.as_secs() as i64 >= since);
                name.starts_with(SCREENSHOT) && name.ends_with(".png") && new
            })
    })
}

/// Whether this session says it is locked (logind's LockedHint, which
/// COSMIC's lock screen sets)
pub fn session_locked() -> bool {
    let session = std::env::var("XDG_SESSION_ID").unwrap_or_else(|_| "auto".to_owned());
    std::process::Command::new("loginctl")
        .args(["show-session", &session, "-p", "LockedHint", "--value"])
        .stdin(std::process::Stdio::null())
        .output()
        .is_ok_and(|output| String::from_utf8_lossy(&output.stdout).trim() == "yes")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn places(name: &str) -> Places {
        let root =
            std::env::temp_dir().join(format!("sterenn-missions-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let places = Places {
            documents: root.join("Documents"),
            pictures: root.join("Pictures"),
            cosmic: root.join("cosmic"),
            trash: root.join("Trash/files"),
            picture: root.join("icons/lea"),
            screenshots: None,
        };
        for dir in [&places.documents, &places.pictures, &places.trash] {
            std::fs::create_dir_all(dir).unwrap();
        }
        places
    }

    fn check(check: Check, places: &Places, mark: &mut Option<String>) -> bool {
        done(check, places, mark, || false)
    }

    /// After "Go back": the newer version finds its file whole
    #[test]
    fn a_newer_version_s_file_stays() {
        let _host = sterenn_apps::host::Host::new("missions-newer");
        let state = State {
            opened: true,
            ..State::default()
        };
        state.save().unwrap();
        assert_eq!(State::load(), state);
        let theirs = r#"{"v":2,"opened":true,"done":{"arcturus-1":5},"stars":3}"#;
        std::fs::write(State::path(), theirs).unwrap();
        State::default().save().unwrap();
        assert_eq!(std::fs::read_to_string(State::path()).unwrap(), theirs);
        // A damaged one is kept beside
        std::fs::write(State::path(), &theirs[..20]).unwrap();
        assert_eq!(State::load(), State::default());
        assert!(!State::path().exists());
    }

    #[test]
    fn the_state_file_reads_back() {
        let mut state = State::read("not json");
        assert_eq!(state, State::default());
        state.opened = true;
        state.done.insert("polaris-4".into(), 1_765_720_000);
        state.marks.insert("polaris-6".into(), TRASHED.into());
        assert_eq!(State::read(&state.to_json()), state);
        // The parental service reads the same file
        let seen = sterenn_apps::missions_progress::progress(&state.to_json());
        assert_eq!(seen.last(), Some("polaris-4"));
    }

    #[test]
    fn rename_then_put_in_a_folder() {
        let places = places("rename");
        assert_eq!(start(Check::Rename, &places, 0), Ok(None));
        let dir = places.missions();
        let mystery = dir.join("mystery-planet.png");
        assert!(holds(&mystery, MYSTERY_PNG));
        // Opened again: not a second picture
        start(Check::Folder, &places, 0).unwrap();
        assert_eq!(files(&dir).len(), 1);
        let mut mark = None;
        assert!(!check(Check::Rename, &places, &mut mark));
        assert!(!check(Check::Folder, &places, &mut mark));
        // Another file called Saturn does not count
        std::fs::write(dir.join("Saturn.png"), b"x").unwrap();
        assert!(!check(Check::Rename, &places, &mut mark));
        std::fs::remove_file(dir.join("Saturn.png")).unwrap();
        std::fs::rename(&mystery, dir.join("SATURNE")).unwrap();
        assert!(check(Check::Rename, &places, &mut mark));
        std::fs::create_dir(dir.join("Planets")).unwrap();
        std::fs::rename(dir.join("SATURNE"), dir.join("Planets/Saturno.png")).unwrap();
        assert!(check(Check::Rename, &places, &mut mark));
        assert!(check(Check::Folder, &places, &mut mark));
    }

    #[test]
    fn the_comet_goes_to_the_trash_and_back() {
        let places = places("trash");
        assert_eq!(start(Check::Trash, &places, 0), Ok(None));
        let comet = places.missions().join("comet.png");
        let mut mark = None;
        assert!(!check(Check::Trash, &places, &mut mark));
        // Moved away without the trash: not the mission
        std::fs::rename(&comet, places.documents.join("comet.png")).unwrap();
        assert!(!check(Check::Trash, &places, &mut mark));
        assert_eq!(mark, None);
        std::fs::rename(
            places.documents.join("comet.png"),
            places.trash.join("comet.png"),
        )
        .unwrap();
        assert!(!check(Check::Trash, &places, &mut mark));
        assert_eq!(mark.as_deref(), Some(TRASHED));
        // The page opened again meanwhile: no new comet, the mark stays
        assert_eq!(start(Check::Trash, &places, 0), Ok(Some(TRASHED.into())));
        assert!(!comet.exists());
        std::fs::rename(places.trash.join("comet.png"), &comet).unwrap();
        assert!(check(Check::Trash, &places, &mut mark));
    }

    #[test]
    fn a_new_screenshot_lights_it() {
        let places = places("screenshot");
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        let mut mark = start(Check::Screenshot, &places, now).unwrap();
        std::fs::write(places.pictures.join("holidays.png"), b"x").unwrap();
        assert!(!check(Check::Screenshot, &places, &mut mark));
        let folder = places.pictures.join("Screenshots");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("Screenshot_2026-12-14_18-30-00.png"), b"x").unwrap();
        assert!(check(Check::Screenshot, &places, &mut mark));
        // One from before the page opened does not count
        let mut later = Some((now + 3600).to_string());
        assert!(!check(Check::Screenshot, &places, &mut later));
    }

    #[test]
    fn picture_and_wallpaper_change() {
        let places = places("look");
        let mut picture = start(Check::Picture, &places, 0).unwrap();
        let mut wallpaper = start(Check::Wallpaper, &places, 0).unwrap();
        assert!(!check(Check::Picture, &places, &mut picture));
        assert!(!check(Check::Wallpaper, &places, &mut wallpaper));
        std::fs::create_dir_all(places.picture.parent().unwrap()).unwrap();
        std::fs::write(&places.picture, b"rocket").unwrap();
        assert!(check(Check::Picture, &places, &mut picture));
        let dark = places.cosmic.join("com.system76.CosmicBackground.Dark/v1");
        std::fs::create_dir_all(&dark).unwrap();
        std::fs::write(dark.join("all"), "(source: Path(\"/a.jpg\"))").unwrap();
        assert!(check(Check::Wallpaper, &places, &mut wallpaper));
    }

    #[test]
    fn locked_while_the_page_is_open() {
        let places = places("lock");
        let mut mark = start(Check::Lock, &places, 0).unwrap();
        assert!(!done(Check::Lock, &places, &mut mark, || false));
        assert!(done(Check::Lock, &places, &mut mark, || true));
    }
}
