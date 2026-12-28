// Parental controls: what the rules of a child account allow now (the
// screen time left, bedtime), from the time used and the more time a
// parent gave. Used by the service that applies them (parental_daemon.rs),
// the login check (pam_parental.rs) and the apps that show them. The
// rules themselves are parental_rules.rs.

use crate::parental_rules::{LimitEnd, Now, Rules, add_days, extra_path};

/// More time granted by a parent
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grant {
    /// Unix time of the grant
    pub at: i64,
    /// Minutes. 0: no limit for the rest of the day, bedtime included
    pub minutes: u32,
    /// The minutes may also go past the bedtime start (the parent turned
    /// "Keep to bedtime" off)
    pub past_bedtime: bool,
    /// The day it was given on, as the clock read it then
    /// (parental_usage::day_number). None in lines written before
    pub day: Option<i64>,
}

impl Grant {
    pub fn new(at: i64, minutes: u32, past_bedtime: bool) -> Grant {
        Grant {
            at,
            minutes,
            past_bedtime,
            day: None,
        }
    }

    /// The same grant, given on that day
    pub fn on(self, day: Option<i64>) -> Grant {
        Grant { day, ..self }
    }

    /// A line of the grants file: "unix minutes [bedtime|late] [YYYY-MM-DD]"
    /// (no "bedtime": a grant from before the choice, which went past
    /// bedtime, or "no limit today", no date: a line written before)
    fn parse(line: &str) -> Option<Grant> {
        let mut parts = line.split_whitespace();
        let at = parts.next()?.parse().ok()?;
        let minutes = parts.next()?.parse().ok()?;
        let rest: Vec<&str> = parts.collect();
        let past_bedtime = !rest.contains(&"bedtime");
        let day = rest
            .iter()
            .find_map(|word| crate::parental_usage::day_number(word));
        Some(Grant::new(at, minutes, past_bedtime).on(day))
    }

    /// Given today: on today's date, or between midnight and now for a line
    /// without a date (one hour off on the days the clock changes)
    pub fn today(&self, now: &Now) -> bool {
        match (self.day, crate::parental_usage::day_number(&now.date)) {
            (Some(day), Some(today)) => day == today,
            _ => (now.midnight()..=now.unix).contains(&self.at),
        }
    }
}

/// More time granted by a parent (sterenn-parental-extend)
pub fn load_extra(user: &str) -> Vec<Grant> {
    parse_extra(&crate::parental_files::read(&extra_path(user)).unwrap_or_default())
}

/// The grants of a grants file's text
pub fn parse_extra(text: &str) -> Vec<Grant> {
    text.lines().filter_map(Grant::parse).collect()
}

/// Why an account cannot use the computer now
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Block {
    /// The daily screen time is used up
    Limit,
    /// Bedtime hours
    Bedtime,
}

/// What the rules allow now
#[derive(Clone, Debug, PartialEq)]
pub struct Verdict {
    /// Some: no use allowed now, and why
    pub blocked: Option<Block>,
    /// The screen time is used up, and the rules keep the applications for
    /// school: the session stays open with them only (Rules::for_school),
    /// until bedtime
    pub school: bool,
    /// The end `remaining` counts down to is the screen time's, and only
    /// the applications for school stay then: the session does not close
    pub school_next: bool,
    /// The screen time is used up, and the rules only warn (Rules::warn_only):
    /// the session stays open as it is, until bedtime
    pub over: bool,
    /// The end `remaining` counts down to is the screen time's, and the
    /// child is only told then
    pub warn_next: bool,
    /// Seconds left before the session is closed, or before only the
    /// applications for school stay (school_next), or before the screen
    /// time is up (warn_next) (None: no end today)
    pub remaining: Option<u64>,
    /// Today's limit, more time included, in seconds (None: no limit)
    pub allowed_today: Option<u64>,
    /// Minute after midnight when a login is possible again, when blocked
    pub back_at: Option<u32>,
}

/// Applies the rules to the time used and the time granted
pub fn verdict(rules: &Rules, used: u64, extra: &[Grant], now: &Now) -> Verdict {
    // A grant dated after now counts on its own day only, or it would lift
    // the limits every day until then, and for the screen time alone: the
    // bedtime hours open from the moment it names
    let came = |grant: &&Grant| grant.at <= now.unix;
    let extra: Vec<Grant> = extra
        .iter()
        .filter(|grant| grant.at <= now.unix || grant.today(now))
        .copied()
        .collect();
    // More time granted today adds to the daily limit
    let extra_today: u64 = extra
        .iter()
        .filter(|grant| grant.today(now))
        .map(|grant| u64::from(grant.minutes) * 60)
        .sum();
    let bedtime_at = |at: i64| rules.is_bedtime(weekday_at(now, at), minute_at(now, at));
    // Time allowed past bedtime puts that night's off by as long, or
    // lasts that long when granted during those hours. Granted again, it
    // adds up
    let mut late: Vec<&Grant> = extra
        .iter()
        .filter(came)
        .filter(|grant| grant.past_bedtime && grant.minutes > 0)
        .collect();
    late.sort_by_key(|grant| grant.at);
    let late_until = late.iter().fold(i64::MIN, |until, grant| {
        let from = night_of(rules, now, grant).map_or(grant.at, |(start, _)| start.max(grant.at));
        until
            .max(from)
            .saturating_add(i64::from(grant.minutes) * 60)
    });
    // "No limit today" (0 minutes) also lifts the bedtime hours of its night
    let override_until = extra
        .iter()
        .filter(came)
        .filter(|grant| grant.minutes == 0)
        .filter_map(|grant| night_of(rules, now, grant))
        .map(|(_, end)| end)
        .chain([late_until])
        .max()
        .filter(|until| *until > now.unix);

    // 0 minutes granted: no screen time limit for the rest of the day (the
    // bedtime hours still apply)
    let unlimited_today = extra
        .iter()
        .any(|grant| grant.today(now) && grant.minutes == 0);
    let allowed_today = rules
        .daily_limit(now.weekday)
        .filter(|_| !unlimited_today)
        .map(|minutes| u64::from(minutes) * 60 + extra_today);
    let left_today = allowed_today.map(|allowed| allowed.saturating_sub(used));

    let bedtime_now = rules.is_bedtime(now.weekday, now.minute);
    let in_override = override_until.is_some();
    // Seconds before the bedtime starts (or before the extra time granted
    // during it ends)
    // (the first bedtime moment once the time granted is over)
    let from = override_until.unwrap_or(now.unix);
    let to_bedtime = if bedtime_at(from) {
        Some(from)
    } else {
        next_bedtime(rules, now, from)
    }
    .map(|start| start.saturating_sub(now.unix).max(0) as u64);

    let blocked = if bedtime_now && !in_override {
        Some(Block::Bedtime)
    } else if left_today == Some(0) {
        Some(Block::Limit)
    } else {
        None
    };
    // The screen time used up, with the applications for school or only a
    // warning: not blocked (the session stays open, a login is let in),
    // until bedtime
    let end = rules.limit_end();
    let school = end == LimitEnd::School && blocked == Some(Block::Limit);
    let over = end == LimitEnd::Warn && blocked == Some(Block::Limit);
    let blocked = blocked.filter(|_| !school && !over);
    let screen_time_first = blocked.is_none()
        && !school
        && !over
        && left_today.is_some_and(|left| to_bedtime.is_none_or(|bedtime| left < bedtime));
    let school_next = end == LimitEnd::School && screen_time_first;
    let warn_next = end == LimitEnd::Warn && screen_time_first;
    let remaining = match (left_today, to_bedtime) {
        _ if school || over => to_bedtime,
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    };
    let back_at = blocked.map(|block| match block {
        Block::Bedtime => rules.bedtime_end,
        // Tomorrow: at midnight, or when tomorrow's bedtime hours end
        Block::Limit if rules.is_bedtime(add_days(now.weekday, 1), 0) => rules.bedtime_end,
        Block::Limit => 0,
    });
    Verdict {
        blocked,
        school,
        school_next,
        over,
        warn_next,
        remaining: if blocked.is_some() {
            Some(0)
        } else {
            remaining
        },
        allowed_today,
        back_at,
    }
}

/// The minute after midnight of a unix time, today's time zone offset
/// assumed
fn minute_at(now: &Now, unix: i64) -> u32 {
    now.minute_of(unix).rem_euclid(24 * 60) as u32
}

/// The day of the week of a unix time (1 = Monday ... 7 = Sunday), today's
/// time zone offset assumed
fn weekday_at(now: &Now, unix: i64) -> u32 {
    add_days(now.weekday, now.minute_of(unix).div_euclid(24 * 60))
}

/// The night that what a parent gives is for: the one that ends the same
/// morning, when it has bedtime hours, else the one of that evening. Its
/// start and its end, None when that evening has none
pub fn night_of(rules: &Rules, now: &Now, grant: &Grant) -> Option<(i64, i64)> {
    // (by its date, as the clock may have changed since)
    let day = match (grant.day, crate::parental_usage::day_number(&now.date)) {
        (Some(day), Some(today)) => day - today,
        _ => now.minute_of(grant.at).div_euclid(24 * 60),
    };
    let midnight = now.midnight().saturating_add(day.saturating_mul(24 * 3600));
    let weekday = add_days(now.weekday, day);
    let hours = |days: i64| {
        let start = rules.bedtime_tonight(add_days(weekday, days))?;
        let moment = |days: i64, minute: u32| {
            midnight.saturating_add(days * 24 * 3600 + i64::from(minute) * 60)
        };
        // (a start before the end is after midnight)
        let day = days + i64::from(start < rules.bedtime_end);
        Some((moment(day, start), moment(days + 1, rules.bedtime_end)))
    };
    hours(-1)
        .filter(|(_, end)| grant.at < *end)
        .or_else(|| hours(0))
}

/// When the next bedtime hours start, at `at` (unix time) or after it, in
/// the week to come
fn next_bedtime(rules: &Rules, now: &Now, at: i64) -> Option<i64> {
    if !rules.bedtime_enabled {
        return None;
    }
    let midnight = at.saturating_sub(i64::from(minute_at(now, at)) * 60 + at.rem_euclid(60));
    let weekday = weekday_at(now, at);
    let end = rules.bedtime_end;
    // The evenings from yesterday's (its hours may start after midnight)
    (-1..=7)
        .filter_map(|days: i64| {
            let start = rules.bedtime_start_on(add_days(weekday, days));
            (start != end).then(|| {
                let day = days + i64::from(start < end);
                midnight.saturating_add(day * 24 * 3600 + i64::from(start) * 60)
            })
        })
        .filter(|start| *start >= at)
        .min()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parental_usage::day_number;

    fn now(minute: u32, weekday: u32) -> Now {
        Now {
            date: "2026-11-20".into(),
            minute,
            weekday,
            unix: 1_000_020 + i64::from(minute) * 60,
        }
    }

    #[test]
    fn school() {
        // Friday: 2 h, bedtime at 21:30 (Friday evening)
        let rules = Rules {
            school_enabled: true,
            ..Rules::default()
        };
        // Before the end: the screen time's, then the applications for school
        let v = verdict(&rules, 60 * 60, &[], &now(17 * 60, 5));
        assert_eq!(
            (v.remaining, v.school, v.school_next),
            (Some(3600), false, true)
        );
        // Used up: not blocked, until bedtime
        let v = verdict(&rules, 120 * 60, &[], &now(18 * 60, 5));
        assert_eq!(
            (v.blocked, v.school, v.school_next, v.remaining, v.back_at),
            (None, true, false, Some(210 * 60), None)
        );
        // Bedtime first: it closes the session, as without school time
        let v = verdict(&rules, 60 * 60, &[], &now(21 * 60, 5));
        assert_eq!((v.remaining, v.school_next), (Some(30 * 60), false));
        let v = verdict(&rules, 120 * 60, &[], &now(22 * 60, 5));
        assert_eq!((v.blocked, v.school), (Some(Block::Bedtime), false));
        // No bedtime: the applications for school until the end of the day
        let rules = Rules {
            bedtime_enabled: false,
            ..rules
        };
        let v = verdict(&rules, 120 * 60, &[], &now(18 * 60, 5));
        assert_eq!((v.blocked, v.school, v.remaining), (None, true, None));
    }

    #[test]
    fn only_warn() {
        // Friday: 2 h, bedtime at 21:30 (Friday evening)
        let rules = Rules {
            warn_only: true,
            ..Rules::default()
        };
        let v = verdict(&rules, 60 * 60, &[], &now(17 * 60, 5));
        assert_eq!(
            (v.remaining, v.over, v.warn_next, v.school_next),
            (Some(3600), false, true, false)
        );
        // Used up: not blocked, until bedtime
        let v = verdict(&rules, 150 * 60, &[], &now(18 * 60, 5));
        assert_eq!(
            (v.blocked, v.over, v.warn_next, v.remaining, v.back_at),
            (None, true, false, Some(210 * 60), None)
        );
        // Bedtime closes the session all the same
        let v = verdict(&rules, 60 * 60, &[], &now(21 * 60, 5));
        assert_eq!((v.remaining, v.warn_next), (Some(30 * 60), false));
        let v = verdict(&rules, 150 * 60, &[], &now(22 * 60, 5));
        assert_eq!((v.blocked, v.over), (Some(Block::Bedtime), false));
        // As much time left as until bedtime: bedtime comes first
        let v = verdict(&rules, 60 * 60, &[], &now(20 * 60 + 30, 5));
        assert_eq!((v.remaining, v.warn_next), (Some(60 * 60), false));
        // Rules from before the choice: closed
        let v = verdict(&Rules::default(), 120 * 60, &[], &now(18 * 60, 5));
        assert_eq!((v.blocked, v.over), (Some(Block::Limit), false));
    }

    #[test]
    fn limit() {
        let rules = Rules {
            bedtime_enabled: false,
            ..Rules::default()
        };
        let v = verdict(&rules, 60 * 60, &[], &now(600, 5));
        assert_eq!(v.remaining, Some(60 * 60));
        assert_eq!(v.blocked, None);
        let v = verdict(&rules, 120 * 60, &[], &now(600, 5));
        assert_eq!(v.blocked, Some(Block::Limit));
        assert_eq!(v.back_at, Some(0));
        // Weekend limit
        let v = verdict(&rules, 120 * 60, &[], &now(600, 6));
        assert_eq!(v.remaining, Some(60 * 60));
        // More time
        let n = now(600, 5);
        let v = verdict(&rules, 120 * 60, &[Grant::new(n.unix - 60, 15, true)], &n);
        assert_eq!(v.remaining, Some(15 * 60));
        // No limit today, but not tomorrow
        let v = verdict(&rules, 300 * 60, &[Grant::new(n.unix - 60, 0, true)], &n);
        assert_eq!(
            (v.blocked, v.remaining, v.allowed_today),
            (None, None, None)
        );
        let v = verdict(&rules, 300 * 60, &[Grant::new(n.unix - 86400, 0, true)], &n);
        assert_eq!(v.blocked, Some(Block::Limit));
    }

    #[test]
    fn no_limit_today() {
        // Granted on Friday at 18:00 (bedtime 20:30 to 07:00 every night)
        let rules = Rules {
            bedtime_start_weekend: 20 * 60 + 30,
            ..Rules::default()
        };
        let at = now(18 * 60, 5).unix;
        let granted = [Grant::new(at, 0, true)];
        // Friday 21:00, all the time used: still on, no end tonight
        let v = verdict(&rules, 300 * 60, &granted, &now(21 * 60, 5));
        assert_eq!(v.blocked, None);
        assert_eq!(v.allowed_today, None);
        // Saturday 06:00 (the next morning): still on, then Saturday's own
        // limit (3 h)
        let mut n = now(6 * 60, 6);
        n.unix = at + 12 * 3600;
        let v = verdict(&rules, 0, &granted, &n);
        assert_eq!(v.blocked, None);
        assert_eq!(v.remaining, Some(3 * 3600));
        // Saturday 21:00: bedtime again, and Saturday's limit again
        let mut n = now(21 * 60, 6);
        n.unix = at + 27 * 3600;
        let v = verdict(&rules, 0, &granted, &n);
        assert_eq!(v.blocked, Some(Block::Bedtime));
        let mut n = now(12 * 60, 6);
        n.unix = at + 18 * 3600;
        let v = verdict(&rules, 400 * 60, &granted, &n);
        assert_eq!(v.blocked, Some(Block::Limit));
        // Granted during bedtime (22:00): on, no limit today, and the next
        // bedtime is Saturday's
        let n = now(22 * 60, 5);
        let v = verdict(&rules, 0, &[Grant::new(n.unix, 0, true)], &n);
        assert_eq!((v.blocked, v.remaining), (None, Some((22 * 60 + 30) * 60)));
    }

    #[test]
    fn days_of_the_week() {
        // 2 h, 3 h on Wednesday and at the weekend. Bedtime 20:30, 21:30 on
        // Friday and Saturday, until 07:00
        let mut rules = Rules::default();
        rules.limits[2] = 180;
        assert_eq!(rules.daily_limit(2), Some(120));
        assert_eq!(rules.daily_limit(3), Some(180));
        let v = verdict(&rules, 120 * 60, &[], &now(16 * 60, 3));
        assert_eq!(v.remaining, Some(60 * 60));
        // Thursday 21:00 is bedtime, Friday 21:00 not yet
        assert!(rules.is_bedtime(4, 21 * 60));
        assert!(!rules.is_bedtime(5, 21 * 60));
        assert!(rules.is_bedtime(5, 21 * 60 + 30));
        assert!(rules.is_bedtime(6, 6 * 60));
        assert!(rules.is_bedtime(7, 20 * 60 + 30));
        let v = verdict(&rules, 0, &[], &now(20 * 60, 5));
        assert_eq!(v.remaining, Some(90 * 60));
        // Saturday's limit used up: back on Sunday when the night ends. On
        // Sunday evening, the school nights' hours again
        let v = verdict(&rules, 180 * 60, &[], &now(18 * 60, 6));
        assert_eq!((v.blocked, v.back_at), (Some(Block::Limit), Some(7 * 60)));
        let v = verdict(&rules, 0, &[], &now(20 * 60, 7));
        assert_eq!(v.remaining, Some(30 * 60));
        // No limit on Friday from 15:00: until Saturday at 07:00, then the
        // next bedtime is Saturday's (21:30)
        let n = now(15 * 60, 5);
        let v = verdict(&rules, 0, &[Grant::new(n.unix, 0, true)], &n);
        assert_eq!(v.remaining, Some((30 * 60 + 30) * 60));

        // Friday and Saturday until 00:30 (the next day's), and no bedtime
        // on school nights (their start is their end)
        rules.bedtime_start = 7 * 60;
        rules.bedtime_start_weekend = 30;
        assert!(rules.has_bedtime());
        assert_eq!(rules.bedtime_tonight(4), None);
        assert_eq!(rules.bedtime_tonight(5), Some(30));
        assert!(!rules.is_bedtime(5, 23 * 60));
        assert!(!rules.is_bedtime(6, 0));
        assert!(rules.is_bedtime(6, 30));
        assert!(rules.is_bedtime(7, 6 * 60));
        assert!(!rules.is_bedtime(1, 6 * 60));
        // Friday 23:00: 1 h 30 before it, and the limit no longer counts
        let v = verdict(&rules, 0, &[], &now(23 * 60, 5));
        assert_eq!(v.remaining, Some(90 * 60));
        // Thursday 20:00: no bedtime tonight, the next is a day away
        let v = verdict(&rules, 120 * 60 - 60, &[], &now(20 * 60, 4));
        assert_eq!(v.remaining, Some(60));
        rules.limit_enabled = false;
        let v = verdict(&rules, 0, &[], &now(20 * 60, 4));
        assert_eq!(v.remaining, Some((28 * 60 + 30) * 60));
        // No night at all
        rules.bedtime_start_weekend = 7 * 60;
        assert!(!rules.has_bedtime());
        assert_eq!(verdict(&rules, 0, &[], &now(20 * 60, 4)).remaining, None);
    }

    #[test]
    fn bedtime() {
        // The same hours every night
        let rules = Rules {
            limit_enabled: false,
            bedtime_start_weekend: 20 * 60 + 30,
            ..Rules::default()
        };
        assert!(rules.is_bedtime(5, 21 * 60));
        assert!(rules.is_bedtime(5, 6 * 60));
        assert!(!rules.is_bedtime(5, 12 * 60));
        let v = verdict(&rules, 0, &[], &now(20 * 60, 5));
        assert_eq!(v.remaining, Some(30 * 60));
        let v = verdict(&rules, 0, &[], &now(21 * 60, 5));
        assert_eq!(v.blocked, Some(Block::Bedtime));
        assert_eq!(v.back_at, Some(7 * 60));
        // More time during bedtime
        let n = now(21 * 60, 5);
        let v = verdict(&rules, 0, &[Grant::new(n.unix - 5 * 60, 30, true)], &n);
        assert_eq!(v.blocked, None);
        assert_eq!(v.remaining, Some(25 * 60));
        // ... unless the parent kept to bedtime: closed all the same
        let v = verdict(&rules, 0, &[Grant::new(n.unix - 5 * 60, 30, false)], &n);
        assert_eq!(v.blocked, Some(Block::Bedtime));
        // ... nor once the time given has run out, to the second
        let v = verdict(&rules, 0, &[Grant::new(n.unix - 30 * 60, 30, true)], &n);
        assert_eq!(v.blocked, Some(Block::Bedtime));
        // Kept to bedtime, granted just before it: the session still closes
        // at the bedtime start
        let n = now(20 * 60 + 25, 5);
        let v = verdict(&rules, 0, &[Grant::new(n.unix, 30, false)], &n);
        assert_eq!(v.remaining, Some(5 * 60));
        let v = verdict(&rules, 0, &[Grant::new(n.unix, 30, true)], &n);
        assert_eq!(v.remaining, Some(35 * 60));
        // ... an hour before it as well, and twice is twice as long
        let hour_before = Grant::new(n.unix - 55 * 60, 30, true);
        let v = verdict(&rules, 0, &[hour_before], &n);
        assert_eq!(v.remaining, Some(35 * 60));
        let during = now(20 * 60 + 40, 5);
        let twice = [hour_before, Grant::new(during.unix, 30, true)];
        let v = verdict(&rules, 0, &twice, &during);
        assert_eq!(v.remaining, Some(50 * 60));
        // ... for one night only
        let next = Now {
            unix: during.unix + 24 * 3600,
            weekday: 6,
            ..during
        };
        let v = verdict(&rules, 0, &twice, &next);
        assert_eq!(v.blocked, Some(Block::Bedtime));
        // Grants file lines, old ones included
        assert_eq!(
            Grant::parse("100 30 bedtime"),
            Some(Grant::new(100, 30, false))
        );
        assert_eq!(Grant::parse("100 30 late"), Some(Grant::new(100, 30, true)));
        assert_eq!(Grant::parse("100 30"), Some(Grant::new(100, 30, true)));
        let day = day_number("2027-03-27");
        assert_eq!(
            Grant::parse("100 30 bedtime 2027-03-27"),
            Some(Grant::new(100, 30, false).on(day))
        );
        assert_eq!(
            Grant::parse("100 0 2027-03-27"),
            Some(Grant::new(100, 0, true).on(day))
        );
        // Both: the first end wins
        let rules = Rules::default();
        let v = verdict(&rules, 110 * 60, &[], &now(20 * 60, 5));
        assert_eq!(v.remaining, Some(10 * 60));
    }

    #[test]
    fn no_limit_today_without_bedtime_tonight() {
        // No bedtime hours on Friday and Saturday nights: "No limit today",
        // given on Friday, ends with Friday
        let rules = Rules {
            limit_enabled: false,
            bedtime_start_weekend: 7 * 60,
            ..Rules::default()
        };
        let to_sunday = |n: &Now| verdict(&rules, 0, &[Grant::new(n.unix, 0, true)], n).remaining;
        assert_eq!(
            to_sunday(&now(12 * 60, 5)),
            Some((12 + 24 + 20) * 3600 + 30 * 60)
        );
        // ... and on Saturday from 20:30, less than a day before Sunday's
        // bedtime, which holds
        assert_eq!(to_sunday(&now(20 * 60 + 30, 6)), Some(24 * 3600));
        assert_eq!(to_sunday(&now(22 * 60, 6)), Some((22 * 60 + 30) * 60));
        // Time allowed past bedtime does not put Sunday's off either
        let saturday = now(22 * 60, 6);
        let late = [Grant::new(saturday.unix, 30, true)];
        assert_eq!(
            verdict(&rules, 0, &late, &saturday).remaining,
            Some((22 * 60 + 30) * 60)
        );
    }

    #[test]
    fn no_limit_today_when_the_clock_changes() {
        // Bedtime at 21:00, none on Friday and Saturday nights
        let rules = Rules {
            limit_enabled: false,
            bedtime_start: 21 * 60,
            bedtime_start_weekend: 7 * 60,
            ..Rules::default()
        };
        // Sunday at 21:30, `east` hours ahead of universal time
        let sunday = |date: &str, east: i64| Now {
            date: date.into(),
            minute: 21 * 60 + 30,
            weekday: 7,
            unix: day_number(date).unwrap() * 86400 + (21 - east) * 3600 + 1800,
        };
        let given = |date: &str, hour: i64, east: i64| {
            let day = day_number(date);
            Grant::new(day.unwrap() * 86400 + (hour - east) * 3600 + 1800, 0, true).on(day)
        };
        // On Saturday at 23:30, an hour less that night: Sunday's holds
        let saturday = [given("2027-03-27", 23, 1)];
        let v = verdict(&rules, 0, &saturday, &sunday("2027-03-28", 2));
        assert_eq!(v.blocked, Some(Block::Bedtime));
        // On Sunday at 00:30, an hour more that night: Sunday's is lifted
        let early = [given("2027-10-31", 0, 2)];
        let v = verdict(&rules, 0, &early, &sunday("2027-10-31", 1));
        assert_eq!(v.blocked, None);
    }

    #[test]
    fn the_time_a_parent_gave() {
        let host = crate::host::Host::new("parental-verdict-extra");
        assert!(load_extra("lea").is_empty());
        host.write(
            &format!("{}/lea.extra", crate::parental_rules::STATE_DIR),
            "100 30 bedtime 2027-03-27\nnonsense\n200 0\n",
        );
        assert_eq!(
            load_extra("lea"),
            [
                Grant::new(100, 30, false).on(day_number("2027-03-27")),
                Grant::new(200, 0, true)
            ]
        );
    }

    #[test]
    fn grants_dated_ahead_count_for_nothing() {
        // Given while the clock was 30 days ahead: back on time, neither the
        // limit nor bedtime moves
        let rules = Rules::default();
        let n = now(18 * 60, 5);
        let ahead = n.unix + 30 * 86400;
        let given = [
            Grant::new(ahead, 0, true),
            Grant::new(ahead, 30, false),
            Grant::new(ahead, 30, true),
        ];
        for used in [0, 60 * 60, 120 * 60] {
            assert_eq!(
                verdict(&rules, used, &given, &n),
                verdict(&rules, used, &[], &n)
            );
        }
        let night = now(22 * 60, 5);
        assert_eq!(
            verdict(&rules, 0, &given, &night).blocked,
            Some(Block::Bedtime)
        );
        // Nor on the date they name, until it comes
        let given = given.map(|grant| grant.on(day_number("2026-12-20")));
        assert_eq!(verdict(&rules, 0, &given, &n), verdict(&rules, 0, &[], &n));
    }

    /// Given at 18:00 by a clock two hours ahead, put right since: it is
    /// still for today
    #[test]
    fn a_grant_later_today_counts() {
        let rules = Rules::default();
        let n = now(16 * 60, 5);
        let limit = |given: &[Grant]| verdict(&rules, 0, given, &n);
        let at = n.unix + 2 * 3600;
        let given = Grant::new(at, 30, false).on(day_number(&n.date));
        let on_time = Grant::new(n.unix, 30, false).on(day_number(&n.date));
        assert_ne!(limit(&[given]), limit(&[]));
        assert_eq!(limit(&[given]), limit(&[on_time]));
        // Not one that names no day
        assert_eq!(limit(&[Grant::new(at, 30, false)]), limit(&[]));
    }

    /// Past bedtime, or no limit, dated this evening: last night's bedtime
    /// goes on until the morning
    #[test]
    fn a_grant_later_today_leaves_the_night_before() {
        let rules = Rules {
            bedtime_enabled: true,
            ..Rules::default()
        };
        let night = now(60, 5);
        let today = day_number(&night.date);
        let evening = night.unix + 17 * 3600;
        for grant in [
            Grant::new(evening, 15, true),
            Grant::new(evening, 0, false),
            Grant::new(evening, 0, true),
        ] {
            assert_eq!(
                verdict(&rules, 0, &[grant.on(today)], &night).blocked,
                Some(Block::Bedtime),
                "{grant:?}"
            );
        }
        // Before this evening's: not a minute more than without it
        let n = now(19 * 60 + 30, 5);
        let ends = |given: &[Grant]| verdict(&rules, 0, given, &n);
        let given = Grant::new(n.unix + 2 * 3600, 30, true).on(day_number(&n.date));
        let on_time = Grant::new(n.unix, 30, false).on(day_number(&n.date));
        assert_eq!(ends(&[given]), ends(&[on_time]));
    }

    #[test]
    fn grants_count_on_their_own_day() {
        let rules = Rules {
            bedtime_enabled: false,
            ..Rules::default()
        };
        // Spring: the clock skips an hour at 02:00, so on Sunday at 10:00
        // only 9 hours have passed since midnight. "No limit today" and
        // 30 min given on Saturday at 23:15 were Saturday's.
        let sunday = Now {
            date: "2027-03-28".into(),
            minute: 10 * 60,
            weekday: 7,
            unix: 1_806_224_400,
        };
        let saturday = day_number("2027-03-27");
        let at = sunday.unix - (9 * 60 + 45) * 60;
        let given = [
            Grant::new(at, 0, true).on(saturday),
            Grant::new(at, 30, true).on(saturday),
        ];
        let alone = verdict(&rules, 0, &[], &sunday).allowed_today;
        assert_eq!(alone, Some(180 * 60));
        assert_eq!(verdict(&rules, 0, &given, &sunday).allowed_today, alone);
        // Autumn: the clock goes back an hour at 03:00, so 30 min given on
        // Sunday at 00:20 are 3 h 40 old at 03:00 the second time: still
        // Sunday's
        let late = Now {
            date: "2027-10-31".into(),
            minute: 3 * 60,
            weekday: 7,
            unix: 1_824_944_400,
        };
        let given =
            [Grant::new(late.unix - (3 * 60 + 40) * 60, 30, true).on(day_number(&late.date))];
        assert_eq!(
            verdict(&rules, 0, &given, &late).allowed_today,
            Some(210 * 60)
        );
    }

    /// Any rules, clock and time given: numbers of a fixed series, the same
    /// at each run
    struct Any(u64);

    impl Any {
        fn below(&mut self, end: u64) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0 % end
        }

        fn yes(&mut self) -> bool {
            self.below(2) == 0
        }

        fn rules(&mut self) -> Rules {
            Rules {
                limit_enabled: self.below(4) > 0,
                limits: std::array::from_fn(|_| self.below(17) as u32 * 15),
                warn_only: self.below(4) == 0,
                school_enabled: self.below(4) == 0,
                bedtime_enabled: self.below(4) > 0,
                bedtime_start: self.below(24 * 4) as u32 * 15,
                bedtime_start_weekend: self.below(24 * 4) as u32 * 15,
                bedtime_end: self.below(24 * 4) as u32 * 15,
                ..Rules::default()
            }
        }

        fn now(&mut self) -> Now {
            let now = now(self.below(24 * 60) as u32, 1 + self.below(7) as u32);
            Now {
                unix: now.unix + self.below(60) as i64,
                ..now
            }
        }

        fn grant(&mut self, now: &Now) -> Grant {
            let at = now.unix - self.below(30 * 3600) as i64;
            Grant::new(at, [0, 15, 30, 60, 120][self.below(5) as usize], self.yes())
        }
    }

    /// Seconds of use left before the screen time ends or bedtime comes
    fn free(verdict: &Verdict) -> u64 {
        if verdict.blocked.is_some() || verdict.school || verdict.over {
            0
        } else {
            verdict.remaining.unwrap_or(u64::MAX)
        }
    }

    #[test]
    fn stricter_rules_never_give_more() {
        let mut any = Any(0x5eed);
        for _ in 0..20_000 {
            let (rules, now) = (any.rules(), any.now());
            let used = any.below(5 * 3600);
            let given: Vec<Grant> = (0..any.below(3)).map(|_| any.grant(&now)).collect();
            let before = verdict(&rules, used, &given, &now);
            // A shorter limit, or a limit where there was none
            let day = now.weekday as usize - 1;
            let mut shorter = rules.clone();
            shorter.limits[day] = any.below(u64::from(rules.limits[day]) + 1) as u32;
            shorter.limit_enabled = true;
            // More time used
            let later = used + any.below(3600);
            for after in [
                verdict(&shorter, used, &given, &now),
                verdict(&rules, later, &given, &now),
            ] {
                assert!(
                    free(&after) <= free(&before),
                    "{rules:?} {now:?} {used} {given:?}: {before:?}, then {after:?}"
                );
            }
        }
    }

    #[test]
    fn time_given_never_takes_any_away() {
        let mut any = Any(0x91f7);
        for _ in 0..20_000 {
            let (rules, now) = (any.rules(), any.now());
            let used = any.below(5 * 3600);
            let mut given: Vec<Grant> = (0..any.below(3)).map(|_| any.grant(&now)).collect();
            let before = verdict(&rules, used, &given, &now);
            given.push(any.grant(&now));
            let after = verdict(&rules, used, &given, &now);
            assert!(
                free(&after) >= free(&before),
                "{rules:?} {now:?} {used} {given:?}: {before:?}, then {after:?}"
            );
        }
    }

    /// What the child is told stands: free until the second announced, not
    /// after it
    #[test]
    fn the_time_announced_is_the_time_left() {
        let mut any = Any(0xc10c);
        let mut ends = 0;
        for _ in 0..20_000 {
            let (rules, start) = (any.rules(), any.now());
            let used = any.below(5 * 3600);
            let given: Vec<Grant> = (0..any.below(3)).map(|_| any.grant(&start)).collect();
            let first = verdict(&rules, used, &given, &start);
            assert_eq!(first.blocked.is_some(), first.back_at.is_some());
            assert_eq!(first.blocked.is_some(), first.remaining == Some(0));
            let left = free(&first);
            // (on the same day: the next one has its own limit)
            let day_ends = (start.midnight() + 24 * 3600 - start.unix) as u64;
            if left == 0 || left >= day_ends {
                continue;
            }
            ends += 1;
            let after = |seconds: u64| {
                let unix = start.unix + seconds as i64;
                let now = Now {
                    minute: ((unix - start.midnight()) / 60) as u32,
                    unix,
                    ..start.clone()
                };
                free(&verdict(&rules, used + seconds, &given, &now))
            };
            let told = format!("{rules:?} {start:?} {used} {given:?}: {first:?}");
            assert_eq!(after(left), 0, "{told}");
            assert!(after(left - 1) > 0, "{told}");
        }
        assert!(ends > 5_000, "only {ends} ends seen");
    }
}
