// The engine's list and its rules: what each line becomes after a request,
// the queue (six downloads, two large files at a time, twelve connections
// in all), the person's commands, and the journal that keeps it all across
// a sign-out or a power cut (~/.local/state/sterenn-downloads/list.json).

use crate::downloads_fetch::Failure;
use crate::downloads_files as files;
use crate::downloads_torrent as torrent;
use crate::downloads_video as video;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering};
use std::time::{Duration, Instant};
use sterenn_core::downloads_list::{self as list, Item, Problem, Settings, State, step};

/// Connections for all the files at once
pub const CONNECTIONS: usize = 12;
/// Parts of one file at once, at most
pub const PARTS: usize = 8;
const MOST_LARGE: usize = 2;
const MOST_RUNNING: usize = 6;
/// Lines in the list at most: the oldest finished ones go first
const MOST_LINES: usize = 2_000;
/// Downloads not arrived yet, at most
const MOST_UNFINISHED: usize = 200;
/// "Remove from list" can be undone this long
const UNDO: Duration = Duration::from_secs(60);
/// A browser that is slow to let go of its file holds its line this long
const HOLD: Duration = Duration::from_secs(15);
/// A line that waits for room on the disk: how often the disk is looked at
const FULL_LOOK: Duration = Duration::from_secs(5);
/// A site that keeps answering with an error is given up after this many tries
const MOST_BUSY: u32 = 30;
/// The same file changing on the site again and again
const MOST_CHANGED: u32 = 3;

/// What the engine asks of a running download
pub const GO: u8 = 0;
pub const PAUSE: u8 = 1;
/// Stop it and delete what was received
pub const DELETE: u8 = 2;
/// Back to the queue ("Download first" put another before it)
pub const WAIT: u8 = 3;

/// A download that runs: what the engine asks of it, and its connections
pub struct Job {
    pub stop: AtomicU8,
    /// Connections at work (the first one counts from the start)
    pub active: AtomicUsize,
    /// Its share of the connections now
    pub most: AtomicUsize,
    /// A large file the site lets come in parts
    pub multi: AtomicBool,
}

impl Job {
    pub fn new() -> Job {
        Job {
            stop: AtomicU8::new(GO),
            active: AtomicUsize::new(1),
            most: AtomicUsize::new(1),
            multi: AtomicBool::new(false),
        }
    }

    pub fn asked(&self) -> u8 {
        self.stop.load(Ordering::Relaxed)
    }

    pub fn active(&self) -> usize {
        self.active.load(Ordering::Relaxed)
    }

    pub fn most(&self) -> usize {
        self.most.load(Ordering::Relaxed)
    }

    pub fn multi(&self) -> bool {
        self.multi.load(Ordering::Relaxed)
    }
}

/// What a notification tells
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Arrived(Item),
    NeedsYou(Item),
}

/// What a link gave when the window looked at it, used when it is added
#[derive(Clone, Debug)]
pub struct Looked {
    pub at: Instant,
    pub size: Option<u64>,
    pub resumable: bool,
}

pub use crate::downloads_connect::Link;

struct Retry {
    at: Instant,
    tries: u32,
    changed: u32,
}

pub struct Engine {
    pub items: Vec<Item>,
    pub settings: Settings,
    pub folder: PathBuf,
    state_folder: PathBuf,
    next: u64,
    pub jobs: HashMap<u64, Arc<Job>>,
    retries: HashMap<u64, Retry>,
    stash: Vec<(Instant, Item)>,
    pub looked: HashMap<String, Looked>,
    /// The most connections a site accepted, once it refused one more
    /// (for as long as the engine runs)
    site_most: HashMap<String, usize>,
    /// The fastest the downloads went together, bytes a second
    pub peak: u64,
    /// Grows with each change the window should see
    pub generation: u64,
    dirty: bool,
    frozen: bool,
    pub events: Vec<Event>,
    /// The browsers, by Flatpak id
    pub browsers: HashMap<String, Link>,
    /// Lines a browser handed over, held until it let go of its own file
    pub holds: HashMap<u64, Instant>,
    /// The name a browser had given the file it handed over
    pub wanted: HashMap<u64, String>,
    /// A browser's line: its bytes when last told, for its speed
    pub samples: HashMap<u64, (Instant, u64)>,
    pub video: video::Memory,
    pub torrent: torrent::Memory,
}

impl Engine {
    /// The list as the journal kept it: what was running waits for its
    /// turn, and only what is surely on the disk counts
    pub fn load(folder: &Path, state_folder: &Path) -> Engine {
        let path = state_folder.join(list::LIST);
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let value: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        // (a list that cannot be read is kept aside, not written over)
        if !value.is_object() && !text.is_empty() {
            eprintln!("{}: unreadable, kept aside", path.display());
            let _ = std::fs::rename(&path, path.with_extension("json.unreadable"));
        }
        let oldest = list::now().saturating_sub(list::KEPT_DAYS * 86_400);
        let mut items: Vec<Item> = value
            .get("items")
            .and_then(Value::as_array)
            .map(|items| items.iter().filter_map(Item::from_json).collect())
            .unwrap_or_default();
        items.retain(|item| item.state.is_unfinished() || item.ended.max(item.added) >= oldest);
        for item in items.iter_mut().filter(|item| !item.mirror) {
            if item.state == State::Running {
                item.state = State::Waiting;
            }
            // A torrent's service tells what it holds once it runs again
            if item.state.is_unfinished() && item.torrent.is_none() {
                item.got = item.parts.iter().map(|part| part.got).sum();
                let part = item.part_path();
                if !item.parts.is_empty() && files::open_part(&part).is_err() {
                    item.parts.clear();
                    item.got = 0;
                }
            }
            item.speed = 0;
            item.left = None;
        }
        for item in items.iter_mut().filter(|item| item.mirror) {
            item.speed = 0;
            item.left = None;
        }
        let browsers = crate::downloads_connect::links_from(&value);
        let next = items.iter().map(|item| item.id + 1).max().unwrap_or(1);
        let next = next.max(value.get("next").and_then(Value::as_u64).unwrap_or(1));
        Engine {
            items,
            settings: Settings::from_json(value.get("settings").unwrap_or(&Value::Null)),
            folder: folder.to_owned(),
            state_folder: state_folder.to_owned(),
            next,
            jobs: HashMap::new(),
            retries: HashMap::new(),
            stash: Vec::new(),
            looked: HashMap::new(),
            site_most: HashMap::new(),
            peak: value.get("peak").and_then(Value::as_u64).unwrap_or(0),
            generation: 1,
            dirty: false,
            frozen: sterenn_core::state_files::newer(&value, "version", 1),
            events: Vec::new(),
            browsers,
            holds: HashMap::new(),
            wanted: HashMap::new(),
            samples: HashMap::new(),
            video: video::Memory::default(),
            torrent: torrent::Memory::default(),
        }
    }

    /// Something the window shows changed
    pub fn changed(&mut self) {
        self.generation += 1;
        self.dirty = true;
    }

    /// The journal, written whole then put in place in one step, readable
    /// by the account only; and the mark that brings the engine back at
    /// the next sign-in while something is still to come (not over a newer list)
    pub fn save(&mut self) -> std::io::Result<()> {
        if !self.dirty || self.frozen {
            return Ok(());
        }
        std::fs::create_dir_all(&self.state_folder)?;
        std::fs::set_permissions(&self.state_folder, std::fs::Permissions::from_mode(0o700))?;
        // A private window's line is never written down
        let items: Vec<Value> = self
            .items
            .iter()
            .filter(|item| !item.private)
            .map(|item| item.to_json(true))
            .collect();
        let mut journal = json!({
            "version": 1,
            "next": self.next,
            "peak": self.peak,
            "settings": self.settings.to_json(),
            "items": items,
        });
        if let Some(journal) = journal.as_object_mut() {
            crate::downloads_connect::links_into(&self.browsers, journal);
        }
        let text = journal.to_string();
        let path = self.state_folder.join(list::LIST);
        let temporary = self.state_folder.join(format!(".{}.tmp", list::LIST));
        let _ = std::fs::remove_file(&temporary);
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW)
            .open(&temporary)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        std::fs::rename(&temporary, &path)?;
        let mark = self.state_folder.join(list::UNFINISHED);
        if self
            .items
            .iter()
            .any(|item| item.state.is_coming() && !item.mirror && !item.private)
        {
            std::fs::write(mark, b"")?;
        } else if mark.exists() {
            std::fs::remove_file(mark)?;
        }
        self.dirty = false;
        Ok(())
    }

    pub fn item(&self, id: u64) -> Option<&Item> {
        self.items.iter().find(|item| item.id == id)
    }

    pub fn item_mut(&mut self, id: u64) -> Option<&mut Item> {
        self.items.iter_mut().find(|item| item.id == id)
    }

    /// The names the other lines hold or will hold in the folder
    pub fn name_taken(&self, id: u64, name: &str) -> bool {
        self.items
            .iter()
            .any(|item| item.id != id && item.name == name && item.state != State::Failed)
    }

    /// A number for a new line
    pub fn next_id(&mut self) -> u64 {
        let id = self.next;
        self.next += 1;
        id
    }

    /// A new line for a link; the window looked at it just before, most
    /// of the time, which tells its size for the queue
    pub fn add(&mut self, link: &str) -> Option<u64> {
        let link = link.trim();
        let unfinished = self
            .items
            .iter()
            .filter(|item| item.state.is_unfinished() && !item.mirror)
            .count();
        if !list::is_web_link(link) || unfinished >= MOST_UNFINISHED {
            return None;
        }
        // Already on its way: the same line stays, never a second copy
        if let Some(item) = self
            .items
            .iter()
            .find(|item| item.state.is_unfinished() && !item.mirror && item.link == link)
        {
            return Some(item.id);
        }
        let id = self.next_id();
        let mut item = Item::new(id, link, &self.folder, list::now());
        if let Some(looked) = self
            .looked
            .get(link)
            .filter(|looked| looked.at.elapsed() < Duration::from_secs(600))
        {
            item.size = looked.size;
            item.resumable = looked.resumable;
        }
        self.items.push(item);
        self.trim();
        self.changed();
        Some(id)
    }

    /// The list stays a list: the oldest finished lines go past the limit
    pub fn trim(&mut self) {
        while self.items.len() > MOST_LINES {
            let Some(oldest) = self
                .items
                .iter()
                .enumerate()
                .filter(|(_, item)| !item.state.is_unfinished())
                .min_by_key(|(_, item)| item.ended.max(item.added))
                .map(|(at, _)| at)
            else {
                break;
            };
            self.items.remove(oldest);
        }
    }

    /// The downloads to start now, in the order of the queue: six at a
    /// time, two large files among them, one connection each to begin with
    pub fn plan(&self, now: Instant, allowed: bool) -> Vec<u64> {
        if !allowed {
            return Vec::new();
        }
        let mut used = self.used();
        let mut running = self.jobs.len();
        let mut large = self
            .items
            .iter()
            .filter(|item| self.jobs.contains_key(&item.id) && item.is_large())
            .count();
        let mut waiting: Vec<&Item> = self
            .items
            .iter()
            .filter(|item| item.state == State::Waiting && !self.jobs.contains_key(&item.id))
            .filter(|item| !item.mirror && !self.holds.contains_key(&item.id))
            .filter(|item| {
                self.retries
                    .get(&item.id)
                    .is_none_or(|retry| retry.at <= now)
            })
            .collect();
        waiting.sort_by_key(|item| item.order);
        let mut start: Vec<u64> = Vec::new();
        for item in waiting {
            if running >= MOST_RUNNING || used >= CONNECTIONS {
                break;
            }
            if item.is_large() && large >= MOST_LARGE {
                continue;
            }
            // One video at a time from a site: a list does not look like a
            // flood
            let busy = |id: u64| self.jobs.contains_key(&id) || start.contains(&id);
            if video::site_busy(&self.items, &busy, item) {
                continue;
            }
            used += 1;
            running += 1;
            large += usize::from(item.is_large());
            start.push(item.id);
        }
        start
    }

    /// Connections at work, all downloads together
    fn used(&self) -> usize {
        self.jobs.values().map(|job| job.active()).sum()
    }

    /// One kept for a new download while there is room for one
    fn reserve(&self) -> usize {
        usize::from(self.jobs.len() < MOST_RUNNING)
    }

    /// Each download's share: one connection for a file that comes whole,
    /// the others split between the large ones
    pub fn balance(&self) {
        let multi = self.jobs.values().filter(|job| job.multi()).count();
        if multi == 0 {
            return;
        }
        let whole = self.jobs.len() - multi;
        let share = (CONNECTIONS.saturating_sub(whole + self.reserve()) / multi).clamp(1, PARTS);
        for job in self.jobs.values().filter(|job| job.multi()) {
            job.most.store(share, Ordering::Relaxed);
        }
    }

    /// One more connection for a download that runs: within its share,
    /// `most` (the site's limit, what still helped) and the connections
    /// left, one kept aside
    pub fn grant(&self, id: u64, most: usize) -> bool {
        let Some(job) = self.jobs.get(&id) else {
            return false;
        };
        if self.used() + self.reserve() >= CONNECTIONS || job.active() >= job.most().min(most) {
            return false;
        }
        job.active.fetch_add(1, Ordering::Relaxed);
        true
    }

    /// The most connections a site accepts, as far as the engine knows
    pub fn site_most(&self, site: &str) -> usize {
        self.site_most.get(site).copied().unwrap_or(PARTS)
    }

    /// The site refused one more connection while `most` worked
    pub fn site_refused(&mut self, site: &str, most: usize) {
        let most = most.max(1);
        self.site_most
            .entry(site.to_owned())
            .and_modify(|known| *known = (*known).min(most))
            .or_insert(most);
    }

    /// The connection was lost altogether: the refusals said nothing sure
    pub fn site_forget(&mut self, site: &str) {
        self.site_most.remove(site);
    }

    /// When a waiting line is looked at again (its next try, a browser's
    /// hold on its file, room on the disk); None if no line waits for these
    pub fn next_try(&self, now: Instant) -> Option<Duration> {
        let waits =
            |item: &&Item| !item.mirror && matches!(item.state, State::Offline | State::Waiting);
        let tries = self.items.iter().filter(waits);
        let tries = tries.filter_map(|item| self.retries.get(&item.id));
        let tries = tries.map(|retry| retry.at.saturating_duration_since(now));
        let left = |since: &Instant| HOLD.saturating_sub(since.elapsed());
        let holds = self.holds.values().map(left);
        let full = self.items.iter().any(|item| item.state == State::Full);
        tries.chain(holds).chain(full.then_some(FULL_LOOK)).min()
    }

    /// Lines that waited for the network or the disk come back to the queue
    pub fn wake(&mut self, now: Instant) {
        let mut woken = false;
        // A browser that took long to let go of its file: the line goes on
        self.holds.retain(|_, since| since.elapsed() < HOLD);
        for item in self.items.iter_mut().filter(|item| !item.mirror) {
            let due = self
                .retries
                .get(&item.id)
                .is_none_or(|retry| retry.at <= now);
            if item.state == State::Offline && due {
                item.state = State::Waiting;
                item.step.clear();
                item.wait = None;
                woken = true;
            }
            // The site asked a video to slow down: the minutes left
            if item.state == State::Offline
                && item.step == step::SLOW
                && let Some(retry) = self.retries.get(&item.id)
            {
                let left = Some(retry.at.saturating_duration_since(now).as_secs());
                woken |= left.map(|s| s.div_ceil(60)) != item.wait.map(|s| s.div_ceil(60));
                item.wait = left;
            }
            if item.state == State::Full
                && files::missing(
                    &item.folder,
                    item.size.unwrap_or(0).saturating_sub(item.got),
                )
                .is_none()
            {
                item.state = State::Waiting;
                woken = true;
            }
        }
        self.stash.retain(|(at, _)| at.elapsed() < UNDO);
        self.looked
            .retain(|_, looked| looked.at.elapsed() < Duration::from_secs(600));
        self.video.tidy();
        if woken {
            self.changed();
        }
    }

    /// A download stopped: what its line becomes
    pub fn ended(&mut self, id: u64, result: Result<(), Failure>, asked: u8) {
        self.jobs.remove(&id);
        self.balance();
        let Some(at) = self.items.iter().position(|item| item.id == id) else {
            return;
        };
        let retry = self.retries.entry(id).or_insert(Retry {
            at: Instant::now(),
            tries: 0,
            changed: 0,
        });
        let item = &mut self.items[at];
        item.speed = 0;
        item.left = None;
        item.connections = 0;
        let mut delete = false;
        let arrived = result.is_ok();
        match result {
            Ok(()) => {}
            Err(Failure::Stopped) => match asked {
                PAUSE => item.state = State::Paused,
                DELETE => delete = true,
                _ => item.state = State::Waiting,
            },
            Err(Failure::Offline | Failure::Busy(_)) if asked != GO => {
                item.state = if asked == PAUSE {
                    State::Paused
                } else {
                    State::Waiting
                };
                delete = asked == DELETE;
            }
            Err(Failure::Offline) => {
                retry.tries += 1;
                retry.at = Instant::now() + backoff(retry.tries);
                item.state = State::Offline;
            }
            Err(Failure::Busy(_)) if retry.tries < MOST_BUSY => {
                retry.tries += 1;
                retry.at = Instant::now() + backoff(retry.tries);
                item.state = State::Offline;
            }
            Err(Failure::Busy(_)) => fail(item, Problem::Server),
            Err(Failure::Changed) if retry.changed < MOST_CHANGED => {
                retry.changed += 1;
                item.state = State::Waiting;
            }
            Err(Failure::Changed) => fail(item, Problem::Other),
            // The link no longer gives the file: what arrived waits for a new one
            Err(Failure::Missing | Failure::Denied) if item.got > 0 && item.resumable => {
                item.state = State::Expired;
                self.events.push(Event::NeedsYou(item.clone()));
            }
            Err(Failure::Missing) => fail(item, Problem::Missing),
            Err(Failure::Denied) => fail(item, Problem::Denied),
            Err(Failure::Insecure) => fail(item, Problem::Insecure),
            Err(Failure::Link) => fail(item, Problem::Link),
            Err(Failure::Page) => fail(item, Problem::Page),
            Err(Failure::Full | Failure::Disk(std::io::ErrorKind::StorageFull)) => {
                item.state = State::Full;
                self.events.push(Event::NeedsYou(item.clone()));
            }
            Err(Failure::Disk(_)) => fail(item, Problem::Disk),
            Err(Failure::TooManyRedirects | Failure::Other(_)) => fail(item, Problem::Other),
            Err(Failure::Problem(problem)) => fail(item, problem),
            Err(Failure::Slow(seconds)) => {
                retry.at = Instant::now() + Duration::from_secs(seconds);
                item.state = State::Offline;
                item.step = step::SLOW.to_owned();
                item.wait = Some(seconds);
            }
            Err(Failure::Updated) => item.state = State::Waiting,
        }
        if item.state == State::Failed {
            delete_part(item);
        }
        if delete {
            delete_part(item);
            self.items.remove(at);
        }
        if arrived || delete {
            self.retries.remove(&id);
        }
        self.changed();
    }

    /// The person's command on a line, from the window
    pub fn command(&mut self, what: &str, id: u64) -> bool {
        let job = self.jobs.get(&id).cloned();
        let Some(at) = self.items.iter().position(|item| item.id == id) else {
            // "Undo" after "Remove from list"
            if what == "restore"
                && let Some(n) = self.stash.iter().position(|(_, item)| item.id == id)
            {
                let (_, item) = self.stash.remove(n);
                self.items.push(item);
                self.changed();
                return true;
            }
            return false;
        };
        let state = self.items[at].state;
        if self.items[at].mirror && what != "forget" && what != "again" {
            return self.ask_browser(at, what);
        }
        match what {
            "pause" => match job {
                Some(job) => job.stop.store(PAUSE, Ordering::Relaxed),
                None if state.is_coming() || state == State::Full => {
                    self.items[at].state = State::Paused
                }
                None => return false,
            },
            "resume" => {
                if !state.is_unfinished() || job.is_some() {
                    return false;
                }
                self.items[at].state = State::Waiting;
                self.retries.remove(&id);
            }
            "first" => {
                let order = self.items.iter().map(|item| item.order).min().unwrap_or(0);
                let item = &mut self.items[at];
                item.order = order.saturating_sub(1);
                if matches!(item.state, State::Paused | State::Offline) {
                    item.state = State::Waiting;
                    self.retries.remove(&id);
                }
                self.make_room(id);
            }
            "stop" => match job {
                Some(job) => job.stop.store(DELETE, Ordering::Relaxed),
                None if state.is_unfinished() => {
                    delete_part(&self.items[at]);
                    self.items.remove(at);
                }
                None => return false,
            },
            "forget" => {
                // A browser's own download goes on there: only its line goes
                if state.is_unfinished() && !self.items[at].mirror {
                    return false;
                }
                let item = self.items.remove(at);
                self.stash.push((Instant::now(), item));
            }
            // A video starts again on its own line; a file on a new one
            "again" if self.items[at].video.is_some() => {
                if !video::again(self, id) {
                    return false;
                }
                self.retries.remove(&id);
            }
            "again" if self.items[at].torrent.is_some() => {
                if !torrent::again(self, id) {
                    return false;
                }
                self.retries.remove(&id);
            }
            "again" => {
                let link = self.items[at].link.clone();
                return self.add(&link).is_some();
            }
            _ => return false,
        }
        self.changed();
        true
    }

    /// "Download first" on a large file while two others run: the last
    /// started that can resume goes back to the queue
    fn make_room(&mut self, id: u64) {
        let Some(item) = self.item(id) else {
            return;
        };
        if !item.is_large() || self.jobs.contains_key(&id) {
            return;
        }
        let running: Vec<&Item> = self
            .items
            .iter()
            .filter(|item| self.jobs.contains_key(&item.id) && item.is_large())
            .collect();
        if running.len() < MOST_LARGE {
            return;
        }
        if let Some(last) = running
            .iter()
            .filter(|item| item.resumable)
            .max_by_key(|item| item.order)
            && let Some(job) = self.jobs.get(&last.id)
        {
            job.stop.store(WAIT, Ordering::Relaxed);
        }
    }

    pub fn pause_all(&mut self, pause: bool) {
        let asks: Vec<usize> = (0..self.items.len())
            .filter(|&at| self.items[at].mirror)
            .collect();
        for at in asks {
            let state = self.items[at].state;
            if (pause && state == State::Running) || (!pause && state == State::Paused) {
                self.ask_browser(at, if pause { "pause" } else { "resume" });
            }
        }
        for item in self.items.iter_mut().filter(|item| !item.mirror) {
            if let Some(job) = self.jobs.get(&item.id) {
                if pause {
                    job.stop.store(PAUSE, Ordering::Relaxed);
                }
            } else if pause && (item.state.is_coming() || item.state == State::Full) {
                item.state = State::Paused;
            } else if !pause && item.state == State::Paused {
                item.state = State::Waiting;
            }
        }
        self.retries.clear();
        self.changed();
    }

    /// "Clear the list": every finished line goes (the files stay)
    pub fn clear(&mut self) {
        self.items.retain(|item| item.state.is_unfinished());
        self.changed();
    }

    /// The same file already here: a line with the same link whose file is
    /// still there, or a file of the same name and size in the folder
    pub fn duplicate(&self, link: &str, name: &str, size: Option<u64>) -> Option<PathBuf> {
        let by_link = self
            .items
            .iter()
            .find(|item| item.state == State::Done && item.link == link && item.path().is_file());
        if let Some(item) = by_link {
            return Some(item.path());
        }
        let path = files::inside(&self.folder, name)?;
        let meta = path.symlink_metadata().ok()?;
        (meta.is_file() && Some(meta.len()) == size && size.is_some()).then_some(path)
    }

    /// An expired line of the same file (same name and size): a new link
    /// to it resumes what had arrived
    pub fn expired_twin(&self, id: u64, name: &str, size: Option<u64>) -> Option<u64> {
        self.items
            .iter()
            .find(|item| {
                item.id != id
                    && item.state == State::Expired
                    && item.name == name
                    && item.size == size
                    && size.is_some()
            })
            .map(|item| item.id)
    }

    /// The new line gives its link to the expired one, and goes
    pub fn adopt(&mut self, new: u64, old: u64) {
        let Some(link) = self
            .item(new)
            .map(|item| (item.link.clone(), item.url.clone()))
        else {
            return;
        };
        if let Some(item) = self.item_mut(old) {
            item.link = link.0;
            item.url = link.1;
            item.state = State::Waiting;
            item.order = 0;
        }
        self.retries.remove(&old);
        self.items.retain(|item| item.id != new);
        self.changed();
    }

    /// What the window shows
    pub fn snapshot(&self, allowed: bool) -> Value {
        let items: Vec<Value> = self.items.iter().map(|item| item.to_json(false)).collect();
        let (free, total) = files::space(&self.folder).unwrap_or((0, 0));
        let home = std::env::var_os("HOME")
            .map(std::path::PathBuf::from)
            .unwrap_or_default();
        let browsers = crate::downloads_connect::rows(&self.browsers, &home);
        json!({
            "items": items,
            "settings": self.settings.to_json(),
            "free": free,
            "total": total,
            "allowed": allowed,
            "browsers": browsers,
        })
    }

    /// Something still to come, or running: the engine stays
    pub fn busy(&self) -> bool {
        !self.jobs.is_empty()
            || self
                .items
                .iter()
                .any(|item| item.state.is_coming() && !item.mirror)
    }

    /// The speed "Leave room for the others" allows all files together
    pub fn rate(&self) -> u64 {
        if self.settings.room && self.peak > 0 {
            (self.peak / 2).max(50_000)
        } else {
            0
        }
    }
}

fn fail(item: &mut Item, problem: Problem) {
    item.state = State::Failed;
    item.problem = problem;
}

/// What was received of a line that will not arrive
fn delete_part(item: &Item) {
    if item.video.is_some() {
        video::forget(item);
    } else if item.torrent.is_some() {
        torrent::forget(item);
    } else if !item.name.is_empty()
        && (item.got > 0 || !item.parts.is_empty() || item.state != State::Done)
    {
        let _ = std::fs::remove_file(item.part_path());
    }
}

/// 2 s, 4 s, 8 s... up to two minutes between tries
fn backoff(tries: u32) -> Duration {
    Duration::from_secs(2u64.saturating_pow(tries.min(7)).min(120))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn engine() -> Engine {
        let folder = std::env::temp_dir().join(format!("sterenn-dl-state-{}", std::process::id()));
        Engine::load(&folder, &folder.join("state"))
    }

    fn line(engine: &mut Engine, size: u64) -> u64 {
        let id = engine
            .add(&format!("https://example.org/{}.iso", engine.next))
            .unwrap();
        let item = engine.item_mut(id).unwrap();
        item.size = Some(size);
        item.resumable = true;
        id
    }

    #[test]
    fn two_large_files_at_a_time() {
        let mut engine = engine();
        let a = line(&mut engine, 4_000_000_000);
        let b = line(&mut engine, 4_000_000_000);
        let c = line(&mut engine, 4_000_000_000);
        let small = line(&mut engine, 5_000_000);
        let plan = engine.plan(Instant::now(), true);
        // The third large file waits; the small one goes beside
        assert_eq!(plan, vec![a, b, small]);
        for id in &plan {
            engine.jobs.insert(*id, Arc::new(Job::new()));
        }
        for id in [a, b] {
            engine.jobs[&id].multi.store(true, Ordering::Relaxed);
        }
        engine.balance();
        // Twelve, less the small file's and the one kept for a new download
        assert_eq!(engine.jobs[&a].most(), 5);
        while engine.grant(a, PARTS) {}
        while engine.grant(b, PARTS) {}
        assert!(!engine.grant(small, PARTS), "a small file comes whole");
        assert_eq!((engine.jobs[&a].active(), engine.jobs[&b].active()), (5, 5));
        assert_eq!(engine.used(), 11);
        // A new small file takes the connection kept aside
        let other = line(&mut engine, 5_000_000);
        assert_eq!(engine.plan(Instant::now(), true), vec![other]);
        engine.ended(b, Err(Failure::Stopped), PAUSE);
        assert_eq!(engine.item(b).unwrap().state, State::Paused);
        assert_eq!(engine.plan(Instant::now(), true), vec![c, other]);
        // Alone, a large file may have eight, never more
        engine.jobs.remove(&small);
        engine.balance();
        assert_eq!(engine.jobs[&a].most(), 8);
        // A site that refused a fourth connection gets three at most
        engine.site_refused("example.org", 3);
        engine.site_refused("example.org", 5);
        assert_eq!(engine.site_most("example.org"), 3);
        engine.site_forget("example.org");
        assert_eq!(engine.site_most("example.org"), PARTS);
        // "Download first" on a waiting line
        assert!(engine.command("first", other));
        assert_eq!(engine.plan(Instant::now(), true)[0], other);
        // Not allowed by a parent: nothing starts
        assert_eq!(engine.plan(Instant::now(), false), Vec::<u64>::new());
    }

    #[test]
    fn what_a_failure_gives() {
        let mut engine = engine();
        let id = line(&mut engine, 1_000);
        engine.ended(id, Err(Failure::Offline), GO);
        assert_eq!(engine.item(id).unwrap().state, State::Offline);
        // It waits its turn again only after a moment
        assert!(engine.plan(Instant::now(), true).is_empty());
        engine.wake(Instant::now() + Duration::from_secs(3));
        assert_eq!(engine.item(id).unwrap().state, State::Waiting);
        engine.item_mut(id).unwrap().got = 500;
        engine.ended(id, Err(Failure::Missing), GO);
        assert_eq!(engine.item(id).unwrap().state, State::Expired);
        assert!(matches!(engine.events.last(), Some(Event::NeedsYou(_))));
        let other = line(&mut engine, 1_000);
        engine.ended(other, Err(Failure::Insecure), GO);
        assert_eq!(engine.item(other).unwrap().problem, Problem::Insecure);
        // A new link to the same file takes the expired line's place
        engine.item_mut(id).unwrap().name = "a.iso".into();
        let new = line(&mut engine, 1_000);
        assert_eq!(engine.expired_twin(new, "a.iso", Some(1_000)), Some(id));
        engine.adopt(new, id);
        assert!(engine.item(new).is_none());
        assert_eq!(engine.item(id).unwrap().state, State::Waiting);
    }

    #[test]
    fn remove_then_undo() {
        let mut engine = engine();
        let id = line(&mut engine, 10);
        assert!(!engine.command("forget", id), "not while it is coming");
        engine.item_mut(id).unwrap().state = State::Done;
        assert!(engine.command("forget", id));
        assert!(engine.item(id).is_none());
        assert!(engine.command("restore", id));
        assert!(engine.item(id).is_some());
        assert!(engine.add("file:///etc/passwd").is_none());
        // The same link again while it is coming: still one line
        let coming = line(&mut engine, 10);
        let link = engine.item(coming).unwrap().link.clone();
        let count = engine.items.len();
        assert_eq!(engine.add(&link), Some(coming));
        assert_eq!(engine.items.len(), count);
    }

    #[test]
    fn the_engine_sleeps_until_the_next_try() {
        let mut engine = engine();
        let now = Instant::now();
        assert_eq!(engine.next_try(now), None);
        let id = line(&mut engine, 1_000);
        assert_eq!(engine.next_try(now), None, "a new line starts at once");
        engine.ended(id, Err(Failure::Offline), GO);
        let next = engine.next_try(Instant::now()).unwrap();
        assert!(next > Duration::ZERO && next <= Duration::from_secs(2));
        engine.item_mut(id).unwrap().state = State::Full;
        assert!(engine.next_try(Instant::now()).unwrap() <= FULL_LOOK);
    }

    #[test]
    fn tries_spread_out() {
        assert_eq!(backoff(1), Duration::from_secs(2));
        assert_eq!(backoff(40), Duration::from_secs(120));
    }

    #[test]
    fn journal() {
        let folder =
            std::env::temp_dir().join(format!("sterenn-dl-journal-{}", std::process::id()));
        let state = folder.join("state");
        let mut engine = Engine::load(&folder, &state);
        let id = line(&mut engine, 10);
        engine.item_mut(id).unwrap().state = State::Running;
        engine.settings.room = true;
        engine.save().unwrap();
        assert!(state.join(list::UNFINISHED).exists());
        let mode = std::fs::metadata(state.join(list::LIST))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
        let back = Engine::load(&folder, &state);
        assert_eq!(back.item(id).unwrap().state, State::Waiting);
        assert!(back.settings.room);
        let mut back = back;
        back.item_mut(id).unwrap().state = State::Done;
        back.changed();
        back.save().unwrap();
        assert!(!state.join(list::UNFINISHED).exists());
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
