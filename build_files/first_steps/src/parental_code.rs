// Parental controls: the parental code, a few digits a parent types on a
// child's computer to give more time, so that their administrator password is
// not typed in front of the child. It gives more time and nothing else.
//
// Its hash is readable by root alone (sterenn-parental-helper set-code
// writes it; the service checks a code typed, parental_daemon.rs). Each code
// typed is noted, so that wrong ones lead to a wait that grows, and the
// parent sees them (the home page, the family check-up).

use crate::parental_rules::{CONFIG_DIR, STATE_DIR};
use std::path::PathBuf;

/// Digits in a code
pub const SHORTEST: usize = 4;
pub const LONGEST: usize = 6;
/// Wrong codes in a row before a wait
pub const TRIES: u32 = 3;
/// The first wait, doubled after each round of wrong codes, up to a day
const FIRST_WAIT: i64 = 15 * 60;
const LONGEST_WAIT: i64 = 24 * 3600;
/// The codes typed are kept this long
const KEPT: i64 = 7 * 24 * 3600;

/// The code's hash (yescrypt), root's alone
pub fn hash_path() -> PathBuf {
    PathBuf::from(CONFIG_DIR).join("code.hash")
}

/// The codes typed: root writes, the parents read
pub fn attempts_path() -> PathBuf {
    PathBuf::from(STATE_DIR).join("code-attempts")
}

/// Whether a parent chose a code (the file is not readable, but seen)
pub fn has_code() -> bool {
    hash_path().exists()
}

/// A code a parent may choose: 4 to 6 digits
pub fn valid(code: &str) -> bool {
    (SHORTEST..=LONGEST).contains(&code.len()) && code.bytes().all(|b| b.is_ascii_digit())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Right,
    Wrong,
    /// A parent chose a new code: the wrong ones before it no longer count
    New,
}

/// A code typed, or a new code chosen
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attempt {
    /// Unix time
    pub at: i64,
    /// The account whose session it was typed in ("-" for a new code)
    pub user: String,
    pub outcome: Outcome,
}

impl Attempt {
    /// A line of the file: "unix user right|wrong|new"
    fn parse(line: &str) -> Option<Attempt> {
        let mut words = line.split_whitespace();
        let at = words.next()?.parse().ok()?;
        let user = words.next()?.to_owned();
        let outcome = match words.next()? {
            "right" => Outcome::Right,
            "wrong" => Outcome::Wrong,
            "new" => Outcome::New,
            _ => return None,
        };
        Some(Attempt { at, user, outcome })
    }

    fn line(&self) -> String {
        let outcome = match self.outcome {
            Outcome::Right => "right",
            Outcome::Wrong => "wrong",
            Outcome::New => "new",
        };
        format!("{} {} {outcome}\n", self.at, self.user)
    }
}

pub fn parse(text: &str) -> Vec<Attempt> {
    text.lines().filter_map(Attempt::parse).collect()
}

pub fn load() -> Vec<Attempt> {
    parse(&crate::parental_files::read(&attempts_path()).unwrap_or_default())
}

/// The file with one more, the old ones left out
pub fn with(attempts: &[Attempt], new: Attempt) -> String {
    attempts
        .iter()
        .filter(|attempt| attempt.at > new.at.saturating_sub(KEPT))
        .chain([&new])
        .map(Attempt::line)
        .collect()
}

/// Whether a code can be typed now
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lock {
    /// Yes, with this many tries before a wait
    Open(u32),
    /// Not before this unix time
    Until(i64),
}

pub fn lock(attempts: &[Attempt], now: i64) -> Lock {
    // The wrong codes in a row, since the last right one or new code
    let wrong: Vec<&Attempt> = attempts
        .iter()
        .rev()
        .take_while(|attempt| attempt.outcome == Outcome::Wrong)
        .collect();
    let count = wrong.len() as u32;
    if let Some(last) = wrong.first()
        && count.is_multiple_of(TRIES)
    {
        let rounds = count / TRIES;
        let wait = (FIRST_WAIT << (rounds - 1).min(10)).min(LONGEST_WAIT);
        if now < last.at.saturating_add(wait) {
            return Lock::Until(last.at.saturating_add(wait));
        }
    }
    Lock::Open(TRIES - count % TRIES)
}

/// The wrong codes typed since `since` (unix time), and the last of them;
/// none from before a new code (the parent saw to them)
pub fn wrong_since(attempts: &[Attempt], since: i64) -> Option<(usize, &Attempt)> {
    let after_new = attempts
        .iter()
        .rposition(|attempt| attempt.outcome == Outcome::New)
        .map_or(0, |new| new + 1);
    let wrong: Vec<&Attempt> = attempts[after_new..]
        .iter()
        .filter(|attempt| attempt.outcome == Outcome::Wrong && attempt.at >= since)
        .collect();
    Some((wrong.len(), wrong.last()?))
}

/// The parent sees wrong codes from this many in a day: one wait at least
/// (fewer may be their own typos)
pub const TOLD: usize = TRIES as usize;

#[cfg(test)]
mod tests {
    use super::*;

    fn attempt(at: i64, outcome: Outcome) -> Attempt {
        Attempt {
            at,
            user: "lea".into(),
            outcome,
        }
    }

    #[test]
    fn codes() {
        assert!(valid("1234") && valid("123456"));
        assert!(!valid("123") && !valid("1234567") && !valid("12a4") && !valid(" 1234"));
    }

    #[test]
    fn wrong_codes_lead_to_a_wait_that_grows() {
        let mut attempts = vec![attempt(0, Outcome::New)];
        assert_eq!(lock(&attempts, 10), Lock::Open(3));
        attempts.push(attempt(100, Outcome::Wrong));
        attempts.push(attempt(110, Outcome::Wrong));
        assert_eq!(lock(&attempts, 120), Lock::Open(1));
        attempts.push(attempt(120, Outcome::Wrong));
        assert_eq!(lock(&attempts, 130), Lock::Until(120 + 15 * 60));
        assert_eq!(lock(&attempts, 120 + 15 * 60), Lock::Open(3));
        for at in [2000, 2010, 2020] {
            attempts.push(attempt(at, Outcome::Wrong));
        }
        assert_eq!(lock(&attempts, 2030), Lock::Until(2020 + 30 * 60));
        // A day at most
        let many: Vec<Attempt> = (0..60).map(|at| attempt(at, Outcome::Wrong)).collect();
        assert_eq!(lock(&many, 100), Lock::Until(59 + 24 * 3600));
        // The right code, or a new one, starts again
        attempts.push(attempt(2040, Outcome::Right));
        assert_eq!(lock(&attempts, 2050), Lock::Open(3));
    }

    #[test]
    fn the_file_keeps_a_week() {
        let attempts = parse("5 lea wrong\nnot a line\n700000 - new\n");
        assert_eq!(attempts.len(), 2);
        let text = with(&attempts, attempt(800_000, Outcome::Right));
        assert_eq!(text, "700000 - new\n800000 lea right\n");
        assert_eq!(parse(&text)[1], attempt(800_000, Outcome::Right));
        let two = parse("5 lea wrong\n9 tom wrong\n");
        let (count, last) = wrong_since(&two, 0).expect("two");
        assert_eq!((count, last.user.as_str()), (2, "tom"));
        assert_eq!(wrong_since(&attempts, 10), None);
        let changed = parse("5 lea wrong\n7 - new\n9 tom wrong\n");
        assert_eq!(wrong_since(&changed, 0).map(|(count, _)| count), Some(1));
    }
}
