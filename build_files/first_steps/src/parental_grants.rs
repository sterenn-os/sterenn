// Parental controls: the more time given to a child, in their History tab,
// so that a parent also sees the time given on the child's own screen, with
// the parental code or a password. The grants file keeps two days
// (sterenn-parental-extend). The codes typed come from the attempts file
// (parental_code.rs). Under it, the sites and applications allowed until
// midnight, from the child's requests (parental_requests.rs).

use super::*;
use parental_code::{Attempt, Outcome};
use parental_rules::Grant;

/// A right code or password typed at most this long before a grant gave it
const TYPED_BEFORE: i64 = 60;

/// A grant, as the parent reads it
#[derive(Debug, PartialEq)]
struct Given {
    /// 0 today, -1 yesterday
    day: i64,
    /// "17:05"
    clock: String,
    /// 0: no limit for the rest of the day
    minutes: u32,
    /// Typed on the child's screen, rather than given from a parent's account
    typed: bool,
}

/// The grants of `user` today and yesterday, newest first (as the guide
/// says: the file keeps two days, older lines are only those not trimmed
/// yet, one dated after today was given while the clock was ahead)
fn given(grants: &[Grant], attempts: &[Attempt], user: &str, now: &Now) -> Vec<Given> {
    let mut given: Vec<Given> = grants
        .iter()
        .map(|grant| {
            let minute = i64::from(now.minute) + grant.at.saturating_sub(now.unix).div_euclid(60);
            // The day it was given on, when the file says it (the clock
            // may have changed since)
            let day = grant
                .day
                .zip(parental_rules::day_number(&now.date))
                .map_or(minute.div_euclid(24 * 60), |(day, today)| day - today);
            Given {
                day,
                clock: parental_rules::clock(minute.rem_euclid(24 * 60) as u32),
                minutes: grant.minutes,
                typed: attempts.iter().any(|attempt| {
                    attempt.user == user
                        && attempt.outcome == Outcome::Right
                        && (0..=TYPED_BEFORE).contains(&(grant.at - attempt.at))
                }),
            }
        })
        .filter(|given| (-1..=0).contains(&given.day))
        .collect();
    given.reverse();
    given
}

impl App {
    /// The section under the chart, when time was given in the days shown
    /// (`first` to `last`, day numbers, `today`'s too)
    pub(super) fn grants_section<'a>(
        &self,
        account: &Account,
        attempts: &[Attempt],
        now: &Now,
        (first, last, today): (i64, i64, i64),
    ) -> Option<Element<'a, Message>> {
        let space_s = theme::spacing().space_s;
        let shown: Vec<Given> = given(&account.extra, attempts, &account.user, now)
            .into_iter()
            .filter(|given| (first..=last).contains(&(today + given.day)))
            .collect();
        if shown.is_empty() {
            return None;
        }
        let mut section = settings::section().title(tr("More time given"));
        for given in shown {
            let title = match given.minutes {
                0 => tr("No limit for the rest of the day").to_owned(),
                minutes => fill(
                    tr("More time given|{} more"),
                    &duration(u64::from(minutes) * 60),
                ),
            };
            let when = fill(
                tr(if given.day == 0 {
                    "Today at {}"
                } else {
                    "Yesterday at {}"
                }),
                &given.clock,
            );
            let how = tr(if given.typed {
                "Typed on the child’s screen"
            } else {
                "From a parent’s account"
            });
            section = section.add(
                settings::item_row(vec![two_lines(title, format!("{when} · {how}"))])
                    .spacing(space_s),
            );
        }
        Some(section.into())
    }
}

impl App {
    /// The sites and applications allowed for a day in the days shown,
    /// answering the child's requests
    pub(super) fn day_grants_section<'a>(
        &self,
        account: &Account,
        now: &Now,
        (first, last, today): (i64, i64, i64),
    ) -> Option<Element<'a, Message>> {
        let space_s = theme::spacing().space_s;
        let rows: Vec<Element<'a, Message>> = account
            .requests
            .answered
            .iter()
            .rev()
            .filter(|answered| {
                answered.answer == parental_requests::Answer::Today
                    && answered.item.kind != parental_requests::Kind::Time
            })
            .filter_map(|answered| {
                let day = parental_rules::day_number(&answered.day)?;
                if !(first..=last).contains(&day) || day < today - 1 {
                    return None;
                }
                let minute = i64::from(now.minute)
                    + (i64::try_from(answered.unix).ok()? - now.unix).div_euclid(60);
                let clock = parental_rules::clock(minute.rem_euclid(24 * 60) as u32);
                let when = fill(
                    tr(if day == today {
                        "Today at {}"
                    } else {
                        "Yesterday at {}"
                    }),
                    &clock,
                );
                let how = tr(if answered.here {
                    "Typed on the child’s screen"
                } else if answered.who.is_some() {
                    "From a linked computer"
                } else {
                    "From a parent’s account"
                });
                Some(
                    settings::item_row(vec![two_lines(
                        self.item_label(&answered.item),
                        format!("{when} · {how}"),
                    )])
                    .spacing(space_s)
                    .into(),
                )
            })
            .collect();
        if rows.is_empty() {
            return None;
        }
        let mut section = settings::section().title(tr("Allowed until midnight"));
        for row in rows {
            section = section.add(row);
        }
        Some(section.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_where_time_was_given() {
        // 2026-12-06 at 18:00
        let now = Now {
            date: "2026-12-06".to_owned(),
            minute: 18 * 60,
            weekday: 7,
            unix: 1_800_000_000,
        };
        let grants = [
            // Five days ago, not trimmed yet: not shown
            Grant::new(now.unix - 5 * 86400, 30, true),
            // Yesterday at 19:40, from a parent's account
            Grant::new(now.unix - (22 * 60 + 20) * 60, 0, true),
            // Today at 17:05, the code typed 5 seconds before
            Grant::new(now.unix - 55 * 60, 30, false),
        ];
        let right = |user: &str, at: i64| Attempt {
            at,
            user: user.to_owned(),
            outcome: Outcome::Right,
            kind: parental_code::Kind::Code,
        };
        let attempts = [
            right("lea", now.unix - 55 * 60 - 5),
            // Another child's code, and one long before the first grant
            right("tom", now.unix - 55 * 60 - 5),
            right("lea", now.unix - 23 * 3600),
        ];
        assert_eq!(
            given(&grants, &attempts, "lea", &now),
            [
                Given {
                    day: 0,
                    clock: "17:05".to_owned(),
                    minutes: 30,
                    typed: true,
                },
                Given {
                    day: -1,
                    clock: "19:40".to_owned(),
                    minutes: 0,
                    typed: false,
                },
            ]
        );
        // The day written in the file wins over the clock's arithmetic
        let dated =
            [Grant::new(now.unix - 3600, 15, false).on(parental_rules::day_number("2026-12-05"))];
        assert_eq!(given(&dated, &[], "lea", &now)[0].day, -1);
    }
}
