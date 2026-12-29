// A browser's session with the engine, opened by its gate
// (downloads_gate.rs), which alone says which browser it is. A browser may
// only hand over a file, tell how its own downloads go and hear what the
// window asks of them. Its messages, one JSON object a line ("n" comes back
// in the answer): hello {version, private}. Take {id, link, name, folder,
// size} or {link, menu}, answered taken {ok} once the engine has the file,
// then released {id}, or untake {id}. Mirror {items} and erased {ids}: its
// own downloads. Show: its button was pressed. Bye: it closes on purpose.
// What a private window does says private: true (protocol 2, extension 1.2).
// The engine's: act {id, act}, count {running} for the button, settings
// {take, private} when changed, and a tick while files are on their way or
// a window is open (downloads_connect.rs).

use crate::downloads_fetch::{self as fetch, Answer};
use crate::downloads_files as files;
use crate::downloads_notify;
use crate::downloads_state::{DELETE, Engine, Event};
use crate::downloads_worker::Shared;
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use sterenn_core::downloads_browser_list as browsers;
use sterenn_core::downloads_list::{self as list, Item, NO_KEY, State};

/// A browser's message, at most
const MOST_LINE: u64 = 256 * 1024;
/// Downloads told in one message, at most
const MOST_MIRRORED: usize = 200;
/// Files handed over in a minute, at most
const MOST_TAKES: usize = 30;
/// The engine's look at a file handed over: the browser waits five seconds
/// at most, then keeps it
const LOOK: Duration = Duration::from_secs(4);
/// While files are on their way, the browser hears from the engine this
/// often (its extension's background stays awake)
const TICK: Duration = Duration::from_secs(10);
/// The button opens the window once in this time at most
const SHOWN: Duration = Duration::from_secs(2);

type Writer = Arc<Mutex<UnixStream>>;

fn send(writer: &Writer, message: &Value) -> bool {
    let mut stream = writer.lock().unwrap_or_else(PoisonError::into_inner);
    writeln!(stream, "{message}").is_ok()
}

/// The session, until the browser goes. `reader` holds what the gate sent
/// after its first line.
pub fn session(
    shared: &Arc<Shared>,
    stream: UnixStream,
    reader: BufReader<UnixStream>,
    id: &str,
    allowed: &'static AtomicBool,
) {
    if browsers::browser(id).is_none() {
        return;
    }
    let _ = stream.set_read_timeout(None);
    let writer: Writer = Arc::new(Mutex::new(stream));
    shared
        .lock()
        .browsers
        .entry(id.to_owned())
        .or_default()
        .sessions += 1;
    let open = Arc::new(AtomicBool::new(true));
    let mut shown = None;
    let telling = {
        let (shared, writer, open, id) =
            (shared.clone(), writer.clone(), open.clone(), id.to_owned());
        std::thread::spawn(move || tell(&shared, &writer, &open, &id, allowed))
    };
    let mut reader = reader;
    let mut takes = VecDeque::new();
    let mut bye = false;
    loop {
        let mut line = String::new();
        match (&mut reader).take(MOST_LINE).read_line(&mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) if !line.ends_with('\n') => break,
            Ok(_) => {}
        }
        if let Ok(message) = serde_json::from_str::<Value>(&line) {
            let allowed = allowed.load(Ordering::Relaxed);
            bye |= message.get("type").and_then(Value::as_str) == Some("bye");
            heard(shared, &writer, id, &message, &mut takes, allowed);
            if message.get("type").and_then(Value::as_str) == Some("show")
                && allowed
                && shown.is_none_or(|at: Instant| at.elapsed() >= SHOWN)
            {
                shown = Some(Instant::now());
                downloads_notify::open_window();
            }
        }
    }
    open.store(false, Ordering::Relaxed);
    shared.changed.notify_all();
    let _ = telling.join();
    let _ = writer
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .shutdown(Shutdown::Both);
    let mut engine = shared.lock();
    let gone = engine.browsers.get_mut(id).is_some_and(|link| {
        link.sessions = link.sessions.saturating_sub(1);
        if link.sessions == 0 {
            link.acts.clear();
        }
        crate::downloads_connect::closed(link, bye);
        link.sessions == 0
    });
    // The browser closed with files on their way: they stopped there (a
    // private window's leave: downloads_private.rs)
    if gone {
        for item in engine.items.iter_mut() {
            if item.mirror && item.browser == id && item.state == State::Running {
                item.state = State::Paused;
                item.speed = 0;
                item.left = None;
            }
        }
    }
    engine.changed();
    drop(engine);
    shared.changed.notify_all();
}

/// What the window asked of this browser's lines, the count on its button,
/// the settings it answered hello with, when they change, and the ticks
fn tell(shared: &Shared, writer: &Writer, open: &AtomicBool, id: &str, allowed: &AtomicBool) {
    let mut ticked = Instant::now();
    let mut counted = None;
    let mut said = None;
    while open.load(Ordering::Relaxed) {
        let (acts, busy, running, settings) = {
            let watched = crate::WATCHERS.load(Ordering::Relaxed) > 0;
            let engine = shared.lock();
            let mut engine = shared.wait(engine, Duration::from_secs(2));
            let allowed = allowed.load(Ordering::Relaxed);
            let settings = (
                engine.settings.take && allowed,
                engine.settings.private && allowed,
            );
            let running = running(&engine.items);
            let busy = running > 0
                || watched
                || engine
                    .items
                    .iter()
                    .any(|item| item.browser == id && engine.holds.contains_key(&item.id));
            let acts = engine
                .browsers
                .get_mut(id)
                .map(|link| std::mem::take(&mut link.acts))
                .unwrap_or_default();
            (acts, busy, running, settings)
        };
        if said.is_some_and(|before| before != settings) {
            let (take, private) = settings;
            let message = json!({ "type": "settings", "take": take, "private": private });
            if !send(writer, &message) {
                return;
            }
        }
        said = Some(settings);
        if counted != Some(running) {
            counted = Some(running);
            if !send(writer, &json!({ "type": "count", "running": running })) {
                return;
            }
        }
        for (key, act) in acts {
            if !send(writer, &json!({ "type": "act", "id": key, "act": act })) {
                return;
            }
        }
        if busy && ticked.elapsed() >= TICK {
            ticked = Instant::now();
            if !send(writer, &json!({ "type": "tick" })) {
                return;
            }
        }
    }
}

/// The files downloading now, as the window counts them ("Downloading")
fn running(items: &[Item]) -> usize {
    items
        .iter()
        .filter(|item| item.state == State::Running)
        .count()
}

pub fn heard(
    shared: &Arc<Shared>,
    writer: &Writer,
    browser: &str,
    message: &Value,
    takes: &mut VecDeque<Instant>,
    allowed: bool,
) {
    let n = message.get("n").cloned().unwrap_or(Value::Null);
    let id = message.get("id").and_then(Value::as_u64).unwrap_or(0);
    match message.get("type").and_then(Value::as_str).unwrap_or("") {
        "hello" => {
            let (take, private) = {
                let mut engine = shared.lock();
                let link = engine.browsers.entry(browser.to_owned()).or_default();
                crate::downloads_connect::hello(link, message);
                engine.changed();
                (engine.settings.take, engine.settings.private)
            };
            // "window": the button may open it (Downloads allowed here).
            // "private": private windows' files may come (protocol 2)
            let hello = json!({
                "type": "hello",
                "n": n,
                "version": 2,
                "take": take && allowed,
                "window": allowed,
                "private": private && allowed,
            });
            send(writer, &hello);
        }
        "take" => {
            takes.retain(|at: &Instant| at.elapsed() < Duration::from_secs(60));
            if takes.len() >= MOST_TAKES {
                send(writer, &json!({ "type": "taken", "n": n, "ok": false }));
                return;
            }
            takes.push_back(Instant::now());
            // Its own thread: the browser goes on telling meanwhile
            let (shared, writer, browser, message) = (
                shared.clone(),
                writer.clone(),
                browser.to_owned(),
                message.clone(),
            );
            std::thread::spawn(move || {
                let taken = take(&shared, &browser, &message, allowed);
                shared.changed.notify_all();
                let answer = match taken {
                    Ok(_) => json!({ "type": "taken", "n": n, "ok": true }),
                    Err(why) => json!({ "type": "taken", "n": n, "ok": false, "why": why }),
                };
                send(&writer, &answer);
            });
            return;
        }
        "released" => shared.lock().release(browser, id),
        "untake" => shared.lock().untake(browser, id),
        "mirror" => {
            if let Some(items) = message.get("items").and_then(Value::as_array) {
                shared.lock().mirror(browser, items);
            }
        }
        "erased" => {
            if let Some(ids) = message.get("ids").and_then(Value::as_array) {
                let ids: Vec<u64> = ids.iter().filter_map(Value::as_u64).collect();
                shared.lock().erased(browser, &ids);
            }
        }
        _ => return,
    }
    shared.changed.notify_all();
}

/// A file the browser hands over. The engine takes it only when the person
/// lets it, and the site gives it the same file, in parts, with what proves
/// it will not change, else the browser keeps it.
fn take(
    shared: &Shared,
    browser: &str,
    message: &Value,
    allowed: bool,
) -> Result<u64, &'static str> {
    let text = |key: &str| message.get(key).and_then(Value::as_str).unwrap_or("");
    let link = text("link").trim();
    let private = message.get("private").and_then(Value::as_bool) == Some(true);
    if !allowed || (private && !shared.lock().settings.private) {
        return Err("off");
    }
    if !list::is_web_link(link) || link.len() > 8 * 1024 {
        return Err("link");
    }
    if message.get("menu").and_then(Value::as_bool) == Some(true) {
        // "Always ask where to save files": Add links opens with the link (a
        // private window's file goes to the Downloads folder unasked)
        if !private && shared.lock().settings.ask {
            downloads_notify::open_window_with(link);
            return Ok(0);
        }
        // "Download with Sterenn": a link, as if added in the window
        let mut engine = shared.lock();
        let newest = engine.items.iter().map(|item| item.id).max().unwrap_or(0);
        let id = engine.add(link).ok_or("full")?;
        if let Some(item) = engine.item_mut(id).filter(|item| item.browser.is_empty()) {
            item.browser = browser.to_owned();
            // A line already on its way keeps its own
            item.private = private && id > newest;
        }
        if id > newest {
            engine.starting.insert(id);
        }
        return Ok(id);
    }
    let size = message
        .get("size")
        .and_then(Value::as_u64)
        .filter(|size| *size >= list::LARGE)
        .ok_or("small")?;
    let name = files::clean_name(text("name"));
    if list::is_program(&name) {
        return Err("program");
    }
    let (folders, on) = {
        let engine = shared.lock();
        (
            [engine.folder.clone(), engine.target()],
            engine.settings.take,
        )
    };
    if !on {
        return Err("off");
    }
    // The file stays where the browser would have put it: the Downloads
    // folder, or the one chosen in Settings
    let given = Path::new(text("folder"));
    let Some(folder) = folders.iter().find(|folder| same_folder(given, folder)) else {
        return Err("folder");
    };
    let answer = fetch::probe_within(link, Some(LOOK)).map_err(|_| "site")?;
    let same = answer.code == 206
        && answer.from == Some(0)
        && answer.total == Some(size)
        && !answer.validator().is_empty();
    if !same {
        return Err("site");
    }
    let key = message.get("id").and_then(Value::as_u64).unwrap_or(0);
    let mut engine = shared.lock();
    let id = engine
        .taken(browser, key, link, &answer, &name, private)
        .ok_or("full")?;
    if engine.holds.contains_key(&id)
        && let Some(item) = engine.item_mut(id).filter(|item| item.got == 0)
    {
        item.folder.clone_from(folder);
    }
    Ok(id)
}

/// The browser's folder is the Downloads folder (a path may go through a
/// link, as /home through /var/home)
fn same_folder(given: &Path, folder: &Path) -> bool {
    given.is_absolute()
        && match (given.canonicalize(), folder.canonicalize()) {
            (Ok(given), Ok(folder)) => given == folder,
            _ => false,
        }
}

/// A browser's state word, and its error, as a line's state. None: the
/// line goes (canceled in the browser)
fn state_of(state: &str, paused: bool, error: &str, retried: bool) -> Option<State> {
    match state {
        "complete" => Some(State::Done),
        "in_progress" if paused => Some(State::Paused),
        "in_progress" => Some(State::Running),
        "interrupted" if error == "USER_CANCELED" => None,
        // The extension starts it again by itself
        "interrupted" if retried => Some(State::Offline),
        "interrupted" => Some(State::Failed),
        _ => None,
    }
}

impl Engine {
    /// The line for a file a browser handed over, held until the browser
    /// let go of its own copy (released), for its name
    pub fn taken(
        &mut self,
        browser: &str,
        key: u64,
        link: &str,
        answer: &Answer,
        name: &str,
        private: bool,
    ) -> Option<u64> {
        let newest = self.items.iter().map(|item| item.id).max().unwrap_or(0);
        let id = self.add(link)?;
        // Already held for another of the browser's downloads (the link
        // clicked twice): that one lets go of it
        let held = self.holds.contains_key(&id);
        let item = self.item_mut(id)?;
        if item.name.is_empty() && item.got == 0 && !held {
            item.private = private && id > newest;
            item.browser = browser.to_owned();
            item.key = key;
            item.size = answer.total;
            item.resumable = true;
            self.wanted.insert(id, name.to_owned());
            self.holds.insert(id, Instant::now());
        } else if item.state == State::Paused {
            // The same file, asked for again: it goes on
            self.command("resume", id);
        }
        self.changed();
        Some(id)
    }

    /// The line held for a file the browser handed over. Only a held one:
    /// the browser numbers its downloads from 1 again after a restart.
    fn handed(&self, browser: &str, key: u64) -> Option<u64> {
        self.items
            .iter()
            .find(|item| {
                !item.mirror
                    && item.browser == browser
                    && item.key == key
                    && self.holds.contains_key(&item.id)
            })
            .map(|item| item.id)
    }

    /// The browser canceled its own download: the engine's goes on, and
    /// the browser's line for it, if it told about it before, goes (also
    /// when the engine already had that file on its way)
    pub fn release(&mut self, browser: &str, key: u64) {
        if let Some(id) = self.handed(browser, key) {
            self.holds.remove(&id);
            self.tell_started(id);
        }
        self.items.retain(|item| {
            !(item.mirror
                && item.browser == browser
                && item.key == key
                && item.state.is_unfinished())
        });
        self.changed();
    }

    /// "Downloads takes care of it": told once the browser let go of the
    /// file, or once the line has a name (the browser's menu)
    pub fn tell_started(&mut self, id: u64) {
        let Some(item) = self.item(id).filter(|item| item.state.is_unfinished()) else {
            return;
        };
        let mut item = item.clone();
        if item.name.is_empty() {
            item.name = self.wanted.get(&id).cloned().unwrap_or_default();
        }
        if !item.name.is_empty() {
            self.events.push(Event::Started(item));
        }
    }

    /// The browser finished first: the engine's line goes
    pub fn untake(&mut self, browser: &str, key: u64) {
        let Some(id) = self.handed(browser, key) else {
            return;
        };
        self.holds.remove(&id);
        self.wanted.remove(&id);
        if let Some(job) = self.jobs.get(&id) {
            job.stop.store(DELETE, Ordering::Relaxed);
        } else if self.item(id).is_some_and(|item| item.got == 0) {
            self.items.retain(|item| item.id != id);
        }
        self.changed();
    }

    /// How the browser's own downloads go
    pub fn mirror(&mut self, browser: &str, items: &[Value]) {
        for value in items.iter().take(MOST_MIRRORED) {
            self.mirror_one(browser, value);
        }
        self.trim();
        self.changed();
    }

    fn mirror_one(&mut self, browser: &str, value: &Value) -> Option<()> {
        let text = |key: &str| value.get(key).and_then(Value::as_str).unwrap_or("");
        let number = |key: &str| value.get(key).and_then(Value::as_u64);
        let key = number("id")?;
        let link = text("link").trim();
        let link = if list::is_web_link(link) && link.len() <= 8 * 1024 {
            link
        } else {
            ""
        };
        // Its start: the same download across the browser's restarts
        // (its numbers start again from 1)
        let started = number("started").unwrap_or(0) / 1000;
        let path = Path::new(text("file"));
        let name = path.file_name()?.to_str()?.to_owned();
        let folder = path.parent().filter(|folder| folder.is_absolute())?;
        if path.as_os_str().len() > 4096 || name.chars().any(char::is_control) {
            return None;
        }
        let retried = value.get("retry").and_then(Value::as_bool) == Some(true);
        let paused = value.get("paused").and_then(Value::as_bool) == Some(true);
        let private = value.get("private").and_then(Value::as_bool) == Some(true);
        if private && !self.settings.private {
            return None;
        }
        let at = self.items.iter().position(|item| {
            item.mirror && item.browser == browser && item.added == started && item.link == link
        });
        let Some(state) = state_of(text("state"), paused, text("error"), retried) else {
            if let Some(at) = at {
                self.items.remove(at);
            }
            return None;
        };
        // An ended private download left the list: it does not come back
        if private && at.is_none() && state == State::Done {
            return None;
        }
        let at = match at {
            Some(at) => at,
            None => {
                let id = self.next_id();
                let mut item = Item::new(id, link, folder, started);
                item.browser = browser.to_owned();
                item.mirror = true;
                item.private = private;
                self.items.push(item);
                self.items.len() - 1
            }
        };
        let got = number("got").unwrap_or(0);
        let now = Instant::now();
        let sample = self.samples.get(&self.items[at].id).copied();
        // The number is this download's now: a line that had it is from
        // before the browser restarted, and the browser no longer knows it
        for (n, other) in self.items.iter_mut().enumerate() {
            if n != at && other.mirror && other.browser == browser && other.key == key {
                other.key = NO_KEY;
            }
        }
        let item = &mut self.items[at];
        item.key = key;
        item.name = name;
        item.folder = folder.to_owned();
        item.size = number("size").filter(|size| *size > 0);
        item.mime = text("mime").chars().take(128).collect();
        if state == State::Done && item.state != State::Done {
            item.ended = number("ended").map_or_else(list::now, |ended| ended / 1000);
        }
        item.state = state;
        // Its speed, from how much came since it was last told
        match sample {
            Some((then, before)) if state == State::Running && got >= before => {
                let seconds = now.duration_since(then).as_secs_f64();
                if seconds >= 0.5 {
                    let speed = ((got - before) as f64 / seconds) as u64;
                    item.speed = (item.speed + speed) / 2;
                    self.samples.insert(item.id, (now, got));
                }
            }
            _ => {
                item.speed = 0;
                self.samples.insert(item.id, (now, got));
            }
        }
        item.got = got;
        item.left = match (item.size, item.speed) {
            (Some(size), speed) if speed > 0 && state == State::Running => {
                Some(size.saturating_sub(got) / speed)
            }
            _ => None,
        };
        if state != State::Running {
            item.speed = 0;
            self.samples.remove(&item.id);
        }
        Some(())
    }

    /// Lines the browser removed from its own list
    pub fn erased(&mut self, browser: &str, keys: &[u64]) {
        self.items
            .retain(|item| !(item.mirror && item.browser == browser && keys.contains(&item.key)));
        self.changed();
    }

    /// The window's request on a line the browser receives: the browser
    /// does it, if it is there to hear it
    pub fn ask_browser(&mut self, at: usize, what: &str) -> bool {
        let item = &self.items[at];
        let act = match (what, item.state) {
            ("pause", State::Running) => "pause",
            ("resume", State::Paused | State::Offline | State::Failed) => "resume",
            ("stop", state) if state.is_unfinished() => "cancel",
            _ => return false,
        };
        let key = item.key;
        if key == NO_KEY {
            return false;
        }
        let Some(link) = self
            .browsers
            .get_mut(&item.browser)
            .filter(|link| link.sessions > 0)
        else {
            return false;
        };
        link.acts.push((key, act));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn engine() -> Engine {
        let folder = std::env::temp_dir().join(format!("sterenn-dl-mirror-{}", std::process::id()));
        Engine::load(&folder, &folder.join("state"))
    }

    fn told(id: u64, state: &str, got: u64) -> Value {
        json!({
            "id": id, "link": "https://example.org/a.pdf", "file": "/home/a/Downloads/a.pdf",
            "size": 1000, "got": got, "state": state, "started": 1_700_000_000_000u64,
        })
    }

    #[test]
    fn a_browser_download_shows_and_goes() {
        let mut engine = engine();
        engine.mirror(FIREFOX, &[told(3, "in_progress", 100)]);
        assert_eq!(engine.items.len(), 1);
        let item = &engine.items[0];
        assert!(item.mirror && item.state == State::Running && item.name == "a.pdf");
        // The same download, told again: the same line
        engine.mirror(FIREFOX, &[told(3, "complete", 1000)]);
        assert_eq!(engine.items.len(), 1);
        assert_eq!(engine.items[0].state, State::Done);
        assert!(engine.items[0].ended > 0);
        // Never a download the engine would wait for or start
        assert!(!engine.busy());
        assert!(engine.plan(Instant::now(), true).is_empty());
        // The browser's numbers start again after a restart: the start tells
        let mut other = told(3, "in_progress", 5);
        other["started"] = json!(1_700_000_500_000u64);
        engine.mirror(FIREFOX, &[other]);
        assert_eq!(engine.items.len(), 2);
        // The number is the new download's: the earlier one stays listed
        engine.erased(FIREFOX, &[3]);
        assert_eq!(engine.items.len(), 1);
        assert_eq!(engine.items[0].state, State::Done);
    }

    #[test]
    fn what_a_browser_cannot_tell() {
        let mut engine = engine();
        let mut cancelled = told(1, "interrupted", 10);
        cancelled["error"] = json!("USER_CANCELED");
        let mut relative = told(2, "complete", 10);
        relative["file"] = json!("a.pdf");
        let mut odd = told(3, "complete", 10);
        odd["file"] = json!("/home/a/Downloads/a\u{7}.pdf");
        let mut no_link = told(4, "complete", 10);
        no_link["link"] = json!("javascript:alert(1)");
        engine.mirror(FIREFOX, &[cancelled, relative, odd, no_link]);
        assert_eq!(engine.items.len(), 1);
        assert_eq!(engine.items[0].link, "");
        assert_eq!(engine.items[0].site(), "");
    }

    #[test]
    fn the_window_asks_the_browser() {
        let mut engine = engine();
        engine.mirror(FIREFOX, &[told(8, "in_progress", 100)]);
        let id = engine.items[0].id;
        // The browser is not there to hear it
        assert!(!engine.command("pause", id));
        engine.browsers.entry(FIREFOX.into()).or_default().sessions = 1;
        assert!(engine.command("pause", id));
        assert!(!engine.command("first", id));
        assert_eq!(engine.browsers[FIREFOX].acts, vec![(8, "pause")]);
        // A line the browser received is only removed from the list
        engine.mirror(FIREFOX, &[told(8, "complete", 1000)]);
        assert!(engine.command("forget", id));
        assert!(engine.items.is_empty());
    }

    #[test]
    fn a_private_download_only_when_asked() {
        let mut engine = engine();
        let mut private = told(5, "in_progress", 100);
        private["private"] = json!(true);
        engine.mirror(FIREFOX, &[private.clone()]);
        assert!(engine.items.is_empty());
        engine.settings.private = true;
        engine.browsers.entry(FIREFOX.into()).or_default().sessions = 1;
        engine.mirror(FIREFOX, &[private.clone()]);
        assert!(engine.items[0].private);
        // Ended: it leaves, and the browser's list does not bring it back
        private["state"] = json!("complete");
        engine.mirror(FIREFOX, &[private.clone()]);
        assert!(engine.tidy_private());
        engine.mirror(FIREFOX, &[private]);
        assert!(engine.items.is_empty());
    }

    #[test]
    fn states() {
        assert_eq!(
            state_of("in_progress", true, "", false),
            Some(State::Paused)
        );
        assert_eq!(
            state_of("interrupted", false, "NETWORK_FAILED", true),
            Some(State::Offline)
        );
        assert_eq!(
            state_of("interrupted", false, "NETWORK_FAILED", false),
            Some(State::Failed)
        );
        assert_eq!(state_of("interrupted", false, "USER_CANCELED", true), None);
        assert_eq!(state_of("nonsense", false, "", false), None);
    }

    #[test]
    fn a_file_on_its_way_asked_again() {
        let mut engine = engine();
        let link = "https://example.org/a.iso";
        let answer = Answer {
            total: Some(list::LARGE),
            ..Answer::default()
        };
        let first = engine
            .taken(FIREFOX, 1, link, &answer, "a.iso", false)
            .unwrap();
        engine.release(FIREFOX, 1);
        // Told once the browser let go of its copy, by the name it gave
        let started = |engine: &Engine| {
            engine
                .events
                .iter()
                .filter_map(|event| match event {
                    Event::Started(item) => Some((item.id, item.name.clone())),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(started(&engine), [(first, "a.iso".to_owned())]);
        engine.item_mut(first).unwrap().name = "a.iso".into();
        engine.item_mut(first).unwrap().state = State::Paused;
        // Clicked again in the browser while the engine has it: the same
        // line goes on, and the browser's line for it goes with its copy
        let mut again = told(2, "in_progress", 0);
        again["link"] = json!(link);
        again["size"] = json!(null);
        engine.mirror(FIREFOX, &[again]);
        assert_eq!(
            engine.taken(FIREFOX, 2, link, &answer, "a(1).iso", false),
            Some(first)
        );
        assert_eq!(engine.item(first).unwrap().state, State::Waiting);
        engine.release(FIREFOX, 2);
        assert_eq!(engine.items.len(), 1);
        assert!(!engine.items[0].mirror);
        // Already told
        assert_eq!(started(&engine).len(), 1);
    }

    #[test]
    fn told_when_the_browser_is_slow_to_let_go() {
        let mut engine = engine();
        let answer = Answer {
            total: Some(list::LARGE),
            ..Answer::default()
        };
        let link = "https://example.org/d.iso";
        let id = engine
            .taken(FIREFOX, 4, link, &answer, "d.iso", false)
            .unwrap();
        engine.wake(Instant::now());
        assert!(engine.events.is_empty());
        let long_ago = Instant::now().checked_sub(Duration::from_secs(15));
        engine.holds.insert(id, long_ago.unwrap());
        engine.wake(Instant::now());
        assert!(matches!(engine.events.as_slice(), [Event::Started(item)] if item.name == "d.iso"));
        // Ended meanwhile: nothing to tell
        engine.events.clear();
        engine.item_mut(id).unwrap().state = State::Done;
        engine.tell_started(id);
        assert!(engine.events.is_empty());
    }

    #[test]
    fn a_number_the_browser_gives_again() {
        let mut engine = engine();
        // Yesterday's download 3, and today's (the browser restarted)
        engine.mirror(FIREFOX, &[told(3, "complete", 1000)]);
        let old = engine.items[0].id;
        let mut today = told(3, "in_progress", 10);
        today["started"] = json!(1_700_100_000_000u64);
        engine.mirror(FIREFOX, &[today]);
        assert_eq!(engine.item(old).unwrap().key, NO_KEY);
        // The window cannot reach yesterday's through today's number
        engine.item_mut(old).unwrap().state = State::Paused;
        engine.browsers.entry(FIREFOX.into()).or_default().sessions = 1;
        assert!(!engine.command("stop", old));
        assert!(engine.browsers[FIREFOX].acts.is_empty());
        // An older line the engine took with that number is left alone
        let answer = Answer {
            total: Some(list::LARGE),
            ..Answer::default()
        };
        let taken = engine
            .taken(
                FIREFOX,
                3,
                "https://example.org/b.iso",
                &answer,
                "b.iso",
                false,
            )
            .unwrap();
        engine.holds.clear();
        let newer = engine
            .taken(
                FIREFOX,
                3,
                "https://example.org/c.iso",
                &answer,
                "c.iso",
                false,
            )
            .unwrap();
        engine.release(FIREFOX, 3);
        assert!(!engine.holds.contains_key(&newer));
        engine.untake(FIREFOX, 3);
        assert!(engine.item(taken).is_some() && engine.item(newer).is_some());
    }

    const FIREFOX: &str = "org.mozilla.firefox";
}
