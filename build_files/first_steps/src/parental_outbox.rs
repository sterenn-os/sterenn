// Parental controls' service: this computer's children and their requests,
// for the linked computers (parental_links.rs), which the link service
// sends them. Written only once this computer is linked: at each request
// and answer, and every minute for the screen time.

use super::*;
use std::sync::Mutex;
use sterenn_core::parental_links::{self, Child, List};
use sterenn_core::parental_requests::Requests;

/// The screen time in the list is this old at most
const EVERY: Duration = Duration::from_secs(60);
const AVATARS: &str = "/var/lib/AccountsService/icons";

/// How long a request or an answer waits for another list to be written
/// (the service writes it at its next tick if it could not)
const OTHER_WITHIN: Duration = Duration::from_secs(5);

/// The requests last written, and when
static LAST: Mutex<Option<(String, Instant)>> = Mutex::new(None);

/// At a request or an answer
pub(super) fn write_now() {
    write(true);
}

/// At the service's tick
pub(super) fn tick() {
    write(false);
}

fn write(now_please: bool) {
    let path = parental_links::path("outbox.json");
    if parental_links::load_peers().is_empty() {
        if path.exists() {
            let _ = std::fs::remove_file(&path);
        }
        return;
    }
    let (Some(id), Some(now)) = (parental_links::this_id(), Now::date()) else {
        return;
    };
    // One list at a time, with what was written last: the service, and the
    // requests of two children
    let lock = host::file("/run/sterenn/parental-outbox.lock");
    let limit = if now_please {
        OTHER_WITHIN
    } else {
        Duration::ZERO
    };
    let Some(_lock) = parental_alone::alone(&lock, limit) else {
        return;
    };
    let children: Vec<Child> = children()
        .iter()
        .filter_map(|user| child(user, &now))
        .collect();
    let key: String = children
        .iter()
        .map(|child| format!("{} {}\n", child.user, child.requests.to_json()))
        .collect();
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if !now_please
        && last
            .as_ref()
            .is_some_and(|(was, at)| *was == key && at.elapsed() < EVERY)
    {
        return;
    }
    let list = List {
        id,
        name: parental_links::computer_name(),
        children,
    };
    match write_for(&path, &list.to_json(), 0o640, "sterenn-link", None) {
        Ok(()) => *last = Some((key, Instant::now())),
        Err(error) => eprintln!("Could not write the list for the linked computers: {error}"),
    }
}

fn child(user: &str, now: &Now) -> Option<Child> {
    let rules = Rules::load(user)?;
    let unix = u64::try_from(now.unix).unwrap_or(0);
    let mut requests = Requests::load(user);
    requests.trim(unix, &now.date);
    requests
        .answered
        .retain(|answered| answered.day == now.date);
    Some(Child {
        user: user.to_owned(),
        name: full_name(user).unwrap_or_else(|| user.to_owned()),
        picture: face(user),
        rules,
        used: parental_rules::used_now(user, now),
        extra: parental_rules::load_extra(user),
        now: now.clone(),
        requests,
    })
}

/// The account's full name, as its row shows it
fn full_name(user: &str) -> Option<String> {
    sterenn_core::parental_requests::clean_name(passwd(user, 4)?.split(',').next()?)
}

/// Which of the system's faces the account's picture is, if it is one:
/// the other computer shows the same (and nothing else crosses)
fn face(user: &str) -> Option<String> {
    let picture = std::fs::read(host::file(AVATARS).join(user)).ok()?;
    std::fs::read_dir(host::file(parental_links::FACES))
        .ok()?
        .filter_map(Result::ok)
        .filter(|file| {
            file.metadata()
                .is_ok_and(|meta| meta.len() == picture.len() as u64)
        })
        .find(|file| std::fs::read(file.path()).is_ok_and(|face| face == picture))
        .map(|file| file.file_name().to_string_lossy().into_owned())
}

#[cfg(test)]
#[path = "parental_outbox_tests.rs"]
mod tests;
