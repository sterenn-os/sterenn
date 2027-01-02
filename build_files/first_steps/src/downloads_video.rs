// The videos of web pages, with the video tool (downloads_tool.rs) in its
// sandbox (downloads_sandbox.rs): what a page holds, for Add links (its
// title, its length, its picture, the heights it comes in, the list it is
// in), and a video line at work: the tool's progress, then the one file it
// leaves, named after the video and put in the Downloads folder by the
// engine, never over another file. Only from the window, never from a
// browser. A child only when a parent allowed it, and never a video the
// site marks for adults.

use crate::downloads_fetch::Failure;
use crate::downloads_files as files;
use crate::downloads_sandbox::{Ended, Sandbox, drive};
use crate::downloads_state::{Engine, Event, GO, Job};
use crate::downloads_tool::{self as tool, Why};
use crate::downloads_video_info::{self as info, Entry, GaveUp};
use crate::downloads_worker::Shared;
use serde_json::{Value, json};
use std::cell::Cell;
use std::collections::HashMap;
use std::io::Read;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use sterenn_core::downloads_list::{self as list, Item, Kind, Problem, QUALITIES, State, step};
use sterenn_core::host;

/// Looking at a page, at most
const LOOK_TIME: u64 = 60;
/// What the window looked at is used this long
const LOOK_KEPT: Duration = Duration::from_secs(600);
/// A download that says nothing for this long is stuck
const STUCK: Duration = Duration::from_secs(600);
/// The site asked to slow down: it starts again after this
pub const SLOW_DOWN: u64 = 15 * 60;
/// A picture made by the tool, at most
const MOST_PICTURE: u64 = 2_000_000;
/// The age a child's account says to the sites (what is marked for adults
/// is not saved)
const CHILD_AGE: &str = "17";

/// Who saves videos here: the same three answers as for torrents
pub use sterenn_core::downloads_torrent_gate::Permission;

/// From the account's rules, readable by the child. Rules that cannot be
/// read count as a child without it
pub fn permission() -> Permission {
    use sterenn_core::parental_rules::Rules;
    let user = host::env("USER").unwrap_or_default();
    match Rules::load(&user) {
        None if Rules::unreadable(&user) => Permission::Off,
        None => Permission::Adult,
        Some(rules) if rules.videos => Permission::Child,
        Some(_) => Permission::Off,
    }
}

/// What the engine keeps of videos while it runs
#[derive(Default)]
pub struct Memory {
    /// The pages the window looked at, by link
    pub looks: HashMap<String, Looked>,
    /// Lines started again once the tool was updated
    pub updates: HashMap<u64, u32>,
    /// Why the watch stopped a line's run
    pub stops: HashMap<u64, Stop>,
    /// The window asked for the tool and it is on its way (one request
    /// for each window waiting)
    pub fetching: usize,
}

impl Memory {
    /// Older looks go, with their pictures
    pub fn tidy(&mut self) {
        self.looks.retain(|_, looked| {
            let kept = looked.at.elapsed() < LOOK_KEPT;
            if !kept && let Some(folder) = looked.picture.as_ref().and_then(|path| path.parent()) {
                let _ = std::fs::remove_dir_all(folder);
            }
            kept
        });
    }
}

/// What a page held when the window looked at it, used when it is added
#[derive(Clone, Debug)]
pub struct Looked {
    pub at: Instant,
    /// The video's own page (a list's link gives its first video)
    pub link: String,
    pub title: String,
    pub duration: Option<u64>,
    /// Its picture, in the runtime folder
    pub picture: Option<PathBuf>,
    /// The size of each of QUALITIES, when the site tells
    pub sizes: Vec<Option<u64>>,
    /// The videos of the list it is in (two at least)
    pub list: Vec<Entry>,
}

/// The looks' folder, in the account's runtime folder
fn looks_folder() -> PathBuf {
    host::env("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(std::env::temp_dir)
        .join("sterenn-downloads")
        .join("looks")
}

/// A folder of its own for a look
fn look_folder() -> std::io::Result<PathBuf> {
    static LOOKS: AtomicU64 = AtomicU64::new(0);
    let folder = looks_folder();
    std::fs::create_dir_all(&folder)?;
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o700))?;
    let this = folder.join(format!(
        "{}-{}",
        std::process::id(),
        LOOKS.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&this);
    std::fs::create_dir(&this)?;
    Ok(this)
}

/// What an engine that stopped short left: the looks, the pictures of
/// lines no longer in the list, and the runs still under way
pub fn tidy(ids: &[u64]) {
    let _ = std::fs::remove_dir_all(looks_folder());
    crate::downloads_sandbox::stop_leftovers();
    let Some(folder) = list::picture_path(0).parent().map(Path::to_owned) else {
        return;
    };
    let Ok(entries) = std::fs::read_dir(&folder) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let id = name
            .strip_suffix(".jpg")
            .and_then(|id| id.parse::<u64>().ok());
        if id.is_none_or(|id| !ids.contains(&id)) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// A picture the tool wrote: a plain JPEG of reasonable size
fn checked_picture(path: &Path) -> bool {
    let Ok(meta) = path.symlink_metadata() else {
        return false;
    };
    if !meta.is_file() || meta.len() > MOST_PICTURE || meta.len() < 4 {
        return false;
    }
    let mut start = [0u8; 3];
    std::fs::File::open(path)
        .and_then(|mut file| file.read_exact(&mut start))
        .is_ok()
        && start == [0xff, 0xd8, 0xff]
}

fn strings(options: &[&str]) -> Vec<String> {
    options.iter().map(|option| (*option).to_owned()).collect()
}

/// What a page holds, for Add links: its video (with its list), or why
/// none. Several looks run side by side, one per page.
pub fn look(shared: &Shared, link: &str) -> Value {
    if !list::is_web_link(link) {
        return json!({ "link": link, "problem": "link" });
    }
    let child = match permission() {
        Permission::Off => return json!({ "link": link, "problem": "off" }),
        permission => permission == Permission::Child,
    };
    let Some(folder) = tool::status().folder else {
        return json!({ "link": link, "tool": "absent" });
    };
    let (Ok(work), Ok(list_work)) = (look_folder(), look_folder()) else {
        return json!({ "link": link, "problem": "other" });
    };
    // The video (the first of a list's link) with its picture, and its
    // list beside it, without each video's details
    let video_options = strings(&[
        "--no-playlist",
        "-I",
        "1",
        "--no-simulate",
        "--skip-download",
        "--write-thumbnail",
        "--convert-thumbnails",
        "jpg",
        "-o",
        "thumb.%(ext)s",
        "-O",
        "%()j",
    ]);
    let list_options = strings(&["--yes-playlist", "--flat-playlist", "-I", "1:100", "-J"]);
    let never = || false;
    let ((info_value, ended), entries) = std::thread::scope(|scope| {
        let list = scope.spawn(host::carried(|| {
            let mut out = None;
            let sandbox = Sandbox {
                tool: &folder,
                work: &list_work,
            };
            let mut line = |text: &str| out = serde_json::from_str::<Value>(text).ok();
            drive(&sandbox, link, &list_options, LOOK_TIME, &mut line, &never);
            out
        }));
        let mut out = None;
        let sandbox = Sandbox {
            tool: &folder,
            work: &work,
        };
        let mut line = |text: &str| {
            if out.is_none() {
                out = serde_json::from_str::<Value>(text).ok();
            }
        };
        let ended = drive(&sandbox, link, &video_options, LOOK_TIME, &mut line, &never);
        ((out, ended), list.join().ok().flatten())
    });
    let _ = std::fs::remove_dir_all(&list_work);
    let Some(value) = info_value else {
        let _ = std::fs::remove_dir_all(&work);
        let problem = match info::classify(&ended.said, child) {
            GaveUp::Problem(problem) => problem.word(),
            GaveUp::Offline | GaveUp::Slow => "offline",
            // At a first look, a page the tool cannot read holds no video
            // it knows
            GaveUp::Changed if ended.code.is_some() => "novideo",
            _ => "other",
        };
        eprintln!("Video look: {problem}");
        return json!({ "link": link, "problem": problem });
    };
    let live = value.get("is_live").and_then(Value::as_bool) == Some(true)
        || matches!(
            value.get("live_status").and_then(Value::as_str),
            Some("is_live" | "is_upcoming")
        );
    let age = value.get("age_limit").and_then(Value::as_u64).unwrap_or(0);
    let problem = if live {
        Some(Problem::Live)
    } else if child && age >= 18 {
        Some(Problem::Adult)
    } else {
        None
    };
    if let Some(problem) = problem {
        let _ = std::fs::remove_dir_all(&work);
        return json!({ "link": link, "problem": problem.word() });
    }
    let picture = Some(work.join("thumb.jpg")).filter(|path| checked_picture(path));
    if picture.is_none() {
        let _ = std::fs::remove_dir_all(&work);
    }
    let title = info::text(&value, "title");
    let duration = value
        .get("duration")
        .and_then(Value::as_f64)
        .map(|d| d as u64);
    let own = Some(info::text(&value, "webpage_url"))
        .filter(|own| list::is_web_link(own))
        .unwrap_or_else(|| link.to_owned());
    let site = Some(info::text(&value, "webpage_url_domain"))
        .filter(|site| !site.is_empty())
        .unwrap_or_else(|| list::site(link).to_owned());
    let site = site.strip_prefix("www.").unwrap_or(&site).to_owned();
    let formats = info::formats(&value);
    let sizes = info::sizes(&formats);
    let (list_title, entries) = entries
        .map(|value| info::list_entries(&value))
        .unwrap_or_default();
    let entries = if entries.len() >= 2 {
        entries
    } else {
        Vec::new()
    };
    // The link is the list's own page (not one of its videos): only the
    // list is offered
    let list_only = !entries.is_empty()
        && ["playlist_index", "playlist_id"]
            .iter()
            .any(|key| value.get(*key).is_some_and(|value| !value.is_null()));
    let sizes_by_name: serde_json::Map<String, Value> = QUALITIES
        .iter()
        .zip(&sizes)
        .map(|(quality, size)| ((*quality).to_owned(), json!(size)))
        .collect();
    let mut engine = shared.lock();
    let duplicate = engine.duplicate(&own, "", None);
    let answer = json!({
        "link": link,
        "title": title,
        "site": site,
        "duration": duration,
        "picture": picture.as_ref().map(|path| path.to_string_lossy()),
        "top": info::top(&formats),
        "sizes": sizes_by_name,
        "list": (!entries.is_empty()).then(|| json!({
            "title": list_title,
            "count": entries.len(),
            "duration": entries.iter().map(|entry| entry.duration).sum::<Option<u64>>(),
        })),
        "list_only": list_only,
        "duplicate": duplicate.map(|path| path.to_string_lossy().into_owned()),
    });
    engine.video.looks.insert(
        link.to_owned(),
        Looked {
            at: Instant::now(),
            link: own,
            title,
            duration,
            picture,
            sizes,
            list: entries,
        },
    );
    answer
}

/// "Download" on videos in Add links: one line for the video, or one for
/// each of its list, in the height asked. With the links that the list has no
/// room for
pub fn add(
    engine: &mut Engine,
    link: &str,
    whole: bool,
    quality: &str,
    sound: bool,
) -> (Vec<u64>, Vec<String>) {
    let quality = if sound {
        "sound"
    } else if QUALITIES.contains(&quality) && quality != "sound" {
        quality
    } else {
        "1080"
    };
    let at = QUALITIES.iter().position(|q| *q == quality).unwrap_or(1);
    if !sound {
        engine.settings.quality = at;
    }
    engine.settings.sound = sound;
    let looked = engine
        .video
        .looks
        .get(link)
        .filter(|looked| looked.at.elapsed() < LOOK_KEPT)
        .cloned();
    let entries: Vec<Entry> = match &looked {
        Some(looked) if whole && looked.list.len() >= 2 => looked.list.clone(),
        Some(looked) => vec![Entry {
            link: looked.link.clone(),
            title: looked.title.clone(),
            duration: looked.duration,
        }],
        None => vec![Entry {
            link: link.to_owned(),
            title: String::new(),
            duration: None,
        }],
    };
    let (mut ids, mut left) = (Vec::new(), Vec::new());
    for entry in entries {
        let Some(id) = engine.add(&entry.link) else {
            left.push(entry.link);
            continue;
        };
        ids.push(id);
        let Some(item) = engine.item_mut(id) else {
            continue;
        };
        // Already on its way (the same link twice): the line stays as it is
        if item.video.is_some() || item.state != State::Waiting || !item.name.is_empty() {
            continue;
        }
        // The page's own video gets its picture and size now. A list's
        // others when the tool fetches them
        let mine = looked.as_ref().filter(|looked| entry.link == looked.link);
        let picture = mine
            .and_then(|looked| looked.picture.as_ref())
            .is_some_and(|picture| keep_picture(picture, id));
        item.video = Some(list::Video {
            quality: quality.to_owned(),
            duration: entry.duration,
            picture,
        });
        item.size = mine.and_then(|looked| looked.sizes.get(at).copied().flatten());
        // Without a title, the name waits for the tool's
        if !entry.title.trim().is_empty() {
            let folder = item.folder.clone();
            let wanted = info::name_for(&entry.title, sound);
            let name = files::free_name(&folder, &wanted, |name| engine.name_taken(id, name));
            if let Some(item) = engine.item_mut(id) {
                item.name = name;
            }
        }
    }
    engine.changed();
    (ids, left)
}

/// A picture for a line, kept with the list
fn keep_picture(from: &Path, id: u64) -> bool {
    let to = list::picture_path(id);
    checked_picture(from)
        && to
            .parent()
            .is_some_and(|folder| std::fs::create_dir_all(folder).is_ok())
        && std::fs::copy(from, &to).is_ok()
}

/// A video line at work, until its file arrived, it stopped or failed
pub fn fetch(shared: &Shared, id: u64, job: &Job) -> Result<(), Failure> {
    let child = match permission() {
        Permission::Off => return Err(Failure::Problem(Problem::Off)),
        permission => permission == Permission::Child,
    };
    set_step(shared, id, step::LOOK);
    let stopped = || job.asked() != GO;
    let status = tool::status();
    if status.folder.is_none() {
        tool::ask(Why::Get, Duration::from_secs(1800), &stopped).map_err(|word| {
            match word.as_str() {
                "offline" => Failure::Offline,
                "stopped" => Failure::Stopped,
                _ => Failure::Problem(Problem::Other),
            }
        })?;
    } else if status.due(Why::Daily, list::now()) {
        // Sites change often: a newer tool, once a day at most
        let _ = tool::ask(Why::Daily, Duration::from_secs(300), &stopped);
    }
    let folder = tool::status().folder.ok_or(Failure::Offline)?;
    if job.asked() != GO {
        return Err(Failure::Stopped);
    }
    let (link, quality, downloads, name, named, size) = {
        let mut engine = shared.lock();
        let downloads = engine.folder_of(id)?;
        let item = engine.item(id).ok_or(Failure::Stopped)?;
        let video = item.video.clone().unwrap_or_default();
        let (link, size, named) = (item.link.clone(), item.size, !item.name.is_empty());
        // Until the tool tells the title, a name from the site
        let name = if named {
            item.name.clone()
        } else {
            let wanted = info::name_for(item.site(), video.quality == "sound");
            let name = files::free_name(&downloads, &wanted, |name| engine.name_taken(id, name));
            if let Some(item) = engine.item_mut(id) {
                item.name = name.clone();
            }
            name
        };
        (link, video.quality, downloads, name, named, size)
    };
    files::ready_folder(&downloads).map_err(|error| Failure::Disk(error.kind()))?;
    if files::missing(&downloads, size.unwrap_or(0)).is_some() {
        return Err(Failure::Full);
    }
    let work = downloads.join(format!("{name}.part"));
    work_folder(&work).map_err(|error| Failure::Disk(error.kind()))?;
    let mut options = strings(&["--no-playlist", "-I", "1"]);
    options.extend(info::format_options(&quality));
    options.extend(strings(&[
        "-o",
        "video.%(ext)s",
        "--write-thumbnail",
        "--convert-thumbnails",
        "jpg",
        "--match-filters",
        "!is_live",
        "--abort-on-unavailable-fragments",
        "--no-simulate",
        // What a site does not tell is a JSON null in the lines below
        "--output-na-placeholder",
        "null",
        "-O",
        "before_dl:{\"title\":%(title)j,\"duration\":%(duration)j}",
        "--newline",
        "--progress",
        "--progress-template",
        "download:{\"s\":\"%(progress.status)s\",\"d\":\"%(progress.downloaded_bytes)s\",\"t\":\"%(progress.total_bytes)s\",\"e\":\"%(progress.total_bytes_estimate)s\",\"v\":\"%(progress.speed)s\",\"f\":\"%(info.format_id)s\"}",
        "--progress-template",
        "postprocess:{\"p\":\"%(progress.postprocessor)s\",\"s\":\"%(progress.status)s\"}",
    ]));
    if child {
        options.extend(strings(&["--age-limit", CHILD_AGE]));
    }
    let title = Mutex::new(String::new());
    let ended = receive(
        shared, id, job, &folder, &work, &link, &options, size, &title,
    );
    set_step(shared, id, "");
    if job.asked() != GO {
        return Err(Failure::Stopped);
    }
    if ended.stopped {
        // Stuck, too large, or the disk filled up: said by the watch
        return Err(ended_why(shared, id));
    }
    match ended.code {
        Some(0) => {
            let title = title
                .into_inner()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let wanted = if named || title.trim().is_empty() {
                name
            } else {
                info::name_for(&title, quality == "sound")
            };
            arrive(shared, id, &work, &downloads, &wanted, child, &ended.said)
        }
        _ => {
            let why = info::classify(&ended.said, child);
            // (the tool's own words name the video, which the journal would
            // keep: only what comes from the sandbox is told)
            match ended.said.lines().last() {
                Some(last) if !ended.said.contains("ERROR: ") => eprintln!("Video {id}: {last}"),
                _ => eprintln!("Video {id}: {why:?}"),
            }
            match why {
                GaveUp::Offline => Err(Failure::Offline),
                GaveUp::Slow => Err(Failure::Slow(SLOW_DOWN)),
                GaveUp::Full => Err(Failure::Full),
                GaveUp::Problem(problem) => Err(Failure::Problem(problem)),
                GaveUp::Changed => changed(shared, id, &folder, &stopped),
            }
        }
    }
}

/// The site no longer reads: a newer tool, if there is one, and the line
/// starts again once, else it fails until the tool catches up. `used`: the
/// folder of the tool that could not read it
fn changed(
    shared: &Shared,
    id: u64,
    used: &Path,
    stopped: &dyn Fn() -> bool,
) -> Result<(), Failure> {
    let tried = shared.lock().video.updates.get(&id).copied().unwrap_or(0);
    if tried >= 1 {
        shared.lock().video.updates.remove(&id);
        return Err(Failure::Problem(Problem::Unreadable));
    }
    set_step(shared, id, step::UPDATE);
    // (it can have come for another line, or since a pause)
    let updated = tool::ask(Why::Changed, Duration::from_secs(900), stopped)
        .map(|updated| updated || tool::status().folder.is_some_and(|now| now != used));
    set_step(shared, id, "");
    match updated {
        _ if stopped() => Err(Failure::Stopped),
        Ok(true) => {
            shared.lock().video.updates.insert(id, tried + 1);
            Err(Failure::Updated)
        }
        Ok(false) => Err(Failure::Problem(Problem::Unreadable)),
        Err(_) => Err(Failure::Offline),
    }
}

/// Why the watch stopped a run
fn ended_why(shared: &Shared, id: u64) -> Failure {
    match shared.lock().video.stops.remove(&id) {
        Some(Stop::Full) => Failure::Full,
        Some(Stop::TooLarge) => Failure::Problem(Problem::Other),
        _ => Failure::Offline,
    }
}

/// Why the watch stops a run
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    Stuck,
    Full,
    TooLarge,
}

fn set_step(shared: &Shared, id: u64, word: &str) {
    let mut engine = shared.lock();
    if let Some(item) = engine.item_mut(id)
        && item.step != word
    {
        item.step = word.to_owned();
        item.wait = None;
        engine.generation += 1;
    }
    drop(engine);
    shared.changed.notify_all();
}

/// The line's ".part" folder: made for it, never through a link, the
/// account's
fn work_folder(path: &Path) -> std::io::Result<()> {
    match std::fs::create_dir(path) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(error) => return Err(error),
    }
    let meta = path.symlink_metadata()?;
    let mine = std::fs::metadata("/proc/self").map(|own| own.uid()).ok();
    if !meta.is_dir() || Some(meta.uid()) != mine {
        return Err(std::io::Error::other("not the line's folder"));
    }
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))
}

/// The bytes in the work folder
fn weight(work: &Path) -> u64 {
    std::fs::read_dir(work)
        .map(|entries| {
            entries
                .flatten()
                .filter_map(|entry| entry.path().symlink_metadata().ok())
                .filter(|meta| meta.is_file())
                .map(|meta| meta.len())
                .sum()
        })
        .unwrap_or(0)
}

/// The tool at work: its progress on the line, the watch (pause, stop,
/// stuck, too large, disk full). The video's title when it tells it
#[allow(clippy::too_many_arguments)]
fn receive(
    shared: &Shared,
    id: u64,
    job: &Job,
    tool: &Path,
    work: &Path,
    link: &str,
    options: &[String],
    size: Option<u64>,
    title: &Mutex<String>,
) -> Ended {
    // Each piece (picture, sound) and what came of it
    let mut pieces: HashMap<String, (u64, u64)> = HashMap::new();
    let last = Mutex::new(Instant::now());
    let checked = Cell::new(Instant::now());
    // A file far larger than the site said is not the video asked
    let most = size.map(|size| size.saturating_mul(2).max(size + 500_000_000));
    let downloads = work.parent().unwrap_or(work).to_owned();
    let mut picture_taken = false;
    let mut line = |text: &str| {
        *last
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Instant::now();
        let Ok(value) = serde_json::from_str::<Value>(text) else {
            return;
        };
        if let Some(said) = value.get("title").and_then(Value::as_str) {
            *title
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = said.to_owned();
            let duration = value.get("duration").and_then(Value::as_f64);
            if let Some(video) = shared
                .lock()
                .item_mut(id)
                .and_then(|item| item.video.as_mut())
                && video.duration.is_none()
            {
                video.duration = duration.map(|d| d as u64);
            }
            return;
        }
        let field = |key: &str| value.get(key).and_then(Value::as_str).unwrap_or("");
        let number = |key: &str| field(key).parse::<f64>().ok().map(|n| n as u64);
        let mut engine = shared.lock();
        let Some(item) = engine.item_mut(id) else {
            return;
        };
        if !field("p").is_empty() {
            if field("s") == "started" && !field("p").contains("Thumbnail") {
                item.step = step::FINISH.to_owned();
                item.speed = 0;
                item.left = None;
            }
        } else {
            let piece = field("f").to_owned();
            let got = number("d").unwrap_or(0);
            let total = number("t").or_else(|| number("e")).unwrap_or(got).max(got);
            pieces.insert(piece, (got, total));
            let got: u64 = pieces.values().map(|(got, _)| got).sum();
            let total: u64 = pieces.values().map(|(_, total)| total).sum();
            item.step.clear();
            item.got = got;
            item.size = Some(total.max(size.unwrap_or(0)).max(got));
            item.speed = number("v").unwrap_or(0);
            item.left =
                (item.speed > 0).then(|| item.size.unwrap_or(0).saturating_sub(got) / item.speed);
            item.connections = 1;
        }
        engine.generation += 1;
        drop(engine);
        shared.changed.notify_all();
        // The picture comes first: the line shows it while the rest arrives
        if !picture_taken && keep_picture(&work.join("video.jpg"), id) {
            picture_taken = true;
            if let Some(video) = shared
                .lock()
                .item_mut(id)
                .and_then(|item| item.video.as_mut())
            {
                video.picture = true;
            }
        }
    };
    let stop = || {
        if job.asked() != GO {
            return true;
        }
        let quiet = last
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .elapsed();
        let why = if quiet >= STUCK {
            Some(Stop::Stuck)
        } else if checked.get().elapsed() < Duration::from_secs(5) {
            None
        } else {
            checked.set(Instant::now());
            if most.is_some_and(|most| weight(work) > most) {
                Some(Stop::TooLarge)
            } else if files::missing(&downloads, 0).is_some() {
                Some(Stop::Full)
            } else {
                None
            }
        };
        let Some(why) = why else {
            return false;
        };
        eprintln!("Video {id}: stopped ({why:?})");
        shared.lock().video.stops.insert(id, why);
        true
    };
    let sandbox = Sandbox { tool, work };
    // Hours for a long video on a slow connection
    drive(&sandbox, link, options, 12 * 3600, &mut line, &stop)
}

/// The tool ended well: its one file gets its name in the Downloads folder
fn arrive(
    shared: &Shared,
    id: u64,
    work: &Path,
    downloads: &Path,
    name: &str,
    child: bool,
    said: &str,
) -> Result<(), Failure> {
    let disk = |error: std::io::Error| Failure::Disk(error.kind());
    let mut made = Vec::new();
    let mut pieces = false;
    for entry in std::fs::read_dir(work).map_err(disk)?.flatten() {
        let file = entry.file_name().to_string_lossy().into_owned();
        let Ok(meta) = entry.path().symlink_metadata() else {
            continue;
        };
        // Pieces left apart: picture and sound were not put together
        if file.starts_with("video.f") {
            pieces = true;
        }
        let kind = list::kind(&file, "");
        if meta.is_file()
            && file.starts_with("video.")
            && !file.ends_with(".part")
            && matches!(kind, Kind::Video | Kind::Music)
            && meta.permissions().mode() & 0o111 == 0
        {
            made.push((file, meta.len()));
        }
    }
    let said_lower = said.to_lowercase();
    let (file, length) = match made.as_slice() {
        [one] if !pieces => one.clone(),
        [] if said_lower.contains("does not pass filter") => {
            return Err(Failure::Problem(Problem::Live));
        }
        [] if said_lower.contains("age") && child => {
            return Err(Failure::Problem(Problem::Adult));
        }
        _ => {
            eprintln!("Video {id}: the tool left {} files", made.len());
            return Err(Failure::Problem(Problem::Other));
        }
    };
    let extension = list::extension(&file);
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    let wanted = format!("{stem}.{extension}");
    if keep_picture(&work.join("video.jpg"), id)
        && let Some(video) = shared
            .lock()
            .item_mut(id)
            .and_then(|item| item.video.as_mut())
    {
        video.picture = true;
    }
    let mut engine = shared.lock();
    let given = {
        let engine = &*engine;
        files::finish(&work.join(&file), downloads, &wanted, |name| {
            engine.name_taken(id, name)
        })
        .map_err(disk)?
    };
    let _ = std::fs::remove_dir_all(work);
    let item = engine.item_mut(id).ok_or(Failure::Stopped)?;
    item.name = given;
    item.state = State::Done;
    item.ended = list::now();
    item.size = Some(length);
    item.got = length;
    item.speed = 0;
    item.left = None;
    item.step.clear();
    item.mime = match extension.as_str() {
        "mp4" | "webm" => format!("video/{extension}"),
        "mkv" => "video/x-matroska".to_owned(),
        _ => String::new(),
    };
    let arrived = item.clone();
    engine.video.updates.remove(&id);
    engine.events.push(Event::Arrived(arrived));
    engine.changed();
    Ok(())
}

/// "Try again" on a video line that failed: the same line waits again.
/// "Download again" on one that arrived: a new line, the same height asked.
pub fn again(engine: &mut Engine, id: u64) -> bool {
    let Some(item) = engine.item_mut(id) else {
        return false;
    };
    let Some(video) = item.video.clone() else {
        return false;
    };
    match item.state {
        State::Failed => {
            item.state = State::Waiting;
            item.problem = Problem::None;
            item.got = 0;
            item.step.clear();
            item.wait = None;
            true
        }
        State::Done => {
            let link = item.link.clone();
            let Some(new) = engine.add(&link) else {
                return false;
            };
            if let Some(item) = engine.item_mut(new)
                && item.video.is_none()
                && item.name.is_empty()
            {
                item.video = Some(list::Video {
                    picture: false,
                    ..video
                });
            }
            true
        }
        _ => false,
    }
}

/// A line that will not arrive: its folder of pieces (its picture goes
/// with the next tidy)
pub fn forget(item: &Item) {
    if item.video.is_none() {
        return;
    }
    if !item.name.is_empty() && item.state != State::Done {
        let work = item.part_path();
        if work.symlink_metadata().is_ok_and(|meta| meta.is_dir()) {
            let _ = std::fs::remove_dir_all(work);
        }
    }
}

/// The videos waiting or running: a site gives one at a time
pub fn site_busy(items: &[Item], running: &dyn Fn(u64) -> bool, item: &Item) -> bool {
    item.video.is_some()
        && items.iter().any(|other| {
            other.id != item.id
                && other.video.is_some()
                && running(other.id)
                && other.site() == item.site()
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::downloads_state::Engine;
    use std::sync::Arc;

    fn video_line(engine: &mut Engine, link: &str) -> u64 {
        let id = engine.add(link).unwrap();
        let item = engine.item_mut(id).unwrap();
        item.video = Some(list::Video {
            quality: "1080".into(),
            duration: None,
            picture: false,
        });
        item.name = format!("v{id}.mp4");
        id
    }

    #[test]
    fn video_lines_in_the_queue() {
        let folder = std::env::temp_dir().join(format!("sterenn-dl-video-{}", std::process::id()));
        let mut engine = Engine::load(&folder, &folder.join("state"));
        let a = video_line(&mut engine, "https://videos.example.org/a");
        let b = video_line(&mut engine, "https://videos.example.org/b");
        let c = video_line(&mut engine, "https://other.example.net/c");
        // One video at a time from a site
        assert_eq!(engine.plan(Instant::now(), true), vec![a, c]);
        engine.jobs.insert(a, Arc::new(Job::new()));
        assert_eq!(engine.plan(Instant::now(), true), vec![c]);
        // The site asked to slow down: the minutes left, then the queue
        engine.ended(a, Err(Failure::Slow(SLOW_DOWN)), GO);
        let item = engine.item(a).unwrap();
        assert_eq!(item.state, State::Offline);
        assert_eq!(
            (item.step.as_str(), item.wait),
            (step::SLOW, Some(SLOW_DOWN))
        );
        engine.wake(Instant::now() + Duration::from_secs(120));
        assert!(engine.item(a).unwrap().wait.unwrap() <= SLOW_DOWN - 120);
        engine.wake(Instant::now() + Duration::from_secs(SLOW_DOWN + 1));
        let item = engine.item(a).unwrap();
        assert_eq!((item.state, item.step.as_str()), (State::Waiting, ""));
        // What the tool said, then "Try again" on the same line
        engine.ended(b, Err(Failure::Problem(Problem::SignIn)), GO);
        assert_eq!(engine.item(b).unwrap().problem, Problem::SignIn);
        let lines = engine.items.len();
        assert!(engine.command("again", b));
        assert_eq!(engine.items.len(), lines);
        assert_eq!(engine.item(b).unwrap().state, State::Waiting);
        engine.ended(c, Err(Failure::Updated), GO);
        assert_eq!(engine.item(c).unwrap().state, State::Waiting);
        // "Stop" takes its folder of pieces away
        let pieces = engine.item(c).unwrap().part_path();
        std::fs::create_dir_all(&pieces).unwrap();
        std::fs::write(pieces.join("video.f1.mp4.part"), b"x").unwrap();
        assert!(engine.command("stop", c));
        assert!(!pieces.exists());
        assert!(engine.item(c).is_none());
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn pictures_are_plain_jpegs() {
        let folder =
            std::env::temp_dir().join(format!("sterenn-dl-pictures-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let good = folder.join("good.jpg");
        std::fs::write(&good, [0xff, 0xd8, 0xff, 0xe0, 0, 0]).unwrap();
        let other = folder.join("other.jpg");
        std::fs::write(&other, b"<svg/>").unwrap();
        let link = folder.join("link.jpg");
        std::os::unix::fs::symlink(&good, &link).unwrap();
        assert!(checked_picture(&good));
        assert!(!checked_picture(&other));
        assert!(!checked_picture(&link));
        std::fs::remove_dir_all(&folder).unwrap();
    }
}

// (the sandbox's filter is for this processor only)
#[cfg(all(test, target_arch = "x86_64"))]
#[path = "downloads_video_tests.rs"]
mod use_tests;
