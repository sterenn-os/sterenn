// Linking two computers with a code (sterenn-family-keys link), as root.
// The first computer where a parent chooses Link… shows a 6-digit code for
// 10 minutes. On the second, the parent types it. Both run CPace on that
// code (family_cpace.rs), each saying who it is (link id, name, link key,
// answer key): only the same code gives the same key, which the tags that
// follow prove. One try per code. The link service relays the messages.
//
// With the window (through sterenn-parental-helper and pkexec), a line each
// way: it prints "found <name>" for each computer that shows a code and
// reads the code typed, or "show" to show one here instead, or it prints
// "code <digits>". Then "linked <name>", "wrong", "expired" or "failed".
// The window closing its end (end of the standard input) cancels.

use super::family_cpace::Party;
use super::*;
use std::io::{BufRead, Read};
use std::os::unix::net::UnixStream;
use std::sync::mpsc::{Receiver, RecvTimeoutError, TryRecvError};
use std::time::{Duration, Instant};
use sterenn_core::family_messages::About;
use sterenn_core::parental_requests::clean_name;

const CONTROL: &str = "/run/sterenn-family-link/control";
/// What the two programs are, bound to the key
const CHANNEL: &[u8] = b"sterenn-family-link pairing 1";
/// How long a code shows, and how long each step of a run waits
const CODE_FOR: Duration = Duration::from_secs(10 * 60);
const STEP: Duration = Duration::from_secs(30);
/// The same with one of several computers found: another one may be the
/// one that answers
const SHORT_STEP: Duration = Duration::from_secs(8);
/// The computers showing a code that are tried, at most: anything on the
/// network can say it shows one
const MOST_FOUND: usize = 6;
/// How long the link service has to start, and to tell a computer that it
/// is no longer linked
const STARTS_IN: Duration = Duration::from_secs(15);
const TOLD_IN: Duration = Duration::from_secs(6);

/// How a run ends
#[derive(Debug, PartialEq)]
enum End {
    Linked(String),
    Wrong,
    Expired,
    Failed,
    Cancelled,
}

/// The window's lines, read on a thread of their own. None once it closed
/// its end
fn window_lines() -> Receiver<Option<String>> {
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let stdin = std::io::stdin();
        for line in stdin.lock().lines() {
            match line {
                Ok(line) => {
                    if send.send(Some(line)).is_err() {
                        return;
                    }
                }
                Err(_) => break,
            }
        }
        let _ = send.send(None);
    });
    receive
}

/// The control socket, a JSON message a line
struct Control {
    stream: UnixStream,
    buffer: Vec<u8>,
}

impl Control {
    /// Waits for the service this long (just started by the helper, its
    /// socket comes within a second)
    fn connect(wait: Duration) -> Option<Control> {
        let start = Instant::now();
        loop {
            if let Ok(stream) = UnixStream::connect(host::file(CONTROL)) {
                stream
                    .set_read_timeout(Some(Duration::from_millis(250)))
                    .ok()?;
                return Some(Control {
                    stream,
                    buffer: Vec::new(),
                });
            }
            if start.elapsed() >= wait {
                return None;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }

    fn send(&mut self, message: &Value) -> bool {
        let line = format!("{message}\n");
        self.stream.write_all(line.as_bytes()).is_ok()
    }

    fn send_data(&mut self, data: &Value) -> bool {
        self.send(&json!({"data": hex(data.to_string().as_bytes())}))
    }

    /// The next message, waiting `wait` at most. Err(true) when the window
    /// closed, Err(false) when the time is up or the service went
    fn next(&mut self, wait: Duration, window: &Receiver<Option<String>>) -> Result<Value, bool> {
        let start = Instant::now();
        loop {
            if let Some(end) = self.buffer.iter().position(|b| *b == b'\n') {
                let line: Vec<u8> = self.buffer.drain(..=end).collect();
                return serde_json::from_slice(&line).map_err(|_| false);
            }
            if let Ok(None) | Err(TryRecvError::Disconnected) = window.try_recv() {
                return Err(true);
            }
            if start.elapsed() > wait {
                return Err(false);
            }
            let mut chunk = [0u8; 4096];
            match self.stream.read(&mut chunk) {
                Ok(0) => return Err(false),
                Ok(read) => {
                    self.buffer.extend_from_slice(&chunk[..read]);
                    if self.buffer.len() > 256 * 1024 {
                        return Err(false);
                    }
                }
                Err(error)
                    if matches!(
                        error.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) => {}
                Err(_) => return Err(false),
            }
        }
    }

    /// The next message the other computer sent
    fn next_data(
        &mut self,
        wait: Duration,
        window: &Receiver<Option<String>>,
    ) -> Result<Value, End> {
        let message = self
            .next(wait, window)
            .map_err(|closed| if closed { End::Cancelled } else { End::Failed })?;
        let bytes = message["data"]
            .as_str()
            .and_then(unhex)
            .ok_or(End::Failed)?;
        let data: Value = serde_json::from_slice(&bytes).map_err(|_| End::Failed)?;
        if data["wrong"].as_bool() == Some(true) {
            return Err(End::Wrong);
        }
        Ok(data)
    }
}

/// What this computer says of itself in a run
fn about_me(me: &str, key: &SigningKey) -> Option<String> {
    let link_key = read_shared(&parental_links::path("service/link.pub"), 1024)?;
    let link_key = link_key.trim();
    parental_links::valid_key(link_key).then(|| {
        json!({
            "id": me,
            "name": parental_links::computer_name(),
            "link_key": link_key,
            "answer_key": hex(key.verifying_key().as_bytes()),
        })
        .to_string()
    })
}

/// The other computer, as it said it in the run
fn about_them(words: &str, me: &str) -> Option<Link> {
    let about = About::from_json(words).filter(|about| about.id != me)?;
    // (a key that is no point of the curve could never check a signature)
    VerifyingKey::from_bytes(&unhex_exact::<32>(&about.answer_key)?).ok()?;
    Some(Link {
        id: about.id,
        name: about.name,
        link_key: about.link_key,
        answer_key: about.answer_key,
        linked: unix_now(),
    })
}

use ed25519_dalek::VerifyingKey;

fn bytes(value: &Value) -> Option<Vec<u8>> {
    unhex(value.as_str()?)
}

/// A 6-digit code, each as likely
fn new_code() -> String {
    loop {
        let value = u32::from_le_bytes(random::<4>());
        // (no value of the last, incomplete million)
        if value < u32::MAX - u32::MAX % 1_000_000 {
            return format!("{:06}", value % 1_000_000);
        }
    }
}

/// The joining side: sends first, checks the other's tag, then sends its
/// own. The other side answers at once: `wait` for each message.
fn join(
    control: &mut Control,
    window: &Receiver<Option<String>>,
    wait: Duration,
    code: &str,
    sid: &[u8],
    me: &str,
    about: &str,
) -> End {
    let party = Party::new(
        code.as_bytes(),
        CHANNEL,
        sid,
        about.as_bytes(),
        random(),
        true,
    );
    if !control.send_data(&json!({"y": hex(&party.point), "ad": about})) {
        return End::Failed;
    }
    let reply = match control.next_data(wait, window) {
        Ok(reply) => reply,
        Err(end) => return end,
    };
    let (Some(point), Some(theirs), Some(tag)) = (
        bytes(&reply["y"]),
        reply["ad"].as_str(),
        bytes(&reply["tag"]),
    ) else {
        return End::Failed;
    };
    let keys = match party.finish(&point, theirs.as_bytes()) {
        Some(keys) if keys.check(&tag) => keys,
        _ => {
            control.send_data(&json!({"wrong": true}));
            return End::Wrong;
        }
    };
    if !control.send_data(&json!({"tag": hex(&keys.tag())})) {
        return End::Failed;
    }
    match control.next_data(wait, window) {
        Ok(done) if done["done"].as_bool() == Some(true) => keep(theirs, me),
        Ok(_) => End::Failed,
        Err(end) => end,
    }
}

/// The showing side: answers, then checks the joining side's tag
fn show(
    control: &mut Control,
    window: &Receiver<Option<String>>,
    code: &str,
    sid: &[u8],
    me: &str,
    about: &str,
) -> End {
    let first = match control.next_data(STEP, window) {
        Ok(first) => first,
        Err(end) => return end,
    };
    let (Some(point), Some(theirs)) = (bytes(&first["y"]), first["ad"].as_str()) else {
        return End::Failed;
    };
    let party = Party::new(
        code.as_bytes(),
        CHANNEL,
        sid,
        about.as_bytes(),
        random(),
        false,
    );
    let Some(keys) = party.finish(&point, theirs.as_bytes()) else {
        control.send_data(&json!({"wrong": true}));
        return End::Wrong;
    };
    let reply = json!({"y": hex(&party.point), "ad": about, "tag": hex(&keys.tag())});
    if !control.send_data(&reply) {
        return End::Failed;
    }
    let tag = match control.next_data(STEP, window) {
        Ok(answer) => bytes(&answer["tag"]),
        Err(end) => return end,
    };
    if !tag.is_some_and(|tag| keys.check(&tag)) {
        control.send_data(&json!({"wrong": true}));
        return End::Wrong;
    }
    let end = keep(theirs, me);
    // Not told, the other computer keeps nothing: nor does this one
    if matches!(end, End::Linked(_)) && !control.send_data(&json!({"done": true})) {
        if let Some(link) = about_them(theirs, me)
            && let Err(error) = forget(&link.id)
        {
            eprintln!("Could not forget {}: {error}", link.name);
        }
        return End::Failed;
    }
    end
}

/// The other computer, kept once the run proved it typed or showed the code
fn keep(theirs: &str, me: &str) -> End {
    let Some(link) = about_them(theirs, me) else {
        return End::Failed;
    };
    match save_link(&link) {
        Ok(()) => End::Linked(link.name),
        Err(error) => {
            eprintln!("Could not keep the linked computer: {error}");
            End::Failed
        }
    }
}

fn say(line: &str) {
    let mut out = std::io::stdout();
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}

/// link: finds a computer showing a code, or shows one
pub(super) fn link() -> i32 {
    let window = window_lines();
    let end = run(&window);
    match &end {
        End::Linked(name) => say(&format!("linked {name}")),
        End::Wrong => say("wrong"),
        End::Expired => say("expired"),
        End::Failed => say("failed"),
        End::Cancelled => {}
    }
    match end {
        End::Linked(_) => 0,
        End::Wrong => 3,
        End::Expired => 4,
        End::Cancelled => 5,
        End::Failed => 1,
    }
}

fn run(window: &Receiver<Option<String>>) -> End {
    let (Ok(me), Ok(key)) = (this_id(), answer_key()) else {
        return End::Failed;
    };
    let Some(mut control) = Control::connect(STARTS_IN) else {
        eprintln!("The link service does not answer");
        return End::Failed;
    };
    // (the service writes its key as it starts)
    let start = Instant::now();
    let about = loop {
        if let Some(about) = about_me(&me, &key) {
            break about;
        }
        if start.elapsed() > Duration::from_secs(10) {
            eprintln!("The link service has no key");
            return End::Failed;
        }
        std::thread::sleep(Duration::from_millis(200));
    };
    if !control.send(&json!({"op": "find"})) {
        return End::Failed;
    }
    let found = match control.next(Duration::from_secs(10), window) {
        Ok(found) => found,
        Err(true) => return End::Cancelled,
        Err(false) => return End::Failed,
    };
    let waiting: Vec<(String, String)> = found["list"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let session = entry["session"]
                .as_str()
                .filter(|session| session.len() == 32)?;
            Some((session.to_owned(), clean_name(entry["name"].as_str()?)?))
        })
        .take(MOST_FOUND)
        .collect();
    if waiting.is_empty() {
        return show_code(&mut control, window, &me, &about);
    }
    for (_, name) in &waiting {
        say(&format!("found {name}"));
    }
    let typed = match window.recv_timeout(CODE_FOR) {
        Ok(Some(typed)) => typed,
        Ok(None) | Err(RecvTimeoutError::Disconnected) => return End::Cancelled,
        Err(RecvTimeoutError::Timeout) => return End::Expired,
    };
    if typed == "show" {
        return show_code(&mut control, window, &me, &about);
    }
    let code: String = typed.chars().filter(char::is_ascii_digit).collect();
    if code.len() != 6 {
        return End::Wrong;
    }
    drop(control);
    join_one_of(window, &waiting, &code, &me, &about)
}

/// The code typed, tried with each computer found: only the one that shows
/// it can prove it. Wrong when one of them said so, else failed.
fn join_one_of(
    window: &Receiver<Option<String>>,
    found: &[(String, String)],
    code: &str,
    me: &str,
    about: &str,
) -> End {
    let wait = if found.len() == 1 { STEP } else { SHORT_STEP };
    let mut last = End::Failed;
    for (session, name) in found {
        match join_found(window, wait, session, code, me, about) {
            End::Failed => eprintln!("“{name}” could not be linked"),
            End::Wrong => last = End::Wrong,
            end => return end,
        }
    }
    last
}

/// One run, on a connection of its own to the link service
fn join_found(
    window: &Receiver<Option<String>>,
    wait: Duration,
    session: &str,
    code: &str,
    me: &str,
    about: &str,
) -> End {
    let Some(mut control) = Control::connect(STARTS_IN) else {
        return End::Failed;
    };
    if !control.send(&json!({"op": "join", "session": session})) {
        return End::Failed;
    }
    // (the service gives a computer that does not answer 15 s)
    match control.next(STEP, window) {
        Ok(reply) if reply["op"] == "peer" => {}
        Ok(_) | Err(false) => return End::Failed,
        Err(true) => return End::Cancelled,
    }
    let Some(sid) = unhex(session) else {
        return End::Failed;
    };
    join(&mut control, window, wait, code, &sid, me, about)
}

/// Tells a computer just forgotten, if it can be reached now, so that its
/// parents see it: the link service may stop right after
pub(super) fn tell_unlinked(link: &Link) {
    let Some(mut control) = Control::connect(Duration::ZERO) else {
        return;
    };
    let (_open, nobody) = std::sync::mpsc::channel();
    if control.send(&json!({"op": "bye", "id": link.id, "link_key": link.link_key})) {
        let _ = control.next(TOLD_IN, &nobody);
    }
}

fn show_code(
    control: &mut Control,
    window: &Receiver<Option<String>>,
    me: &str,
    about: &str,
) -> End {
    let code = new_code();
    let sid = random::<16>();
    let message =
        json!({"op": "show", "name": parental_links::computer_name(), "session": hex(&sid)});
    if !control.send(&message) {
        return End::Failed;
    }
    say(&format!("code {code}"));
    match control.next(CODE_FOR, window) {
        Ok(reply) if reply["op"] == "peer" => {}
        Ok(_) => return End::Failed,
        Err(true) => return End::Cancelled,
        Err(false) => return End::Expired,
    }
    show(control, window, &code, &sid, me, about)
}

#[cfg(test)]
#[path = "family_pairing_tests.rs"]
mod tests;
