// Parental controls' service: a child asks a parent for a site or an
// application it was just refused (parental_requests.rs). The service notes
// what it refused, and the agent of the child's session tells the child,
// with a button to ask; without the agent it tells the child itself, as
// before. The requests and the answers come through the helpers:
//
//   sterenn-parental-daemon ask <user> site|app <name>
//       from sterenn-parental-ask (the child, without a password): only
//       what was refused lately. Exit 20: not refused lately, 21: too many
//       requests waiting, 22: a parent said no today
//   sterenn-parental-daemon answer <user> site|app <name> today|always|no|undo [here]
//       from sterenn-parental-helper (a parent's password), or from
//       sterenn-parental-extend with "here": allowed today on the child's
//       own screen, with the parental code or a parent's password, only
//       what was refused lately

use super::*;
use sterenn_core::parental_requests::{self, Answer, Item, Refused, Requests};

/// One request or answer written at a time (two parents may answer at once)
const LOCK: &str = "/run/sterenn/parental-requests.lock";

fn locked() -> Option<std::fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    let _ = std::fs::create_dir_all("/run/sterenn");
    let file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(LOCK)
        .ok()?;
    file.lock().ok()?;
    Some(file)
}

/// Notes what was refused to a child, so that it can be asked for: true
/// when the session's agent tells the child (with "Ask a parent"), false
/// when the caller must
pub(super) fn note(user: &str, uid: u32, item: Item, unix: u64) -> bool {
    let _lock = locked();
    let mut blocked = parental_requests::load_blocked(user);
    parental_requests::note_blocked(&mut blocked, item, unix);
    let path = parental_requests::blocked_path(user);
    if let Err(error) = write_for(
        &path,
        &parental_requests::blocked_json(&blocked),
        0o640,
        ADMINS,
        Some(uid),
    ) {
        eprintln!("{user}: could not note what was refused: {error}");
        return false;
    }
    parental_session::agent_running(uid)
}

/// The account, the item and the clock of a request or an answer
fn read(args: &[String]) -> Option<(String, u32, Item, Now)> {
    let user = args.first().filter(|user| parental_rules::valid_user(user))?;
    if !parental_rules::config_path(user).is_file() {
        eprintln!("{user} has no parental controls.");
        return None;
    }
    let uid = uid(user)?;
    let item = Item::new(args.get(1)?, args.get(2)?)?;
    Some((user.clone(), uid, item, Now::read()?))
}

fn save(user: &str, uid: u32, requests: &Requests) -> i32 {
    match write_for(
        &parental_requests::path(user),
        &requests.to_json(),
        0o640,
        ADMINS,
        Some(uid),
    ) {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("{user}: could not keep the request: {error}");
            1
        }
    }
}

fn askable(user: &str, item: &Item, unix: u64) -> bool {
    parental_requests::askable(&parental_requests::load_blocked(user), item, unix)
}

pub(super) fn ask(args: &[String]) -> i32 {
    let Some((user, uid, item, now)) = read(args) else {
        eprintln!("Usage: sterenn-parental-daemon ask <user> site|app <name>");
        return 2;
    };
    let _lock = locked();
    let unix = u64::try_from(now.unix).unwrap_or(0);
    if !askable(&user, &item, unix) {
        eprintln!("{user}: {} {} was not refused lately", item.kind.name(), item.name);
        return 20;
    }
    let mut requests = Requests::load(&user);
    requests.trim(unix);
    match requests.ask(item.clone(), unix, &now.date) {
        Ok(new) => {
            if new {
                println!("{user} asks for {} {}", item.kind.name(), item.name);
            }
            save(&user, uid, &requests)
        }
        Err(Refused::Full) => 21,
        Err(Refused::NoToday) => 22,
    }
}

pub(super) fn answer(args: &[String]) -> i32 {
    let usage = || {
        eprintln!(
            "Usage: sterenn-parental-daemon answer <user> site|app <name> today|always|no|undo [here]"
        );
        2
    };
    let Some((user, uid, item, now)) = read(args) else {
        return usage();
    };
    let here = match args.get(4).map(String::as_str) {
        None => false,
        Some("here") => true,
        Some(_) => return usage(),
    };
    let word = args.get(3).map_or("", String::as_str);
    let _lock = locked();
    let unix = u64::try_from(now.unix).unwrap_or(0);
    let mut requests = Requests::load(&user);
    requests.trim(unix);
    if word == "undo" {
        if here || !requests.take_back(&item, &now.date) {
            return 1;
        }
        return save(&user, uid, &requests);
    }
    let Some(answer) = Answer::parse(word) else {
        return usage();
    };
    // On the child's screen: only today, and only what it was refused
    if here && (answer != Answer::Today || !askable(&user, &item, unix)) {
        eprintln!("{user}: {} {} cannot be allowed here", item.kind.name(), item.name);
        return 1;
    }
    requests.answer(item.clone(), answer, here, unix, &now.date);
    println!(
        "{user}: {} {} {}",
        item.kind.name(),
        item.name,
        match answer {
            Answer::Today => "allowed today",
            Answer::Always => "allowed",
            Answer::No => "refused",
        }
    );
    save(&user, uid, &requests)
}

/// A child's rules with what was allowed today (read only when something
/// was: the applications check reads the rules every 2 s)
pub(super) fn with_grants(user: &str, rules: Rules) -> Rules {
    let requests = Requests::load(user);
    if requests.answered.is_empty() {
        return rules;
    }
    match Now::read() {
        Some(now) => requests.with_grants(rules, &now.date),
        None => rules,
    }
}
