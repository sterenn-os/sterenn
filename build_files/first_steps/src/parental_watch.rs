// Parental controls' service: the applications validated by a parent.
// Stops what the children with that option may not run (parental_apps.rs)
// as it starts (the kernel's exec events, exec_events.rs) and every 2 s,
// and tells the child why. Once the time is up for a child that keeps its
// applications for school (SCHOOL), only those. For the other children,
// the apps installed for them alone, until a parent allows them. And the
// browsers that run without their rules (parental_browsers.rs).

use super::*;
use sterenn_core::notice;
use sterenn_core::parental_browsers;
use sterenn_core::parental_requests::Item;

/// The installed applications are read again after this, or as soon as one
/// comes or goes (`changes`)
const APPS_AGAIN: Duration = Duration::from_secs(60);

/// While no child is logged in, their programs are looked for this seldom
const SCAN_AGAIN: Duration = Duration::from_secs(60);
/// Where systemd keeps the programs of each account logged in
const SLICES: &str = "/sys/fs/cgroup/user.slice";

/// The thread of the check above. It never returns
pub(super) fn watch_apps() {
    const EVERY: Duration = Duration::from_secs(2);
    let (events, started) = std::sync::mpsc::channel();
    std::thread::spawn(move || exec_events::forward(events));
    let mut started = Some(started);
    // (the system language was set by run(), before this thread started)
    let mut watching = Watching::new(i18n::locale());
    loop {
        // The programs started meanwhile, at once. Past EVERY the rest wait
        // for the next turn, so that a burst of programs never holds it up
        let next = Instant::now() + EVERY;
        while let Some(events) = &started {
            let left = next.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            match events.recv_timeout(left) {
                Ok(pid) => watching.watcher.started(pid),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => break,
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => started = None,
            }
        }
        std::thread::sleep(next.saturating_duration_since(Instant::now()));
        watching.turn();
        parental_alive::apps_turned();
    }
}

/// The applications list, and every Flatpak of the system, as read then
struct Installed {
    read: Instant,
    changes: Vec<Option<std::time::SystemTime>>,
    list: Vec<parental_apps::App>,
    flatpaks: BTreeSet<String>,
}

/// When an application last came or went, in each folder that has some
fn changes() -> Vec<Option<std::time::SystemTime>> {
    parental_apps::APP_DIRS
        .iter()
        .chain([&parental_apps::FLATPAKS])
        .map(|dir| std::fs::metadata(host::file(dir)).ok()?.modified().ok())
        .collect()
}

/// What the check keeps from one turn to the next
struct Watching {
    lang: String,
    apps: Option<Installed>,
    /// The children's ids (theirs and their containers'), read again with
    /// the applications: not one program started per child every 2 s
    ids: (Instant, BTreeMap<String, Ids>),
    /// Administrators are never held by rules (see tick)
    admins: BTreeSet<String>,
    watcher: Watcher,
}

impl Watching {
    fn new(lang: String) -> Watching {
        Watching {
            lang,
            apps: None,
            ids: (Instant::now(), BTreeMap::new()),
            admins: admins(),
            watcher: Watcher::default(),
        }
    }

    /// Every process of the children, with their rules as they are now
    fn turn(&mut self) {
        let school = SCHOOL.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if self.ids.0.elapsed() > APPS_AGAIN {
            self.ids = (Instant::now(), BTreeMap::new());
            self.admins = super::admins();
        }
        let known_ids = &mut self.ids.1;
        let children: Vec<(String, Ids, Rules, Option<Rules>)> =
            watched(parental_rules::children(), &self.admins, &school, |user| {
                Rules::load(user).map(|rules| parental_requests::with_grants_now(user, rules))
            })
            .into_iter()
            .filter_map(|(user, rules, usual)| {
                let known = match known_ids.get(&user) {
                    Some(known) => known.clone(),
                    None => {
                        let known = Ids::of(&user, uid(&user)?);
                        known_ids.insert(user.clone(), known.clone());
                        known
                    }
                };
                Some((user, known, rules, usual))
            })
            .collect();
        if children.is_empty() {
            self.watcher = Watcher::default();
            return;
        }
        // (asked first: one that comes meanwhile is seen at the next turn)
        let changes = changes();
        if self
            .apps
            .as_ref()
            .is_none_or(|apps| apps.read.elapsed() > APPS_AGAIN || apps.changes != changes)
        {
            self.apps = Some(Installed {
                read: Instant::now(),
                changes,
                list: parental_apps::installed(&self.lang),
                flatpaks: parental_apps::system_flatpaks(),
            });
        }
        let Some(Installed {
            list,
            flatpaks: system,
            ..
        }) = &self.apps
        else {
            return;
        };
        let watcher = &mut self.watcher;
        watcher.browsing(
            children
                .iter()
                .filter_map(|(_, ids, rules, _)| rules.blocks_browser_vpns().then_some(ids.uid)),
        );
        watcher.ids = children.iter().map(|(_, ids, _, _)| ids.clone()).collect();
        let policy = |rules: &Rules| {
            if rules.apps_enabled {
                parental_apps::Policy::new(list, &rules.allowed_apps)
            } else {
                parental_apps::Policy::own_only(system, &rules.allowed_apps)
            }
        };
        watcher.children = children
            .into_iter()
            .map(|(user, ids, rules, usual)| {
                let in_school = usual.is_some();
                let policy = match &usual {
                    Some(usual) => policy(&rules).for_school(&policy(usual)),
                    None => policy(&rules),
                };
                // (with the applications validated, KDE Connect is stopped
                // however it starts, otherwise it only does not start,
                // sterenn-phone-daemon)
                let policy = if rules.phone || !rules.apps_enabled {
                    policy
                } else {
                    policy.without_phone()
                };
                (ids.uid, (user, policy, in_school))
            })
            .collect();
        // With nobody in, what still starts comes by the kernel's events
        if watcher.anyone_in() || watcher.scanned.is_none_or(|at| at.elapsed() > SCAN_AGAIN) {
            watcher.scan();
        }
    }
}

/// The children whose applications are checked (all of them: the apps
/// installed for a child alone wait for a parent), with the rules that
/// apply now: never an administrator. Its time up with the applications for
/// school kept, its rules of the rest of the day come too.
fn watched(
    users: Vec<String>,
    admins: &BTreeSet<String>,
    school: &BTreeSet<String>,
    load: impl Fn(&str) -> Option<Rules>,
) -> Vec<(String, Rules, Option<Rules>)> {
    users
        .into_iter()
        .filter(|user| !admins.contains(user))
        .filter_map(|user| {
            let rules = load(&user)?;
            Some(if school.contains(&user) {
                (user, rules.for_school(), Some(rules))
            } else {
                (user, rules, None)
            })
        })
        .collect()
}

/// What the children may run, and what they were told
#[derive(Default)]
struct Watcher {
    /// By user id: the account's name, what it may run, and whether it is
    /// only its applications for school (the time is up)
    children: BTreeMap<u32, (String, parental_apps::Policy, bool)>,
    /// Their ids: a program of a child's containers runs as one of its
    /// subordinate ids, and is the child's as much as its own
    ids: Vec<Ids>,
    /// Those whose browsers have rules, and since when
    browsing: BTreeMap<u32, Instant>,
    /// Last message per child and reason, not to repeat it every 2 s
    told: BTreeMap<(u32, parental_apps::Stop), Instant>,
    /// What was asked to quit, by child, its browsers apart: their rules can
    /// come at any time
    quitting: BTreeMap<(u32, bool), Quitting>,
    /// The last look at every program
    scanned: Option<Instant>,
}

/// What a child is told: the account, why, and whether it is the time of
/// the applications for school
type Told = (String, parental_apps::Stop, bool);

/// Once its browsers have rules, the time for the service to write them and
/// for the child's session to link to them (parental_agent.rs)
const RULES_WITHIN: Duration = Duration::from_secs(30);

/// What a child has open has this long in all to save and close, once asked
/// to quit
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

/// The programs of a child asked to quit
struct Quitting {
    /// When the first one was: they all have until 10 s later, also one that
    /// starts itself again or changes its name
    first: Instant,
    /// When one still ran, for the last time
    seen: Instant,
    /// Those asked
    pids: BTreeSet<u32>,
}

/// Whether a program that may not run is asked to quit first. An application
/// that was open when the time ran out (`school`: only the applications for
/// school are left) is: it was allowed until then, and may hold homework that
/// is not saved. So is what runs code (an editor), and a browser open when
/// its rules came.
/// Anything else should not run at all, as what starts once the time is up.
fn asked_first(stop: &parental_apps::Stop, school: bool, at_start: bool) -> bool {
    let was_allowed = match stop {
        parental_apps::Stop::App(_) | parental_apps::Stop::Code(_) => school,
        parental_apps::Stop::Browser(_) => true,
        parental_apps::Stop::Downloaded(_) => false,
    };
    was_allowed && !at_start
}

impl Watcher {
    /// The children whose browsers have rules now
    fn browsing(&mut self, uids: impl Iterator<Item = u32>) {
        let since = std::mem::take(&mut self.browsing);
        self.browsing = uids
            .map(|uid| (uid, since.get(&uid).copied().unwrap_or_else(Instant::now)))
            .collect();
    }

    /// A browser that runs without the rules it should have
    fn browser(&self, uid: u32, process: &parental_apps::Process) -> Option<parental_apps::Stop> {
        let since = self.browsing.get(&uid)?;
        if since.elapsed() < RULES_WITHIN {
            return None;
        }
        let browser = parental_browsers::without_its_rules(process, uid)?;
        Some(parental_apps::Stop::Browser(browser.name.to_owned()))
    }

    /// The child a process is of (its user id), and the id it runs as
    fn child_of(&self, pid: u32) -> Option<(u32, u32)> {
        use std::os::unix::fs::MetadataExt;
        let owner = std::fs::metadata(host::file(&format!("/proc/{pid}")))
            .ok()?
            .uid();
        let child = self.ids.iter().find(|ids| ids.contains(owner))?;
        Some((child.uid, owner))
    }

    /// A process that just started a program
    fn started(&mut self, pid: u32) {
        if let Some((uid, owner)) = self.child_of(pid)
            && let Some(process) = parental_apps::Process::read(pid, owner)
        {
            self.check(uid, &process, true);
        }
    }

    /// Whether a child is logged in, or left something running. True when
    /// that cannot be told
    fn anyone_in(&self) -> bool {
        let slices = host::file(SLICES);
        !slices.exists()
            || self
                .children
                .keys()
                .any(|uid| slices.join(format!("user-{uid}.slice")).exists())
    }

    /// Every process of the children
    fn scan(&mut self) {
        self.scanned = Some(Instant::now());
        let pids: Vec<u32> = std::fs::read_dir(host::file("/proc"))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| entry.file_name().to_str()?.parse().ok())
            .collect();
        for pid in pids {
            if let Some((uid, owner)) = self.child_of(pid)
                && let Some(process) = parental_apps::Process::read(pid, owner)
            {
                self.check(uid, &process, false);
            }
        }
        self.told
            .retain(|_, at| at.elapsed() < Duration::from_secs(60));
        // (after the look, which can come late)
        self.quitting
            .retain(|_, asked| asked.seen.elapsed() < QUIT_WITHIN);
    }

    fn check(&mut self, uid: u32, process: &parental_apps::Process, at_start: bool) {
        let Some((how, tell)) = self.decide(uid, process, at_start) else {
            return;
        };
        match how {
            How::Quit => host::signal(process.pid, SIGTERM),
            How::Wait => {}
            How::Kill => host::signal(process.pid, SIGKILL),
        }
        let Some((user, stop, school)) = tell else {
            return;
        };
        println!(
            "{user}: stopped {} ({stop:?}{})",
            process
                .exe
                .as_deref()
                .map(|e| e.display().to_string())
                .unwrap_or_default(),
            if at_start { ", at its start" } else { "" }
        );
        // An application not allowed can be asked for (not those closed
        // once the time is up): the agent tells the child, with a button
        if let (parental_apps::Stop::App(_), false) = (&stop, school)
            && let Some(id) = self
                .children
                .get(&uid)
                .and_then(|(_, policy, _)| policy.launcher(process))
            && let Some(item) = Item::new("app", &id)
            && parental_asks::note(&user, uid, item, unix_now())
        {
            return;
        }
        tell_child(&user, uid, &stop, school);
    }

    /// What to do with a process of a child, if it may not run it: how it
    /// is stopped, and what the child is told (account, reason, school),
    /// not the same thing twice within 10 s
    fn decide(
        &mut self,
        uid: u32,
        process: &parental_apps::Process,
        at_start: bool,
    ) -> Option<(How, Option<Told>)> {
        let (user, policy, school) = self.children.get(&uid)?;
        let stop = policy
            .check(process, &|file| process.place(file))
            .or_else(|| self.browser(uid, process))?;
        let (user, school) = (user.clone(), *school);
        let how = if asked_first(&stop, school, at_start) {
            let browser = matches!(stop, parental_apps::Stop::Browser(_));
            self.quit((uid, browser), process.pid)
        } else {
            How::Kill
        };
        if how == How::Wait {
            return Some((how, None));
        }
        let key = (uid, stop.clone());
        if self
            .told
            .get(&key)
            .is_some_and(|at| at.elapsed() < Duration::from_secs(10))
        {
            return Some((how, None));
        }
        self.told.insert(key, Instant::now());
        Some((how, Some((user, stop, school))))
    }

    /// Whether to ask a process to quit (once), leave it its time, or stop it
    fn quit(&mut self, whose: (u32, bool), pid: u32) -> How {
        let now = Instant::now();
        let asked = self.quitting.entry(whose).or_insert_with(|| Quitting {
            first: now,
            seen: now,
            pids: BTreeSet::new(),
        });
        asked.seen = now;
        if now - asked.first >= QUIT_WITHIN {
            How::Kill
        } else if asked.pids.insert(pid) {
            How::Quit
        } else {
            How::Wait
        }
    }
}

const SIGKILL: i32 = 9;
const SIGTERM: i32 = 15;

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |now| now.as_secs())
}

/// A notification in the child's session saying what was stopped and why
fn tell_child(user: &str, uid: u32, stop: &parental_apps::Stop, school: bool) {
    let (title, body) = match stop {
        parental_apps::Stop::App(name) | parental_apps::Stop::Code(name) if school => (
            tr("{} is closed for now").replacen("{}", name, 1),
            tr("Your screen time is over: only the apps for school stay open.").to_owned(),
        ),
        parental_apps::Stop::App(name) => (
            tr("{} is not allowed").replacen("{}", name, 1),
            tr("A parent must allow it first in Parental controls.").to_owned(),
        ),
        parental_apps::Stop::Downloaded(name) => (
            tr("Program blocked").to_owned(),
            tr("“{}” cannot run on this account: downloaded programs are not allowed.")
                .replacen("{}", name, 1),
        ),
        parental_apps::Stop::Code(name) => (
            tr("Program blocked").to_owned(),
            tr("“{}” cannot run on this account: scripts are not allowed.").replacen("{}", name, 1),
        ),
        parental_apps::Stop::Browser(name) => (
            tr("{} was closed").replacen("{}", name, 1),
            tr("The rules of this account changed. Open it again. If it closes again, log out and back in.")
                .to_owned(),
        ),
    };
    notify_child(user, uid, &title, &body);
}

/// A notification in a child's session (the parental controls' icon)
pub(super) fn notify_child(user: &str, uid: u32, title: &str, body: &str) {
    let bus = format!("DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/{uid}/bus");
    // Not waited for here, and ended after a few seconds: the session's
    // bus is the child's, and checking goes on whatever it does
    let mut notify = host::program("timeout");
    notify
        .args(["5", "runuser", "-u", user, "--", "env", &bus])
        .args([notice::PROGRAM, "--app-name", tr("Parental controls")])
        .args(["--icon", "sterenn-parental-controls"])
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Ok(mut child) = notice::start(&mut notify, title, body) {
        std::thread::spawn(move || child.wait());
    }
}

#[cfg(test)]
#[path = "parental_watch_tests.rs"]
mod tests;
