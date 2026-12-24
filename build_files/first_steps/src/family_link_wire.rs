// What two link services say to each other, once TLS proved who is who:
// JSON messages, each after its length (4 bytes, big endian). On each
// connection both sides send at once, in any order:
//
//   {"t": "hello", "v": 1, "id": <link id>, "name": <computer's name>}
//   {"t": "list", "list": {...}}, {"t": "answer", "msg": <id>, "signed": {...}}
//   {"t": "end"}
//
// and confirm what they got ({"t": "got-list"}, {"t": "ack", "msg": <id>}),
// then close. A list replaces the one kept for that computer (remote/). An
// answer goes to the inbox, where root checks it (family_answers.rs). A
// computer unlinked here is told so once: a hello, then {"t": "bye"}.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Value, json};
use sterenn_core::parental_links::{self, List};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// The largest message: a list of children and their requests is a few
/// kilobytes
pub const LARGEST: usize = 1024 * 1024;
/// A whole exchange, and the wait for the answers' confirmations once the
/// rest is said: one that the other computer cannot keep is never confirmed
const EXCHANGE_FOR: Duration = Duration::from_secs(20);
const CONFIRMED_IN: Duration = Duration::from_millis(if cfg!(test) { 200 } else { 4000 });

pub async fn read_frame<R: AsyncRead + Unpin>(reader: &mut R) -> std::io::Result<Value> {
    let length = reader.read_u32().await? as usize;
    if length > LARGEST {
        return Err(std::io::Error::other("a message too large"));
    }
    let mut bytes = vec![0; length];
    reader.read_exact(&mut bytes).await?;
    serde_json::from_slice(&bytes).map_err(|_| std::io::Error::other("not JSON"))
}

pub async fn write_frame<W: AsyncWrite + Unpin>(
    writer: &mut W,
    message: &Value,
) -> std::io::Result<()> {
    let bytes = message.to_string().into_bytes();
    let length = u32::try_from(bytes.len()).map_err(|_| std::io::Error::other("too large"))?;
    writer.write_u32(length).await?;
    writer.write_all(&bytes).await?;
    writer.flush().await
}

/// What this side has for the other computer
#[derive(Debug, Default)]
pub struct Outgoing {
    /// The list, and a hash of it
    pub list: String,
    pub hash: u64,
    /// The answers due: their message id, what was signed, and their file
    pub answers: Vec<(String, Value, PathBuf)>,
    /// When the next answer is due (seconds since 1970), if one is not yet
    pub next: Option<u64>,
}

/// How an exchange went
#[derive(Debug, Default)]
pub struct Exchanged {
    /// The other computer's name, as it says it now
    pub name: Option<String>,
    /// It speaks a newer version
    pub newer: bool,
    /// It confirmed this side's list
    pub delivered: bool,
    /// The answers it confirmed, and whether some were not
    pub acked: BTreeSet<String>,
    pub left: bool,
    /// It no longer knows this computer: it said so
    pub unlinked: bool,
}

pub fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// What is due for a computer: this computer's list (an empty one when it
/// has no children), and the answers whose time came
pub fn outgoing(me: &str, peer: &str, now: u64) -> Outgoing {
    let list = std::fs::read_to_string(parental_links::path("outbox.json"))
        .ok()
        .filter(|text| List::from_json(text).is_some_and(|list| list.id == me))
        .unwrap_or_else(|| {
            List {
                id: me.to_owned(),
                name: parental_links::computer_name(),
                children: Vec::new(),
            }
            .to_json()
        });
    let prefix = format!("{peer}-");
    let mut next: Option<u64> = None;
    let mut answers: Vec<(String, Value, PathBuf)> =
        std::fs::read_dir(parental_links::path("send"))
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .filter(|file| file.file_name().to_string_lossy().starts_with(&prefix))
            .filter_map(|file| {
                let value: Value =
                    serde_json::from_str(&std::fs::read_to_string(file.path()).ok()?).ok()?;
                let message = value["msg"]
                    .as_str()
                    .filter(|id| parental_links::valid_id(id))?;
                let after = value["after"].as_u64().unwrap_or(0);
                if after > now {
                    next = Some(next.map_or(after, |next| next.min(after)));
                    return None;
                }
                Some((message.to_owned(), value["signed"].clone(), file.path()))
            })
            .collect();
    answers.sort_by(|a, b| a.0.cmp(&b.0));
    Outgoing {
        hash: fnv(list.as_bytes()),
        list,
        answers,
        next,
    }
}

/// Writes a file in one of the service's folders, all at once
fn write_new(dir: &Path, name: &str, text: &str, mode: u32) -> std::io::Result<()> {
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let tmp = dir.join(format!(".{name}.tmp"));
    let _ = std::fs::remove_file(&tmp);
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp)?;
    std::io::Write::write_all(&mut file, text.as_bytes())?;
    file.set_permissions(std::fs::Permissions::from_mode(mode))?;
    std::fs::rename(&tmp, dir.join(name))
}

/// What the other computer sent, kept: its list for the parents' windows,
/// an answer for root to check
fn keep(peer: &str, message: &Value) -> Option<Value> {
    match message["t"].as_str()? {
        "list" => {
            let text = message["list"].to_string();
            let list = List::from_json(&text)?;
            if list.id != peer {
                return None;
            }
            write_new(
                &parental_links::path("remote"),
                &format!("{peer}.json"),
                &text,
                0o640,
            )
            .map_err(|error| eprintln!("Could not keep the list of {peer}: {error}"))
            .ok()?;
            Some(json!({"t": "got-list"}))
        }
        "answer" => {
            let id = message["msg"]
                .as_str()
                .filter(|id| parental_links::valid_id(id))?;
            let text = json!({"peer": peer, "signed": message["signed"]}).to_string();
            // (not confirmed: an honest computer sends it again later)
            let inbox = parental_links::path("inbox");
            let waiting = std::fs::read_dir(&inbox).map_or(0, Iterator::count);
            if text.len() > parental_links::LARGEST_ANSWER
                || waiting >= parental_links::MOST_ANSWERS
            {
                eprintln!("An answer from {peer} was refused: too large, or too many at once");
                return None;
            }
            write_new(&inbox, &format!("{id}.json"), &text, 0o600)
                .map_err(|error| eprintln!("Could not keep an answer from {peer}: {error}"))
                .ok()?;
            Some(json!({"t": "ack", "msg": id}))
        }
        _ => None,
    }
}

/// One exchange with a linked computer, whose link id TLS proved
pub async fn exchange<S>(
    stream: S,
    me: &str,
    peer: &str,
    out: Outgoing,
) -> std::io::Result<Exchanged>
where
    S: AsyncRead + AsyncWrite + Unpin + Send,
{
    tokio::time::timeout(EXCHANGE_FOR, exchange_now(stream, me, peer, out))
        .await
        .map_err(|_| std::io::Error::other("the other computer took too long"))?
}

/// Tells a computer that it is no longer linked, and leaves it the time to
/// read it (closed on what it was saying, the connection would drop both)
pub async fn goodbye<S>(mut stream: S, me: &str) -> std::io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    write_frame(&mut stream, &hello(me)).await?;
    write_frame(&mut stream, &json!({"t": "bye"})).await?;
    stream.shutdown().await?;
    while read_frame(&mut stream).await.is_ok() {}
    Ok(())
}

fn hello(me: &str) -> Value {
    json!({
        "t": "hello",
        "v": parental_links::VERSION,
        "id": me,
        "name": parental_links::computer_name(),
    })
}

async fn exchange_now<S>(
    stream: S,
    me: &str,
    peer: &str,
    out: Outgoing,
) -> std::io::Result<Exchanged>
where
    S: AsyncRead + AsyncWrite + Unpin + Send,
{
    let (mut reader, mut writer) = tokio::io::split(stream);
    let (send, mut to_send) = tokio::sync::mpsc::unbounded_channel::<Value>();
    let list: Value = serde_json::from_str(&out.list).unwrap_or_default();
    let mut first = vec![hello(me), json!({"t": "list", "list": list})];
    let mut waiting: BTreeSet<String> = BTreeSet::new();
    for (message, signed, _) in &out.answers {
        first.push(json!({"t": "answer", "msg": message, "signed": signed}));
        waiting.insert(message.clone());
    }
    first.push(json!({"t": "end"}));
    for message in first {
        let _ = send.send(message);
    }
    let writing = async move {
        while let Some(message) = to_send.recv().await {
            write_frame(&mut writer, &message).await?;
        }
        writer.shutdown().await
    };
    let reading = async move {
        let mut done = Exchanged::default();
        let mut their_end = false;
        let mut hello = false;
        while !(their_end && done.delivered && waiting.is_empty()) {
            let message = if their_end && done.delivered {
                match tokio::time::timeout(CONFIRMED_IN, read_frame(&mut reader)).await {
                    Ok(message) => message?,
                    Err(_) => break,
                }
            } else {
                read_frame(&mut reader).await?
            };
            match message["t"].as_str() {
                Some("hello") => {
                    if message["id"].as_str() != Some(peer) {
                        return Err(std::io::Error::other("another computer than expected"));
                    }
                    hello = true;
                    done.name = message["name"]
                        .as_str()
                        .and_then(sterenn_core::parental_requests::clean_name);
                    done.newer = message["v"]
                        .as_u64()
                        .is_some_and(|v| v > parental_links::VERSION);
                }
                _ if !hello => return Err(std::io::Error::other("no hello first")),
                Some("end") => their_end = true,
                Some("bye") => {
                    done.unlinked = true;
                    break;
                }
                Some("got-list") => done.delivered = true,
                Some("ack") => {
                    if let Some(id) = message["msg"].as_str()
                        && waiting.remove(id)
                    {
                        done.acked.insert(id.to_owned());
                    }
                }
                _ => {
                    if let Some(reply) = keep(peer, &message) {
                        let _ = send.send(reply);
                    }
                }
            }
        }
        done.left = !waiting.is_empty();
        // (the writer ends once this side's sender is dropped)
        drop(send);
        Ok::<Exchanged, std::io::Error>(done)
    };
    let (written, read) = tokio::join!(writing, reading);
    let done = read?;
    // (it closes on what this side was still saying)
    if !done.unlinked {
        written?;
    }
    Ok(done)
}

#[cfg(test)]
#[path = "family_link_wire_tests.rs"]
mod tests;
