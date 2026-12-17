// Days as people say them, in the window's language ("27 November",
// "27 novembre", "27. November"), for every app.

use crate::i18n::tr;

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
