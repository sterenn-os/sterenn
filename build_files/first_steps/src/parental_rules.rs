// Parental controls: the rules of a child account and the time it used,
// shared by the service that applies them (parental_daemon.rs, as root) and
// the app that shows and changes them (parental.rs). Both are JSON files,
// written by root only. An account without a rules file has no limits.

use serde_json::{Map, Value, json};
use std::collections::BTreeSet;
use std::path::PathBuf;

// What the rules allow now, and the more time a parent gives, are in
// parental_verdict.rs. The same names here, for the programs that read the
// rules
pub use crate::parental_verdict::{Block, Grant, Verdict, load_extra, night_of, verdict};
// And the time used, in parental_usage.rs
pub use crate::parental_usage::{Day, Usage, day_number};

/// The rules, `<user>.json`, set by a parent in the app (through
/// sterenn-parental-helper), readable by the parents and by that child. In
/// /var, shared by the versions installed: going back to the previous one
/// keeps them.
pub const CONFIG_DIR: &str = "/var/lib/sterenn/parental-rules";
/// What the service keeps of each child. The parents read all of it, the
/// child only its `.json`, `.extra`, `.blocked` and `.requests`.
/// - `<user>.json`: the time used today, written every few seconds, and the
///   six days before.
/// - `<user>.extra`: the time given by a parent, a line each: "<unix time>
///   <minutes> [bedtime|late] <date>".
/// - `<user>.blocked` and `<user>.requests`: see parental_requests.rs.
/// - `<user>.history/<YYYY-MM>.json`: the days of a month (parental_days.rs).
/// - `<user>.refused`: the sites refused lately with "Only allowed sites".
/// - `<user>.missions`: the explorer's missions done (missions_progress.rs).
/// - `<user>.own-flatpaks`: the apps it installed itself (parental_apps.rs).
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
/// (apps: see parental_apps.rs, sites: see parental_sites.rs)
#[derive(Clone, Debug, PartialEq)]
pub struct Rules {
    pub limit_enabled: bool,
    /// Minutes a day, Monday first
    pub limits: [u32; 7],
    /// Once the screen time is used up, the session stays open and the child
    /// is only told. The time over the limit is counted apart (Day::over).
    /// Bedtime closes the session all the same.
    pub warn_only: bool,
    pub bedtime_enabled: bool,
    /// Minutes after midnight: when the bedtime hours start on school
    /// nights (Sunday to Thursday evenings), on Friday and Saturday
    /// evenings (no school the next day), and when they end each morning. A
    /// start after the end (20:30, 07:00) is that evening's. Before it
    /// (00:30), the next day's. A start at the end: no bedtime that night.
    pub bedtime_start: u32,
    pub bedtime_start_weekend: u32,
    pub bedtime_end: u32,
    pub web_filter: bool,
    /// Only the applications allowed by a parent can be used
    pub apps_enabled: bool,
    /// Launcher ids (see parental_apps.rs)
    pub allowed_apps: BTreeSet<String>,
    /// Sites (see parental_sites::site): blocked. Exceptions to the family
    /// filter (they open even if it blocks them). Allowed, the only ones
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
    /// May add and change files in the Family folder (family_folder.rs).
    /// Off: only open them
    pub family_folder: bool,
    /// May link a phone (Control Center > Your phone, KDE Connect). Off:
    /// KDE Connect does not run in the account
    pub phone: bool,
    /// Takes part in the family board (family_board.rs). Off: no note to or
    /// from the child, and those waiting are kept for later
    pub board: bool,
    /// May save the videos of web pages with Downloads (downloads_video.rs).
    /// Off, as for every child until a parent turns it on: the video tool's
    /// folder is closed to the account
    pub videos: bool,
    /// May download torrents with Downloads (downloads_torrent.rs), never
    /// with "Only allowed sites". Off, as for every child until a parent
    /// turns it on: the root gate does not start the account's torrent
    /// service, and the parental service stops it
    pub torrents: bool,
    /// May use the VPNs of the browsers (parental_browsers.rs), which go
    /// around the web filter. Off, as for every child until a parent turns
    /// it on: with a filter, the browsers have rules in the account
    pub browser_vpns: bool,
    /// Once the screen time is used up, the session stays open with only
    /// the applications and the sites for school, to finish homework
    /// (bedtime closes it all the same). Off: it closes
    pub school_enabled: bool,
    /// Launcher ids, only those the child may use at all count (see
    /// school_apps_kept)
    pub school_apps: BTreeSet<String>,
    pub school_sites: BTreeSet<String>,
    /// True or false values of a newer version, after going back to this
    /// one: written back as they were (sterenn-parental-helper keeps them
    /// too), so that the newer version finds them again
    pub newer: Map<String, Value>,
}

/// The top-level keys of the rules file
const KEYS: &[&str] = &[
    "limit",
    "bedtime",
    "web_filter",
    "apps",
    "sites",
    "family_folder",
    "phone",
    "board",
    "videos",
    "torrents",
    "browser_vpns",
    "school",
];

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
    /// cannot be read. See Rules::new_child_from for the applications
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
            phone: true,
            board: true,
            videos: false,
            torrents: false,
            browser_vpns: false,
            school_enabled: false,
            school_apps: SCHOOL_APPS.iter().map(|id| (*id).to_owned()).collect(),
            school_sites: BTreeSet::new(),
            newer: Map::new(),
        }
    }
}

impl Rules {
    /// The rules "Add a child account" offers before the account is made:
    /// the default limits, and the applications validated by a parent
    pub fn to_start_with() -> Self {
        Rules {
            apps_enabled: true,
            ..Rules::default()
        }
    }

    /// What a new child account gets from the rules a parent set before
    /// making it: those applications allowed, still every application when
    /// there are none
    pub fn new_child_from(start: &Rules, allowed_apps: BTreeSet<String>) -> Self {
        Rules {
            apps_enabled: start.apps_enabled && !allowed_apps.is_empty(),
            allowed_apps,
            ..start.clone()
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
        let value: Value = serde_json::from_str(text).ok().filter(Value::is_object)?;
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
            phone: value["phone"].as_bool().unwrap_or(true),
            board: value["board"].as_bool().unwrap_or(true),
            videos: value["videos"].as_bool().unwrap_or(false),
            torrents: value["torrents"].as_bool().unwrap_or(false),
            // (its switch does not show with "Only allowed sites")
            browser_vpns: value["browser_vpns"].as_bool().unwrap_or(false)
                && value["sites"]["only_allowed"] != true,
            school_enabled: value["school"]["enabled"].as_bool().unwrap_or(false),
            school_apps: app_ids(&value["school"]["apps"]).unwrap_or(default.school_apps),
            school_sites: sites(&value["school"]["sites"]),
            newer: value
                .as_object()
                .into_iter()
                .flatten()
                .filter(|(key, value)| value.is_boolean() && !KEYS.contains(&key.as_str()))
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect(),
        })
    }

    pub fn to_json(&self) -> String {
        let mut rules = json!({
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
            "phone": self.phone,
            "board": self.board,
            "videos": self.videos,
            "torrents": self.torrents,
            "browser_vpns": self.browser_vpns,
            "school": {
                "enabled": self.school_enabled,
                "apps": self.school_apps,
                "sites": self.school_sites,
            },
        });
        if let Some(rules) = rules.as_object_mut() {
            for (key, value) in &self.newer {
                rules.entry(key).or_insert_with(|| value.clone());
            }
        }
        rules.to_string()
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

    /// Whether a parent lets the account use an application: any of them,
    /// or those validated
    pub fn allows_app(&self, id: &str) -> bool {
        !self.apps_enabled || self.allowed_apps.contains(id)
    }

    /// The applications for school that stay once the screen time is used
    /// up: those picked that the child may use at all
    pub fn school_apps_kept(&self) -> BTreeSet<String> {
        self.school_apps
            .iter()
            .filter(|id| self.allows_app(id))
            .cloned()
            .collect()
    }

    /// The rules that apply while only the applications for school stay
    /// open: those applications, and only the sites for school. The browsers
    /// stay as they are: one with homework must not close for new rules
    pub fn for_school(&self) -> Rules {
        Rules {
            browser_vpns: !self.blocks_browser_vpns(),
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

    /// Whether the browsers have rules in the account, without which a VPN
    /// goes around its filter (parental_browsers.rs)
    pub fn blocks_browser_vpns(&self) -> bool {
        self.filters_web() && !self.browser_vpns
    }

    /// May download torrents: a parent allowed them and Downloads, never
    /// with "Only allowed sites" (its network rules reject every other
    /// address). The gate, the unit and the parental service all ask this
    pub fn torrents_allowed(&self) -> bool {
        self.torrents && !self.only_allowed && self.allows_app(crate::downloads_list::APP_ID)
    }

    /// The rules of an account, if it has any
    pub fn load(user: &str) -> Option<Rules> {
        if !valid_user(user) {
            return None;
        }
        use std::io::ErrorKind::{NotFound, PermissionDenied};
        let read = crate::parental_files::read(&config_path(user));
        let rules = match &read {
            Ok(text) => Rules::from_file(text),
            // No rules, or not for this account to read (see unreadable)
            Err(error) if matches!(error.kind(), NotFound | PermissionDenied) => return None,
            Err(_) => None,
        };
        // Said once, not at each turn of the service
        static DAMAGED: std::sync::Mutex<BTreeSet<String>> = std::sync::Mutex::new(BTreeSet::new());
        let mut damaged = DAMAGED.lock().unwrap_or_else(|e| e.into_inner());
        if rules.is_some() {
            damaged.remove(user);
        } else if damaged.insert(user.to_owned()) {
            let why = read.map_or_else(|error| error.to_string(), |_| "not understood".to_owned());
            eprintln!("The rules of {user} cannot be read ({why}): default rules applied");
        }
        // A damaged file must not lift every limit
        Some(rules.unwrap_or_default())
    }

    /// Whether the rules file of an account is damaged: `load` then gives
    /// the rules of a new child
    pub fn damaged(user: &str) -> bool {
        use std::io::ErrorKind::{NotFound, PermissionDenied};
        valid_user(user)
            && match crate::parental_files::read(&config_path(user)) {
                Ok(text) => Rules::from_file(&text).is_none(),
                Err(error) => !matches!(error.kind(), NotFound | PermissionDenied),
            }
    }

    /// Whether an account's rules are not for this one to read (another
    /// adult's window, before a parent's password): nothing may be saved
    /// over them, it would erase what is not shown
    pub fn unreadable(user: &str) -> bool {
        valid_user(user)
            && crate::parental_files::read(&config_path(user))
                .is_err_and(|error| error.kind() == std::io::ErrorKind::PermissionDenied)
    }

    /// The rules of a rules file. None when it is damaged: only root writes
    /// it, checked, with the switches every version wrote.
    fn from_file(text: &str) -> Option<Rules> {
        let complete = serde_json::from_str::<Value>(text).is_ok_and(|value| {
            value["limit"]["enabled"].is_boolean() && value["bedtime"]["enabled"].is_boolean()
        });
        Rules::from_json(text).filter(|_| complete)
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
    (i64::from(weekday) - 1).saturating_add(days).rem_euclid(7) as u32 + 1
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

/// A list of launcher ids (None: not a list)
fn app_ids(value: &Value) -> Option<BTreeSet<String>> {
    value.as_array().map(|ids| {
        ids.iter()
            .filter_map(|id| id.as_str())
            .map(str::to_owned)
            .collect()
    })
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

/// CONFIG_DIR as the programs reach it (host.rs)
pub fn config_dir() -> PathBuf {
    crate::host::file(CONFIG_DIR)
}

/// STATE_DIR as the programs reach it
pub fn state_dir() -> PathBuf {
    crate::host::file(STATE_DIR)
}

pub fn config_path(user: &str) -> PathBuf {
    config_dir().join(format!("{user}.json"))
}

/// A damaged file of the rules, which the helper keeps when it writes new
/// ones
fn damaged_path(user: &str) -> PathBuf {
    config_dir().join(format!("{user}.damaged"))
}

pub fn usage_path(user: &str) -> PathBuf {
    state_dir().join(format!("{user}.json"))
}

/// How often the service counts the time used and writes it
pub const TICK_SECONDS: u64 = 15;

/// Where the service says at each tick that it runs, then 1 or 0 for the web
/// filter's rules in place, the boot menu locked and the time used saved,
/// "<unix time> 1 1 1": the check-up reads it, as `systemctl is-active` does
/// not see a service stuck in a command
pub const ALIVE_PATH: &str = "/run/sterenn/parental-alive";

/// Said by the service at each tick (written by root, read by the parents)
pub fn tell_alive(now: &Now, said: &Alive) -> std::io::Result<()> {
    let path = crate::host::file(ALIVE_PATH);
    let tmp = path.with_extension("tmp");
    let [filter, menu, time] =
        [said.filter_working, said.menu_locked, said.time_saved].map(u8::from);
    std::fs::write(&tmp, format!("{} {filter} {menu} {time}\n", now.unix))?;
    std::fs::rename(&tmp, &path)
}

/// What the service says there
#[derive(Debug, PartialEq, Eq)]
pub struct Alive {
    /// Late by more than four ticks
    pub stuck: bool,
    pub filter_working: bool,
    pub menu_locked: bool,
    /// False while the time used cannot be written (a full disk): it is
    /// counted on, until the computer stops
    pub time_saved: bool,
}

impl Default for Alive {
    /// Before it says anything, just after it started: nothing to report
    fn default() -> Alive {
        Alive {
            stuck: false,
            filter_working: true,
            menu_locked: true,
            time_saved: true,
        }
    }
}

pub fn alive(text: &str, now_unix: i64) -> Option<Alive> {
    let mut words = text.split_whitespace();
    let at: i64 = words.next()?.parse().ok()?;
    Some(Alive {
        stuck: now_unix.saturating_sub(at) > 4 * TICK_SECONDS as i64,
        filter_working: words.next()? == "1",
        menu_locked: words.next()? == "1",
        time_saved: words.next()? == "1",
    })
}

/// Seconds a child used today, up to now: the time since the service last
/// wrote them is added (at most a tick: nothing counts while the child is
/// away), so that the warnings, the panel and More time find the same end
/// whenever they ask
pub fn used_now(user: &str, now: &Now) -> u64 {
    let written = std::fs::metadata(usage_path(user))
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|written| written.as_secs() as i64);
    used_at(&Usage::load(user), written, now)
}

/// The same from the time used as read, and when it was written
fn used_at(usage: &Usage, written: Option<i64>, now: &Now) -> u64 {
    match written {
        Some(written) if usage.today.date == now.date => {
            usage.today.seconds + uncounted(written, now)
        }
        _ => usage.used_today(now),
    }
}

/// The seconds since the time used was written, at most a tick
fn uncounted(written: i64, now: &Now) -> u64 {
    (now.unix - written).clamp(0, TICK_SECONDS as i64) as u64
}

pub fn extra_path(user: &str) -> PathBuf {
    state_dir().join(format!("{user}.extra"))
}

/// Everything kept about an account: the time it used and its history, the
/// more time it was given, the sites refused to it and its requests, the
/// list of the apps installed for it alone, its rules last
pub fn kept(user: &str) -> Vec<PathBuf> {
    vec![
        usage_path(user),
        extra_path(user),
        crate::parental_sites::attempts_path(user),
        crate::parental_requests::path(user),
        crate::parental_requests::blocked_path(user),
        crate::missions_progress::summary_path(user),
        crate::parental_apps::own_flatpaks_path(user),
        crate::parental_days::history_dir(user),
        damaged_path(user),
        config_path(user),
    ]
}

/// Erases all of it, and what was set aside (parental_aside.rs). The
/// account itself is not touched. As root.
pub fn forget(user: &str) -> std::io::Result<()> {
    erase(user, kept(user))?;
    crate::parental_aside::forget(user)
}

/// Erases what was still written about an account while its rules were
/// erased: nothing for one that has rules
pub fn forget_late(user: &str) -> std::io::Result<()> {
    if config_path(user).try_exists()? {
        return Ok(());
    }
    let mut late = kept(user);
    late.retain(|path| !path.starts_with(config_dir()));
    erase(user, late)
}

fn erase(user: &str, paths: Vec<PathBuf>) -> std::io::Result<()> {
    for path in paths {
        let gone = if path == crate::parental_days::history_dir(user) {
            std::fs::remove_dir_all(&path)
        } else {
            std::fs::remove_file(&path)
        };
        match gone {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
    }
    Ok(())
}

/// The accounts that have rules
pub fn children() -> Vec<String> {
    let mut users: Vec<String> = std::fs::read_dir(config_dir())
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

/// Whether network time set the clock
pub fn clock_set() -> bool {
    crate::host::program("timedatectl")
        .args(["show", "-p", "NTPSynchronized", "--value"])
        .output()
        .is_ok_and(|output| output.stdout.trim_ascii() == b"yes")
}

impl Now {
    /// From date(1), which knows the time zone. Read again at most once a
    /// second: windows ask at each redraw.
    pub fn read() -> Option<Now> {
        use std::time::{Duration, Instant};
        static LAST: std::sync::Mutex<Option<(Instant, Now)>> = std::sync::Mutex::new(None);
        let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((at, now)) = last.as_ref()
            && at.elapsed() < Duration::from_secs(1)
        {
            return Some(now.clone());
        }
        let now = Now::date()?;
        *last = Some((Instant::now(), now.clone()));
        Some(now)
    }

    /// From date(1) at once: the service's clock, which needs no cache
    pub fn date() -> Option<Now> {
        let output = crate::host::program("date")
            .arg("+%F %H %M %u %s")
            .output()
            .ok()?;
        Now::parse(&String::from_utf8_lossy(&output.stdout))
    }

    pub fn parse(text: &str) -> Option<Now> {
        let mut parts = text.split_whitespace();
        let date = parts.next()?.to_owned();
        let hour: u32 = parts.next()?.parse().ok().filter(|hour| *hour < 24)?;
        let minute: u32 = parts.next()?.parse().ok().filter(|minute| *minute < 60)?;
        let weekday: u32 = parts
            .next()?
            .parse()
            .ok()
            .filter(|day| (1..=7).contains(day))?;
        let unix: i64 = parts.next()?.parse().ok()?;
        Some(Now {
            date,
            minute: hour * 60 + minute,
            weekday,
            unix,
        })
    }

    /// The minutes from midnight today to a moment, below 0 before today
    /// (today's time zone offset assumed). Both sides lose their seconds,
    /// or the hour shown would be one minute early at times.
    pub fn minute_of(&self, unix: i64) -> i64 {
        i64::from(self.minute).saturating_add(unix.div_euclid(60) - self.unix.div_euclid(60))
    }

    /// The hour of a moment, as `clock` shows it
    pub fn clock_of(&self, unix: i64) -> String {
        clock(self.minute_of(unix).rem_euclid(24 * 60) as u32)
    }

    /// When this day began (seconds since 1970)
    pub fn midnight(&self) -> i64 {
        self.unix - i64::from(self.minute) * 60 - self.unix.rem_euclid(60)
    }

    /// The minute (after midnight) at which `seconds` from now falls,
    /// counted from the second: the same minute whenever it is asked, and
    /// never one the session closes before
    pub fn minute_in(&self, seconds: u64) -> u32 {
        let into_minute = self.unix.rem_euclid(60) as u64;
        ((u64::from(self.minute) + into_minute.saturating_add(seconds) / 60) % (24 * 60)) as u32
    }
}

/// In a child's home: the app id of the window in front, written by the
/// session's agent every few seconds, read by the service (as root: no
/// links, a few bytes, see focused_app)
pub const FOCUS: &str = ".local/state/sterenn/parental-focus";
/// A focus file older than this is no longer true (the agent stopped)
pub const FOCUS_FRESH: u64 = 30;

/// An application's id as kept: letters, digits, dots, dashes, underscores
/// and pluses, at most 255 of them, a file's name (anything else from the
/// child's file is ignored). A command line would read one that begins with
/// a dash as an option
pub fn clean_app_id(text: &str) -> Option<String> {
    let id = text.trim();
    (!id.is_empty()
        && !id.starts_with('-')
        && id.len() <= 255
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+')))
    .then(|| id.to_owned())
}

pub use crate::hours::clock;

#[cfg(test)]
#[path = "parental_rules_tests.rs"]
mod tests;
