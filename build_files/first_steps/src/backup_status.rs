// When the files of the account in use were last backed up (Déjà Dup, set
// up by each person), for Sterenn OS Tools' Your computer and the parental
// controls' family check-up.

use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

/// A backup older than this many days asks for attention
pub const BACKUP_DAYS: u64 = 14;

pub const DEJA_DUP: &str = "deja-dup";

#[derive(Clone, Debug, PartialEq)]
pub enum Backup {
    Never,
    /// Days since the last one
    Last(u64),
}

/// None: Déjà Dup is not installed
pub fn last_backup() -> Option<Backup> {
    if !crate::system::in_path(DEJA_DUP) {
        return None;
    }
    let output = Command::new("gsettings")
        .args(["get", "org.gnome.DejaDup", "last-backup"])
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let last = String::from_utf8_lossy(&output.stdout)
        .trim()
        .trim_matches('\'')
        .to_owned();
    if last.is_empty() {
        return Some(Backup::Never);
    }
    let output = Command::new("date")
        .args(["-d", &last, "+%s"])
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let then: u64 = String::from_utf8_lossy(&output.stdout)
        .trim()
        .parse()
        .ok()?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(then, |now| now.as_secs());
    Some(Backup::Last(now.saturating_sub(then) / 86_400))
}
