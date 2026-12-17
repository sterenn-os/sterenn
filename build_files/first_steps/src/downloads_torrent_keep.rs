// What goes on around a torrent's line while the engine runs: its files
// in the details (a box ticked or cleared while it downloads), and the
// keeper, which holds the account's torrent service to the engine's
// settings, takes out what the list no longer has and stops the service
// once nothing is left for it to do.

use crate::downloads_torrent::{
    current_limits, files_of, forget_torrent, get, inner, permission, save,
};
use crate::downloads_torrent_rpc as rpc;
use crate::downloads_video::Permission;
use crate::downloads_worker::Shared;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use sterenn_core::downloads_list::{self as list, State};
use sterenn_core::downloads_torrent_list::{self as torrent_list, MOST_CHOICE};

/// A torrent the list no longer has goes after this (longer than "Undo"
/// keeps a line)
const UNKNOWN_KEPT: Duration = Duration::from_secs(90);
/// Nothing to do for this long: the service stops
const IDLE_STOP: Duration = Duration::from_secs(60);
/// How often the keeper checks what the service is held to
const KEEP_CHECK: Duration = Duration::from_secs(10);
/// The service down: how often the keeper looks at what is left on the disk
const DOWN_LOOK: Duration = Duration::from_secs(60);

/// The keeper's thread, woken when the service starts
static KEEPER: OnceLock<std::thread::Thread> = OnceLock::new();

/// The service was started: the keeper looks after it at once
pub fn started() {
    if let Some(keeper) = KEEPER.get() {
        keeper.unpark();
    }
}

/// The files of a torrent's line, for its details: path, size, chosen,
/// arrived (up to MOST_CHOICE)
pub fn files(shared: &Shared, id: u64) -> Value {
    let hash = {
        let engine = shared.lock();
        let Some(hash) = engine
            .item(id)
            .filter(|item| item.state.is_unfinished())
            .and_then(|item| item.torrent.as_ref())
            .map(|torrent| torrent.hash.clone())
        else {
            return json!({ "ok": false });
        };
        hash
    };
    if permission() == Permission::Off || rpc::start().is_err() {
        return json!({ "ok": false });
    }
    let Ok(Some(torrent)) = get(&hash, &["files", "file_stats"]) else {
        return json!({ "ok": false });
    };
    let all = files_of(&torrent);
    if all.len() > MOST_CHOICE {
        return json!({ "ok": true, "count": all.len(), "files": [] });
    }
    let listed: Vec<Value> = all
        .iter()
        .map(|(path, size, wanted, done)| {
            json!({ "name": inner(path), "size": size, "chosen": wanted, "arrived": done })
        })
        .collect();
    json!({ "ok": true, "count": all.len(), "files": listed })
}

/// A box ticked or cleared in the details while the torrent downloads:
/// one file at least stays
pub fn choose(shared: &Shared, id: u64, at: u32, chosen: bool) -> bool {
    let Some(hash) = shared
        .lock()
        .item(id)
        .filter(|item| item.state.is_unfinished())
        .and_then(|item| item.torrent.as_ref())
        .map(|torrent| torrent.hash.clone())
    else {
        return false;
    };
    if rpc::start().is_err() {
        return false;
    }
    let Ok(Some(torrent)) = get(&hash, &["files", "file_stats"]) else {
        return false;
    };
    let all = files_of(&torrent);
    if at as usize >= all.len() || all.len() > MOST_CHOICE {
        return false;
    }
    let mut wanted: Vec<u32> = (0..all.len() as u32)
        .filter(|n| all[*n as usize].2)
        .collect();
    if chosen {
        wanted.push(at);
    } else {
        wanted.retain(|n| *n != at);
    }
    wanted.sort_unstable();
    wanted.dedup();
    if wanted.is_empty() {
        return false;
    }
    let mut asked = json!({ "ids": [hash] });
    asked[if chosen {
        "files_wanted"
    } else {
        "files_unwanted"
    }] = json!([at]);
    if rpc::call("torrent_set", asked).is_err() {
        return false;
    }
    save(&hash, None, Some(&wanted));
    let size = wanted.iter().map(|n| all[*n as usize].1).sum();
    let mut engine = shared.lock();
    if let Some(item) = engine.item_mut(id) {
        item.size = Some(size);
        if let Some(line) = item.torrent.as_mut() {
            line.chosen = wanted.len() as u32;
        }
    }
    engine.changed();
    drop(engine);
    shared.changed.notify_all();
    true
}

/// While the engine runs: the service held to its settings (every few
/// seconds, whoever else speaks to it), running only what the list runs,
/// the torrents the list no longer has taken out of it and off the disk,
/// and the service stopped once idle for a minute. While the service is
/// down the keeper sleeps until it starts (started), a minute at most.
pub fn keep(shared: &Shared) {
    let _ = KEEPER.set(std::thread::current());
    let mut idle: Option<Instant> = None;
    let mut unknown: HashMap<String, Instant> = HashMap::new();
    let mut checked: Option<Instant> = None;
    let mut up = true;
    loop {
        if up {
            std::thread::sleep(Duration::from_secs(2));
        } else {
            std::thread::park_timeout(DOWN_LOOK);
        }
        up = rpc::up();
        if up && permission() == Permission::Off {
            rpc::stop();
            continue;
        }
        if checked.is_some_and(|at| at.elapsed() < KEEP_CHECK) {
            continue;
        }
        checked = Some(Instant::now());
        let (looking, limits, known, running) = {
            let mut engine = shared.lock();
            engine.torrent.tidy();
            let torrents = || {
                engine
                    .items
                    .iter()
                    .filter_map(|item| Some((item, item.torrent.as_ref()?.hash.clone())))
            };
            let running: HashSet<String> = torrents()
                .filter(|(item, _)| engine.jobs.contains_key(&item.id))
                .map(|(_, hash)| hash)
                .collect();
            let known: HashSet<String> = torrents()
                .filter(|(item, _)| item.state != State::Done)
                .map(|(_, hash)| hash)
                .chain(engine.torrent.looks.keys().cloned())
                .collect();
            let looking = engine.torrent.looking > 0;
            (looking, current_limits(&engine), known, running)
        };
        let mut in_service: Vec<String> = Vec::new();
        if up {
            hold(limits);
            let answer = rpc::call(
                "torrent_get",
                json!({ "fields": ["hash_string", "status"] }),
            );
            for torrent in answer
                .iter()
                .flat_map(|answer| answer["torrents"].as_array())
                .flatten()
            {
                let Some(hash) = torrent["hash_string"].as_str().map(str::to_ascii_lowercase)
                else {
                    continue;
                };
                // After a restart the service runs again what ran before:
                // only what the list runs now goes on
                if !looking && torrent["status"].as_u64() != Some(0) && !running.contains(&hash) {
                    let _ = rpc::call("torrent_stop", json!({ "ids": [hash] }));
                }
                in_service.push(hash);
            }
        }
        if !looking {
            let mut present = left_on_disk();
            present.extend(in_service.iter().cloned());
            unknown.retain(|hash, _| present.contains(hash) && !known.contains(hash));
            for hash in present.into_iter().filter(|hash| !known.contains(hash)) {
                let since = *unknown.entry(hash.clone()).or_insert_with(Instant::now);
                if since.elapsed() >= UNKNOWN_KEPT {
                    forget_torrent(&hash);
                    unknown.remove(&hash);
                }
            }
        }
        // The service stays while it has something to do or to clear
        let clearing = in_service.iter().any(|hash| !known.contains(hash));
        match (!up || looking || !running.is_empty() || clearing, idle) {
            (true, _) => idle = None,
            (false, None) => idle = Some(Instant::now()),
            (false, Some(since)) if since.elapsed() >= IDLE_STOP => {
                rpc::stop();
                idle = None;
            }
            (false, Some(_)) => {}
        }
    }
}

/// The torrents something of which is still on the disk: in the service's
/// folder, or kept by the engine for a restart
fn left_on_disk() -> HashSet<String> {
    let names = |folder: std::path::PathBuf| -> Vec<String> {
        std::fs::read_dir(folder)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| entry.file_name().into_string().ok())
            .collect()
    };
    names(rpc::holding())
        .into_iter()
        .chain(
            names(list::state_folder().join("torrents"))
                .into_iter()
                .map(|name| {
                    name.split_once('.')
                        .map_or(name.clone(), |(hash, _)| hash.to_owned())
                }),
        )
        .filter(|name| torrent_list::is_hash(name))
        .collect()
}

/// The session's settings as the engine wants them, set again if anything
/// moved them
pub fn hold(limits: rpc::Limits) {
    let wanted = rpc::session_settings(limits);
    let keys: Vec<&String> = wanted
        .as_object()
        .map(|map| map.keys().collect())
        .unwrap_or_default();
    let now = rpc::call("session_get", json!({ "fields": keys }));
    if now.as_ref().is_ok_and(|now| !rpc::drifted(&wanted, now)) {
        return;
    }
    if let Err(error) = rpc::call("session_set", wanted) {
        eprintln!("Torrents: the service's settings could not be set: {error:?}");
    }
}
