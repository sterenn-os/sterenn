// What the engine tells, and how it keeps the computer awake. Four
// notifications at most: a browser's file is taken, it arrived, a download
// needs the person (an expired link, a full disk), and the person picks
// which of the first two they want. Never a burst: files taken one after
// another, or arriving together, share one notification, replaced in
// place, and a file's arrival replaces its start. What the engine settles
// by itself stays silent.

use crate::downloads_state::Event;
use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, BufReader};
use std::process::{Child, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use sterenn_core::downloads_list::{self as list, Item, Settings, State};
use sterenn_core::downloads_place as place;
use sterenn_core::host;
use sterenn_core::i18n::{fill, tr, tr_n};
use sterenn_core::notice;
use sterenn_core::units;

/// The window, opened by "Show"
const WINDOW: &str = "/usr/libexec/sterenn-downloads";
const ICON: &str = "sterenn-downloads";
/// Files taken this close to one another share their notification
const TOGETHER: Duration = Duration::from_secs(10);

/// A notification on screen: its number, once it is printed, and the
/// program that waits for its button (notice.rs, stopped once another
/// notification takes its place)
struct Showing {
    number: Option<u32>,
    waiter: Arc<Mutex<Child>>,
}

/// The notification shown for each download, to replace it in place
type Shown = Arc<Mutex<HashMap<u64, Showing>>>;

/// Whether the person wants this event told (what needs them, always)
pub fn wanted(settings: &Settings, event: &Event) -> bool {
    match event {
        Event::NeedsYou(_) => true,
        Event::Arrived(_) => settings.tell_arrival,
        Event::Started(_) => settings.tell_start,
    }
}

/// The files taken one after another, told in one notification: the
/// download whose notification it is, their names and the last one's time
struct Taken {
    slot: u64,
    names: Vec<String>,
    at: Instant,
}

/// Sends the engine's events as notifications, until the engine ends
pub fn tell(events: Receiver<Event>) {
    let shown: Shown = Arc::default();
    // Each download's notification: its own, or the one it shares
    let mut slots: HashMap<u64, u64> = HashMap::new();
    let mut taken: Option<Taken> = None;
    let mut later = VecDeque::new();
    loop {
        let event = match later.pop_front() {
            Some(event) => event,
            None => match events.recv() {
                Ok(event) => event,
                Err(_) => return,
            },
        };
        match event {
            Event::Started(item) => tell_started(&shown, &mut slots, &mut taken, &item),
            Event::Arrived(item) => {
                // Files arriving together: one notification for all
                let mut arrived = vec![item];
                let until = Instant::now() + Duration::from_secs(3);
                loop {
                    match events.recv_timeout(until.saturating_duration_since(Instant::now())) {
                        Ok(Event::Arrived(item)) => arrived.push(item),
                        Ok(other) => later.push_back(other),
                        Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => break,
                    }
                }
                // In place of their start, when it was told
                let mut slot = None;
                for item in &arrived {
                    slot = slot.or(slots.get(&item.id).copied());
                    slots.remove(&item.id);
                }
                tell_arrived(&shown, slot, &arrived);
            }
            Event::NeedsYou(item) => {
                let slot = slots.get(&item.id).copied().unwrap_or(item.id);
                tell_needs_you(&shown, slot, &item);
            }
        }
    }
}

/// "Downloads takes care of it": one file, or the files taken with the
/// ones before it, in their notification
fn tell_started(
    shown: &Shown,
    slots: &mut HashMap<u64, u64>,
    taken: &mut Option<Taken>,
    item: &Item,
) {
    let now = Instant::now();
    match taken {
        Some(together) if now.duration_since(together.at) < TOGETHER => {
            together.names.push(item.name.clone());
            together.at = now;
            slots.insert(item.id, together.slot);
            let count = together.names.len() as u64;
            notify(
                shown,
                Some(together.slot),
                &fill(
                    tr_n(
                        "Downloads is taking care of {} file",
                        "Downloads is taking care of {} files",
                        count,
                    ),
                    &count.to_string(),
                ),
                &names(&together.names),
                &[("show", tr("notification|Show"))],
                show,
            );
        }
        _ => {
            *taken = Some(Taken {
                slot: item.id,
                names: vec![item.name.clone()],
                at: now,
            });
            slots.insert(item.id, item.id);
            notify(
                shown,
                Some(item.id),
                &item.name,
                tr("Downloads takes care of it, even if you close the browser."),
                &[("show", tr("notification|Show"))],
                show,
            );
        }
    }
}

/// The first names, then "…" for the others
fn names<S: AsRef<str>>(all: &[S]) -> String {
    let mut names: Vec<&str> = all.iter().take(3).map(AsRef::as_ref).collect();
    if all.len() > 3 {
        names.push("…");
    }
    names.join(", ")
}

/// "Show": the window
fn show(action: &str) {
    if action == "show" {
        open_window();
    }
}

fn tell_arrived(shown: &Shown, slot: Option<u64>, arrived: &[Item]) {
    if let [item] = arrived {
        let path = item.path();
        let mut actions = Vec::new();
        if !list::is_program(&item.name) {
            actions.push(("open", tr("notification|Open")));
        }
        actions.push(("folder", tr("notification|Show in folder")));
        let body = if item.folder == list::downloads_folder() {
            tr("Arrived in your Downloads folder.").to_owned()
        } else {
            fill(
                tr("Arrived in {}."),
                &place::name(&item.folder, tr("Personal folder")),
            )
        };
        notify(
            shown,
            Some(slot.unwrap_or(item.id)),
            &item.name,
            &body,
            &actions,
            move |action| match action {
                "open" => list::open_file(&path),
                "folder" => list::show_in_folder(&path),
                _ => {}
            },
        );
        return;
    }
    let all: Vec<&str> = arrived.iter().map(|item| item.name.as_str()).collect();
    notify(
        shown,
        slot,
        tr("Your files arrived"),
        &names(&all),
        &[("show", tr("notification|Show"))],
        show,
    );
}

fn tell_needs_you(shown: &Shown, slot: u64, item: &Item) {
    let body = match item.state {
        State::Expired => {
            tr("The link expired. Start the download again from its site: what arrived is kept.")
                .to_owned()
        }
        State::Full => {
            let left = item.size.unwrap_or(0).saturating_sub(item.got);
            let missing = crate::downloads_files::missing(&item.folder, left).unwrap_or(left);
            fill(
                tr("Not enough room on this computer: {} missing."),
                &units::size(missing),
            )
        }
        _ => return,
    };
    notify(
        shown,
        Some(slot),
        &item.name,
        &body,
        &[("show", tr("notification|Show"))],
        show,
    );
}

/// One notification, replacing the download's earlier one (whose button
/// no longer counts). `then` gets the button pressed, if any
fn notify(
    shown: &Shown,
    id: Option<u64>,
    title: &str,
    body: &str,
    actions: &[(&str, &str)],
    then: impl FnOnce(&str) + Send + 'static,
) {
    let mut command = host::program(notice::PROGRAM);
    command.args(["--app-name", tr("Downloads"), "--icon", ICON, "--print-id"]);
    let replace = id.and_then(|id| replacing(shown, id));
    if let Some(replace) = replace {
        command.args(["--replace-id", &replace.to_string()]);
    }
    for (key, label) in actions {
        command.args(["--action", &format!("{key}={label}")]);
    }
    command
        .arg("--wait")
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = match notice::start(&mut command, title, body) {
        Ok(child) => child,
        Err(error) => {
            eprintln!("{}: {error}", notice::PROGRAM);
            return;
        }
    };
    let Some(stdout) = child.stdout.take() else {
        return;
    };
    let waiter = Arc::new(Mutex::new(child));
    if let Some(id) = id {
        let showing = Showing {
            number: None,
            waiter: waiter.clone(),
        };
        lock(shown).insert(id, showing);
    }
    let shown = shown.clone();
    // Waits for a button aside: the next notifications do not wait for it
    std::thread::spawn(move || {
        let mut lines = BufReader::new(stdout).lines().map_while(Result::ok);
        let number = lines.next().and_then(|first| first.trim().parse().ok());
        if let Some(id) = id {
            let mut shown = lock(&shown);
            let ours = shown
                .get(&id)
                .is_some_and(|showing| Arc::ptr_eq(&showing.waiter, &waiter));
            match (number, ours) {
                (Some(number), true) => {
                    if let Some(showing) = shown.get_mut(&id) {
                        showing.number = Some(number);
                    }
                }
                (None, true) => {
                    shown.remove(&id);
                }
                _ => {}
            }
        }
        let action = lines.next().unwrap_or_default();
        let _ = waiter.lock().unwrap_or_else(PoisonError::into_inner).wait();
        then(action.trim());
    });
}

fn lock(shown: &Shown) -> std::sync::MutexGuard<'_, HashMap<u64, Showing>> {
    shown.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The number of the notification to replace, once it is printed
/// (files handed over together come a few milliseconds apart), and its
/// waiter stopped: its button no longer counts
fn replacing(shown: &Shown, id: u64) -> Option<u32> {
    for _ in 0..100 {
        {
            let shown = lock(shown);
            let showing = shown.get(&id)?;
            if let Some(number) = showing.number {
                // (busy: its program has already ended)
                if let Ok(mut waiter) = showing.waiter.try_lock() {
                    let _ = waiter.kill();
                }
                return Some(number);
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    None
}

/// The window, as a unit of its own so that it stays once the engine ends
/// (one already open comes to the front instead)
pub(crate) fn open_window() {
    open_window_with_links(&[]);
}

/// The window with a link in Add links: "Always ask where to save files"
pub(crate) fn open_window_with(link: &str) {
    open_window_with_links(&[link]);
}

fn open_window_with_links(links: &[&str]) {
    // The browser's gate speaks on its standard output: nothing else there
    let started = host::program("systemd-run")
        .args(["--user", "--quiet", "--collect", "--", WINDOW])
        .args(links)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .status();
    if started.is_ok_and(|status| status.success()) {
        return;
    }
    match host::program(WINDOW)
        .args(links)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .spawn()
    {
        Ok(mut child) => {
            std::thread::spawn(move || child.wait());
        }
        Err(error) => eprintln!("{WINDOW}: {error}"),
    }
}

/// "Keep the computer awake": an idle inhibitor of the session while a
/// file arrives. It holds a pipe from the engine: if the engine ends
/// without letting go, the pipe closes and the inhibitor goes with it.
#[derive(Default)]
pub struct Awake {
    child: Option<Child>,
}

impl Awake {
    pub fn want(&mut self, awake: bool) {
        if awake == self.child.is_some() {
            return;
        }
        if let Some(mut child) = self.child.take() {
            drop(child.stdin.take());
            let _ = child.kill();
            let _ = child.wait();
            return;
        }
        let child = host::program("systemd-inhibit")
            .args([
                "--what=idle",
                &format!("--who={}", tr("Downloads")),
                &format!("--why={}", tr("A file is arriving")),
                "--mode=block",
                "cat",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        match child {
            Ok(child) => self.child = Some(child),
            Err(error) => eprintln!("systemd-inhibit: {error}"),
        }
    }
}

impl Drop for Awake {
    fn drop(&mut self) {
        self.want(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The host's calls once `count` have come
    fn calls_soon(host: &host::Host, count: usize) -> Vec<String> {
        for _ in 0..500 {
            if host.calls().len() >= count {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        host.calls()
    }

    fn item(id: u64, name: &str, state: State) -> Item {
        let mut item = Item::new(id, "https://example.org/x", &list::downloads_folder(), 0);
        item.name = name.into();
        item.state = state;
        item
    }

    const NOTIFY: &str = "--app-name Downloads --icon sterenn-downloads --print-id";

    /// Notes the words it is given beside its options, in one line
    const SHOWN: &str = r#"printf '%s | %s\n' "$*" "$(tr '\n' ' ')" >> "$ROOT/shown"; echo 5"#;

    /// The notifications shown, with their words, once there are as many
    fn shown_soon(host: &host::Host, count: usize) -> Vec<String> {
        let shown = || -> Vec<String> {
            std::fs::read_to_string(host.path("/shown"))
                .unwrap_or_default()
                .lines()
                .map(str::to_owned)
                .collect()
        };
        host::wait_for("the notifications", || shown().len() >= count);
        shown()
    }

    #[test]
    fn tells_what_arrived_and_what_needs_the_person() {
        let host = host::Host::new("engine-notify");
        host.program("sterenn-notify", SHOWN);
        let (send, events) = std::sync::mpsc::channel();
        // Files arriving together: one notification for all, then what
        // came meanwhile
        send.send(Event::Arrived(item(1, "a.pdf", State::Done)))
            .unwrap();
        let mut full = item(3, "film.mkv", State::Full);
        full.size = Some(5_000_000_000);
        full.got = 1_000_000_000;
        send.send(Event::NeedsYou(full)).unwrap();
        send.send(Event::Arrived(item(2, "b.pdf", State::Done)))
            .unwrap();
        send.send(Event::NeedsYou(item(4, "c.iso", State::Running)))
            .unwrap();
        drop(send);
        tell(events);
        // One alone: open it, or show it in its folder
        let (send, events) = std::sync::mpsc::channel();
        send.send(Event::NeedsYou(item(5, "d.iso", State::Expired)))
            .unwrap();
        send.send(Event::Arrived(item(6, "e.pdf", State::Done)))
            .unwrap();
        drop(send);
        tell(events);
        // (each program starts on its own: in any order)
        let mut calls = shown_soon(&host, 4);
        calls.sort();
        let mut told = [
            format!("{NOTIFY} --action show=Show --wait | Your files arrived a.pdf, b.pdf"),
            format!(
                "{NOTIFY} --action show=Show --wait | film.mkv \
                     Not enough room on this computer: {} missing.",
                units::size(4_000_000_000)
            ),
            format!(
                "{NOTIFY} --action show=Show --wait | d.iso The link expired. Start the \
                     download again from its site: what arrived is kept."
            ),
            format!(
                "{NOTIFY} --action open=Open --action folder=Show in folder --wait | e.pdf \
                     Arrived in your Downloads folder."
            ),
        ];
        told.sort();
        assert_eq!(calls, told);
        // Never a program: only its folder
        let shown = Shown::default();
        tell_arrived(&shown, None, &[item(7, "setup.exe", State::Done)]);
        let many: Vec<Item> = (0..5)
            .map(|n| item(n, &format!("{n}.pdf"), State::Done))
            .collect();
        tell_arrived(&shown, None, &many);
        let calls = shown_soon(&host, 6);
        assert!(calls[4..].iter().any(|call| call.ends_with(
            "--action folder=Show in folder --wait | setup.exe Arrived in your Downloads folder."
        )));
        assert!(
            calls[4..]
                .iter()
                .any(|call| call.ends_with("| Your files arrived 0.pdf, 1.pdf, 2.pdf, …"))
        );
        // The next one of a download replaces its own
        tell_needs_you(&shown, 7, &item(7, "setup.exe", State::Expired));
        assert!(shown_soon(&host, 7)[6].contains("--replace-id 5"));
    }

    #[test]
    fn tells_files_taken_without_a_burst() {
        let host = host::Host::new("engine-taken");
        host.program("sterenn-notify", SHOWN);
        let shown = Shown::default();
        let mut slots = HashMap::new();
        let mut taken = None;
        // One file: its name, and that it no longer needs the browser
        let a = item(1, "a.iso", State::Running);
        tell_started(&shown, &mut slots, &mut taken, &a);
        assert_eq!(
            shown_soon(&host, 1)[0],
            format!(
                "{NOTIFY} --action show=Show --wait | a.iso \
                     Downloads takes care of it, even if you close the browser."
            )
        );
        // The next ones, soon after: the same notification, for them all
        for (id, name) in [(2, "b.iso"), (3, "c.iso"), (4, "d.iso")] {
            tell_started(
                &shown,
                &mut slots,
                &mut taken,
                &item(id, name, State::Running),
            );
        }
        let calls = shown_soon(&host, 4);
        assert_eq!(
            calls[1],
            format!(
                "{NOTIFY} --replace-id 5 --action show=Show --wait | \
                     Downloads is taking care of 2 files a.iso, b.iso"
            )
        );
        assert!(calls[3].ends_with("| Downloads is taking care of 4 files a.iso, b.iso, c.iso, …"));
        assert_eq!(slots[&4], 1);
        // Much later: one of its own
        taken.as_mut().unwrap().at = Instant::now().checked_sub(TOGETHER).unwrap();
        tell_started(
            &shown,
            &mut slots,
            &mut taken,
            &item(5, "e.iso", State::Running),
        );
        assert!(shown_soon(&host, 5)[4].ends_with(
            "--print-id --action show=Show --wait | e.iso \
                 Downloads takes care of it, even if you close the browser."
        ));
        // Its arrival takes the place of its start
        let (send, events) = std::sync::mpsc::channel();
        send.send(Event::Started(item(6, "f.iso", State::Running)))
            .unwrap();
        send.send(Event::Arrived(item(6, "f.iso", State::Done)))
            .unwrap();
        drop(send);
        tell(events);
        assert_eq!(
            shown_soon(&host, 7)[6],
            format!(
                "{NOTIFY} --replace-id 5 --action open=Open --action folder=Show in folder \
                     --wait | f.iso Arrived in your Downloads folder."
            )
        );
    }

    #[test]
    fn tells_what_the_person_picked() {
        let started = Event::Started(item(1, "a.iso", State::Running));
        let arrived = Event::Arrived(item(1, "a.iso", State::Done));
        let expired = Event::NeedsYou(item(1, "a.iso", State::Expired));
        let told = |tell_start, tell_arrival| {
            let settings = Settings {
                tell_start,
                tell_arrival,
                ..Settings::default()
            };
            [&started, &arrived, &expired]
                .map(|event| wanted(&settings, event))
                .to_vec()
        };
        assert_eq!(told(true, true), [true, true, true]);
        assert_eq!(told(true, false), [true, false, true]);
        assert_eq!(told(false, true), [false, true, true]);
        assert_eq!(told(false, false), [false, false, true]);
    }

    #[test]
    fn opens_the_window_and_keeps_the_computer_awake() {
        let host = host::Host::new("engine-window");
        host.program("systemd-run", "");
        open_window();
        assert_eq!(
            host.calls(),
            ["systemd-run --user --quiet --collect -- /usr/libexec/sterenn-downloads"]
        );
        // Without systemd-run: the window itself
        host.program("systemd-run", "exit 1");
        host.program("sterenn-downloads", "");
        open_window();
        assert_eq!(calls_soon(&host, 3)[2], "sterenn-downloads ");
        host.program("systemd-inhibit", "cat");
        let mut awake = Awake::default();
        awake.want(true);
        awake.want(true);
        assert_eq!(
            calls_soon(&host, 4)[3],
            "systemd-inhibit --what=idle --who=Downloads --why=A file is arriving --mode=block cat"
        );
        assert!(awake.child.is_some());
        awake.want(false);
        assert!(awake.child.is_none());
        awake.want(true);
        assert_eq!(calls_soon(&host, 5).len(), 5);
        drop(awake);
    }
}
