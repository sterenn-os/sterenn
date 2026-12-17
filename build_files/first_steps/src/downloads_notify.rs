// What the engine tells, and how it keeps the computer awake. Three
// notifications at most: a file arrived (or several at once, then one for
// all), a download needs the person (an expired link, a full disk). One per
// download, replaced in place. What the engine settles by itself stays
// silent.

use crate::downloads_state::Event;
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::process::{Child, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use sterenn_core::downloads_list::{self as list, Item, State};
use sterenn_core::host;
use sterenn_core::i18n::{fill, tr};
use sterenn_core::units;

/// The window, opened by "Show"
const WINDOW: &str = "/usr/libexec/sterenn-downloads";
const ICON: &str = "sterenn-downloads";

/// The notification shown for each download, to replace it in place
type Shown = Arc<Mutex<HashMap<u64, u32>>>;

/// Sends the engine's events as notifications, until the engine ends
pub fn tell(events: Receiver<Event>) {
    let shown: Shown = Arc::default();
    let mut later = Vec::new();
    loop {
        let event = match later.pop() {
            Some(event) => event,
            None => match events.recv() {
                Ok(event) => event,
                Err(_) => return,
            },
        };
        match event {
            Event::Arrived(item) => {
                // Files arriving together: one notification for all
                let mut arrived = vec![item];
                let until = Instant::now() + Duration::from_secs(3);
                loop {
                    match events.recv_timeout(until.saturating_duration_since(Instant::now())) {
                        Ok(Event::Arrived(item)) => arrived.push(item),
                        Ok(other) => later.push(other),
                        Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => break,
                    }
                }
                tell_arrived(&shown, &arrived);
            }
            Event::NeedsYou(item) => tell_needs_you(&shown, &item),
        }
    }
}

fn tell_arrived(shown: &Shown, arrived: &[Item]) {
    if let [item] = arrived {
        let path = item.path();
        let mut actions = Vec::new();
        if !list::is_program(&item.name) {
            actions.push(("open", tr("notification|Open")));
        }
        actions.push(("folder", tr("notification|Show in folder")));
        notify(
            shown,
            Some(item.id),
            &item.name,
            tr("Arrived in your Downloads folder."),
            &actions,
            move |action| match action {
                "open" => list::open_file(&path),
                "folder" => list::show_in_folder(&path),
                _ => {}
            },
        );
        return;
    }
    let mut names: Vec<&str> = arrived
        .iter()
        .take(3)
        .map(|item| item.name.as_str())
        .collect();
    if arrived.len() > 3 {
        names.push("…");
    }
    notify(
        shown,
        None,
        tr("Your files arrived"),
        &names.join(", "),
        &[("show", tr("notification|Show"))],
        |action| {
            if action == "show" {
                open_window();
            }
        },
    );
}

fn tell_needs_you(shown: &Shown, item: &Item) {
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
        Some(item.id),
        &item.name,
        &body,
        &[("show", tr("notification|Show"))],
        |action| {
            if action == "show" {
                open_window();
            }
        },
    );
}

/// One notification, replacing the download's earlier one; `then` gets
/// the button pressed, if any
fn notify(
    shown: &Shown,
    id: Option<u64>,
    title: &str,
    body: &str,
    actions: &[(&str, &str)],
    then: impl FnOnce(&str) + Send + 'static,
) {
    let mut command = host::program("notify-send");
    command.args(["--app-name", tr("Downloads"), "--icon", ICON, "--print-id"]);
    let replace = id.and_then(|id| {
        shown
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&id)
            .copied()
    });
    if let Some(replace) = replace {
        command.args(["--replace-id", &replace.to_string()]);
    }
    for (key, label) in actions {
        command.args(["--action", &format!("{key}={label}")]);
    }
    command.args(["--wait", "--", title, body]);
    let child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let mut child = match child {
        Ok(child) => child,
        Err(error) => {
            eprintln!("notify-send: {error}");
            return;
        }
    };
    let shown = shown.clone();
    // Waits for a button aside: the next notifications do not wait for it
    std::thread::spawn(move || {
        let Some(stdout) = child.stdout.take() else {
            return;
        };
        let mut lines = BufReader::new(stdout).lines().map_while(Result::ok);
        if let (Some(first), Some(id)) = (lines.next(), id)
            && let Ok(number) = first.trim().parse::<u32>()
        {
            shown
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(id, number);
        }
        let action = lines.next().unwrap_or_default();
        let _ = child.wait();
        then(action.trim());
    });
}

/// The window, as a unit of its own so that it stays once the engine ends
/// (one already open comes to the front instead)
pub(crate) fn open_window() {
    // The browser's gate speaks on its standard output: nothing else there
    let started = host::program("systemd-run")
        .args(["--user", "--quiet", "--collect", "--", WINDOW])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .status();
    if started.is_ok_and(|status| status.success()) {
        return;
    }
    match host::program(WINDOW)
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
    use std::path::Path;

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
        let mut item = Item::new(id, "https://example.org/x", Path::new("/nowhere"), 0);
        item.name = name.into();
        item.state = state;
        item
    }

    const NOTIFY: &str = "notify-send --app-name Downloads --icon sterenn-downloads --print-id";

    #[test]
    fn tells_what_arrived_and_what_needs_the_person() {
        let host = host::Host::new("engine-notify");
        host.program("notify-send", "echo 5");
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
        // (each notify-send starts on its own: in any order)
        let mut calls = calls_soon(&host, 4);
        calls.sort();
        let mut told = [
            format!("{NOTIFY} --action show=Show --wait -- Your files arrived a.pdf, b.pdf"),
            format!(
                "{NOTIFY} --action show=Show --wait -- film.mkv \
                     Not enough room on this computer: {} missing.",
                units::size(4_000_000_000)
            ),
            format!(
                "{NOTIFY} --action show=Show --wait -- d.iso The link expired. Start the \
                     download again from its site: what arrived is kept."
            ),
            format!(
                "{NOTIFY} --action open=Open --action folder=Show in folder --wait -- e.pdf \
                     Arrived in your Downloads folder."
            ),
        ];
        told.sort();
        assert_eq!(calls, told);
        // Never a program: only its folder
        let shown = Shown::default();
        tell_arrived(&shown, &[item(7, "setup.exe", State::Done)]);
        let many: Vec<Item> = (0..5)
            .map(|n| item(n, &format!("{n}.pdf"), State::Done))
            .collect();
        tell_arrived(&shown, &many);
        let calls = calls_soon(&host, 6);
        assert!(calls[4..].iter().any(|call| call.ends_with(
            "--action folder=Show in folder --wait -- setup.exe Arrived in your Downloads folder."
        )));
        assert!(
            calls[4..]
                .iter()
                .any(|call| call.ends_with("-- Your files arrived 0.pdf, 1.pdf, 2.pdf, …"))
        );
        // The next one of a download replaces its own
        while !shown.lock().unwrap().contains_key(&7) {
            std::thread::sleep(Duration::from_millis(10));
        }
        tell_needs_you(&shown, &item(7, "setup.exe", State::Expired));
        assert!(calls_soon(&host, 7)[6].contains("--replace-id 5"));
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
