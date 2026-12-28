// Parental controls' service: a child asks a parent for a site or an
// application it was just refused, or for more time (parental_requests.rs).
//
//   ask <user> site|app|time <name>    from sterenn-parental-ask (no
//       password): only what was refused lately, or time with a limit or a
//       bedtime. Exit 20: cannot be asked for, 21: too many waiting, 22: a
//       parent said no today
//   answer <user> <kind> <name> today|always|no|undo [here]    from the
//       helpers. "here": allowed today on the child's screen
//   answer <user> <kind> <name> today|always|no from <link> <request> <by>
//       from sterenn-family-keys. 23: that request no longer waits, 24: the
//       allowed sites are full. "-" as a name: read on the standard input

use super::*;
use std::sync::Mutex;
use sterenn_core::parental_news;
use sterenn_core::parental_requests::{self, Answer, Item, Kind, Refused, Requests, Who};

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

/// How long a request or an answer waits for another one to be written
const OTHER_WITHIN: Duration = Duration::from_secs(10);

/// One request or answer of a child written at a time (two parents may
/// answer at once), without a wait for those of another child
fn locked(user: &str, limit: Duration) -> Option<std::fs::File> {
    let path = host::file(&format!("/run/sterenn/parental-requests-{user}.lock"));
    let lock = parental_alone::alone(&path, limit);
    if lock.is_none() {
        eprintln!("{user}: another request or answer is still being written");
    }
    lock
}

/// Notes what was refused to a child, so that it can be asked for: true
/// when the session's agent tells the child (with "Ask a parent"), false
/// when the caller must (it could not be noted). Only the service writes
/// this list, for its sites and its applications in turn
pub(super) fn note(user: &str, uid: u32, item: Item, unix: u64) -> bool {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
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
    let item = Item::read(args.get(1)?, args.get(2)?)?;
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

/// More time can be asked for with a screen time limit or a bedtime
fn time_rules(user: &str) -> bool {
    Rules::load(user).is_some_and(|rules| rules.limit_enabled || rules.bedtime_enabled)
}

pub(super) fn ask(args: &[String]) -> i32 {
    let Some((user, uid, item, now)) = read(args) else {
        eprintln!("Usage: sterenn-parental-daemon ask <user> site|app|time <name>");
        return 2;
    };
    let Some(_lock) = locked(&user, OTHER_WITHIN) else {
        return 1;
    };
    let unix = u64::try_from(now.unix).unwrap_or(0);
    let can_ask = match item.kind {
        Kind::Time => time_rules(&user),
        _ => askable(&user, &item, unix),
    };
    if !can_ask {
        eprintln!(
            "{user}: {} {} cannot be asked for now",
            item.kind.name(),
            item.name
        );
        return 20;
    }
    let mut requests = Requests::load(&user);
    requests.trim(unix, &now.date);
    match requests.ask(item.clone(), unix, &now.date) {
        Ok(new) => {
            if new {
                // (not what for: the journal outlives the account)
                println!("{user} asks for one {}", item.kind.name());
            }
            let saved = save(&user, uid, &requests);
            parental_outbox::write_now();
            saved
        }
        Err(Refused::Full) => 21,
        Err(Refused::NoToday) => 22,
    }
}

/// "from <link id> <request id> <by>": a linked computer's answer
fn remote(args: &[String]) -> Option<(String, Who)> {
    let from = args.get(1).filter(|id| parental_links::valid_id(id))?;
    let id = args.get(2).filter(|id| parental_requests::valid_id(id))?;
    let by = parental_requests::clean_name(args.get(3)?)?;
    (args.first()? == "from" && args.len() == 4).then(|| {
        (
            id.clone(),
            Who {
                by,
                from: from.clone(),
            },
        )
    })
}

/// More time given in answer: added to the account's grants as
/// sterenn-parental-extend adds them (the last two days kept)
fn give_time(user: &str, uid: u32, item: &Item, now: &Now) -> bool {
    let Some(time) = item.as_time() else {
        return false;
    };
    let path = parental_rules::extra_path(user);
    let old = std::fs::read_to_string(&path).unwrap_or_default();
    let mut text: String = old
        .lines()
        .filter(|line| {
            line.split_whitespace()
                .next()
                .and_then(|at| at.parse::<i64>().ok())
                .is_some_and(|at| at >= now.unix - 2 * 86_400 && at <= now.unix)
        })
        .map(|line| format!("{line}\n"))
        .collect();
    text.push_str(&format!("{} {} {}\n", now.unix, time.grant(), now.date));
    write_for(&path, &text, 0o640, ADMINS, Some(uid))
        .map_err(|error| eprintln!("{user}: could not give the time: {error}"))
        .is_ok()
}

pub(super) fn answer(args: &[String]) -> i32 {
    let usage = || {
        eprintln!(
            "Usage: sterenn-parental-daemon answer <user> site|app|time <name> today|always|no|undo [here | from <link id> <request id> <by>]"
        );
        2
    };
    let Some((user, uid, item, now)) = read(args) else {
        return usage();
    };
    let (here, from) = match args.get(4).map(String::as_str) {
        None => (false, None),
        Some("here") if args.len() == 5 => (true, None),
        Some("from") => match remote(&args[4..]) {
            Some(from) => (false, Some(from)),
            None => return usage(),
        },
        Some(_) => return usage(),
    };
    let word = args.get(3).map_or("", String::as_str);
    let Some(_lock) = locked(&user, OTHER_WITHIN) else {
        return 1;
    };
    let unix = u64::try_from(now.unix).unwrap_or(0);
    let mut requests = Requests::load(&user);
    requests.trim(unix, &now.date);
    if word == "undo" {
        if here || from.is_some() || !requests.take_back(&item, &now.date) {
            return 1;
        }
        let saved = save(&user, uid, &requests);
        parental_outbox::write_now();
        return saved;
    }
    let Some(answer) = Answer::parse(word) else {
        return usage();
    };
    // On the child's screen: only today, and only what it was refused. Time
    // is never given for good
    let refused = match item.kind {
        Kind::Time => answer == Answer::Always || (here && answer != Answer::Today),
        _ => here && (answer != Answer::Today || !askable(&user, &item, unix)),
    };
    if refused {
        eprintln!(
            "{user}: {} {} cannot be allowed this way",
            item.kind.name(),
            item.name
        );
        return 1;
    }
    // (the helper has added it already for an answer given here)
    if item.kind == Kind::Site
        && answer == Answer::Always
        && !Rules::load(&user).is_some_and(|rules| parental_sites::takes(&rules, &item.name))
    {
        eprintln!("{user}: no more sites can be allowed");
        return 24;
    }
    match from {
        Some((id, who)) => {
            let by = who.by.clone();
            if !requests.answer_from(&id, item.clone(), answer, who, unix, &now.date) {
                eprintln!("{user}: request {id} no longer waits");
                return 23;
            }
            println!("{user}: answered from a linked computer by {by}");
        }
        // Time given on the child's screen (sterenn-parental-extend wrote
        // it): the request that waited, if any, is answered
        None if here && item.kind == Kind::Time => {
            if !requests
                .waiting
                .iter()
                .any(|asked| asked.item.kind == Kind::Time)
            {
                return 0;
            }
            requests.answer(item.clone(), answer, here, unix, &now.date);
        }
        None => requests.answer(item.clone(), answer, here, unix, &now.date),
    }
    println!(
        "{user}: one {} {}",
        item.kind.name(),
        match answer {
            Answer::Today => "allowed today",
            Answer::Always => "allowed",
            Answer::No => "refused",
        }
    );
    // The time first: the child is told once both are written
    if item.kind == Kind::Time
        && answer == Answer::Today
        && !here
        && !give_time(&user, uid, &item, &now)
    {
        return 1;
    }
    let saved = save(&user, uid, &requests);
    parental_outbox::write_now();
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
