// The engine against a local web server that misbehaves on purpose: cut
// connections, a file that changes, ranges refused, a size that lies,
// redirect loops, a web page instead of a file. Each time the file that
// arrives must be exactly the server's, or the line must say why not.

use crate::downloads_fetch::{self as fetch, Failure};
use crate::downloads_state::Engine;
use crate::downloads_worker::{self as worker, Shared};
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use sterenn_core::downloads_list::{Problem, State};

const SIZE: u64 = 52_000_000;

fn byte(at: u64, version: u64) -> u8 {
    ((at * 7 + at / 1000 + version * 13) % 251) as u8
}

fn content(version: u64, size: u64) -> Vec<u8> {
    (0..size).map(|at| byte(at, version)).collect()
}

/// The server: how many requests each path received
struct Server {
    address: String,
    hits: Arc<Mutex<Vec<String>>>,
}

impl Server {
    fn start() -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let hits: Arc<Mutex<Vec<String>>> = Arc::default();
        let changes = Arc::new(AtomicUsize::new(0));
        let shared_hits = hits.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let hits = shared_hits.clone();
                let changes = changes.clone();
                std::thread::spawn(move || serve(stream, &hits, &changes));
            }
        });
        Server { address, hits }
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

fn serve(stream: TcpStream, hits: &Mutex<Vec<String>>, changes: &AtomicUsize) {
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
        "/good.bin" => (1, "\"v1\"", true, None),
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
    let size = SIZE;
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
    if out.write_all(head.as_bytes()).is_err() {
        return;
    }
    let send = cut.map_or(length, |cut| length.min(cut));
    let mut at = from;
    let end = from + send;
    while at < end {
        let block = (end - at).min(64 * 1024);
        let data: Vec<u8> = (at..at + block).map(|at| byte(at, version)).collect();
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
    let folder = folder(name);
    let engine = Engine::load(&folder, &folder.join(".state"));
    let shared = Arc::new(Shared::new(engine));
    let id = shared.lock().add(link).unwrap();
    let deadline = Instant::now() + Duration::from_secs(120);
    let mut tries = 0;
    loop {
        assert!(Instant::now() < deadline, "{link}: too long");
        let (plan, state) = {
            let mut engine = shared.lock();
            // Straight away rather than after the waiting time
            engine.wake(Instant::now() + Duration::from_secs(600));
            let state = engine.item(id).map(|item| item.state);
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
            worker::start(&shared, plan);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    (shared, id, folder)
}

fn arrived(shared: &Shared, id: u64, version: u64) -> PathBuf {
    let engine = shared.lock();
    let item = engine.item(id).unwrap();
    assert_eq!(item.state, State::Done, "{item:?}");
    let path = item.path();
    let data = std::fs::read(&path).unwrap();
    assert_eq!(data.len() as u64, SIZE);
    assert!(
        data == content(version, SIZE),
        "the file differs from the server's"
    );
    assert!(!item.part_path().exists());
    path
}

#[test]
fn a_good_server() {
    let server = Server::start();
    let (shared, id, folder) = download("good", &server.link("/good.bin"));
    let path = arrived(&shared, id, 1);
    assert_eq!(path, folder.join("good.bin"));
    // Three parts side by side (52 MB), plus the probe
    assert_eq!(server.count("/good.bin"), 4);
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
    arrived(&shared, id, 1);
    assert!(server.count("/cut.bin") > 4, "it had to resume");
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_file_that_changes_starts_again() {
    let server = Server::start();
    let (shared, id, folder) = download("changing", &server.link("/changing.bin"));
    // Never a mix of both versions
    arrived(&shared, id, 2);
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn ranges_refused_or_weak() {
    let server = Server::start();
    let (shared, id, folder) = download("noranges", &server.link("/noranges.bin"));
    arrived(&shared, id, 1);
    assert!(!shared.lock().item(id).unwrap().resumable);
    std::fs::remove_dir_all(folder).unwrap();
    // A weak ETag cannot prove the file stays the same: one part only
    let (shared, id, folder) = download("weak", &server.link("/weak.bin"));
    arrived(&shared, id, 1);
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
    let path = arrived(&shared, id, 1);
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
        assert!(item.got > 0 && item.got < SIZE);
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
    arrived(&shared, id, 1);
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
