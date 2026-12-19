// The linked computers' answers, as root (family_keys.rs). An answer names
// the request it answers by its random id, and is signed with the answer
// key of the computer it comes from; the child's computer applies it only
// if that computer is linked, the signature is right, the request still
// waits and the answer is for what was asked. Each request is answered
// once: the same answer sent again finds nothing waiting.

use super::*;
use ed25519_dalek::{Signature, Signer, VerifyingKey};
use sterenn_core::parental_links::{Given, List};
use sterenn_core::parental_requests::{Answer, Item, Kind, clean_name, valid_id};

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
/// The largest answer read from the inbox
const LARGEST: u64 = 16 * 1024;
const DAEMON: &str = "/usr/libexec/sterenn-parental-daemon";
const HELPER: &str = "/usr/libexec/sterenn-parental-helper";

/// An answer's words, checked
struct Words {
    user: String,
    item: Item,
    answer: Answer,
}

fn words(user: &str, kind: &str, name: &str, answer: &str) -> Option<Words> {
    let item = Item::new(kind, name)?;
    let answer = Answer::parse(answer)?;
    if !sterenn_core::parental_rules::valid_user(user)
        || (item.kind == Kind::Time && answer == Answer::Always)
    {
        return None;
    }
    Some(Words {
        user: user.to_owned(),
        item,
        answer,
    })
}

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
    std::fs::read_to_string(path)
        .ok()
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
        words(user, kind, name, answer),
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
            let text = std::fs::read_to_string(file.path()).ok()?;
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

/// A received answer, checked: its words, the request's id, who and which
/// computer
pub(super) struct Checked {
    words: Words,
    pub(super) id: String,
    pub(super) by: String,
    from: String,
}

/// The checks of a received answer, in order; Err says why it is dropped
pub(super) fn check(text: &str, me: &str, now: u64) -> Result<Checked, &'static str> {
    let file: Value = serde_json::from_str(text).map_err(|_| "not JSON")?;
    let body = file["signed"]["body"].as_str().ok_or("no body")?;
    let signature = file["signed"]["sig"]
        .as_str()
        .and_then(unhex::<64>)
        .ok_or("no signature")?;
    let value: Value = serde_json::from_str(body).map_err(|_| "body not JSON")?;
    if value["v"].as_u64() != Some(parental_links::VERSION) {
        return Err("another version");
    }
    if value["to"].as_str() != Some(me) {
        return Err("for another computer");
    }
    let from = value["from"].as_str().unwrap_or_default();
    // The link service says which computer it came through: the same one
    if file["peer"].as_str() != Some(from) {
        return Err("from another computer than the one that sent it");
    }
    let link = load_link(from).ok_or("from a computer not linked")?;
    let key = unhex::<32>(&link.answer_key)
        .and_then(|key| VerifyingKey::from_bytes(&key).ok())
        .ok_or("a key that is not one")?;
    key.verify_strict(
        &[SIGNED, body.as_bytes()].concat(),
        &Signature::from_bytes(&signature),
    )
    .map_err(|_| "a wrong signature")?;
    let unix = value["unix"].as_u64().ok_or("no time")?;
    if unix + OLDEST < now || unix > now + AHEAD {
        return Err("too old, or ahead of this clock");
    }
    let text = |key: &str| value[key].as_str().unwrap_or_default();
    let words =
        words(text("user"), text("kind"), text("name"), text("answer")).ok_or("not an answer")?;
    let id = text("id");
    let by = clean_name(text("by")).ok_or("no name")?;
    if !valid_id(id) {
        return Err("no request id");
    }
    Ok(Checked {
        words,
        id: id.to_owned(),
        by,
        from: link.id,
    })
}

/// A file of the inbox, read without following a link, and removed
fn take(path: &Path) -> Option<String> {
    use std::io::Read;
    const O_NOFOLLOW: i32 = 0o400_000;
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(O_NOFOLLOW)
        .open(path);
    let _ = std::fs::remove_file(path);
    let mut text = String::new();
    file.ok()?.take(LARGEST).read_to_string(&mut text).ok()?;
    Some(text)
}

/// apply: every answer of the inbox, checked, then applied
pub(super) fn apply() -> i32 {
    let Some(me) = parental_links::this_id() else {
        return 0;
    };
    let mut files: Vec<PathBuf> = std::fs::read_dir(parental_links::path("inbox"))
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|file| file.path())
        .collect();
    files.sort();
    for path in files.into_iter().take(100) {
        let Some(text) = take(&path) else {
            continue;
        };
        match check(&text, &me, unix_now()) {
            Ok(checked) => run(&checked),
            Err(why) => println!("An answer was dropped: {why}"),
        }
    }
    0
}

fn run(checked: &Checked) {
    let words = &checked.words;
    let [kind, name] = words.item.args();
    let status = host::program(DAEMON)
        .args([
            "answer",
            &words.user,
            &kind,
            &name,
            answer_word(words.answer),
        ])
        .args(["from", &checked.from, &checked.id, &checked.by])
        .status()
        .ok()
        .and_then(|status| status.code());
    match status {
        Some(0) => {}
        Some(23) => {
            println!(
                "{}: request {} was answered already",
                words.user, checked.id
            );
            return;
        }
        _ => {
            println!(
                "{}: the answer to {} could not be applied",
                words.user, checked.id
            );
            return;
        }
    }
    // For good: the helper adds it to the child's rules, as for an answer
    // given on this computer
    if words.answer == Answer::Always {
        let added = host::program(HELPER)
            .args(["allow", &words.user, &kind, &name])
            .status()
            .is_ok_and(|status| status.success());
        if !added {
            println!(
                "{}: {kind} {name} could not be added to the rules",
                words.user
            );
        }
    }
}

/// For the tests: an answer as `sign` writes it, signed by this key
#[cfg(test)]
pub(super) fn signed(key: &SigningKey, body: &Value, peer: &str) -> String {
    let body = body.to_string();
    let signature = key.sign(&[SIGNED, body.as_bytes()].concat());
    json!({"peer": peer, "signed": {"body": body, "sig": hex(&signature.to_bytes())}}).to_string()
}
