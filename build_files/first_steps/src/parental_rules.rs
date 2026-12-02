// Parental controls: the rules of a child account and the time it used,
// shared by the service that applies them (parental_daemon.rs, as root) and
// the app that shows and changes them (parental.rs). Both are JSON files,
// written by root only. An account without a rules file has no limits.

use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

/// The rules, `<user>.json`, set by a parent in the app (through
/// sterenn-parental-helper) and readable by everyone
pub const CONFIG_DIR: &str = "/etc/sterenn/parental-controls";
/// What the service keeps: `<user>.json` (the time used today, written
/// every few seconds, and the six days before; not readable by the other
/// children), `<user>.history/<YYYY-MM>.json` (the days of a month,
/// parental_days.rs), `<user>.extra` (more time granted by a parent, one
/// "<unix time> <minutes>" line per grant) and `<user>.refused` (the sites
/// refused lately with "Only allowed sites", readable by the parents only)
pub const STATE_DIR: &str = "/var/lib/sterenn/parental-controls";
/// Days kept in the time used file, today included (the days before are
/// in the history, parental_days.rs)
pub const HISTORY_DAYS: usize = 7;

/// The rules of an account. Their file:
/// {"limit": {"enabled": true, "weekdays": 120, "weekend": 180},
///  "bedtime": {"enabled": true, "start": 1230, "end": 420},
///  "web_filter": true,
///  "apps": {"enabled": false, "allowed": ["org.mozilla.firefox"]},
///  "sites": {"blocked": ["roblox.com"], "exceptions": ["vikidia.org"],
///            "allowed": ["lumni.fr"], "social": true, "only_allowed": false}}
/// (apps: see parental_apps.rs; sites: see parental_sites.rs)
#[derive(Clone, Debug, PartialEq)]
pub struct Rules {
    pub limit_enabled: bool,
    /// Minutes a day, Monday to Friday
    pub weekdays: u32,
    /// Minutes a day, Saturday and Sunday
    pub weekend: u32,
    pub bedtime_enabled: bool,
    /// Minutes after midnight
    pub bedtime_start: u32,
    pub bedtime_end: u32,
    pub web_filter: bool,
    /// Only the applications allowed by a parent can be used
    pub apps_enabled: bool,
    /// Launcher ids (see parental_apps.rs)
    pub allowed_apps: BTreeSet<String>,
    /// Sites (see parental_sites::site): blocked; exceptions to the family
    /// filter (they open even if it blocks them); allowed, the only ones
    /// with only_allowed. Two lists, so that "Only allowed sites" never
    /// turns a filter exception into an allowed site, nor the other way
    /// (google.com allowed would lose its safe search)
    pub blocked_sites: BTreeSet<String>,
    pub exception_sites: BTreeSet<String>,
    pub allowed_sites: BTreeSet<String>,
    /// The social networks blocked (parental_sites::SOCIAL)
    pub block_social: bool,
    /// Only the allowed sites can be reached
    pub only_allowed: bool,
    /// May add and change files in the Family folder (family_folder.rs);
    /// off: only open them
    pub family_folder: bool,
}

impl Default for Rules {
    /// The limits a new child account gets, and those of a rules file that
    /// cannot be read; see Rules::new_child for the applications
    fn default() -> Self {
        Rules {
            limit_enabled: true,
            weekdays: 120,
            weekend: 180,
            bedtime_enabled: true,
            bedtime_start: 20 * 60 + 30,
            bedtime_end: 7 * 60,
            web_filter: true,
            apps_enabled: false,
            allowed_apps: BTreeSet::new(),
            blocked_sites: BTreeSet::new(),
            exception_sites: BTreeSet::new(),
            allowed_sites: BTreeSet::new(),
            block_social: false,
            only_allowed: false,
            family_folder: true,
        }
    }
}

impl Rules {
    /// What a new child account gets: the default limits, and only the
    /// usual applications (see App::ticked_first). Without them (the list
    /// of applications could not be read), every application, as before a
    /// parent turns the option on.
    pub fn new_child(usual_apps: BTreeSet<String>) -> Self {
        Rules {
            apps_enabled: !usual_apps.is_empty(),
            allowed_apps: usual_apps,
            ..Rules::default()
        }
    }

    /// No limits at all: an account without a rules file
    pub fn none() -> Self {
        Rules {
            limit_enabled: false,
            bedtime_enabled: false,
            web_filter: false,
            ..Rules::default()
        }
    }

    pub fn from_json(text: &str) -> Option<Rules> {
        let value: Value = serde_json::from_str(text).ok()?;
        let default = Rules::default();
        let minutes = |v: &Value, max: u32, fallback: u32| {
            v.as_u64()
                .map_or(fallback, |m| u32::try_from(m).unwrap_or(max).min(max))
        };
        Some(Rules {
            limit_enabled: value["limit"]["enabled"].as_bool().unwrap_or(false),
            weekdays: minutes(&value["limit"]["weekdays"], 24 * 60, default.weekdays),
            weekend: minutes(&value["limit"]["weekend"], 24 * 60, default.weekend),
            bedtime_enabled: value["bedtime"]["enabled"].as_bool().unwrap_or(false),
            bedtime_start: minutes(
                &value["bedtime"]["start"],
                24 * 60 - 1,
                default.bedtime_start,
            ),
            bedtime_end: minutes(&value["bedtime"]["end"], 24 * 60 - 1, default.bedtime_end),
            web_filter: value["web_filter"].as_bool().unwrap_or(false),
            apps_enabled: value["apps"]["enabled"].as_bool().unwrap_or(false),
            allowed_apps: value["apps"]["allowed"]
                .as_array()
                .map(|ids| {
                    ids.iter()
                        .filter_map(|id| id.as_str())
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default(),
            blocked_sites: sites(&value["sites"]["blocked"]),
            exception_sites: sites(&value["sites"]["exceptions"]),
            allowed_sites: sites(&value["sites"]["allowed"]),
            block_social: value["sites"]["social"].as_bool().unwrap_or(false),
            only_allowed: value["sites"]["only_allowed"].as_bool().unwrap_or(false),
            family_folder: value["family_folder"].as_bool().unwrap_or(true),
        })
    }

    pub fn to_json(&self) -> String {
        json!({
            "limit": {"enabled": self.limit_enabled, "weekdays": self.weekdays, "weekend": self.weekend},
            "bedtime": {"enabled": self.bedtime_enabled, "start": self.bedtime_start, "end": self.bedtime_end},
            "web_filter": self.web_filter,
            "apps": {"enabled": self.apps_enabled, "allowed": self.allowed_apps},
            "sites": {
                "blocked": self.blocked_sites,
                "exceptions": self.exception_sites,
                "allowed": self.allowed_sites,
                "social": self.block_social,
                "only_allowed": self.only_allowed,
            },
            "family_folder": self.family_folder,
        })
        .to_string()
    }

    /// Whether the account's DNS goes through a filter of its own
    /// (parental_sites.rs)
    pub fn filters_web(&self) -> bool {
        self.web_filter || self.only_allowed || self.block_social || !self.blocked_sites.is_empty()
    }

    /// The rules of an account, if it has any
    pub fn load(user: &str) -> Option<Rules> {
        if !valid_user(user) {
            return None;
        }
        let text = std::fs::read_to_string(config_path(user)).ok()?;
        // A rules file that cannot be read (only root writes it, checked)
        // gets the default rules rather than none: a damaged file must not
        // lift every limit
        Some(Rules::from_json(&text).unwrap_or_else(|| {
            eprintln!("A rules file was not understood: default rules applied");
            Rules::default()
        }))
    }

    /// Minutes allowed on a day (1 = Monday ... 7 = Sunday)
    pub fn daily_limit(&self, weekday: u32) -> Option<u32> {
        self.limit_enabled.then_some(if weekday >= 6 {
            self.weekend
        } else {
            self.weekdays
        })
    }

    /// True when `minute` (after midnight) is in the bedtime hours
    pub fn is_bedtime(&self, minute: u32) -> bool {
        if !self.bedtime_enabled || self.bedtime_start == self.bedtime_end {
            return false;
        }
        if self.bedtime_start < self.bedtime_end {
            (self.bedtime_start..self.bedtime_end).contains(&minute)
        } else {
            minute >= self.bedtime_start || minute < self.bedtime_end
        }
    }
}

/// Account names this feature accepts (what useradd makes by default)
pub fn valid_user(user: &str) -> bool {
    let mut chars = user.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_lowercase() || c == '_')
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
        && user.len() <= 32
}

/// A list of sites: only names as parental_sites::site writes them (the
/// filter's options are made of them), at most MAX_SITES
fn sites(value: &Value) -> BTreeSet<String> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|name| crate::parental_sites::site(name).as_deref() == Some(*name))
        .take(crate::parental_sites::MAX_SITES)
        .map(str::to_owned)
        .collect()
}

pub fn config_path(user: &str) -> PathBuf {
    PathBuf::from(CONFIG_DIR).join(format!("{user}.json"))
}

pub fn usage_path(user: &str) -> PathBuf {
    PathBuf::from(STATE_DIR).join(format!("{user}.json"))
}

pub fn extra_path(user: &str) -> PathBuf {
    PathBuf::from(STATE_DIR).join(format!("{user}.extra"))
}

/// Erases everything kept about an account: its rules, the time it used
/// and its history, the more time it was given and the sites refused to it.
/// The account itself is not touched. As root.
pub fn forget(user: &str) -> std::io::Result<()> {
    let gone = |result: std::io::Result<()>| match result {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    };
    for path in [
        config_path(user),
        usage_path(user),
        extra_path(user),
        crate::parental_sites::attempts_path(user),
    ] {
        gone(std::fs::remove_file(&path))?;
    }
    gone(std::fs::remove_dir_all(crate::parental_days::history_dir(
        user,
    )))
}

/// The accounts that have rules
pub fn children() -> Vec<String> {
    let mut users: Vec<String> = std::fs::read_dir(CONFIG_DIR)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let user = name.strip_suffix(".json")?;
            valid_user(user).then(|| user.to_owned())
        })
        .collect();
    users.sort();
    users
}

/// The local time, as the service and the login check see it
#[derive(Clone, Debug, PartialEq)]
pub struct Now {
    /// "2026-11-21"
    pub date: String,
    /// Minutes after midnight
    pub minute: u32,
    /// 1 = Monday ... 7 = Sunday
    pub weekday: u32,
    /// Seconds since 1970
    pub unix: i64,
}

impl Now {
    /// From date(1), which knows the time zone
    pub fn read() -> Option<Now> {
        let output = std::process::Command::new("date")
            .arg("+%F %H %M %u %s")
            .output()
            .ok()?;
        let text = String::from_utf8_lossy(&output.stdout).into_owned();
        Now::parse(&text)
    }

    pub fn parse(text: &str) -> Option<Now> {
        let mut parts = text.split_whitespace();
        let date = parts.next()?.to_owned();
        let hour: u32 = parts.next()?.parse().ok()?;
        let minute: u32 = parts.next()?.parse().ok()?;
        let weekday: u32 = parts.next()?.parse().ok()?;
        let unix: i64 = parts.next()?.parse().ok()?;
        Some(Now {
            date,
            minute: hour * 60 + minute,
            weekday,
            unix,
        })
    }
}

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
    /// The same time by hour (24 of them; none for the days counted before
    /// the hours were)
    pub hours: Vec<u64>,
}

impl Day {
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

    pub(crate) fn from_value(v: &Value) -> Day {
        let hours: Vec<u64> = v["hours"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|seconds| seconds.as_u64().unwrap_or(0).min(3600))
            .collect();
        Day {
            date: v["date"].as_str().unwrap_or_default().to_owned(),
            weekday: v["weekday"].as_u64().unwrap_or(0) as u32,
            seconds: v["seconds"].as_u64().unwrap_or(0),
            apps: v["apps"]
                .as_object()
                .into_iter()
                .flatten()
                .filter_map(|(id, seconds)| Some((clean_app_id(id)?, seconds.as_u64()?)))
                .collect(),
            hours: if hours.len() == 24 { hours } else { Vec::new() },
        }
    }

    pub(crate) fn to_value(&self) -> Value {
        let mut value = json!({"date": self.date, "weekday": self.weekday, "seconds": self.seconds, "apps": self.apps});
        if self.hours.len() == 24 {
            value["hours"] = json!(self.hours);
        }
        value
    }
}

/// In a child's home: the app id of the window in front, written by the
/// session's agent every few seconds, read by the service (as root: no
/// links, a few bytes; see focused_app)
pub const FOCUS: &str = ".local/state/sterenn/parental-focus";
/// A focus file older than this is no longer true (the agent stopped)
pub const FOCUS_FRESH: u64 = 30;

/// A Wayland app id as kept: letters, digits, dots, dashes, underscores, at
/// most 128 of them (anything else from the child's file is ignored)
pub fn clean_app_id(text: &str) -> Option<String> {
    let id = text.trim();
    (!id.is_empty()
        && id.len() <= 128
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_')))
    .then(|| id.to_owned())
}

/// The time an account used: today, and the days before (oldest first)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Usage {
    pub today: Day,
    pub history: Vec<Day>,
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
        }
    }

    pub fn to_json(&self) -> String {
        json!({
            "today": self.today.to_value(),
            "history": self.history.iter().map(Day::to_value).collect::<Vec<_>>(),
        })
        .to_string()
    }

    pub fn load(user: &str) -> Usage {
        std::fs::read_to_string(usage_path(user))
            .map(|text| Usage::from_json(&text))
            .unwrap_or_default()
    }

    /// Starts a new day when the date changed; true when it did
    pub fn roll(&mut self, now: &Now) -> bool {
        if self.today.date == now.date || self.clock_went_back(now) {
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
        self.today = Day {
            date: now.date.clone(),
            weekday: now.weekday,
            ..Default::default()
        };
        true
    }

    /// The date is one day before the day being counted: the time zone (or
    /// the clock) moved back over midnight. That day goes on, so that
    /// changing the time zone does not start a new day with nothing used.
    /// (Further back: a clock that was wrong, the days start again.)
    fn clock_went_back(&self, now: &Now) -> bool {
        match (day_number(&self.today.date), day_number(&now.date)) {
            (Some(counted), Some(today)) => counted - today == 1,
            _ => false,
        }
    }

    /// Seconds used today (0 when the file is from another day)
    pub fn used_today(&self, now: &Now) -> u64 {
        if self.today.date == now.date || self.clock_went_back(now) {
            self.today.seconds
        } else {
            0
        }
    }
}

/// Days since 1970-01-01 of a "2026-11-21" date
pub fn day_number(date: &str) -> Option<i64> {
    let mut parts = date.splitn(3, '-').map(|part| part.parse::<i64>().ok());
    let (y, m, d) = (parts.next()??, parts.next()??, parts.next()??);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    // Howard Hinnant's days_from_civil
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}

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
    std::fs::read_to_string(extra_path(user))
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
    /// Seconds left before the session is closed (None: no end today)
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
    let day_start = now.unix - i64::from(now.minute) * 60;
    let extra_today: u64 = extra
        .iter()
        .filter(|grant| grant.at >= day_start)
        .map(|grant| u64::from(grant.minutes) * 60)
        .sum();
    // "No limit today" (0 minutes) also lifts tonight's bedtime hours, until
    // they end the next morning (or now, when granted during them)
    let until_morning = |at: i64| {
        let minute = minute_at(now, at);
        let after = |from: u32, to: u32| i64::from((to + 24 * 60 - from) % (24 * 60)) * 60;
        if !rules.bedtime_enabled || rules.bedtime_start == rules.bedtime_end {
            at
        } else if rules.is_bedtime(minute) {
            at + after(minute, rules.bedtime_end)
        } else {
            let start = at + after(minute, rules.bedtime_start);
            start + after(rules.bedtime_start, rules.bedtime_end)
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
                    .then_some(grant.at + i64::from(grant.minutes) * 60)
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

    let bedtime_now = rules.is_bedtime(now.minute);
    let in_override = override_until.is_some();
    // Seconds before the bedtime starts (or before the extra time granted
    // during it ends)
    // (the first bedtime moment once the time granted is over)
    let to_bedtime = if !rules.bedtime_enabled || rules.bedtime_start == rules.bedtime_end {
        None
    } else {
        let from = override_until.unwrap_or(now.unix);
        let minute = minute_at(now, from);
        let wait = if rules.is_bedtime(minute) {
            0
        } else {
            u64::from((rules.bedtime_start + 24 * 60 - minute) % (24 * 60)) * 60
        };
        Some((from - now.unix) as u64 + wait)
    };

    let blocked = if bedtime_now && !in_override {
        Some(Block::Bedtime)
    } else if left_today == Some(0) {
        Some(Block::Limit)
    } else {
        None
    };
    let remaining = match (left_today, to_bedtime) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    };
    let back_at = blocked.map(|block| match block {
        Block::Bedtime => rules.bedtime_end,
        // Tomorrow: at midnight, or when tomorrow's bedtime hours end
        Block::Limit if rules.is_bedtime(0) => rules.bedtime_end,
        Block::Limit => 0,
    });
    Verdict {
        blocked,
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
    let delta = (unix - now.unix).div_euclid(60);
    (i64::from(now.minute) + delta).rem_euclid(24 * 60) as u32
}

/// "20:30"
pub fn clock(minute: u32) -> String {
    format!("{:02}:{:02}", minute / 60, minute % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_ids_from_the_child_are_checked() {
        assert_eq!(
            clean_app_id(" org.mozilla.firefox\n").as_deref(),
            Some("org.mozilla.firefox")
        );
        assert_eq!(clean_app_id("steam").as_deref(), Some("steam"));
        assert_eq!(clean_app_id(""), None);
        assert_eq!(clean_app_id("../../etc"), None);
        assert_eq!(clean_app_id("a b"), None);
        assert_eq!(clean_app_id(&"x".repeat(129)), None);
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
        // A file from before application times
        let old = Usage::from_json(
            r#"{"today":{"date":"2026-11-20","weekday":5,"seconds":60},"history":[]}"#,
        );
        assert!(old.today.apps.is_empty());
    }

    fn now(minute: u32, weekday: u32) -> Now {
        Now {
            date: "2026-11-20".into(),
            minute,
            weekday,
            unix: 1_000_000 + i64::from(minute) * 60,
        }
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
        // Granted on Friday at 18:00 (bedtime 20:30 to 07:00)
        let rules = Rules::default();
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
    fn bedtime() {
        let rules = Rules {
            limit_enabled: false,
            ..Rules::default()
        };
        assert!(rules.is_bedtime(21 * 60));
        assert!(rules.is_bedtime(6 * 60));
        assert!(!rules.is_bedtime(12 * 60));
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

    #[test]
    fn time_zone_moved_back() {
        let day = |date: &str| Now {
            date: date.into(),
            minute: 0,
            weekday: 6,
            unix: 0,
        };
        let mut usage = Usage::default();
        usage.roll(&day("2026-11-21"));
        usage.today.seconds = 3600;
        // Back over midnight (another time zone): the same day goes on
        assert!(!usage.roll(&day("2026-11-20")));
        assert_eq!(usage.used_today(&day("2026-11-20")), 3600);
        // The next day starts as usual
        assert!(usage.roll(&day("2026-11-22")));
        assert_eq!(usage.used_today(&day("2026-11-22")), 0);
        // Far back (a clock that was wrong): the days start again
        assert!(usage.roll(&day("2026-11-01")));
        assert_eq!(usage.today.seconds, 0);
    }

    #[test]
    fn new_child() {
        let usual: BTreeSet<String> = ["org.mozilla.firefox".to_owned()].into();
        let rules = Rules::new_child(usual.clone());
        assert!(rules.apps_enabled && rules.allowed_apps == usual);
        assert!(rules.limit_enabled && rules.bedtime_enabled && rules.web_filter);
        assert!(!Rules::new_child(BTreeSet::new()).apps_enabled);
    }

    #[test]
    fn json() {
        let rules = Rules::default();
        assert_eq!(Rules::from_json(&rules.to_json()), Some(rules.clone()));
        let mut apps = rules;
        apps.apps_enabled = true;
        apps.allowed_apps = [
            "org.mozilla.firefox".to_owned(),
            "com.system76.CosmicFiles".to_owned(),
        ]
        .into();
        assert_eq!(Rules::from_json(&apps.to_json()), Some(apps.clone()));
        // The three lists of sites stay apart
        let mut sites = apps;
        sites.blocked_sites = ["roblox.com".to_owned()].into();
        sites.exception_sites = ["vikidia.org".to_owned()].into();
        sites.allowed_sites = ["lumni.fr".to_owned()].into();
        sites.block_social = true;
        assert_eq!(Rules::from_json(&sites.to_json()), Some(sites.clone()));
        // The Family folder: open only, and writable in rules made before it
        let mut family = sites;
        family.family_folder = false;
        assert_eq!(Rules::from_json(&family.to_json()), Some(family));
        assert!(Rules::from_json("{}").is_some_and(|rules| rules.family_folder));
        let mut usage = Usage::default();
        for day in 1..=9 {
            let n = Now {
                date: format!("2026-11-{day:02}"),
                minute: 0,
                weekday: 1,
                unix: 0,
            };
            usage.roll(&n);
            usage.today.seconds = day;
        }
        assert_eq!(usage.history.len(), HISTORY_DAYS - 1);
        assert_eq!(Usage::from_json(&usage.to_json()), usage);
        assert!(valid_user("lea"));
        assert_eq!(day_number("1970-01-01"), Some(0));
        assert_eq!(
            day_number("2026-03-01"),
            day_number("2026-02-28").map(|d| d + 1)
        );
        assert_eq!(
            day_number("2024-03-01"),
            day_number("2024-02-28").map(|d| d + 2)
        );
        assert_eq!(day_number("2026-11-21"), Some(20_778));
        assert_eq!(day_number("nonsense"), None);
        assert!(!valid_user("../etc"));
        assert!(!valid_user("Lea"));
    }
}
