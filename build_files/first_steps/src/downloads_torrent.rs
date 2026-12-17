// A torrent's life in the engine: looked at for the window (its name, its
// files), added as one line, received by the account's torrent service
// (Transmission, driven through downloads_torrent_rpc.rs), then checked and
// moved into the Downloads folder (downloads_torrent_files.rs). Nothing is
// sent to others unless the person turned it on, never once a torrent
// arrived, never from a child's account. The service runs only while a
// torrent is under way or looked at.

use crate::downloads_fetch::{self as fetch, Failure, Take};
use crate::downloads_files as files;
use crate::downloads_state::{DELETE, Engine, Event, GO, Job};
use crate::downloads_torrent_files as torrent_files;
use crate::downloads_torrent_rpc::{self as rpc, Error};
use crate::downloads_video::Permission;
use crate::downloads_worker::Shared;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, Instant};
use sterenn_core::downloads_list::{self as list, Item, Problem, State};
use sterenn_core::downloads_torrent_list::{
    self as torrent_list, MOST_CHOICE, MOST_FILES, MOST_METAINFO, Torrent, step,
};

/// How long the window waits for a magnet link's list of files
const LOOK_WAIT: Duration = Duration::from_secs(45);
/// What the window looked at stays this long for "Download"
const LOOK_KEPT: Duration = Duration::from_secs(600);
/// No source at all for this long: the line stops ("Try again")
const NO_SOURCE: Duration = Duration::from_secs(24 * 3600);
/// The first minute: "Looking for sources…", then "No source for now"
const FIRST_SOURCES: Duration = Duration::from_secs(60);
/// Sending turned off: what was already on its way may still leave
const QUIET_AFTER: Duration = Duration::from_secs(5);

/// Who may download torrents here, as the engine last read the parental
/// rule (every 30 s): Permission as a number
static PERMISSION: AtomicU8 = AtomicU8::new(0);

pub fn read_permission() {
    let user = std::env::var("USER").unwrap_or_default();
    let permission = sterenn_core::downloads_torrent_gate::permission(&user);
    PERMISSION.store(
        match permission {
            Permission::Adult => 0,
            Permission::Child => 1,
            Permission::Off => 2,
        },
        Ordering::Relaxed,
    );
}

pub fn permission() -> Permission {
    match PERMISSION.load(Ordering::Relaxed) {
        0 => Permission::Adult,
        1 => Permission::Child,
        _ => Permission::Off,
    }
}

/// What the engine keeps of torrents while it runs
#[derive(Default)]
pub struct Memory {
    /// What the window looked at, by info hash
    pub looks: HashMap<String, Looked>,
    /// Looks under way: the service stays up
    pub looking: usize,
}

#[derive(Clone, Debug)]
pub struct Looked {
    pub at: Instant,
    /// The link given: a magnet link or a .torrent's address ("" for a
    /// file of this computer)
    pub link: String,
    pub name: String,
    /// Each file: its path in the torrent ("Name/sub/file"), its size;
    /// empty while a magnet link's list has not come
    pub files: Vec<(String, u64)>,
}

impl Memory {
    pub fn tidy(&mut self) {
        self.looks
            .retain(|_, looked| looked.at.elapsed() < LOOK_KEPT);
    }
}

/// The holding folder of one torrent, in the service's folder
fn holding(hash: &str) -> PathBuf {
    rpc::holding().join(hash)
}

/// What the engine keeps of a torrent for a restart: its .torrent file
/// and the files chosen (all, without the second)
fn saved(hash: &str, what: &str) -> PathBuf {
    list::state_folder()
        .join("torrents")
        .join(format!("{hash}.{what}"))
}

pub fn save(hash: &str, metainfo: Option<&[u8]>, chosen: Option<&[u32]>) {
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
    let folder = list::state_folder().join("torrents");
    // What a person downloads is theirs alone
    let made = std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&folder);
    if made.is_err() {
        return;
    }
    let write = |path: PathBuf, bytes: &[u8]| {
        let _ = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW)
            .open(path)
            .and_then(|mut file| std::io::Write::write_all(&mut file, bytes));
    };
    if let Some(metainfo) = metainfo {
        write(saved(hash, "torrent"), metainfo);
    }
    if let Some(chosen) = chosen {
        write(
            saved(hash, "json"),
            json!({ "chosen": chosen }).to_string().as_bytes(),
        );
    }
}

fn saved_chosen(hash: &str) -> Option<Vec<u32>> {
    let text = std::fs::read_to_string(saved(hash, "json")).ok()?;
    let value: Value = serde_json::from_str(&text).ok()?;
    value["chosen"].as_array().map(|chosen| {
        chosen
            .iter()
            .filter_map(Value::as_u64)
            .map(|at| at as u32)
            .collect()
    })
}

fn read_limited(path: &Path) -> Option<Vec<u8>> {
    let meta = path.symlink_metadata().ok()?;
    (meta.is_file() && meta.len() <= MOST_METAINFO)
        .then(|| std::fs::read(path).ok())
        .flatten()
}

/// A .torrent from its web address: 10 MB at most
fn download_metainfo(link: &str) -> Result<Vec<u8>, Failure> {
    let mut bytes = Vec::new();
    fetch::request(link, None, "", &mut |_, data| {
        if bytes.len() as u64 + data.len() as u64 > MOST_METAINFO {
            return Take::Fail(Failure::Problem(Problem::Torrent));
        }
        bytes.extend_from_slice(data);
        Take::More
    })?;
    Ok(bytes)
}

/// Standard base64, as torrent_add wants a .torrent
fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |n, (at, byte)| n | u32::from(*byte) << (16 - 8 * at));
        for at in 0..4 {
            if at <= chunk.len() {
                out.push(ALPHABET[(n >> (18 - 6 * at) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

fn service_failure(error: Error) -> Failure {
    match error {
        Error::Off => Failure::Problem(Problem::Off),
        Error::Down => Failure::Offline,
        Error::Refused(said) => {
            eprintln!("Torrents: {said}");
            Failure::Problem(Problem::Torrent)
        }
    }
}

/// Into the service, stopped: from a .torrent file, else a magnet link.
/// Returns its info hash, and whether the service already had it.
fn add_to_service(
    metainfo: Option<&[u8]>,
    link: &str,
    hash: Option<&str>,
    unwanted: &[u32],
) -> Result<(String, bool), Failure> {
    let mut params = json!({ "paused": true, "download_dir": rpc::holding() });
    match metainfo {
        Some(metainfo) => params["metainfo"] = json!(base64(metainfo)),
        None if torrent_list::is_magnet(link) => params["filename"] = json!(link),
        None => return Err(Failure::Problem(Problem::Torrent)),
    }
    if let Some(hash) = hash {
        params["download_dir"] = json!(holding(hash));
    }
    if !unwanted.is_empty() {
        params["files_unwanted"] = json!(unwanted);
    }
    let added = rpc::call("torrent_add", params).map_err(service_failure)?;
    let had = added.get("torrent_duplicate").is_some();
    let torrent = added
        .get("torrent_added")
        .or_else(|| added.get("torrent_duplicate"))
        .ok_or(Failure::Problem(Problem::Torrent))?;
    let found = torrent["hash_string"]
        .as_str()
        .map(str::to_ascii_lowercase)
        .filter(|found| torrent_list::is_hash(found))
        .ok_or(Failure::Problem(Problem::Torrent))?;
    // Each torrent in a folder of its own, named by its hash
    if hash.is_none() && !had {
        rpc::call(
            "torrent_set_location",
            json!({ "ids": [found], "location": holding(&found), "move": false }),
        )
        .map_err(service_failure)?;
    }
    Ok((found, had))
}

/// One torrent as the service sees it (None: it does not have it)
pub fn get(hash: &str, fields: &[&str]) -> Result<Option<Value>, Error> {
    let answer = rpc::call("torrent_get", json!({ "ids": [hash], "fields": fields }))?;
    Ok(answer["torrents"]
        .as_array()
        .and_then(|torrents| torrents.first())
        .cloned())
}

/// A torrent's files, as the service tells them: (path, size, wanted,
/// arrived)
pub fn files_of(torrent: &Value) -> Vec<(String, u64, bool, bool)> {
    let stats = torrent["file_stats"].as_array();
    torrent["files"]
        .as_array()
        .map(|all| {
            all.iter()
                .take(MOST_FILES + 1)
                .enumerate()
                .map(|(at, file)| {
                    let size = file["length"].as_u64().unwrap_or(0);
                    let wanted = stats
                        .and_then(|stats| stats.get(at))
                        .is_none_or(|stat| stat["wanted"].as_bool().unwrap_or(true));
                    let done = file["bytes_completed"].as_u64() == Some(size);
                    (
                        file["name"].as_str().unwrap_or("").to_owned(),
                        size,
                        wanted,
                        done,
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

/// A torrent's files can be trusted: not too many, every path a name
fn readable(files: &[(String, u64)]) -> bool {
    files.len() <= MOST_FILES
        && torrent_files::all_checked(files.iter().map(|(path, _)| path.as_str()))
}

/// For the window: a magnet link, a .torrent's address or a .torrent file
/// of this computer (`file`): its name, its size and its files
pub fn look(shared: &Shared, link: &str, file: Option<&Path>) -> Value {
    let shown = file.map_or(link.to_owned(), |file| file.to_string_lossy().into_owned());
    shared.lock().torrent.looking += 1;
    let looked = looked(shared, link, file);
    shared.lock().torrent.looking -= 1;
    let (hash, looked) = match looked {
        Ok(found) => found,
        Err(failure) => {
            let problem = match failure {
                Failure::Problem(problem) => problem.word(),
                Failure::Missing => "missing",
                Failure::Denied => "denied",
                Failure::Insecure => "insecure",
                Failure::Offline => "offline",
                _ => "other",
            };
            return json!({ "link": shown, "problem": problem });
        }
    };
    let size: u64 = looked.files.iter().map(|(_, size)| size).sum();
    let choice: Vec<Value> = if looked.files.len() <= MOST_CHOICE {
        looked
            .files
            .iter()
            .map(|(path, size)| json!({ "name": inner(path), "size": size }))
            .collect()
    } else {
        Vec::new()
    };
    let mut engine = shared.lock();
    let line = engine
        .items
        .iter()
        .find(|item| item.state.is_unfinished() && same_torrent(item, &hash))
        .map(|item| item.id);
    let answer = json!({
        "link": shown,
        "torrent": {
            "hash": hash,
            "name": looked.name,
            "size": (!looked.files.is_empty()).then_some(size),
            "count": looked.files.len(),
            "folder": is_folder(&looked.files),
            "files": choice,
            "line": line,
        },
    });
    engine.torrent.looks.insert(hash, looked);
    answer
}

fn same_torrent(item: &Item, hash: &str) -> bool {
    item.torrent
        .as_ref()
        .is_some_and(|torrent| torrent.hash == hash)
}

/// "Name/sub/file" as the window lists it: "sub/file"
pub fn inner(path: &str) -> &str {
    path.split_once('/').map_or(path, |(_, rest)| rest)
}

fn is_folder(files: &[(String, u64)]) -> bool {
    files.len() > 1 || files.first().is_some_and(|(path, _)| path.contains('/'))
}

fn looked(shared: &Shared, link: &str, file: Option<&Path>) -> Result<(String, Looked), Failure> {
    if permission() == Permission::Off {
        return Err(Failure::Problem(Problem::Off));
    }
    let metainfo = match file {
        Some(file) => Some(read_limited(file).ok_or(Failure::Problem(Problem::Torrent))?),
        None if torrent_list::is_magnet(link) => None,
        None if torrent_list::is_torrent_link(link) => Some(download_metainfo(link)?),
        None => return Err(Failure::Link),
    };
    let known = torrent_list::magnet_hash(link);
    if metainfo.is_none() && known.is_none() {
        return Err(Failure::Problem(Problem::Torrent));
    }
    rpc::start().map_err(service_failure)?;
    let (hash, had) = add_to_service(metainfo.as_deref(), link, known.as_deref(), &[])?;
    // A line of the list downloads it already: it goes on as it was
    let running = had && {
        let engine = shared.lock();
        engine
            .items
            .iter()
            .any(|item| engine.jobs.contains_key(&item.id) && same_torrent(item, &hash))
    };
    if metainfo.is_some() {
        save(&hash, metainfo.as_deref(), None);
    } else if !running {
        // A magnet link's list comes from the others: the torrent has to
        // run for it, and stops once it is here
        let _ = rpc::call("torrent_start", json!({ "ids": [hash] }));
    }
    let since = Instant::now();
    let torrent = loop {
        let torrent = get(
            &hash,
            &["metadata_percent_complete", "name", "files", "torrent_file"],
        )
        .map_err(service_failure)?
        .ok_or(Failure::Problem(Problem::Torrent))?;
        let complete = torrent["metadata_percent_complete"].as_f64() == Some(1.0);
        if complete || running || since.elapsed() > LOOK_WAIT {
            break torrent;
        }
        std::thread::sleep(Duration::from_millis(500));
    };
    if metainfo.is_none() && !running {
        let _ = rpc::call("torrent_stop", json!({ "ids": [hash] }));
    }
    if metainfo.is_none() {
        keep_metainfo(&hash, &torrent);
    }
    let files: Vec<(String, u64)> = files_of(&torrent)
        .into_iter()
        .map(|(path, size, _, _)| (path, size))
        .collect();
    if !files.is_empty() && !readable(&files) {
        if !running {
            forget_torrent(&hash);
        }
        return Err(Failure::Problem(Problem::Torrent));
    }
    let name = match files.first() {
        Some((path, _)) => files::clean_name(path.split('/').next().unwrap_or(path)),
        None => {
            let name = torrent_list::magnet_name(link);
            if name.is_empty() {
                "torrent".to_owned()
            } else {
                files::clean_name(&name)
            }
        }
    };
    let link = if file.is_some() {
        String::new()
    } else {
        link.to_owned()
    };
    Ok((
        hash,
        Looked {
            at: Instant::now(),
            link,
            name,
            files,
        },
    ))
}

/// The .torrent Transmission made from a magnet link's list, kept with
/// the engine's own state for a restart
fn keep_metainfo(hash: &str, torrent: &Value) {
    if saved(hash, "torrent").exists() {
        return;
    }
    let path = torrent["torrent_file"].as_str().map(PathBuf::from);
    let inside = path
        .as_ref()
        .is_some_and(|path| path.starts_with(rpc::holding().parent().unwrap_or(Path::new("/"))));
    if let Some(metainfo) = path.filter(|_| inside).and_then(|path| read_limited(&path)) {
        save(hash, Some(&metainfo), None);
    }
}

/// "Download" in the window, after a look: one line for the torrent, with
/// every file or those chosen. The same torrent on its way is brought
/// forward instead.
pub fn add(shared: &Shared, hash: &str, chosen: Option<Vec<u32>>) -> Vec<u64> {
    let mut engine = shared.lock();
    if !engine.settings.torrents || permission() == Permission::Off {
        return Vec::new();
    }
    // The same torrent on the list: that line again, never a second one
    // in the same holding folder
    if let Some((id, state)) = engine
        .items
        .iter()
        .find(|item| item.state != State::Done && same_torrent(item, hash))
        .map(|item| (item.id, item.state))
    {
        if state == State::Failed {
            again(&mut engine, id);
        }
        engine.command("first", id);
        return vec![id];
    }
    let Some(looked) = engine.torrent.looks.get(hash).cloned() else {
        return Vec::new();
    };
    let count = looked.files.len();
    let chosen: Option<Vec<u32>> = chosen
        .map(|mut chosen| {
            chosen.retain(|at| (*at as usize) < count);
            chosen.sort_unstable();
            chosen.dedup();
            chosen
        })
        .filter(|chosen| chosen.len() < count);
    if chosen.as_ref().is_some_and(Vec::is_empty) {
        return Vec::new();
    }
    let size = match &chosen {
        Some(chosen) => chosen.iter().map(|at| looked.files[*at as usize].1).sum(),
        None => looked.files.iter().map(|(_, size)| size).sum(),
    };
    let id = engine.next_id();
    let link = if looked.link.is_empty() {
        magnet_for(hash, &looked.name)
    } else {
        looked.link.clone()
    };
    let folder = engine.folder.clone();
    let mut item = Item::new(id, &link, &folder, list::now());
    item.name = looked.name.clone();
    item.size = (count > 0).then_some(size);
    item.resumable = true;
    item.torrent = Some(Torrent {
        hash: hash.to_owned(),
        files: count as u32,
        chosen: chosen.as_ref().map_or(count, Vec::len) as u32,
        folder: is_folder(&looked.files),
        ..Torrent::default()
    });
    if let Some(chosen) = &chosen {
        save(hash, None, Some(chosen));
    }
    engine.items.push(item);
    engine.trim();
    engine.changed();
    vec![id]
}

/// A magnet link for a torrent that came as a file: what "Copy the
/// address" gives
fn magnet_for(hash: &str, name: &str) -> String {
    let topic = if hash.len() == 64 {
        format!("urn:btmh:1220{hash}")
    } else {
        format!("urn:btih:{hash}")
    };
    let name: String = name
        .bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' => {
                (byte as char).to_string()
            }
            _ => format!("%{byte:02X}"),
        })
        .collect();
    format!("magnet:?xt={topic}&dn={name}")
}

/// The files left out, from those chosen (none: every file)
fn unwanted(hash: &str, count: u32) -> Vec<u32> {
    match saved_chosen(hash) {
        Some(chosen) => (0..count).filter(|at| !chosen.contains(at)).collect(),
        None => Vec::new(),
    }
}

/// What the service is held to now, from the settings and the account
pub fn current_limits(engine: &Engine) -> rpc::Limits {
    rpc::limits(
        engine.settings.send,
        permission() != Permission::Adult,
        engine.settings.room,
        engine.rate(),
    )
}

fn set_step(shared: &Shared, id: u64, word: &str) {
    let mut engine = shared.lock();
    if let Some(item) = engine.item_mut(id)
        && item.step != word
    {
        item.step = word.to_owned();
        engine.generation += 1;
    }
    drop(engine);
    shared.changed.notify_all();
}

/// What a running torrent asks of the service each time it is looked at
const POLLED: &[&str] = &[
    "status",
    "error",
    "error_string",
    "left_until_done",
    "size_when_done",
    "rate_download",
    "rate_upload",
    "uploaded_ever",
    "peers_sending_to_us",
    "metadata_percent_complete",
    "eta",
    "honors_session_limits",
    "group",
    "upload_limited",
    "seed_ratio_mode",
    "seed_idle_mode",
    "peer_limit",
];

fn stop_in_service(hash: &str) {
    let _ = rpc::call("torrent_stop", json!({ "ids": [hash] }));
}

/// Runs a torrent's line until its files are in the Downloads folder, it
/// is paused or stopped, or it fails
pub fn fetch(shared: &Shared, id: u64, job: &Job) -> Result<(), Failure> {
    if permission() == Permission::Off {
        return Err(Failure::Problem(Problem::Off));
    }
    let (hash, link, downloads, count, left) = {
        let engine = shared.lock();
        let item = engine.item(id).ok_or(Failure::Stopped)?;
        let torrent = item.torrent.as_ref().ok_or(Failure::Stopped)?;
        let left = item.size.unwrap_or(0).saturating_sub(item.got);
        (
            torrent.hash.clone(),
            item.link.clone(),
            engine.folder.clone(),
            torrent.files,
            left,
        )
    };
    if !torrent_list::is_hash(&hash) {
        return Err(Failure::Problem(Problem::Torrent));
    }
    files::ready_folder(&downloads).map_err(|error| Failure::Disk(error.kind()))?;
    if files::missing(&downloads, left).is_some() {
        return Err(Failure::Full);
    }
    set_step(shared, id, step::SOURCES);
    rpc::start().map_err(service_failure)?;
    if get(&hash, &["hash_string"])
        .map_err(service_failure)?
        .is_none()
    {
        // The service no longer has it: again, from what the engine kept
        let metainfo = match read_limited(&saved(&hash, "torrent")) {
            Some(metainfo) => Some(metainfo),
            None if torrent_list::is_torrent_link(&link) => Some(download_metainfo(&link)?),
            None => None,
        };
        add_to_service(
            metainfo.as_deref(),
            &link,
            Some(&hash),
            &unwanted(&hash, count),
        )?;
    }
    let mut held = rpc::torrent_settings();
    // The files chosen, as the window last said (the service may have
    // kept them all since the look)
    // (an empty list would mean every file to the service)
    let left_out = unwanted(&hash, count);
    if let Some(chosen) = saved_chosen(&hash).filter(|chosen| !chosen.is_empty())
        && !left_out.is_empty()
    {
        held["files_wanted"] = json!(chosen);
        held["files_unwanted"] = json!(left_out);
    }
    rpc::call("torrent_set", with_ids(&hash, held)).map_err(service_failure)?;
    rpc::call("torrent_start", json!({ "ids": [hash] })).map_err(service_failure)?;
    let started = Instant::now();
    let mut sourced: Option<Instant> = None;
    let mut listed = count > 0;
    let mut quiet: Option<(Instant, u64)> = None;
    loop {
        std::thread::sleep(Duration::from_millis(500));
        match job.asked() {
            GO => {}
            DELETE => {
                forget_torrent(&hash);
                return Err(Failure::Stopped);
            }
            _ => {
                stop_in_service(&hash);
                return Err(Failure::Stopped);
            }
        }
        if permission() == Permission::Off {
            stop_in_service(&hash);
            return Err(Failure::Problem(Problem::Off));
        }
        // Gone from the service under way: it is added again next time
        let torrent = get(&hash, POLLED)
            .map_err(service_failure)?
            .ok_or(Failure::Offline)?;
        let held = rpc::torrent_settings();
        if rpc::drifted(&held, &torrent) {
            rpc::call("torrent_set", with_ids(&hash, held)).map_err(service_failure)?;
        }
        let number = |key: &str| torrent[key].as_u64().unwrap_or(0);
        // Nothing leaves while sending is off (a few seconds after it was
        // turned off, for what was on its way): if the service sent
        // anyway, the torrent stops at once
        let sent = number("uploaded_ever");
        if current_limits(&shared.lock()).send > 0 {
            quiet = None;
        } else {
            let (since, before) = *quiet.get_or_insert((Instant::now(), sent));
            if since.elapsed() < QUIET_AFTER {
                quiet = Some((since, sent));
            } else if sent > before {
                eprintln!(
                    "Torrent {id}: {} bytes sent while sending was off",
                    sent - before
                );
                stop_in_service(&hash);
                return Err(Failure::Problem(Problem::Other));
            }
        }
        let metadata = torrent["metadata_percent_complete"].as_f64() == Some(1.0);
        if metadata && !listed {
            list_arrived(shared, id, &hash)?;
            listed = true;
        }
        if number("error") == 3 {
            // The service could not write: the disk, most of the time
            let said = torrent["error_string"].as_str().unwrap_or("");
            eprintln!("Torrent {id}: {said}");
            stop_in_service(&hash);
            return Err(if said.to_ascii_lowercase().contains("space") {
                Failure::Full
            } else {
                Failure::Disk(std::io::ErrorKind::Other)
            });
        }
        let status = number("status");
        let checking = matches!(status, 1 | 2);
        let (left, size) = (number("left_until_done"), number("size_when_done"));
        if metadata && listed && left == 0 && size > 0 && !checking {
            return finish(shared, id, &hash, &downloads);
        }
        if status == 0 {
            let _ = rpc::call("torrent_start", json!({ "ids": [hash] }));
        }
        if metadata && files::missing(&downloads, left).is_some() {
            stop_in_service(&hash);
            return Err(Failure::Full);
        }
        let sources = number("peers_sending_to_us");
        if sources > 0 {
            sourced = Some(Instant::now());
        }
        if sourced.unwrap_or(started).elapsed() > NO_SOURCE {
            stop_in_service(&hash);
            return Err(Failure::Problem(Problem::NoSource));
        }
        let word = if !metadata {
            step::LIST
        } else if checking {
            step::CHECK
        } else if sources > 0 {
            ""
        } else if sourced.is_none() && started.elapsed() < FIRST_SOURCES {
            step::SOURCES
        } else {
            step::NOSOURCE
        };
        let mut engine = shared.lock();
        let Some(item) = engine.item_mut(id) else {
            return Err(Failure::Stopped);
        };
        // The service counts whole pieces, a little of the files left out
        // among them: the line keeps the size of the files chosen
        if metadata && size > 0 {
            let total = item.size.filter(|total| *total > 0).unwrap_or(size);
            let got = u128::from(size.saturating_sub(left)) * u128::from(total) / u128::from(size);
            item.size = Some(total);
            item.got = u64::try_from(got).unwrap_or(total).min(total);
        }
        item.speed = number("rate_download");
        item.left = torrent["eta"]
            .as_i64()
            .and_then(|eta| u64::try_from(eta).ok())
            .filter(|eta| *eta > 0);
        item.step = word.to_owned();
        if let Some(torrent_line) = item.torrent.as_mut() {
            torrent_line.sources = sources.min(10_000) as u32;
            torrent_line.sending = number("rate_upload");
            torrent_line.sent = number("uploaded_ever");
        }
        engine.generation += 1;
        drop(engine);
        shared.changed.notify_all();
    }
}

fn with_ids(hash: &str, mut params: Value) -> Value {
    params["ids"] = json!([hash]);
    params
}

/// A magnet link's list of files arrived while it downloads: checked, and
/// the line gets its name and size
fn list_arrived(shared: &Shared, id: u64, hash: &str) -> Result<(), Failure> {
    let torrent = get(hash, &["files", "torrent_file"])
        .map_err(service_failure)?
        .ok_or(Failure::Offline)?;
    let files: Vec<(String, u64)> = files_of(&torrent)
        .into_iter()
        .map(|(path, size, _, _)| (path, size))
        .collect();
    if !readable(&files) {
        forget_torrent(hash);
        return Err(Failure::Problem(Problem::Torrent));
    }
    keep_metainfo(hash, &torrent);
    let mut engine = shared.lock();
    if let Some(item) = engine.item_mut(id) {
        item.name = files::clean_name(files[0].0.split('/').next().unwrap_or(""));
        item.size = Some(files.iter().map(|(_, size)| size).sum());
        if let Some(line) = item.torrent.as_mut() {
            line.files = files.len() as u32;
            line.chosen = line.files;
            line.folder = is_folder(&files);
        }
    }
    engine.changed();
    Ok(())
}

/// At 100 %: the torrent stops (nothing is sent once it arrived), its
/// files asked for move into the Downloads folder, and it leaves the
/// service with whatever was left out
fn finish(shared: &Shared, id: u64, hash: &str, downloads: &Path) -> Result<(), Failure> {
    set_step(shared, id, step::FINISH);
    stop_in_service(hash);
    let torrent = get(hash, &["files", "file_stats"])
        .map_err(service_failure)?
        .ok_or(Failure::Offline)?;
    let paths: Vec<String> = files_of(&torrent)
        .into_iter()
        .filter(|(_, _, wanted, _)| *wanted)
        .map(|(path, _, _, _)| path)
        .collect();
    // The other lines' names, so as not to hold the list while files move
    let others: HashSet<String> = {
        let engine = shared.lock();
        engine
            .items
            .iter()
            .filter(|item| item.id != id && item.state != State::Failed)
            .map(|item| item.name.clone())
            .collect()
    };
    let name = torrent_files::arrive(&holding(hash), downloads, &paths, |name| {
        others.contains(name)
    })
    .map_err(|error| {
        eprintln!("Torrent {id}: the files could not be moved: {error}");
        match error.kind() {
            std::io::ErrorKind::StorageFull => Failure::Full,
            std::io::ErrorKind::Other => Failure::Problem(Problem::Torrent),
            kind => Failure::Disk(kind),
        }
    })?;
    forget_torrent(hash);
    let mut engine = shared.lock();
    let item = engine.item_mut(id).ok_or(Failure::Stopped)?;
    item.name = name;
    item.state = State::Done;
    item.ended = list::now();
    item.got = item.size.unwrap_or(item.got);
    item.speed = 0;
    item.left = None;
    item.connections = 0;
    item.step.clear();
    if let Some(line) = item.torrent.as_mut() {
        line.sources = 0;
        line.sending = 0;
    }
    let arrived = item.clone();
    engine.events.push(Event::Arrived(arrived));
    engine.changed();
    Ok(())
}

/// A torrent leaves the service with its files, and what the engine kept
/// of it goes
pub fn forget_torrent(hash: &str) {
    if !torrent_list::is_hash(hash) {
        return;
    }
    if rpc::up() {
        let _ = rpc::call(
            "torrent_remove",
            json!({ "ids": [hash], "delete_local_data": true }),
        );
    }
    torrent_files::remove_holding(&holding(hash));
    let _ = std::fs::remove_file(saved(hash, "torrent"));
    let _ = std::fs::remove_file(saved(hash, "json"));
}

/// A line that will not arrive: what was received goes, except where
/// "Try again" resumes it (a parent's rule, no source for a day)
pub fn forget(item: &Item) {
    let Some(torrent) = &item.torrent else {
        return;
    };
    let resumable =
        item.state == State::Failed && matches!(item.problem, Problem::Off | Problem::NoSource);
    if !resumable {
        forget_torrent(&torrent.hash);
    }
}

/// "Try again" on a torrent that failed: the same line waits again, with
/// what it had received
pub fn again(engine: &mut Engine, id: u64) -> bool {
    let Some(item) = engine.item_mut(id) else {
        return false;
    };
    if item.state != State::Failed || item.torrent.is_none() {
        return false;
    }
    // Only a parent's rule and a day without sources keep what arrived
    if !matches!(item.problem, Problem::Off | Problem::NoSource) {
        item.got = 0;
    }
    item.state = State::Waiting;
    item.problem = Problem::None;
    item.step.clear();
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_as_the_service_reads_it() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
        assert_eq!(base64(&[0xff, 0xfe, 0x00]), "//4A");
    }

    #[test]
    fn a_file_gets_a_magnet_link() {
        let hash = "c9e15763f722f23e98a29decdfae341b98d53056";
        let link = magnet_for(hash, "Big Buck Bunny");
        assert_eq!(
            link,
            format!("magnet:?xt=urn:btih:{hash}&dn=Big%20Buck%20Bunny")
        );
        assert_eq!(torrent_list::magnet_hash(&link).as_deref(), Some(hash));
        assert_eq!(torrent_list::magnet_name(&link), "Big Buck Bunny");
        let v2 = "ab".repeat(32);
        assert_eq!(torrent_list::magnet_hash(&magnet_for(&v2, "x")), Some(v2));
    }

    #[test]
    fn what_the_window_lists() {
        assert_eq!(inner("Film/sub/a.srt"), "sub/a.srt");
        assert_eq!(inner("linux.iso"), "linux.iso");
        assert!(!is_folder(&[("linux.iso".into(), 1)]));
        assert!(is_folder(&[("Film/a.mkv".into(), 1)]));
        assert!(readable(&[
            ("Film/a.mkv".into(), 1),
            ("Film/b.srt".into(), 2)
        ]));
        assert!(!readable(&[("../a".into(), 1)]));
        let torrent = json!({
            "files": [{"name": "F/a", "length": 5, "bytes_completed": 5}, {"name": "F/b", "length": 3, "bytes_completed": 0}],
            "file_stats": [{"wanted": true}, {"wanted": false}],
        });
        assert_eq!(
            files_of(&torrent),
            vec![
                ("F/a".into(), 5, true, true),
                ("F/b".into(), 3, false, false)
            ]
        );
    }
}
