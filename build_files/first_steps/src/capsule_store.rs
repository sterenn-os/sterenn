// Capsule of the day: what each person keeps. The days the capsules
// arrived (~/.local/state/sterenn/capsule.json: capsule n arrived on the
// n-th day of the list) and the switch of the notification
// (~/.config/sterenn/capsule.json).

use std::path::{Path, PathBuf};
use sterenn_apps::system::{config_dir, write_whole, xdg};

fn album_path() -> PathBuf {
    xdg("XDG_STATE_HOME", ".local/state").join("sterenn/capsule.json")
}

fn settings_path() -> PathBuf {
    config_dir().join("sterenn/capsule.json")
}

/// (a file of a newer version stays as it is: state_files)
fn save(path: &Path, value: serde_json::Value) -> std::io::Result<()> {
    if sterenn_apps::state_files::newer_on_disk(path, "v", 1) {
        return Ok(());
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    write_whole(path, value.to_string() + "\n")
}

fn read(path: &Path) -> Option<serde_json::Value> {
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

/// The days the capsules arrived, "2026-12-14", in their order. An album
/// that cannot be read is kept aside, not written over.
pub fn days() -> Vec<String> {
    let path = album_path();
    let days = read(&path).and_then(|value| {
        value.get("days")?.as_array().map(|days| {
            days.iter()
                .filter_map(|day| day.as_str().map(str::to_owned))
                .collect()
        })
    });
    if days.is_none() && path.exists() {
        let _ = std::fs::rename(&path, path.with_extension("json.unreadable"));
    }
    days.unwrap_or_default()
}

pub fn save_days(days: &[String]) -> std::io::Result<()> {
    save(&album_path(), serde_json::json!({ "v": 1, "days": days }))
}

/// Today's capsule, the first time today: a day of its own and a capsule
/// left. Its place in the list (nothing twice on a day, or once the album
/// is complete; a last day ahead of today, from a clock that was wrong,
/// does not hold the next ones back).
pub fn receive(days: &mut Vec<String>, today: &str, total: usize) -> Option<usize> {
    let new = !days.iter().any(|day| day == today);
    if days.len() >= total || !new || today.is_empty() {
        return None;
    }
    days.push(today.to_owned());
    Some(days.len() - 1)
}

/// Whether a new capsule is told by a notification: the person's choice,
/// else on for a child and off for an adult
pub fn tell() -> bool {
    read(&settings_path())
        .and_then(|value| value.get("tell")?.as_bool())
        .unwrap_or_else(is_child)
}

pub fn save_tell(on: bool) -> std::io::Result<()> {
    save(&settings_path(), serde_json::json!({ "v": 1, "tell": on }))
}

/// A child's session: an account with parental rules
pub fn is_child() -> bool {
    std::env::var("USER").is_ok_and(|user| {
        sterenn_apps::parental_rules::config_path(&user).exists()
            && !sterenn_apps::system::is_admin()
    })
}

/// Today's date on this computer's clock, "2026-12-14"
pub fn today() -> String {
    sterenn_apps::host::program("date")
        .arg("+%F")
        .stdin(std::process::Stdio::null())
        .output()
        .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_album_and_its_switch() {
        let host = sterenn_apps::host::Host::new("capsule-store");
        host.set_env("HOME", &host.path("/home/lea").to_string_lossy());
        assert!(days().is_empty());
        let kept = ["2026-12-14".to_owned(), "2026-12-15".to_owned()];
        save_days(&kept).unwrap();
        assert_eq!(days(), kept);
        // Unreadable: kept aside, never written over
        let album = "/home/lea/.local/state/sterenn/capsule.json";
        host.write(album, "{damaged");
        assert!(days().is_empty());
        assert!(!host.exists(album));
        assert!(host.exists("/home/lea/.local/state/sterenn/capsule.json.unreadable"));
        // The person's choice of a notification
        save_tell(true).unwrap();
        assert!(tell());
        save_tell(false).unwrap();
        assert!(!tell());
        host.program("date", "echo 2026-12-14");
        assert_eq!(today(), "2026-12-14");
        assert!(host.calls().contains(&"date +%F".to_owned()));
    }

    /// After "Go back": the newer version finds its files whole
    #[test]
    fn a_newer_version_s_files_stay() {
        let host = sterenn_apps::host::Host::new("capsule-newer");
        for (file, theirs) in [
            (album_path(), r#"{"v":2,"days":["2026-12-14"],"stars":[3]}"#),
            (settings_path(), r#"{"v":2,"tell":false,"hour":9}"#),
        ] {
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(&file, theirs).unwrap();
            save_days(&["2026-12-24".to_owned()]).unwrap();
            save_tell(true).unwrap();
            assert_eq!(std::fs::read_to_string(&file).unwrap(), theirs);
        }
        assert_eq!(days(), ["2026-12-14"]);
        assert!(host.exists("/home/lea/.local/state/sterenn/capsule.json"));
    }

    #[test]
    fn a_capsule_a_day() {
        let mut days = Vec::new();
        // The first day, then nothing more that day
        assert_eq!(receive(&mut days, "2026-12-14", 3), Some(0));
        assert_eq!(receive(&mut days, "2026-12-14", 3), None);
        // Days later: the next one, not one per day missed
        assert_eq!(receive(&mut days, "2026-12-20", 3), Some(1));
        // A clock that was years ahead the day before: today's all the same
        days[1] = "2031-01-01".to_owned();
        assert_eq!(receive(&mut days, "2026-12-21", 3), Some(2));
        // The album complete: nothing more
        assert_eq!(receive(&mut days, "2027-01-03", 3), None);
        assert_eq!(days, ["2026-12-14", "2031-01-01", "2026-12-21"]);
        // No date read: nothing
        assert_eq!(receive(&mut Vec::new(), "", 3), None);
    }
}
