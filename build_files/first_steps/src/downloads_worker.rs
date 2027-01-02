// One download at work: asks the site what the link gives, names the file,
// receives it into "name.part", notes in the journal only what is surely on
// the disk, and gives the file its name once whole. A large file comes in
// parts side by side: two connections first, one more every few seconds
// while the speed still rises, fewer when the site refuses one, and a
// connection done with its part takes half of the largest one left.

use crate::downloads_fetch::{self as fetch, Answer, Failure, Range, Take};
use crate::downloads_files as files;
use crate::downloads_state::{self as state, Engine, Event, GO, Job};
use std::collections::VecDeque;
use std::fs::File;
use std::os::unix::fs::FileExt;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::Scope;
use std::time::{Duration, Instant};
use sterenn_core::downloads_list::{self as list, Part, State};
use sterenn_core::host;

/// Connections a large file starts with
const FIRST: usize = 2;
/// A part is shared only when each half keeps this much at least
const HALF_LEAST: u64 = 8_000_000;

/// How fast the connections grow (quicker in the tests)
#[cfg(not(test))]
mod pace {
    use std::time::Duration;
    /// How often a download's progress is looked at
    pub const TICK: Duration = Duration::from_millis(500);
    /// How long one more connection runs before its help is measured
    pub const GROW: Duration = Duration::from_secs(3);
    /// After one more did not help, the wait before trying again
    pub const REST: Duration = Duration::from_secs(60);
    /// A connection cut in the middle goes on after this
    pub const AGAIN: Duration = Duration::from_secs(1);
}

#[cfg(test)]
mod pace {
    use std::time::Duration;
    pub const TICK: Duration = Duration::from_millis(50);
    pub const GROW: Duration = Duration::from_millis(400);
    pub const REST: Duration = Duration::from_secs(3);
    pub const AGAIN: Duration = Duration::from_millis(20);
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What the engine's threads share
pub struct Shared {
    engine: Mutex<Engine>,
    /// Woken at each change the window should see
    pub changed: Condvar,
    pub limiter: Limiter,
}

impl Shared {
    pub fn new(engine: Engine) -> Shared {
        Shared {
            engine: Mutex::new(engine),
            changed: Condvar::new(),
            limiter: Limiter::default(),
        }
    }

    pub fn lock(&self) -> MutexGuard<'_, Engine> {
        self.engine.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits for a change, or the time given
    pub fn wait<'a>(
        &self,
        guard: MutexGuard<'a, Engine>,
        most: Duration,
    ) -> MutexGuard<'a, Engine> {
        self.changed
            .wait_timeout(guard, most)
            .map(|(guard, _)| guard)
            .unwrap_or_else(|poisoned| poisoned.into_inner().0)
    }
}

/// "Don’t slow down the internet": all the downloads together receive no
/// more than `rate` bytes a second (0: as fast as they can)
#[derive(Default)]
pub struct Limiter {
    pub rate: AtomicU64,
    bucket: Mutex<Option<(Instant, f64)>>,
}

impl Limiter {
    /// Called after each block received: waits as long as the block takes
    /// at the speed allowed
    pub fn take(&self, bytes: usize) {
        let rate = self.rate.load(Ordering::Relaxed) as f64;
        if rate <= 0.0 {
            return;
        }
        let wait = {
            let mut bucket = self.bucket.lock().unwrap_or_else(PoisonError::into_inner);
            let now = Instant::now();
            let (then, tokens) = bucket.unwrap_or((now, rate));
            let tokens =
                (tokens + now.duration_since(then).as_secs_f64() * rate).min(rate) - bytes as f64;
            *bucket = Some((now, tokens));
            if tokens < 0.0 { -tokens / rate } else { 0.0 }
        };
        if wait > 0.0 {
            std::thread::sleep(Duration::from_secs_f64(wait.min(2.0)));
        }
    }
}

/// Runs a download until it arrives, stops or fails, then tells the engine
pub fn run(shared: Arc<Shared>, id: u64, job: Arc<Job>) {
    let (video, torrent) = shared.lock().item(id).map_or((false, false), |item| {
        (item.video.is_some(), item.torrent.is_some())
    });
    let result = if video {
        crate::downloads_video::fetch(&shared, id, &job)
    } else if torrent {
        crate::downloads_torrent::fetch(&shared, id, &job)
    } else {
        fetch(&shared, id, &job)
    };
    if let Err(failure) = &result {
        eprintln!("Download {id}: {failure:?}");
    }
    shared.lock().ended(id, result, job.asked());
    shared.changed.notify_all();
}

/// A web page rather than a file (unless its name says it is one)
fn is_page(answer: &Answer, name: &str) -> bool {
    let mime = answer
        .mime
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    let page_name = matches!(list::extension(name).as_str(), "htm" | "html" | "xhtml");
    (mime == "text/html" || mime == "application/xhtml+xml") && !page_name
}

/// The line, ready to receive: its name, its parts, its file
struct Ready {
    url: String,
    validator: String,
    size: Option<u64>,
    /// Parts kept in the journal (ranges allowed), else one stream
    ranged: bool,
    parts: Vec<Part>,
    folder: std::path::PathBuf,
    name: String,
    /// What arrived so far (Item::part_path)
    part: std::path::PathBuf,
}

fn prepare(shared: &Shared, id: u64, job: &Job) -> Result<Option<Ready>, Failure> {
    let (link, url) = {
        let engine = shared.lock();
        let item = engine.item(id).ok_or(Failure::Stopped)?;
        (item.link.clone(), item.url.clone())
    };
    let mut answer = fetch::probe(&url);
    // A redirect's target may have expired while the link still leads to the file
    if answer.is_err() && url != link {
        answer = fetch::probe(&link);
    }
    let answer = answer?;
    if job.asked() != GO {
        return Err(Failure::Stopped);
    }
    let ranged = answer.code == 206 && answer.from == Some(0) && answer.total.is_some();
    let size = answer.total;
    let validator = if ranged {
        answer.validator()
    } else {
        String::new()
    };
    let mut engine = shared.lock();
    let folder = engine.folder_of(id)?;
    let named = engine.item(id).is_some_and(|item| !item.name.is_empty());
    if !named {
        let wanted = engine.wanted.remove(&id);
        let raw = wanted
            .or_else(|| files::disposition_name(&answer.disposition))
            .or_else(|| files::link_name(&answer.url))
            .or_else(|| files::link_name(&link))
            .unwrap_or_default();
        let name = files::clean_name(&raw);
        if is_page(&answer, &name) {
            return Err(Failure::Page);
        }
        // A new link to a file whose link had expired: it goes on there
        if let Some(old) = engine.expired_twin(id, &name, size) {
            if let Some(item) = engine.item_mut(id) {
                item.url = answer.url.clone();
            }
            engine.adopt(id, old);
            return Ok(None);
        }
        let name = files::free_name(&folder, &name, |name| engine.name_taken(id, name));
        if let Some(item) = engine.item_mut(id) {
            item.name = name;
        }
    }
    if engine.starting.remove(&id) {
        engine.tell_started(id);
    }
    let large_running = engine
        .items
        .iter()
        .filter(|item| item.id != id && engine.jobs.contains_key(&item.id) && item.is_large())
        .count();
    let item = engine.item_mut(id).ok_or(Failure::Stopped)?;
    // The site's file is no longer the one started: from zero
    let changed = !item.parts.is_empty()
        && (!ranged
            || size != item.size
            || (!item.validator.is_empty() && validator != item.validator));
    if changed || (!ranged && item.got > 0) {
        item.parts.clear();
        item.got = 0;
    }
    item.url = answer.url.clone();
    item.size = size;
    item.resumable = ranged;
    item.validator = validator.clone();
    item.mime = answer.mime.clone();
    if item.is_large() && large_running >= list::MOST_LARGE {
        // Its size is known now: it waits for one of the two large files
        item.state = State::Waiting;
        return Ok(None);
    }
    if files::missing(&folder, size.unwrap_or(0).saturating_sub(item.got)).is_some() {
        return Err(Failure::Full);
    }
    if ranged && item.parts.is_empty() {
        item.parts = vec![Part {
            start: 0,
            end: size.unwrap_or(0),
            got: 0,
        }];
    }
    // Several connections only when the server proves the file stays the same
    job.multi.store(
        ranged && !validator.is_empty() && item.is_large(),
        Ordering::Relaxed,
    );
    item.state = State::Running;
    item.problem = list::Problem::None;
    let part = if item.private {
        item.part_path()
    } else {
        folder.join(format!("{}.part", item.name))
    };
    let ready = Ready {
        url: item.url.clone(),
        validator,
        size,
        ranged,
        parts: if ranged {
            item.parts.clone()
        } else {
            vec![Part {
                start: 0,
                end: size.unwrap_or(u64::MAX),
                got: 0,
            }]
        },
        folder,
        name: item.name.clone(),
        part,
    };
    engine.balance();
    engine.changed();
    drop(engine);
    shared.changed.notify_all();
    Ok(Some(ready))
}

fn fetch(shared: &Shared, id: u64, job: &Job) -> Result<(), Failure> {
    let Some(ready) = prepare(shared, id, job)? else {
        return Ok(());
    };
    let part_path = ready.part.clone();
    let fresh = ready.parts.iter().all(|part| part.got == 0);
    let disk = |error: std::io::Error| Failure::Disk(error.kind());
    files::ready_folder(&ready.folder).map_err(disk)?;
    let file = if fresh {
        // Ours, from an earlier try of this line
        let _ = std::fs::remove_file(&part_path);
        files::create_part(&part_path).map_err(disk)?
    } else {
        match files::open_part(&part_path) {
            Ok(file) => file,
            Err(_) => {
                // Gone while it waited: from zero
                if let Some(item) = shared.lock().item_mut(id) {
                    item.parts.clear();
                    item.got = 0;
                }
                return Err(Failure::Changed);
            }
        }
    };
    let site = list::site(&ready.url).to_owned();
    let work = Work {
        shared,
        id,
        job,
        ready: &ready,
        file: &file,
        slots: Mutex::new(
            ready
                .parts
                .iter()
                .map(|part| Slot::new(*part, false))
                .collect(),
        ),
        alive: AtomicUsize::new(0),
        site_most: AtomicUsize::new(shared.lock().site_most(&site)),
        useful: AtomicUsize::new(state::PARTS),
        refused: AtomicUsize::new(usize::MAX),
        abort: AtomicBool::new(false),
        error: Mutex::new(None),
        site,
    };
    let result = receive(&work);
    match result {
        Err(Failure::Changed) => {
            if let Some(item) = shared.lock().item_mut(id) {
                item.parts.clear();
                item.got = 0;
            }
        }
        // Lost altogether: what the site seemed to refuse may have been the network
        Err(Failure::Offline) => shared.lock().site_forget(&work.site),
        _ => {}
    }
    result?;
    let total: u64 = work.parts().iter().map(|part| part.got).sum();
    drop(work);
    if ready.size.is_some_and(|size| size != total) {
        return Err(Failure::Offline);
    }
    file.sync_all().map_err(disk)?;
    drop(file);
    let mut engine = shared.lock();
    let name = {
        let engine = &*engine;
        files::finish(&part_path, &ready.folder, &ready.name, |name| {
            engine.name_taken(id, name)
        })
        .map_err(disk)?
    };
    let item = engine.item_mut(id).ok_or(Failure::Stopped)?;
    item.name = name;
    item.state = State::Done;
    item.ended = list::now();
    item.size = Some(total);
    item.got = total;
    item.parts.clear();
    item.speed = 0;
    item.left = None;
    let arrived = item.clone();
    engine.events.push(Event::Arrived(arrived));
    engine.changed();
    Ok(())
}

/// A stretch of the file that one connection receives: bytes from `start`
/// to `end`, `got` of them written. Another connection may take the second
/// half of what is left, so `end` and `got` change together, under the lock.
struct Slot {
    start: u64,
    /// (end, got)
    span: Mutex<(u64, u64)>,
    busy: AtomicBool,
}

impl Slot {
    fn new(part: Part, busy: bool) -> Arc<Slot> {
        Arc::new(Slot {
            start: part.start,
            span: Mutex::new((part.end, part.got)),
            busy: AtomicBool::new(busy),
        })
    }

    fn part(&self) -> Part {
        let (end, got) = *lock(&self.span);
        Part {
            start: self.start,
            end,
            got,
        }
    }

    fn busy(&self) -> bool {
        self.busy.load(Ordering::Relaxed)
    }
}

/// What the connections of one download share
struct Work<'a> {
    shared: &'a Shared,
    id: u64,
    job: &'a Job,
    ready: &'a Ready,
    file: &'a File,
    site: String,
    slots: Mutex<Vec<Arc<Slot>>>,
    /// Connections still running (their threads)
    alive: AtomicUsize,
    /// The most the site accepts, and the most that still helped
    site_most: AtomicUsize,
    useful: AtomicUsize,
    /// The site refused one more connection: how many worked then
    /// (usize::MAX: no refusal since last looked)
    refused: AtomicUsize,
    abort: AtomicBool,
    error: Mutex<Option<Failure>>,
}

impl Work<'_> {
    /// The most connections this download may have now
    fn most(&self) -> usize {
        self.job
            .most()
            .min(self.site_most.load(Ordering::Relaxed))
            .min(self.useful.load(Ordering::Relaxed))
            .max(1)
    }

    /// The parts as they stand, in the file's order
    fn parts(&self) -> Vec<Part> {
        let mut parts: Vec<Part> = lock(&self.slots).iter().map(|slot| slot.part()).collect();
        parts.sort_by_key(|part| part.start);
        parts
    }

    /// Something left for one more connection
    fn more_to_share(&self) -> bool {
        lock(&self.slots).iter().any(|slot| {
            let left = slot.part().left();
            left > 0 && (!slot.busy() || left >= 2 * HALF_LEAST)
        })
    }

    /// The next stretch for a connection: one nobody works on, else the
    /// second half of the largest one left. None: nothing to share, and
    /// the connection stops counting at once, under the lock, so that no
    /// stretch is ever left without one
    fn pick(&self) -> Option<Arc<Slot>> {
        let mut slots = lock(&self.slots);
        let free = slots
            .iter()
            .filter(|slot| !slot.busy() && slot.part().left() > 0)
            .min_by_key(|slot| slot.start)
            .cloned();
        if let Some(slot) = free {
            slot.busy.store(true, Ordering::Relaxed);
            return Some(slot);
        }
        let largest = slots
            .iter()
            .filter(|slot| slot.busy())
            .max_by_key(|slot| slot.part().left())
            .cloned();
        if let Some(largest) = largest.filter(|_| self.job.multi()) {
            let mut span = lock(&largest.span);
            let at = largest.start + span.1;
            let left = span.0.saturating_sub(at);
            if left >= 2 * HALF_LEAST {
                let middle = at + left / 2;
                let half = Slot::new(
                    Part {
                        start: middle,
                        end: span.0,
                        got: 0,
                    },
                    true,
                );
                span.0 = middle;
                drop(span);
                slots.push(half.clone());
                return Some(half);
            }
        }
        self.job.active.fetch_sub(1, Ordering::Relaxed);
        None
    }

    /// The connection on `slot` ends early and leaves its stretch to the
    /// others, never the last one. With `beyond`, only while the download
    /// has more connections than it may. Some: how many are left.
    fn leave(&self, slot: &Slot, beyond: bool) -> Option<usize> {
        let _slots = lock(&self.slots);
        let floor = if beyond { self.most() } else { 1 };
        let mut active = self.job.active();
        loop {
            if active <= floor {
                return None;
            }
            match self.job.active.compare_exchange(
                active,
                active - 1,
                Ordering::Relaxed,
                Ordering::Relaxed,
            ) {
                Ok(_) => break,
                Err(now) => active = now,
            }
        }
        slot.busy.store(false, Ordering::Relaxed);
        Some(active - 1)
    }

    /// The download cannot go on: every connection stops
    fn fail(&self, failure: Failure) {
        let mut error = lock(&self.error);
        if error.is_none() || *error == Some(Failure::Stopped) {
            *error = Some(failure);
        }
        self.abort.store(true, Ordering::Relaxed);
    }
}

fn spawn<'scope, 'env>(work: &'env Work<'env>, scope: &'scope Scope<'scope, 'env>) {
    work.alive.fetch_add(1, Ordering::Relaxed);
    scope.spawn(move || connection(work));
}

/// The connections side by side, watched until the last one ends
fn receive(work: &Work) -> Result<(), Failure> {
    std::thread::scope(|scope| {
        // The first one counts from the start
        spawn(work, scope);
        if work.job.multi() {
            for _ in 1..FIRST {
                let most = work.site_most.load(Ordering::Relaxed);
                if work.shared.lock().grant(work.id, most) {
                    spawn(work, scope);
                }
            }
        }
        watch(work, scope);
    });
    if work.job.asked() != GO {
        return Err(Failure::Stopped);
    }
    match lock(&work.error).take() {
        Some(failure) => Err(failure),
        None => Ok(()),
    }
}

/// One connection: stretch after stretch, until nothing is left to share
fn connection(work: &Work) {
    let mut current: Option<Arc<Slot>> = None;
    // Bytes came through it once: a refusal later says nothing of the
    // site's limit (a busy moment, the last connection not closed yet)
    let mut proven = false;
    loop {
        if work.abort.load(Ordering::Relaxed) || work.job.asked() != GO {
            work.job.active.fetch_sub(1, Ordering::Relaxed);
            break;
        }
        let slot = match current.take().or_else(|| work.pick()) {
            Some(slot) => slot,
            None => break,
        };
        let result = stretch(work, &slot);
        proven |= matches!(result, Ok(Ended::Whole) | Err((_, true)));
        let failure = match result {
            Ok(Ended::Whole) => {
                slot.busy.store(false, Ordering::Relaxed);
                continue;
            }
            Ok(Ended::Left) => break,
            // Cut in the middle: on from where it stopped (the validator
            // makes sure it is still the same file)
            Err((Failure::Offline, true))
                if work.ready.ranged && !work.ready.validator.is_empty() =>
            {
                std::thread::sleep(pace::AGAIN);
                current = Some(slot);
                continue;
            }
            Err((failure, _)) => failure,
        };
        // Refused while the others go on: this one goes
        let refused = matches!(
            failure,
            Failure::Offline | Failure::Busy(_) | Failure::Denied
        );
        if let Some(left) = refused.then(|| work.leave(&slot, false)).flatten() {
            if !proven {
                work.refused.fetch_min(left, Ordering::Relaxed);
            }
            break;
        }
        work.fail(failure);
        work.job.active.fetch_sub(1, Ordering::Relaxed);
        break;
    }
    work.alive.fetch_sub(1, Ordering::Relaxed);
}

/// How a connection's stretch ended
enum Ended {
    Whole,
    /// The download had more connections than it may: this one went
    Left,
}

/// One stretch, from where it stopped to its end, which may come closer
/// while it arrives. A failure says whether bytes came first
fn stretch(work: &Work, slot: &Slot) -> Result<Ended, (Failure, bool)> {
    let ready = work.ready;
    let first = slot.part();
    let from = first.start + first.got;
    let range = ready.ranged.then_some(Range {
        from,
        to: Some(first.end - 1),
    });
    let validator = if ready.ranged {
        ready.validator.as_str()
    } else {
        ""
    };
    let mut left = false;
    let mut came = false;
    let mut take = |answer: &Answer, data: &[u8]| {
        // Exactly the bytes asked, of the same file
        let right = if ready.ranged {
            answer.code == 206 && answer.from == Some(from) && answer.total == ready.size
        } else {
            answer.code == 200
        };
        if !right {
            return Take::Fail(Failure::Changed);
        }
        if work.job.asked() != GO || work.abort.load(Ordering::Relaxed) {
            return Take::Enough;
        }
        if work.job.active() > work.most() && work.leave(slot, true).is_some() {
            left = true;
            return Take::Enough;
        }
        let mut span = lock(&slot.span);
        let at = slot.start + span.1;
        let room = span.0.saturating_sub(at);
        let data = &data[..data.len().min(usize::try_from(room).unwrap_or(usize::MAX))];
        if data.is_empty() {
            return Take::Fail(Failure::Changed);
        }
        if let Err(error) = work.file.write_all_at(data, at) {
            return Take::Fail(Failure::Disk(error.kind()));
        }
        span.1 += data.len() as u64;
        let whole = at + data.len() as u64 >= span.0;
        drop(span);
        came = true;
        work.shared.limiter.take(data.len());
        if whole && ready.ranged {
            Take::Enough
        } else {
            Take::More
        }
    };
    let answer = fetch::request(&ready.url, range, validator, &mut take);
    if left {
        return Ok(Ended::Left);
    }
    let reached = slot.part().left() == 0;
    match answer {
        Ok(answer) if reached || (!ready.ranged && !answer.cut) => Ok(Ended::Whole),
        Ok(answer) if answer.cut => Err((Failure::Stopped, came)),
        // The connection ended before the stretch
        Ok(_) => Err((Failure::Offline, came)),
        Err(failure) => Err((failure, came)),
    }
}

/// Bytes a second over the last `window` of the samples
fn rate(seen: &VecDeque<(Instant, u64)>, window: Duration) -> u64 {
    let Some(&(last_at, last)) = seen.back() else {
        return 0;
    };
    let Some(&(first_at, first)) = seen
        .iter()
        .find(|(at, _)| last_at.duration_since(*at) <= window)
    else {
        return 0;
    };
    let time = last_at.duration_since(first_at).as_secs_f64();
    if time <= 0.0 {
        return 0;
    }
    (last.saturating_sub(first) as f64 / time) as u64
}

/// The parts for the journal: one received whole joins the next
fn joined(parts: Vec<Part>) -> Vec<Part> {
    let mut out: Vec<Part> = Vec::with_capacity(parts.len());
    for part in parts {
        match out.last_mut() {
            Some(last) if last.left() == 0 && last.end == part.start => {
                last.end = part.end;
                last.got += part.got;
            }
            _ => out.push(part),
        }
    }
    out
}

/// While the parts arrive: the progress, the journal every two seconds
/// (after the bytes are on the disk), the room on the disk, and one more
/// connection every few seconds while it helps
fn watch<'scope, 'env>(work: &'env Work<'env>, scope: &'scope Scope<'scope, 'env>) {
    let mut seen: VecDeque<(Instant, u64)> = VecDeque::new();
    let mut synced = Instant::now();
    let mut checked = Instant::now();
    // The first try once the first two are well under way
    let mut rest = Instant::now() + pace::GROW;
    // When one more was added, the speed before, and how many then
    let mut trial: Option<(Instant, u64, usize)> = None;
    let measured = pace::GROW * 2 / 3;
    loop {
        let finished = work.alive.load(Ordering::Relaxed) == 0;
        let parts = work.parts();
        let total: u64 = parts.iter().map(|part| part.got).sum();
        let now = Instant::now();
        seen.push_back((now, total));
        while seen.len() > 2 && now.duration_since(seen[0].0) > Duration::from_secs(10) {
            seen.pop_front();
        }
        let speed = rate(&seen, Duration::from_secs(6));
        let keep = work.ready.ranged && (finished || synced.elapsed() >= Duration::from_secs(2));
        // The journal never says more than what is surely on the disk
        let durable = keep && work.file.sync_data().is_ok();
        if durable {
            synced = Instant::now();
        }
        {
            let mut engine = work.shared.lock();
            if let Some(item) = engine.item_mut(work.id) {
                item.got = total;
                item.speed = speed;
                item.left = match (work.ready.size, speed) {
                    (Some(size), speed) if speed > 0 => Some(size.saturating_sub(total) / speed),
                    _ => None,
                };
                item.connections = work.job.active();
                if durable {
                    item.parts = joined(parts);
                }
            }
            if durable {
                engine.changed();
            } else {
                engine.generation += 1;
            }
        }
        work.shared.changed.notify_all();
        if finished {
            break;
        }
        if checked.elapsed() >= Duration::from_secs(15) {
            checked = Instant::now();
            let left = work.ready.size.unwrap_or(0).saturating_sub(total);
            if files::missing(&work.ready.folder, left).is_some() {
                work.fail(Failure::Full);
            }
        }
        let most = work.refused.swap(usize::MAX, Ordering::Relaxed);
        if most != usize::MAX {
            // The site refused one more connection: keep to the number that worked
            work.site_most.fetch_min(most, Ordering::Relaxed);
            work.shared.lock().site_refused(&work.site, most);
            trial = None;
            rest = now + pace::GROW;
        }
        let growing =
            work.job.multi() && work.job.asked() == GO && !work.abort.load(Ordering::Relaxed);
        match trial {
            Some((at, before, count)) if now.duration_since(at) >= pace::GROW => {
                trial = None;
                let helped = rate(&seen, measured).saturating_mul(10) >= before.saturating_mul(11);
                // Measured only if nothing else changed the count meanwhile
                if !helped && work.job.active() == count {
                    // One fewer, for a while
                    work.useful
                        .store(count.saturating_sub(1).max(FIRST), Ordering::Relaxed);
                    rest = now + pace::REST;
                }
            }
            None if growing && now >= rest => {
                work.useful.store(state::PARTS, Ordering::Relaxed);
                let most = work.site_most.load(Ordering::Relaxed);
                if work.more_to_share() && work.shared.lock().grant(work.id, most) {
                    trial = Some((now, rate(&seen, measured), work.job.active()));
                    spawn(work, scope);
                }
            }
            _ => {}
        }
        std::thread::sleep(pace::TICK);
    }
}

/// What a link gives, for the window's "Add links" dialog: its name, its
/// size, and whether the same file is already here
pub fn look(shared: &Shared, link: &str) -> serde_json::Value {
    use serde_json::json;
    if !list::is_web_link(link) {
        return json!({ "link": link, "problem": "link" });
    }
    match fetch::probe(link) {
        Ok(answer) => {
            let raw = files::disposition_name(&answer.disposition)
                .or_else(|| files::link_name(&answer.url))
                .or_else(|| files::link_name(link))
                .unwrap_or_default();
            let name = files::clean_name(&raw);
            let ranged = answer.code == 206 && answer.from == Some(0) && answer.total.is_some();
            let mut engine = shared.lock();
            engine.looked.insert(
                link.to_owned(),
                state::Looked {
                    at: Instant::now(),
                    size: answer.total,
                    resumable: ranged,
                },
            );
            let duplicate = engine.duplicate(link, &name, answer.total);
            let problem = if is_page(&answer, &name) { "page" } else { "" };
            json!({
                "link": link,
                "name": name,
                "size": answer.total,
                "mime": answer.mime,
                "problem": problem,
                "duplicate": duplicate.map(|path| path.to_string_lossy().into_owned()),
            })
        }
        Err(failure) => {
            let problem = match failure {
                Failure::Missing => "missing",
                Failure::Denied => "denied",
                Failure::Insecure => "insecure",
                Failure::Link => "link",
                Failure::Offline => "offline",
                Failure::Busy(_) => "server",
                _ => "other",
            };
            json!({ "link": link, "problem": problem })
        }
    }
}

/// The lines to start, started
pub fn start(shared: &Arc<Shared>, plan: Vec<u64>) {
    let mut engine = shared.lock();
    for id in plan {
        let job = Arc::new(Job::new());
        engine.jobs.insert(id, job.clone());
        if let Some(item) = engine.item_mut(id) {
            item.state = State::Running;
        }
        let shared = shared.clone();
        let spawned = std::thread::Builder::new()
            .name(format!("download-{id}"))
            .spawn(host::carried(move || run(shared, id, job)));
        if spawned.is_err() {
            engine.jobs.remove(&id);
            if let Some(item) = engine.item_mut(id) {
                item.state = State::Waiting;
            }
        }
    }
    engine.balance();
    engine.changed();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(start: u64, end: u64, got: u64) -> Part {
        Part { start, end, got }
    }

    #[test]
    fn whole_parts_join_the_next() {
        assert_eq!(
            joined(vec![
                part(0, 10, 10),
                part(10, 20, 10),
                part(20, 30, 4),
                part(30, 40, 0),
                part(40, 50, 10),
            ]),
            vec![part(0, 30, 24), part(30, 40, 0), part(40, 50, 10)]
        );
    }

    #[test]
    fn speed_over_a_window() {
        let start = Instant::now();
        let seen: VecDeque<(Instant, u64)> = [0, 1, 2, 3]
            .iter()
            .map(|&n| (start + Duration::from_secs(n), n * 1_000))
            .collect();
        assert_eq!(rate(&seen, Duration::from_secs(2)), 1_000);
        assert_eq!(rate(&VecDeque::new(), Duration::from_secs(2)), 0);
    }
}
