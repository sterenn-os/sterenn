// The downloads' engine (sterenn-downloads-engine): receives the files of
// the account's list, in its session, without any administrator right.
// Started by its socket when the window speaks to it, and at sign-in while
// a download is still to come. Ends once nothing is left to do.
//
// Nothing listens on the network: the window speaks to it through a socket
// in the account's own runtime folder, one JSON line a request, and the
// engine checks that the other side is the same account. It writes only in
// the Downloads folder, a folder of the person's own they chose for their
// files (downloads_place.rs) and its state folder, never makes a file
// runnable and never runs one. Its pieces: docs/architecture.md, "Downloads".

mod downloads_browsers;
mod downloads_connect;
mod downloads_fetch;
mod downloads_files;
mod downloads_gate;
mod downloads_notify;
mod downloads_private;
mod downloads_sandbox;
mod downloads_state;
mod downloads_tool;
mod downloads_torrent;
mod downloads_torrent_files;
mod downloads_torrent_keep;
mod downloads_torrent_rpc;
mod downloads_video;
mod downloads_video_info;
mod downloads_where;
mod downloads_worker;

use downloads_state::{Engine, Event};
use downloads_worker::Shared;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};
use sterenn_core::downloads_list as list;
use sterenn_core::host;
use sterenn_core::i18n;

/// A request's line, or a browser's message, at most (bytes)
const MOST_LINE: u64 = 256 * 1024;
/// The length of a link, at most
const MOST_LINK: usize = 8 * 1024;
/// Windows (and requests) at once, at most
const MOST_CLIENTS: usize = 16;
/// Nothing to do for this long: the engine ends (its socket stays)
const IDLE: Duration = Duration::from_secs(30);
/// The engine's beat while a file arrives
const TICK: Duration = Duration::from_millis(500);
/// How often the list is kept while it changes
const SAVED_EVERY: Duration = Duration::from_secs(2);
/// How often the parental rules are read again
const RULES: Duration = Duration::from_secs(30);

static CLIENTS: AtomicUsize = AtomicUsize::new(0);
static WATCHERS: AtomicUsize = AtomicUsize::new(0);
/// A parent allowed the app for this account (or no rules apply)
static ALLOWED: AtomicBool = AtomicBool::new(true);
/// A parent did not allow the videos of web pages on this account
static VIDEOS_OFF: AtomicBool = AtomicBool::new(false);
/// The socket the engine made itself (started by hand rather than by
/// systemd): removed when it ends
static OWN_SOCKET: OnceLock<std::path::PathBuf> = OnceLock::new();

fn main() {
    // The gate of a browser's connection (sterenn-downloads-browser@.service),
    // and the relay put in each browser's folder at sign-in
    // (sterenn-downloads-browsers.service): see downloads_gate.rs
    match std::env::args().nth(1).as_deref() {
        Some("--browser") => std::process::exit(downloads_gate::gate()),
        Some("--browsers") => std::process::exit(downloads_gate::prepare()),
        // The system service that fetches the video tool (downloads_tool.rs)
        Some("--video-tool") => std::process::exit(downloads_tool::serve()),
        _ => {}
    }
    i18n::init(&i18n::DOWNLOADS);
    let listener = match listener() {
        Ok(listener) => listener,
        Err(error) => {
            eprintln!("Downloads engine: {error}");
            std::process::exit(1);
        }
    };
    ALLOWED.store(allowed(), Ordering::Relaxed);
    VIDEOS_OFF.store(videos_off(), Ordering::Relaxed);
    downloads_torrent::read_permission();
    let engine = Engine::load(&list::downloads_folder(), &list::state_folder());
    downloads_private::clean_parts(&engine.folder);
    // (and in the folder chosen in Settings, where they may also be)
    if engine.target() != engine.folder {
        downloads_private::clean_parts(&engine.target());
    }
    downloads_video::tidy(&engine.items.iter().map(|item| item.id).collect::<Vec<_>>());
    let shared = Arc::new(Shared::new(engine));
    let (events, received) = std::sync::mpsc::channel();
    std::thread::spawn(move || downloads_notify::tell(received));
    let ticking = shared.clone();
    std::thread::spawn(move || tick(&ticking, &events));
    let keeping = shared.clone();
    std::thread::spawn(move || downloads_torrent_keep::keep(&keeping));
    for stream in listener.incoming() {
        let Ok(stream) = stream else {
            continue;
        };
        if !same_account(&stream) || CLIENTS.load(Ordering::Relaxed) >= MOST_CLIENTS {
            continue;
        }
        CLIENTS.fetch_add(1, Ordering::Relaxed);
        let shared = shared.clone();
        std::thread::spawn(move || {
            client(&shared, stream);
            CLIENTS.fetch_sub(1, Ordering::Relaxed);
            shared.changed.notify_all();
        });
    }
}

/// The socket systemd passes (sterenn-downloads.socket), else one made
/// here in a folder only the account opens
fn listener() -> std::io::Result<UnixListener> {
    let ours = std::env::var("LISTEN_PID").ok() == Some(std::process::id().to_string());
    if ours && std::env::var("LISTEN_FDS").ok().as_deref() == Some("1") {
        use std::os::fd::FromRawFd;
        // SAFETY: systemd's socket activation hands this process its
        // listening socket as file descriptor 3 (LISTEN_PID is ours), and
        // nothing else in the program owns that descriptor
        return Ok(unsafe { UnixListener::from_raw_fd(3) });
    }
    let path = list::socket_path();
    let folder = path
        .parent()
        .ok_or_else(|| std::io::Error::other("no folder"))?;
    std::fs::create_dir_all(folder)?;
    let meta = std::fs::symlink_metadata(folder)?;
    if !meta.is_dir() || meta.uid() != uid() {
        return Err(std::io::Error::other(
            "the socket's folder is not the account's",
        ));
    }
    std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o700))?;
    if UnixStream::connect(&path).is_ok() {
        return Err(std::io::Error::other("an engine already runs"));
    }
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(&path)?;
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
    let _ = OWN_SOCKET.set(path);
    Ok(listener)
}

pub fn uid() -> u32 {
    std::fs::metadata("/proc/self").map_or(u32::MAX, |meta| meta.uid())
}

/// The other end of the socket is this account
pub fn same_account(stream: &UnixStream) -> bool {
    use std::os::fd::AsRawFd;
    let mut cred = libc::ucred {
        pid: 0,
        uid: u32::MAX,
        gid: 0,
    };
    let mut length = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    // SAFETY: the socket is open for the whole call, cred is a ucred and
    // length its size, as SO_PEERCRED expects
    let done = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&raw mut cred).cast(),
            &raw mut length,
        )
    };
    done == 0 && cred.uid == uid()
}

/// A parent did not take the app away from this account
fn allowed() -> bool {
    let user = std::env::var("USER").unwrap_or_default();
    let rules = sterenn_core::parental_rules::Rules::load(&user);
    rules.is_none_or(|rules| rules.allows_app(list::APP_ID))
}

fn videos_off() -> bool {
    downloads_video::permission() == downloads_video::Permission::Off
}

/// Twice a second while something runs, else at the next change or try:
/// starts what can start, tells what happened, keeps the journal, keeps
/// the computer awake while a file arrives, and ends the engine once there
/// is nothing left to do
fn tick(shared: &Arc<Shared>, events: &Sender<Event>) {
    let mut awake = downloads_notify::Awake::default();
    let mut saved = Instant::now();
    let mut rules = Instant::now();
    let mut links = Instant::now();
    let mut idle: Option<Instant> = None;
    loop {
        let now = Instant::now();
        if rules.elapsed() >= RULES {
            rules = now;
            ALLOWED.store(allowed(), Ordering::Relaxed);
            VIDEOS_OFF.store(videos_off(), Ordering::Relaxed);
            downloads_torrent::read_permission();
        }
        let allowed = ALLOWED.load(Ordering::Relaxed);
        let plan = {
            let mut engine = shared.lock();
            engine.wake(now);
            if !allowed && engine.busy() {
                engine.pause_all(true);
            }
            engine.plan(now, allowed)
        };
        if !plan.is_empty() {
            downloads_worker::start(shared, plan);
            shared.changed.notify_all();
        }
        let mut engine = shared.lock();
        // The video tool on its way: the window follows its progress
        if engine.video.fetching > 0 {
            engine.generation += 1;
            shared.changed.notify_all();
        }
        let settings = engine.settings;
        for event in engine.events.drain(..) {
            if !downloads_private::hidden(&event) && downloads_notify::wanted(&settings, &event) {
                let _ = events.send(event);
            }
        }
        engine.tidy_private();
        // Which browsers lost their extension, while Settings may show it
        let watched = WATCHERS.load(Ordering::Relaxed) > 0;
        if (watched || downloads_connect::pending(&engine.browsers))
            && links.elapsed() >= Duration::from_secs(2)
        {
            links = now;
            check_links(&mut engine);
        }
        // The best speed seen without a limit: "Don’t slow down the internet"
        // allows about half of it
        if !engine.settings.room {
            let total: u64 = engine.items.iter().map(|item| item.speed).sum();
            engine.peak = engine.peak.max(total);
        }
        shared.limiter.rate.store(engine.rate(), Ordering::Relaxed);
        awake.want(engine.settings.awake && !engine.jobs.is_empty());
        if saved.elapsed() >= SAVED_EVERY {
            saved = now;
            if let Err(error) = engine.save() {
                eprintln!("Downloads engine: the list could not be kept: {error}");
            }
        }
        let quiet = !engine.busy()
            && WATCHERS.load(Ordering::Relaxed) == 0
            && CLIENTS.load(Ordering::Relaxed) == 0;
        match (quiet, idle) {
            (false, _) => idle = None,
            (true, None) => idle = Some(now),
            (true, Some(since)) if since.elapsed() >= IDLE => {
                let _ = engine.save();
                drop(engine);
                drop(awake);
                downloads_torrent_rpc::stop();
                if let Some(path) = OWN_SOCKET.get() {
                    let _ = std::fs::remove_file(path);
                }
                std::process::exit(0);
            }
            (true, Some(_)) => {}
        }
        let pause = match engine.next_try(now) {
            _ if !engine.jobs.is_empty()
                || engine.video.fetching > 0
                || watched
                || downloads_connect::pending(&engine.browsers) =>
            {
                TICK
            }
            next => pause(next, idle.map(|since| IDLE.saturating_sub(since.elapsed()))),
        };
        // The list is kept soon after its last change: a file that just
        // arrived would else be fetched again at the next sign-in
        let pause = if engine.unsaved() {
            pause.min(SAVED_EVERY)
        } else {
            pause
        };
        if pause > TICK {
            // (the guard is let go only inside the wait: no change is missed)
            drop(shared.wait(engine, pause));
        } else {
            drop(engine);
            std::thread::sleep(TICK);
        }
    }
}

/// How long the engine may sleep when nothing runs: until the next try of
/// a line that waits, the end of its idle time, or a look at the parental
/// rules, whichever comes first. Never less than a tick
fn pause(next_try: Option<Duration>, idle_left: Option<Duration>) -> Duration {
    [Some(RULES), next_try, idle_left]
        .into_iter()
        .flatten()
        .min()
        .unwrap_or(RULES)
        .max(TICK)
}

fn check_links(engine: &mut Engine) {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(std::path::PathBuf::from);
    if let Some(runtime) = runtime
        && downloads_connect::check(&mut engine.browsers, &runtime, list::now())
    {
        engine.changed();
    }
}

/// One request from the window, and its answer, or a browser's session,
/// opened by its gate
fn client(shared: &Arc<Shared>, stream: UnixStream) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
    let Ok(reading) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(reading);
    let mut line = String::new();
    if (&mut reader).take(MOST_LINE).read_line(&mut line).is_err() {
        return;
    }
    let request: Value = serde_json::from_str(&line).unwrap_or(Value::Null);
    let what = request.get("do").and_then(Value::as_str).unwrap_or("");
    if what == "watch" {
        watch(shared, stream);
        return;
    }
    if what == "browser" {
        let id = request.get("id").and_then(Value::as_str).unwrap_or("");
        downloads_browsers::session(shared, stream, reader, id, &ALLOWED);
        return;
    }
    let answer = answer(shared, what, &request, ALLOWED.load(Ordering::Relaxed));
    let mut stream = stream;
    let _ = writeln!(stream, "{answer}");
}

fn links(request: &Value) -> Vec<String> {
    request
        .get("links")
        .and_then(Value::as_array)
        .map(|links| {
            links
                .iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|link| !link.is_empty() && link.len() <= MOST_LINK)
                .take(list::MOST_LINKS)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// The answer to the window's request `what`. `allowed`: a parent did not
/// take the app away (only stopping and tidying are left then)
fn answer(shared: &Arc<Shared>, what: &str, request: &Value, allowed: bool) -> Value {
    let id = request.get("id").and_then(Value::as_u64).unwrap_or(0);
    let done = match what {
        "look" if allowed => {
            let links = links(request);
            // Side by side: a slow site does not hold the others back
            let files: Vec<Value> = std::thread::scope(|scope| {
                let looking: Vec<_> = links
                    .iter()
                    .map(|link| scope.spawn(|| downloads_worker::look(shared, link)))
                    .collect();
                looking
                    .into_iter()
                    .zip(&links)
                    .map(|(looking, link)| {
                        looking
                            .join()
                            .unwrap_or_else(|_| json!({ "link": link, "problem": "other" }))
                    })
                    .collect()
            });
            return json!({ "ok": true, "files": files });
        }
        "video" if allowed => return video_looks(shared, request),
        "add_video" if allowed && shared.lock().settings.videos => {
            let text = |key: &str| request.get(key).and_then(Value::as_str).unwrap_or("");
            let flag = |key: &str| request.get(key).and_then(Value::as_bool) == Some(true);
            let link = text("link");
            let (ids, left) = if link.len() <= MOST_LINK {
                shared.lock().adding_to(picked(request), |engine| {
                    downloads_video::add(
                        engine,
                        link,
                        flag("whole"),
                        text("quality"),
                        flag("sound"),
                    )
                })
            } else {
                (Vec::new(), Vec::new())
            };
            shared.changed.notify_all();
            return json!({ "ok": !ids.is_empty(), "ids": ids, "left": left });
        }
        "tool" if allowed && shared.lock().settings.videos => {
            let why = match request.get("why").and_then(Value::as_str) {
                Some("now") => downloads_tool::Why::Now,
                _ => downloads_tool::Why::Get,
            };
            return fetch_tool(shared, why);
        }
        "torrent" if allowed => return torrent_looks(shared, request),
        "add_torrent" if allowed => {
            let hash = request.get("hash").and_then(Value::as_str).unwrap_or("");
            let chosen = request.get("files").and_then(Value::as_array).map(|files| {
                files
                    .iter()
                    .filter_map(Value::as_u64)
                    .filter_map(|at| u32::try_from(at).ok())
                    .collect()
            });
            let ids = shared.lock().adding_to(picked(request), |engine| {
                downloads_torrent::add(engine, hash, chosen)
            });
            shared.changed.notify_all();
            return json!({ "ok": !ids.is_empty(), "ids": ids });
        }
        "torrent_files" => return downloads_torrent_keep::files(shared, id),
        "torrent_choose" if allowed => {
            let at = request
                .get("file")
                .and_then(Value::as_u64)
                .unwrap_or(u64::MAX);
            let chosen = request.get("chosen").and_then(Value::as_bool) == Some(true);
            u32::try_from(at).is_ok_and(|at| downloads_torrent_keep::choose(shared, id, at, chosen))
        }
        "add" if allowed => {
            let (mut ids, mut left) = (Vec::new(), links(request));
            shared.lock().adding_to(picked(request), |engine| {
                left.retain(|link| {
                    let id = engine.add(link);
                    ids.extend(id);
                    id.is_none()
                });
            });
            shared.changed.notify_all();
            return json!({ "ok": !ids.is_empty(), "ids": ids, "left": left });
        }
        "pause" | "resume" | "first" | "stop" | "forget" | "restore" | "again" => {
            (allowed || matches!(what, "pause" | "stop" | "forget" | "restore"))
                && shared.lock().command(what, id)
        }
        "pause_all" | "resume_all" => {
            shared.lock().pause_all(what == "pause_all" || !allowed);
            true
        }
        "set" => {
            let mut engine = shared.lock();
            let flag = |key: &str| request.get(key).and_then(Value::as_bool);
            if let Some(room) = flag("room") {
                engine.settings.room = room;
            }
            if let Some(awake) = flag("awake") {
                engine.settings.awake = awake;
            }
            if let Some(take) = flag("take") {
                engine.settings.take = take;
            }
            if let Some(minimum) = list::minimum_of(request) {
                engine.settings.minimum = minimum;
            }
            if let Some(private) = flag("private") {
                engine.settings.private = private;
            }
            if let Some(ask) = flag("ask") {
                engine.settings.ask = ask;
            }
            if let Some(folder) = request.get("folder").and_then(Value::as_str)
                && !engine.choose(folder)
            {
                engine.changed();
                return json!({ "ok": false, "why": "folder" });
            }
            if let Some(tell) = flag("tell_start") {
                engine.settings.tell_start = tell;
            }
            if let Some(tell) = flag("tell_arrival") {
                engine.settings.tell_arrival = tell;
            }
            // Asked once, the first time a page's video is saved
            if flag("videos") == Some(true) {
                engine.settings.videos = true;
            }
            // The same for torrents. Sending is never for a child's account
            if flag("torrents") == Some(true) {
                engine.settings.torrents = true;
            }
            if let Some(send) = flag("send") {
                engine.settings.send =
                    send && downloads_torrent::permission() == downloads_video::Permission::Adult;
            }
            let limits = downloads_torrent::current_limits(&engine);
            engine.changed();
            drop(engine);
            // At once rather than at the keeper's next look
            if flag("send").is_some() || flag("room").is_some() {
                std::thread::spawn(move || {
                    if downloads_torrent_rpc::up() {
                        downloads_torrent_keep::hold(limits);
                    }
                });
            }
            true
        }
        "clear" => {
            shared.lock().clear();
            true
        }
        // "Connect…" on the Browsers page
        "connect" if allowed => {
            let browser = request.get("browser").and_then(Value::as_str).unwrap_or("");
            downloads_connect::connect(browser)
        }
        _ => false,
    };
    shared.changed.notify_all();
    json!({ "ok": done })
}

/// The videos of web pages, for Add links: side by side, as the files'
/// looks, only once the person said yes to saving them
fn video_looks(shared: &Arc<Shared>, request: &Value) -> Value {
    if !shared.lock().settings.videos {
        return json!({ "ok": false, "ask": true });
    }
    let links = links(request);
    let videos: Vec<Value> = std::thread::scope(|scope| {
        let looking: Vec<_> = links
            .iter()
            .map(|link| scope.spawn(host::carried(|| downloads_video::look(shared, link))))
            .collect();
        looking
            .into_iter()
            .zip(&links)
            .map(|(looking, link)| {
                looking
                    .join()
                    .unwrap_or_else(|_| json!({ "link": link, "problem": "other" }))
            })
            .collect()
    });
    json!({ "ok": true, "videos": videos })
}

/// Torrents, for Add links: magnet links, .torrent addresses or .torrent
/// files of this computer, side by side, only once the person said yes to
/// torrents, and never where a parent did not allow them
fn torrent_looks(shared: &Arc<Shared>, request: &Value) -> Value {
    if downloads_torrent::permission() == downloads_video::Permission::Off {
        return json!({ "ok": false, "off": true });
    }
    if !shared.lock().settings.torrents {
        return json!({ "ok": false, "ask": true });
    }
    let files = request
        .get("files")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|file| file.starts_with('/') && file.len() <= 4096)
        .take(list::MOST_LINKS)
        .map(|file| (String::new(), Some(std::path::PathBuf::from(file))));
    let looks: Vec<(String, Option<std::path::PathBuf>)> = links(request)
        .into_iter()
        .map(|link| (link, None))
        .chain(files)
        .collect();
    let torrents: Vec<Value> = std::thread::scope(|scope| {
        let looking: Vec<_> = looks
            .iter()
            .map(|(link, file)| {
                scope.spawn(|| downloads_torrent::look(shared, link, file.as_deref()))
            })
            .collect();
        looking
            .into_iter()
            .zip(&looks)
            .map(|(looking, (link, _))| {
                looking
                    .join()
                    .unwrap_or_else(|_| json!({ "link": link, "problem": "other" }))
            })
            .collect()
    });
    json!({ "ok": true, "torrents": torrents })
}

/// The window asks for the tool (the first time, or "Check now"), and
/// waits: the service fetches it while the window follows its progress on
/// the list's view
fn fetch_tool(shared: &Arc<Shared>, why: downloads_tool::Why) -> Value {
    shared.lock().video.fetching += 1;
    shared.changed.notify_all();
    let answer = downloads_tool::ask(why, Duration::from_secs(1800), &|| false);
    let mut engine = shared.lock();
    engine.video.fetching -= 1;
    engine.generation += 1;
    drop(engine);
    shared.changed.notify_all();
    match answer {
        Ok(updated) => json!({ "ok": true, "updated": updated }),
        Err(word) => {
            eprintln!("Video tool: {word}");
            json!({ "ok": false, "error": word })
        }
    }
}

/// The window's view of the list: the whole list now, then again at each
/// change (twice a second at most while files arrive), and every few
/// seconds anyway, for the room on the disk
fn watch(shared: &Arc<Shared>, mut stream: UnixStream) {
    WATCHERS.fetch_add(1, Ordering::Relaxed);
    check_links(&mut shared.lock());
    let mut seen = 0;
    loop {
        let (snapshot, generation) = {
            let engine = shared.lock();
            let engine = if engine.generation == seen {
                shared.wait(engine, Duration::from_secs(5))
            } else {
                engine
            };
            (
                engine.snapshot(ALLOWED.load(Ordering::Relaxed)),
                engine.generation,
            )
        };
        let mut snapshot = snapshot;
        snapshot["tool"] = downloads_tool::status().for_window();
        snapshot["tool"]["busy"] = json!(shared.lock().video.fetching > 0);
        snapshot["videos"] = json!(if VIDEOS_OFF.load(Ordering::Relaxed) {
            "off"
        } else {
            "on"
        });
        // A child's account never sends: Settings does not offer it
        snapshot["torrents"] = json!(match downloads_torrent::permission() {
            downloads_video::Permission::Adult => "on",
            downloads_video::Permission::Child => "child",
            downloads_video::Permission::Off => "off",
        });
        if writeln!(stream, "{snapshot}").is_err() {
            break;
        }
        seen = generation;
        std::thread::sleep(Duration::from_millis(400));
    }
    WATCHERS.fetch_sub(1, Ordering::Relaxed);
}

/// "Always ask where to save files": the folder Add links picked
fn picked(request: &Value) -> Option<&str> {
    request.get("folder").and_then(Value::as_str)
}

#[cfg(test)]
#[path = "kernel_tests.rs"]
mod kernel_tests;
#[cfg(test)]
#[path = "downloads_engine_tests.rs"]
mod tests;
