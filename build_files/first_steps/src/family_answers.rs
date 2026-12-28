// The linked computers' answers, as root (family_keys.rs). An answer names
// the request it answers by its random id, and is signed with the answer
// key of the computer it comes from. The child's computer applies it only
// if that computer is linked, the signature is right, the request still
// waits and the answer is for what was asked. Each request is answered
// once: the same answer sent again finds nothing waiting.

use super::*;
use ed25519_dalek::{Signature, Signer, VerifyingKey};
use std::process::{Command, Stdio};
use sterenn_core::family_messages::{Received, Words};
use sterenn_core::parental_links::{Given, List};
use sterenn_core::parental_requests::{Answer, clean_name, valid_id};
use sterenn_core::parental_rules::Now;

/// What a signature covers, before the answer itself
const SIGNED: &[u8] = b"sterenn-family-link answer 1\n";
/// A refusal waits this long before it leaves (the window's Undo)
const UNDO_FOR: u64 = 15;
/// An answer signed longer ago is dropped (requests wait a week at most),
/// or ahead of this computer's clock by more than this
const OLDEST: u64 = 7 * 24 * 3600;
const AHEAD: u64 = 24 * 3600;
/// The answers given here are kept for the window this long
const GIVEN_FOR: u64 = 2 * 24 * 3600;
/// The largest list of a linked computer
const LARGEST_LIST: u64 = 2 * 1024 * 1024;
/// An answer that the service could not write is given again, this often
const TRIES: u32 = 3;
const NEXT_TRY: std::time::Duration =
    std::time::Duration::from_secs(if cfg!(test) { 0 } else { 3 });
const DAEMON: &str = "/usr/libexec/sterenn-parental-daemon";
const HELPER: &str = "/usr/libexec/sterenn-parental-helper";

fn answer_word(answer: Answer) -> &'static str {
    match answer {
        Answer::Today => "today",
        Answer::Always => "always",
        Answer::No => "no",
    }
}

/// The request still waits in the list that computer sent
fn waits(peer: &str, id: &str, words: &Words) -> bool {
    let path = parental_links::path("remote").join(format!("{peer}.json"));
    read_shared(&path, LARGEST_LIST)
        .and_then(|text| List::from_json(&text))
        .is_some_and(|list| {
            list.children.iter().any(|child| {
                child.user == words.user
                    && child
                        .requests
                        .waiting_with(id)
                        .is_some_and(|asked| asked.item.same_request(&words.item))
            })
        })
}

/// answer <link id> <request id> <user> <kind> <name> <answer> <by>
pub(super) fn sign(args: &[String]) -> i32 {
    let [peer, id, user, kind, name, answer, by] = args else {
        return 2;
    };
    let (Some(link), true, Some(words), Some(by)) = (
        load_link(peer),
        valid_id(id),
        Words::new(user, kind, name, answer),
        clean_name(by),
    ) else {
        eprintln!("Not an answer to a linked computer's request");
        return 2;
    };
    if !waits(&link.id, id, &words) {
        eprintln!("That request no longer waits");
        return 23;
    }
    let (me, key) = match (this_id(), answer_key()) {
        (Ok(me), Ok(key)) => (me, key),
        (Err(error), _) | (_, Err(error)) => {
            eprintln!("No key to sign with: {error}");
            return 1;
        }
    };
    let now = unix_now();
    let message = hex(&random::<8>());
    let body = json!({
        "v": parental_links::VERSION,
        "from": me,
        "to": link.id,
        "id": id,
        "user": words.user,
        "kind": words.item.kind.name(),
        "name": words.item.name,
        "answer": answer_word(words.answer),
        "by": by,
        "unix": now,
        "msg": message,
    })
    .to_string();
    let signature = key.sign(&[SIGNED, body.as_bytes()].concat());
    let after = if words.answer == Answer::No {
        now + UNDO_FOR
    } else {
        now
    };
    let file = json!({
        "v": parental_links::VERSION,
        "msg": message,
        "request": id,
        "after": after,
        "signed": {"body": body, "sig": hex(&signature.to_bytes())},
    });
    let path = parental_links::path("send").join(format!("{}-{message}.json", link.id));
    if let Err(error) = write_file(&path, &file.to_string(), 0o640, Some("sterenn-link")) {
        eprintln!("Could not keep the answer: {error}");
        return 1;
    }
    let mut given = parental_links::load_given();
    given.retain(|given| given.unix + GIVEN_FOR > now && given.id != *id);
    given.push(Given {
        id: id.clone(),
        peer: link.id.clone(),
        user: words.user.clone(),
        answer: answer_word(words.answer).to_owned(),
        by,
        unix: now,
    });
    if let Err(error) = write_given(&given) {
        eprintln!("Could not note the answer: {error}");
    }
    println!("{message}");
    0
}

fn write_given(given: &[Given]) -> std::io::Result<()> {
    write_file(
        &parental_links::path("answered.json"),
        &parental_links::given_json(given),
        0o640,
        Some("wheel"),
    )
}

/// The answers waiting to leave, with their files
fn waiting_to_leave() -> Vec<(PathBuf, Value)> {
    std::fs::read_dir(parental_links::path("send"))
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|file| file.file_name().to_string_lossy().ends_with(".json"))
        .filter_map(|file| {
            let text = read_shared(&file.path(), parental_links::LARGEST_ANSWER as u64)?;
            Some((file.path(), serde_json::from_str(&text).ok()?))
        })
        .collect()
}

/// undo <request id>: 0 when the answer had not left yet
pub(super) fn undo(id: &str) -> i32 {
    if !valid_id(id) {
        return 2;
    }
    let mut taken = false;
    for (path, file) in waiting_to_leave() {
        if file["request"].as_str() == Some(id) && std::fs::remove_file(path).is_ok() {
            taken = true;
        }
    }
    if !taken {
        eprintln!("That answer has left already");
        return 1;
    }
    let mut given = parental_links::load_given();
    given.retain(|given| given.id != id);
    if let Err(error) = write_given(&given) {
        eprintln!("Could not note it: {error}");
    }
    0
}

/// This computer's clock, and when its day began (seconds since 1970)
#[derive(Clone, Copy)]
pub(super) struct Clock {
    pub(super) now: u64,
    pub(super) midnight: u64,
}

impl Clock {
    fn read() -> Option<Clock> {
        let now = Now::date()?;
        Some(Clock {
            now: u64::try_from(now.unix).ok()?,
            midnight: u64::try_from(now.midnight()).ok()?,
        })
    }
}

/// The checks of a received answer, in order. Err says why it is dropped
/// (tests/fuzz calls it too)
pub(super) fn check(text: &str, me: &str, clock: Clock) -> Result<Received, &'static str> {
    let received = Received::from_json(text)?;
    if received.to != me {
        return Err("for another computer");
    }
    // The link service says which computer it came through: the same one
    if received.peer != received.from {
        return Err("from another computer than the one that sent it");
    }
    let link = load_link(&received.from).ok_or("from a computer not linked")?;
    let key = unhex_exact::<32>(&link.answer_key)
        .and_then(|key| VerifyingKey::from_bytes(&key).ok())
        .ok_or("a key that is not one")?;
    key.verify_strict(
        &[SIGNED, received.body.as_bytes()].concat(),
        &Signature::from_bytes(&received.signature),
    )
    .map_err(|_| "a wrong signature")?;
    if received.unix + OLDEST < clock.now || received.unix > clock.now + AHEAD {
        return Err("too old, or ahead of this clock");
    }
    // The parent meant their own day: it asks them again on the next one
    if received.words.answer == Answer::Today && received.unix < clock.midnight {
        return Err("for today, given on an earlier day");
    }
    Ok(received)
}

/// Removes a file of the inbox, whatever the link service left there
fn remove(path: &Path) {
    if std::fs::remove_file(path).is_err()
        && let Err(error) = std::fs::remove_dir_all(path)
    {
        eprintln!("{} stays: {error}", path.display());
    }
}

/// apply: every answer of the inbox, checked, given, then removed
pub(super) fn apply() -> i32 {
    let Some(clock) = Clock::read() else {
        eprintln!("The time could not be read");
        return 1;
    };
    // (never linked: an answer is for no one here)
    let me = parental_links::this_id().unwrap_or_default();
    let mut files: Vec<PathBuf> = std::fs::read_dir(parental_links::path("inbox"))
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        // (hidden: the link service is still writing it)
        .filter(|file| !file.file_name().to_string_lossy().starts_with('.'))
        .map(|file| file.path())
        .collect();
    files.sort();
    for path in files.into_iter().take(parental_links::MOST_ANSWERS) {
        match read_shared(&path, parental_links::LARGEST_ANSWER as u64)
            .ok_or("not a plain file, or too large")
            .and_then(|text| check(&text, &me, clock))
        {
            Ok(received) => give(&received),
            Err(why) => println!("An answer was dropped: {why}"),
        }
        remove(&path);
    }
    0
}

/// Runs a program with a line on its standard input: what it exits with
fn run_with(program: &mut Command, line: &str) -> Option<i32> {
    let mut child = program.stdin(Stdio::piped()).spawn().ok()?;
    if let Some(mut input) = child.stdin.take() {
        // (one that ended already has said why)
        let _ = input.write_all(line.as_bytes());
    }
    child.wait().ok()?.code()
}

/// Gives a checked answer. One that the service could not write (the disk
/// is full) is tried again, then dropped: the request still waits
fn give(received: &Received) {
    let words = &received.words;
    let [kind, name] = words.item.args();
    let id = &received.id;
    let user = &words.user;
    let line = words.item.line();
    let service = || {
        let mut service = host::program(DAEMON);
        service
            .args(["answer", user, &kind, &name, answer_word(words.answer)])
            .args(["from", &received.from, id, &received.by]);
        run_with(&mut service, &line)
    };
    let mut status = service();
    for _ in 1..TRIES {
        if matches!(status, Some(0 | 2 | 23 | 24)) {
            break;
        }
        std::thread::sleep(NEXT_TRY);
        status = service();
    }
    match status {
        Some(0) => {}
        Some(23) => {
            println!("{user}: request {id} was answered already");
            return;
        }
        // (the child is not told, the request still waits)
        Some(24) => {
            println!("{user}: no room for one more site, {id} still waits");
            return;
        }
        _ => {
            println!("{user}: the answer to {id} could not be applied");
            return;
        }
    }
    // For good: the helper adds it to the child's rules, as for an answer
    // given on this computer
    if words.answer == Answer::Always {
        let mut helper = host::program(HELPER);
        helper.args(["allow", user, &kind, &name]);
        if run_with(&mut helper, &line) != Some(0) {
            println!("{user}: one {kind} could not be added to the rules");
        }
    }
}

#[cfg(test)]
#[path = "family_answers_tests.rs"]
mod tests;
