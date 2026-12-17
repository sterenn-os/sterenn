// Parental controls' service: a child asks a parent for a site or an
// application it was just refused (parental_requests.rs). The service notes
// what it refused; the child's agent tells the child, with a button to ask.
//
//   sterenn-parental-daemon ask <user> site|app <name>
//       from sterenn-parental-ask (the child, no password), only for what
//       was refused lately. Exit 20: not refused lately, 21: too many
//       requests waiting, 22: a parent said no today
//   sterenn-parental-daemon answer <user> site|app <name> today|always|no|undo [here]
//       from sterenn-parental-helper (a parent's password), or with "here"
//       from sterenn-parental-extend: allowed today on the child's screen

use super::*;
use std::sync::Mutex;
use sterenn_core::parental_news;
use sterenn_core::parental_requests::{self, Answer, Item, Refused, Requests};

/// One request or answer written at a time (two parents may answer at once)
const LOCK: &str = "/run/sterenn/parental-requests.lock";
/// Left by an answer that allows something: the service applies it at once,
/// not at its next tick (the child is waiting for the site)
const ANSWERED: &str = "/run/sterenn/parental-answered";

/// The service's wait between two ticks, shorter after an answer
pub(super) fn wait(tick: Duration) {
    static WATCH: Mutex<Option<parental_news::Watch>> = Mutex::new(None);
    let mut watch = WATCH.lock().unwrap_or_else(|e| e.into_inner());
    if watch.is_none() {
        *watch = parental_news::Watch::new();
    }
    wait_with(tick, watch.as_mut());
}

/// The same, woken by that watch of the news' folder (none: it looks for
/// an answer every second)
fn wait_with(tick: Duration, mut watch: Option<&mut parental_news::Watch>) {
    let start = Instant::now();
    while start.elapsed() < tick {
        if std::fs::remove_file(host::file(ANSWERED)).is_ok() {
            return;
        }
        let left = tick.saturating_sub(start.elapsed());
        match watch.as_mut() {
            Some(watch) => {
                watch.wait(left);
            }
            None => std::thread::sleep(left.min(Duration::from_secs(1))),
        }
    }
}

fn locked() -> Option<std::fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    let _ = std::fs::create_dir_all(host::file("/run/sterenn"));
    let file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(host::file(LOCK))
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
    parental_news::tell();
    parental_session::agent_running(uid)
}

/// The account, the item and the clock of a request or an answer
fn read(args: &[String]) -> Option<(String, u32, Item, Now)> {
    let user = args
        .first()
        .filter(|user| parental_rules::valid_user(user))?;
    if !parental_rules::config_path(user).is_file() {
        eprintln!("{user} has no parental controls.");
        return None;
    }
    let uid = uid(user)?;
    let item = Item::new(args.get(1)?, args.get(2)?)?;
    Some((user.clone(), uid, item, Now::date()?))
}

fn save(user: &str, uid: u32, requests: &Requests) -> i32 {
    match write_for(
        &parental_requests::path(user),
        &requests.to_json(),
        0o640,
        ADMINS,
        Some(uid),
    ) {
        Ok(()) => {
            parental_news::tell();
            0
        }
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
        eprintln!(
            "{user}: {} {} was not refused lately",
            item.kind.name(),
            item.name
        );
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
        eprintln!(
            "{user}: {} {} cannot be allowed here",
            item.kind.name(),
            item.name
        );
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
    let saved = save(&user, uid, &requests);
    if saved == 0 && answer != Answer::No {
        let _ = std::fs::write(host::file(ANSWERED), "");
        // (the service's wait wakes and finds it)
        parental_news::tell();
    }
    saved
}

#[cfg(test)]
#[path = "parental_asks_tests.rs"]
mod tests;
