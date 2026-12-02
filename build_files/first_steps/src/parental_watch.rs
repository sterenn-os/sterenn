// Parental controls' service: the applications validated by a parent.
// Stops what the children with that option may not run (parental_apps.rs)
// as it starts (the kernel's exec events, exec_events.rs) and every 2 s,
// and tells the child why. Once the time is up for a child that keeps its
// applications for school (SCHOOL), only those.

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

        let school = SCHOOL.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let children: Vec<(String, u32, Rules, bool)> = parental_rules::children()
            .into_iter()
            .filter_map(|user| {
                let in_school = school.contains(&user);
                let rules = Rules::load(&user)
                    .map(|rules| if in_school { rules.for_school() } else { rules })
                    .filter(|rules| rules.apps_enabled)?;
                Some((user.clone(), uid(&user)?, rules, in_school))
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
            .map(|(user, uid, rules, in_school)| {
                let policy = parental_apps::Policy::new(list, &rules.allowed_apps);
                (uid, (user, policy, in_school))
            })
            .collect();
        watcher.scan();
    }
}

/// What the children whose applications are validated may run, and what
/// they were told
#[derive(Default)]
struct Watcher {
    /// By user id: the account's name, what it may run, and whether it is
    /// only its applications for school (the time is up)
    children: std::collections::BTreeMap<u32, (String, parental_apps::Policy, bool)>,
    /// Last message per child and reason, not to repeat it every 2 s
    told: std::collections::BTreeMap<(u32, parental_apps::Stop), Instant>,
    /// The processes asked to quit (see how), and when
    quitting: std::collections::BTreeMap<u32, Instant>,
}

/// An application asked to quit has this long to save and close
const QUIT_WITHIN: Duration = Duration::from_secs(10);

#[derive(Debug, PartialEq)]
enum How {
    /// Asked to quit (SIGTERM), so that it saves what it can
    Quit,
    /// Asked already: it still has time
    Wait,
    /// Stopped at once (SIGKILL)
    Kill,
}

/// How a program that may not run is stopped. An application that was open
/// when the time ran out (`school`: only the applications for school are
/// left) is asked to quit first: it was allowed until then, and may hold
/// homework that is not saved. Anything else should not run at all, as
/// what starts once the time is up.
fn how(stop: &parental_apps::Stop, school: bool, at_start: bool, asked: Option<Duration>) -> How {
    if !school || at_start || !matches!(stop, parental_apps::Stop::App(_)) {
        return How::Kill;
    }
    match asked {
        None => How::Quit,
        Some(since) if since < QUIT_WITHIN => How::Wait,
        Some(_) => How::Kill,
    }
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
        self.quitting
            .retain(|_, at| at.elapsed() < Duration::from_secs(60));
    }

    fn check(&mut self, uid: u32, process: &parental_apps::Process, at_start: bool) {
        let Some((user, policy, school)) = self.children.get(&uid) else {
            return;
        };
        let Some(stop) = policy.check(process, &|file| process.place(file)) else {
            return;
        };
        let asked = self.quitting.get(&process.pid).map(Instant::elapsed);
        match how(&stop, *school, at_start, asked) {
            How::Quit => {
                signal(process.pid, SIGTERM);
                self.quitting.insert(process.pid, Instant::now());
            }
            How::Wait => return,
            How::Kill => signal(process.pid, SIGKILL),
        }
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
        tell_child(user, uid, &stop, *school);
        self.told.insert(key, Instant::now());
    }
}

unsafe extern "C" {
    fn kill(pid: i32, signal: i32) -> i32;
}

const SIGKILL: i32 = 9;
const SIGTERM: i32 = 15;

fn signal(pid: u32, signal: i32) {
    if let Ok(pid) = i32::try_from(pid) {
        // SAFETY: kill() takes plain integers
        unsafe { kill(pid, signal) };
    }
}

/// A notification in the child's session saying what was stopped and why
fn tell_child(user: &str, uid: u32, stop: &parental_apps::Stop, school: bool) {
    let (title, body) = match stop {
        parental_apps::Stop::App(name) if school => (
            tr("{} is closed for now").replacen("{}", name, 1),
            tr("Your screen time is over: only the apps for school stay open.").to_owned(),
        ),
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

#[cfg(test)]
mod tests {
    use super::*;
    use parental_apps::Stop;

    #[test]
    fn an_app_open_when_the_time_ran_out_is_asked_to_quit_first() {
        let app = Stop::App("Minecraft".to_owned());
        assert_eq!(how(&app, true, false, None), How::Quit);
        assert_eq!(
            how(&app, true, false, Some(Duration::from_secs(4))),
            How::Wait
        );
        assert_eq!(how(&app, true, false, Some(QUIT_WITHIN)), How::Kill);
    }

    #[test]
    fn what_should_not_run_at_all_is_stopped_at_once() {
        let app = Stop::App("Minecraft".to_owned());
        // Not allowed by a parent, whatever the time
        assert_eq!(how(&app, false, false, None), How::Kill);
        // Started once the time is up
        assert_eq!(how(&app, true, true, None), How::Kill);
        // A downloaded program or a script, even while only the applications
        // for school are left
        assert_eq!(
            how(&Stop::Downloaded("game".to_owned()), true, false, None),
            How::Kill
        );
        assert_eq!(
            how(&Stop::Code("cheat.sh".to_owned()), true, false, None),
            How::Kill
        );
    }
}
