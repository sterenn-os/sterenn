// Parental controls' service: the applications validated by a parent.
// Stops what the children with that option may not run (parental_apps.rs)
// as it starts (the kernel's exec events, exec_events.rs) and every 2 s,
// and tells the child why. Once the time is up for a child that keeps its
// applications for school (SCHOOL), only those. For the other children,
// the apps installed for them alone, until a parent allows them.

use super::*;
use sterenn_core::parental_requests::Item;

/// The thread of the check above; it never returns
pub(super) fn watch_apps() {
    const EVERY: Duration = Duration::from_secs(2);
    /// The installed applications are read again after this (new ones)
    const APPS_AGAIN: Duration = Duration::from_secs(60);
    // (the system language was set by run(), before this thread started)
    let lang = i18n::locale();
    let (events, started) = std::sync::mpsc::channel();
    std::thread::spawn(move || exec_events::forward(events));
    let mut started = Some(started);
    // The applications list, and every Flatpak of the system
    type Installed = (Instant, Vec<parental_apps::App>, BTreeSet<String>);
    let mut apps: Option<Installed> = None;
    // The children's ids (theirs and their containers'), read again with
    // the applications: not one program started per child every 2 s
    let mut ids: (Instant, BTreeMap<String, Ids>) = (Instant::now(), BTreeMap::new());
    // Administrators are never held by rules (see tick)
    let mut admins = admins();
    let mut watcher = Watcher::default();
    loop {
        // The programs started meanwhile, at once; past EVERY the rest wait
        // for the next turn, so that a burst of programs never holds it up
        let next = Instant::now() + EVERY;
        while let Some(events) = &started {
            let left = next.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            match events.recv_timeout(left) {
                Ok(pid) => watcher.started(pid),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => break,
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => started = None,
            }
        }
        std::thread::sleep(next.saturating_duration_since(Instant::now()));

        let school = SCHOOL.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if ids.0.elapsed() > APPS_AGAIN {
            ids = (Instant::now(), BTreeMap::new());
            admins = super::admins();
        }
        let children: Vec<(String, Ids, Rules, bool)> =
            watched(parental_rules::children(), &admins, &school, |user| {
                Rules::load(user).map(|rules| parental_requests::with_grants_now(user, rules))
            })
            .into_iter()
            .filter_map(|(user, rules, in_school)| {
                let known = match ids.1.get(&user) {
                    Some(known) => known.clone(),
                    None => {
                        let known = Ids::of(&user, uid(&user)?);
                        ids.1.insert(user.clone(), known.clone());
                        known
                    }
                };
                Some((user, known, rules, in_school))
            })
            .collect();
        if children.is_empty() {
            watcher.children.clear();
            continue;
        }
        if apps
            .as_ref()
            .is_none_or(|(read, _, _)| read.elapsed() > APPS_AGAIN)
        {
            apps = Some((
                Instant::now(),
                parental_apps::installed(&lang),
                parental_apps::system_flatpaks(),
            ));
        }
        let Some((_, list, system)) = &apps else {
            continue;
        };
        watcher.ids = children.iter().map(|(_, ids, _, _)| ids.clone()).collect();
        watcher.children = children
            .into_iter()
            .map(|(user, ids, rules, in_school)| {
                let policy = if rules.apps_enabled {
                    parental_apps::Policy::new(list, &rules.allowed_apps)
                } else {
                    parental_apps::Policy::own_only(system, &rules.allowed_apps)
                };
                // (with the applications validated, KDE Connect is stopped
                // however it starts; otherwise it only does not start,
                // sterenn-phone-daemon)
                let policy = if rules.phone || !rules.apps_enabled {
                    policy
                } else {
                    policy.without_phone()
                };
                (ids.uid, (user, policy, in_school))
            })
            .collect();
        watcher.scan();
    }
}

/// The children whose applications are checked (all of them: the apps
/// installed for a child alone wait for a parent), with the rules that
/// apply now: never an administrator; the time up with the applications
/// for school kept (true)
fn watched(
    users: Vec<String>,
    admins: &BTreeSet<String>,
    school: &BTreeSet<String>,
    load: impl Fn(&str) -> Option<Rules>,
) -> Vec<(String, Rules, bool)> {
    users
        .into_iter()
        .filter(|user| !admins.contains(user))
        .filter_map(|user| {
            let in_school = school.contains(&user);
            let rules =
                load(&user).map(|rules| if in_school { rules.for_school() } else { rules })?;
            Some((user, rules, in_school))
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
    /// Last message per child and reason, not to repeat it every 2 s
    told: std::collections::BTreeMap<(u32, parental_apps::Stop), Instant>,
    /// The processes asked to quit (see how), and when
    quitting: std::collections::BTreeMap<u32, Instant>,
}

/// What a child is told: the account, why, and whether it is the time of
/// the applications for school
type Told = (String, parental_apps::Stop, bool);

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
    /// The child a process is of (its user id), and the id it runs as
    fn child_of(&self, pid: u32) -> Option<(u32, u32)> {
        use std::os::unix::fs::MetadataExt;
        let owner = std::fs::metadata(format!("/proc/{pid}")).ok()?.uid();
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

    /// Every process of the children
    fn scan(&mut self) {
        let pids: Vec<u32> = std::fs::read_dir("/proc")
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
        self.quitting
            .retain(|_, at| at.elapsed() < Duration::from_secs(60));
    }

    fn check(&mut self, uid: u32, process: &parental_apps::Process, at_start: bool) {
        let Some((how, tell)) = self.decide(uid, process, at_start) else {
            return;
        };
        match how {
            How::Quit => signal(process.pid, SIGTERM),
            How::Wait => {}
            How::Kill => signal(process.pid, SIGKILL),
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
        let stop = policy.check(process, &|file| process.place(file))?;
        let (user, school) = (user.clone(), *school);
        let asked = self.quitting.get(&process.pid).map(Instant::elapsed);
        let how = how(&stop, school, at_start, asked);
        match how {
            How::Quit => {
                self.quitting.insert(process.pid, Instant::now());
            }
            How::Wait => return Some((how, None)),
            How::Kill => {}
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

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |now| now.as_secs())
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
            tr("“{}” cannot run on this account: downloaded programs are not allowed.")
                .replacen("{}", name, 1),
        ),
        parental_apps::Stop::Code(name) => (
            tr("Program blocked").to_owned(),
            tr("“{}” cannot run on this account: scripts are not allowed.").replacen("{}", name, 1),
        ),
    };
    notify_child(user, uid, &title, &body);
}

/// A notification in a child's session (the parental controls' icon)
pub(super) fn notify_child(user: &str, uid: u32, title: &str, body: &str) {
    let bus = format!("DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/{uid}/bus");
    // Not waited for here, and ended after a few seconds: the session's
    // bus is the child's, and checking goes on whatever it does
    let notify = Command::new("timeout")
        .args(["5", "runuser", "-u", user, "--", "env", &bus])
        .args(["notify-send", "--app-name", tr("Parental controls")])
        .args(["--icon", "sterenn-parental-controls", title, body])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    if let Ok(mut child) = notify {
        std::thread::spawn(move || child.wait());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use parental_apps::Stop;

    #[test]
    fn checks_only_the_children_it_should() {
        let rules = |apps_enabled| Rules {
            apps_enabled,
            ..Rules::default()
        };
        let load = |user: &str| match user {
            "lea" | "admin" => Some(rules(true)),
            "tom" | "zoe" => Some(rules(false)),
            _ => None,
        };
        let users = ["lea", "tom", "zoe", "admin", "gone"]
            .map(String::from)
            .to_vec();
        let admins = BTreeSet::from(["admin".to_owned()]);
        // Zoe's time is up and she keeps the applications for school: only
        // those, whatever her other rules say
        let school = BTreeSet::from(["zoe".to_owned()]);
        let found = watched(users, &admins, &school, load);
        let names: Vec<_> = found
            .iter()
            .map(|(user, _, s)| (user.as_str(), *s))
            .collect();
        assert_eq!(names, [("lea", false), ("tom", false), ("zoe", true)]);
        assert!(!found[1].1.apps_enabled);
        assert!(found[2].1.apps_enabled && found[2].1.only_allowed);
    }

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
    fn a_child_is_told_once_what_was_stopped() {
        let lea = |school| {
            let policy = parental_apps::Policy::new(&[], &BTreeSet::new());
            Watcher {
                children: BTreeMap::from([(1001, ("lea".to_owned(), policy, school))]),
                ..Watcher::default()
            }
        };
        let game = parental_apps::Process {
            pid: 4242,
            cgroup: "0::/user.slice/user-1001.slice/user@1001.service/app.slice/\
                     app-flatpak-org.example.Game-1234.scope"
                .to_owned(),
            ..Default::default()
        };
        let told =
            |user: &str, school| Some((user.to_owned(), Stop::App("Game".to_owned()), school));
        // Not allowed: stopped at once, the child told once
        let mut watcher = lea(false);
        assert_eq!(
            watcher.decide(1001, &game, true),
            Some((How::Kill, told("lea", false)))
        );
        assert_eq!(watcher.decide(1001, &game, false), Some((How::Kill, None)));
        // Not a child's process: nothing
        assert_eq!(watcher.decide(1000, &game, false), None);
        // Open when the time ran out: asked to quit, given time, then
        // stopped (told once)
        let mut watcher = lea(true);
        assert_eq!(
            watcher.decide(1001, &game, false),
            Some((How::Quit, told("lea", true)))
        );
        assert_eq!(watcher.decide(1001, &game, false), Some((How::Wait, None)));
        let long_ago = Instant::now().checked_sub(QUIT_WITHIN).unwrap();
        watcher.quitting.insert(game.pid, long_ago);
        assert_eq!(watcher.decide(1001, &game, false), Some((How::Kill, None)));
        // Once the message is old, told again
        watcher.told.values_mut().for_each(|at| *at = long_ago);
        assert_eq!(
            watcher.decide(1001, &game, false),
            Some((How::Kill, told("lea", true)))
        );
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
