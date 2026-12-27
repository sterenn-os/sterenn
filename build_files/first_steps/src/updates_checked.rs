// Control Center, Update: whether updates go through, for "Checked today
// at 14:05" and the warnings of the Update page and of its row. Each time
// the system is found up to date, or downloads its update, sterenn-bootc
// touches /var/lib/sterenn/update-checked, which a restart keeps. The daily
// timer runs uupd.service and Download runs uupd-manual.service: systemd
// tells when the last run since the computer started began.

use std::process::{Command, Stdio};
use std::time::UNIX_EPOCH;

use sterenn_apps::calendar::day_number;

const CHECKED: &str = "/var/lib/sterenn/update-checked";
/// Updates that did not go through at the last try are said to fail once
/// none went through for this many days: a night without the internet is
/// no problem
const FAILING_AFTER_DAYS: i64 = 2;
/// A check older than this, in days, is no proof of being up to date:
/// stable gets a new version every week
const NOT_RECENT_AFTER_DAYS: i64 = 7;

/// When updates last went through, in local time
#[derive(Clone, Debug, PartialEq)]
pub struct Checked {
    /// 1 to 12
    pub month: u32,
    /// 1 to 31
    pub day: u32,
    /// "14:05"
    pub time: String,
    /// 0: today, 1: yesterday...
    pub days_ago: i64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Health {
    /// They went through then
    Checked(Checked),
    /// They went through NOT_RECENT_AFTER_DAYS ago or more, and none failed
    /// since: the computer is seldom on long enough, or a run hangs
    NotRecently(Checked),
    /// Not yet: just installed, or no check since this version came
    #[default]
    NotYet,
    /// Not at the last try, nor for FAILING_AFTER_DAYS: since then (None:
    /// never)
    Failing(Option<Checked>),
    /// The daily automatic update is turned off, and why the version
    /// running no longer gets fixes once that is so
    Off(Option<Ended>),
    /// They go through, but the version running no longer gets fixes
    Ended(Ended),
}

/// Why the version running no longer gets security fixes
#[derive(Clone, Debug, PartialEq)]
pub enum Ended {
    /// Its support ended that day (os-release's SUPPORT_END): month, day
    Support(u32, u32),
    /// No newer version came for this many weeks
    Weeks(i64),
}

impl Health {
    /// Off, failing or ended: Update's row warns
    pub fn warns(&self) -> bool {
        matches!(self, Health::Failing(_) | Health::Off(_) | Health::Ended(_))
    }

    pub fn off(&self) -> bool {
        matches!(self, Health::Off(_))
    }
}

/// A version older than this, in days, is said to no longer get fixes:
/// stable gets a new one every week
const ENDED_AFTER_DAYS: i64 = 56;

fn output(program: &str, args: &[&str]) -> Option<String> {
    Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()
        .filter(|output| output.status.success())
        .map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
}

pub fn health() -> Health {
    let timer = output(
        "systemctl",
        &["show", "uupd.timer", "--property=UnitFileState,ActiveState"],
    );
    if timer.as_deref().is_some_and(timer_off) {
        return Health::Off(None);
    }
    let file = sterenn_apps::host::file(CHECKED);
    let noted = std::fs::metadata(&file)
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|since| since.as_secs() as i64);
    let checked = noted
        .and_then(|_| output("date", &["-r", &file.to_string_lossy(), "+%F %H:%M"]))
        .zip(output("date", &["+%F"]))
        .and_then(|(checked, today)| parse_checked(&checked, today.trim()));
    let last_run = output(
        "systemctl",
        &[
            "show",
            "uupd.service",
            "uupd-manual.service",
            "--timestamp=unix",
            "--property=ExecMainStartTimestamp,ExecMainExitTimestamp",
        ],
    )
    .and_then(|show| last_run(&show));
    // The last run did not touch the note: it did not go through
    let missed = last_run.is_some_and(|start| noted.is_none_or(|noted| noted < start));
    decide(checked, missed)
}

/// Up to date, unless the version running (45.20261205.1) is past its
/// support or too old: then nothing newer is coming, the page must not say
/// "up to date"
pub fn ended(health: Health, version: &str) -> Health {
    let support_end = sterenn_apps::edition::support_end();
    match output("date", &["+%F"]) {
        Some(today) => decide_ended(health, version, support_end.as_deref(), today.trim()),
        None => health,
    }
}

/// Failing says more already. Turned off says it too, under its own
fn decide_ended(health: Health, version: &str, support_end: Option<&str>, today: &str) -> Health {
    let ended = || ended_since(version, support_end, today);
    match health {
        Health::Checked(_) | Health::NotRecently(_) | Health::NotYet => {
            ended().map_or(health, Health::Ended)
        }
        Health::Off(_) => Health::Off(ended()),
        Health::Failing(_) | Health::Ended(_) => health,
    }
}

fn ended_since(version: &str, support_end: Option<&str>, today: &str) -> Option<Ended> {
    let today = day_number(today)?;
    if let Some(end) = support_end
        && day_number(end).is_some_and(|end| end < today)
        && let (Some(month), Some(day)) = (end.get(5..7), end.get(8..10))
        && let (Ok(month), Ok(day)) = (month.parse(), day.parse())
    {
        return Some(Ended::Support(month, day));
    }
    // 45.20261205.1: out on 2026-12-05
    let built = version.split('.').nth(1).and_then(|date| {
        let (year, rest) = date.split_at_checked(4)?;
        let (month, day) = rest.split_at_checked(2)?;
        day_number(&format!("{year}-{month}-{day}"))
    })?;
    (today - built > ENDED_AFTER_DAYS).then(|| Ended::Weeks((today - built) / 7))
}

fn decide(checked: Option<Checked>, missed: bool) -> Health {
    match checked {
        Some(checked) if missed && checked.days_ago >= FAILING_AFTER_DAYS => {
            Health::Failing(Some(checked))
        }
        Some(checked) if checked.days_ago >= NOT_RECENT_AFTER_DAYS => Health::NotRecently(checked),
        Some(checked) => Health::Checked(checked),
        None if missed => Health::Failing(None),
        None => Health::NotYet,
    }
}

/// From `systemctl show uupd.timer`: turned off (disabled, masked or
/// stopped)
fn timer_off(show: &str) -> bool {
    let value = |key: &str| {
        show.lines()
            .find_map(|line| line.strip_prefix(key))
            .map(str::trim)
            .unwrap_or_default()
    };
    value("UnitFileState=") == "disabled"
        || value("UnitFileState=").starts_with("masked")
        || matches!(value("ActiveState="), "inactive" | "failed")
}

/// From `systemctl show --timestamp=unix`'s blocks (one per service): when
/// the latest run that ended began, in seconds since 1970
fn last_run(show: &str) -> Option<i64> {
    show.split("\n\n")
        .filter_map(|block| {
            let value = |key: &str| {
                block
                    .lines()
                    .find_map(|line| line.strip_prefix(key))
                    .and_then(|value| value.trim().strip_prefix('@'))
                    .and_then(|value| value.parse::<i64>().ok())
            };
            value("ExecMainExitTimestamp=")?;
            value("ExecMainStartTimestamp=")
        })
        .max()
}

/// From the note's time ("2026-11-30 14:05") and `today` (2026-12-01)
fn parse_checked(checked: &str, today: &str) -> Option<Checked> {
    let (date, time) = checked.trim().split_once(' ')?;
    Some(Checked {
        month: date.get(5..7)?.parse().ok()?,
        day: date.get(8..10)?.parse().ok()?,
        time: sterenn_apps::hours::read(time)?,
        days_ago: day_number(today)? - day_number(date)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn checked(days_ago: i64) -> Checked {
        Checked {
            month: 11,
            day: 30,
            time: "04:02".to_owned(),
            days_ago,
        }
    }

    #[test]
    fn reads_when_updates_went_through() {
        assert_eq!(
            parse_checked("2026-11-30 04:02\n", "2026-11-30"),
            Some(checked(0))
        );
        assert_eq!(
            parse_checked("2026-11-30 04:02", "2026-12-03").map(|c| c.days_ago),
            Some(3)
        );
        assert_eq!(parse_checked("", "2026-11-30"), None);
        assert_eq!(parse_checked("2026-11-30", "2026-11-30"), None);
    }

    #[test]
    fn tells_how_updates_go() {
        // The last run went through, or none since the computer started
        // (back from a holiday): fine for a week, then no green tick
        assert_eq!(decide(Some(checked(6)), false), Health::Checked(checked(6)));
        assert_eq!(
            decide(Some(checked(7)), false),
            Health::NotRecently(checked(7))
        );
        // It did not: failing only when none went through for two days
        assert_eq!(decide(Some(checked(1)), true), Health::Checked(checked(1)));
        assert_eq!(
            decide(Some(checked(2)), true),
            Health::Failing(Some(checked(2)))
        );
        // Never: failing once tried, else not checked yet
        assert_eq!(decide(None, true), Health::Failing(None));
        assert_eq!(decide(None, false), Health::NotYet);
    }

    /// Up to date only while the version still gets fixes
    #[test]
    fn tells_when_fixes_end() {
        let fine = || Health::Checked(checked(0));
        let ended = |end, version| decide_ended(fine(), version, end, "2027-12-10");
        assert_eq!(
            ended(Some("2027-12-09"), "45.20271201"),
            Health::Ended(Ended::Support(12, 9))
        );
        // Its last day still counts
        assert_eq!(ended(Some("2027-12-10"), "45.20271201"), fine());
        // Eight weeks without a newer version, a day more
        assert_eq!(ended(None, "45.20271015.1"), fine());
        assert_eq!(ended(None, "45.20271014.1"), Health::Ended(Ended::Weeks(8)));
        // A version without a day, or a check that did not go through
        assert_eq!(ended(None, "dev-abc1234"), fine());
        let failing = Health::Failing(None);
        assert_eq!(
            decide_ended(failing.clone(), "45.20260101", None, "2027-12-10"),
            failing
        );
        // Turned off: still off, now saying why fixes ended
        let off = |end, version| decide_ended(Health::Off(None), version, end, "2027-12-10");
        assert_eq!(
            off(Some("2027-01-01"), "45.20260101"),
            Health::Off(Some(Ended::Support(1, 1)))
        );
        assert_eq!(
            off(None, "45.20271014.1"),
            Health::Off(Some(Ended::Weeks(8)))
        );
        assert_eq!(off(None, "45.20271201"), Health::Off(None));
        // Never checked, or not for a while: the version's age still tells
        for health in [Health::NotYet, Health::NotRecently(checked(30))] {
            assert_eq!(
                decide_ended(health, "45.20271014.1", None, "2027-12-10"),
                Health::Ended(Ended::Weeks(8))
            );
        }
        assert_eq!(ended(Some("someday"), "45.20271201"), fine());
    }

    #[test]
    fn reads_the_timer_and_the_runs() {
        assert!(!timer_off("UnitFileState=enabled\nActiveState=active\n"));
        assert!(timer_off("UnitFileState=disabled\nActiveState=inactive\n"));
        assert!(timer_off("UnitFileState=masked\nActiveState=inactive\n"));
        assert!(timer_off("UnitFileState=enabled\nActiveState=inactive\n"));
        assert!(!timer_off(""));
        // The timer's run ended. The Download button's run goes on (no end
        // yet)
        let show = "ExecMainStartTimestamp=@1764471600\nExecMainExitTimestamp=@1764471731\n\n\
                    ExecMainStartTimestamp=@1764500000\nExecMainExitTimestamp=\n";
        assert_eq!(last_run(show), Some(1_764_471_600));
        assert_eq!(
            last_run("ExecMainStartTimestamp=\nExecMainExitTimestamp=\n"),
            None
        );
        assert_eq!(last_run(""), None);
    }
}
