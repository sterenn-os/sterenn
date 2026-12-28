// The engine's list and queue on their own, without the network: two
// large files at a time, failures, undo, tries spread out, the journal.

use super::*;
use sterenn_core::host::Host;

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
    // The third large file waits. The small one goes beside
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
    let folder = std::env::temp_dir().join(format!("sterenn-dl-journal-{}", std::process::id()));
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

#[test]
fn a_damaged_list_takes_no_torrent_out() {
    let host = Host::new("damaged-list");
    host.program("timedatectl", "echo yes");
    let folder = std::env::temp_dir().join(format!("sterenn-damaged-list-{}", std::process::id()));
    let state = folder.join("state");
    let path = state.join(list::LIST);
    for (text, partial) in [
        (r#"{"version":1,"items":[]}"#, false),
        (r#"{"version":2,"items":[]}"#, true),
        (r#"{"version":1,"ite"#, true),
        ("", true),
    ] {
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&state).unwrap();
        std::fs::write(&path, text).unwrap();
        assert_eq!(Engine::load(&folder, &state).partial, partial, "{text}");
    }
    // The list started again: the torrents of the one kept aside still wait
    assert!(Engine::load(&folder, &state).partial);
    let aside = path.with_extension("json.unreadable");
    let long_ago = std::time::Duration::from_secs((list::KEPT_DAYS + 1) * 86_400);
    let file = std::fs::File::options().write(true).open(aside).unwrap();
    file.set_modified(std::time::SystemTime::now() - long_ago)
        .unwrap();
    assert!(!Engine::load(&folder, &state).partial);
    // Not before network time set the clock, nor one dated after now
    host.program("timedatectl", "echo no");
    assert!(Engine::load(&folder, &state).partial);
    host.program("timedatectl", "echo yes");
    file.set_modified(std::time::SystemTime::now() + long_ago)
        .unwrap();
    assert!(Engine::load(&folder, &state).partial);
    std::fs::remove_dir_all(&folder).unwrap();
}

/// A finished download leaves the list after 90 days. The clock may be
/// ahead until network time sets it: nothing leaves before
#[test]
fn a_finished_download_leaves_the_list_after_a_while() {
    let host = Host::new("old-downloads");
    let folder = host.path("/Downloads");
    let state = host.path("/state");
    let mut engine = Engine::load(&folder, &state);
    let (old, recent, waiting) = (
        line(&mut engine, 10),
        line(&mut engine, 10),
        line(&mut engine, 10),
    );
    let long_ago = list::now() - (list::KEPT_DAYS + 1) * 86_400;
    for id in [old, recent, waiting] {
        engine.item_mut(id).unwrap().added = long_ago;
    }
    for (id, ended) in [(old, long_ago + 60), (recent, list::now() - 60)] {
        let item = engine.item_mut(id).unwrap();
        item.state = State::Done;
        item.ended = ended;
    }
    engine.save().unwrap();
    let left = || {
        let engine = Engine::load(&folder, &state);
        engine.items.iter().map(|item| item.id).collect::<Vec<_>>()
    };
    for not_set in ["echo no", "exit 1"] {
        host.program("timedatectl", not_set);
        assert_eq!(left(), [old, recent, waiting], "{not_set}");
    }
    host.program("timedatectl", "echo yes");
    assert_eq!(left(), [recent, waiting]);
}
