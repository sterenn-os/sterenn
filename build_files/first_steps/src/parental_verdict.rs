// Parental controls: what the rules of a child account allow now (the
// screen time left, bedtime), from the time used and the more time a
// parent gave. Used by the service that applies them (parental_daemon.rs),
// the login check (pam_parental.rs) and the apps that show them; the
// rules themselves are parental_rules.rs.

use crate::parental_rules::{LimitEnd, Now, Rules, add_days, extra_path};

/// More time granted by a parent
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grant {
    /// Unix time of the grant
    pub at: i64,
    /// Minutes; 0: no limit for the rest of the day, bedtime included
    pub minutes: u32,
    /// The minutes may also go past the bedtime start (the parent turned
    /// "Keep to bedtime" off)
    pub past_bedtime: bool,
}

impl Grant {
    pub fn new(at: i64, minutes: u32, past_bedtime: bool) -> Grant {
        Grant {
            at,
            minutes,
            past_bedtime,
        }
    }

    /// A line of the grants file: "unix minutes [bedtime|late]" (no third
    /// word: a grant from before the choice, which went past bedtime)
    fn parse(line: &str) -> Option<Grant> {
        let mut parts = line.split_whitespace();
        let at = parts.next()?.parse().ok()?;
        let minutes = parts.next()?.parse().ok()?;
        let past_bedtime = parts.next() != Some("bedtime");
        Some(Grant::new(at, minutes, past_bedtime))
    }
}

/// More time granted by a parent (sterenn-parental-extend)
pub fn load_extra(user: &str) -> Vec<Grant> {
    crate::parental_files::read(&extra_path(user))
        .unwrap_or_default()
        .lines()
        .filter_map(Grant::parse)
        .collect()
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
    // More time granted today adds to the daily limit; granted less than
    // its length ago and allowed past bedtime, it also allows that long past
    // the bedtime start
    let day_start = now.unix.saturating_sub(i64::from(now.minute) * 60);
    let extra_today: u64 = extra
        .iter()
        .filter(|grant| grant.at >= day_start)
        .map(|grant| u64::from(grant.minutes) * 60)
        .sum();
    let bedtime_at = |at: i64| rules.is_bedtime(weekday_at(now, at), minute_at(now, at));
    // From a bedtime moment to the end of those hours
    let end_after = |at: i64| {
        let minute = minute_at(now, at);
        at.saturating_add(i64::from((rules.bedtime_end + 24 * 60 - minute) % (24 * 60)) * 60)
    };
    // "No limit today" (0 minutes) also lifts tonight's bedtime hours, until
    // they end the next morning (or now, when granted during them)
    let until_morning = |at: i64| {
        if bedtime_at(at) {
            end_after(at)
        } else {
            next_bedtime(rules, now, at)
                .filter(|start| start - at < 24 * 3600)
                .map_or(at, end_after)
        }
    };
    let override_until = extra
        .iter()
        .filter_map(|grant| {
            if grant.minutes == 0 {
                Some(until_morning(grant.at))
            } else {
                grant
                    .past_bedtime
                    .then_some(grant.at.saturating_add(i64::from(grant.minutes) * 60))
            }
        })
        .max()
        .filter(|until| *until > now.unix);

    // 0 minutes granted: no screen time limit for the rest of the day (the
    // bedtime hours still apply)
    let unlimited_today = extra
        .iter()
        .any(|grant| grant.at >= day_start && grant.minutes == 0);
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
    .map(|start| (start - now.unix).max(0) as u64);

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
    let delta = unix.saturating_sub(now.unix).div_euclid(60);
    i64::from(now.minute)
        .saturating_add(delta)
        .rem_euclid(24 * 60) as u32
}

/// The day of the week of a unix time (1 = Monday ... 7 = Sunday), today's
/// time zone offset assumed
fn weekday_at(now: &Now, unix: i64) -> u32 {
    let delta = unix.saturating_sub(now.unix).div_euclid(60);
    add_days(
        now.weekday,
        i64::from(now.minute)
            .saturating_add(delta)
            .div_euclid(24 * 60),
    )
}

/// When the next bedtime hours start, at `at` (unix time) or after it, in
/// the week to come
fn next_bedtime(rules: &Rules, now: &Now, at: i64) -> Option<i64> {
    if !rules.bedtime_enabled {
        return None;
    }
    let midnight = at.saturating_sub(i64::from(minute_at(now, at)) * 60);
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

    fn now(minute: u32, weekday: u32) -> Now {
        Now {
            date: "2026-11-20".into(),
            minute,
            weekday,
            unix: 1_000_000 + i64::from(minute) * 60,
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
        // 2 h, 3 h on Wednesday and at the weekend; bedtime 20:30, 21:30 on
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
        // Saturday's limit used up: back on Sunday when the night ends; on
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
        // Kept to bedtime, granted just before it: the session still closes
        // at the bedtime start
        let n = now(20 * 60 + 25, 5);
        let v = verdict(&rules, 0, &[Grant::new(n.unix, 30, false)], &n);
        assert_eq!(v.remaining, Some(5 * 60));
        let v = verdict(&rules, 0, &[Grant::new(n.unix, 30, true)], &n);
        assert_eq!(v.remaining, Some(30 * 60));
        // Grants file lines, old ones included
        assert_eq!(
            Grant::parse("100 30 bedtime"),
            Some(Grant::new(100, 30, false))
        );
        assert_eq!(Grant::parse("100 30 late"), Some(Grant::new(100, 30, true)));
        assert_eq!(Grant::parse("100 30"), Some(Grant::new(100, 30, true)));
        // Both: the first end wins
        let rules = Rules::default();
        let v = verdict(&rules, 110 * 60, &[], &now(20 * 60, 5));
        assert_eq!(v.remaining, Some(10 * 60));
    }
}
