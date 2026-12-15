// Says why an app closed when the computer ran out of memory. systemd-oomd,
// or the kernel, stops the whole app, and its unit in the session's systemd
// ends with the result "oom-kill": the apps COSMIC starts have a unit each
// (app-<id>@<random>.service), and so do Flatpaks
// (app-flatpak-<id>-<instance>.scope). GNOME and KDE watch the same thing.
// Apps closed within a minute of each other share one notification, whose
// button opens the app again when there is only one. From the third time
// in a week, it says what to do about it.

use super::{Notice, Notices, header, signals};
use crate::i18n::{fill, tr, tr_n};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use sterenn_apps::parental_apps;
use tokio::time::Instant;
use zbus::message::Type;
use zbus::{Connection, MatchRule, Message, MessageStream, OwnedVariant, Variant};

pub const TEXTS: &[&str] = &[
    "{} was closed",
    "{} and {} were closed",
    "{} app was closed",
    "{} apps were closed",
    "An app was closed",
    "The computer ran out of memory. Close the apps you don’t need, then open it again.",
    "The computer ran out of memory. Close the apps you don’t need before you open them again.",
    "This happened {} time in 7 days. Open fewer apps at once, or add memory to this computer.",
    "This happened {} times in 7 days. Open fewer apps at once, or add memory to this computer.",
    "Open again",
];

/// Apps closed within this time of each other share one notification...
const TOGETHER: Duration = Duration::from_secs(60);
/// ... which waits this long for the others before it shows
const GATHER: Duration = Duration::from_secs(2);
/// From this many times in a week, the notification says what to do
const OFTEN: usize = 3;
const WEEK: u64 = 7 * 24 * 3600;
/// Who the notification comes from when it is about no single app
const SYSTEM: &str = "Sterenn OS";
const SYSTEM_ICON: &str = "dialog-warning";
/// What opens an app again: its launcher, as COSMIC would open it
const GIO: &str = "/usr/bin/gio";

const SYSTEMD: &str = "org.freedesktop.systemd1";
const UNITS: &str = "/org/freedesktop/systemd1/unit/";

/// The changes of the session's units. systemd only sends them while
/// someone subscribed, as this connection does for as long as it lasts.
pub async fn subscribe(session: &Connection) -> zbus::Result<MessageStream> {
    let stream = signals(
        session,
        MatchRule::builder()
            .msg_type(Type::Signal)
            .sender(SYSTEMD)
            .interface("org.freedesktop.DBus.Properties")
            .member("PropertiesChanged")
            .path_namespace(UNITS.trim_end_matches('/')),
    )
    .await?;
    session
        .call_method(
            Some(SYSTEMD),
            "/org/freedesktop/systemd1",
            Some("org.freedesktop.systemd1.Manager"),
            "Subscribe",
            &(),
        )
        .await?;
    Ok(stream)
}

/// An app with a launcher: what the notification shows, and what opens it
/// again
#[derive(Clone, Debug, PartialEq)]
pub struct App {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub file: PathBuf,
}

/// An app closed: its launcher, or None when no launcher is known
type Closed = Option<App>;

/// What happened lately: the apps closed together and their notification
struct Event {
    apps: Vec<Closed>,
    /// When the last one closed
    last: Instant,
    /// When the notification shows, or shows again with one more app
    due: Option<Instant>,
    /// Its notification, once shown (0 before)
    id: u32,
    /// How many times this happened in a week, this one included (0 until
    /// counted)
    times: usize,
}

#[derive(Default)]
pub struct Memory {
    /// The units already told about: each one once
    told: HashSet<String>,
    event: Option<Event>,
    /// The app each notification's button opens again (the last few)
    buttons: Vec<(u32, App)>,
}

impl Memory {
    /// A unit changed: an app closed for want of memory is told about
    pub fn message(&mut self, message: &Message) {
        let (path, _, _) = header(message);
        let Some(unit) = unit_of_path(&path) else {
            return;
        };
        let Ok((interface, changed, _)) =
            message
                .body()
                .deserialize::<(String, HashMap<String, OwnedVariant>, Vec<String>)>()
        else {
            return;
        };
        if !matches!(
            interface.as_str(),
            "org.freedesktop.systemd1.Service" | "org.freedesktop.systemd1.Scope"
        ) {
            return;
        }
        let Some(Variant::Str(result)) = changed.get("Result").map(|value| &**value) else {
            return;
        };
        if result.as_str() != "oom-kill" {
            // (started again: a next time is told again)
            self.told.remove(&unit);
            return;
        }
        if self.told.len() > 1000 {
            self.told.clear();
        }
        if !self.told.insert(unit.clone()) {
            return;
        }
        let Some(id) = app_of_unit(&unit) else {
            return;
        };
        match find(&id, &launcher_dirs()) {
            Found::Shown(app) => self.closed(Some(app), Instant::now()),
            Found::Unknown => self.closed(None, Instant::now()),
            // (a program in the background, which nobody opened)
            Found::Hidden => {}
        }
    }

    fn closed(&mut self, app: Closed, now: Instant) {
        match &mut self.event {
            Some(event) if now.duration_since(event.last) < TOGETHER => {
                if app.is_none() || !event.apps.contains(&app) {
                    event.apps.push(app);
                }
                event.last = now;
                event.due = Some(now + GATHER);
            }
            _ => {
                self.event = Some(Event {
                    apps: vec![app],
                    last: now,
                    due: Some(now + GATHER),
                    id: 0,
                    times: 0,
                });
            }
        }
    }

    pub fn deadline(&self) -> Option<Instant> {
        self.event.as_ref().and_then(|event| event.due)
    }

    /// Shows the notification once its time came
    pub async fn due(&mut self, notices: &Notices) {
        let Some(event) = &mut self.event else {
            return;
        };
        if event.due.is_none_or(|due| due > Instant::now()) {
            return;
        }
        event.due = None;
        if event.times == 0 {
            event.times = count(&state_file(), SystemTime::now());
        }
        let (title, body) = texts(&event.apps, event.times);
        let single = match event.apps.as_slice() {
            [Some(app)] => Some(app.clone()),
            _ => None,
        };
        let id = notices
            .show(&Notice {
                app: single.as_ref().map_or(SYSTEM, |app| &app.name),
                icon: single.as_ref().map_or(SYSTEM_ICON, |app| &app.icon),
                title: &title,
                body: &body,
                button: single.as_ref().map(|_| tr("Open again")),
                replaces: event.id,
                desktop_entry: single.as_ref().map(|app| app.id.as_str()),
            })
            .await;
        event.id = id;
        if let Some(app) = single
            && id != 0
        {
            self.buttons.retain(|(shown, _)| *shown != id);
            self.buttons.push((id, app));
            if self.buttons.len() > 10 {
                self.buttons.remove(0);
            }
        }
    }

    /// A notification's button was pressed: one of ours opens its app again
    pub async fn action(&mut self, id: u32, action: &str, session: &Connection) {
        if action != "open" {
            return;
        }
        if let Some((_, app)) = self.buttons.iter().find(|(shown, _)| *shown == id)
            && let Err(error) = open_again(app, session).await
        {
            eprintln!("{}: {error}", app.id);
        }
    }
}

/// The title and the text of the notification, for the apps closed and the
/// times it happened in a week
fn texts(apps: &[Closed], times: usize) -> (String, String) {
    let title = match apps {
        [Some(app)] => fill(tr("{} was closed"), &app.name),
        [None] => tr("An app was closed").to_owned(),
        [Some(first), Some(second)] => {
            fill_two(tr("{} and {} were closed"), &first.name, &second.name)
        }
        _ => fill(
            tr_n(
                "{} app was closed",
                "{} apps were closed",
                apps.len() as u64,
            ),
            &apps.len().to_string(),
        ),
    };
    let body = if times >= OFTEN {
        fill(
            tr_n(
                "This happened {} time in 7 days. Open fewer apps at once, or add memory to this computer.",
                "This happened {} times in 7 days. Open fewer apps at once, or add memory to this computer.",
                times as u64,
            ),
            &times.to_string(),
        )
    } else if apps.len() == 1 {
        tr("The computer ran out of memory. Close the apps you don’t need, then open it again.")
            .to_owned()
    } else {
        tr("The computer ran out of memory. Close the apps you don’t need before you open them again.")
            .to_owned()
    };
    (title, body)
}

/// A text with two places, filled in order (a name with "{}" in it stays as
/// it is)
fn fill_two(text: &str, first: &str, second: &str) -> String {
    match text.split_once("{}") {
        Some((before, after)) => format!("{before}{first}{}", after.replacen("{}", second, 1)),
        None => text.to_owned(),
    }
}

/// The file of the times it happened, one a line (seconds since 1970)
fn state_file() -> PathBuf {
    crate::system::xdg("XDG_STATE_HOME", ".local/state")
        .join("sterenn")
        .join("memory-closed")
}

/// Counts one more time: how many times it happened in the last week, this
/// one included (older times are forgotten)
fn count(file: &Path, now: SystemTime) -> usize {
    let now = now
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    let mut times: Vec<u64> = std::fs::read_to_string(file)
        .unwrap_or_default()
        .lines()
        .filter_map(|line| line.trim().parse().ok())
        .filter(|&time: &u64| time <= now && now - time < WEEK)
        .collect();
    times.push(now);
    let text: String = times.iter().map(|time| format!("{time}\n")).collect();
    let written = file
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(file, text));
    if let Err(error) = written {
        eprintln!("{}: {error}", file.display());
    }
    times.len()
}

/// The unit an object of systemd's is, from its path: systemd writes each
/// character but letters and digits as _ and two hex digits
/// (app_2dflatpak_2d...)
fn unit_of_path(path: &str) -> Option<String> {
    let escaped = path.strip_prefix(UNITS)?.as_bytes();
    let mut unit = Vec::with_capacity(escaped.len());
    let mut at = 0;
    while at < escaped.len() {
        if escaped[at] == b'_' {
            let hex = std::str::from_utf8(escaped.get(at + 1..at + 3)?).ok()?;
            unit.push(u8::from_str_radix(hex, 16).ok()?);
            at += 3;
        } else {
            unit.push(escaped[at]);
            at += 1;
        }
    }
    String::from_utf8(unit).ok()
}

/// The launcher id of an app's unit: app-[<launcher>-]<id>-<random>.scope,
/// app-[<launcher>-]<id>[@<random>].service (systemd's rule for desktops,
/// the id's own "-" written \x2d). COSMIC writes them "_" instead.
fn app_of_unit(unit: &str) -> Option<String> {
    let rest = unit.strip_prefix("app-")?;
    let rest = match rest.strip_suffix(".service") {
        Some(rest) => rest.split_once('@').map_or(rest, |(id, _)| id),
        None => rest.strip_suffix(".scope")?.rsplit_once('-')?.0,
    };
    let id = rest.split_once('-').map_or(rest, |(_, id)| id);
    let id = unescape(id);
    (!id.is_empty()).then_some(id)
}

/// A unit name's \xNN written back as its character
fn unescape(text: &str) -> String {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let Some((&first, tail)) = rest.split_first() {
        if first == b'\\'
            && tail.first() == Some(&b'x')
            && let Some(byte) = tail
                .get(1..3)
                .and_then(|hex| std::str::from_utf8(hex).ok())
                .and_then(|hex| u8::from_str_radix(hex, 16).ok())
        {
            bytes.push(byte);
            rest = &tail[3..];
        } else {
            bytes.push(first);
            rest = tail;
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Where launchers are, the person's own first (their apps, their Flatpaks)
fn launcher_dirs() -> Vec<PathBuf> {
    let data = crate::system::xdg("XDG_DATA_HOME", ".local/share");
    let mut dirs = vec![
        data.join("applications"),
        data.join("flatpak/exports/share/applications"),
    ];
    dirs.extend(parental_apps::APP_DIRS.iter().map(PathBuf::from));
    dirs
}

#[derive(Debug, PartialEq)]
enum Found {
    Shown(App),
    /// A launcher that is not in the applications list
    Hidden,
    Unknown,
}

/// The launcher of an id, in the session's language. COSMIC's units write
/// the id's "-" as "_": both are taken as the same.
fn find(id: &str, dirs: &[PathBuf]) -> Found {
    let lang = crate::i18n::locale();
    let same = |name: &str| name.replace('-', "_") == id.replace('-', "_");
    for dir in dirs {
        let exact = dir.join(format!("{id}.desktop"));
        let file = if exact.is_file() {
            Some(exact)
        } else {
            std::fs::read_dir(dir).ok().and_then(|files| {
                files.flatten().map(|file| file.path()).find(|path| {
                    path.file_name()
                        .and_then(|name| name.to_str())
                        .and_then(|name| name.strip_suffix(".desktop"))
                        .is_some_and(same)
                })
            })
        };
        let Some(file) = file else {
            continue;
        };
        let Some(entries) = parental_apps::read_entry(&file) else {
            continue;
        };
        let yes = |key: &str| entries.get(key).is_some_and(|value| value == "true");
        // (Hidden: deleted, a launcher further down counts)
        if yes("Hidden") {
            continue;
        }
        if yes("NoDisplay") {
            return Found::Hidden;
        }
        let Some(name) = parental_apps::entry_value(&entries, "Name", &lang) else {
            continue;
        };
        let launcher = file
            .file_stem()
            .map_or_else(|| id.to_owned(), |stem| stem.to_string_lossy().into_owned());
        return Found::Shown(App {
            id: launcher,
            name,
            icon: entries
                .get("Icon")
                .cloned()
                .unwrap_or_else(|| "application-x-executable".to_owned()),
            file,
        });
    }
    Found::Unknown
}

/// Opens an app again in a unit of its own, named as COSMIC names those it
/// opens: the next time it closes for want of memory is told the same way
async fn open_again(app: &App, session: &Connection) -> zbus::Result<()> {
    let unit = format!("app-{}@{}.service", app.id.replace('-', "_"), random_word());
    let args = [
        "gio".to_owned(),
        "launch".to_owned(),
        app.file.to_string_lossy().into_owned(),
    ];
    let properties: Vec<(&str, Variant<'_>)> = vec![
        ("Description", Variant::from(app.name.as_str())),
        ("ExecStart", Variant::from(vec![(GIO, &args[..], false)])),
        ("Type", Variant::from("exec")),
        ("ExitType", Variant::from("cgroup")),
        ("CollectMode", Variant::from("inactive-or-failed")),
    ];
    let auxiliary: Vec<(&str, Vec<(&str, Variant<'_>)>)> = Vec::new();
    session
        .call_method(
            Some(SYSTEMD),
            "/org/freedesktop/systemd1",
            Some("org.freedesktop.systemd1.Manager"),
            "StartTransientUnit",
            &(unit.as_str(), "fail", properties, auxiliary),
        )
        .await
        .map(|_| ())
}

/// Eight letters and digits that differ from one call to the next
fn random_word() -> String {
    const LETTERS: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    let mut seed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_nanos() as u64)
        ^ (u64::from(std::process::id()) << 32);
    (0..8)
        .map(|_| {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            LETTERS[(seed >> 33) as usize % LETTERS.len()] as char
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn units_of_paths() {
        assert_eq!(
            unit_of_path("/org/freedesktop/systemd1/unit/app_2dflatpak_2dorg_2emozilla_2efirefox_2d4242_2escope")
                .as_deref(),
            Some("app-flatpak-org.mozilla.firefox-4242.scope")
        );
        assert_eq!(
            unit_of_path("/org/freedesktop/systemd1/unit/app_2dfoo_5cx2dbar_40Ab12_2eservice")
                .as_deref(),
            Some("app-foo\\x2dbar@Ab12.service")
        );
        assert_eq!(unit_of_path("/org/freedesktop/systemd1/unit/bad_2"), None);
        assert_eq!(unit_of_path("/org/freedesktop/systemd1"), None);
    }

    #[test]
    fn apps_of_units() {
        let app = |unit| app_of_unit(unit);
        assert_eq!(
            app("app-flatpak-org.mozilla.firefox-4242.scope").as_deref(),
            Some("org.mozilla.firefox")
        );
        assert_eq!(
            app("app-flatpak-com.valvesoftware.Steam-17.scope").as_deref(),
            Some("com.valvesoftware.Steam")
        );
        // COSMIC's: the id's "-" written "_", a random word after @
        assert_eq!(
            app("app-com.system76.CosmicTerm@aB3dE6gH.service").as_deref(),
            Some("com.system76.CosmicTerm")
        );
        assert_eq!(
            app("app-io.github.sterenn_os.Tools@x1y2z3w4.service").as_deref(),
            Some("io.github.sterenn_os.Tools")
        );
        // GNOME's, and an id with an escaped "-"
        assert_eq!(
            app("app-gnome-org.gnome.Nautilus-3110.scope").as_deref(),
            Some("org.gnome.Nautilus")
        );
        assert_eq!(
            app("app-flatpak-io.github.foo\\x2dbar-12.scope").as_deref(),
            Some("io.github.foo-bar")
        );
        assert_eq!(app("session-2.scope"), None);
        assert_eq!(app("sterenn-session-watch.service"), None);
        assert_eq!(app("app-.scope"), None);
    }

    fn launchers() -> (PathBuf, PathBuf) {
        let root = std::env::temp_dir().join(format!("sterenn-watch-{}", std::process::id()));
        let (mine, system) = (root.join("mine"), root.join("system"));
        for dir in [&mine, &system] {
            std::fs::create_dir_all(dir).unwrap();
        }
        let write = |dir: &Path, id: &str, extra: &str| {
            std::fs::write(
                dir.join(format!("{id}.desktop")),
                format!("[Desktop Entry]\nType=Application\nName={id}\nName[fr]={id} fr\nIcon={id}\n{extra}"),
            )
            .unwrap();
        };
        write(&system, "org.mozilla.firefox", "");
        write(&system, "org.example.Dashed-Name", "");
        write(&system, "org.example.Agent", "NoDisplay=true\n");
        write(&system, "org.example.Gone", "");
        write(&mine, "org.example.Gone", "Hidden=true\n");
        (mine, system)
    }

    #[test]
    fn launchers_found() {
        let (mine, system) = launchers();
        let dirs = [mine.clone(), system.clone()];
        let Found::Shown(app) = find("org.mozilla.firefox", &dirs) else {
            panic!("Firefox not found");
        };
        assert_eq!(app.name, "org.mozilla.firefox");
        assert_eq!(app.icon, "org.mozilla.firefox");
        assert_eq!(app.file, system.join("org.mozilla.firefox.desktop"));
        // COSMIC's unit wrote its "-" as "_"
        let Found::Shown(app) = find("org.example.Dashed_Name", &dirs) else {
            panic!("the dashed id not found");
        };
        assert_eq!(app.id, "org.example.Dashed-Name");
        assert_eq!(find("org.example.Agent", &dirs), Found::Hidden);
        // Hidden in the person's folder: the system's launcher counts
        assert!(matches!(find("org.example.Gone", &dirs), Found::Shown(_)));
        assert_eq!(find("org.example.Missing", &dirs), Found::Unknown);
        let _ = std::fs::remove_dir_all(mine.parent().unwrap());
    }

    fn app(name: &str) -> Closed {
        Some(App {
            id: name.to_owned(),
            name: name.to_owned(),
            icon: String::new(),
            file: PathBuf::new(),
        })
    }

    #[test]
    fn texts_said() {
        let (title, body) = texts(&[app("Firefox")], 1);
        assert_eq!(title, "Firefox was closed");
        assert!(body.ends_with("then open it again."));
        assert_eq!(texts(&[None], 1).0, "An app was closed");
        let (title, body) = texts(&[app("Firefox"), app("Steam")], 2);
        assert_eq!(title, "Firefox and Steam were closed");
        assert!(body.ends_with("before you open them again."));
        assert_eq!(
            texts(&[app("Firefox"), None, app("Steam")], 1).0,
            "3 apps were closed"
        );
        assert_eq!(texts(&[app("Firefox"), None], 1).0, "2 apps were closed");
        let (_, body) = texts(&[app("Firefox")], 4);
        assert!(body.starts_with("This happened 4 times in 7 days."));
        assert_eq!(
            fill_two("{} and {} were closed", "A {}", "B"),
            "A {} and B were closed"
        );
    }

    #[test]
    fn closed_together() {
        let mut memory = Memory::default();
        let start = Instant::now();
        memory.closed(app("Firefox"), start);
        memory.closed(app("Firefox"), start + Duration::from_secs(1));
        memory.closed(None, start + Duration::from_secs(2));
        let event = memory.event.as_ref().unwrap();
        assert_eq!(event.apps.len(), 2);
        assert_eq!(
            memory.deadline(),
            Some(start + Duration::from_secs(2) + GATHER)
        );
        // A minute later: another time
        memory.closed(app("Steam"), start + Duration::from_secs(70));
        assert_eq!(memory.event.as_ref().unwrap().apps, vec![app("Steam")]);
    }

    #[test]
    fn counted_in_a_week() {
        let file = std::env::temp_dir()
            .join(format!("sterenn-memory-{}", std::process::id()))
            .join("memory-closed");
        let day = Duration::from_secs(24 * 3600);
        let start = UNIX_EPOCH + Duration::from_secs(1_800_000_000);
        assert_eq!(count(&file, start), 1);
        assert_eq!(count(&file, start + day), 2);
        assert_eq!(count(&file, start + 6 * day), 3);
        // A week after the first: it is forgotten
        assert_eq!(count(&file, start + 7 * day), 3);
        let _ = std::fs::remove_dir_all(file.parent().unwrap());
    }

    #[test]
    fn random_words() {
        let word = random_word();
        assert_eq!(word.len(), 8);
        assert!(word.chars().all(|c| c.is_ascii_alphanumeric()));
    }
}
