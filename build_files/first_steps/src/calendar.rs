// Dates as day numbers, the days since 1970-01-01, and back, for every
// program (Howard Hinnant's civil calendar algorithms), and the names of
// the months and days, in English: each program translates them (tr).

/// The months, January first, as written in a date
pub const MONTHS: [&str; 12] = [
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

/// The days of the week, Monday first, as written in a date (each with its
/// place, "weekday|": i18n::without_context)
pub const WEEKDAYS: [&str; 7] = [
    "weekday|Monday",
    "weekday|Tuesday",
    "weekday|Wednesday",
    "weekday|Thursday",
    "weekday|Friday",
    "weekday|Saturday",
    "weekday|Sunday",
];

/// Days since 1970-01-01 of a "2026-11-21" date
pub fn day_number(date: &str) -> Option<i64> {
    let mut parts = date.splitn(3, '-').map(|part| part.parse::<i64>().ok());
    day_number_of(parts.next()??, parts.next()??, parts.next()??)
}

/// Days since 1970-01-01 of a year, a month (1 to 12) and a day: none out of
/// range, or for a year outside 1 to 9999, which keeps the sums below from
/// overflowing
pub fn day_number_of(year: i64, month: i64, day: i64) -> Option<i64> {
    if !(1..=9999).contains(&year) || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}

/// The date of a day number: (year, month, day)
pub fn date_of(day: i64) -> (i64, u32, u32) {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_and_day_numbers() {
        assert_eq!(day_number("1970-01-01"), Some(0));
        assert_eq!(day_number("1969-12-31"), Some(-1));
        assert_eq!(day_number("2026-12-14"), Some(20_801));
        assert_eq!(day_number_of(2028, 2, 29), Some(21_243));
        for date in [
            "0001-01-01",
            "1970-01-01",
            "2024-02-28",
            "2024-02-29",
            "2024-03-01",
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
            assert_eq!(format!("{y:04}-{m:02}-{d:02}"), date);
        }
        // Each day number is the day after the one before
        let mut before = date_of(day_number("1999-12-31").unwrap());
        for day in day_number("2000-01-01").unwrap()..day_number("2101-01-01").unwrap() {
            let (y, m, d) = date_of(day);
            assert_eq!(day_number_of(y, m.into(), d.into()), Some(day));
            let next_month = d == 1 && (m == before.1 % 12 + 1);
            assert!(
                next_month || (m, d) == (before.1, before.2 + 1),
                "{y}-{m}-{d}"
            );
            before = (y, m, d);
        }
    }

    #[test]
    fn dates_out_of_range() {
        for date in [
            "2026-13-01",
            "2026-00-01",
            "2026-12-32",
            "2026-12-00",
            "0-12-01",
            "10000-12-01",
            "2026-12",
            "2026-xx-01",
            "",
        ] {
            assert_eq!(day_number(date), None, "{date}");
        }
    }

    #[test]
    fn weekdays() {
        // 2026-11-23 was a Monday, 2026-11-29 a Sunday
        assert_eq!(weekday_of(day_number("2026-11-23").unwrap()), 1);
        assert_eq!(weekday_of(day_number("2026-11-29").unwrap()), 7);
        assert_eq!(weekday_of(-1), 3);
    }
}
