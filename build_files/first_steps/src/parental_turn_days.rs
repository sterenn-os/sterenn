//! The service's decisions over days drawn at random: a child plays, stops,
//! turns the computer off, a clock battery is flat, network time sets the
//! clock right, a parent gives more time. What must always hold is worked
//! out here on its own, from the real clock, and compared after each turn.
//! A few hundred days in the image build, thousands every week
//! (test-measures.yml, STERENN_DAYS).

use super::*;
use std::collections::BTreeMap;
use sterenn_core::calendar::{date_of, weekday_of};

const MINUTE: i64 = 60;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;

/// The days of each run in the image build
const EACH_BUILD: u64 = 160;

/// Numbers drawn from a seed, the same each time (splitmix64)
struct Dice(u64);

impl Dice {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn between(&mut self, from: i64, to: i64) -> i64 {
        from + (self.next() % (to - from + 1) as u64) as i64
    }

    fn one_in(&mut self, times: i64) -> bool {
        self.between(1, times) == 1
    }

    fn minute(&mut self) -> u32 {
        self.between(0, 24 * 60 - 1) as u32
    }
}

/// The computer, the real time, and what the child really did
struct Home {
    dice: Dice,
    rules: Rules,
    /// What the service wrote
    file: String,
    real: i64,
    /// How far the computer's clock is from the real time
    wrong: i64,
    /// Someone or network time set the clock since the start
    set: bool,
    /// The real time used, by real day
    played: BTreeMap<i64, u64>,
    /// The part of it with the right clock
    surely: BTreeMap<i64, u64>,
    /// The time given, by real day
    given: Vec<(i64, Grant)>,
    /// The last real day the clock was wrong on, when it became wrong, and
    /// whether the day being counted changed since: which part of the time
    /// is today's can then not be known
    unsure: Option<i64>,
    wrong_since: i64,
    moved: bool,
    /// What happened last, for the message of a failure
    story: Vec<String>,
}

fn now_at(at: i64) -> Now {
    let day = at.div_euclid(DAY);
    let (y, m, d) = date_of(day);
    Now {
        date: format!("{y:04}-{m:02}-{d:02}"),
        minute: (at.rem_euclid(DAY) / MINUTE) as u32,
        weekday: weekday_of(day),
        unix: at,
    }
}

/// Whether bedtime holds at a moment of the week: each evening's hours laid
/// on the week, Monday 00:00 first
fn asleep(rules: &Rules, weekday: u32, minute: u32) -> bool {
    const ONE: u32 = 24 * 60;
    let at = (weekday - 1) * ONE + minute;
    rules.bedtime_enabled
        && (0..7).any(|evening| {
            let start = if matches!(evening, 4 | 5) {
                rules.bedtime_start_weekend
            } else {
                rules.bedtime_start
            };
            let morning = (evening + 1) * ONE;
            let from = if start > rules.bedtime_end {
                evening * ONE + start
            } else {
                morning + start
            };
            let hours = from..morning + rules.bedtime_end;
            hours.contains(&at) || hours.contains(&(at + 7 * ONE))
        })
}

impl Home {
    fn new(seed: u64) -> Home {
        let mut dice = Dice(seed);
        let mut rules = Rules::default();
        for minutes in &mut rules.limits {
            *minutes = dice.between(0, 20) as u32 * 15;
        }
        rules.limit_enabled = !dice.one_in(8);
        rules.bedtime_enabled = !dice.one_in(3);
        if dice.one_in(2) {
            rules.bedtime_start = dice.minute();
            rules.bedtime_start_weekend = dice.minute();
            rules.bedtime_end = dice.minute();
        }
        // A day of 2026 to 2028, leap day included
        let real = 20_454 * DAY + dice.between(0, 1000 * DAY);
        Home {
            dice,
            rules,
            file: String::new(),
            real,
            wrong: 0,
            set: true,
            played: BTreeMap::new(),
            surely: BTreeMap::new(),
            given: Vec::new(),
            unsure: None,
            wrong_since: real,
            moved: false,
            story: Vec::new(),
        }
    }

    fn day(&self) -> i64 {
        self.real.div_euclid(DAY)
    }

    fn played_today(&self) -> u64 {
        self.played.get(&self.day()).copied().unwrap_or(0)
    }

    fn tell(&mut self, what: String) {
        let now = now_at(self.real);
        self.story.push(format!(
            "{} {:02}:{:02} {what}",
            now.date,
            now.minute / 60,
            now.minute % 60
        ));
    }

    fn fails(&self, why: &str) -> ! {
        let last = self.story.len().saturating_sub(12);
        panic!(
            "{why}\n{}\nat {:?}, clock off by {} s\n{:?}\n{}",
            self.story[last..].join("\n"),
            now_at(self.real),
            self.wrong,
            self.rules,
            self.file
        );
    }

    /// One turn of the service, `elapsed` seconds after the last one.
    /// Whether the session may stay open
    fn turn(&mut self, on_screen: bool, elapsed: u64) -> bool {
        let now = now_at(self.real + self.wrong);
        let extra: Vec<Grant> = self.given.iter().map(|(_, grant)| *grant).collect();
        let usage = Usage::from_json(&self.file);
        let said = usage.used_today(&now);
        let set = self.set;
        let turn = turn(
            Seen {
                rules: &self.rules,
                usage,
                unsaved: None,
                extra: &extra,
                on_screen,
                elapsed,
            },
            &now,
            || set,
            || Some("org.example.Game".to_owned()),
        );
        self.file = turn.usage.to_json();
        if on_screen {
            *self.played.entry(self.day()).or_default() += elapsed;
            if self.wrong == 0 {
                *self.surely.entry(self.day()).or_default() += elapsed;
            }
        }
        if self.wrong != 0 {
            self.unsure = Some(self.day());
            self.moved |= turn.rolled;
        }
        let mut kept = turn.usage.clone();
        for day in kept.history.iter_mut().chain([&mut kept.today]) {
            // (an hour played twice, by a clock set back, shows as a full one)
            day.hours
                .iter_mut()
                .for_each(|hour| *hour = 3600.min(*hour));
        }
        if Usage::from_json(&self.file) != kept {
            self.fails("the file does not say what the service counted");
        }
        // What the windows and the login read before the service's turn
        let counted = turn.usage.today.seconds - if on_screen { elapsed } else { 0 };
        if said < counted {
            self.fails(&format!("{said} s said before the turn, {counted} s after"));
        }
        if self.wrong == 0 {
            self.right_clock(&now, &turn);
        } else {
            self.wrong_clock(&now, &turn);
        }
        turn.verdict.blocked.is_none()
    }

    /// The clock is right: today's time is the time played since midnight,
    /// whatever the clock said in between, and the limits are the day's own
    fn right_clock(&mut self, now: &Now, turn: &Turn) {
        let played = self.played_today();
        let today = &turn.usage.today;
        if today.date != now.date {
            // A clock that was less than a day ahead is taken for a time
            // zone left behind: tomorrow is begun, and goes on tomorrow
            if today.date != now_at(self.real + DAY).date || self.unsure.is_none() {
                self.fails("the day counted is not today");
            }
            self.unsure = Some(self.day() + 1);
            self.moved = true;
            if today.seconds < played && self.wrong_since.div_euclid(DAY) == self.day() {
                self.fails("the time of the day is given back");
            }
            return;
        }
        let surely = self.surely.get(&self.day()).copied().unwrap_or(0);
        if today.seconds < surely {
            self.fails(&format!(
                "{surely} s played today with the right clock, {} counted",
                today.seconds
            ));
        }
        let known = self.unsure != Some(self.day())
            || (self.wrong_since.div_euclid(DAY) == self.day() && !self.moved);
        if known && today.seconds != played {
            self.fails(&format!(
                "{played} s played today, {} counted",
                today.seconds
            ));
        }
        let given: Vec<u32> = self
            .given
            .iter()
            .filter(|(day, _)| *day == self.day())
            .map(|(_, grant)| grant.minutes)
            .collect();
        let limit = (self.rules.limit_enabled && !given.contains(&0)).then(|| {
            60 * u64::from(self.rules.limits[now.weekday as usize - 1] + given.iter().sum::<u32>())
        });
        let lifted = given.contains(&0)
            || self
                .given
                .iter()
                .any(|(day, g)| *day + 1 == self.day() && g.minutes == 0);
        let expected = if asleep(&self.rules, now.weekday, now.minute) && !lifted {
            Some(Block::Bedtime)
        } else if limit.is_some_and(|limit| today.seconds >= limit) {
            Some(Block::Limit)
        } else {
            None
        };
        // ("No limit today" lifts a night's hours too, told by its own tests)
        if !lifted && turn.verdict.blocked != expected {
            self.fails(&format!("{:?}, not {expected:?}", turn.verdict.blocked));
        }
    }

    /// The clock is wrong: it never gives the day's time a second time while
    /// it is behind, and holds nobody for days
    fn wrong_clock(&self, now: &Now, turn: &Turn) {
        let since = self.real - self.wrong_since;
        let today = &turn.usage.today;
        if self.wrong < 0
            && since < 12 * HOUR
            && self.wrong_since.div_euclid(DAY) == self.day()
            && today.seconds < self.surely.get(&self.day()).copied().unwrap_or(0)
        {
            self.fails("the time of the day is given back");
        }
        if since > 3 * DAY && today.date != now.date {
            self.fails("the days no longer go on");
        }
    }

    /// The child plays until told to stop, or enough
    fn plays(&mut self) {
        let wanted = self.dice.between(1, 300);
        let mut turns = 0;
        while self.turn(turns > 0, if turns > 0 { 60 } else { 0 }) && turns < wanted {
            self.real += 60;
            turns += 1;
        }
        self.tell(format!("played {turns} minutes"));
    }

    fn rests(&mut self) {
        let minutes = if self.dice.one_in(12) {
            self.dice.between(1, 5 * 24 * 60)
        } else {
            self.dice.between(5, 14 * 60)
        };
        self.real += minutes * 60 + self.dice.between(0, 59);
        self.tell(format!("away for {minutes} minutes"));
        self.turn(false, 60);
    }

    /// The computer starts with a clock anywhere, or a few hours away
    fn starts_wrong(&mut self) {
        let far = if self.dice.one_in(2) {
            9000 * DAY
        } else {
            30 * HOUR
        };
        self.wrong = self.dice.between(-far, far);
        self.set = false;
        // (wrong twice in a day: what was not known stays so)
        let doubt = self.unsure == Some(self.day())
            && (self.moved || self.wrong_since.div_euclid(DAY) != self.day());
        self.wrong_since = self.real;
        self.tell(format!("started with a clock off by {} s", self.wrong));
        self.turn(false, 0);
        // The day of that clock begins, and its time is today's
        self.moved = doubt;
    }

    fn set_right(&mut self) {
        self.wrong = 0;
        self.set = true;
        self.tell("the clock is set right".to_owned());
        self.turn(false, 0);
    }

    fn gives_time(&mut self) {
        let minutes = if self.dice.one_in(6) {
            0
        } else {
            self.dice.between(1, 8) as u32 * 15
        };
        let grant = Grant {
            at: self.real,
            minutes,
            past_bedtime: false,
            day: Some(self.day()),
        };
        self.given.push((self.day(), grant));
        self.tell(format!("a parent gives {minutes} minutes"));
    }

    /// Lives until that many days went by
    fn lives(mut self, days: i64, clock: bool) {
        let end = self.real + days * DAY;
        while self.real < end {
            self.plays();
            self.rests();
            if clock && self.wrong == 0 && self.dice.one_in(4) {
                self.starts_wrong();
            } else if self.wrong != 0 && self.dice.one_in(3) {
                self.set_right();
            }
            if self.wrong == 0 && self.dice.one_in(9) {
                self.gives_time();
            }
        }
    }
}

/// Forty days a home: another child, other rules
fn homes(clock: bool) {
    let days = std::env::var("STERENN_DAYS").ok();
    let days: u64 = days
        .and_then(|days| days.parse().ok())
        .unwrap_or(EACH_BUILD);
    std::thread::scope(|scope| {
        for part in 0..4 {
            scope.spawn(move || {
                for seed in (part..days / 40).step_by(4) {
                    Home::new(seed).lives(40, clock);
                }
            });
        }
    });
}

#[test]
fn the_limits_hold_on_random_days() {
    homes(false);
}

#[test]
fn a_wrong_clock_neither_gives_nor_takes_time() {
    homes(true);
}
