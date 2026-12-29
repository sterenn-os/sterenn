// The family backup's notifications, in an administrator's session: when
// its copies are damaged or miss files, its drive holds none of them, is
// full or almost full, when copies fail with the drive plugged in, or the
// first copy did not end, right after a copy (sterenn-backup-notice.path
// watches the file each copy writes as it ends), and when the last copy is
// getting old, at housekeeping's runs.
// The same one comes back after a week while nothing changed. None once
// the backup is fine again. Not in other sessions: only a parent can
// choose another drive.

use super::{notify, time_again};
use crate::i18n::{fill, tr, tr_n};
use std::fs;
use std::path::PathBuf;
use std::time::SystemTime;
use sterenn_apps::backup_status::{BACKUP_DAYS, Family, Problem};

fn warned_file() -> PathBuf {
    crate::system::xdg("XDG_STATE_HOME", ".local/state")
        .join("sterenn")
        .join("backup-warned")
}

/// What to tell: its name (to tell it once), its title and its text
fn notice(family: &Family) -> Option<(&'static str, String, String)> {
    let name = &family.config.name;
    if family.state.copying {
        return None;
    }
    if family.damaged() {
        return Some((
            "damaged",
            fill(tr("The copies on “{}” are damaged"), name),
            tr("Start a new backup: a first copy is made again, and the damaged copies stay on the drive, set aside.").to_owned(),
        ));
    }
    if family.state.problem == Some(Problem::Other) {
        return Some((
            "other",
            fill(tr("“{}” holds no copies of this backup"), name),
            tr("Plug in the right drive, or start a new backup on this one.").to_owned(),
        ));
    }
    if family.state.problem == Some(Problem::Full) {
        return Some((
            "full",
            tr("The backup drive is full").to_owned(),
            fill(tr("Free up room on “{}”, or choose another drive."), name),
        ));
    }
    if family.failing() {
        return Some((
            "failed",
            tr("The family backup does not work").to_owned(),
            tr("Try Back up now in Protect your files.").to_owned(),
        ));
    }
    // (a first copy cut short, the drive gone since: plugging it in again
    // makes it)
    if family.days().is_none()
        && !family.plugged
        && matches!(
            family.state.problem,
            Some(Problem::Gone | Problem::Cut | Problem::Failed)
        )
    {
        return Some((
            "first",
            tr("The family backup has no copy yet").to_owned(),
            fill(
                tr("Plug in the drive “{}”: the copy starts by itself."),
                name,
            ),
        ));
    }
    match family.days()? {
        days if days > BACKUP_DAYS => Some((
            "old",
            fill(
                tr_n(
                    "Your last backup is {} day old",
                    "Your last backup is {} days old",
                    days,
                ),
                &days.to_string(),
            ),
            fill(
                tr("Plug in the drive “{}”: the copy is made again by itself."),
                name,
            ),
        )),
        _ if family.incomplete() => {
            let (title, caption) = crate::tools_backup::files_missing(family);
            Some(("incomplete", title, caption))
        }
        _ if family.almost_full() => Some((
            "almost-full",
            tr("The backup drive is almost full").to_owned(),
            crate::tools_backup::room_left(family),
        )),
        _ => None,
    }
}

/// Whether to tell `what` now, given what was told last and when
fn should_tell(what: &str, last: Option<(String, SystemTime)>, now: SystemTime) -> bool {
    match last {
        None => true,
        Some((told, when)) => told != what || time_again(when, now),
    }
}

/// The notification the backup needs, if any (a parent's session only)
pub fn check() {
    let path = warned_file();
    let Some((what, title, body)) = Family::read().as_ref().and_then(notice) else {
        // (fine again: the next problem is told at once)
        let _ = fs::remove_file(&path);
        return;
    };
    let last = fs::read_to_string(&path).ok().and_then(|told| {
        let when = fs::metadata(&path).ok()?.modified().ok()?;
        Some((told.trim().to_owned(), when))
    });
    if !sterenn_apps::system::is_admin() || !should_tell(what, last, SystemTime::now()) {
        return;
    }
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Err(error) = fs::write(&path, what) {
        eprintln!("{}: {error}", path.display());
    }
    notify(&title, &body, tr("Open"), "backup");
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use sterenn_apps::backup_status::{Config, State};

    #[test]
    fn what_the_backup_needs_is_told() {
        let family = |problem: Option<Problem>, plugged: bool, days: Option<u64>| Family {
            config: Config {
                disk: "1b2c-3d4e".to_owned(),
                name: "SanDisk".to_owned(),
                capacity: 0,
                left_out: Vec::new(),
                family: true,
                protected: true,
                computer: "marie-pc_3f9a1c".to_owned(),
            },
            state: State {
                problem,
                ..State::default()
            },
            plugged,
            last: days.map(|days| (days, "18:02".to_owned())),
        };
        let told =
            |problem, plugged, days| notice(&family(problem, plugged, days)).map(|(what, ..)| what);
        assert_eq!(told(None, true, Some(0)), None);
        // A drive that holds none of the copies
        assert_eq!(told(Some(Problem::Other), true, Some(0)), Some("other"));
        // Copies that fail with the drive plugged in: before the first one,
        // or two days after the last
        assert_eq!(told(Some(Problem::Failed), true, None), Some("failed"));
        assert_eq!(told(Some(Problem::Failed), true, Some(1)), None);
        assert_eq!(told(Some(Problem::Failed), true, Some(2)), Some("failed"));
        assert_eq!(told(Some(Problem::Failed), true, Some(20)), Some("failed"));
        // A first copy cut short, the drive gone since: plug it in. One
        // stopped on purpose: nothing
        assert_eq!(told(Some(Problem::Gone), false, None), Some("first"));
        assert_eq!(told(Some(Problem::Cut), false, None), Some("first"));
        assert_eq!(told(Some(Problem::Stopped), false, None), None);
        // Getting old, the drive away
        assert_eq!(told(None, false, Some(20)), Some("old"));
        let mut incomplete = family(None, true, Some(0));
        incomplete.state.unread = 3;
        assert_eq!(
            notice(&incomplete).map(|(what, title, _)| (what, title)),
            Some(("incomplete", "3 files could not be copied".to_owned()))
        );
        let mut damaged = family(None, true, Some(0));
        damaged.state.damaged = Some(1_800_000_000);
        assert_eq!(notice(&damaged).map(|(what, ..)| what), Some("damaged"));
    }

    #[test]
    fn each_notice_is_told_once_a_week() {
        let now = SystemTime::now();
        let day = Duration::from_secs(24 * 3600);
        assert!(should_tell("full", None, now));
        assert!(!should_tell("full", Some(("full".into(), now - day)), now));
        assert!(should_tell(
            "full",
            Some(("full".into(), now - 8 * day)),
            now
        ));
        // Another problem: at once
        assert!(should_tell(
            "full",
            Some(("almost-full".into(), now - day)),
            now
        ));
        // Told by a clock that was ahead: again after a week at most
        for (days, again) in [(1, false), (8, true)] {
            let last = Some(("full".into(), now + days * day));
            assert_eq!(should_tell("full", last, now), again);
        }
    }
}
