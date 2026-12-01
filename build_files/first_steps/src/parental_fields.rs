// Parental controls: the time settings of a child account (a daily screen
// time, the two ends of bedtime) and the more time a parent gives: their
// bounds, the steps of their - and + buttons, how they are shown and what
// can be typed in them, whatever the language.

use super::*;

/// Steps of the - and + buttons, in minutes (any value can be typed)
pub(super) const STEP: u32 = 15;
/// Bounds of a daily screen time, in minutes
pub(super) const LIMIT_MIN: u32 = 5;
pub(super) const LIMIT_MAX: u32 = 12 * 60;
/// More time a parent can give at once, in minutes, and its - and + step
/// (more: "No limit today")
pub(super) const EXTRA_MIN: u32 = 5;
pub(super) const EXTRA_MAX: u32 = 4 * 60;
pub(super) const EXTRA_STEP: u32 = 5;
/// The ready-made amounts of more time, in minutes
pub(super) const EXTRA_CHOICES: [u32; 4] = [15, 30, 60, 120];

/// More time one step up or down: the next multiple of the step
pub(super) fn extra_step(value: u32, up: bool) -> u32 {
    let next = if up {
        value / EXTRA_STEP * EXTRA_STEP + EXTRA_STEP
    } else {
        (value.div_ceil(EXTRA_STEP) * EXTRA_STEP).saturating_sub(EXTRA_STEP)
    };
    next.clamp(EXTRA_MIN, EXTRA_MAX)
}

/// A time setting of a child account: a daily screen time or a bedtime end
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Field {
    Weekdays,
    Weekend,
    BedtimeStart,
    BedtimeEnd,
}

impl Field {
    pub(super) fn is_clock(self) -> bool {
        matches!(self, Field::BedtimeStart | Field::BedtimeEnd)
    }

    pub(super) fn get(self, rules: &Rules) -> u32 {
        match self {
            Field::Weekdays => rules.weekdays,
            Field::Weekend => rules.weekend,
            Field::BedtimeStart => rules.bedtime_start,
            Field::BedtimeEnd => rules.bedtime_end,
        }
    }

    pub(super) fn set(self, rules: &mut Rules, value: u32) {
        match self {
            Field::Weekdays => rules.weekdays = value,
            Field::Weekend => rules.weekend = value,
            Field::BedtimeStart => rules.bedtime_start = value,
            Field::BedtimeEnd => rules.bedtime_end = value,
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
    /// a typed 50 min goes to 45 or 1 h; times of day go round midnight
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
    /// of day (20:45, 20h45, 20.45, 2045, 20), whatever the language
    pub(super) fn parse(self, typed: &str) -> Option<u32> {
        let typed = typed.trim().to_lowercase();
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

#[cfg(test)]
mod tests {
    use super::Field;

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
            assert_eq!(Field::Weekdays.parse(typed), Some(minutes), "{typed}");
        }
        for typed in ["", "0", "abc", "1:75", "-5", "1 x"] {
            assert_eq!(Field::Weekdays.parse(typed), None, "{typed}");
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
        assert_eq!(Field::Weekdays.step(50, true), 60);
        assert_eq!(Field::Weekdays.step(50, false), 45);
        assert_eq!(Field::Weekdays.step(60, false), 45);
        assert_eq!(Field::Weekdays.step(15, false), 5);
        assert_eq!(Field::Weekdays.step(720, true), 720);
        assert_eq!(Field::BedtimeStart.step(1245, true), 1260);
        assert_eq!(Field::BedtimeStart.step(1435, true), 0);
        assert_eq!(Field::BedtimeStart.step(0, false), 1425);
        assert_eq!(Field::BedtimeStart.step(10, false), 0);
    }
}
