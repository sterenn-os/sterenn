// Parental controls on linked computers: what the programs on both sides
// share. Two computers of the home, linked once with a code
// (family_keys.rs), show the requests of each other's children: the link
// service (family_link.rs) carries the lists and the signed answers, and
// root applies an answer once its signature is checked.
//
// Files in /var/lib/sterenn/family-link: id, answer.key and links/ (root's),
// peers.json, outbox.json (the parental service's list, for the link
// service), answered.json, send/ and inbox/ (the answers on their way),
// remote/ (the lists received, for the parents) and service/ (the link
// service's own). docs/architecture.md, "Linked computers", has the rights.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde_json::{Value, json};

use crate::parental_files::read;
use crate::parental_requests::{Asked, Kind, Requests, clean_name};
use crate::parental_rules::{Now, Rules};
use crate::parental_verdict::Grant;

pub const DIR: &str = "/var/lib/sterenn/family-link";
/// The largest answer kept or read (an inbox file), and the most kept in
/// the inbox at once: root reads them within a second or two
pub const LARGEST_ANSWER: usize = 16 * 1024;
pub const MOST_ANSWERS: usize = 100;
/// The version of the messages and lists. A newer computer says its own
pub const VERSION: u64 = 1;
/// The faces a child's picture is matched against (the system's set)
pub const FACES: &str = "/usr/share/pixmaps/faces";

/// A file or folder of the link's
pub fn path(name: &str) -> PathBuf {
    crate::host::file(DIR).join(name)
}

/// A computer's link id: 16 hex digits
pub fn valid_id(id: &str) -> bool {
    crate::parental_requests::valid_id(id)
}

/// A public key: 32 bytes in hex
pub fn valid_key(key: &str) -> bool {
    key.len() == 64 && key.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// This computer's link id, once it was linked or showed a code
pub fn this_id() -> Option<String> {
    let id = std::fs::read_to_string(path("id")).ok()?;
    let id = id.trim();
    valid_id(id).then(|| id.to_owned())
}

/// This computer's name, as the others show it: the one people gave it
/// (systemd-hostnamed's pretty name), or its name on the network
pub fn computer_name() -> String {
    let pretty = std::fs::read_to_string(crate::host::file("/etc/machine-info"))
        .unwrap_or_default()
        .lines()
        .find_map(|line| line.strip_prefix("PRETTY_HOSTNAME="))
        .map(|name| name.trim_matches(['"', '\'']).to_owned());
    pretty
        .or_else(|| std::fs::read_to_string(crate::host::file("/proc/sys/kernel/hostname")).ok())
        .and_then(|name| clean_name(&name))
        .unwrap_or_else(|| "Sterenn OS".to_owned())
}

/// A linked computer, as the link service knows it
#[derive(Clone, Debug, PartialEq)]
pub struct Peer {
    pub id: String,
    pub name: String,
    /// The key its link service shows in TLS (Ed25519, hex)
    pub link_key: String,
}

pub fn load_peers() -> Vec<Peer> {
    read(&path("peers.json"))
        .ok()
        .map(|text| peers_from_json(&text))
        .unwrap_or_default()
}

pub fn peers_from_json(text: &str) -> Vec<Peer> {
    serde_json::from_str::<Value>(text)
        .ok()
        .and_then(|value| value["peers"].as_array().cloned())
        .unwrap_or_default()
        .iter()
        .filter_map(|peer| {
            let id = peer["id"].as_str().filter(|id| valid_id(id))?;
            let key = peer["link_key"].as_str().filter(|key| valid_key(key))?;
            Some(Peer {
                id: id.to_owned(),
                name: clean_name(peer["name"].as_str()?)?,
                link_key: key.to_owned(),
            })
        })
        .collect()
}

pub fn peers_json(peers: &[Peer]) -> String {
    json!({
        "v": VERSION,
        "peers": peers.iter().map(|peer| json!({
            "id": peer.id,
            "name": peer.name,
            "link_key": peer.link_key,
        })).collect::<Vec<_>>(),
    })
    .to_string()
}

/// What the link service saw of a linked computer
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Seen {
    /// The last exchange with it
    pub seen: Option<u64>,
    /// When it last got this computer's list
    pub delivered: Option<u64>,
    /// Its name now, as it says it (renamed since linked)
    pub name: Option<String>,
    /// It speaks a newer version of the link: this computer needs updating
    pub newer: bool,
    /// It no longer knows this computer (unlinked there, or reinstalled)
    pub refused: bool,
}

pub fn status_path() -> PathBuf {
    path("service/status.json")
}

pub fn load_status() -> BTreeMap<String, Seen> {
    read(&status_path())
        .ok()
        .map(|text| status_from_json(&text))
        .unwrap_or_default()
}

pub fn status_from_json(text: &str) -> BTreeMap<String, Seen> {
    let value: Value = serde_json::from_str(text).unwrap_or_default();
    value["peers"]
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(id, _)| valid_id(id))
        .map(|(id, seen)| {
            (
                id.clone(),
                Seen {
                    seen: seen["seen"].as_u64(),
                    delivered: seen["delivered"].as_u64(),
                    name: seen["name"].as_str().and_then(clean_name),
                    newer: seen["newer"].as_bool().unwrap_or(false),
                    refused: seen["refused"].as_bool().unwrap_or(false),
                },
            )
        })
        .collect()
}

pub fn status_json(peers: &BTreeMap<String, Seen>) -> String {
    let peers: serde_json::Map<String, Value> = peers
        .iter()
        .map(|(id, seen)| {
            let mut entry = json!({"newer": seen.newer, "refused": seen.refused});
            if let Some(unix) = seen.seen {
                entry["seen"] = json!(unix);
            }
            if let Some(unix) = seen.delivered {
                entry["delivered"] = json!(unix);
            }
            if let Some(name) = &seen.name {
                entry["name"] = json!(name);
            }
            (id.clone(), entry)
        })
        .collect();
    json!({"v": VERSION, "peers": peers}).to_string()
}

/// A child, as the other computer sees it: enough to answer a request
/// (today's screen time and its rules, not its history)
#[derive(Clone, Debug, PartialEq)]
pub struct Child {
    pub user: String,
    pub name: String,
    /// One of the system's faces (FACES), or none: the default picture
    pub picture: Option<String>,
    /// Screen time and bedtime only
    pub rules: Rules,
    /// Seconds used today, and the time given today, when the list was made
    pub used: u64,
    pub extra: Vec<Grant>,
    /// The child's computer's clock then
    pub now: Now,
    /// The requests waiting, and today's answers
    pub requests: Requests,
}

/// A computer's list of its children
#[derive(Clone, Debug, PartialEq)]
pub struct List {
    pub id: String,
    pub name: String,
    pub children: Vec<Child>,
}

/// The rules a list carries: screen time and bedtime
fn time_rules(rules: &Rules) -> Value {
    json!({
        "limit": {"enabled": rules.limit_enabled, "days": rules.limits, "warn_only": rules.warn_only},
        "bedtime": {
            "enabled": rules.bedtime_enabled,
            "start": rules.bedtime_start,
            "start_weekend": rules.bedtime_start_weekend,
            "end": rules.bedtime_end,
        },
        "school": {"enabled": rules.school_enabled},
    })
}

/// A line of the grants file (parental_verdict.rs)
fn grant_line(grant: &Grant) -> String {
    let day = grant.day.map(|day| {
        let (year, month, day) = crate::calendar::date_of(day);
        format!(" {year:04}-{month:02}-{day:02}")
    });
    format!(
        "{} {} {}{}",
        grant.at,
        grant.minutes,
        if grant.past_bedtime {
            "late"
        } else {
            "bedtime"
        },
        day.unwrap_or_default()
    )
}

impl List {
    pub fn to_json(&self) -> String {
        json!({
            "v": VERSION,
            "id": self.id,
            "name": self.name,
            "children": self.children.iter().map(|child| {
                let requests: Value =
                    serde_json::from_str(&child.requests.to_json()).unwrap_or_default();
                json!({
                    "user": child.user,
                    "name": child.name,
                    "picture": child.picture,
                    "rules": time_rules(&child.rules),
                    "used": child.used,
                    "extra": child.extra.iter().map(grant_line).collect::<Vec<_>>(),
                    "now": {
                        "date": child.now.date,
                        "minute": child.now.minute,
                        "weekday": child.now.weekday,
                        "unix": child.now.unix,
                    },
                    "waiting": requests["waiting"],
                    "answered": requests["answered"],
                })
            }).collect::<Vec<_>>(),
        })
        .to_string()
    }

    /// A list as it came from the network: whatever is not understood is
    /// left out
    pub fn from_json(text: &str) -> Option<List> {
        let value: Value = serde_json::from_str(text).ok()?;
        let children = value["children"]
            .as_array()?
            .iter()
            .take(32)
            .filter_map(child_from_json)
            .collect();
        Some(List {
            id: value["id"].as_str().filter(|id| valid_id(id))?.to_owned(),
            name: clean_name(value["name"].as_str()?)?,
            children,
        })
    }
}

fn child_from_json(value: &Value) -> Option<Child> {
    let user = value["user"].as_str()?;
    if !crate::parental_rules::valid_user(user) {
        return None;
    }
    let picture = value["picture"].as_str().filter(|picture| {
        picture.len() <= 64
            && picture.ends_with(".png")
            && picture
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'.')
            && !picture.starts_with('.')
    });
    let now = &value["now"];
    let requests = json!({"waiting": value["waiting"], "answered": value["answered"]});
    let extra: Vec<&str> = value["extra"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        // One grant a line: a line break would let more than 64 in
        .filter(|line| !line.contains('\n'))
        .take(64)
        .collect();
    let mut requests = Requests::from_json(&requests.to_string()).unwrap_or_default();
    requests
        .waiting
        .truncate(crate::parental_requests::MAX_WAITING);
    Some(Child {
        user: user.to_owned(),
        name: clean_name(value["name"].as_str()?)?,
        picture: picture.map(str::to_owned),
        rules: Rules::from_json(&value["rules"].to_string()).unwrap_or_else(Rules::none),
        used: value["used"].as_u64()?,
        extra: crate::parental_verdict::parse_extra(&extra.join("\n")),
        now: Now {
            date: now["date"]
                .as_str()
                .filter(|date| crate::parental_usage::day_number(date).is_some())?
                .to_owned(),
            minute: u32::try_from(now["minute"].as_u64()?)
                .ok()
                .filter(|m| *m < 24 * 60)?,
            weekday: u32::try_from(now["weekday"].as_u64()?)
                .ok()
                .filter(|day| (1..=7).contains(day))?,
            unix: now["unix"].as_i64()?,
        },
        requests,
    })
}

/// The lists the linked computers sent, by their link id: only from
/// computers still linked, with the id the link service checked (the
/// file's name)
pub fn load_remote() -> Vec<List> {
    let peers = load_peers();
    peers
        .iter()
        .filter_map(|peer| {
            let text = read(&path("remote").join(format!("{}.json", peer.id))).ok()?;
            let mut list = List::from_json(&text)?;
            list.id = peer.id.clone();
            Some(list)
        })
        .collect()
}

/// An answer given here to another computer's request
#[derive(Clone, Debug, PartialEq)]
pub struct Given {
    /// The request's id
    pub id: String,
    pub peer: String,
    pub user: String,
    pub answer: String,
    pub by: String,
    pub unix: u64,
}

pub fn load_given() -> Vec<Given> {
    read(&path("answered.json"))
        .ok()
        .map(|text| given_from_json(&text))
        .unwrap_or_default()
}

pub fn given_from_json(text: &str) -> Vec<Given> {
    serde_json::from_str::<Value>(text)
        .ok()
        .and_then(|value| value.as_array().cloned())
        .unwrap_or_default()
        .iter()
        .filter_map(|entry| {
            let text = |key: &str| entry[key].as_str().map(str::to_owned);
            Some(Given {
                id: text("id").filter(|id| valid_id(id))?,
                peer: text("peer").filter(|id| valid_id(id))?,
                user: text("user")?,
                answer: text("answer")?,
                by: text("by")?,
                unix: entry["unix"].as_u64()?,
            })
        })
        .collect()
}

pub fn given_json(given: &[Given]) -> String {
    Value::Array(
        given
            .iter()
            .map(|given| {
                json!({
                    "id": given.id,
                    "peer": given.peer,
                    "user": given.user,
                    "answer": given.answer,
                    "by": given.by,
                    "unix": given.unix,
                })
            })
            .collect(),
    )
    .to_string()
}

/// A request waiting on a linked computer, with its child and that
/// computer
#[derive(Clone, Copy, Debug)]
pub struct Remote<'a> {
    pub list: &'a List,
    pub child: &'a Child,
    pub asked: &'a Asked,
}

/// The linked computers' requests still waiting, the oldest first: not
/// those answered here, nor a request for time from another day than this
/// one (it ended at midnight). One answered "today" on an earlier day waits
/// again: the answer came too late, or not at all.
pub fn waiting<'a>(lists: &'a [List], given: &[Given], now: &Now) -> Vec<Remote<'a>> {
    let midnight = u64::try_from(now.midnight()).unwrap_or(0);
    let mut waiting: Vec<Remote<'a>> = lists
        .iter()
        .flat_map(|list| {
            list.children.iter().flat_map(move |child| {
                child
                    .requests
                    .waiting
                    .iter()
                    .map(move |asked| Remote { list, child, asked })
            })
        })
        .filter(|remote| {
            !given.iter().any(|given| {
                given.id == remote.asked.id
                    && given.peer == remote.list.id
                    && (given.answer != "today" || given.unix >= midnight)
            })
        })
        .filter(|remote| {
            remote.asked.item.kind != Kind::Time
                || (remote.asked.day == now.date && remote.child.now.date == now.date)
        })
        .collect();
    waiting.sort_by_key(|remote| remote.asked.unix);
    waiting
}

/// How many of the linked computers' requests wait for an answer here
/// (Control Center, the parents' notifications)
pub fn count_waiting() -> usize {
    let Some(now) = Now::read() else {
        return 0;
    };
    let lists = load_remote();
    if lists.is_empty() {
        return 0;
    }
    waiting(&lists, &load_given(), &now).len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parental_requests::{Answer, Item};

    fn now() -> Now {
        Now {
            date: "2026-12-19".into(),
            minute: 18 * 60 + 26,
            weekday: 6,
            unix: 1_797_704_760,
        }
    }

    #[test]
    fn a_list_crosses_as_it_was_made() {
        let mut rules = Rules::none();
        rules.limit_enabled = true;
        rules.limits = [180; 7];
        rules.bedtime_enabled = true;
        rules.bedtime_start = 21 * 60 + 30;
        rules.bedtime_start_weekend = 21 * 60 + 30;
        rules.blocked_sites.insert("games.example".into());
        let mut requests = Requests::default();
        let time = Item::new("time", "30").unwrap();
        requests.ask(time, 1_797_704_700, "2026-12-19").unwrap();
        requests.answer(
            Item::new("site", "scratch.mit.edu").unwrap(),
            Answer::Today,
            false,
            1_797_704_000,
            "2026-12-19",
        );
        let list = List {
            id: "0123456789abcdef".into(),
            name: "Léa’s laptop".into(),
            children: vec![Child {
                user: "lea".into(),
                name: "Léa".into(),
                picture: Some("rocket.png".into()),
                rules: rules.clone(),
                used: 10_680,
                extra: crate::parental_verdict::parse_extra(
                    "1797700000 15 bedtime\n1797700000 0 late 2026-12-09",
                ),
                now: now(),
                requests,
            }],
        };
        let read = List::from_json(&list.to_json()).unwrap();
        let child = &read.children[0];
        assert_eq!(read.name, "Léa’s laptop");
        assert_eq!(child.requests, list.children[0].requests);
        assert_eq!(child.extra, list.children[0].extra);
        assert_eq!(child.extra.len(), 2);
        assert_eq!(child.now, now());
        assert_eq!(child.rules.limits, [180; 7]);
        assert_eq!(child.rules.bedtime_start, 21 * 60 + 30);
        // Screen time and bedtime only: the sites stay on the child's computer
        assert!(child.rules.blocked_sites.is_empty());
        assert!(!list.to_json().contains("games.example"));
    }

    #[test]
    fn what_another_computer_sends_is_checked() {
        let bad = r#"{"id":"0123456789abcdef","name":"Office","children":[
            {"user":"../root","name":"x","used":1,"now":{"date":"2026-12-19","minute":1,"weekday":1,"unix":1}},
            {"user":"lea","name":"Léa","picture":"../../etc/shadow","used":1,
             "now":{"date":"2026-12-19","minute":1,"weekday":1,"unix":1}},
            {"user":"tom","name":"Tom\u0007","used":1,"now":{"date":"2026-12-19","minute":1,"weekday":1,"unix":1}}
        ]}"#;
        let list = List::from_json(bad).unwrap();
        assert_eq!(list.children.len(), 1);
        assert_eq!(list.children[0].user, "lea");
        assert_eq!(list.children[0].picture, None);
        assert!(List::from_json(r#"{"id":"../x","name":"a","children":[]}"#).is_none());
    }

    #[test]
    fn the_time_given_comes_one_grant_a_line() {
        let list = r#"{"id":"0123456789abcdef","name":"Office","children":[
            {"user":"lea","name":"Léa","used":1,"extra":["990 10 late\n991 10 late","992 5 bedtime"],
             "now":{"date":"2026-12-19","minute":1,"weekday":1,"unix":1}}
        ]}"#;
        let list = List::from_json(list).unwrap();
        let only = crate::parental_verdict::parse_extra("992 5 bedtime");
        assert_eq!(list.children[0].extra, only);
    }

    #[test]
    fn peers_status_and_answers_read_back() {
        let peers = vec![Peer {
            id: "0123456789abcdef".into(),
            name: "Office".into(),
            link_key: "ab".repeat(32),
        }];
        assert_eq!(peers_from_json(&peers_json(&peers)), peers);
        let mut status = BTreeMap::new();
        status.insert(
            "0123456789abcdef".to_owned(),
            Seen {
                seen: Some(5),
                delivered: None,
                name: Some("Office".into()),
                newer: false,
                refused: false,
            },
        );
        assert_eq!(status_from_json(&status_json(&status)), status);
        let given = vec![Given {
            id: "fedcba9876543210".into(),
            peer: "0123456789abcdef".into(),
            user: "lea".into(),
            answer: "today".into(),
            by: "Marie".into(),
            unix: 7,
        }];
        assert_eq!(given_from_json(&given_json(&given)), given);
        assert!(peers_from_json(r#"{"peers":[{"id":"x","name":"a","link_key":"00"}]}"#).is_empty());
    }

    /// Léa's laptop, with a site asked yesterday and more time asked today
    fn laptop(date: &str) -> List {
        let mut requests = Requests::default();
        requests
            .ask(
                Item::new("site", "scratch.mit.edu").unwrap(),
                1_797_600_000,
                "2026-12-18",
            )
            .unwrap();
        requests
            .ask(Item::new("time", "30").unwrap(), 1_797_704_700, date)
            .unwrap();
        List {
            id: "0123456789abcdef".into(),
            name: "Léa’s laptop".into(),
            children: vec![Child {
                user: "lea".into(),
                name: "Léa".into(),
                picture: None,
                rules: Rules::none(),
                used: 0,
                extra: Vec::new(),
                now: Now {
                    date: date.into(),
                    ..now()
                },
                requests,
            }],
        }
    }

    #[test]
    fn the_requests_of_the_linked_computers_wait_until_answered_here() {
        let lists = [laptop("2026-12-19")];
        let names = |waiting: &[Remote]| -> Vec<String> {
            waiting.iter().map(|r| r.asked.item.name.clone()).collect()
        };
        let waiting = waiting(&lists, &[], &now());
        assert_eq!(names(&waiting), ["scratch.mit.edu", "30"]);
        assert_eq!(waiting[1].list.name, "Léa’s laptop");
        let given = Given {
            id: waiting[0].asked.id.clone(),
            peer: "0123456789abcdef".into(),
            user: "lea".into(),
            answer: "no".into(),
            by: "Marie".into(),
            unix: 1,
        };
        assert_eq!(
            names(&super::waiting(
                &lists,
                std::slice::from_ref(&given),
                &now()
            )),
            ["30"]
        );
        // Allowed "today": for that day only, then asked again
        for (unix, waits) in [(now().midnight(), 1), (now().midnight() - 1, 2)] {
            let today = Given {
                answer: "today".into(),
                unix: u64::try_from(unix).unwrap(),
                ..given.clone()
            };
            assert_eq!(super::waiting(&lists, &[today], &now()).len(), waits);
        }
        // The same id from another computer is another request
        let other = Given {
            peer: "1111111111111111".into(),
            ..given
        };
        assert_eq!(super::waiting(&lists, &[other], &now()).len(), 2);
        // A list from yesterday: its time request ended at midnight
        let old = [laptop("2026-12-18")];
        assert_eq!(
            names(&super::waiting(&old, &[], &now())),
            ["scratch.mit.edu"]
        );
    }
}
