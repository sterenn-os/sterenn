// Parental controls' service: what one turn decides for a child, from what
// tick() read (the time used, whether a session counts, the clock). tick()
// reads and acts. This only decides, so that it is tested without a system.

use super::*;
use sterenn_core::parental_rules::{Grant, Verdict};

/// What a turn read for a child
pub(super) struct Seen<'a> {
    pub rules: &'a Rules,
    /// The time used, as written
    pub usage: Usage,
    /// The time used that the last turns could not write (a full disk)
    pub unsaved: Option<&'a Usage>,
    /// More time given
    pub extra: &'a [Grant],
    /// A session counts: on screen and not locked
    pub on_screen: bool,
    /// Seconds since the last turn
    pub elapsed: u64,
}

/// What the turn decides
#[derive(Debug, PartialEq)]
pub(super) struct Turn {
    pub usage: Usage,
    /// A day ended: the history is saved
    pub rolled: bool,
    /// The time used changed: it is written
    pub changed: bool,
    pub verdict: Verdict,
    /// Only the applications and the sites for school, a minute after the
    /// time is up
    pub school: bool,
}

/// `clock_set` is asked only when the date went back (Usage::roll).
/// `focused`, the application in front, only when the time counts
pub(super) fn turn(
    seen: Seen,
    now: &Now,
    clock_set: impl FnOnce() -> bool,
    focused: impl FnOnce() -> Option<String>,
) -> Turn {
    let Seen {
        rules,
        mut usage,
        unsaved,
        extra,
        on_screen,
        elapsed,
    } = seen;
    // What could not be written is counted on, while it is the same day
    if let Some(kept) = unsaved
        && kept.today.date == usage.today.date
        && kept.today.seconds > usage.today.seconds
    {
        usage = kept.clone();
    }
    let behind = usage.behind_since.clone();
    let rolled = usage.roll(now, clock_set);
    // (and tried again at each turn, even when no session counts)
    let mut changed = rolled || unsaved.is_some() || usage.behind_since != behind;
    if on_screen && elapsed > 0 {
        usage.today.add(now.minute / 60, elapsed);
        // The same time for the application in front, as the child's
        // session says (only its name comes from the child)
        if let Some(app) = focused() {
            usage.today.add_app(&app, elapsed);
        }
        // With only a warning, the time past the limit is counted apart
        // too, for the parent's history
        if rules.warn_only
            && let Some(allowed) =
                parental_rules::verdict(rules, usage.today.seconds, extra, now).allowed_today
        {
            usage.today.over += elapsed.min(usage.today.seconds.saturating_sub(allowed));
        }
        changed = true;
    }
    let verdict = parental_rules::verdict(rules, usage.today.seconds, extra, now);
    let school = verdict.school
        && verdict
            .allowed_today
            .is_some_and(|allowed| usage.today.seconds >= allowed + SCHOOL_GRACE);
    Turn {
        usage,
        rolled,
        changed,
        verdict,
        school,
    }
}

#[cfg(test)]
#[path = "parental_turn_days.rs"]
mod days;

#[cfg(test)]
mod tests {
    use super::*;
    use sterenn_core::parental_rules::Day;

    /// Friday 2026-11-20 at this minute: 2 h allowed, bedtime at 21:30
    fn friday(minute: u32) -> Now {
        Now {
            date: "2026-11-20".into(),
            minute,
            weekday: 5,
            unix: 1_000_000 + i64::from(minute) * 60,
        }
    }

    fn used(date: &str, seconds: u64) -> Usage {
        Usage {
            today: Day {
                date: date.into(),
                weekday: 5,
                seconds,
                ..Default::default()
            },
            ..Default::default()
        }
    }

    fn seen(rules: &Rules, usage: Usage, on_screen: bool, elapsed: u64) -> Seen<'_> {
        Seen {
            rules,
            usage,
            unsaved: None,
            extra: &[],
            on_screen,
            elapsed,
        }
    }

    fn never() -> bool {
        panic!("the clock is asked only when the date went back")
    }

    #[test]
    fn counts_only_a_session_that_counts() {
        let rules = Rules::default();
        let now = friday(17 * 60);
        // On screen: the time and the application in front
        let t = turn(
            seen(&rules, used("2026-11-20", 600), true, 30),
            &now,
            never,
            || Some("org.mozilla.firefox".into()),
        );
        assert_eq!(
            (t.usage.today.seconds, t.changed, t.rolled),
            (630, true, false)
        );
        assert_eq!(t.usage.today.apps.get("org.mozilla.firefox"), Some(&30));
        assert_eq!(t.usage.today.hours.get(17), Some(&30));
        // Locked or on another console: nothing counted, nothing written,
        // and the session's word on the application in front is not asked
        let t = turn(
            seen(&rules, used("2026-11-20", 600), false, 30),
            &now,
            never,
            || panic!("not asked"),
        );
        assert_eq!((t.usage.today.seconds, t.changed), (600, false));
        // The first turn after the start: no time passed yet
        let t = turn(
            seen(&rules, used("2026-11-20", 600), true, 0),
            &now,
            never,
            || None,
        );
        assert_eq!((t.usage.today.seconds, t.changed), (600, false));
    }

    /// The names come from the child's session: so many a day, no more
    #[test]
    fn counts_so_many_applications_a_day() {
        let rules = Rules::default();
        let mut usage = used("2026-11-20", 600);
        for n in 0..500 {
            usage.today.add_app(&format!("org.example.App{n}"), 1);
        }
        let t = turn(
            seen(&rules, usage, true, 30),
            &friday(17 * 60),
            never,
            || Some("org.example.Other".into()),
        );
        assert_eq!(
            (t.usage.today.apps.len(), t.usage.today.seconds),
            (500, 630)
        );
    }

    #[test]
    fn a_new_day_starts_at_zero_and_is_written() {
        let rules = Rules::default();
        let t = turn(
            seen(&rules, used("2026-11-19", 7200), false, 30),
            &friday(8 * 60),
            never,
            || None,
        );
        assert!(t.rolled && t.changed);
        assert_eq!(
            (t.usage.today.date.as_str(), t.usage.today.seconds),
            ("2026-11-20", 0)
        );
        assert_eq!(t.usage.history.last().map(|d| d.seconds), Some(7200));
        // The date went back a day and network time has not set the clock:
        // the day goes on, nothing is given back
        let t = turn(
            seen(&rules, used("2026-11-21", 3000), true, 30),
            &friday(8 * 60),
            || false,
            || None,
        );
        assert!(!t.rolled);
        assert_eq!(
            (t.usage.today.date.as_str(), t.usage.today.seconds),
            ("2026-11-21", 3030)
        );
    }

    #[test]
    fn time_that_could_not_be_written_is_counted_on() {
        let rules = Rules::default();
        let now = friday(17 * 60);
        let kept = used("2026-11-20", 2000);
        let mut s = seen(&rules, used("2026-11-20", 600), true, 30);
        s.unsaved = Some(&kept);
        assert_eq!(turn(s, &now, never, || None).usage.today.seconds, 2030);
        // Written since (the file holds more): the file's
        let kept = used("2026-11-20", 500);
        let mut s = seen(&rules, used("2026-11-20", 600), true, 30);
        s.unsaved = Some(&kept);
        assert_eq!(turn(s, &now, never, || None).usage.today.seconds, 630);
        // As much in both: the file's
        let mut kept = used("2026-11-20", 600);
        kept.today.apps.insert("org.example.Game".to_owned(), 600);
        let mut s = seen(&rules, used("2026-11-20", 600), true, 30);
        s.unsaved = Some(&kept);
        let usage = turn(s, &now, never, || None).usage;
        assert!(!usage.today.apps.contains_key("org.example.Game"));
        // No session counts: written all the same
        let kept = used("2026-11-20", 2000);
        let mut s = seen(&rules, used("2026-11-20", 600), false, 30);
        s.unsaved = Some(&kept);
        let t = turn(s, &now, never, || None);
        assert_eq!((t.usage.today.seconds, t.changed), (2000, true));
        // Of another day: not today's time
        let kept = used("2026-11-19", 5000);
        let mut s = seen(&rules, used("2026-11-20", 600), true, 30);
        s.unsaved = Some(&kept);
        assert_eq!(turn(s, &now, never, || None).usage.today.seconds, 630);
    }

    #[test]
    fn only_a_warning_counts_the_time_past_the_limit() {
        let rules = Rules {
            warn_only: true,
            ..Rules::default()
        };
        let now = friday(18 * 60);
        // 20 s before the 2 h, 30 s counted: 10 s past it
        let t = turn(
            seen(&rules, used("2026-11-20", 7180), true, 30),
            &now,
            never,
            || None,
        );
        assert_eq!(
            (t.usage.today.over, t.verdict.over, t.verdict.blocked),
            (10, true, None)
        );
        // Under the limit: nothing past it
        let t = turn(
            seen(&rules, used("2026-11-20", 600), true, 30),
            &now,
            never,
            || None,
        );
        assert_eq!(t.usage.today.over, 0);
        // Not on screen: nothing counted past it either
        let t = turn(
            seen(&rules, used("2026-11-20", 7300), false, 30),
            &now,
            never,
            || None,
        );
        assert_eq!(t.usage.today.over, 0);
    }

    #[test]
    fn closes_or_keeps_the_applications_for_school() {
        let now = friday(18 * 60);
        // Time used up: the session closes
        let t = turn(
            seen(&Rules::default(), used("2026-11-20", 7200), true, 30),
            &now,
            never,
            || None,
        );
        assert_eq!((t.verdict.blocked, t.school), (Some(Block::Limit), false));
        // With the applications for school: only those, a minute later
        let rules = Rules {
            school_enabled: true,
            ..Rules::default()
        };
        let t = turn(
            seen(&rules, used("2026-11-20", 7200), false, 0),
            &now,
            never,
            || None,
        );
        assert_eq!((t.verdict.blocked, t.school), (None, false));
        let t = turn(
            seen(&rules, used("2026-11-20", 7230), true, 30),
            &now,
            never,
            || None,
        );
        assert_eq!((t.verdict.blocked, t.school), (None, true));
        // Bedtime closes the session all the same
        let t = turn(
            seen(&rules, used("2026-11-20", 7300), true, 30),
            &friday(22 * 60),
            never,
            || None,
        );
        assert_eq!((t.verdict.blocked, t.school), (Some(Block::Bedtime), false));
    }
}
