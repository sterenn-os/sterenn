// Housekeeping: what Control Center does on its own in each person's
// session, a few times a day (sterenn-housekeeping.timer runs
// `sterenn-tools --housekeeping`, with no window). Files in the trash for
// more than 30 days are deleted, and one notification warns when the disk
// is almost full, never in a child's session: the parent sees it in
// theirs. It also keeps the web apps and their sites' logos up to date,
// and tells a parent when the family backup needs them (housekeeping_backup.rs).
//
// Both are on by default. The Free up space tool turns them off. Off is a
// file in ~/.config/sterenn/, so nothing is written while they stay on.

use crate::common::{fill, spawn};
use crate::i18n::tr;
use crate::system::xdg;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use sterenn_apps::{host, parental_rules};

#[path = "housekeeping_backup.rs"]
mod backup;

/// Days a file stays in the trash before it is deleted
pub const TRASH_DAYS: u64 = 30;
/// Under this, the disk is critical: warned at once, even after a warning
const CRITICAL: u64 = 1_000_000_000;
/// The disk is almost full under 10% free, at most 20 GB (a 1 TB disk is
/// not almost full with 90 GB left)
const LOW_SHARE: u64 = 10;
const LOW_MAX: u64 = 20_000_000_000;
/// A warning comes back after a week when nothing changed
const AGAIN: Duration = Duration::from_secs(7 * 24 * 3600);
const ICON: &str = "sterenn-tools";

pub const TEXTS: &[&str] = &[
    "The disk is almost full",
    "{} left. Updates and new apps need room.",
    "Free up space",
    "The family backup does not work",
    "Try Back up now in Protect your files.",
];

fn config(name: &str) -> PathBuf {
    xdg("XDG_CONFIG_HOME", ".config").join("sterenn").join(name)
}

fn warned_file() -> PathBuf {
    xdg("XDG_STATE_HOME", ".local/state")
        .join("sterenn")
        .join("disk-warned")
}

fn trash() -> PathBuf {
    xdg("XDG_DATA_HOME", ".local/share").join("Trash")
}

/// A setting that is on unless its "off" file exists
fn setting(off: &str) -> bool {
    !config(off).exists()
}

/// (the error: the file and why, for the card that tells it did not work)
fn set_setting(off: &str, on: bool) -> Result<(), String> {
    let path = config(off);
    let result = if on {
        match fs::remove_file(&path) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            other => other,
        }
    } else {
        path.parent()
            .map_or(Ok(()), fs::create_dir_all)
            .and_then(|()| fs::write(&path, ""))
    };
    result.map_err(|error| {
        let error = format!("{}: {error}", path.display());
        eprintln!("{error}");
        error
    })
}

pub fn trash_auto() -> bool {
    setting("keep-trash")
}

pub fn set_trash_auto(on: bool) -> Result<(), String> {
    set_setting("keep-trash", on)
}

pub fn disk_warning() -> bool {
    setting("no-disk-warning")
}

pub fn set_disk_warning(on: bool) -> Result<(), String> {
    set_setting("no-disk-warning", on)
}

/// Size of a file, or of a folder and everything in it (links not followed)
fn size_of(path: &Path) -> u64 {
    let Ok(metadata) = fs::symlink_metadata(path) else {
        return 0;
    };
    if !metadata.is_dir() {
        return metadata.len();
    }
    fs::read_dir(path)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| size_of(&entry.path()))
        .sum()
}

/// What the trash holds, in bytes
pub fn trash_size() -> u64 {
    size_of(&trash().join("files"))
}

/// Whether the date can be trusted to empty the trash: less than `days`
/// passed since the last run. A date that jumped may be wrong now, or have
/// been wrong when a file was trashed: it is trusted once it has held for
/// `days`, when what was in the trash before is that old anyway. Three jumps
/// ahead in a row are a computer that is seldom turned on.
fn date_trusted(days: u64) -> bool {
    const SELDOM_ON: u32 = 3;
    let state = xdg("XDG_STATE_HOME", ".local/state").join("sterenn");
    let limit = Duration::from_secs(days * 24 * 3600);
    let (ran, jumped) = (
        state.join("housekeeping-ran"),
        state.join("housekeeping-date-jumped"),
    );
    // How long ago a note was written (an error: it is dated ahead)
    let age = |path: &Path| {
        let noted = fs::metadata(path)
            .and_then(|metadata| metadata.modified())
            .ok()?;
        Some(SystemTime::now().duration_since(noted))
    };
    let note = |path: &Path, text: &str| {
        let _ = fs::create_dir_all(&state);
        if let Err(error) = fs::write(path, text) {
            eprintln!("{}: {error}", path.display());
        }
    };
    let last = age(&ran);
    note(&ran, "");
    // The jumps ahead so far, noted at each one
    let jumps = fs::read_to_string(&jumped)
        .ok()
        .and_then(|text| text.trim().parse().ok())
        .unwrap_or(0_u32);
    let jumps = match last {
        Some(Ok(elapsed)) if elapsed < limit => {
            return match age(&jumped) {
                None => true,
                Some(Ok(held)) if held >= limit => {
                    let _ = fs::remove_file(&jumped);
                    true
                }
                Some(_) => jumps >= SELDOM_ON,
            };
        }
        Some(Ok(_)) => jumps.saturating_add(1),
        // No run noted yet, and network time set the clock
        None if parental_rules::clock_set() => return true,
        // The date went back, or nothing says that it is right
        Some(Err(_)) | None => 0,
    };
    note(&jumped, &jumps.to_string());
    jumps >= SELDOM_ON
}

/// Deletes what went to the trash more than `days` days ago: each file has
/// its Trash/info/<name>.trashinfo, written when it was trashed (freedesktop
/// trash). Returns how many were deleted.
pub fn purge_trash(days: u64) -> usize {
    let trash = trash();
    let limit = Duration::from_secs(days * 24 * 3600);
    let now = SystemTime::now();
    let mut deleted = 0;
    for entry in fs::read_dir(trash.join("info"))
        .into_iter()
        .flatten()
        .flatten()
    {
        let info = entry.path();
        if info.extension().and_then(|e| e.to_str()) != Some("trashinfo") {
            continue;
        }
        let old = entry
            .metadata()
            .and_then(|metadata| metadata.modified())
            .ok()
            .and_then(|trashed| now.duration_since(trashed).ok())
            .is_some_and(|age| age > limit);
        if !old {
            continue;
        }
        let Some(name) = info.file_stem() else {
            continue;
        };
        let file = trash.join("files").join(name);
        let removed = match fs::symlink_metadata(&file) {
            Ok(metadata) if metadata.is_dir() => fs::remove_dir_all(&file),
            Ok(_) => fs::remove_file(&file),
            // Already gone: only its info is left
            Err(_) => Ok(()),
        };
        match removed.and_then(|()| fs::remove_file(&info)) {
            Ok(()) => deleted += 1,
            Err(error) => eprintln!("{}: {error}", file.display()),
        }
    }
    deleted
}

/// How bad the disk is: 0 fine, 1 almost full, 2 critical
pub fn level(total: u64, free: u64) -> u8 {
    if free < CRITICAL {
        2
    } else if free < (total / LOW_SHARE).min(LOW_MAX) {
        1
    } else {
        0
    }
}

/// Whether to warn now, given the last warning (its level and when)
fn should_warn(level: u8, last: Option<(u8, SystemTime)>, now: SystemTime) -> bool {
    match last {
        _ if level == 0 => false,
        None => true,
        Some((last_level, when)) => level > last_level || time_again(when, now),
    }
}

/// Whether a warning told at `when` is told again: a week later, or when
/// that is over a week ahead (the clock was wrong then)
fn time_again(when: SystemTime, now: SystemTime) -> bool {
    let apart = now
        .duration_since(when)
        .unwrap_or_else(|ahead| ahead.duration());
    apart >= AGAIN
}

fn last_warning() -> Option<(u8, SystemTime)> {
    let path = warned_file();
    let level = fs::read_to_string(&path).ok()?.trim().parse().ok()?;
    let when = fs::metadata(&path).ok()?.modified().ok()?;
    Some((level, when))
}

/// Whether this account is a child of Parental controls (it has rules)
pub fn is_child() -> bool {
    host::env("USER").is_some_and(|user| parental_rules::config_path(&user).exists())
}

/// One notification, with a button that opens a tool of Control Center.
/// Waits for it to be clicked or closed.
fn notify(title: &str, body: &str, button: &str, tool: &str) {
    let action = format!("open={button}");
    let output = host::program("notify-send")
        .args([
            "--app-name",
            tr("Control Center"),
            "--icon",
            ICON,
            "--action",
            &action,
            "--wait",
            title,
            body,
        ])
        .stdin(std::process::Stdio::null())
        .output();
    match output {
        Ok(output) if String::from_utf8_lossy(&output.stdout).trim() == "open" => {
            spawn("/usr/libexec/sterenn-tools", &["--tool", tool]);
        }
        Ok(_) => {}
        Err(error) => eprintln!("notify-send: {error}"),
    }
}

/// `--housekeeping`, the timer's run. `--backup-ended`, when a copy of the
/// family backup just ended (sterenn-backup-notice.path)
pub fn command_line(options: &[String]) -> Option<i32> {
    if options.iter().any(|arg| arg == "--housekeeping") {
        return Some(run());
    }
    if options.iter().any(|arg| arg == "--backup-ended") {
        backup::check();
        return Some(0);
    }
    None
}

/// `sterenn-tools --housekeeping`: the timer's run
pub fn run() -> i32 {
    crate::webapps::update_older();
    // (icons of older versions, not framed: the Web apps page fetches its
    // logos when it opens)
    let _ = std::fs::remove_dir_all(
        crate::system::xdg("XDG_CACHE_HOME", ".cache").join("sterenn/web-app-icons"),
    );
    backup::check();
    if trash_auto() && date_trusted(TRASH_DAYS) {
        let deleted = purge_trash(TRASH_DAYS);
        if deleted > 0 {
            println!("Deleted {deleted} files trashed more than {TRASH_DAYS} days ago");
        }
    }
    let Some(disk) = crate::maintenance::disk() else {
        return 0;
    };
    let level = level(disk.total, disk.free);
    let path = warned_file();
    if level == 0 {
        // Room again: the next time it fills up is a new warning
        let _ = fs::remove_file(&path);
        return 0;
    }
    if !disk_warning() || is_child() || !should_warn(level, last_warning(), SystemTime::now()) {
        return 0;
    }
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Err(error) = fs::write(&path, level.to_string()) {
        eprintln!("{}: {error}", path.display());
    }
    notify(
        tr("The disk is almost full"),
        &fill(
            tr("{} left. Updates and new apps need room."),
            &crate::units::size(disk.free),
        ),
        tr("Free up space"),
        "space",
    );
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    const GB: u64 = 1_000_000_000;

    #[test]
    fn levels() {
        // 128 GB disk: almost full under 12.8 GB
        assert_eq!(level(128 * GB, 20 * GB), 0);
        assert_eq!(level(128 * GB, 12 * GB), 1);
        assert_eq!(level(128 * GB, GB / 2), 2);
        // 2 TB disk: almost full under 20 GB, not 200 GB
        assert_eq!(level(2000 * GB, 100 * GB), 0);
        assert_eq!(level(2000 * GB, 19 * GB), 1);
    }

    #[test]
    fn settings_and_the_trash() {
        use std::fs::File;
        let host = host::Host::new("housekeeping");
        host.set_env("HOME", &host.path("/home/lea").to_string_lossy());
        // On unless turned off
        assert!(trash_auto() && disk_warning());
        set_trash_auto(false).unwrap();
        set_disk_warning(false).unwrap();
        assert!(!trash_auto() && !disk_warning());
        set_trash_auto(true).unwrap();
        set_trash_auto(true).unwrap();
        assert!(trash_auto());
        // Files trashed more than 30 days ago go, with their info
        let trashed = |name: &str, content: Option<&str>, days: u64| {
            if let Some(content) = content {
                host.write(
                    &format!("/home/lea/.local/share/Trash/files/{name}"),
                    content,
                );
            }
            let info = host.write(
                &format!("/home/lea/.local/share/Trash/info/{name}.trashinfo"),
                "",
            );
            let when = SystemTime::now() - Duration::from_secs(days * 24 * 3600);
            File::options()
                .write(true)
                .open(info)
                .unwrap()
                .set_modified(when)
                .unwrap();
        };
        trashed("old.txt", Some("hello"), 40);
        trashed("folder/inside.txt", Some("abc"), 40);
        trashed("new.txt", Some("abcd"), 2);
        trashed("gone.txt", None, 40);
        // (the info of the folder itself)
        trashed("folder", None, 40);
        host.write("/home/lea/.local/share/Trash/info/notes.txt", "");
        assert_eq!(trash_size(), 12);
        assert_eq!(purge_trash(TRASH_DAYS), 3);
        assert_eq!(trash_size(), 4);
        assert!(host.exists("/home/lea/.local/share/Trash/info/notes.txt"));
        // The last warning: its level and when
        assert_eq!(last_warning(), None);
        host.write("/home/lea/.local/state/sterenn/disk-warned", "1\n");
        assert_eq!(last_warning().map(|(level, _)| level), Some(1));
        // A child: an account with rules
        host.set_env("USER", "lea");
        assert!(!is_child());
        let rules = parental_rules::config_path("lea");
        fs::create_dir_all(rules.parent().unwrap()).unwrap();
        fs::write(rules, "{}").unwrap();
        assert!(is_child());
        // A setting that cannot be kept: which file, and why
        fs::remove_dir_all(host.path("/home/lea/.config/sterenn")).unwrap();
        host.write("/home/lea/.config/sterenn", "");
        let error = set_trash_auto(false).unwrap_err();
        assert!(error.contains("keep-trash"), "{error}");
        assert_eq!(command_line(&["--other".to_owned()]), None);
    }

    #[test]
    fn a_date_that_jumped_waits_before_the_trash_goes() {
        let host = host::Host::new("housekeeping-date");
        host.set_env("HOME", &host.path("/home/lea").to_string_lossy());
        host.program("timedatectl", "echo yes");
        let state = host.path("/home/lea/.local/state/sterenn");
        let (ran, jumped) = (
            state.join("housekeeping-ran"),
            state.join("housekeeping-date-jumped"),
        );
        let dated = |path: &Path, days: i64| {
            let shift = Duration::from_secs(days.unsigned_abs() * 24 * 3600);
            let when = if days < 0 {
                SystemTime::now() - shift
            } else {
                SystemTime::now() + shift
            };
            let file = fs::File::options().write(true).open(path).unwrap();
            file.set_modified(when).unwrap();
        };
        let trusted = || date_trusted(TRASH_DAYS);
        // The first run, with network time, then a run a moment later
        assert!(trusted());
        assert!(trusted());
        // The last run was 40 days ago: a jump. The runs after wait too,
        // until the date held as long as the trash.
        dated(&ran, -40);
        assert!(!trusted());
        assert!(!trusted());
        dated(&jumped, -29);
        assert!(!trusted());
        dated(&jumped, -30);
        assert!(trusted());
        assert!(!jumped.exists());
        // A date set back: the wait starts from there
        dated(&ran, 60);
        assert!(!trusted());
        assert!(!trusted());
        // Never run yet, and no network time: there too
        host.program("timedatectl", "echo no");
        fs::remove_file(&ran).unwrap();
        fs::remove_file(&jumped).unwrap();
        assert!(!trusted());
        assert!(!trusted());
        // Turned on every 40 days: the third jump ahead in a row counts
        for expected in [false, false, true, true] {
            dated(&ran, -40);
            dated(&jumped, -40);
            assert_eq!(trusted(), expected);
            assert_eq!(trusted(), expected);
        }
        // Not once the date went back
        dated(&ran, 60);
        assert!(!trusted());
        dated(&ran, -40);
        assert!(!trusted());
    }

    #[test]
    fn its_notification_opens_the_tool() {
        let host = host::Host::new("housekeeping-notify");
        host.program("notify-send", "echo open");
        host.program("sterenn-tools", "");
        notify("Title", "Body", "Free up space", "space");
        for _ in 0..500 {
            if host.calls().len() == 2 {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let calls = host.calls();
        assert!(calls[0].starts_with("notify-send --app-name"), "{calls:?}");
        assert!(calls[0].ends_with("--action open=Free up space --wait Title Body"));
        assert_eq!(calls[1], "sterenn-tools --tool space");
        // Closed without a click: nothing opens
        host.program("notify-send", "");
        notify("Title", "Body", "Free up space", "space");
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(host.calls().len(), 3);
    }

    #[test]
    fn warnings() {
        let now = SystemTime::now();
        let day = Duration::from_secs(24 * 3600);
        assert!(!should_warn(0, None, now));
        assert!(should_warn(1, None, now));
        assert!(!should_warn(1, Some((1, now - day)), now));
        assert!(should_warn(1, Some((1, now - 8 * day)), now));
        // Critical after almost full: at once
        assert!(should_warn(2, Some((1, now - day)), now));
        assert!(!should_warn(1, Some((2, now - day)), now));
        // Told by a clock that was ahead: again after a week at most
        assert!(!should_warn(1, Some((1, now + day)), now));
        assert!(should_warn(1, Some((1, now + 8 * day)), now));
    }
}
