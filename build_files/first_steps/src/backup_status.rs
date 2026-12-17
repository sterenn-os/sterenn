// Where the backups stand, for Control Center's The essentials and the
// parental controls' family check-up: the family backup a parent set up
// (sterenn-backup, backup.rs), and the account's own one, made with the
// Backups app (Déjà Dup) for the network or online.

use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};
pub use sterenn_core::backup_files::{self, Config, FAMILY, Problem, State};

/// A backup older than this many days asks for attention
pub const BACKUP_DAYS: u64 = 14;

pub const DEJA_DUP: &str = "deja-dup";

#[derive(Clone, Debug, PartialEq)]
pub enum Backup {
    Never,
    /// Days since the last one
    Last(u64),
}

/// The Backups app's last copy of this account (None: the app is not
/// installed)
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

/// The family backup, once a parent set it up (Control Center, Protect
/// your files): what was chosen, where the copy stands (both written by
/// sterenn-backup, readable by everyone), and whether its drive is here
#[derive(Clone, Debug, PartialEq)]
pub struct Family {
    pub config: Config,
    pub state: State,
    pub plugged: bool,
    /// The last whole copy: days ago, in days of the calendar, and at what
    /// time ("18:02"); None: none yet
    pub last: Option<(u64, String)>,
}

impl Family {
    /// None: not set up
    pub fn read() -> Option<Family> {
        let config = Config::load()?;
        let state = State::load();
        let last = state.last.and_then(|last| {
            let [now, then] = <[Local; 2]>::try_from(local(&[now(), last])).ok()?;
            Some((u64::try_from(now.day - then.day).unwrap_or(0), then.clock))
        });
        Some(Family {
            plugged: backup_files::disk_path(&config.disk).exists(),
            state,
            config,
            last,
        })
    }

    /// Days since the last whole copy (None: none yet)
    pub fn days(&self) -> Option<u64> {
        self.last.as_ref().map(|(days, _)| *days)
    }

    /// Reading part of the copies again found damage: a new backup helps
    pub fn damaged(&self) -> bool {
        self.state.damaged.is_some()
    }

    /// The drive is plugged in, yet the copies do not go through: the last
    /// try failed, with no whole copy for two days
    pub fn failing(&self) -> bool {
        self.plugged
            && self.state.problem == Some(Problem::Failed)
            && self.days().is_none_or(|days| days >= 2)
    }

    /// Little room left on the drive, the last copy done all the same
    pub fn almost_full(&self) -> bool {
        self.state.problem.is_none()
            && self
                .state
                .free
                .is_some_and(|free| backup_files::almost_full(free, self.state.size))
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |now| now.as_secs())
}

/// A moment as the clock of this computer says it
#[derive(Clone, Debug, PartialEq)]
pub struct Local {
    /// Days since 1970-01-01 here, to count days between two moments
    pub day: i64,
    /// 1 (Monday) to 7, the month 1 to 12, the day of the month, "18:02"
    pub weekday: u32,
    pub month: u32,
    pub mday: u32,
    pub clock: String,
}

/// Moments (seconds since 1970) in local time, with one call to date;
/// empty when it could not tell
pub fn local(moments: &[u64]) -> Vec<Local> {
    use std::io::Write;
    let child = Command::new("date")
        .args(["-f", "-", "+%Y %m %d %u %H:%M"])
        .env("LC_ALL", "C")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut child) = child else {
        return Vec::new();
    };
    if let Some(mut stdin) = child.stdin.take() {
        let lines: String = moments.iter().map(|at| format!("@{at}\n")).collect();
        let _ = stdin.write_all(lines.as_bytes());
    }
    let Ok(output) = child.wait_with_output() else {
        return Vec::new();
    };
    let read: Vec<Local> = String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(parse_local)
        .collect();
    if read.len() == moments.len() {
        read
    } else {
        Vec::new()
    }
}

/// "2026 12 06 7 17:40"
fn parse_local(line: &str) -> Option<Local> {
    let fields: Vec<&str> = line.split_whitespace().collect();
    let [year, month, mday, weekday, clock] = fields[..] else {
        return None;
    };
    let (year, month, mday): (i64, u32, u32) =
        (year.parse().ok()?, month.parse().ok()?, mday.parse().ok()?);
    // Days from the civil date (Howard Hinnant's algorithm)
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let of_era = y - era * 400;
    let of_year = (153 * ((i64::from(month) + 9) % 12) + 2) / 5 + i64::from(mday) - 1;
    let of_cycle = of_era * 365 + of_era / 4 - of_era / 100 + of_year;
    Some(Local {
        day: era * 146_097 + of_cycle - 719_468,
        weekday: weekday.parse().ok()?,
        month,
        mday,
        clock: clock.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_days_are_counted() {
        let sunday = parse_local("2026 12 06 7 17:40").expect("a moment");
        assert_eq!((sunday.weekday, sunday.month, sunday.mday), (7, 12, 6));
        assert_eq!(sunday.clock, "17:40");
        let tuesday = parse_local("2026 12 08 2 09:05").expect("a moment");
        assert_eq!(tuesday.day - sunday.day, 2);
        // (1970-01-01, and across the end of a year)
        assert_eq!(
            parse_local("1970 01 01 4 00:00").map(|day| day.day),
            Some(0)
        );
        let new_year = parse_local("2027 01 01 5 00:10").expect("a moment");
        assert_eq!(new_year.day - tuesday.day, 24);
        assert_eq!(parse_local("tomorrow"), None);
    }
}
