// Sterenn OS Tools, Update: when the system last looked for an update and
// found its way, for "Checked today at 14:05" (updates_page.rs). The daily
// timer runs uupd.service and Check now runs uupd-manual.service: systemd
// keeps when each one last ended, and how, readable without root.

use std::process::{Command, Stdio};

use sterenn_apps::parental_rules::day_number;

/// The last check that went well, in local time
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

/// The last check that went well, None when none is known (or when the
/// last run of each failed)
pub fn last() -> Option<Checked> {
    let output = |program: &str, args: &[&str]| {
        Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()
            .map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
    };
    let show = output(
        "systemctl",
        &[
            "show",
            "uupd.service",
            "uupd-manual.service",
            "--property=Result,ExecMainExitTimestamp",
        ],
    )?;
    let today = output("date", &["+%F"])?;
    parse(&show, today.trim())
}

/// From `systemctl show`'s blocks (one per service, a blank line between
/// them): the latest end of a run that went well, and how many days ago
/// it was from `today` (2026-11-30)
fn parse(show: &str, today: &str) -> Option<Checked> {
    let today = day_number(today)?;
    show.split("\n\n")
        .filter_map(|block| {
            let value = |key: &str| {
                block
                    .lines()
                    .find_map(|line| line.strip_prefix(key))
                    .map(str::trim)
            };
            if value("Result=")? != "success" {
                return None;
            }
            // "Mon 2026-11-30 14:05:11 CET" (systemd does not translate it)
            let mut words = value("ExecMainExitTimestamp=")?.split_whitespace();
            words.next()?;
            let date = words.next()?;
            let time = words.next()?.get(..5)?;
            Some((date.to_owned(), time.to_owned()))
        })
        .max()
        .and_then(|(date, time)| {
            Some(Checked {
                month: date.get(5..7)?.parse().ok()?,
                day: date.get(8..10)?.parse().ok()?,
                days_ago: today - day_number(&date)?,
                time,
            })
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_days() {
        assert_eq!(day_number("1970-01-01"), Some(0));
        assert_eq!(day_number("2000-03-01"), Some(11_017));
        assert_eq!(day_number("2026-11-30"), Some(20_787));
        assert_eq!(day_number("2026-13-01"), None);
        assert_eq!(day_number("2026-11"), None);
    }

    #[test]
    fn reads_the_last_check_that_went_well() {
        let show = "Result=success\nExecMainExitTimestamp=Mon 2026-11-30 04:02:11 CET\n\n\
                    Result=success\nExecMainExitTimestamp=Sun 2026-11-29 18:45:03 CET\n";
        assert_eq!(
            parse(show, "2026-11-30"),
            Some(Checked {
                month: 11,
                day: 30,
                time: "04:02".to_owned(),
                days_ago: 0,
            })
        );
        // The timer failed (no network): Check now's run, the day before
        let show = "Result=exit-code\nExecMainExitTimestamp=Mon 2026-11-30 04:02:11 CET\n\n\
                    Result=success\nExecMainExitTimestamp=Sun 2026-11-29 18:45:03 CET\n";
        let checked = parse(show, "2026-12-01").unwrap();
        assert_eq!((checked.day, checked.days_ago), (29, 2));
        // Never run
        let show = "Result=success\nExecMainExitTimestamp=\n\n\
                    Result=success\nExecMainExitTimestamp=n/a\n";
        assert_eq!(parse(show, "2026-11-30"), None);
        assert_eq!(parse("", "2026-11-30"), None);
    }
}
