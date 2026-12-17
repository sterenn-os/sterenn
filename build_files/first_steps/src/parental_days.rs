// Parental controls: a child's history, the days of its screen time kept a
// year for the parent's "History" tab (parental_history.rs).
//
// The service keeps the last week in the time used file (parental_rules.rs,
// written every few seconds). When a day ends, it puts those days in the
// history too, one file a month, for the adults only:
//   /var/lib/sterenn/parental-controls/<user>.history/<YYYY-MM>.json
//       [{"date": "2026-11-21", "weekday": 6, "seconds": 5400,
//         "apps": {...}, "hours": [0, ..., 1800, ...]}, ...]
// About 1 KB a day: less than half a megabyte a year.

use crate::parental_rules::{Day, Usage, day_number};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Months kept besides the current one: a year at least
pub const HISTORY_MONTHS: i64 = 12;

/// The date of a day number (days since 1970-01-01): (year, month, day)
pub fn date_of(day: i64) -> (i64, u32, u32) {
    // Howard Hinnant's civil_from_days
    let z = day + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// 1 = Monday ... 7 = Sunday, of a day number (1970-01-01 was a Thursday)
pub fn weekday_of(day: i64) -> u32 {
    (day + 3).rem_euclid(7) as u32 + 1
}

/// The folder of an account's history: one file a month
pub fn history_dir(user: &str) -> PathBuf {
    crate::parental_rules::state_dir().join(format!("{user}.history"))
}

/// A month as a number, to count months: 2026-11 is 2026 * 12 + 10
fn month_number(month: &str) -> Option<i64> {
    let (y, m) = month.split_once('-')?;
    let (y, m) = (y.parse::<i64>().ok()?, m.parse::<i64>().ok()?);
    (month.len() == 7 && (1..=12).contains(&m)).then(|| y * 12 + m - 1)
}

/// The days of a month's file
fn month_days(path: &Path) -> Vec<Day> {
    let value: Value = crate::parental_files::read(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default();
    value
        .as_array()
        .into_iter()
        .flatten()
        .map(Day::from_value)
        .filter(|day| day_number(&day.date).is_some())
        .collect()
}

/// Puts days in the history (the service, once a day: the days of the
/// time used file, which keeps only a week), each in its month's file, and
/// removes the months older than HISTORY_MONTHS before `today`'s. Not when
/// `today` is more than a month after the days put in: the clock may be
/// wrong, and nothing is removed until a day of `today`'s month is put in.
/// A day already there is replaced, so this can be done again. `readers`: the
/// administrators' group, the only one that reads it (a child reads
/// neither another child's history nor its own, which only the parent's
/// window shows).
pub fn archive(user: &str, days: &[Day], today: &str, readers: Option<u32>) -> std::io::Result<()> {
    archive_in(&history_dir(user), days, today, readers)
}

/// Makes an account's history readable by root and `readers` only (see
/// archive), as the service starts: histories written before were open
/// to the accounts outside the children's group
pub fn restrict_history(user: &str, readers: Option<u32>) -> std::io::Result<()> {
    let dir = history_dir(user);
    if !dir.is_dir() {
        return Ok(());
    }
    restrict(&dir, 0o750, readers)?;
    for entry in std::fs::read_dir(&dir)?.flatten() {
        if entry.file_type().is_ok_and(|kind| kind.is_file()) {
            restrict(&entry.path(), 0o640, readers)?;
        }
    }
    Ok(())
}

/// The month of a day, "2026-11" (None for a date not written that way)
fn month_of(day: &Day) -> Option<&str> {
    day_number(&day.date)?;
    day.date
        .get(..7)
        .filter(|month| month_number(month).is_some())
}

/// Gives a file or a folder this mode, and to the `readers` group when it
/// is known. Rights are given, never taken from a group: a process can
/// leave its groups behind (in a container), not join one.
fn restrict(path: &Path, mode: u32, readers: Option<u32>) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    if readers.is_some() {
        crate::host::chown(path, Some(0), readers)?;
    }
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
}

fn archive_in(dir: &Path, days: &[Day], today: &str, readers: Option<u32>) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    restrict(dir, 0o750, readers)?;
    let mut months: BTreeMap<&str, Vec<&Day>> = BTreeMap::new();
    for day in days {
        if let Some(month) = month_of(day) {
            months.entry(month).or_default().push(day);
        }
    }
    let newest = days
        .iter()
        .filter_map(|day| month_number(month_of(day)?))
        .max();
    let oldest = month_number(today.get(..7).unwrap_or_default())
        .filter(|month| newest.is_some_and(|newest| *month <= newest + 1))
        .map(|m| m - HISTORY_MONTHS);
    for (month, new) in months {
        if oldest.is_some_and(|oldest| month_number(month).is_none_or(|m| m < oldest)) {
            continue;
        }
        let path = dir.join(format!("{month}.json"));
        let mut kept: BTreeMap<String, Day> = month_days(&path)
            .into_iter()
            .map(|day| (day.date.clone(), day))
            .collect();
        for day in new {
            kept.insert(day.date.clone(), day.clone());
        }
        let text = Value::Array(kept.values().map(Day::to_value).collect()).to_string();
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, text)?;
        restrict(&tmp, 0o640, readers)?;
        std::fs::rename(&tmp, &path)?;
    }
    for entry in std::fs::read_dir(dir)?.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let month = name.strip_suffix(".json").and_then(month_number);
        if let (Some(month), Some(oldest)) = (month, oldest)
            && month < oldest
        {
            std::fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}

/// Every day known of an account, oldest first: the history, then the time
/// used file (newer, it wins for the same day)
pub fn all_days(user: &str, usage: &Usage) -> Vec<Day> {
    days_in(&history_dir(user), usage)
}

fn days_in(dir: &Path, usage: &Usage) -> Vec<Day> {
    let mut days: BTreeMap<i64, Day> = BTreeMap::new();
    let months = crate::parental_files::list(dir)
        .into_iter()
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"));
    for month in months {
        for day in month_days(&month) {
            if let Some(number) = day_number(&day.date) {
                days.insert(number, day);
            }
        }
    }
    for day in usage.history.iter().chain([&usage.today]) {
        if let Some(number) = day_number(&day.date) {
            days.insert(number, day.clone());
        }
    }
    days.into_values().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_of_day_numbers() {
        for date in [
            "1970-01-01",
            "2024-02-29",
            "2026-11-21",
            "2026-12-31",
            "2027-01-01",
            // (the ends of centuries and of the 400-year cycle)
            "2000-02-29",
            "2000-03-01",
            "2100-02-28",
            "2100-03-01",
            "2400-02-29",
            "9999-12-31",
        ] {
            let (y, m, d) = date_of(day_number(date).unwrap());
            assert_eq!(format!("{y}-{m:02}-{d:02}"), date);
        }
        // 2026-11-23 was a Monday, 2026-11-29 a Sunday
        assert_eq!(weekday_of(day_number("2026-11-23").unwrap()), 1);
        assert_eq!(weekday_of(day_number("2026-11-29").unwrap()), 7);
        assert_eq!(month_number("2026-11"), Some(2026 * 12 + 10));
        assert_eq!(month_number("2026-13"), None);
    }

    #[test]
    fn an_account_s_days() {
        let host = crate::host::Host::new("parental-days-account");
        let day = |date: &str, seconds: u64| Day {
            date: date.into(),
            seconds,
            ..Default::default()
        };
        assert!(all_days("lea", &Usage::default()).is_empty());
        archive(
            "lea",
            &[day("2026-11-30", 60), day("2026-12-01", 120)],
            "2026-12-02",
            None,
        )
        .unwrap();
        assert!(host.exists(&format!(
            "{}/lea.history/2026-11.json",
            crate::parental_rules::STATE_DIR
        )));
        // (a file that is not a month's is not read, whatever it holds)
        host.write(
            &format!(
                "{}/lea.history/2026-10.json.old",
                crate::parental_rules::STATE_DIR
            ),
            r#"[{"date": "2026-10-01", "seconds": 5}]"#,
        );
        let usage = Usage {
            today: day("2026-12-02", 30),
            ..Default::default()
        };
        let days: Vec<(String, u64)> = all_days("lea", &usage)
            .into_iter()
            .map(|day| (day.date, day.seconds))
            .collect();
        let line = |date: &str, seconds: u64| (date.to_owned(), seconds);
        assert_eq!(
            days,
            [
                line("2026-11-30", 60),
                line("2026-12-01", 120),
                line("2026-12-02", 30)
            ]
        );
    }

    #[test]
    fn days_are_kept_a_year() {
        let dir = std::env::temp_dir().join(format!("sterenn-days-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let day = |date: &str, seconds: u64| {
            let mut day = Day {
                date: date.into(),
                ..Default::default()
            };
            day.add(16, seconds);
            day
        };
        let days = [
            day("2025-10-31", 60),
            day("2025-11-30", 60),
            day("2026-11-20", 600),
        ];
        archive_in(&dir, &days, "2026-11-21", None).expect("archive");
        // The month 13 months back is not kept; the one 12 months back is
        let mut months: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        months.sort();
        assert_eq!(months, ["2025-11.json", "2026-11.json"]);
        // Again, with the day's time grown: replaced, not added
        archive_in(&dir, &[day("2026-11-20", 900)], "2026-11-21", None).expect("archive");
        let kept = month_days(&dir.join("2026-11.json"));
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].seconds, 900);
        assert_eq!(kept[0].hours[16], 900);
        // A clock far ahead (more than a month after the days put in):
        // nothing is removed
        archive_in(&dir, &[day("2026-11-21", 60)], "2028-01-05", None).expect("archive");
        assert!(dir.join("2025-11.json").exists());
        // A month later than a year: the old month goes
        archive_in(&dir, &[day("2026-11-21", 60)], "2026-12-01", None).expect("archive");
        assert!(!dir.join("2025-11.json").exists());
        // Readable by its owner and the readers' group only
        use std::os::unix::fs::PermissionsExt;
        let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&dir), 0o750);
        assert_eq!(mode(&dir.join("2026-11.json")), 0o640);
        // Every day, the time used file's last
        let usage = Usage {
            today: day("2026-11-21", 60),
            history: vec![day("2026-11-20", 1200)],
            ahead: None,
        };
        let all = days_in(&dir, &usage);
        assert_eq!(
            all.iter()
                .map(|d| (d.date.as_str(), d.seconds))
                .collect::<Vec<_>>(),
            [("2026-11-20", 1200), ("2026-11-21", 60)]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_damaged_date_is_left_out() {
        let day = |date: &str| Day {
            date: date.into(),
            ..Default::default()
        };
        assert_eq!(month_of(&day("2026-11-21")), Some("2026-11"));
        // Dates day_number reads, but not written as a month's file is named
        for date in ["1-1-1", "2026-1-21", "é026-11-21", "", "2026-11"] {
            assert_eq!(month_of(&day(date)), None, "{date}");
        }
    }
}
