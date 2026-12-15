// One download at work: asks the site what the link gives, names the file,
// receives its parts side by side into "name.part", notes in the journal
// only what is surely on the disk, and gives the file its name once whole.

use crate::downloads_fetch::{self as fetch, Answer, Failure, Range, Take};
use crate::downloads_files as files;
use crate::downloads_state::{self as state, Engine, Event, GO, Job};
use std::collections::VecDeque;
use std::fs::File;
use std::os::unix::fs::FileExt;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use sterenn_core::downloads_list::{self as list, Part, State};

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

/// "Leave room for the others": all the downloads together receive no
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
    let result = fetch(&shared, id, &job);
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
    /// Parts kept in the journal (ranges allowed); else one stream
    ranged: bool,
    parts: Vec<Part>,
    folder: std::path::PathBuf,
    name: String,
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
    let folder = engine.folder.clone();
    let named = engine.item(id).is_some_and(|item| !item.name.is_empty());
    if !named {
        let raw = files::disposition_name(&answer.disposition)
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
    if item.is_large() && large_running >= 2 {
        // Its size is known now: it waits for one of the two large files
        item.state = State::Waiting;
        return Ok(None);
    }
    if files::missing(&folder, size.unwrap_or(0).saturating_sub(item.got)).is_some() {
        return Err(Failure::Full);
    }
    if ranged && item.parts.is_empty() {
        let size = size.unwrap_or(0);
        // Several parts only when the server proves the file stays the same
        let count = if validator.is_empty() {
            1
        } else {
            (size.div_ceil(25_000_000) as usize).clamp(1, job.connections.min(state::PARTS))
        };
        item.parts = state::split(size, count);
    }
    item.state = State::Running;
    item.problem = list::Problem::None;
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
    };
    engine.changed();
    drop(engine);
    shared.changed.notify_all();
    Ok(Some(ready))
}

fn fetch(shared: &Shared, id: u64, job: &Job) -> Result<(), Failure> {
    let Some(ready) = prepare(shared, id, job)? else {
        return Ok(());
    };
    let part_path = ready.folder.join(format!("{}.part", ready.name));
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
    let counters: Vec<AtomicU64> = ready
        .parts
        .iter()
        .map(|part| AtomicU64::new(part.got))
        .collect();
    let result = receive(shared, id, job, &ready, &file, &counters);
    if let Err(Failure::Changed) = result
        && let Some(item) = shared.lock().item_mut(id)
    {
        item.parts.clear();
        item.got = 0;
    }
    result?;
    let total: u64 = counters
        .iter()
        .map(|counter| counter.load(Ordering::Relaxed))
        .sum();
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

/// The parts side by side, the progress shown, the journal kept up to date
fn receive(
    shared: &Shared,
    id: u64,
    job: &Job,
    ready: &Ready,
    file: &File,
    counters: &[AtomicU64],
) -> Result<(), Failure> {
    let todo: Vec<usize> = (0..ready.parts.len())
        .filter(|&n| {
            ready.parts[n].start + counters[n].load(Ordering::Relaxed) < ready.parts[n].end
        })
        .rev()
        .collect();
    let threads = todo.len().min(job.connections.max(1));
    let queue = Mutex::new(todo);
    let error: Mutex<Option<Failure>> = Mutex::new(None);
    let abort = AtomicBool::new(false);
    let finished = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                loop {
                    if abort.load(Ordering::Relaxed) || job.asked() != GO {
                        break;
                    }
                    let next = queue.lock().unwrap_or_else(PoisonError::into_inner).pop();
                    let Some(n) = next else {
                        break;
                    };
                    if let Err(failure) = part(shared, job, ready, file, n, &counters[n], &abort) {
                        let mut error = error.lock().unwrap_or_else(PoisonError::into_inner);
                        if error.is_none() || *error == Some(Failure::Stopped) {
                            *error = Some(failure);
                        }
                        abort.store(true, Ordering::Relaxed);
                        break;
                    }
                }
                finished.fetch_add(1, Ordering::Relaxed);
            });
        }
        watch(shared, id, ready, file, counters, &abort, &error, || {
            finished.load(Ordering::Relaxed) >= threads
        });
    });
    if job.asked() != GO {
        return Err(Failure::Stopped);
    }
    match error.into_inner().unwrap_or_else(PoisonError::into_inner) {
        Some(failure) => Err(failure),
        None => Ok(()),
    }
}

/// While the parts arrive: the progress twice a second, the journal every
/// two seconds (after the bytes are on the disk), the room on the disk
#[allow(clippy::too_many_arguments)]
fn watch(
    shared: &Shared,
    id: u64,
    ready: &Ready,
    file: &File,
    counters: &[AtomicU64],
    abort: &AtomicBool,
    error: &Mutex<Option<Failure>>,
    done: impl Fn() -> bool,
) {
    let mut seen: VecDeque<(Instant, u64)> = VecDeque::new();
    let mut synced = Instant::now();
    let mut checked = Instant::now();
    loop {
        let finished = done();
        let got: Vec<u64> = counters
            .iter()
            .map(|counter| counter.load(Ordering::Relaxed))
            .collect();
        let total: u64 = got.iter().sum();
        let now = Instant::now();
        seen.push_back((now, total));
        while seen.len() > 2 && now.duration_since(seen[0].0) > Duration::from_secs(6) {
            seen.pop_front();
        }
        let speed = match (seen.front(), seen.back()) {
            (Some(first), Some(last)) if last.0 > first.0 => {
                ((last.1 - first.1) as f64 / last.0.duration_since(first.0).as_secs_f64()) as u64
            }
            _ => 0,
        };
        let keep = ready.ranged && (finished || synced.elapsed() >= Duration::from_secs(2));
        // The journal never says more than what is surely on the disk
        let durable = keep && file.sync_data().is_ok();
        if durable {
            synced = Instant::now();
        }
        {
            let mut engine = shared.lock();
            if let Some(item) = engine.item_mut(id) {
                item.got = total;
                item.speed = speed;
                item.left = match (ready.size, speed) {
                    (Some(size), speed) if speed > 0 => Some(size.saturating_sub(total) / speed),
                    _ => None,
                };
                if durable {
                    for (part, got) in item.parts.iter_mut().zip(&got) {
                        part.got = *got;
                    }
                }
            }
            if durable {
                engine.changed();
            } else {
                engine.generation += 1;
            }
        }
        shared.changed.notify_all();
        if finished {
            break;
        }
        if checked.elapsed() >= Duration::from_secs(15) {
            checked = Instant::now();
            let left = ready.size.unwrap_or(0).saturating_sub(total);
            if files::missing(&ready.folder, left).is_some() {
                *error.lock().unwrap_or_else(PoisonError::into_inner) = Some(Failure::Full);
                abort.store(true, Ordering::Relaxed);
            }
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// One part, from where it stopped to its end
fn part(
    shared: &Shared,
    job: &Job,
    ready: &Ready,
    file: &File,
    n: usize,
    counter: &AtomicU64,
    abort: &AtomicBool,
) -> Result<(), Failure> {
    let span = ready.parts[n];
    let from = span.start + counter.load(Ordering::Relaxed);
    let range = ready.ranged.then_some(Range {
        from,
        to: Some(span.end - 1),
    });
    let validator = if ready.ranged {
        ready.validator.as_str()
    } else {
        ""
    };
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
        if job.asked() != GO || abort.load(Ordering::Relaxed) {
            return Take::Enough;
        }
        let at = span.start + counter.load(Ordering::Relaxed);
        let room = span.end.saturating_sub(at);
        let data = &data[..data.len().min(usize::try_from(room).unwrap_or(usize::MAX))];
        if data.is_empty() {
            return Take::Fail(Failure::Changed);
        }
        if let Err(error) = file.write_all_at(data, at) {
            return Take::Fail(Failure::Disk(error.kind()));
        }
        counter.fetch_add(data.len() as u64, Ordering::Relaxed);
        shared.limiter.take(data.len());
        if at + data.len() as u64 >= span.end && ready.ranged {
            Take::Enough
        } else {
            Take::More
        }
    };
    let answer = fetch::request(&ready.url, range, validator, &mut take)?;
    let reached = span.start + counter.load(Ordering::Relaxed) >= span.end;
    if reached || (!ready.ranged && !answer.cut) {
        Ok(())
    } else if answer.cut {
        Err(Failure::Stopped)
    } else {
        // The connection ended before the part: try again later
        Err(Failure::Offline)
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
pub fn start(shared: &Arc<Shared>, plan: Vec<(u64, usize)>) {
    let mut engine = shared.lock();
    for (id, connections) in plan {
        let job = Arc::new(Job {
            stop: std::sync::atomic::AtomicU8::new(GO),
            connections,
        });
        engine.jobs.insert(id, job.clone());
        if let Some(item) = engine.item_mut(id) {
            item.state = State::Running;
        }
        let shared = shared.clone();
        let spawned = std::thread::Builder::new()
            .name(format!("download-{id}"))
            .spawn(move || run(shared, id, job));
        if spawned.is_err() {
            engine.jobs.remove(&id);
            if let Some(item) = engine.item_mut(id) {
                item.state = State::Waiting;
            }
        }
    }
    engine.changed();
}
