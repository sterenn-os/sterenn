// Whether each browser is connected, as Settings > Browsers shows it, and
// "Connect…". A browser counts as connected once its extension said hello,
// until the engine finds it gone: the browser runs for a while with no hello
// since it started, or the connection closed without the extension's
// goodbye (protocol 2) while the browser goes on running. A closed browser
// cannot be asked: its row keeps what it showed last.
//
// "Connect…" writes the relay and its card in the browser's own folder
// (downloads_gate.rs), then opens the extension's page in that browser:
// the Chrome Web Store's, or our signed file for the browsers based on
// Firefox. The person adds it there; nothing is installed from here.

use crate::downloads_gate as gate;
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use sterenn_core::downloads_browser_list::{self as browsers, Family};
use sterenn_core::downloads_list as list;

/// A browser running this long with no hello since it started has lost
/// its extension
const NO_HELLO: u64 = 20;
/// A connection closed without its goodbye: the browser still running this
/// long after means the extension went (a browser takes a moment to end)
const DROPPED: Duration = Duration::from_secs(10);

/// A browser that spoke to the engine
#[derive(Default)]
pub struct Link {
    /// When it last said hello (seconds since 1970, kept)
    pub seen: u64,
    /// Its connections open now
    pub sessions: usize,
    /// What the window asked of its lines: (its number, "pause"...)
    pub acts: Vec<(u64, &'static str)>,
    /// Its extension went since its last hello (kept)
    pub lost: bool,
    /// Its extension may see private windows (kept)
    pub private: bool,
    /// The protocol its extension speaks: 1 (version 1.1), 2 (1.2 on)
    pub version: u64,
    /// Its connection closed without the extension's goodbye
    pub dropped: Option<Instant>,
}

/// The browsers as the journal kept them: "browsers" {id: last hello}, and
/// the lists "lost" and "private" (an older journal has the first alone)
pub fn links_from(value: &Value) -> HashMap<String, Link> {
    let listed = |key: &str, id: &str| {
        value
            .get(key)
            .and_then(Value::as_array)
            .is_some_and(|ids| ids.iter().any(|kept| kept.as_str() == Some(id)))
    };
    value
        .get("browsers")
        .and_then(Value::as_object)
        .map(|kept| {
            kept.iter()
                .filter(|(id, _)| browsers::browser(id).is_some())
                .map(|(id, seen)| {
                    let link = Link {
                        seen: seen.as_u64().unwrap_or(0),
                        lost: listed("lost", id),
                        private: listed("private", id),
                        ..Link::default()
                    };
                    (id.clone(), link)
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The browsers, into the journal
pub fn links_into(links: &HashMap<String, Link>, journal: &mut Map<String, Value>) {
    let mut ids: Vec<&String> = links.keys().collect();
    ids.sort();
    let seen: Map<String, Value> = ids
        .iter()
        .map(|id| ((*id).clone(), json!(links[*id].seen)))
        .collect();
    let lost: Vec<&String> = ids.iter().copied().filter(|id| links[*id].lost).collect();
    let private: Vec<&String> = ids
        .iter()
        .copied()
        .filter(|id| links[*id].private)
        .collect();
    journal.insert("browsers".into(), Value::Object(seen));
    journal.insert("lost".into(), json!(lost));
    journal.insert("private".into(), json!(private));
}

/// Its extension said hello: connected, and what it says of private windows
pub fn hello(link: &mut Link, message: &Value) {
    link.seen = list::now();
    link.lost = false;
    link.dropped = None;
    link.version = message
        .get("version")
        .and_then(Value::as_u64)
        .unwrap_or(1)
        .clamp(1, 2);
    link.private =
        link.version >= 2 && message.get("private").and_then(Value::as_bool) == Some(true);
}

/// A connection ended; `bye`: the extension said goodbye first (it closes
/// when it has nothing more to tell)
pub fn closed(link: &mut Link, bye: bool) {
    if link.version >= 2 && !bye && link.sessions == 0 {
        link.dropped = Some(Instant::now());
    }
}

/// Finds the extensions that went: true when a row changed. Reads Flatpak's
/// running apps, so the engine calls it only while a window watches or a
/// connection dropped.
pub fn check(links: &mut HashMap<String, Link>, runtime: &Path, now: u64) -> bool {
    let mut changed = false;
    let running = running(runtime);
    for browser in browsers::browsers() {
        let since = running.get(browser.id).copied();
        let link = links.entry(browser.id.to_owned()).or_default();
        if link.dropped.is_some_and(|at| at.elapsed() >= DROPPED) {
            link.dropped = None;
            if link.sessions == 0 && since.is_some() && !link.lost {
                link.lost = true;
                changed = true;
            }
        }
        let quiet = since.is_some_and(|start| now >= start + NO_HELLO && link.seen < start);
        if quiet && link.sessions == 0 && !link.lost {
            link.lost = true;
            changed = true;
        }
    }
    // Only what was heard of, or found lost, is kept
    links.retain(|_, link| link.seen > 0 || link.lost || link.sessions > 0);
    changed
}

/// A drop waits for its look
pub fn pending(links: &HashMap<String, Link>) -> bool {
    links.values().any(|link| link.dropped.is_some())
}

/// What Settings shows of each browser: "shown" when installed and a parent
/// lets this account open it, "open" while its extension speaks now (the
/// window may then ask it to pause a line), "connected" and "private"
pub fn rows(links: &HashMap<String, Link>, home: &Path) -> Vec<Value> {
    let rules = gate::rules();
    browsers::browsers()
        .filter_map(|browser| {
            let link = links.get(browser.id);
            let shown = browser.installed(home) && gate::may_open(rules.as_ref(), browser.id);
            if !shown && link.is_none() {
                return None;
            }
            let seen = link.map_or(0, |link| link.seen);
            let lost = link.is_some_and(|link| link.lost);
            Some(json!({
                "id": browser.id,
                "shown": shown,
                "seen": seen,
                "open": link.is_some_and(|link| link.sessions > 0),
                "connected": seen > 0 && !lost,
                "lost": lost,
                "private": link.is_some_and(|link| link.private),
            }))
        })
        .collect()
}

/// "Connect…": the relay and its card, our signed file for a browser based
/// on Firefox, then the browser on the extension's page. False when the
/// browser is not there or a parent does not let this account open it.
pub fn connect(id: &str) -> bool {
    let Some(browser) = browsers::browser(id) else {
        return false;
    };
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return false;
    };
    if !browser.installed(&home) || !gate::may_open(gate::rules().as_ref(), id) {
        return false;
    }
    let ready = gate::relay().and_then(|relay| gate::prepare_browser(&home, browser, &relay));
    let address = ready.and_then(|()| address(&home, browser.id, browser.family));
    let address = match address {
        Ok(address) => address,
        Err(error) => {
            eprintln!("Downloads: {}: {error}", browser.name);
            return false;
        }
    };
    // A unit of its own, never the engine's: the browser outlives it
    let started = Command::new("systemd-run")
        .args([
            "--user",
            "--quiet",
            "--collect",
            "--",
            "flatpak",
            "run",
            browser.id,
        ])
        .arg(&address)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .status();
    started.is_ok_and(|status| status.success())
}

/// The extension's page for the browser
fn address(home: &Path, id: &str, family: Family) -> std::io::Result<String> {
    match family {
        Family::Chrome => Ok(format!(
            "https://chromewebstore.google.com/detail/{}",
            browsers::CHROME_ITEM
        )),
        Family::Firefox => {
            // In the browser's own folder, which its sandbox sees
            let signed = std::fs::read(browsers::FIREFOX_EXTENSION)?;
            let path = gate::own_folder(home, id).join("sterenn-downloads.xpi");
            gate::write_if_changed(&path, &signed, 0o644)?;
            Ok(list::file_uri(&path))
        }
    }
}

/// The apps running now, and when the oldest sandbox of each started
/// (seconds since 1970). Flatpak keeps a folder per running app in
/// $XDG_RUNTIME_DIR/.flatpak: its "info" names the app, and the sandbox
/// holds a lock on its ".ref", made when it started.
pub fn running(runtime: &Path) -> HashMap<String, u64> {
    let mut running: HashMap<String, u64> = HashMap::new();
    let Ok(entries) = std::fs::read_dir(runtime.join(".flatpak")) else {
        return running;
    };
    for entry in entries.flatten().take(1000) {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.is_empty() || !name.bytes().all(|byte| byte.is_ascii_digit()) {
            continue;
        }
        let path = entry.path();
        let (Some(app), Some(since)) = (app_of(&path.join("info")), live_since(&path.join(".ref")))
        else {
            continue;
        };
        let oldest = running.entry(app).or_insert(since);
        *oldest = (*oldest).min(since);
    }
    running
}

/// The app's id in a sandbox's "info" (a key file: [Application] name=)
fn app_of(info: &Path) -> Option<String> {
    let text = std::fs::read_to_string(info).ok()?;
    let mut group = "";
    for line in text.lines().take(200) {
        let line = line.trim();
        if line.starts_with('[') {
            group = line;
        } else if group == "[Application]"
            && let Some(name) = line.strip_prefix("name=")
        {
            return Some(name.trim().to_owned());
        }
    }
    None
}

/// When the lock file was made, if a running sandbox holds it
fn live_since(lock: &Path) -> Option<u64> {
    use std::os::fd::AsRawFd;
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(lock)
        .ok()?;
    let made = u64::try_from(file.metadata().ok()?.mtime()).ok()?;
    let mut test = libc::flock {
        l_type: libc::F_WRLCK as libc::c_short,
        l_whence: libc::SEEK_SET as libc::c_short,
        l_start: 0,
        l_len: 0,
        l_pid: 0,
    };
    // SAFETY: the file stays open for the call, and test is the flock that
    // F_GETLK fills in
    let done = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_GETLK, &raw mut test) };
    (done == 0 && test.l_type != libc::F_UNLCK as libc::c_short).then_some(made)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ZEN: &str = "app.zen_browser.zen";

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("sterenn-dl-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    /// A running sandbox of `id`, as Flatpak leaves it; the lock goes with
    /// the file returned
    fn sandbox(runtime: &Path, number: &str, id: &str) -> std::fs::File {
        use std::os::fd::AsRawFd;
        let dir = runtime.join(".flatpak").join(number);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("info"),
            format!(
                "[Application]\nname={id}\nruntime=runtime/x\n\n[Instance]\ninstance-id={number}\n"
            ),
        )
        .unwrap();
        let lock = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(dir.join(".ref"))
            .unwrap();
        let mut read = libc::flock {
            l_type: libc::F_RDLCK as libc::c_short,
            l_whence: libc::SEEK_SET as libc::c_short,
            l_start: 0,
            l_len: 0,
            l_pid: 0,
        };
        // SAFETY: the file is open, and read is a valid flock; an open file
        // description lock, which another descriptor of this process sees
        let done = unsafe { libc::fcntl(lock.as_raw_fd(), libc::F_OFD_SETLK, &raw mut read) };
        assert_eq!(done, 0);
        lock
    }

    #[test]
    fn a_running_browser_and_since_when() {
        let runtime = folder("running");
        assert!(running(&runtime).is_empty());
        let held = sandbox(&runtime, "1234", ZEN);
        let since = running(&runtime)[ZEN];
        assert!(since.abs_diff(list::now()) < 5);
        // Another app, and a sandbox that ended (nobody holds its lock)
        let _other = sandbox(&runtime, "99", "org.mozilla.firefox");
        assert!(running(&runtime).contains_key("org.mozilla.firefox"));
        drop(held);
        assert!(!running(&runtime).contains_key(ZEN));
        // Not Flatpak's: a name that is not a number
        let _odd = sandbox(&runtime, "x1", ZEN);
        assert!(!running(&runtime).contains_key(ZEN));
        std::fs::remove_dir_all(&runtime).unwrap();
    }

    #[test]
    fn when_a_browser_counts_as_connected() {
        let runtime = folder("connected");
        let home = folder("connected-home");
        let mut links = HashMap::new();
        // Never heard of: no line, unless installed
        check(&mut links, &runtime, list::now());
        assert!(rows(&links, &home).is_empty());
        // A hello from 1.1
        let link = links.entry(ZEN.to_owned()).or_default();
        hello(
            link,
            &json!({ "type": "hello", "version": 1, "private": true }),
        );
        assert!(!link.private, "1.1 never sees private windows");
        let row = &rows(&links, &home)[0];
        assert_eq!(
            (row["connected"].as_bool(), row["shown"].as_bool()),
            (Some(true), Some(false))
        );
        // Its browser started after that hello, and ran 20 s without one
        let link = links.get_mut(ZEN).unwrap();
        link.seen = list::now() - 60;
        let _running = sandbox(&runtime, "1", ZEN);
        assert!(!check(&mut links, &runtime, list::now()), "not 20 s yet");
        assert!(check(&mut links, &runtime, list::now() + 21));
        assert_eq!(rows(&links, &home)[0]["connected"], false);
        // Any hello brings it back
        hello(
            links.get_mut(ZEN).unwrap(),
            &json!({ "version": 2, "private": true }),
        );
        assert_eq!(rows(&links, &home)[0]["private"], true);
        assert!(!check(&mut links, &runtime, list::now() + 21));
        // 1.2's connection closed without its goodbye while the browser runs
        let link = links.get_mut(ZEN).unwrap();
        closed(link, false);
        link.dropped = Some(Instant::now() - DROPPED);
        assert!(pending(&links));
        assert!(check(&mut links, &runtime, list::now()));
        assert!(!pending(&links));
        // A goodbye, or 1.1 resting after 30 quiet seconds: nothing dropped
        let link = links.get_mut(ZEN).unwrap();
        hello(link, &json!({ "version": 2 }));
        closed(link, true);
        assert!(link.dropped.is_none());
        link.version = 1;
        closed(link, false);
        assert!(link.dropped.is_none());
        std::fs::remove_dir_all(&runtime).unwrap();
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn the_journal_keeps_the_rows() {
        let mut links = HashMap::new();
        links.insert(
            ZEN.to_owned(),
            Link {
                seen: 5,
                lost: true,
                ..Link::default()
            },
        );
        links.insert(
            "org.mozilla.firefox".to_owned(),
            Link {
                seen: 7,
                private: true,
                ..Link::default()
            },
        );
        let mut journal = Map::new();
        links_into(&links, &mut journal);
        let back = links_from(&Value::Object(journal));
        assert!(back[ZEN].lost && !back[ZEN].private && back[ZEN].seen == 5);
        assert!(back["org.mozilla.firefox"].private && !back["org.mozilla.firefox"].lost);
        // Today's journal: the browsers and their last hello alone; a
        // browser no longer listed is left out
        let older = json!({ "browsers": { "org.mozilla.firefox": 9, "com.example.Gone": 3 } });
        let back = links_from(&older);
        assert_eq!(back.len(), 1);
        assert_eq!(back["org.mozilla.firefox"].seen, 9);
        assert!(!back["org.mozilla.firefox"].lost);
    }
}
