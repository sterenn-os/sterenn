// Parental controls: the time settings of a child account (the screen
// time of each day, the starts and the end of bedtime): their bounds, the
// steps of their - and + buttons, how they are shown and what can be typed
// in them, whatever the language. Also the amounts of more time a parent
// gives, and the days picked to set their screen time.

use super::*;

/// Steps of the - and + buttons, in minutes (any value can be typed)
pub(super) const STEP: u32 = 15;
/// Bounds of a daily screen time, in minutes
pub(super) const LIMIT_MIN: u32 = 5;
pub(super) const LIMIT_MAX: u32 = 12 * 60;
/// The amounts of more time a parent can give at once, in minutes (more:
/// no limit for the day)
pub(super) const EXTRA_CHOICES: [u32; 4] = [15, 30, 60, 120];

// The fields that get the keyboard as they show. Each has a name of its own:
// a window crashes when two of its fields have the same one, or when a name
// changes places among its neighbours.

/// The first field of a page: the child's name, the site to add
pub(super) fn field_id() -> widget::Id {
    widget::Id::new("parental-field")
}

/// The parental code to choose, in its dialog
pub(super) fn new_code_id() -> widget::Id {
    widget::Id::new("parental-new-code")
}

/// The parental code, on the child's screen
pub(super) fn code_id() -> widget::Id {
    widget::Id::new("parental-code")
}

/// A parent's password, on the child's screen
pub(super) fn password_id() -> widget::Id {
    widget::Id::new("parental-password")
}

/// "1 h 20 min", "2 h", "25 min"
pub(super) fn duration(seconds: u64) -> String {
    let minutes = seconds / 60;
    let (h, m) = (minutes / 60, minutes % 60);
    if h == 0 {
        tr("{m} min").replace("{m}", &m.to_string())
    } else if m == 0 {
        tr("{h} h").replace("{h}", &h.to_string())
    } else {
        tr("{h} h {m} min")
            .replace("{h}", &h.to_string())
            .replace("{m}", &format!("{m:02}"))
    }
}

/// Days of the week picked, one bit each: Monday is 1, Sunday 1 << 6
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Days(pub(super) u8);

impl Days {
    pub(super) const WEEKDAYS: Days = Days(0b001_1111);
    pub(super) const WEEKEND: Days = Days(0b110_0000);
    pub(super) const ALL: Days = Days(0b111_1111);

    /// One day (1 = Monday ... 7 = Sunday)
    pub(super) fn one(weekday: u32) -> Days {
        Days(1 << (weekday.clamp(1, 7) - 1))
    }

    pub(super) fn has(self, weekday: u32) -> bool {
        self.0 & Days::one(weekday).0 != 0
    }

    /// The days picked, Monday first
    pub(super) fn list(self) -> impl Iterator<Item = u32> {
        (1..=7).filter(move |weekday| self.has(*weekday))
    }

    /// A click on a day: that day alone, or with Shift, the day added to
    /// the days picked or taken out of them (one stays)
    pub(super) fn click(self, weekday: u32, shift: bool) -> Days {
        let day = Days::one(weekday);
        match (shift, self.0 ^ day.0) {
            (false, _) | (true, 0) => day,
            (true, days) => Days(days),
        }
    }
}

/// A time setting of a child account: the screen time of the days picked,
/// a bedtime start or its end
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Field {
    Limit(Days),
    BedtimeStart,
    BedtimeStartWeekend,
    BedtimeEnd,
}

impl Field {
    pub(super) fn is_clock(self) -> bool {
        !matches!(self, Field::Limit(_))
    }

    /// The value: for several days, the first one's
    pub(super) fn get(self, rules: &Rules) -> u32 {
        match self {
            Field::Limit(days) => days
                .list()
                .next()
                .map_or(0, |weekday| rules.limits[weekday as usize - 1]),
            Field::BedtimeStart => rules.bedtime_start,
            Field::BedtimeStartWeekend => rules.bedtime_start_weekend,
            Field::BedtimeEnd => rules.bedtime_end,
        }
    }

    pub(super) fn set(self, rules: &mut Rules, value: u32) {
        match self {
            Field::Limit(days) => {
                for weekday in days.list() {
                    rules.limits[weekday as usize - 1] = value;
                }
            }
            Field::BedtimeStart => rules.bedtime_start = value,
            Field::BedtimeStartWeekend => rules.bedtime_start_weekend = value,
            Field::BedtimeEnd => rules.bedtime_end = value,
        }
    }

    /// The value shown: none when the days picked have different times,
    /// so that the first day's is never taken for the others'
    pub(super) fn shown(self, rules: &Rules) -> Option<u32> {
        let value = self.get(rules);
        self.holds(rules, value).then_some(value)
    }

    /// One step up or down: each day picked from its own time
    pub(super) fn step_in(self, rules: &mut Rules, up: bool) {
        match self {
            Field::Limit(days) => {
                for weekday in days.list() {
                    let limit = &mut rules.limits[weekday as usize - 1];
                    *limit = self.step(*limit, up);
                }
            }
            _ => self.set(rules, self.step(self.get(rules), up)),
        }
    }

    /// Whether a value is the setting's, for each of its days
    pub(super) fn holds(self, rules: &Rules, value: u32) -> bool {
        match self {
            Field::Limit(days) => days
                .list()
                .all(|weekday| rules.limits[weekday as usize - 1] == value),
            _ => self.get(rules) == value,
        }
    }

    pub(super) fn show(self, value: u32) -> String {
        if self.is_clock() {
            parental_rules::clock(value)
        } else {
            duration(u64::from(value) * 60)
        }
    }

    /// The value one step up or down: the next multiple of the step, so that
    /// a typed 50 min goes to 45 or 1 h. Times of day go round midnight
    pub(super) fn step(self, value: u32, up: bool) -> u32 {
        let next = if up {
            value / STEP * STEP + STEP
        } else {
            value.div_ceil(STEP) * STEP - STEP.min(value.div_ceil(STEP) * STEP)
        };
        if self.is_clock() {
            if !up && value == 0 {
                24 * 60 - STEP
            } else {
                next % (24 * 60)
            }
        } else {
            next.clamp(LIMIT_MIN, LIMIT_MAX)
        }
    }

    /// What was typed: a duration (45, 45 min, 1 h, 1h20, 1:20) or a time
    /// of day (20:45, 20h45, 20.45, 2045, 20, 8:45 pm), whatever the
    /// language
    pub(super) fn parse(self, typed: &str) -> Option<u32> {
        let typed = typed.trim().to_lowercase();
        // "8:45 pm", "8:45 p.m."
        let half = [("am", false), ("pm", true), ("a.m.", false), ("p.m.", true)]
            .into_iter()
            .filter(|_| self.is_clock())
            .find_map(|(mark, after)| Some((typed.strip_suffix(mark)?.trim_end(), after)));
        if let Some((typed, after)) = half {
            let time = self.parse(typed)?;
            return (60..13 * 60)
                .contains(&time)
                .then(|| time % (12 * 60) + if after { 12 * 60 } else { 0 });
        }
        // Groups of digits, of letters, and separators, in order
        let mut tokens: Vec<String> = Vec::new();
        for c in typed.chars() {
            let kind = |c: char| (c.is_ascii_digit(), c.is_alphabetic());
            match tokens.last_mut() {
                Some(last)
                    if !c.is_whitespace()
                        && last.chars().next().map(kind) == Some(kind(c))
                        && (c.is_ascii_digit() || c.is_alphabetic()) =>
                {
                    last.push(c)
                }
                _ if c.is_whitespace() => {}
                _ => tokens.push(c.to_string()),
            }
        }
        let mut numbers: Vec<String> = Vec::new();
        let mut hours_mark = false;
        for token in &tokens {
            let first = token.chars().next()?;
            if first.is_ascii_digit() {
                numbers.push(token.clone());
            } else if numbers.len() == 1 && (matches!(first, ':' | '.' | ',' | 'h' | 's' | 'o')) {
                // 1:20, 1.20, h, hours, heures, Std, Stunden, ore
                hours_mark = true;
            } else if !first.is_alphabetic() || !matches!(first, 'h' | 's' | 'o' | 'm') {
                return None;
            }
        }
        let values: Vec<u32> = numbers
            .iter()
            .map(|n| n.parse().ok())
            .collect::<Option<_>>()?;
        if self.is_clock() {
            let (h, m) = match values.as_slice() {
                [n] if numbers[0].len() >= 3 => (n / 100, n % 100),
                [h] => (*h, 0),
                [h, m] => (*h, *m),
                _ => return None,
            };
            (h <= 24 && m < 60 && h * 60 + m <= 24 * 60).then_some((h * 60 + m) % (24 * 60))
        } else {
            let minutes = match values.as_slice() {
                [m] if !hours_mark => *m,
                [h] => h.checked_mul(60)?,
                [h, m] if hours_mark && *m < 60 => h.checked_mul(60)? + m,
                _ => return None,
            };
            (minutes > 0).then_some(minutes.clamp(LIMIT_MIN, LIMIT_MAX))
        }
    }
}

impl App {
    /// A time typed, once Enter is pressed or the field left: saved if it
    /// changes the rules, else what to type instead, under the field
    pub(super) fn commit(&mut self) -> Task<Message> {
        let Some((field, typed)) = self.editing.take() else {
            return Task::none();
        };
        let Some(mut rules) = self.shown_rules() else {
            return Task::none();
        };
        match field.parse(&typed) {
            Some(value) if field.holds(&rules, value) => {}
            Some(value) => {
                field.set(&mut rules, value);
                return self.update(Message::Rules(rules));
            }
            None => {
                // As wide as the field and its buttons (the tests check it)
                let instead = if field.is_clock() {
                    fill(tr("For example {}."), &parental_rules::clock(20 * 60 + 45))
                } else {
                    tr("For example 45 or 1:20.").to_owned()
                };
                self.wrong = self
                    .rules_owner()
                    .map(|user| (user.to_owned(), field, instead));
            }
        }
        Task::none()
    }
}

#[cfg(test)]
mod tests {
    use super::{Days, Field, Rules};

    const ALL: Field = Field::Limit(Days::ALL);

    #[test]
    fn days_picked() {
        let wednesday = Days::one(3);
        assert_eq!(wednesday.list().collect::<Vec<_>>(), [3]);
        // A click: that day alone. With Shift, added or taken out
        assert_eq!(Days::WEEKDAYS.click(6, false), Days::one(6));
        assert_eq!(wednesday.click(5, true).list().collect::<Vec<_>>(), [3, 5]);
        assert_eq!(Days::WEEKEND.click(7, true), Days::one(6));
        // The last day stays
        assert_eq!(wednesday.click(3, true), wednesday);
        assert!(Days::WEEKEND.has(7) && !Days::WEEKEND.has(5));
    }

    #[test]
    fn typed_durations() {
        for (typed, minutes) in [
            ("45", 45),
            ("45 min", 45),
            ("1 h", 60),
            ("1h20", 80),
            ("1 h 20 min", 80),
            ("1:20", 80),
            ("2 Std", 120),
            ("2", 5),
            ("30h", 720),
        ] {
            assert_eq!(ALL.parse(typed), Some(minutes), "{typed}");
        }
        for typed in ["", "0", "abc", "1:75", "-5", "1 x"] {
            assert_eq!(ALL.parse(typed), None, "{typed}");
        }
    }

    #[test]
    fn typed_times() {
        for (typed, minute) in [
            ("20:45", 1245),
            ("20h45", 1245),
            ("20.45", 1245),
            ("2045", 1245),
            ("20", 1200),
            ("7", 420),
            ("0:00", 0),
            ("24:00", 0),
        ] {
            assert_eq!(Field::BedtimeStart.parse(typed), Some(minute), "{typed}");
        }
        for typed in ["25:00", "20:60", "abc", "2475"] {
            assert_eq!(Field::BedtimeStart.parse(typed), None, "{typed}");
        }
    }

    #[test]
    fn steps() {
        assert_eq!(ALL.step(50, true), 60);
        assert_eq!(ALL.step(50, false), 45);
        assert_eq!(ALL.step(60, false), 45);
        assert_eq!(ALL.step(15, false), 5);
        assert_eq!(ALL.step(720, true), 720);
        assert_eq!(Field::BedtimeStart.step(1245, true), 1260);
        assert_eq!(Field::BedtimeStart.step(1435, true), 0);
        assert_eq!(Field::BedtimeStart.step(0, false), 1425);
        assert_eq!(Field::BedtimeStart.step(10, false), 0);
    }

    #[test]
    fn days_with_different_times() {
        let mut rules = Rules::none();
        rules.limits = [60, 60, 90, 60, 60, 120, 120];
        // Monday and Tuesday share a time, the school days do not
        let monday_tuesday = Field::Limit(Days(0b11));
        let weekdays = Field::Limit(Days::WEEKDAYS);
        assert_eq!(monday_tuesday.shown(&rules), Some(60));
        assert_eq!(weekdays.shown(&rules), None);
        // Each day goes one step from its own time. The other days stay
        weekdays.step_in(&mut rules, true);
        assert_eq!(rules.limits, [75, 75, 105, 75, 75, 120, 120]);
        weekdays.step_in(&mut rules, false);
        weekdays.step_in(&mut rules, false);
        assert_eq!(rules.limits, [45, 45, 75, 45, 45, 120, 120]);
        // A typed time is for every day picked
        weekdays.set(&mut rules, 30);
        assert_eq!(weekdays.shown(&rules), Some(30));
        assert_eq!(rules.limits[5..], [120, 120]);
        // Times of day keep a single value
        Field::BedtimeEnd.step_in(&mut rules, true);
        assert_eq!(Field::BedtimeEnd.shown(&rules), Some(rules.bedtime_end));
    }
}
