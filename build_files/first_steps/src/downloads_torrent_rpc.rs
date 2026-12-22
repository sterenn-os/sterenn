// How the engine reaches the account's torrent service: the root gate,
// which starts or stops it (downloads_torrent_gate.rs), and Transmission's
// JSON-RPC 2.0 on its socket, which only the account opens
// (/run/sterenn-torrent/<uid>/rpc.sock, sterenn-torrent@.service). With the
// settings the engine holds the service to, checked again every few
// seconds: what the person chose for sending, and nothing else.

use curl::easy::{Easy, List};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};
use sterenn_core::downloads_torrent_gate as gate;
use sterenn_core::host;

/// An answer, at most (the files of 10,000 files fit well within)
const MOST_ANSWER: usize = 32 * 1024 * 1024;
/// The service has this long to come up once the gate started it
const START_WAIT: Duration = Duration::from_secs(30);

/// Transmission's CSRF token for this session (its 409 answers give it)
static TOKEN: Mutex<String> = Mutex::new(String::new());
/// One start at a time: two threads may find the service down together
static STARTING: Mutex<()> = Mutex::new(());

#[derive(Debug, PartialEq)]
pub enum Error {
    /// The service does not run (or no longer answers)
    Down,
    /// A parent did not allow torrents on this account (the gate said so)
    Off,
    /// The service refused the request: what it said
    Refused(String),
}

/// The account's folders in the service: its socket, and where the
/// torrents arrive before the engine moves them (the test's own folders in
/// unit tests, sterenn-core's host.rs)
pub fn socket() -> PathBuf {
    host::file(&format!("/run/sterenn-torrent/{}/rpc.sock", crate::uid()))
}

pub fn holding() -> PathBuf {
    host::file(&format!("/var/lib/sterenn-torrent/{}/files", crate::uid()))
}

/// The service answers
pub fn up() -> bool {
    UnixStream::connect(socket()).is_ok()
}

/// The service runs, started through the gate if needed
pub fn start() -> Result<(), Error> {
    if up() {
        return Ok(());
    }
    let _starting = STARTING.lock().unwrap_or_else(PoisonError::into_inner);
    if up() {
        return Ok(());
    }
    ask_gate("start")?;
    let since = Instant::now();
    while !up() {
        if since.elapsed() > START_WAIT {
            return Err(Error::Down);
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    crate::downloads_torrent_keep::started();
    Ok(())
}

/// Nothing left for the service to do: it stops
pub fn stop() {
    if up() {
        let _ = ask_gate("stop");
    }
}

/// One word to the gate, its answer
fn ask_gate(what: &str) -> Result<(), Error> {
    let mut stream = UnixStream::connect(host::file(gate::SOCKET)).map_err(|_| Error::Down)?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(150)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
    writeln!(stream, "{what}").map_err(|_| Error::Down)?;
    let mut line = String::new();
    BufReader::new(stream)
        .take_line(&mut line)
        .map_err(|_| Error::Down)?;
    let answer: Value = serde_json::from_str(&line).unwrap_or(Value::Null);
    match (answer["ok"].as_bool(), answer["error"].as_str()) {
        (Some(true), _) => Ok(()),
        (_, Some("off")) => Err(Error::Off),
        _ => {
            eprintln!("Torrents: the gate answered {}", line.trim());
            Err(Error::Down)
        }
    }
}

/// A line of at most 4 KiB (the gate's answers are short)
trait TakeLine {
    fn take_line(self, line: &mut String) -> std::io::Result<usize>;
}

impl<R: std::io::Read> TakeLine for BufReader<R> {
    fn take_line(self, line: &mut String) -> std::io::Result<usize> {
        std::io::Read::take(self, 4096).read_line(line)
    }
}

/// One JSON-RPC call: its result, or why it failed
pub fn call(method: &str, params: Value) -> Result<Value, Error> {
    let request = json!({ "jsonrpc": "2.0", "method": method, "params": params, "id": 1 });
    let body = request.to_string();
    // A new token after a restart of the service: asked again once
    for _ in 0..2 {
        let token = TOKEN.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let (code, headers, answer) = post(&body, &token).map_err(|error| {
            if !up() {
                return Error::Down;
            }
            Error::Refused(error)
        })?;
        if code == 409 {
            let fresh = headers.iter().find_map(|line| {
                let (key, value) = line.split_once(':')?;
                key.trim()
                    .eq_ignore_ascii_case("x-transmission-session-id")
                    .then(|| value.trim().to_owned())
            });
            let Some(fresh) = fresh.filter(|fresh| fresh.len() <= 128) else {
                return Err(Error::Refused("no session token".into()));
            };
            *TOKEN.lock().unwrap_or_else(PoisonError::into_inner) = fresh;
            continue;
        }
        if code != 200 {
            return Err(Error::Refused(format!("HTTP {code}")));
        }
        let answer: Value =
            serde_json::from_slice(&answer).map_err(|error| Error::Refused(error.to_string()))?;
        if let Some(error) = answer.get("error") {
            let said = error["data"]["error_string"]
                .as_str()
                .or(error["message"].as_str())
                .unwrap_or("error");
            return Err(Error::Refused(said.chars().take(300).collect()));
        }
        return Ok(answer.get("result").cloned().unwrap_or(Value::Null));
    }
    Err(Error::Refused("session token refused".into()))
}

/// The HTTP exchange on the socket: (status, header lines, body)
fn post(body: &str, token: &str) -> Result<(u32, Vec<String>, Vec<u8>), String> {
    let socket = socket();
    let mut easy = Easy::new();
    let setup = |easy: &mut Easy| -> Result<(), curl::Error> {
        easy.signal(false)?;
        easy.unix_socket(&socket.to_string_lossy())?;
        easy.url("http://localhost/transmission/rpc")?;
        easy.post(true)?;
        easy.post_fields_copy(body.as_bytes())?;
        easy.timeout(Duration::from_secs(60))?;
        let mut headers = List::new();
        headers.append("Content-Type: application/json")?;
        headers.append(&format!("X-Transmission-Session-Id: {token}"))?;
        easy.http_headers(headers)
    };
    setup(&mut easy).map_err(|error| error.to_string())?;
    let mut headers = Vec::new();
    let mut answer = Vec::new();
    let mut too_long = false;
    {
        let mut transfer = easy.transfer();
        transfer
            .header_function(|line| {
                headers.push(String::from_utf8_lossy(line).trim_end().to_owned());
                true
            })
            .map_err(|error| error.to_string())?;
        transfer
            .write_function(|data| {
                if answer.len() + data.len() > MOST_ANSWER {
                    too_long = true;
                    return Ok(0);
                }
                answer.extend_from_slice(data);
                Ok(data.len())
            })
            .map_err(|error| error.to_string())?;
        transfer.perform().map_err(|error| error.to_string())?;
    }
    if too_long {
        return Err("answer too long".into());
    }
    let code = easy.response_code().map_err(|error| error.to_string())?;
    Ok((code, headers, answer))
}

/// What the service is held to, from the engine's settings: the speed sent
/// to others in kB/s (0: nothing), and the speed received with "Leave room
/// for the others" (0: no limit)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    pub send: u64,
    pub receive: u64,
}

/// Sending only if the person turned it on, never on a child's account;
/// 100 kB/s, 25 with "Don’t slow down the internet"
pub fn limits(send: bool, child: bool, room: bool, rate: u64) -> Limits {
    let send = match (send && !child, room) {
        (false, _) => 0,
        (true, false) => 100,
        (true, true) => 25,
    };
    // "Leave room" before any speed was measured: no limit yet
    let receive = if room && rate > 0 {
        (rate / 1000).max(50)
    } else {
        0
    };
    Limits { send, receive }
}

/// The session's settings that must hold, whoever else speaks to the
/// service: sending as chosen, nothing sent once a torrent arrived, no
/// port opened on the router, no local discovery, no script, no folder
/// watched
pub fn session_settings(limits: Limits) -> Value {
    json!({
        "speed_limit_up_enabled": true,
        "speed_limit_up": limits.send,
        "speed_limit_down_enabled": limits.receive > 0,
        "speed_limit_down": limits.receive.max(1),
        "alt_speed_enabled": false,
        "seed_ratio_limited": true,
        "seed_ratio_limit": 0,
        "idle_seeding_limit_enabled": false,
        "port_forwarding_enabled": false,
        "lpd_enabled": false,
        "dht_enabled": true,
        "pex_enabled": true,
        "encryption": "preferred",
        "peer_limit_global": 60,
        "peer_limit_per_torrent": 40,
        "download_queue_enabled": false,
        "seed_queue_enabled": false,
        "queue_stalled_enabled": false,
        "start_added_torrents": false,
        "script_torrent_added_enabled": false,
        "script_torrent_done_enabled": false,
        "script_torrent_done_seeding_enabled": false,
    })
}

/// The same for each torrent: the session's limits and no group of its
/// own. No cap of its own on sending: the service counts the torrent's
/// requests in it, and 0 there stops the download altogether (the
/// engine checks what was sent instead, downloads_torrent.rs).
pub fn torrent_settings() -> Value {
    json!({
        "honors_session_limits": true,
        "group": "",
        "upload_limited": false,
        "seed_ratio_mode": 0,
        "seed_idle_mode": 0,
        "peer_limit": 40,
    })
}

/// The settings above that differ in what the service says (session_get
/// or one torrent of torrent_get)
pub fn drifted(wanted: &Value, now: &Value) -> bool {
    wanted.as_object().is_some_and(|wanted| {
        wanted.iter().any(|(key, value)| match (value, &now[key]) {
            (Value::Number(a), Value::Number(b)) => a.as_f64() != b.as_f64(),
            (a, b) => a != b,
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_sent_unless_chosen() {
        assert_eq!(limits(false, false, false, 0).send, 0);
        assert_eq!(limits(true, false, false, 0).send, 100);
        assert_eq!(limits(true, false, true, 4_000_000).send, 25);
        // Never from a child's account
        assert_eq!(limits(true, true, false, 0).send, 0);
        assert_eq!(limits(false, false, true, 4_000_000).receive, 4_000);
        assert_eq!(limits(false, false, true, 20_000).receive, 50);
        assert_eq!(limits(false, false, true, 0).receive, 0);
        assert_eq!(limits(false, false, false, 4_000_000).receive, 0);
        let wanted = session_settings(limits(false, false, false, 0));
        assert_eq!(wanted["speed_limit_up"], 0);
        assert_eq!(wanted["speed_limit_up_enabled"], true);
    }

    #[test]
    fn settings_that_moved() {
        let wanted = json!({ "speed_limit_up": 0, "lpd_enabled": false, "seed_ratio_limit": 0 });
        let same =
            json!({ "speed_limit_up": 0, "lpd_enabled": false, "seed_ratio_limit": 0.0, "x": 1 });
        assert!(!drifted(&wanted, &same));
        let moved = json!({ "speed_limit_up": 500, "lpd_enabled": false, "seed_ratio_limit": 0 });
        assert!(drifted(&wanted, &moved));
        // A setting the service no longer tells counts as moved
        assert!(drifted(&wanted, &json!({ "speed_limit_up": 0 })));
    }
}
