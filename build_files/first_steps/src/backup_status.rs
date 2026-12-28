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
    let from = counted_from("backup-ahead", then, now());
    Some(Backup::Last(now().saturating_sub(from) / 86_400))
}

/// The moment a copy's age counts from. One dated after now was made while
/// the clock was wrong, or it is wrong now: it counts from when this account
/// first saw it so (kept in `note`), else it would never look old.
fn counted_from(note: &str, copy: u64, now: u64) -> u64 {
    if copy <= now {
        return copy;
    }
    let path = crate::system::xdg("XDG_STATE_HOME", ".local/state")
        .join("sterenn")
        .join(note);
    let seen = std::fs::read_to_string(&path).ok().and_then(|text| {
        let (of, seen) = text.trim().split_once(' ')?;
        Some((of.parse::<u64>().ok()?, seen.parse::<u64>().ok()?))
    });
    if let Some((of, seen)) = seen
        && of == copy
        && seen <= now
    {
        return seen;
    }
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Err(error) = std::fs::write(&path, format!("{copy} {now}\n")) {
        eprintln!("{}: {error}", path.display());
    }
    now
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
    /// time ("18:02"). None: none yet
    pub last: Option<(u64, String)>,
}

impl Family {
    /// None: not set up
    pub fn read() -> Option<Family> {
        let config = Config::load()?;
        let state = State::load();
        let last = state.last.and_then(|last| {
            let now = now();
            let from = counted_from("family-backup-ahead", last, now);
            let [now, from, then] = <[Local; 3]>::try_from(local(&[now, from, last])).ok()?;
            Some((u64::try_from(now.day - from.day).unwrap_or(0), then.clock))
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

    /// The last copy misses files that this computer's disk could not read
    pub fn incomplete(&self) -> bool {
        self.state.unread > 0 && self.days().is_some()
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
    /// 1 (Monday) to 7, the month 1 to 12, the day of the month, the hour
    /// (hours.rs)
    pub weekday: u32,
    pub month: u32,
    pub mday: u32,
    pub clock: String,
}

/// Moments (seconds since 1970) in local time, with one call to date.
/// Empty when it could not tell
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
    Some(Local {
        day: crate::calendar::day_number_of(year, month.into(), mday.into())?,
        weekday: weekday.parse().ok()?,
        month,
        mday,
        clock: crate::hours::read(clock)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A copy dated ahead ages from the day it was first seen so, or it
    /// would say "0 days" until its date
    #[test]
    fn a_copy_dated_ahead_gets_older() {
        const DAY: u64 = 86_400;
        let host = crate::host::Host::new("backup-ahead");
        host.unset_env("XDG_STATE_HOME");
        let now = 1_798_304_400;
        let note = "/home/lea/.local/state/sterenn/ahead";
        let from = |copy: u64, now: u64| counted_from("ahead", copy, now);
        assert_eq!(from(now - DAY, now), now - DAY);
        assert!(!host.exists(note));
        let copy = now + 400 * DAY;
        assert_eq!(from(copy, now), now);
        assert_eq!(from(copy, now + 15 * DAY), now);
        // Another one: from today again, and as it says once it is past
        assert_eq!(from(copy + 1, now + 15 * DAY), now + 15 * DAY);
        assert_eq!(from(copy + 1, now + 20 * DAY), now + 15 * DAY);
        assert_eq!(from(copy + 1, copy + DAY), copy + 1);
        // Seen first by a clock that was itself ahead
        assert_eq!(from(copy + 1, now), now);
        // A note that says nothing
        host.write(note, "soon\n");
        assert_eq!(from(copy, now), now);
    }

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
