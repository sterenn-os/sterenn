// Sterenn OS Tools, Update: whether updates go through, for "Checked today
// at 14:05" and the warnings of the Updates page and the toolbox. Each time
// the system is found up to date, or downloads its update, sterenn-bootc
// touches /var/lib/sterenn/update-checked, which a restart keeps. The daily
// timer runs uupd.service and Check now runs uupd-manual.service: systemd
// tells when the last run since the computer started began.

use std::process::{Command, Stdio};
use std::time::UNIX_EPOCH;

use sterenn_apps::parental_rules::day_number;

const CHECKED: &str = "/var/lib/sterenn/update-checked";
/// Updates that did not go through at the last try are said to fail once
/// none went through for this many days: a night without the internet is
/// no problem
const FAILING_AFTER_DAYS: i64 = 2;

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
    /// Not yet: just installed, or no check since this version came
    #[default]
    NotYet,
    /// Not at the last try, nor for FAILING_AFTER_DAYS: since then (None:
    /// never)
    Failing(Option<Checked>),
    /// The daily automatic update is turned off
    Off,
}

impl Health {
    /// Off or failing: the toolbox warns
    pub fn warns(&self) -> bool {
        matches!(self, Health::Failing(_) | Health::Off)
    }
}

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
        return Health::Off;
    }
    let noted = std::fs::metadata(CHECKED)
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|since| since.as_secs() as i64);
    let checked = noted
        .and_then(|_| output("date", &["-r", CHECKED, "+%F %H:%M"]))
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

fn decide(checked: Option<Checked>, missed: bool) -> Health {
    match checked {
        Some(checked) if missed && checked.days_ago >= FAILING_AFTER_DAYS => {
            Health::Failing(Some(checked))
        }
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
        time: time.get(..5)?.to_owned(),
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
        // (back from a holiday): fine
        assert_eq!(decide(Some(checked(9)), false), Health::Checked(checked(9)));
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

    #[test]
    fn reads_the_timer_and_the_runs() {
        assert!(!timer_off("UnitFileState=enabled\nActiveState=active\n"));
        assert!(timer_off("UnitFileState=disabled\nActiveState=inactive\n"));
        assert!(timer_off("UnitFileState=masked\nActiveState=inactive\n"));
        assert!(timer_off("UnitFileState=enabled\nActiveState=inactive\n"));
        assert!(!timer_off(""));
        // The timer's run ended; Check now's runs now (no end yet)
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
