// Parental controls: the rules of a child account and the time it used,
// shared by the service that applies them (parental_daemon.rs, as root) and
// the app that shows and changes them (parental.rs). Both are JSON files,
// written by root only. An account without a rules file has no limits.

use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

// What the rules allow now, and the more time a parent gives, are in
// parental_verdict.rs; the same names here, for the programs that read the
// rules
pub use crate::parental_verdict::{Block, Grant, Verdict, load_extra, verdict};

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
/// {"limit": {"enabled": true, "days": [120, 120, 180, 120, 120, 180, 180],
///            "warn_only": false},
///  "bedtime": {"enabled": true, "start": 1230, "start_weekend": 1290,
///              "end": 420},
///  "web_filter": true,
///  "apps": {"enabled": false, "allowed": ["org.mozilla.firefox"]},
///  "sites": {"blocked": ["roblox.com"], "exceptions": ["vikidia.org"],
///            "allowed": ["lumni.fr"], "social": true, "only_allowed": false}}
/// A file with "weekdays" and "weekend" minutes and one start is still read
/// (apps: see parental_apps.rs; sites: see parental_sites.rs)
#[derive(Clone, Debug, PartialEq)]
pub struct Rules {
    pub limit_enabled: bool,
    /// Minutes a day, Monday first
    pub limits: [u32; 7],
    /// Once the screen time is used up, the session stays open and the child
    /// is only told; the time over the limit is counted apart (Day::over).
    /// Bedtime closes the session all the same.
    pub warn_only: bool,
    pub bedtime_enabled: bool,
    /// Minutes after midnight: when the bedtime hours start on school
    /// nights (Sunday to Thursday evenings), on Friday and Saturday
    /// evenings (no school the next day), and when they end each morning. A
    /// start after the end (20:30, 07:00) is that evening's; before it
    /// (00:30), the next day's. A start at the end: no bedtime that night.
    pub bedtime_start: u32,
    pub bedtime_start_weekend: u32,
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
    /// Once the screen time is used up, the session stays open with only
    /// the applications and the sites for school, to finish homework
    /// (bedtime closes it all the same); off: it closes
    pub school_enabled: bool,
    /// Launcher ids; only those the child may use at all count (see
    /// school_apps_kept)
    pub school_apps: BTreeSet<String>,
    pub school_sites: BTreeSet<String>,
}

/// What happens once the screen time is used up
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LimitEnd {
    /// The session closes (a parent can give more time)
    Close,
    /// Only the applications and the sites for school stay (school_enabled)
    School,
    /// The session stays open, the child is told (warn_only)
    Warn,
}

/// The applications for school at first: an office suite and two apps for
/// children (parental_kids.rs), those installed
pub const SCHOOL_APPS: &[&str] = &[
    "org.libreoffice.LibreOffice",
    "org.kde.gcompris",
    "edu.mit.Scratch",
];

impl Default for Rules {
    /// The limits a new child account gets, and those of a rules file that
    /// cannot be read; see Rules::new_child for the applications
    fn default() -> Self {
        Rules {
            limit_enabled: true,
            limits: [120, 120, 120, 120, 120, 180, 180],
            warn_only: false,
            bedtime_enabled: true,
            bedtime_start: 20 * 60 + 30,
            bedtime_start_weekend: 21 * 60 + 30,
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
            school_enabled: false,
            school_apps: SCHOOL_APPS.iter().map(|id| (*id).to_owned()).collect(),
            school_sites: BTreeSet::new(),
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
        // Rules written before the days: Monday to Friday, then the weekend
        let weekdays = minutes(&value["limit"]["weekdays"], 24 * 60, default.limits[0]);
        let weekend = minutes(&value["limit"]["weekend"], 24 * 60, default.limits[5]);
        let mut limits = [
            weekdays, weekdays, weekdays, weekdays, weekdays, weekend, weekend,
        ];
        if let Some(days) = value["limit"]["days"]
            .as_array()
            .filter(|days| days.len() == 7)
        {
            for (limit, day) in limits.iter_mut().zip(days) {
                *limit = minutes(day, 24 * 60, *limit);
            }
        }
        let start = minutes(
            &value["bedtime"]["start"],
            24 * 60 - 1,
            default.bedtime_start,
        );
        Some(Rules {
            limit_enabled: value["limit"]["enabled"].as_bool().unwrap_or(false),
            limits,
            warn_only: value["limit"]["warn_only"].as_bool().unwrap_or(false),
            bedtime_enabled: value["bedtime"]["enabled"].as_bool().unwrap_or(false),
            bedtime_start: start,
            bedtime_start_weekend: minutes(&value["bedtime"]["start_weekend"], 24 * 60 - 1, start),
            bedtime_end: minutes(&value["bedtime"]["end"], 24 * 60 - 1, default.bedtime_end),
            web_filter: value["web_filter"].as_bool().unwrap_or(false),
            apps_enabled: value["apps"]["enabled"].as_bool().unwrap_or(false),
            allowed_apps: app_ids(&value["apps"]["allowed"]).unwrap_or_default(),
            blocked_sites: sites(&value["sites"]["blocked"]),
            exception_sites: sites(&value["sites"]["exceptions"]),
            allowed_sites: sites(&value["sites"]["allowed"]),
            block_social: value["sites"]["social"].as_bool().unwrap_or(false),
            only_allowed: value["sites"]["only_allowed"].as_bool().unwrap_or(false),
            family_folder: value["family_folder"].as_bool().unwrap_or(true),
            school_enabled: value["school"]["enabled"].as_bool().unwrap_or(false),
            school_apps: app_ids(&value["school"]["apps"]).unwrap_or(default.school_apps),
            school_sites: sites(&value["school"]["sites"]),
        })
    }

    pub fn to_json(&self) -> String {
        json!({
            // (weekdays and weekend for an older version: Monday's and
            // Saturday's)
            "limit": {
                "enabled": self.limit_enabled,
                "days": self.limits,
                "weekdays": self.limits[0],
                "weekend": self.limits[5],
                "warn_only": self.warn_only,
            },
            "bedtime": {
                "enabled": self.bedtime_enabled,
                "start": self.bedtime_start,
                "start_weekend": self.bedtime_start_weekend,
                "end": self.bedtime_end,
            },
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
            "school": {
                "enabled": self.school_enabled,
                "apps": self.school_apps,
                "sites": self.school_sites,
            },
        })
        .to_string()
    }

    /// What happens once the screen time is used up
    pub fn limit_end(&self) -> LimitEnd {
        if self.warn_only {
            LimitEnd::Warn
        } else if self.school_enabled {
            LimitEnd::School
        } else {
            LimitEnd::Close
        }
    }

    /// The same, chosen by a parent
    pub fn set_limit_end(&mut self, end: LimitEnd) {
        self.warn_only = end == LimitEnd::Warn;
        self.school_enabled = end == LimitEnd::School;
    }

    /// The applications for school that stay once the screen time is used
    /// up: those picked that the child may use at all
    pub fn school_apps_kept(&self) -> BTreeSet<String> {
        self.school_apps
            .iter()
            .filter(|id| !self.apps_enabled || self.allowed_apps.contains(*id))
            .cloned()
            .collect()
    }

    /// The rules that apply while only the applications for school stay
    /// open: those applications, and only the sites for school
    pub fn for_school(&self) -> Rules {
        Rules {
            apps_enabled: true,
            allowed_apps: self.school_apps_kept(),
            only_allowed: true,
            allowed_sites: self.school_sites.clone(),
            ..self.clone()
        }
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
        self.limit_enabled
            .then(|| self.limits[(weekday.clamp(1, 7) - 1) as usize])
    }

    /// When the bedtime hours start on the evening of a day (1 = Monday ...
    /// 7 = Sunday): later on Friday and Saturday
    pub fn bedtime_start_on(&self, weekday: u32) -> u32 {
        if matches!(weekday, 5 | 6) {
            self.bedtime_start_weekend
        } else {
            self.bedtime_start
        }
    }

    /// The start of the bedtime hours on the evening of a day, if that night
    /// has some
    pub fn bedtime_tonight(&self, weekday: u32) -> Option<u32> {
        let start = self.bedtime_start_on(weekday);
        (self.bedtime_enabled && start != self.bedtime_end).then_some(start)
    }

    /// Whether some night of the week has bedtime hours
    pub fn has_bedtime(&self) -> bool {
        self.bedtime_tonight(1).is_some() || self.bedtime_tonight(5).is_some()
    }

    /// True when `minute` (after midnight) of a day is in the bedtime hours:
    /// those of the night before, until the end, or those of the day's
    /// evening
    pub fn is_bedtime(&self, weekday: u32, minute: u32) -> bool {
        if !self.bedtime_enabled {
            return false;
        }
        let end = self.bedtime_end;
        let before = self.bedtime_start_on(add_days(weekday, -1));
        let tonight = self.bedtime_start_on(weekday);
        // A start before the end (00:30) is in the morning after its evening
        let morning = if before > end {
            minute < end
        } else {
            (before..end).contains(&minute)
        };
        morning || (tonight > end && minute >= tonight)
    }
}

/// The day of the week `days` days after `weekday` (1 = Monday ... 7 =
/// Sunday)
pub fn add_days(weekday: u32, days: i64) -> u32 {
    (i64::from(weekday) - 1 + days).rem_euclid(7) as u32 + 1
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
/// A list of launcher ids (None: not a list)
fn app_ids(value: &Value) -> Option<BTreeSet<String>> {
    value.as_array().map(|ids| {
        ids.iter()
            .filter_map(|id| id.as_str())
            .map(str::to_owned)
            .collect()
    })
}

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

/// How often the service counts the time used and writes it
pub const TICK_SECONDS: u64 = 15;

/// Seconds a child used today, up to now: the time since the service last
/// wrote them is added (at most a tick: nothing counts while the child is
/// away), so that the warnings, the panel and More time find the same end
/// whenever they ask
pub fn used_now(user: &str, now: &Now) -> u64 {
    let usage = Usage::load(user);
    let written = std::fs::metadata(usage_path(user))
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok());
    match written {
        Some(written) if usage.today.date == now.date => {
            usage.today.seconds + uncounted(written.as_secs() as i64, now)
        }
        _ => usage.used_today(now),
    }
}

/// The seconds since the time used was written, at most a tick
fn uncounted(written: i64, now: &Now) -> u64 {
    (now.unix - written).clamp(0, TICK_SECONDS as i64) as u64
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

    /// The minute (after midnight) at which `seconds` from now falls,
    /// counted from the second: the same minute whenever it is asked, and
    /// never one the session closes before
    pub fn minute_in(&self, seconds: u64) -> u32 {
        let into_minute = self.unix.rem_euclid(60) as u64;
        ((u64::from(self.minute) + (into_minute + seconds) / 60) % (24 * 60)) as u32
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
    /// Of that time, what went over the limit with "Only warn"
    /// (Rules::warn_only)
    pub over: u64,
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
            over: v["over"].as_u64().unwrap_or(0),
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

/// "20:30"
pub fn clock(minute: u32) -> String {
    format!("{:02}:{:02}", minute / 60, minute % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_end_is_the_same_minute_whenever_asked() {
        // 21:04:05 with 20 min 25 s left, then 21:04:58 with 19 min 32 s:
        // both end at 21:24:30
        let early = Now::parse("2025-12-03 21 04 3 1764792245").unwrap();
        let late = Now::parse("2025-12-03 21 04 3 1764792298").unwrap();
        assert_eq!(early.minute_in(1225), 21 * 60 + 24);
        assert_eq!(late.minute_in(1172), 21 * 60 + 24);
        // Past midnight
        assert_eq!(late.minute_in(3 * 3600), 4);
        // The time since the service counted, at most a tick
        assert_eq!(uncounted(1764792240, &early), 5);
        assert_eq!(uncounted(1764792240, &late), TICK_SECONDS);
        assert_eq!(uncounted(1764792300, &late), 0);
    }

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
    fn for_school() {
        let mut rules = Rules::default();
        rules.school_sites.insert("vikidia.org".to_owned());
        // Every application allowed: the applications for school picked
        let school = rules.for_school();
        assert!(school.apps_enabled && school.only_allowed);
        assert_eq!(school.allowed_apps, rules.school_apps);
        assert_eq!(school.allowed_sites, rules.school_sites);
        // Only some allowed: those of them
        rules.apps_enabled = true;
        rules.allowed_apps = ["org.kde.gcompris", "org.mozilla.firefox"]
            .map(str::to_owned)
            .into();
        assert_eq!(
            rules.school_apps_kept(),
            ["org.kde.gcompris".to_owned()].into()
        );
        assert_eq!(rules.for_school().allowed_apps, rules.school_apps_kept());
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
        let mut rules = Rules::default();
        rules.limits[2] = 180;
        rules.bedtime_start_weekend = 30;
        assert_eq!(Rules::from_json(&rules.to_json()), Some(rules.clone()));
        // Rules from before the days: two limits and one start
        let old = Rules::from_json(
            r#"{"limit":{"enabled":true,"weekdays":90,"weekend":150},"bedtime":{"enabled":true,"start":1230,"end":420}}"#,
        )
        .expect("rules");
        assert_eq!(old.limits, [90, 90, 90, 90, 90, 150, 150]);
        assert_eq!(old.bedtime_start_weekend, 1230);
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
        // The applications and sites for school; rules from before: off,
        // with the first applications
        let mut school = Rules {
            school_enabled: true,
            ..Rules::default()
        };
        school.school_apps.remove("edu.mit.Scratch");
        school.school_sites.insert("vikidia.org".to_owned());
        assert_eq!(Rules::from_json(&school.to_json()), Some(school.clone()));
        let old = Rules::from_json("{}").unwrap();
        assert!(!old.school_enabled && old.school_sites.is_empty());
        // Only a warning once the time is up; rules from before: closed
        let mut warn = school.clone();
        warn.set_limit_end(LimitEnd::Warn);
        assert!(warn.warn_only && !warn.school_enabled);
        assert_eq!(Rules::from_json(&warn.to_json()), Some(warn.clone()));
        assert_eq!(warn.limit_end(), LimitEnd::Warn);
        assert_eq!(old.limit_end(), LimitEnd::Close);
        assert_eq!(school.limit_end(), LimitEnd::School);
        assert_eq!(old.school_apps, Rules::default().school_apps);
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
