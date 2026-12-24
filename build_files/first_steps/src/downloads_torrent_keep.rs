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
    let chosen_now: Vec<bool> = all.iter().map(|file| file.2).collect();
    let Some(wanted) = chosen_after(&chosen_now, at, chosen) else {
        return false;
    };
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

/// The files chosen once the box of file `at` is ticked or cleared, from
/// those chosen now (None: no such file, too many files to choose from, or
/// none left)
fn chosen_after(chosen_now: &[bool], at: u32, chosen: bool) -> Option<Vec<u32>> {
    if at as usize >= chosen_now.len() || chosen_now.len() > MOST_CHOICE {
        return None;
    }
    let mut wanted: Vec<u32> = (0..chosen_now.len() as u32)
        .filter(|n| chosen_now[*n as usize])
        .collect();
    if chosen {
        wanted.push(at);
    } else {
        wanted.retain(|n| *n != at);
    }
    wanted.sort_unstable();
    wanted.dedup();
    (!wanted.is_empty()).then_some(wanted)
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
        let (looking, partial, limits, known, running) = {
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
            let limits = current_limits(&engine);
            (looking, engine.partial, limits, known, running)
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
        if !looking && !partial {
            let mut present = left_on_disk();
            present.extend(in_service.iter().cloned());
            for hash in left_over(&mut unknown, present, &known, Instant::now()) {
                forget_torrent(&hash);
            }
        }
        // The service stays while it has something to do or to clear
        let clearing = !partial && in_service.iter().any(|hash| !known.contains(hash));
        let busy = !up || looking || !running.is_empty() || clearing;
        if stops(busy, &mut idle, Instant::now()) {
            rpc::stop();
        }
    }
}

/// The torrents the list no longer has (`present`: on the disk or in the
/// service) that waited UNKNOWN_KEPT since first seen (`unknown`): to take
/// out now
fn left_over(
    unknown: &mut HashMap<String, Instant>,
    present: HashSet<String>,
    known: &HashSet<String>,
    now: Instant,
) -> Vec<String> {
    unknown.retain(|hash, _| present.contains(hash) && !known.contains(hash));
    let mut gone = Vec::new();
    for hash in present.into_iter().filter(|hash| !known.contains(hash)) {
        let since = *unknown.entry(hash.clone()).or_insert(now);
        if now.saturating_duration_since(since) >= UNKNOWN_KEPT {
            unknown.remove(&hash);
            gone.push(hash);
        }
    }
    gone
}

/// Whether the service stops now: once it had nothing to do (`busy`) for
/// IDLE_STOP; `idle` says since when
fn stops(busy: bool, idle: &mut Option<Instant>, now: Instant) -> bool {
    match (busy, *idle) {
        (true, _) => *idle = None,
        (false, None) => *idle = Some(now),
        (false, Some(since)) if now.saturating_duration_since(since) >= IDLE_STOP => {
            *idle = None;
            return true;
        }
        (false, Some(_)) => {}
    }
    false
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::downloads_torrent::tests::{FILM, Service, film_added, one_at_a_time};
    use sterenn_core::host::Host;

    #[test]
    fn a_torrent_s_files_ticked_while_it_downloads() {
        let _one = one_at_a_time();
        let host = Host::new("keep-files");
        let (service, shared, id) = film_added(&host, None);
        assert_eq!(
            files(&shared, id),
            json!({ "ok": true, "count": 2, "files": [
                { "name": "film.mkv", "size": 700, "chosen": true, "arrived": true },
                { "name": "film.srt", "size": 3, "chosen": true, "arrived": true },
            ]})
        );
        // The subtitles left out: the service and the line follow
        assert!(choose(&shared, id, 1, false));
        assert_eq!(
            service.last("torrent_set"),
            json!({ "ids": [FILM], "files_unwanted": [1] })
        );
        assert_eq!(files(&shared, id)["files"][1]["chosen"], false);
        {
            let engine = shared.lock();
            let item = engine.item(id).unwrap();
            assert_eq!(item.size, Some(700));
            assert_eq!(item.torrent.as_ref().unwrap().chosen, 1);
        }
        // The last file stays, and there is no third one
        assert!(!choose(&shared, id, 0, false));
        assert!(!choose(&shared, id, 2, true));
        assert!(choose(&shared, id, 1, true));
        assert_eq!(shared.lock().item(id).unwrap().size, Some(703));
        // No such line, or one that arrived
        assert_eq!(files(&shared, id + 1), json!({ "ok": false }));
        shared.lock().item_mut(id).unwrap().state = State::Done;
        assert_eq!(files(&shared, id), json!({ "ok": false }));
        assert!(!choose(&shared, id, 1, false));
    }

    #[test]
    fn the_service_is_held_to_the_engine_s_settings() {
        let _one = one_at_a_time();
        let _host = Host::new("keep-hold");
        let service = Service::start();
        let quiet = rpc::Limits {
            send: 0,
            receive: 0,
        };
        // Not as the engine wants: set
        hold(quiet);
        assert_eq!(service.methods(), ["session_get", "session_set"]);
        assert_eq!(service.lock().session["speed_limit_up"], 0);
        assert_eq!(service.lock().session["port_forwarding_enabled"], false);
        // As it wants: only looked at
        hold(quiet);
        assert_eq!(service.methods().len(), 3);
        // Moved by someone else, or sending turned on: set again
        service.lock().session["lpd_enabled"] = json!(true);
        hold(quiet);
        assert_eq!(service.lock().session["lpd_enabled"], false);
        hold(rpc::Limits {
            send: 100,
            receive: 0,
        });
        assert_eq!(service.lock().session["speed_limit_up"], 100);
        assert_eq!(service.methods().len(), 7);
    }

    #[test]
    fn what_is_left_on_the_disk() {
        let host = Host::new("keep-disk");
        host.set_env("HOME", &host.path("/home/lea").to_string_lossy());
        let other = "08ada5a7a6183aae1e09d831df6748d566095a10";
        std::fs::create_dir_all(rpc::holding().join(FILM)).unwrap();
        std::fs::create_dir_all(rpc::holding().join("lost+found")).unwrap();
        let kept = list::state_folder().join("torrents");
        std::fs::create_dir_all(&kept).unwrap();
        std::fs::write(kept.join(format!("{other}.torrent")), "").unwrap();
        std::fs::write(kept.join(format!("{other}.json")), "").unwrap();
        assert_eq!(
            left_on_disk(),
            HashSet::from([FILM.to_owned(), other.to_owned()])
        );
    }

    #[test]
    fn a_box_ticked_or_cleared() {
        let now = [true, false, true];
        assert_eq!(chosen_after(&now, 1, true), Some(vec![0, 1, 2]));
        assert_eq!(chosen_after(&now, 0, false), Some(vec![2]));
        // (ticked again: the same files)
        assert_eq!(chosen_after(&now, 2, true), Some(vec![0, 2]));
        // One file at least stays
        assert_eq!(chosen_after(&[false, true], 1, false), None);
        // No such file, or too many to choose from
        assert_eq!(chosen_after(&now, 3, true), None);
        assert_eq!(chosen_after(&vec![true; MOST_CHOICE + 1], 0, false), None);
        assert!(chosen_after(&vec![true; MOST_CHOICE], 0, false).is_some());
    }

    #[test]
    fn what_the_list_no_longer_has_goes_after_a_while() {
        let start = Instant::now();
        let set = |hashes: &[&str]| {
            hashes
                .iter()
                .map(|h| (*h).to_owned())
                .collect::<HashSet<_>>()
        };
        let known = set(&["kept"]);
        let mut unknown = HashMap::new();
        // First seen: kept a while (Undo may bring its line back)
        assert!(left_over(&mut unknown, set(&["kept", "old"]), &known, start).is_empty());
        let later = start + UNKNOWN_KEPT - Duration::from_secs(1);
        assert!(left_over(&mut unknown, set(&["kept", "old"]), &known, later).is_empty());
        let after = start + UNKNOWN_KEPT;
        assert_eq!(
            left_over(&mut unknown, set(&["kept", "old"]), &known, after),
            ["old"]
        );
        assert!(unknown.is_empty());
        // Back in the list, or gone meanwhile: forgotten as left over
        left_over(&mut unknown, set(&["back", "gone"]), &known, start);
        let known = set(&["kept", "back"]);
        assert!(left_over(&mut unknown, set(&["back"]), &known, after).is_empty());
        assert!(unknown.is_empty());
    }

    #[test]
    fn the_service_stops_once_idle_for_a_minute() {
        let start = Instant::now();
        let mut idle = None;
        assert!(!stops(false, &mut idle, start));
        assert_eq!(idle, Some(start));
        assert!(!stops(
            false,
            &mut idle,
            start + IDLE_STOP - Duration::from_secs(1)
        ));
        // Something to do meanwhile: the minute starts again
        assert!(!stops(true, &mut idle, start + Duration::from_secs(30)));
        assert_eq!(idle, None);
        assert!(!stops(false, &mut idle, start + IDLE_STOP));
        assert!(stops(false, &mut idle, start + 2 * IDLE_STOP));
        assert_eq!(idle, None);
    }
}
