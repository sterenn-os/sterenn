// The engine against a local web server that misbehaves on purpose: cut
// connections, a file that changes, ranges refused, a size that lies,
// redirect loops, a web page instead of a file, a site that limits each
// connection's speed or how many it accepts. Each time the file that
// arrives must be exactly the server's, or the line must say why not.

use crate::downloads_fetch::{self as fetch, Failure};
use crate::downloads_state::Engine;
use crate::downloads_worker::{self as worker, Shared};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use sterenn_core::downloads_list::{Problem, State};

/// A small file, and a large one (over 100 MB: it comes in parts)
const SIZE: u64 = 52_000_000;
const LARGE: u64 = 120_000_000;
/// Each connection's speed on the slow paths, and how many the limited one
/// accepts at once
const SLOW: u64 = 8_000_000;
const LIMIT: usize = 3;

fn byte(at: u64, version: u64) -> u8 {
    ((at * 7 + at / 1000 + version * 13) % 251) as u8
}

/// The bytes of a file repeat every PERIOD bytes: one period is made once
/// and copied, rather than each byte worked out
const PERIOD: u64 = 251_000;

fn pattern(version: u64) -> Vec<u8> {
    (0..PERIOD).map(|at| byte(at, version)).collect()
}

/// A file's bytes from `at`, from its pattern
fn bytes(pattern: &[u8], at: u64, length: usize) -> Vec<u8> {
    let mut data = Vec::with_capacity(length);
    let mut from = (at % PERIOD) as usize;
    while data.len() < length {
        let take = (pattern.len() - from).min(length - data.len());
        data.extend_from_slice(&pattern[from..from + take]);
        from = 0;
    }
    data
}

#[test]
fn a_file_s_bytes_repeat() {
    let pattern = pattern(2);
    let at = 3 * PERIOD - 10;
    let expected: Vec<u8> = (at..at + 100).map(|at| byte(at, 2)).collect();
    assert_eq!(bytes(&pattern, at, 100), expected);
}

/// Connections sending a path's body now, and the most seen at once
type Busy = Arc<Mutex<HashMap<String, (usize, usize)>>>;

/// The server: how many requests each path received
struct Server {
    address: String,
    hits: Arc<Mutex<Vec<String>>>,
    busy: Busy,
}

/// A connection sending a body, counted until it ends
struct Sending<'a> {
    busy: &'a Mutex<HashMap<String, (usize, usize)>>,
    path: String,
}

impl Drop for Sending<'_> {
    fn drop(&mut self) {
        if let Some(count) = self.busy.lock().unwrap().get_mut(&self.path) {
            count.0 -= 1;
        }
    }
}

fn size_of(path: &str) -> u64 {
    match path {
        "/good.bin" | "/weak.bin" | "/slow.bin" | "/limited.bin" => LARGE,
        _ => SIZE,
    }
}

impl Server {
    fn start() -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let hits: Arc<Mutex<Vec<String>>> = Arc::default();
        let busy: Busy = Arc::default();
        let changes = Arc::new(AtomicUsize::new(0));
        let (shared_hits, shared_busy) = (hits.clone(), busy.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let hits = shared_hits.clone();
                let busy = shared_busy.clone();
                let changes = changes.clone();
                std::thread::spawn(move || serve(stream, &hits, &busy, &changes));
            }
        });
        Server {
            address,
            hits,
            busy,
        }
    }

    fn most_at_once(&self, path: &str) -> usize {
        self.busy
            .lock()
            .unwrap()
            .get(path)
            .map_or(0, |count| count.1)
    }

    fn link(&self, path: &str) -> String {
        format!("{}{path}", self.address)
    }

    fn count(&self, path: &str) -> usize {
        self.hits
            .lock()
            .unwrap()
            .iter()
            .filter(|hit| *hit == path)
            .count()
    }
}

fn serve(
    stream: TcpStream,
    hits: &Mutex<Vec<String>>,
    busy: &Mutex<HashMap<String, (usize, usize)>>,
    changes: &AtomicUsize,
) {
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut first = String::new();
    if reader.read_line(&mut first).is_err() {
        return;
    }
    let path = first.split(' ').nth(1).unwrap_or("/").to_owned();
    let mut range: Option<(u64, Option<u64>)> = None;
    let mut if_range = String::new();
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 || line.trim().is_empty() {
            break;
        }
        let lower = line.to_ascii_lowercase();
        if let Some(value) = lower.strip_prefix("range: bytes=") {
            let (from, to) = value.trim().split_once('-').unwrap();
            range = Some((from.parse().unwrap(), to.parse().ok()));
        }
        if let Some(value) = line.strip_prefix("If-Range: ") {
            if_range = value.trim().to_owned();
        }
    }
    hits.lock().unwrap().push(path.clone());
    let mut out = stream;
    let (version, etag, ranges, cut) = match path.as_str() {
        "/good.bin" | "/slow.bin" | "/limited.bin" => (1, "\"v1\"", true, None),
        "/noranges.bin" => (1, "", false, None),
        "/cut.bin" => (1, "\"v1\"", true, Some(3_000_000)),
        "/weak.bin" => (1, "W/\"v1\"", true, None),
        "/changing.bin" => {
            // A new version after the first parts were asked
            let n = changes.fetch_add(1, Ordering::Relaxed);
            if n < 3 {
                (1, "\"v1\"", true, Some(2_000_000))
            } else {
                (2, "\"v2\"", true, None)
            }
        }
        "/liar.bin" => (1, "", false, Some(1_000_000)),
        "/redirect" => {
            let _ = write!(
                out,
                "HTTP/1.1 302 Found\r\nLocation: /good.bin\r\nContent-Length: 0\r\n\r\n"
            );
            return;
        }
        "/loop" => {
            let _ = write!(
                out,
                "HTTP/1.1 301 Moved\r\nLocation: /loop\r\nContent-Length: 0\r\n\r\n"
            );
            return;
        }
        "/to-ftp" => {
            let _ = write!(
                out,
                "HTTP/1.1 302 Found\r\nLocation: ftp://127.0.0.1/x\r\nContent-Length: 0\r\n\r\n"
            );
            return;
        }
        "/page" => {
            let body = "<html><body>Not a file</body></html>";
            let _ = write!(
                out,
                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            );
            return;
        }
        "/gone" => {
            let _ = write!(out, "HTTP/1.1 410 Gone\r\nContent-Length: 0\r\n\r\n");
            return;
        }
        "/attachment" => {
            let body = "hello";
            let _ = write!(
                out,
                "HTTP/1.1 200 OK\r\nContent-Disposition: attachment; filename=\"../../.bashrc\"\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            );
            return;
        }
        _ => {
            let _ = write!(out, "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n");
            return;
        }
    };
    let size = size_of(&path);
    let validator_ok = if_range.is_empty() || if_range == etag;
    let (code, from, to) = match range {
        Some((from, to)) if ranges && validator_ok && from < size => {
            (206, from, to.unwrap_or(size - 1).min(size - 1))
        }
        _ => (200, 0, size - 1),
    };
    let length = to + 1 - from;
    let mut head = format!("HTTP/1.1 {code} X\r\nContent-Type: application/octet-stream\r\n");
    // The liar announces more than it sends
    let announced = if path == "/liar.bin" {
        length + 500
    } else {
        length
    };
    head.push_str(&format!("Content-Length: {announced}\r\n"));
    if code == 206 {
        head.push_str(&format!("Content-Range: bytes {from}-{to}/{size}\r\n"));
    }
    if !etag.is_empty() {
        head.push_str(&format!("ETag: {etag}\r\n"));
    }
    head.push_str("\r\n");
    let _sending = {
        let mut counts = busy.lock().unwrap();
        let count = counts.entry(path.clone()).or_default();
        if path == "/limited.bin" && count.0 >= LIMIT {
            let _ = write!(
                out,
                "HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\n\r\n"
            );
            return;
        }
        count.0 += 1;
        count.1 = count.1.max(count.0);
        Sending {
            busy,
            path: path.clone(),
        }
    };
    if out.write_all(head.as_bytes()).is_err() {
        return;
    }
    let slow = matches!(path.as_str(), "/slow.bin" | "/limited.bin");
    let send = cut.map_or(length, |cut| length.min(cut));
    let mut at = from;
    let end = from + send;
    let pattern = pattern(version);
    while at < end {
        let block = (end - at).min(64 * 1024);
        if slow {
            std::thread::sleep(Duration::from_secs_f64(block as f64 / SLOW as f64));
        }
        let data = bytes(&pattern, at, block as usize);
        if out.write_all(&data).is_err() {
            return;
        }
        at += block;
    }
    // A cut connection: closed before the end
}

fn folder(name: &str) -> PathBuf {
    let folder =
        std::env::temp_dir().join(format!("sterenn-dl-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

/// Adds the link and runs the engine's queue until the line settles (an
/// offline line is retried at once, a few times)
fn download(name: &str, link: &str) -> (Arc<Shared>, u64, PathBuf) {
    let (shared, id, folder, _) = download_watched(name, link);
    (shared, id, folder)
}

/// The same, with the most connections the line had at once
fn download_watched(name: &str, link: &str) -> (Arc<Shared>, u64, PathBuf, usize) {
    let folder = folder(name);
    let engine = Engine::load(&folder, &folder.join(".state"));
    let shared = Arc::new(Shared::new(engine));
    let id = shared.lock().add(link).unwrap();
    let most = settle(&shared, id, link);
    (shared, id, folder, most)
}

/// Runs the engine's queue until the line settles; the most connections
/// it had at once
fn settle(shared: &Arc<Shared>, id: u64, link: &str) -> usize {
    let deadline = Instant::now() + Duration::from_secs(120);
    let mut tries = 0;
    let mut most = 0;
    loop {
        assert!(Instant::now() < deadline, "{link}: too long");
        let (plan, state) = {
            let mut engine = shared.lock();
            // Straight away rather than after the waiting time
            engine.wake(Instant::now() + Duration::from_secs(600));
            let item = engine.item(id);
            most = most.max(item.map_or(0, |item| item.connections));
            let state = item.map(|item| item.state);
            (
                engine.plan(Instant::now() + Duration::from_secs(600), true),
                state,
            )
        };
        let running = !shared.lock().jobs.is_empty();
        match state {
            Some(State::Done | State::Failed | State::Expired | State::Paused | State::Full)
            | None
                if !running =>
            {
                break;
            }
            _ => {}
        }
        if !plan.is_empty() {
            tries += 1;
            if tries > 30 {
                break;
            }
            worker::start(shared, plan);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    most
}

/// The line arrived, and its file is exactly the server's
fn arrived(shared: &Shared, id: u64, version: u64, size: u64) -> PathBuf {
    let engine = shared.lock();
    let item = engine.item(id).unwrap();
    assert_eq!(item.state, State::Done, "{item:?}");
    let path = item.path();
    let mut file = std::fs::File::open(&path).unwrap();
    assert_eq!(file.metadata().unwrap().len(), size);
    let mut block = vec![0; 1 << 20];
    let mut at = 0;
    let pattern = pattern(version);
    while at < size {
        let length = block.len().min((size - at) as usize);
        file.read_exact(&mut block[..length]).unwrap();
        assert!(
            block[..length] == bytes(&pattern, at, length)[..],
            "the file differs from the server's near byte {at}"
        );
        at += length as u64;
    }
    assert!(!item.part_path().exists());
    path
}

#[test]
fn a_good_server() {
    let server = Server::start();
    let (shared, id, folder) = download("good", &server.link("/good.bin"));
    let path = arrived(&shared, id, 1, LARGE);
    assert_eq!(path, folder.join("good.bin"));
    // The probe, then two connections at least
    assert!(server.count("/good.bin") >= 3);
    let mode =
        std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(&path).unwrap().permissions());
    assert_eq!(mode & 0o111, 0, "never runnable");
    // The same file again: another name, never over the first
    let id = shared.lock().add(&server.link("/good.bin")).unwrap();
    let plan = shared.lock().plan(Instant::now(), true);
    worker::start(&shared, plan);
    while !shared.lock().jobs.is_empty() {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(shared.lock().item(id).unwrap().name, "good (1).bin");
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn cut_connections_resume() {
    let server = Server::start();
    let (shared, id, folder) = download("cut", &server.link("/cut.bin"));
    arrived(&shared, id, 1, SIZE);
    assert!(server.count("/cut.bin") > 4, "it had to resume");
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_file_that_changes_starts_again() {
    let server = Server::start();
    let (shared, id, folder) = download("changing", &server.link("/changing.bin"));
    // Never a mix of both versions
    arrived(&shared, id, 2, SIZE);
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn ranges_refused_or_weak() {
    let server = Server::start();
    let (shared, id, folder) = download("noranges", &server.link("/noranges.bin"));
    arrived(&shared, id, 1, SIZE);
    assert!(!shared.lock().item(id).unwrap().resumable);
    std::fs::remove_dir_all(folder).unwrap();
    // A weak ETag cannot prove the file stays the same: one connection only
    let (shared, id, folder) = download("weak", &server.link("/weak.bin"));
    arrived(&shared, id, 1, LARGE);
    assert_eq!(server.count("/weak.bin"), 2);
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_size_that_lies() {
    let server = Server::start();
    let (shared, id, folder) = download("liar", &server.link("/liar.bin"));
    let engine = shared.lock();
    let item = engine.item(id).unwrap();
    assert_ne!(item.state, State::Done);
    assert!(!item.path().exists());
    drop(engine);
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn redirects_pages_and_errors() {
    let server = Server::start();
    let (shared, id, folder) = download("redirect", &server.link("/redirect"));
    let path = arrived(&shared, id, 1, LARGE);
    assert_eq!(path.file_name().unwrap(), "good.bin");
    std::fs::remove_dir_all(folder).unwrap();
    for (path, problem) in [
        ("/loop", Problem::Other),
        ("/to-ftp", Problem::Insecure),
        ("/page", Problem::Page),
        ("/gone", Problem::Missing),
    ] {
        let (shared, id, folder) = download(path.trim_start_matches('/'), &server.link(path));
        let engine = shared.lock();
        let item = engine.item(id).unwrap();
        assert_eq!(
            (item.state, item.problem),
            (State::Failed, problem),
            "{path}"
        );
        assert_eq!(
            std::fs::read_dir(&folder)
                .unwrap()
                .filter(|entry| {
                    entry
                        .as_ref()
                        .is_ok_and(|entry| !entry.file_name().to_string_lossy().starts_with('.'))
                })
                .count(),
            0,
            "{path}: nothing left in the folder"
        );
        drop(engine);
        std::fs::remove_dir_all(folder).unwrap();
    }
    assert_eq!(
        fetch::probe(&server.link("/loop")),
        Err(Failure::TooManyRedirects)
    );
}

#[test]
fn names_from_the_site_stay_in_the_folder() {
    let server = Server::start();
    let (shared, id, folder) = download("attachment", &server.link("/attachment"));
    let engine = shared.lock();
    let item = engine.item(id).unwrap();
    assert_eq!(item.state, State::Done);
    assert_eq!(item.path(), folder.join("bashrc"));
    assert_eq!(std::fs::read(item.path()).unwrap(), b"hello");
    drop(engine);
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn pause_keeps_what_arrived() {
    let server = Server::start();
    let folder = folder("pause");
    let shared = Arc::new(Shared::new(Engine::load(&folder, &folder.join(".state"))));
    // Slowly, so that the pause comes before the end
    shared.limiter.rate.store(4_000_000, Ordering::Relaxed);
    let id = shared.lock().add(&server.link("/good.bin")).unwrap();
    let plan = shared.lock().plan(Instant::now(), true);
    worker::start(&shared, plan);
    std::thread::sleep(Duration::from_secs(3));
    assert!(shared.lock().command("pause", id));
    while !shared.lock().jobs.is_empty() {
        std::thread::sleep(Duration::from_millis(50));
    }
    {
        let engine = shared.lock();
        let item = engine.item(id).unwrap();
        assert_eq!(item.state, State::Paused);
        assert!(item.got > 0 && item.got < LARGE);
        assert!(item.part_path().exists());
    }
    // The journal, read back as after a restart, then resumed to the end
    shared.lock().save().unwrap();
    let shared = Arc::new(Shared::new(Engine::load(&folder, &folder.join(".state"))));
    assert!(shared.lock().item(id).unwrap().got > 0);
    assert!(shared.lock().command("resume", id));
    let before = server.count("/good.bin");
    let plan = shared.lock().plan(Instant::now(), true);
    worker::start(&shared, plan);
    while !shared.lock().jobs.is_empty() {
        std::thread::sleep(Duration::from_millis(50));
    }
    arrived(&shared, id, 1, LARGE);
    assert!(server.count("/good.bin") > before);
    // "Stop and delete" leaves nothing behind
    let id = shared.lock().add(&server.link("/good.bin")).unwrap();
    shared.limiter.rate.store(4_000_000, Ordering::Relaxed);
    let plan = shared.lock().plan(Instant::now(), true);
    worker::start(&shared, plan);
    std::thread::sleep(Duration::from_secs(2));
    let part = shared.lock().item(id).unwrap().part_path();
    assert!(shared.lock().command("stop", id));
    while !shared.lock().jobs.is_empty() {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(shared.lock().item(id).is_none());
    assert!(!part.exists());
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn parts_grow_while_it_helps() {
    let server = Server::start();
    // Each connection is slow: more of them, more speed
    let (shared, id, folder, most) = download_watched("slow", &server.link("/slow.bin"));
    arrived(&shared, id, 1, LARGE);
    assert!((5..=8).contains(&most), "{most} connections at most");
    assert!(server.most_at_once("/slow.bin") >= 5);
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_site_that_limits_connections() {
    let server = Server::start();
    let (shared, id, folder) = download("limited", &server.link("/limited.bin"));
    arrived(&shared, id, 1, LARGE);
    // It found the limit, and keeps it for the next files from that site
    let most = shared.lock().site_most("127.0.0.1");
    assert!((2..=LIMIT).contains(&most), "{most}");
    assert!(server.most_at_once("/limited.bin") <= LIMIT);
    std::fs::remove_dir_all(folder).unwrap();
}

/// A browser's session, as its gate opens it: one JSON line each way
struct Browser {
    to: UnixStream,
    from: BufReader<UnixStream>,
}

impl Browser {
    fn open(shared: &Arc<Shared>) -> Browser {
        static ALLOWED: AtomicBool = AtomicBool::new(true);
        let (ours, theirs) = UnixStream::pair().unwrap();
        let reader = BufReader::new(theirs.try_clone().unwrap());
        let shared = shared.clone();
        std::thread::spawn(move || {
            crate::downloads_browsers::session(&shared, theirs, reader, FIREFOX, &ALLOWED);
        });
        Browser {
            from: BufReader::new(ours.try_clone().unwrap()),
            to: ours,
        }
    }

    fn say(&mut self, message: serde_json::Value) {
        writeln!(self.to, "{message}").unwrap();
    }

    /// The engine's next answer of this kind (ticks and acts aside)
    fn hear(&mut self, kind: &str) -> serde_json::Value {
        loop {
            let mut line = String::new();
            assert!(
                self.from.read_line(&mut line).unwrap() > 0,
                "the engine left"
            );
            let message: serde_json::Value = serde_json::from_str(&line).unwrap();
            if message["type"] == kind {
                return message;
            }
        }
    }
}

const FIREFOX: &str = "org.mozilla.firefox";

#[test]
fn a_browser_hands_over_a_large_file() {
    let server = Server::start();
    let folder = folder("browser");
    let shared = Arc::new(Shared::new(Engine::load(&folder, &folder.join(".state"))));
    let mut browser = Browser::open(&shared);
    browser.say(serde_json::json!({ "type": "hello", "n": 1 }));
    let hello = browser.hear("hello");
    assert_eq!(
        (hello["n"].as_u64(), hello["take"].as_bool()),
        (Some(1), Some(true))
    );
    let offer = |n: u64, path: &str, name: &str, size: u64, at: &std::path::Path| {
        serde_json::json!({
            "type": "take", "n": n, "id": n, "link": server.link(path), "name": name,
            "folder": at, "size": size,
        })
    };
    // What stays in the browser: another size, a program, a small file,
    // another folder, a site without parts
    let elsewhere = folder.join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    for (n, path, name, size, at, why) in [
        (2, "/good.bin", "film.iso", LARGE + 1, &folder, "site"),
        (3, "/good.bin", "setup.exe", LARGE, &folder, "program"),
        (4, "/good.bin", "film.iso", 1000, &folder, "small"),
        (5, "/good.bin", "film.iso", LARGE, &elsewhere, "folder"),
        (6, "/noranges.bin", "film.iso", LARGE, &folder, "site"),
    ] {
        browser.say(offer(n, path, name, size, at));
        let taken = browser.hear("taken");
        assert_eq!(taken["n"], n);
        assert_eq!(
            (taken["ok"].as_bool(), taken["why"].as_str()),
            (Some(false), Some(why))
        );
    }
    assert!(shared.lock().items.is_empty());
    // The same file, in parts, told before its size was known: the engine
    // has it, held until the browser let go of its own
    browser.say(serde_json::json!({ "type": "mirror", "items": [{
        "id": 7, "link": server.link("/good.bin"), "file": folder.join("film.iso"),
        "got": 1000, "state": "in_progress", "started": 1_700_000_000_000u64,
    }] }));
    browser.say(offer(7, "/good.bin", "film.iso", LARGE, &folder));
    let taken = browser.hear("taken");
    assert_eq!(
        (taken["n"].as_u64(), taken["ok"].as_bool()),
        (Some(7), Some(true))
    );
    let id = shared
        .lock()
        .items
        .iter()
        .find(|item| !item.mirror)
        .unwrap()
        .id;
    assert!(shared.lock().plan(Instant::now(), true).is_empty());
    browser.say(serde_json::json!({ "type": "released", "id": 7 }));
    browser.say(serde_json::json!({ "type": "hello", "n": 8 }));
    browser.hear("hello");
    assert_eq!(shared.lock().plan(Instant::now(), true), vec![id]);
    assert_eq!(shared.lock().items.len(), 1);
    settle(&shared, id, "film.iso");
    let path = arrived(&shared, id, 1, LARGE);
    assert_eq!(path, folder.join("film.iso"));
    assert_eq!(shared.lock().item(id).unwrap().browser, FIREFOX);
    // The browser goes: its session ends
    drop(browser);
    let deadline = Instant::now() + Duration::from_secs(5);
    while shared.lock().browsers[FIREFOX].sessions > 0 {
        assert!(Instant::now() < deadline, "the session did not end");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(shared.lock().browsers[FIREFOX].seen > 0);
}

#[test]
fn the_window_reaches_the_browser() {
    let folder = folder("browser-acts");
    let shared = Arc::new(Shared::new(Engine::load(&folder, &folder.join(".state"))));
    let mut browser = Browser::open(&shared);
    browser.say(serde_json::json!({ "type": "hello", "n": 1 }));
    browser.hear("hello");
    let file = folder.join("song.ogg");
    browser.say(serde_json::json!({ "type": "mirror", "items": [{
        "id": 12, "link": "https://example.org/song.ogg", "file": file, "size": 5000,
        "got": 100, "state": "in_progress", "started": 1_700_000_000_000u64,
    }] }));
    browser.say(serde_json::json!({ "type": "hello", "n": 2 }));
    browser.hear("hello");
    let id = shared.lock().items[0].id;
    assert!(shared.lock().command("pause", id));
    shared.changed.notify_all();
    let act = browser.hear("act");
    assert_eq!(
        (act["id"].as_u64(), act["act"].as_str()),
        (Some(12), Some("pause"))
    );
    // Firefox closed with it on its way: it stopped there, and its line
    // may go
    drop(browser);
    let deadline = Instant::now() + Duration::from_secs(5);
    while shared.lock().browsers[FIREFOX].sessions > 0 {
        assert!(Instant::now() < deadline, "the session did not end");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(shared.lock().items[0].state, State::Paused);
    assert!(!shared.lock().command("resume", id));
    assert!(shared.lock().command("forget", id));
    assert!(shared.lock().items.is_empty());
}

#[test]
fn an_engine_with_nothing_to_do_sleeps() {
    let second = Duration::from_secs(1);
    assert_eq!(super::pause(None, None), super::RULES);
    assert_eq!(super::pause(Some(8 * second), None), 8 * second);
    assert_eq!(
        super::pause(Some(90 * second), Some(12 * second)),
        12 * second
    );
    assert_eq!(super::pause(Some(Duration::ZERO), None), super::TICK);
}

/// A list that a newer version wrote (found after "Go back") is read for what
/// this engine knows, never written over
#[test]
fn a_newer_list_stays_as_it_is() {
    let folder = folder("newer-list");
    let state = folder.join(".state");
    std::fs::create_dir_all(&state).unwrap();
    let list = state.join(sterenn_core::downloads_list::LIST);
    let text = r#"{"version":2,"next":7,"later":true,"items":[]}"#;
    std::fs::write(&list, text).unwrap();
    let mut engine = Engine::load(&folder, &state);
    engine.add("https://example.org/after.iso").unwrap();
    engine.changed();
    engine.save().unwrap();
    assert_eq!(std::fs::read_to_string(&list).unwrap(), text);
    std::fs::remove_dir_all(&folder).unwrap();
}
