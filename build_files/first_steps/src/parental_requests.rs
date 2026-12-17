// Parental controls: what a child asks a parent for, a site or an
// application it was just refused, and the parents' answers. Shared by the
// service, which keeps them (sterenn-parental-daemon ask, answer), the
// child's window and agent, and the parent's window.
//
// Two files per child in the service's folder, written by root only:
// <user>.blocked, what the service refused lately that can be asked for (a
// request names one of them, nothing else), and <user>.requests, the
// requests waiting and the answers of the last two days. A site or an
// application allowed "today" is in the second one: the service adds it to
// the child's rules until midnight (with_grants).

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
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Site => "site",
            Kind::App => "app",
        }
    }
}

/// A site ("scratch.mit.edu") or an application (its launcher id)
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Item {
    pub kind: Kind,
    pub name: String,
}

impl Item {
    /// Only a site's name as the lists keep it, or a launcher id
    pub fn new(kind: &str, name: &str) -> Option<Item> {
        let kind = match kind {
            "site" => Kind::Site,
            "app" => Kind::App,
            _ => return None,
        };
        let clean = match kind {
            Kind::Site => parental_sites::site(name),
            Kind::App => clean_app_id(name),
        };
        (clean.as_deref() == Some(name)).then(|| Item {
            kind,
            name: name.to_owned(),
        })
    }

    /// The command line's words for it: "site", "scratch.mit.edu"
    pub fn args(&self) -> [String; 2] {
        [self.kind.name().to_owned(), self.name.clone()]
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
}

/// Why a request was not sent
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// MAX_WAITING requests wait already
    Full,
    /// A parent said no today
    NoToday,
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
                    Some(Asked {
                        item: Item::from_json(entry)?,
                        unix: unix(entry, "unix")?,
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
                entry
            }).collect::<Vec<_>>(),
        })
        .to_string()
    }

    /// Forgets the requests and answers that are too old, and those dated
    /// after now (made while the clock was ahead)
    pub fn trim(&mut self, unix: u64) {
        self.waiting
            .retain(|asked| asked.unix <= unix && asked.unix + WAITING_FOR > unix);
        self.answered
            .retain(|answered| answered.unix <= unix && answered.unix + ANSWERS_FOR > unix);
    }

    fn said_no_today(&self, item: &Item, today: &str) -> bool {
        self.answered.iter().any(|answered| {
            answered.answer == Answer::No && answered.day == today && &answered.item == item
        })
    }

    /// A child's request: Ok(true) when it is new, Ok(false) when it was
    /// waiting already (the first time is kept)
    pub fn ask(&mut self, item: Item, unix: u64, today: &str) -> Result<bool, Refused> {
        if self.said_no_today(&item, today) {
            return Err(Refused::NoToday);
        }
        if self.waiting.iter().any(|asked| asked.item == item) {
            return Ok(false);
        }
        if self.waiting.len() >= MAX_WAITING {
            return Err(Refused::Full);
        }
        self.waiting.push(Asked { item, unix });
        Ok(true)
    }

    /// A parent's answer: the request, if any, is no longer waiting
    pub fn answer(&mut self, item: Item, answer: Answer, here: bool, unix: u64, today: &str) {
        let asked = self
            .waiting
            .iter()
            .find(|asked| asked.item == item)
            .map(|asked| asked.unix);
        self.waiting.retain(|asked| asked.item != item);
        self.answered.push(Answered {
            item,
            answer,
            unix,
            day: today.to_owned(),
            here,
            asked,
        });
    }

    /// "Undo" just after a parent said no: the request waits again, as it
    /// was. False when there is nothing to take back.
    pub fn take_back(&mut self, item: &Item, today: &str) -> bool {
        let Some(index) = self.answered.iter().rposition(|answered| {
            &answered.item == item && answered.answer == Answer::No && answered.day == today
        }) else {
            return false;
        };
        let answered = self.answered.remove(index);
        if let Some(unix) = answered.asked
            && !self.waiting.iter().any(|asked| &asked.item == item)
        {
            self.waiting.push(Asked {
                item: answered.item,
                unix,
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
pub fn all_waiting(unix: u64) -> Vec<(String, Asked)> {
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
            requests.trim(unix);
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
        requests.trim(NOON);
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
        requests.trim(NOON);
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
    fn every_child_s_requests() {
        let _host = crate::host::Host::new("parental-requests-all");
        assert!(all_waiting(NOON).is_empty());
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
        let waiting: Vec<(String, String)> = all_waiting(NOON)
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
