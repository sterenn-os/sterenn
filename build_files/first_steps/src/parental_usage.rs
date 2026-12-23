// Parental controls: the time an account used, today and the days before,
// as the service counts it (parental_daemon.rs). The older days are in the
// history (parental_days.rs).

use serde_json::{Value, json};
use std::collections::BTreeMap;

pub use crate::calendar::day_number;
use crate::parental_rules::{HISTORY_DAYS, Now, clean_app_id, usage_path};

/// One day of use
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Day {
    pub date: String,
    /// 1 = Monday ... 7 = Sunday
    pub weekday: u32,
    pub seconds: u64,
    /// The same time by application in front (its Wayland app id, see
    /// FOCUS): what the session's agent said was in front when the time
    /// was counted
    pub apps: BTreeMap<String, u64>,
    /// The same time by hour (24 of them, none for the days counted before
    /// the hours were)
    pub hours: Vec<u64>,
    /// Of that time, what went over the limit with "Only warn"
    /// (Rules::warn_only)
    pub over: u64,
}

impl Day {
    /// A day that starts, with nothing used
    fn new(now: &Now) -> Day {
        Day {
            date: now.date.clone(),
            weekday: now.weekday,
            ..Default::default()
        }
    }

    /// Adds time used, during `hour` (0 to 23)
    pub fn add(&mut self, hour: u32, seconds: u64) {
        self.seconds += seconds;
        if self.hours.len() != 24 {
            self.hours = vec![0; 24];
        }
        if let Some(slot) = self.hours.get_mut(hour as usize) {
            *slot += seconds;
        }
    }

    /// Adds the time of another day (counted under a wrong date) to this one
    fn merge(&mut self, other: &Day) {
        self.seconds += other.seconds;
        self.over += other.over;
        for (app, seconds) in &other.apps {
            *self.apps.entry(app.clone()).or_default() += seconds;
        }
        if other.hours.len() == 24 {
            if self.hours.len() != 24 {
                self.hours = vec![0; 24];
            }
            for (slot, seconds) in self.hours.iter_mut().zip(&other.hours) {
                *slot += seconds;
            }
        }
    }

    pub(crate) fn from_value(v: &Value) -> Day {
        // (a damaged file: no count so large that adding to it overflows)
        let count = |v: &Value| v.as_u64().map(|n| n.min(u64::from(u32::MAX)));
        let hours: Vec<u64> = v["hours"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|seconds| seconds.as_u64().unwrap_or(0).min(3600))
            .collect();
        Day {
            date: v["date"].as_str().unwrap_or_default().to_owned(),
            weekday: v["weekday"].as_u64().unwrap_or(0) as u32,
            seconds: count(&v["seconds"]).unwrap_or(0),
            apps: v["apps"]
                .as_object()
                .into_iter()
                .flatten()
                .filter_map(|(id, seconds)| Some((clean_app_id(id)?, count(seconds)?)))
                .collect(),
            hours: if hours.len() == 24 { hours } else { Vec::new() },
            over: count(&v["over"]).unwrap_or(0),
        }
    }

    pub(crate) fn to_value(&self) -> Value {
        let mut value = json!({"date": self.date, "weekday": self.weekday, "seconds": self.seconds, "apps": self.apps});
        if self.hours.len() == 24 {
            value["hours"] = json!(self.hours);
        }
        if self.over > 0 {
            value["over"] = json!(self.over);
        }
        value
    }
}

/// The attribute of the file of the time used that holds a later one, while
/// the disk has no room for a new file: an attribute takes none. It goes
/// with the file, once a new one replaces it.
pub const LATER: &str = "user.sterenn.later";

/// The time an account used: today, and the days before (oldest first)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Usage {
    pub today: Day,
    pub history: Vec<Day>,
    /// The last time the clock was found ahead (see roll), for the family
    /// check-up
    pub ahead: Option<Ahead>,
    /// The clock is behind the day being counted (see roll)
    pub behind_since: Option<Behind>,
    /// The day that was being counted when the days went on from an earlier
    /// date (see roll): it goes on if its date comes back
    pub aside: Option<Day>,
}

/// A clock found behind, while nothing says which date is right
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Behind {
    /// The day being counted then
    pub counted: String,
    /// The first date seen before it
    pub since: String,
}

/// A date found ahead of the real one, once network time set the clock
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ahead {
    /// The real date, when it was found
    pub found: String,
    /// The time counted under the later dates
    pub seconds: u64,
}

impl Usage {
    pub fn from_json(text: &str) -> Usage {
        let value: Value = serde_json::from_str(text).unwrap_or_default();
        Usage {
            today: Day::from_value(&value["today"]),
            history: value["history"]
                .as_array()
                .into_iter()
                .flatten()
                .map(Day::from_value)
                .collect(),
            ahead: value["ahead"]["found"].as_str().map(|found| Ahead {
                found: found.to_owned(),
                seconds: value["ahead"]["seconds"]
                    .as_u64()
                    .unwrap_or(0)
                    .min(u64::from(u32::MAX)),
            }),
            behind_since: value["behind"]["since"].as_str().map(|since| Behind {
                counted: value["behind"]["counted"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned(),
                since: since.to_owned(),
            }),
            aside: value["aside"]
                .is_object()
                .then(|| Day::from_value(&value["aside"])),
        }
    }

    pub fn to_json(&self) -> String {
        let mut value = json!({
            "today": self.today.to_value(),
            "history": self.history.iter().map(Day::to_value).collect::<Vec<_>>(),
        });
        if let Some(ahead) = &self.ahead {
            value["ahead"] = json!({"found": ahead.found, "seconds": ahead.seconds});
        }
        if let Some(behind) = &self.behind_since {
            value["behind"] = json!({"counted": behind.counted, "since": behind.since});
        }
        if let Some(aside) = &self.aside {
            value["aside"] = aside.to_value();
        }
        value.to_string()
    }

    pub fn load(user: &str) -> Usage {
        let path = usage_path(user);
        let later = (!crate::parental_files::given())
            .then(|| crate::host::xattr(&path, LATER))
            .flatten()
            .and_then(|text| String::from_utf8(text).ok());
        let text = later.map_or_else(|| crate::parental_files::read(&path), Ok);
        let why = match &text {
            Ok(text) if serde_json::from_str::<Value>(text).is_ok_and(|v| v.is_object()) => None,
            Ok(_) => Some("not understood".to_owned()),
            Err(error) if error.kind() == std::io::ErrorKind::InvalidData => {
                Some(error.to_string())
            }
            Err(_) => None,
        };
        if let Some(why) = why {
            eprintln!("The screen time of {user} cannot be read ({why}): it starts at zero");
        }
        text.map(|text| Usage::from_json(&text)).unwrap_or_default()
    }

    /// Starts a new day when the date moved on. True when the days changed.
    /// A computer's clock can be wrong at start (a flat clock battery, a
    /// date changed in the firmware) and set right later by network time,
    /// so a date before the day being counted never starts a day at zero:
    /// that day goes on while the clock may be wrong. Once network time or an
    /// administrator set the clock (`clock_set`, asked only then), that day
    /// was counted under a date ahead: its time is today's, added to today's
    /// own if the week has it. When nobody did (a computer kept offline) and
    /// a later date comes, still before that day, the clock works: the days
    /// go on from there.
    pub fn roll(&mut self, now: &Now, clock_set: impl FnOnce() -> bool) -> bool {
        if self.today.date == now.date {
            return false;
        }
        if let Some(today) = self.behind(now) {
            let set = clock_set();
            if !set && !self.moved_on(now) {
                let noted = self.behind_since.as_ref().is_some_and(|behind| {
                    behind.counted == self.today.date && behind.since <= now.date
                });
                if !noted {
                    self.behind_since = Some(Behind {
                        counted: self.today.date.clone(),
                        since: now.date.clone(),
                    });
                }
                return false;
            }
            // Days dated after today were counted under that wrong date too
            let later: u64 = self
                .history
                .iter()
                .filter(|day| day_number(&day.date).is_some_and(|day| day > today))
                .map(|day| day.seconds)
                .sum();
            self.history
                .retain(|day| day_number(&day.date).is_some_and(|day| day <= today));
            let ahead = std::mem::take(&mut self.today);
            self.ahead = Some(Ahead {
                found: now.date.clone(),
                seconds: ahead.seconds + later,
            });
            self.today = match self.history.iter().position(|day| day.date == now.date) {
                Some(i) => self.history.remove(i),
                None => Day::new(now),
            };
            self.aside = None;
            self.behind_since = None;
            if set {
                self.today.merge(&ahead);
            } else {
                self.aside = Some(ahead);
            }
            return true;
        }
        if self.clock_went_back(now) {
            return false;
        }
        if !self.today.date.is_empty() {
            self.history.push(std::mem::take(&mut self.today));
        }
        // Only the days of the last week, for the chart
        let keep = HISTORY_DAYS - 1;
        if self.history.len() > keep {
            self.history.drain(..self.history.len() - keep);
        }
        self.behind_since = None;
        self.today = match self.aside.take() {
            Some(aside) if aside.date == now.date => aside,
            aside => {
                self.aside = aside.filter(|aside| aside.date > now.date);
                Day::new(now)
            }
        };
        true
    }

    /// The clock is behind, and it is a day later than the first date seen
    /// so (see roll)
    fn moved_on(&self, now: &Now) -> bool {
        self.behind_since
            .as_ref()
            .is_some_and(|behind| behind.counted == self.today.date && behind.since < now.date)
    }

    /// The date is one day before the day being counted: the time zone (or
    /// the clock) moved back over midnight. That day goes on, so that
    /// changing the time zone does not start a new day with nothing used.
    fn clock_went_back(&self, now: &Now) -> bool {
        match (day_number(&self.today.date), day_number(&now.date)) {
            (Some(counted), Some(today)) => counted - today == 1,
            _ => false,
        }
    }

    /// The date is further back than that, or one day back to a day the
    /// week counted already (a date a day ahead at start): its day number
    /// (see roll)
    fn behind(&self, now: &Now) -> Option<i64> {
        let (counted, today) = (day_number(&self.today.date)?, day_number(&now.date)?);
        let known = || self.history.iter().any(|day| day.date == now.date);
        (today < counted - 1 || (today == counted - 1 && known())).then_some(today)
    }

    /// Seconds used today (0 when the file is from a day before). With a
    /// date before the day being counted, the most it can be (see roll).
    pub fn used_today(&self, now: &Now) -> u64 {
        if self.today.date == now.date {
            return self.today.seconds;
        }
        if self.behind(now).is_some() {
            let known = self.history.iter().find(|day| day.date == now.date);
            let known = known.map_or(0, |day| day.seconds);
            return if self.moved_on(now) {
                known
            } else {
                self.today.seconds + known
            };
        }
        if self.clock_went_back(now) {
            return self.today.seconds;
        }
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn damaged_files() {
        // Cut, wrong types, numbers past any day: read as nothing or as
        // counts that add without overflow
        for text in [
            "",
            "{",
            "null",
            "[1]",
            "\"x\"",
            "{\"today\": 5}",
            "{\"history\": {}}",
        ] {
            assert_eq!(Usage::from_json(text), Usage::default(), "{text}");
        }
        let huge = format!(
            "{{\"today\": {{\"date\": \"2026-11-20\", \"seconds\": {max}, \"over\": {max}, \
             \"apps\": {{\"org.a.App\": {max}, \"../x\": 5, \"org.b.App\": -3}}, \
             \"hours\": [1, 2]}}, \"history\": [{{\"date\": \"2026-11-21\", \"seconds\": {max}}}, 7]}}",
            max = u64::MAX
        );
        let usage = Usage::from_json(&huge);
        assert_eq!(usage.today.seconds, u64::from(u32::MAX));
        assert_eq!(usage.today.apps.keys().collect::<Vec<_>>(), ["org.a.App"]);
        assert!(usage.today.hours.is_empty());
        assert_eq!(usage.history.len(), 2);
        // The day counted ahead of a clock set back, added to today's
        let now = Now::parse("2026-11-21 10 00 6 1763715600").unwrap();
        let mut today = usage.clone();
        today.today.date = "2026-11-22".into();
        assert!(today.used_today(&now) >= u64::from(u32::MAX));
        let mut day = usage.today.clone();
        day.add(25, u64::from(u32::MAX));
        assert_eq!(day.seconds, 2 * u64::from(u32::MAX));
    }

    #[test]
    fn application_times_are_kept() {
        let mut usage = Usage::default();
        usage.today.date = "2026-11-20".into();
        usage.today.seconds = 600;
        usage.today.apps.insert("org.mozilla.firefox".into(), 600);
        let again = Usage::from_json(&usage.to_json());
        assert_eq!(again, usage);
        // By hour, from the first time counted with them
        usage.today.add(16, 30);
        assert_eq!((usage.today.seconds, usage.today.hours[16]), (630, 30));
        assert_eq!(Usage::from_json(&usage.to_json()), usage);
        // The time over the limit, kept when there is some
        usage.today.over = 30;
        assert_eq!(Usage::from_json(&usage.to_json()), usage);
        // A file from before application times
        let old = Usage::from_json(
            r#"{"today":{"date":"2026-11-20","weekday":5,"seconds":60},"history":[]}"#,
        );
        assert!(old.today.apps.is_empty());
    }

    #[test]
    fn time_zone_moved_back() {
        let day = |date: &str| Now {
            date: date.into(),
            minute: 0,
            weekday: 6,
            unix: 0,
        };
        let set = || true;
        let mut usage = Usage::default();
        usage.roll(&day("2026-11-15"), set);
        usage.roll(&day("2026-11-21"), set);
        usage.today.seconds = 3600;
        // Back over midnight (another time zone): the same day goes on
        assert!(!usage.roll(&day("2026-11-20"), set));
        assert_eq!(usage.used_today(&day("2026-11-20")), 3600);
        // The next day starts as usual
        assert!(usage.roll(&day("2026-11-22"), set));
        assert_eq!(usage.used_today(&day("2026-11-22")), 0);
    }

    /// A clock that is wrong at start, then set right by network time,
    /// never gives a day's time back
    #[test]
    fn clock_wrong_at_start() {
        let day = |date: &str| Now {
            date: date.into(),
            minute: 0,
            weekday: 3,
            unix: 0,
        };
        let never = || -> bool { panic!("asked whether the clock is set") };
        let mut usage = Usage::default();
        for date in ["2026-12-01", "2026-12-02"] {
            usage.roll(&day(date), never);
            usage.today.seconds = 7200;
        }
        // Behind (a flat battery: the date the system was built, at each
        // start): the day being counted goes on, whatever network time says
        // later
        for _ in 0..3 {
            assert!(!usage.roll(&day("2026-10-15"), || false));
            assert_eq!(usage.used_today(&day("2026-10-15")), 7200);
        }
        usage.today.add(10, 60);
        assert!(!usage.roll(&day("2026-12-02"), never));
        assert_eq!(usage.used_today(&day("2026-12-02")), 7260);
        // Ahead (a date changed in the firmware): a new day, but once network
        // time sets the clock back, that day's time is added to the real one
        assert!(usage.roll(&day("2027-03-10"), never));
        usage.today.add(10, 300);
        usage.today.apps.insert("org.example.Game".into(), 300);
        assert_eq!(usage.used_today(&day("2026-12-02")), 7200 + 60 + 300);
        assert!(!usage.roll(&day("2026-12-02"), || false));
        assert!(usage.roll(&day("2026-12-02"), || true));
        assert_eq!(usage.today.date, "2026-12-02");
        assert_eq!(usage.today.seconds, 7200 + 60 + 300);
        assert_eq!(usage.today.hours[10], 360);
        assert_eq!(usage.today.apps["org.example.Game"], 300);
        assert_eq!(
            usage
                .history
                .iter()
                .filter(|d| d.date == "2026-12-02")
                .count(),
            0
        );
        assert_eq!(
            usage.history.last().map(|d| d.date.as_str()),
            Some("2026-12-01")
        );
        // Ahead, past midnight, then set right on a day the week does not
        // have: the time counted ahead is that day's, and the days ahead go
        usage.roll(&day("2027-03-10"), never);
        usage.today.seconds = 100;
        usage.roll(&day("2027-03-11"), never);
        usage.today.seconds = 200;
        assert!(usage.roll(&day("2026-12-03"), || true));
        assert_eq!(
            (usage.today.date.as_str(), usage.today.seconds),
            ("2026-12-03", 200)
        );
        assert_eq!(usage.today.weekday, 3);
        assert!(usage.history.iter().all(|d| d.date.as_str() < "2026-12-03"));
        // Kept for the check-up: when it was found, and the time counted
        // under the later dates, the dropped day's included
        let found = Some(Ahead {
            found: "2026-12-03".into(),
            seconds: 300,
        });
        assert_eq!(usage.ahead, found);
        assert_eq!(Usage::from_json(&usage.to_json()).ahead, found);
    }

    /// The clock ahead once, then put right on a computer kept offline:
    /// today still holds that day's time, then each day counts again
    #[test]
    fn clock_put_right_offline() {
        let day = |date: &str| Now {
            date: date.into(),
            minute: 0,
            weekday: 3,
            unix: 0,
        };
        let no = || false;
        let mut usage = Usage::default();
        for date in ["2026-12-22", "2027-12-22", "2027-12-23"] {
            usage.roll(&day(date), no);
            usage.today.seconds = 3600;
        }
        let first = day("2026-12-23");
        assert!(!usage.roll(&first, no));
        assert_eq!(usage.used_today(&first), 3600);
        // (kept over a restart)
        let mut usage = Usage::from_json(&usage.to_json());
        assert!(!usage.roll(&first, no));
        usage.today.seconds += 30;
        let next = day("2026-12-24");
        assert_eq!(usage.used_today(&next), 0);
        assert!(usage.roll(&next, no));
        assert_eq!(
            (usage.today.date.as_str(), usage.today.seconds),
            ("2026-12-24", 0)
        );
        // The days ahead are no longer in the week, and the check-up says so
        let dates: Vec<&str> = usage.history.iter().map(|d| d.date.as_str()).collect();
        assert_eq!(dates, ["2026-12-22"]);
        assert_eq!(usage.ahead.as_ref().map(|a| a.seconds), Some(7230));
        assert!(usage.roll(&day("2026-12-25"), no));
        assert_eq!(usage.behind_since, None);
    }

    /// The date moved back in the firmware, then a day later: a new day, but
    /// the real day's time is there again when its date comes back
    #[test]
    fn clock_moved_back_to_start_a_new_day() {
        let day = |date: &str| Now {
            date: date.into(),
            minute: 0,
            weekday: 3,
            unix: 0,
        };
        let no = || false;
        let mut usage = Usage::default();
        usage.roll(&day("2026-12-23"), no);
        usage.today.seconds = 7200;
        assert!(!usage.roll(&day("2026-12-10"), no));
        assert!(usage.roll(&day("2026-12-11"), no));
        usage.today.seconds = 600;
        let mut usage = Usage::from_json(&usage.to_json());
        assert!(usage.roll(&day("2026-12-23"), no));
        assert_eq!(usage.used_today(&day("2026-12-23")), 7200);
        assert_eq!(usage.aside, None);
        // Or it goes, once its date is past
        usage.roll(&day("2026-12-10"), no);
        usage.roll(&day("2026-12-11"), no);
        assert!(usage.aside.is_some());
        usage.roll(&day("2026-12-24"), no);
        assert_eq!((usage.today.seconds, usage.aside.as_ref()), (0, None));
    }

    #[test]
    fn days_and_their_files() {
        let day = |date: &str| Now {
            date: date.into(),
            minute: 0,
            weekday: 4,
            unix: 0,
        };
        // Time over the limit adds up too, and is written only when there is some
        let mut first = Day {
            over: 10,
            ..Default::default()
        };
        first.merge(&Day {
            over: 5,
            ..Default::default()
        });
        assert_eq!(first.over, 15);
        assert!(Day::default().to_value().get("over").is_none());
        // A new day knows its weekday. A long history keeps the last week
        let mut usage = Usage::from_json(&format!(
            r#"{{"today": {{"date": "2026-12-30"}}, "history": [{}]}}"#,
            vec![r#"{"date": "2026-12-01"}"#; 20].join(",")
        ));
        assert!(usage.roll(&day("2026-12-31"), || panic!("asked")));
        assert_eq!(usage.today.weekday, 4);
        assert_eq!(usage.history.len(), HISTORY_DAYS - 1);
        assert_eq!(usage.history.last().unwrap().date, "2026-12-30");
        // A day the history has, after the one being counted: a day ahead
        // like any other
        let mut usage = Usage::default();
        usage.today.date = "2026-12-01".into();
        usage.history.push(Day {
            date: "2026-12-02".into(),
            ..Default::default()
        });
        assert!(usage.roll(&day("2026-12-02"), || panic!("asked")));
    }

    /// The date in the firmware set to the next day: the day's own time
    /// still counts, and is the real day's once network time sets the clock
    #[test]
    fn clock_a_day_ahead_at_start() {
        let day = |date: &str| Now {
            date: date.into(),
            minute: 0,
            weekday: 6,
            unix: 0,
        };
        let never = || -> bool { panic!("asked whether the clock is set") };
        let mut usage = Usage::default();
        usage.roll(&day("2026-12-04"), never);
        usage.today.seconds = 3000;
        usage.roll(&day("2026-12-05"), never);
        usage.today.seconds = 7200;
        assert!(usage.roll(&day("2026-12-06"), never));
        usage.today.add(23, 15);
        assert_eq!(usage.used_today(&day("2026-12-05")), 7215);
        assert!(!usage.roll(&day("2026-12-05"), || false));
        assert_eq!(usage.used_today(&day("2026-12-05")), 7215);
        assert!(usage.roll(&day("2026-12-05"), || true));
        assert_eq!(
            (usage.today.date.as_str(), usage.today.seconds),
            ("2026-12-05", 7215)
        );
        let dates: Vec<&str> = usage.history.iter().map(|d| d.date.as_str()).collect();
        assert_eq!(dates, ["2026-12-04"]);
        assert_eq!(usage.ahead.as_ref().map(|a| a.seconds), Some(15));
        // The real next day starts at zero
        assert!(usage.roll(&day("2026-12-06"), never));
        assert_eq!(usage.used_today(&day("2026-12-06")), 0);
    }
}
