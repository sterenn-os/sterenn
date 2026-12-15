// The family backup's notifications, in an administrator's session: when
// its copies are damaged, its drive is full or almost full, or its copies
// were deleted from it,
// right after a copy (sterenn-backup-notice.path watches the file each
// copy writes as it ends), and when the last copy is getting old, at
// housekeeping's runs.
// The same one comes back after a week while nothing changed; none once
// the backup is fine again. Not in other sessions: only a parent can
// choose another drive.

use super::{AGAIN, notify};
use crate::i18n::{fill, tr, tr_n};
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};
use sterenn_apps::backup_status::{BACKUP_DAYS, Family, Problem};

fn warned_file() -> PathBuf {
    crate::system::xdg("XDG_STATE_HOME", ".local/state")
        .join("sterenn")
        .join("backup-warned")
}

/// How long the news of copies deleted from the drive is told (it stands
/// before the others meanwhile)
const RESTARTED_DAYS: u64 = 3;

/// What to tell: its name (to tell it once), its title and its text
fn notice(family: &Family, now: u64) -> Option<(&'static str, String, String)> {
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
    if family.state.problem == Some(Problem::Full) {
        return Some((
            "full",
            tr("The backup drive is full").to_owned(),
            fill(tr("Free up room on “{}”, or choose another drive."), name),
        ));
    }
    if family
        .state
        .restarted
        .is_some_and(|at| now.saturating_sub(at) < RESTARTED_DAYS * 86_400)
    {
        return Some((
            "restarted",
            fill(tr("The backup on “{}” started again"), name),
            tr("Its folder was deleted from the drive: the copies made before are lost.")
                .to_owned(),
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
        Some((told, when)) => {
            told != what
                || now
                    .duration_since(when)
                    .is_ok_and(|elapsed| elapsed >= AGAIN)
        }
    }
}

/// The notification the backup needs, if any (a parent's session only)
pub fn check() {
    let path = warned_file();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |now| now.as_secs());
    let Some((what, title, body)) = Family::read()
        .as_ref()
        .and_then(|family| notice(family, now))
    else {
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
    fn copies_deleted_from_the_drive_are_told_for_a_few_days() {
        let now = 1_800_000_000;
        let family = |restarted: Option<u64>| Family {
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
                restarted,
                ..State::default()
            },
            plugged: true,
            last: Some((0, "18:02".to_owned())),
        };
        let told = |restarted| notice(&family(restarted), now).map(|(what, ..)| what);
        assert_eq!(told(Some(now - 3600)), Some("restarted"));
        assert_eq!(told(Some(now - 4 * 86_400)), None);
        assert_eq!(told(None), None);
        let mut damaged = family(None);
        damaged.state.damaged = Some(now);
        assert_eq!(
            notice(&damaged, now).map(|(what, ..)| what),
            Some("damaged")
        );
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
    }
}
