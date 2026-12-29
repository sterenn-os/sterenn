// Parental controls' service: the accounts of this computer and their
// groups, as getent and id tell them, and what becomes of the rules of an
// account that is no longer there.

use super::{Applied, run_quiet};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::os::unix::fs::MetadataExt;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use sterenn_core::accounts_seen::{self, Accounts};
use sterenn_core::family_board;
use sterenn_core::host;
use sterenn_core::parental_aside;
use sterenn_core::parental_rules::{self, Now};

/// The administrators' group: the parents
pub(super) const ADMINS: &str = "wheel";

/// The group of the child accounts, which polkit and D-Bus rules use: no
/// network connections of their own (VPN), no time zone change, no direct
/// systemd-resolved lookups. Its members are the accounts with rules (the
/// helper adds a new child at once, this also removes former ones).
pub(super) const GROUP: &str = "sterenn-children";

/// The files of the accounts: while they stay the same, so do the answers
const FILES: [&str; 2] = ["/etc/passwd", "/etc/group"];
/// Accounts can come from elsewhere: asked again after this at the latest
const AGAIN: Duration = Duration::from_secs(60);

/// A file, and what changes with it: its number, its size and its date
type Stamp = (PathBuf, Option<(u64, u64, i64, i64)>);

struct Known {
    files: Vec<Stamp>,
    since: Option<Instant>,
    answers: BTreeMap<Vec<String>, String>,
}

impl Known {
    const fn new() -> Known {
        Known {
            files: Vec::new(),
            since: None,
            answers: BTreeMap::new(),
        }
    }
}

fn files() -> Vec<Stamp> {
    FILES
        .iter()
        .map(|file| {
            let path = host::file(file);
            let stamp = std::fs::metadata(&path)
                .ok()
                .map(|file| (file.ino(), file.size(), file.ctime(), file.ctime_nsec()));
            (path, stamp)
        })
        .collect()
}

thread_local! {
    /// What was answered (each thread of the service asks on its own)
    static KNOWN: RefCell<Known> = const { RefCell::new(Known::new()) };
}

/// What a program says of the accounts, and what it exits with. Kept while
/// their files stay the same, once it answered: the service asks the same at
/// each turn.
fn ask(program: &str, args: &[&str]) -> Option<(i32, String)> {
    let question: Vec<String> = std::iter::once(program)
        .chain(args.iter().copied())
        .map(str::to_owned)
        .collect();
    // (read first: a change meanwhile shows at the next question)
    let files = files();
    let kept = files.iter().all(|(_, stamp)| stamp.is_some());
    KNOWN.with_borrow_mut(|known| {
        if !kept || known.files != files || known.since.is_none_or(|at| at.elapsed() > AGAIN) {
            *known = Known {
                files,
                since: Some(Instant::now()),
                answers: BTreeMap::new(),
            };
        }
        if let Some(answer) = known.answers.get(&question) {
            return Some((0, answer.clone()));
        }
        let output = host::program(program).args(args).output().ok()?;
        let status = output.status.code()?;
        let answer = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        if status == 0 && kept {
            known.answers.insert(question, answer.clone());
        }
        Some((status, answer))
    })
}

/// A field of an account's line in /etc/passwd (5: its home folder)
pub(super) fn passwd(user: &str, field: usize) -> Option<String> {
    let (_, line) = ask("getent", &["passwd", user])?;
    line.split(':').nth(field).map(str::to_owned)
}

/// The user id of an account
pub(super) fn uid(user: &str) -> Option<u32> {
    ask("id", &["-u", user])?.1.parse().ok()
}

/// Whether an account exists. None when that could not be found out
/// (getent's status 2 alone says there is no such account)
pub(super) fn account_exists(user: &str) -> Option<bool> {
    match ask("getent", &["passwd", user])?.0 {
        0 => Some(true),
        2 => Some(false),
        _ => None,
    }
}

/// The id of a group
pub(super) fn gid(group: &str) -> Option<u32> {
    let (_, line) = ask("getent", &["group", group])?;
    line.split(':').nth(2)?.parse().ok()
}

/// The group of an account's own files
pub(super) fn own_group(uid: u32) -> Option<u32> {
    ask("id", &["-g", &uid.to_string()])?.1.parse().ok()
}

/// The members of a group. None when there is no such group, or when that
/// cannot be read
fn members(group: &str) -> Option<BTreeSet<String>> {
    let (status, line) = ask("getent", &["group", group])?;
    let members = line.rsplit(':').next().unwrap_or_default();
    (status == 0).then(|| {
        members
            .split(',')
            .filter(|member| !member.is_empty())
            .map(str::to_owned)
            .collect()
    })
}

/// The administrators (group wheel). None when that cannot be read, so that
/// the rules still apply
pub(super) fn admins() -> BTreeSet<String> {
    members(ADMINS).unwrap_or_default()
}

/// The accounts with rules that are not administrators: the children the
/// rules apply to
pub(super) fn children() -> Vec<String> {
    let admins = admins();
    parental_rules::children()
        .into_iter()
        .filter(|user| !admins.contains(user))
        .collect()
}

pub(super) fn sync_group(children: &[String]) {
    let Some(members) = members(GROUP) else {
        eprintln!("No {GROUP} group (systemd-sysusers)");
        return;
    };
    for child in children {
        if !members.contains(child)
            && uid(child).is_some()
            && run_quiet("gpasswd", &["-a", child, GROUP])
        {
            println!("{child}: added to {GROUP}");
        }
    }
    for member in members {
        if !children.contains(&member) && run_quiet("gpasswd", &["-d", &member, GROUP]) {
            println!("{member}: removed from {GROUP}");
        }
    }
}

/// Ticks in a row an account with rules must be missing before its rules
/// are let go (let_go)
pub(super) const GONE_TICKS: u32 = 2;

impl Applied {
    /// Counts a tick for an account with rules: true once it has not
    /// existed for GONE_TICKS ticks in a row (`exists`: see account_exists)
    pub(super) fn gone(&mut self, user: &str, exists: Option<bool>) -> bool {
        if exists != Some(false) {
            self.missing.remove(user);
            return false;
        }
        let ticks = self.missing.entry(user.to_owned()).or_default();
        *ticks += 1;
        if *ticks < GONE_TICKS {
            return false;
        }
        self.missing.remove(user);
        true
    }

    /// Whether the name of an account with rules is another one's since the
    /// last tick, sooner than `gone` can tell: it was free meanwhile, and
    /// has a new home folder. The rules it had before that folder are
    /// erased, with the rest
    pub(super) fn remade(&mut self, user: &str, seen: &Accounts) -> bool {
        let Some(mark) = seen.mark(user) else {
            return false;
        };
        let before = self.marks.insert(user.to_owned(), mark.clone());
        if before.is_none_or(|before| before.0 == mark.0 || before.1 == mark.1)
            || !rules_before_home(user).unwrap_or(false)
        {
            return false;
        }
        match parental_rules::forget(user) {
            Ok(()) => println!("{user}: another account now, the rules of the last one are erased"),
            Err(error) => eprintln!("{user}: the rules of the last one stay: {error}"),
        }
        true
    }

    /// Erases what was still being written about a child while its rules
    /// were erased: the time used, a request, more time. `with_rules`: the
    /// accounts that have some now
    pub(super) fn erase_late(&mut self, with_rules: &[String]) {
        let now: BTreeSet<String> = with_rules.iter().cloned().collect();
        for user in self
            .with_rules
            .iter()
            .flatten()
            .filter(|user| !now.contains(*user))
        {
            if let Err(error) = parental_rules::forget_late(user) {
                eprintln!("{user}: something is still kept about it: {error}");
            }
        }
        self.marks.retain(|user, _| now.contains(user));
        self.with_rules[1] = std::mem::replace(&mut self.with_rules[0], now);
    }
}

/// Whether an account's rules were written before its home folder was made
fn rules_before_home(user: &str) -> Option<bool> {
    let rules = std::fs::metadata(parental_rules::config_path(user)).ok()?;
    Some(rules.mtime() < accounts_seen::made(&host::file(&passwd(user, 5)?))?)
}

/// The rules of an account that is not there. One with a new name keeps
/// them. Those of an account removed (in COSMIC Settings) are erased: one
/// made later with the same name must not get them. Those of an account
/// that only another version of the system has are set aside
/// (parental_aside.rs).
pub(super) fn let_go(user: &str, now: &Now) {
    if let Some(new) = new_name(user) {
        match parental_aside::rename(user, &new) {
            Ok(true) => return println!("{user}: called {new} now, with the same rules"),
            Ok(false) => println!("{user}: called {new} now, which has rules of its own"),
            Err(error) => {
                return eprintln!("{user}: its rules could not follow its new name: {error}");
            }
        }
    }
    let seen = Accounts::load();
    let (done, what) = if seen.removed(user) {
        (parental_rules::forget(user), "erased")
    } else {
        (
            parental_aside::set_aside(user, seen.uid(user), now.unix),
            "set aside",
        )
    };
    match done {
        Ok(()) => println!("{user}: no such account now, its rules are {what}"),
        Err(error) => eprintln!("{user}: its rules could not be {what}: {error}"),
    }
}

/// The name an administrator gave to an account since (usermod --login):
/// the account with the same user id and home folder. For one whose folder
/// was not noted, the account whose home folder is still called `user`
fn new_name(user: &str) -> Option<String> {
    let (_, accounts) = ask("getent", &["passwd"])?;
    let people = family_board::people(&accounts);
    if let Some(name) = Accounts::load().renamed(user, &people) {
        return parental_rules::valid_user(name).then(|| name.to_owned());
    }
    let mut named = accounts.lines().filter_map(|line| {
        let mut fields = line.split(':');
        let (name, home) = (fields.next()?, fields.nth(4)?);
        let (parent, folder) = home.rsplit_once('/')?;
        (parent.ends_with("/home") && folder == user && name != user).then_some(name)
    });
    let name = named.next()?;
    (named.next().is_none() && parental_rules::valid_user(name)).then(|| name.to_owned())
}

#[cfg(test)]
#[path = "parental_who_tests.rs"]
mod tests;
