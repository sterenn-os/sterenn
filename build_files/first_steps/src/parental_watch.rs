// Parental controls' service: the applications validated by a parent.
// Stops what the children with that option may not run (parental_apps.rs)
// as it starts (the kernel's exec events, exec_events.rs) and every 2 s,
// and tells the child why.

use super::*;

/// Applications validated by a parent: stops what the children with that
/// option may not run (see parental_apps.rs), as it starts (the kernel's
/// exec events, exec_events.rs) and every 2 s
pub(super) fn watch_apps() {
    const EVERY: Duration = Duration::from_secs(2);
    /// The installed applications are read again after this (new ones)
    const APPS_AGAIN: Duration = Duration::from_secs(60);
    // (the system language was set by run(), before this thread started)
    let lang = std::env::var("LANG").unwrap_or_default();
    let (events, started) = std::sync::mpsc::channel();
    std::thread::spawn(move || exec_events::forward(events));
    let mut started = Some(started);
    let mut apps: Option<(Instant, Vec<parental_apps::App>)> = None;
    let mut watcher = Watcher::default();
    loop {
        // The programs started meanwhile, at once
        let next = Instant::now() + EVERY;
        while let Some(events) = &started {
            match events.recv_timeout(next.saturating_duration_since(Instant::now())) {
                Ok(pid) => watcher.started(pid),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => break,
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => started = None,
            }
        }
        std::thread::sleep(next.saturating_duration_since(Instant::now()));

        let children: Vec<(String, u32, Rules)> = parental_rules::children()
            .into_iter()
            .filter_map(|user| {
                let rules = Rules::load(&user).filter(|rules| rules.apps_enabled)?;
                Some((user.clone(), uid(&user)?, rules))
            })
            .collect();
        if children.is_empty() {
            watcher.children.clear();
            continue;
        }
        if apps
            .as_ref()
            .is_none_or(|(read, _)| read.elapsed() > APPS_AGAIN)
        {
            apps = Some((Instant::now(), parental_apps::installed(&lang)));
        }
        let Some((_, list)) = &apps else {
            continue;
        };
        watcher.children = children
            .into_iter()
            .map(|(user, uid, rules)| {
                (
                    uid,
                    (user, parental_apps::Policy::new(list, &rules.allowed_apps)),
                )
            })
            .collect();
        watcher.scan();
    }
}

/// What the children whose applications are validated may run, and what
/// they were told
#[derive(Default)]
struct Watcher {
    /// By user id: the account's name and what it may run
    children: std::collections::BTreeMap<u32, (String, parental_apps::Policy)>,
    /// Last message per child and reason, not to repeat it every 2 s
    told: std::collections::BTreeMap<(u32, parental_apps::Stop), Instant>,
}

impl Watcher {
    /// A process that just started a program
    fn started(&mut self, pid: u32) {
        use std::os::unix::fs::MetadataExt;
        let Some(uid) = std::fs::metadata(format!("/proc/{pid}"))
            .ok()
            .map(|m| m.uid())
            .filter(|uid| self.children.contains_key(uid))
        else {
            return;
        };
        if let Some(process) = parental_apps::Process::read(pid, uid) {
            self.check(uid, &process, true);
        }
    }

    /// Every process of the children
    fn scan(&mut self) {
        let uids: Vec<u32> = self.children.keys().copied().collect();
        for uid in uids {
            for process in parental_apps::processes(uid) {
                self.check(uid, &process, false);
            }
        }
        self.told
            .retain(|_, at| at.elapsed() < Duration::from_secs(60));
    }

    fn check(&mut self, uid: u32, process: &parental_apps::Process, at_start: bool) {
        let Some((user, policy)) = self.children.get(&uid) else {
            return;
        };
        let Some(stop) = policy.check(process, &|file| process.place(file)) else {
            return;
        };
        // At once, without letting it save: it should not run at all
        stop_process(process.pid);
        let key = (uid, stop.clone());
        if self
            .told
            .get(&key)
            .is_some_and(|at| at.elapsed() < Duration::from_secs(10))
        {
            return;
        }
        println!(
            "{user}: stopped {} ({stop:?}{})",
            process
                .exe
                .as_deref()
                .map(|e| e.display().to_string())
                .unwrap_or_default(),
            if at_start { ", at its start" } else { "" }
        );
        tell_child(user, uid, &stop);
        self.told.insert(key, Instant::now());
    }
}

unsafe extern "C" {
    fn kill(pid: i32, signal: i32) -> i32;
}

/// SIGKILL to a process
fn stop_process(pid: u32) {
    const SIGKILL: i32 = 9;
    if let Ok(pid) = i32::try_from(pid) {
        // SAFETY: kill() takes plain integers
        unsafe { kill(pid, SIGKILL) };
    }
}

/// A notification in the child's session saying what was stopped and why
fn tell_child(user: &str, uid: u32, stop: &parental_apps::Stop) {
    let (title, body) = match stop {
        parental_apps::Stop::App(name) => (
            tr("{} is not allowed").replacen("{}", name, 1),
            tr("A parent must allow it first in Parental controls.").to_owned(),
        ),
        parental_apps::Stop::Downloaded(name) => (
            tr("Program blocked").to_owned(),
            tr("«{}» cannot run on this account: downloaded programs are not allowed.")
                .replacen("{}", name, 1),
        ),
        parental_apps::Stop::Code(name) => (
            tr("Program blocked").to_owned(),
            tr("«{}» cannot run on this account: scripts are not allowed.").replacen("{}", name, 1),
        ),
    };
    let bus = format!("DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/{uid}/bus");
    let _ = Command::new("runuser")
        .args([
            "-u",
            user,
            "--",
            "env",
            &bus,
            "notify-send",
            "--app-name",
            tr("Parental controls"),
        ])
        .args(["--icon", "sterenn-parental-controls", &title, &body])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .and_then(|mut child| child.wait());
}
