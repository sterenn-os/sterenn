// Parental controls: what a child asks a parent for, a site or an
// application it was just refused, or more screen time, and the parents'
// answers. Shared by the service, which keeps them (sterenn-parental-daemon
// ask, answer), the child's window and agent, the parent's window, and the
// linked computers (family_link.rs), which name the requests by their ids.
//
// Two files per child in the service's folder, written by root only:
// <user>.blocked, what the service refused lately that can be asked for (a
// request names one of them, nothing else), and <user>.requests, the
// requests waiting and the answers of the last two days. A site or an
// application allowed "today" is in the second one: the service adds it to
// the child's rules until midnight (with_grants). A request for more time
// waits until midnight at most, one per child.

use std::path::PathBuf;

use serde_json::{Value, json};

use crate::parental_rules::{Rules, clean_app_id};
use crate::parental_sites;

/// Requests waiting per child, at most: a child cannot fill a parent's
/// screen
pub const MAX_WAITING: usize = 10;
/// A request waits this long for an answer, then goes
const WAITING_FOR: u64 = 7 * 24 * 3600;
/// Answers are kept two days (a grant counts for the day it was given on)
const ANSWERS_FOR: u64 = 2 * 24 * 3600;
/// What was refused can be asked for during a day, and the last ones only
const BLOCKED_FOR: u64 = 24 * 3600;
const BLOCKED_KEPT: usize = 20;

/// What a request is for
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Site,
    /// An application installed but not allowed on the account
    App,
    /// More screen time today (Time)
    Time,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Site => "site",
            Kind::App => "app",
            Kind::Time => "time",
        }
    }
}

/// A site ("scratch.mit.edu"), an application (its launcher id), or more
/// time: "30" (minutes, bedtime kept), "30-late" (past bedtime too), "day"
/// (no limit for the rest of the day)
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Item {
    pub kind: Kind,
    pub name: String,
}

/// More time, as a time item names it
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Time {
    /// Minutes (5 to 240), and whether they may go past bedtime
    Minutes(u32, bool),
    /// No limit for the rest of the day
    Day,
}

impl Time {
    pub fn parse(name: &str) -> Option<Time> {
        if name == "day" {
            return Some(Time::Day);
        }
        let (minutes, late) = match name.strip_suffix("-late") {
            Some(minutes) => (minutes, true),
            None => (name, false),
        };
        let digits = !minutes.starts_with('0') && minutes.bytes().all(|b| b.is_ascii_digit());
        let minutes: u32 = minutes.parse().ok().filter(|_| digits)?;
        (5..=240)
            .contains(&minutes)
            .then_some(Time::Minutes(minutes, late))
    }

    pub fn name(self) -> String {
        match self {
            Time::Day => "day".to_owned(),
            Time::Minutes(minutes, false) => minutes.to_string(),
            Time::Minutes(minutes, true) => format!("{minutes}-late"),
        }
    }

    /// What sterenn-parental-extend gets after the account
    pub fn extend_args(self) -> Vec<String> {
        match self {
            Time::Day => vec!["day".to_owned()],
            Time::Minutes(minutes, late) => vec![
                minutes.to_string(),
                if late { "late" } else { "bedtime" }.to_owned(),
            ],
        }
    }
}

impl Item {
    /// Only a site's name as the lists keep it, a launcher id, or more time
    pub fn new(kind: &str, name: &str) -> Option<Item> {
        let kind = match kind {
            "site" => Kind::Site,
            "app" => Kind::App,
            "time" => Kind::Time,
            _ => return None,
        };
        let clean = match kind {
            Kind::Site => parental_sites::site(name),
            Kind::App => clean_app_id(name),
            Kind::Time => Time::parse(name).map(Time::name),
        };
        (clean.as_deref() == Some(name)).then(|| Item {
            kind,
            name: name.to_owned(),
        })
    }

    pub fn time(time: Time) -> Item {
        Item {
            kind: Kind::Time,
            name: time.name(),
        }
    }

    /// The time asked for or given (None: a site or an application)
    pub fn as_time(&self) -> Option<Time> {
        (self.kind == Kind::Time)
            .then(|| Time::parse(&self.name))
            .flatten()
    }

    /// The command line's words for it: "site", "scratch.mit.edu"
    pub fn args(&self) -> [String; 2] {
        [self.kind.name().to_owned(), self.name.clone()]
    }

    /// The same request: the same site or application, or any time (a
    /// child has one request for time at most)
    pub fn same_request(&self, other: &Item) -> bool {
        match self.kind {
            Kind::Time => other.kind == Kind::Time,
            _ => self == other,
        }
    }

    fn from_json(value: &Value) -> Option<Item> {
        Item::new(value["kind"].as_str()?, value["name"].as_str()?)
    }
}

/// A parent's answer
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// Until midnight
    Today,
    /// Added to the child's rules (the parent's helper writes them)
    Always,
    No,
}

impl Answer {
    pub fn parse(word: &str) -> Option<Answer> {
        match word {
            "today" => Some(Answer::Today),
            "always" => Some(Answer::Always),
            "no" => Some(Answer::No),
            _ => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Answer::Today => "today",
            Answer::Always => "always",
            Answer::No => "no",
        }
    }
}

/// A request waiting for an answer, since when (seconds since 1970)
#[derive(Clone, Debug, PartialEq)]
pub struct Asked {
    pub item: Item,
    pub unix: u64,
    /// Random, given when asked: a linked computer's answer names it
    pub id: String,
    /// The day it was asked on (a request for time ends at midnight)
    pub day: String,
}

/// Who answered, from a linked computer
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Who {
    /// The parent's first name, as that computer gives it
    pub by: String,
    /// That computer's link id
    pub from: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Answered {
    pub item: Item,
    pub answer: Answer,
    /// When, and the day as the clock read it then ("2026-12-08")
    pub unix: u64,
    pub day: String,
    /// Given on the child's own screen, with the parental code or a parent's
    /// password (the History tab says it)
    pub here: bool,
    /// When it was asked (None: allowed without a request); an answer
    /// taken back puts the request back as it was
    pub asked: Option<u64>,
    /// The request's id (None: allowed without a request)
    pub id: Option<String>,
    /// Given from a linked computer
    pub who: Option<Who>,
}

/// Why a request was not sent
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// MAX_WAITING requests wait already
    Full,
    /// A parent said no today
    NoToday,
}

/// A new request's id: 8 random bytes, in hex
pub fn new_id() -> String {
    use std::io::Read;
    let mut bytes = [0u8; 8];
    let read = std::fs::File::open("/dev/urandom").and_then(|mut file| file.read_exact(&mut bytes));
    if read.is_err() {
        // (never seen: the clock and the process make an id that differs
        // from the child's other requests, all it has to do then)
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |time| time.as_nanos());
        bytes = ((nanos as u64) ^ (u64::from(std::process::id()) << 40)).to_le_bytes();
    }
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// A request's id: 16 hex digits
pub fn valid_id(id: &str) -> bool {
    id.len() == 16 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// The id of a request kept before requests had one: the same each time
/// it is read
fn old_id(item: &Item, unix: u64) -> String {
    // FNV-1a, 64 bits
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in format!("{}/{}/{unix}", item.kind.name(), item.name).bytes() {
        hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

/// A short name, as a linked computer may send it: no control character,
/// 64 characters at most
pub fn clean_name(name: &str) -> Option<String> {
    let name = name.trim();
    (!name.is_empty() && name.chars().count() <= 64 && !name.chars().any(char::is_control))
        .then(|| name.to_owned())
}

fn who_from_json(value: &Value) -> Option<Who> {
    Some(Who {
        by: clean_name(value["by"].as_str()?)?,
        from: value["from"]
            .as_str()
            .filter(|id| crate::parental_links::valid_id(id))?
            .to_owned(),
    })
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Requests {
    /// The oldest first
    pub waiting: Vec<Asked>,
    pub answered: Vec<Answered>,
}

pub fn path(user: &str) -> PathBuf {
    crate::parental_rules::state_dir().join(format!("{user}.requests"))
}

pub fn blocked_path(user: &str) -> PathBuf {
    crate::parental_rules::state_dir().join(format!("{user}.blocked"))
}

impl Requests {
    pub fn load(user: &str) -> Requests {
        crate::parental_files::read(&path(user))
            .ok()
            .and_then(|text| Requests::from_json(&text))
            .unwrap_or_default()
    }

    pub fn from_json(text: &str) -> Option<Requests> {
        let value: Value = serde_json::from_str(text).ok()?;
        let list = |key: &str| value[key].as_array().cloned().unwrap_or_default();
        let unix = |entry: &Value, key: &str| entry[key].as_u64();
        Some(Requests {
            waiting: list("waiting")
                .iter()
                .filter_map(|entry| {
                    let item = Item::from_json(entry)?;
                    let unix = unix(entry, "unix")?;
                    let id = entry["id"].as_str().filter(|id| valid_id(id));
                    Some(Asked {
                        id: id.map_or_else(|| old_id(&item, unix), str::to_owned),
                        day: entry["day"].as_str().unwrap_or_default().to_owned(),
                        item,
                        unix,
                    })
                })
                .collect(),
            answered: list("answered")
                .iter()
                .filter_map(|entry| {
                    Some(Answered {
                        item: Item::from_json(entry)?,
                        answer: Answer::parse(entry["answer"].as_str()?)?,
                        unix: unix(entry, "unix")?,
                        day: entry["day"].as_str()?.to_owned(),
                        here: entry["here"].as_bool().unwrap_or(false),
                        asked: unix(entry, "asked"),
                        id: entry["id"]
                            .as_str()
                            .filter(|id| valid_id(id))
                            .map(str::to_owned),
                        who: who_from_json(entry),
                    })
                })
                .collect(),
        })
    }

    pub fn to_json(&self) -> String {
        let item = |item: &Item| json!({"kind": item.kind.name(), "name": item.name});
        json!({
            "waiting": self.waiting.iter().map(|asked| {
                let mut entry = item(&asked.item);
                entry["unix"] = json!(asked.unix);
                entry["id"] = json!(asked.id);
                entry["day"] = json!(asked.day);
                entry
            }).collect::<Vec<_>>(),
            "answered": self.answered.iter().map(|answered| {
                let mut entry = item(&answered.item);
                entry["answer"] = json!(answered.answer.name());
                entry["unix"] = json!(answered.unix);
                entry["day"] = json!(answered.day);
                entry["here"] = json!(answered.here);
                if let Some(asked) = answered.asked {
                    entry["asked"] = json!(asked);
                }
                if let Some(id) = &answered.id {
                    entry["id"] = json!(id);
                }
                if let Some(who) = &answered.who {
                    entry["by"] = json!(who.by);
                    entry["from"] = json!(who.from);
                }
                entry
            }).collect::<Vec<_>>(),
        })
        .to_string()
    }

    /// Forgets the requests and answers that are too old, and those dated
    /// after now (made while the clock was ahead); a request for time ends
    /// at midnight
    pub fn trim(&mut self, unix: u64, today: &str) {
        self.waiting.retain(|asked| {
            asked.unix <= unix
                && asked.unix + WAITING_FOR > unix
                && (asked.item.kind != Kind::Time || asked.day == today)
        });
        self.answered
            .retain(|answered| answered.unix <= unix && answered.unix + ANSWERS_FOR > unix);
    }

    fn said_no_today(&self, item: &Item, today: &str) -> bool {
        self.answered.iter().any(|answered| {
            answered.answer == Answer::No
                && answered.day == today
                && answered.item.same_request(item)
        })
    }

    /// A child's request: Ok(true) when it is new, Ok(false) when it was
    /// waiting already (the first time is kept). Another amount of time
    /// replaces the one asked for before.
    pub fn ask(&mut self, item: Item, unix: u64, today: &str) -> Result<bool, Refused> {
        if self.said_no_today(&item, today) {
            return Err(Refused::NoToday);
        }
        if self.waiting.iter().any(|asked| asked.item == item) {
            return Ok(false);
        }
        let before = self.waiting.len();
        self.waiting.retain(|asked| !asked.item.same_request(&item));
        if before == self.waiting.len() && self.waiting.len() >= MAX_WAITING {
            return Err(Refused::Full);
        }
        self.waiting.push(Asked {
            item,
            unix,
            id: new_id(),
            day: today.to_owned(),
        });
        Ok(true)
    }

    /// A parent's answer: the request, if any, is no longer waiting (for
    /// time, the amount given may differ from the one asked for)
    pub fn answer(&mut self, item: Item, answer: Answer, here: bool, unix: u64, today: &str) {
        let asked = self
            .waiting
            .iter()
            .find(|asked| asked.item.same_request(&item))
            .cloned();
        self.waiting.retain(|asked| !asked.item.same_request(&item));
        self.answered.push(Answered {
            item,
            answer,
            unix,
            day: today.to_owned(),
            here,
            asked: asked.as_ref().map(|asked| asked.unix),
            id: asked.map(|asked| asked.id),
            who: None,
        });
    }

    /// The request with this id, if it still waits
    pub fn waiting_with(&self, id: &str) -> Option<&Asked> {
        self.waiting.iter().find(|asked| asked.id == id)
    }

    /// A linked computer's answer to the request with this id: false when
    /// that request no longer waits, or the answer is for something else
    pub fn answer_from(
        &mut self,
        id: &str,
        item: Item,
        answer: Answer,
        who: Who,
        unix: u64,
        today: &str,
    ) -> bool {
        let Some(asked) = self.waiting_with(id) else {
            return false;
        };
        if !asked.item.same_request(&item) || (item.kind == Kind::Time && answer == Answer::Always)
        {
            return false;
        }
        self.answer(item, answer, false, unix, today);
        if let Some(answered) = self.answered.last_mut() {
            answered.who = Some(who);
        }
        true
    }

    /// "Undo" just after a parent said no: the request waits again, as it
    /// was. False when there is nothing to take back.
    pub fn take_back(&mut self, item: &Item, today: &str) -> bool {
        let Some(index) = self.answered.iter().rposition(|answered| {
            answered.item.same_request(item)
                && answered.answer == Answer::No
                && answered.day == today
                && answered.who.is_none()
        }) else {
            return false;
        };
        let answered = self.answered.remove(index);
        if let Some(unix) = answered.asked
            && !self
                .waiting
                .iter()
                .any(|asked| asked.item.same_request(item))
        {
            self.waiting.push(Asked {
                id: answered.id.unwrap_or_else(|| old_id(&answered.item, unix)),
                item: answered.item,
                unix,
                day: answered.day,
            });
            self.waiting.sort_by_key(|asked| asked.unix);
        }
        true
    }

    /// What was allowed for today only, still today
    pub fn granted<'a>(&'a self, today: &'a str) -> impl Iterator<Item = &'a Item> + 'a {
        self.answered
            .iter()
            .filter(move |answered| answered.answer == Answer::Today && answered.day == today)
            .map(|answered| &answered.item)
    }

    /// The child's rules with what was allowed today: the sites among the
    /// allowed ones ("Only allowed sites"), the applications among the
    /// allowed ones
    pub fn with_grants(&self, mut rules: Rules, today: &str) -> Rules {
        for item in self.granted(today) {
            match item.kind {
                Kind::Site => rules.allowed_sites.insert(item.name.clone()),
                Kind::App => rules.allowed_apps.insert(item.name.clone()),
                // (the time given went to the account's grants)
                Kind::Time => false,
            };
        }
        rules
    }
}

/// A child's rules with what was allowed today, from its file (read only
/// when something was answered: the applications check reads the rules
/// every 2 s)
pub fn with_grants_now(user: &str, rules: Rules) -> Rules {
    let requests = Requests::load(user);
    if requests.answered.is_empty() {
        return rules;
    }
    match crate::parental_rules::Now::date() {
        Some(now) => requests.with_grants(rules, &now.date),
        None => rules,
    }
}

/// Every child's requests waiting, each with its account, the oldest first
/// (a parent's group reads the service's files)
pub fn all_waiting(unix: u64, today: &str) -> Vec<(String, Asked)> {
    let Ok(files) = std::fs::read_dir(crate::parental_rules::state_dir()) else {
        return Vec::new();
    };
    let mut waiting: Vec<(String, Asked)> = files
        .filter_map(Result::ok)
        .filter_map(|file| {
            let name = file.file_name().to_string_lossy().into_owned();
            let user = name.strip_suffix(".requests")?.to_owned();
            crate::parental_rules::valid_user(&user).then_some(user)
        })
        .flat_map(|user| {
            let mut requests = Requests::load(&user);
            requests.trim(unix, today);
            requests
                .waiting
                .into_iter()
                .map(move |asked| (user.clone(), asked))
        })
        .collect();
    waiting.sort_by_key(|(_, asked)| asked.unix);
    waiting
}

/// Something the service refused that the child may ask for, and when
#[derive(Clone, Debug, PartialEq)]
pub struct Blocked {
    pub item: Item,
    pub unix: u64,
}

pub fn load_blocked(user: &str) -> Vec<Blocked> {
    crate::parental_files::read(&blocked_path(user))
        .ok()
        .map(|text| blocked_from_json(&text))
        .unwrap_or_default()
}

pub fn blocked_from_json(text: &str) -> Vec<Blocked> {
    serde_json::from_str::<Value>(text)
        .ok()
        .and_then(|value| value.as_array().cloned())
        .unwrap_or_default()
        .iter()
        .filter_map(|entry| {
            Some(Blocked {
                item: Item::from_json(entry)?,
                unix: entry["unix"].as_u64()?,
            })
        })
        .collect()
}

pub fn blocked_json(blocked: &[Blocked]) -> String {
    Value::Array(
        blocked
            .iter()
            .map(|b| json!({"kind": b.item.kind.name(), "name": b.item.name, "unix": b.unix}))
            .collect(),
    )
    .to_string()
}

/// Notes what was just refused: the most recent first, once each, a day at
/// most
pub fn note_blocked(blocked: &mut Vec<Blocked>, item: Item, unix: u64) {
    blocked.retain(|b| b.item != item && b.unix <= unix && b.unix + BLOCKED_FOR > unix);
    blocked.insert(0, Blocked { item, unix });
    blocked.truncate(BLOCKED_KEPT);
}

/// Whether the service refused this lately, so that it can be asked for
pub fn askable(blocked: &[Blocked], item: &Item, unix: u64) -> bool {
    blocked
        .iter()
        .any(|b| &b.item == item && b.unix <= unix && b.unix + BLOCKED_FOR > unix)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: &str = "2026-12-08";
    const NOON: u64 = 1_765_191_600;

    fn site(name: &str) -> Item {
        Item::new("site", name).expect("a site")
    }

    #[test]
    fn only_a_site_or_an_application_can_be_named() {
        assert_eq!(site("scratch.mit.edu").args(), ["site", "scratch.mit.edu"]);
        assert!(Item::new("app", "com.discordapp.Discord").is_some());
        // Only as the lists keep them: no address, path, word or space
        for (kind, name) in [
            ("site", "https://scratch.mit.edu/"),
            ("site", "www.scratch.mit.edu"),
            ("site", "Scratch.mit.edu"),
            ("site", "localhost"),
            ("site", "1.2.3.4"),
            ("app", "../../etc/passwd"),
            ("app", "com.example.App\nsite"),
            ("app", ""),
            ("game", "minecraft.net"),
        ] {
            assert_eq!(Item::new(kind, name), None, "{kind} {name}");
        }
    }

    #[test]
    fn a_child_cannot_fill_a_parent_s_screen() {
        let mut requests = Requests::default();
        assert_eq!(requests.ask(site("scratch.mit.edu"), NOON, DAY), Ok(true));
        // The same twice: one request, the first time kept
        assert_eq!(
            requests.ask(site("scratch.mit.edu"), NOON + 60, DAY),
            Ok(false)
        );
        assert_eq!(requests.waiting.len(), 1);
        assert_eq!(requests.waiting[0].unix, NOON);
        for n in 1..MAX_WAITING {
            assert_eq!(
                requests.ask(site(&format!("site{n}.org")), NOON, DAY),
                Ok(true)
            );
        }
        assert_eq!(
            requests.ask(site("one-more.org"), NOON, DAY),
            Err(Refused::Full)
        );
        // Answered: room again
        requests.answer(site("site1.org"), Answer::Today, false, NOON + 10, DAY);
        assert_eq!(requests.ask(site("one-more.org"), NOON, DAY), Ok(true));
    }

    #[test]
    fn what_a_parent_refused_cannot_be_asked_again_that_day() {
        let mut requests = Requests::default();
        requests.ask(site("discord.com"), NOON, DAY).expect("asked");
        requests.answer(site("discord.com"), Answer::No, false, NOON + 60, DAY);
        assert!(requests.waiting.is_empty());
        assert_eq!(
            requests.ask(site("discord.com"), NOON + 120, DAY),
            Err(Refused::NoToday)
        );
        // The next day, again
        assert_eq!(
            requests.ask(site("discord.com"), NOON + 86_400, "2026-12-09"),
            Ok(true)
        );
    }

    #[test]
    fn undo_puts_the_request_back_as_it_was() {
        let mut requests = Requests::default();
        requests.ask(site("discord.com"), NOON, DAY).expect("asked");
        requests
            .ask(site("scratch.mit.edu"), NOON + 30, DAY)
            .expect("asked");
        requests.answer(site("discord.com"), Answer::No, false, NOON + 60, DAY);
        assert!(requests.take_back(&site("discord.com"), DAY));
        assert_eq!(requests.waiting.len(), 2);
        assert_eq!(requests.waiting[0].item, site("discord.com"));
        assert_eq!(requests.waiting[0].unix, NOON);
        assert!(requests.answered.is_empty());
        // Nothing more to take back
        assert!(!requests.take_back(&site("discord.com"), DAY));
    }

    #[test]
    fn a_grant_for_today_ends_at_midnight() {
        let mut requests = Requests::default();
        requests
            .ask(site("scratch.mit.edu"), NOON, DAY)
            .expect("asked");
        requests.answer(site("scratch.mit.edu"), Answer::Today, true, NOON + 60, DAY);
        let app = Item::new("app", "com.discordapp.Discord").expect("an app");
        requests.answer(app, Answer::Today, false, NOON + 90, DAY);
        // Refused or allowed for good: nothing to add for the day
        requests.answer(site("roblox.com"), Answer::No, false, NOON, DAY);
        requests.answer(site("wikipedia.org"), Answer::Always, false, NOON, DAY);
        let mut rules = Rules::none();
        rules.only_allowed = true;
        let today = requests.with_grants(rules.clone(), DAY);
        assert_eq!(today.allowed_sites, ["scratch.mit.edu".to_owned()].into());
        assert_eq!(
            today.allowed_apps,
            ["com.discordapp.Discord".to_owned()].into()
        );
        // The next day: the rules as the parent left them
        assert_eq!(requests.with_grants(rules.clone(), "2026-12-09"), rules);
    }

    #[test]
    fn requests_and_answers_are_kept_a_while() {
        let mut requests = Requests::default();
        requests
            .ask(site("old.org"), NOON - 8 * 86_400, DAY)
            .expect("asked");
        requests.ask(site("new.org"), NOON, DAY).expect("asked");
        requests
            .ask(site("ahead.org"), NOON + 3600, DAY)
            .expect("asked");
        requests.answer(
            site("a.org"),
            Answer::No,
            false,
            NOON - 3 * 86_400,
            "2026-12-05",
        );
        requests.answer(site("b.org"), Answer::Today, false, NOON - 3600, DAY);
        requests.trim(NOON, DAY);
        let names: Vec<&str> = requests
            .waiting
            .iter()
            .map(|a| a.item.name.as_str())
            .collect();
        assert_eq!(names, ["new.org"]);
        assert_eq!(requests.answered.len(), 1);
        // Written and read back the same
        let read = Requests::from_json(&requests.to_json()).expect("read");
        assert_eq!(read, requests);
        // A damaged entry is left out, the others are kept
        let text = r#"{"waiting":[{"kind":"site","name":"a b","unix":1},{"kind":"site","name":"a.org","unix":2}]}"#;
        assert_eq!(Requests::from_json(text).expect("read").waiting.len(), 1);
    }

    #[test]
    fn only_what_was_refused_lately_can_be_asked_for() {
        let mut blocked = Vec::new();
        note_blocked(&mut blocked, site("scratch.mit.edu"), NOON - 2 * 86_400);
        note_blocked(&mut blocked, site("roblox.com"), NOON - 60);
        note_blocked(&mut blocked, site("scratch.mit.edu"), NOON);
        assert_eq!(blocked.len(), 2);
        assert_eq!(blocked[0].item, site("scratch.mit.edu"));
        assert!(askable(&blocked, &site("scratch.mit.edu"), NOON + 60));
        assert!(askable(&blocked, &site("roblox.com"), NOON));
        assert!(!askable(&blocked, &site("roblox.com"), NOON + 86_400));
        assert!(!askable(&blocked, &site("youtube.com"), NOON));
        assert_eq!(blocked_from_json(&blocked_json(&blocked)), blocked);
        for n in 0..30 {
            note_blocked(&mut blocked, site(&format!("site{n}.org")), NOON + n);
        }
        assert_eq!(blocked.len(), BLOCKED_KEPT);
    }

    #[test]
    fn how_long_each_thing_is_kept() {
        let mut requests = Requests::default();
        for (name, age) in [("week.org", WAITING_FOR), ("six.org", 6 * 86_400)] {
            requests.ask(site(name), NOON - age, DAY).expect("asked");
        }
        for (name, age) in [("two.org", ANSWERS_FOR), ("day.org", 86_400 + 43_200)] {
            requests.answer(site(name), Answer::No, false, NOON - age, "2026-12-07");
        }
        requests.trim(NOON, DAY);
        assert_eq!(requests.waiting.len(), 1);
        assert_eq!(requests.waiting[0].item, site("six.org"));
        assert_eq!(requests.answered.len(), 1);
        assert_eq!(requests.answered[0].item, site("day.org"));
        // Refused a day ago, or later than now: no longer, or not yet
        let mut blocked = Vec::new();
        note_blocked(&mut blocked, site("ahead.org"), NOON + 60);
        note_blocked(&mut blocked, site("day.org"), NOON - BLOCKED_FOR);
        note_blocked(&mut blocked, site("hours.org"), NOON - 7200);
        note_blocked(&mut blocked, site("now.org"), NOON);
        assert_eq!(
            blocked
                .iter()
                .map(|b| b.item.name.as_str())
                .collect::<Vec<_>>(),
            ["now.org", "hours.org"]
        );
        assert!(askable(&blocked, &site("hours.org"), NOON));
        assert!(!askable(&blocked, &site("now.org"), NOON + BLOCKED_FOR));
    }

    #[test]
    fn more_time_is_asked_once_and_ends_at_midnight() {
        for name in ["5", "30", "30-late", "240", "day"] {
            assert!(Item::new("time", name).is_some(), "{name}");
        }
        for name in [
            "0", "4", "241", "030", "30-early", "late", "-late", "day-late", "",
        ] {
            assert!(Item::new("time", name).is_none(), "{name}");
        }
        let time = |name: &str| Item::new("time", name).unwrap();
        assert_eq!(time("30-late").as_time(), Some(Time::Minutes(30, true)));
        assert_eq!(Time::Minutes(30, true).extend_args(), ["30", "late"]);
        assert_eq!(Time::Day.extend_args(), ["day"]);
        let mut requests = Requests::default();
        assert_eq!(requests.ask(time("30"), NOON, DAY), Ok(true));
        let first = requests.waiting[0].id.clone();
        assert_eq!(requests.ask(time("30"), NOON + 5, DAY), Ok(false));
        // Another amount takes its place, under a new id
        assert_eq!(requests.ask(time("60"), NOON + 10, DAY), Ok(true));
        assert_eq!(requests.waiting.len(), 1);
        assert_eq!(requests.waiting[0].item, time("60"));
        assert_ne!(requests.waiting[0].id, first);
        // A full list still takes the new amount
        for n in 1..MAX_WAITING {
            requests
                .ask(site(&format!("site{n}.org")), NOON, DAY)
                .unwrap();
        }
        assert_eq!(requests.ask(time("15"), NOON + 20, DAY), Ok(true));
        assert_eq!(requests.waiting.len(), MAX_WAITING);
        // The parent gives another amount: the request is answered
        requests.answer(time("120"), Answer::Today, false, NOON + 30, DAY);
        assert!(
            requests
                .waiting
                .iter()
                .all(|asked| asked.item.kind != Kind::Time)
        );
        let answered = requests.answered.last().unwrap();
        assert_eq!(answered.item, time("120"));
        assert_eq!(answered.asked, Some(NOON + 20));
        // Time given is not an allowed site or application
        assert_eq!(requests.with_grants(Rules::none(), DAY), Rules::none());
        // Refused: no more time asked for today, whatever the amount
        requests.ask(time("15"), NOON + 40, DAY).unwrap();
        requests.answer(time("15"), Answer::No, false, NOON + 50, DAY);
        assert_eq!(
            requests.ask(time("5"), NOON + 60, DAY),
            Err(Refused::NoToday)
        );
        // Asked yesterday: gone at midnight, unlike a site
        let mut requests = Requests::default();
        requests.ask(time("30"), NOON, "2026-12-07").unwrap();
        requests.ask(site("a.org"), NOON, "2026-12-07").unwrap();
        requests.trim(NOON + 3600, DAY);
        assert_eq!(requests.waiting.len(), 1);
        assert_eq!(requests.waiting[0].item, site("a.org"));
    }

    #[test]
    fn a_linked_computer_answers_one_request_by_its_id() {
        let mut requests = Requests::default();
        requests.ask(site("scratch.mit.edu"), NOON, DAY).unwrap();
        requests
            .ask(Item::new("time", "30").unwrap(), NOON, DAY)
            .unwrap();
        let ids: Vec<String> = requests.waiting.iter().map(|a| a.id.clone()).collect();
        assert!(ids.iter().all(|id| valid_id(id)));
        assert_ne!(ids[0], ids[1]);
        let who = || Who {
            by: "Marie".into(),
            from: "0123456789abcdef".into(),
        };
        // Another id, or another item under this id: nothing
        let unknown = "0000000000000000";
        assert!(!requests.answer_from(
            unknown,
            site("scratch.mit.edu"),
            Answer::Today,
            who(),
            NOON,
            DAY
        ));
        assert!(!requests.answer_from(
            &ids[0],
            site("roblox.com"),
            Answer::Today,
            who(),
            NOON,
            DAY
        ));
        assert!(!requests.answer_from(
            &ids[1],
            site("scratch.mit.edu"),
            Answer::Today,
            who(),
            NOON,
            DAY
        ));
        // Time is never given for good
        let time = Item::new("time", "60").unwrap();
        assert!(!requests.answer_from(&ids[1], time.clone(), Answer::Always, who(), NOON, DAY));
        assert!(requests.answer_from(&ids[1], time, Answer::Today, who(), NOON + 60, DAY));
        assert!(requests.answer_from(
            &ids[0],
            site("scratch.mit.edu"),
            Answer::No,
            who(),
            NOON + 60,
            DAY
        ));
        assert!(requests.waiting.is_empty());
        // Once: the same answer again finds nothing waiting
        assert!(!requests.answer_from(
            &ids[0],
            site("scratch.mit.edu"),
            Answer::Today,
            who(),
            NOON,
            DAY
        ));
        assert_eq!(requests.answered[1].who, Some(who()));
        assert_eq!(requests.answered[1].id.as_deref(), Some(ids[0].as_str()));
        // A refusal from there is not taken back here
        assert!(!requests.take_back(&site("scratch.mit.edu"), DAY));
        let read = Requests::from_json(&requests.to_json()).unwrap();
        assert_eq!(read, requests);
    }

    #[test]
    fn requests_kept_before_ids_get_the_same_one_each_time() {
        let text = r#"{"waiting":[{"kind":"site","name":"a.org","unix":5},{"kind":"site","name":"b.org","unix":5}]}"#;
        let first = Requests::from_json(text).unwrap();
        let again = Requests::from_json(text).unwrap();
        assert_eq!(first.waiting[0].id, again.waiting[0].id);
        assert_ne!(first.waiting[0].id, first.waiting[1].id);
        assert!(valid_id(&first.waiting[0].id));
    }

    #[test]
    fn every_child_s_requests() {
        let _host = crate::host::Host::new("parental-requests-all");
        assert!(all_waiting(NOON, DAY).is_empty());
        std::fs::create_dir_all(crate::parental_rules::state_dir()).unwrap();
        for (user, name, unix) in [
            ("lea", "b.org", NOON - 60),
            ("tom", "a.org", NOON - 120),
            ("lea", "c.org", NOON),
        ] {
            let mut requests = Requests::load(user);
            requests.ask(site(name), unix, DAY).expect("asked");
            std::fs::write(path(user), requests.to_json()).unwrap();
        }
        std::fs::write(
            crate::parental_rules::state_dir().join("Bad.requests"),
            "{}",
        )
        .unwrap();
        let waiting: Vec<(String, String)> = all_waiting(NOON, DAY)
            .into_iter()
            .map(|(user, asked)| (user, asked.item.name))
            .collect();
        let line = |user: &str, name: &str| (user.to_owned(), name.to_owned());
        assert_eq!(
            waiting,
            [
                line("tom", "a.org"),
                line("lea", "b.org"),
                line("lea", "c.org")
            ]
        );
    }
}
