// Linking two computers with a code (sterenn-family-keys link), as root.
// The first computer where a parent chooses Link… shows a 6-digit code for
// 10 minutes; on the second, the parent types it. Both run CPace with that
// code (family_cpace.rs): each says who it is (its link id, name, link key
// and answer key) and both get the same key only with the same code and
// the same words; the tags that follow prove it. One try per code: a wrong
// code ends the run on both screens.
//
// The link service (family_link.rs) does the network: root talks to it on
// its control socket, a JSON message a line, and it relays the run's
// messages ({"data": hex}) to the other computer's service and back.
//
// With the window (through sterenn-parental-helper and pkexec), a line
// each way: it prints "found <name>" and reads the code typed, or prints
// "code <digits>"; then "linked <name>", "wrong", "expired" or "failed".
// The window closing its end (end of the standard input) cancels.

use super::*;
use crate::family_cpace::Party;
use std::io::{BufRead, Read};
use std::os::unix::net::UnixStream;
use std::sync::mpsc::{Receiver, RecvTimeoutError, TryRecvError};
use std::time::{Duration, Instant};
use sterenn_core::parental_requests::clean_name;

const CONTROL: &str = "/run/sterenn-family-link/control";
/// What the two programs are, bound to the key
const CHANNEL: &[u8] = b"sterenn-family-link pairing 1";
/// How long a code shows, and how long each step of a run waits
const CODE_FOR: Duration = Duration::from_secs(10 * 60);
const STEP: Duration = Duration::from_secs(30);

/// How a run ends
#[derive(Debug, PartialEq)]
enum End {
    Linked(String),
    Wrong,
    Expired,
    Failed,
    Cancelled,
}

/// The window's lines, read on a thread of their own; None once it closed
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
    fn connect() -> Option<Control> {
        let start = Instant::now();
        // (just started by the helper: its socket comes within a second)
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
            if start.elapsed() > Duration::from_secs(15) {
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

    /// The next message, waiting `wait` at most; Err(true) when the window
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
    fn next_data(&mut self, window: &Receiver<Option<String>>) -> Result<Value, End> {
        let message = self
            .next(STEP, window)
            .map_err(|closed| if closed { End::Cancelled } else { End::Failed })?;
        let bytes = message["data"]
            .as_str()
            .and_then(|data| {
                (0..data.len())
                    .step_by(2)
                    .map(|i| u8::from_str_radix(data.get(i..i + 2)?, 16).ok())
                    .collect::<Option<Vec<u8>>>()
            })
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
    let link_key = std::fs::read_to_string(parental_links::path("service/link.pub")).ok()?;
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
pub(super) fn about_them(words: &str, me: &str) -> Option<Link> {
    let value: Value = serde_json::from_str(words).ok()?;
    let text = |key: &str| value[key].as_str().map(str::to_owned);
    let answer_key = text("answer_key").filter(|key| parental_links::valid_key(key))?;
    // (a key that is no point of the curve could never check a signature)
    VerifyingKey::from_bytes(&unhex::<32>(&answer_key)?).ok()?;
    Some(Link {
        id: text("id").filter(|id| parental_links::valid_id(id) && id != me)?,
        name: clean_name(&text("name")?)?,
        link_key: text("link_key").filter(|key| parental_links::valid_key(key))?,
        answer_key,
        linked: unix_now(),
    })
}

use ed25519_dalek::VerifyingKey;

fn bytes(value: &Value) -> Option<Vec<u8>> {
    let text = value.as_str()?;
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok())
        .collect()
}

/// A 6-digit code, each as likely
pub(super) fn new_code() -> String {
    loop {
        let value = u32::from_le_bytes(random::<4>());
        // (no value of the last, incomplete million)
        if value < u32::MAX - u32::MAX % 1_000_000 {
            return format!("{:06}", value % 1_000_000);
        }
    }
}

/// The joining side: sends first, checks the other's tag, then sends its own
fn join(
    control: &mut Control,
    window: &Receiver<Option<String>>,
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
    let reply = match control.next_data(window) {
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
    match control.next_data(window) {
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
    let first = match control.next_data(window) {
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
    let tag = match control.next_data(window) {
        Ok(answer) => bytes(&answer["tag"]),
        Err(end) => return end,
    };
    if !tag.is_some_and(|tag| keys.check(&tag)) {
        control.send_data(&json!({"wrong": true}));
        return End::Wrong;
    }
    let end = keep(theirs, me);
    if matches!(end, End::Linked(_)) {
        control.send_data(&json!({"done": true}));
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
    let Some(mut control) = Control::connect() else {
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
    let waiting = found["list"].as_array().and_then(|list| {
        list.iter().find_map(|entry| {
            let session = entry["session"]
                .as_str()
                .filter(|session| session.len() == 32)?;
            Some((session.to_owned(), clean_name(entry["name"].as_str()?)?))
        })
    });
    match waiting {
        Some((session, name)) => join_found(&mut control, window, &session, &name, &me, &about),
        None => show_code(&mut control, window, &me, &about),
    }
}

fn join_found(
    control: &mut Control,
    window: &Receiver<Option<String>>,
    session: &str,
    name: &str,
    me: &str,
    about: &str,
) -> End {
    say(&format!("found {name}"));
    let code = match window.recv_timeout(CODE_FOR) {
        Ok(Some(code)) => code
            .chars()
            .filter(char::is_ascii_digit)
            .collect::<String>(),
        Ok(None) | Err(RecvTimeoutError::Disconnected) => return End::Cancelled,
        Err(RecvTimeoutError::Timeout) => return End::Expired,
    };
    if code.len() != 6 {
        return End::Wrong;
    }
    if !control.send(&json!({"op": "join", "session": session})) {
        return End::Failed;
    }
    match control.next(STEP, window) {
        Ok(reply) if reply["op"] == "peer" => {}
        Ok(_) | Err(false) => return End::Failed,
        Err(true) => return End::Cancelled,
    }
    let Some(sid) = bytes(&json!(session)) else {
        return End::Failed;
    };
    join(control, window, &code, &sid, me, about)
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
