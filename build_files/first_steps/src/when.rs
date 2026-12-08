// Control Center: days as people say them, in the window's language
// ("27 November", "27 novembre", "27. November"), rather than the numbers
// of a version (45.20261127.1).

use crate::i18n::{fill, tr};

pub const TEXTS: &[&str] = &[
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
    "{month} {day}",
    "{month} 1",
    "Version of {}",
    "Something wrong since an update? Back to the version of {}",
];

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// A day of the year: "November 27" (month 1 to 12)
pub fn day(month: u32, day: u32) -> Option<String> {
    let month = MONTHS.get(usize::try_from(month).ok()?.checked_sub(1)?)?;
    if !(1..=31).contains(&day) {
        return None;
    }
    // The first of the month has its own text: "1er décembre", "1. Dezember"
    let text = if day == 1 {
        tr("{month} 1")
    } else {
        tr("{month} {day}")
    };
    Some(
        text.replace("{month}", tr(month))
            .replace("{day}", &day.to_string()),
    )
}

/// The day a version of Sterenn OS came out, from its number
/// (45.20261127.1: 27 November)
pub fn version_day(version: &str) -> Option<String> {
    let date = version.split('.').nth(1)?;
    if date.len() != 8 || !date.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    day(date[4..6].parse().ok()?, date[6..8].parse().ok()?)
}

/// Its day and its number, "November 27 (F45.20261127.1)": two versions
/// can come out the same day (an urgent fix)
pub fn version_named(version: &str) -> Option<String> {
    let day = version_day(version)?;
    Some(format!(
        "{day} ({})",
        crate::updates_status::shown_version(version)
    ))
}

/// "Version of November 27", or the version's number when it has no date
/// (as Sterenn OS shows it: F45.1); short, for a tile
pub fn version(version: &str) -> String {
    match version_day(version) {
        Some(day) => fill(tr("Version of {}"), &day),
        None => fill(
            tr("Version {}"),
            &crate::updates_status::shown_version(version),
        ),
    }
}

/// Go back's row: when to use it, with the day of the version it goes back
/// to (None: a version without a date)
pub fn back_to(version: &str) -> Option<String> {
    let day = version_day(version)?;
    Some(fill(
        tr("Something wrong since an update? Back to the version of {}"),
        &day,
    ))
}

/// "Version of November 27 (F45.20261127.1)", or "Version F45.1"
pub fn version_full(version: &str) -> String {
    match version_named(version) {
        Some(named) => fill(tr("Version of {}"), &named),
        None => self::version(version),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_the_day_of_a_version() {
        if crate::i18n::language().is_none() {
            assert_eq!(version_day("45.20261127.1").as_deref(), Some("November 27"));
            assert_eq!(version("45.20261201"), "Version of December 1");
            assert_eq!(version("45.1"), "Version F45.1");
            assert_eq!(
                version_full("45.20261203.2"),
                "Version of December 3 (F45.20261203.2)"
            );
            assert_eq!(version_full("45.1"), "Version F45.1");
        }
        assert!(version_day("45.20261327.1").is_none());
        assert!(version_day("45.2026112").is_none());
        assert!(version_day("latest").is_none());
    }
}
