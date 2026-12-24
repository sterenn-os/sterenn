// Sterenn OS parental controls: the service that applies the rules of the
// child accounts (parental_rules.rs), as root. docs/architecture.md says
// what it does. Each part is explained where it is written.
//
//   sterenn-parental-daemon run            the service
//   sterenn-parental-daemon login-check    the check of each login (PAM)
//   sterenn-parental-daemon refusal        the login screen's message
//   sterenn-parental-daemon status         what the rules allow now (tests)
//   sterenn-parental-daemon forget <user>  erases all it keeps about an account
//   sterenn-parental-daemon code-set | code-check <user> | password-check <user> <parent>
//   sterenn-parental-daemon code-waits     when a code or a password can be typed again
//   sterenn-parental-daemon ask | answer ... | boot-menu lock|unlock

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::Path;
use std::process::Stdio;
use std::time::{Duration, Instant};

mod exec_events;
mod parental_asks;
mod parental_boot;
mod parental_code_check;
mod parental_lock;
mod parental_outbox;
mod parental_session;
mod parental_torrents;
mod parental_turn;
mod parental_video_tool;
mod parental_watch;
mod parental_web_filter;
// (sterenn_core, core.rs: no libcosmic in this program, which runs as root)
use parental_boot::Change;
use parental_lock::locker_running;
use parental_watch::watch_apps;
use parental_web_filter::Filtered;
use sterenn_core::accounts_seen::Accounts;
use sterenn_core::host;
use sterenn_core::i18n::{self, tr};
use sterenn_core::login_sessions::{Session, is_text_login, sessions};
use sterenn_core::parental_apps;
use sterenn_core::parental_aside;
use sterenn_core::parental_days;
use sterenn_core::parental_ids::{self, Ids};
use sterenn_core::parental_links;
use sterenn_core::parental_requests;
use sterenn_core::parental_rules::{self, Block, Now, Rules, Usage, clock_set};
use sterenn_core::parental_sites::{self, TABLE};
use sterenn_core::parental_usage;

const TICK: Duration = Duration::from_secs(parental_rules::TICK_SECONDS);
/// The time is up, the applications for school kept: the others close this
/// long after (the child is told, in its session)
const SCHOOL_GRACE: u64 = 60;
/// The children with only their applications for school now, for the
/// applications thread (parental_watch.rs)
static SCHOOL: std::sync::Mutex<BTreeSet<String>> = std::sync::Mutex::new(BTreeSet::new());
fn main() {
    // The texts of the login check are the app's (po/parental)
    i18n::init(&i18n::PARENTAL);
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("run") {
        run();
    }
    std::process::exit(command(&args));
}

/// Every command but `run`, and what it exits with
fn command(args: &[String]) -> i32 {
    match args.first().map(String::as_str) {
        Some("login-check") => login_check(),
        Some("status") => status(),
        Some("forget") => forget(args.get(1)),
        Some("code-set") => parental_code_check::set(),
        Some("code-check") => parental_code_check::check(args.get(1)),
        Some("password-check") => parental_code_check::check_password(args.get(1), args.get(2)),
        Some("code-waits") => parental_code_check::waits(&mut std::io::stdout()),
        Some("ask") => parental_asks::ask(&args[1..]),
        Some("answer") => parental_asks::answer(&args[1..]),
        Some("boot-menu") => parental_boot::command(args.get(1)),
        Some("refusal") => {
            // The login screen's message when the check gives no reason
            system_language();
            println!(
                "{}",
                tr("Parental controls do not allow logging in now. Ask a parent.")
            );
            0
        }
        _ => {
            eprintln!(
                "Usage: sterenn-parental-daemon run | login-check | refusal | status | forget <user> | code-set | code-check <user> | password-check <user> <parent> | code-waits | ask | answer | boot-menu lock|unlock"
            );
            2
        }
    }
}

/// The user id of an account
fn uid(user: &str) -> Option<u32> {
    let output = host::program("id").args(["-u", user]).output().ok()?;
    String::from_utf8_lossy(&output.stdout).trim().parse().ok()
}

/// Whether an account's screen time counts now: one of its sessions is on
/// screen and not locked, or says it is locked while no lock screen holds
/// it (a child can set the LockedHint itself, and stop the lock screen, and
/// a text console has none)
fn counts(sessions: &[Session], locker: bool) -> bool {
    sessions
        .iter()
        .any(|s| s.shown && !(s.locked && s.desktop && locker))
}

/// The accounts with rules that are not administrators: the children the
/// rules apply to
fn children() -> Vec<String> {
    let admins = admins();
    parental_rules::children()
        .into_iter()
        .filter(|user| !admins.contains(user))
        .collect()
}

/// The administrators (group wheel). None when that cannot be read, so that
/// the rules still apply
fn admins() -> BTreeSet<String> {
    host::program("getent")
        .args(["group", ADMINS])
        .output()
        .map(|output| {
            String::from_utf8_lossy(&output.stdout)
                .trim()
                .rsplit(':')
                .next()
                .unwrap_or_default()
                .split(',')
                .filter(|member| !member.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// Whether an account exists. None when that could not be found out
/// (getent's status 2 alone says there is no such account)
fn account_exists(user: &str) -> Option<bool> {
    let status = host::program("getent")
        .args(["passwd", user])
        .stdout(Stdio::null())
        .status()
        .ok()?;
    match status.code()? {
        0 => Some(true),
        2 => Some(false),
        _ => None,
    }
}

/// Writes a file only root reads, all at once
fn write_root_only(path: &Path, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    let _ = std::fs::remove_file(&tmp);
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp)?
        .write_all(text.as_bytes())?;
    std::fs::rename(tmp, path)
}

/// The id of a group
fn gid(group: &str) -> Option<u32> {
    let output = host::program("getent")
        .args(["group", group])
        .output()
        .ok()?;
    String::from_utf8_lossy(&output.stdout)
        .split(':')
        .nth(2)?
        .parse()
        .ok()
}

/// The group of an account's own files
fn own_group(uid: u32) -> Option<u32> {
    let output = host::program("id")
        .args(["-g", &uid.to_string()])
        .output()
        .ok()?;
    String::from_utf8_lossy(&output.stdout).trim().parse().ok()
}

/// Writes a file with this mode and group, all at once. `reader`: an
/// account that reads it whatever the mode says (an ACL entry).
fn write_for(
    path: &Path,
    text: &str,
    mode: u32,
    group: &str,
    reader: Option<u32>,
) -> std::io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    // Named after the whole name: the applications' thread may write
    // another file of the same account meanwhile
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = std::path::PathBuf::from(tmp);
    let _ = std::fs::remove_file(&tmp);
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(mode)
        .open(&tmp)?;
    file.write_all(text.as_bytes())?;
    // On the disk before it takes the place of the last one: a power cut
    // would leave an empty file
    file.sync_data()?;
    host::chown(&tmp, Some(0), gid(group))?;
    if let Some(uid) = reader
        && host::set_xattr(&tmp, ACL, &reader_acl(mode, uid)).is_err()
    {
        // No ACLs on this file system: the account reads it through its own
        // group, and the parents after their password
        host::chown(&tmp, Some(0), own_group(uid))?;
    }
    std::fs::rename(tmp, path)
}

/// Gives a file the rights of write_for, in place. Without ACLs the
/// account could no longer read it: it stays as it is.
fn restrict(path: &Path, group: u32, reader: u32) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    if host::set_xattr(path, ACL, &reader_acl(0o640, reader)).is_err() {
        return Ok(());
    }
    host::chown(path, Some(0), Some(group))?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o640))
}

/// Where the kernel keeps a file's ACL
const ACL: &str = "system.posix_acl_access";

/// The ACL of a file of `mode` that the account `uid` reads too, as the
/// kernel keeps it (what `setfacl -m u:<uid>:r` writes): the owner, the
/// account, the group, the mask (the most the account and the group get)
/// and the others, each a tag, rights and an id, after the version
fn reader_acl(mode: u32, uid: u32) -> Vec<u8> {
    const NONE: u32 = u32::MAX;
    let group = (mode >> 3) & 7;
    let entries = [
        (0x01, (mode >> 6) & 7, NONE),
        (0x02, 4, uid),
        (0x04, group, NONE),
        (0x10, group | 4, NONE),
        (0x20, mode & 7, NONE),
    ];
    let mut acl = 2u32.to_le_bytes().to_vec();
    for (tag, rights, id) in entries {
        acl.extend_from_slice(&u16::to_le_bytes(tag));
        acl.extend_from_slice(&(rights as u16).to_le_bytes());
        acl.extend_from_slice(&id.to_le_bytes());
    }
    acl
}

/// The administrators' group: the parents
const ADMINS: &str = "wheel";

/// Writes a file readable by root and the parents only
fn write_private(path: &Path, text: &str) -> std::io::Result<()> {
    write_for(path, text, 0o640, ADMINS, None)
}

/// Writes the time a child used: readable by the child and by the parents
/// only. Rights are given, not taken from the children's group: a process
/// can leave its groups behind (in a container), not join one. When the
/// file cannot be written (a full disk), an attribute of the one there
/// keeps the time, also after a restart (parental_usage::LATER).
fn write_usage(user: &str, uid: u32, usage: &Usage) -> std::io::Result<()> {
    let path = parental_rules::usage_path(user);
    let text = usage.to_json();
    write_for(&path, &text, 0o640, ADMINS, Some(uid)).map_err(|error| {
        match write_later(&path, uid, &text) {
            Ok(()) => error,
            Err(later) => std::io::Error::other(format!("{error}, nor beside the file: {later}")),
        }
    })
}

fn write_later(path: &Path, uid: u32, text: &str) -> std::io::Result<()> {
    // An empty file takes no room either
    if !path.exists() {
        std::fs::File::create_new(path)?;
        if let Some(group) = gid(ADMINS) {
            restrict(path, group, uid)?;
        }
    }
    host::set_xattr(path, parental_usage::LATER, text.as_bytes())
}

fn run_quiet(program: &str, args: &[&str]) -> bool {
    host::program(program)
        .args(args)
        .stdout(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// What the service last applied, to change only what changed
#[derive(Default)]
struct Applied {
    filtered: Option<BTreeSet<u32>>,
    /// The nftables rules, and each child's filter options
    nft: Option<String>,
    filters: BTreeMap<u32, String>,
    /// How far each "Only allowed sites" filter's log was read
    logs: BTreeMap<u32, u64>,
    /// The sites refused that each child was told about, and when
    told: BTreeMap<u32, BTreeMap<String, u64>>,
    /// Whether each child account was on screen at the last tick (logged
    /// when it changes)
    on_screen: std::collections::BTreeMap<String, bool>,
    /// The time at the last turn, and whether the clock was set back since
    /// the service started
    clock: Option<i64>,
    clock_set: bool,
    /// Whether an account had rules when the boot menu was last locked or
    /// unlocked
    boot_menu: Option<bool>,
    /// It could not be locked for them, as the check-up says
    menu_open: bool,
    /// The sessions on screen seen saying they are locked, logged once
    /// (until they say they are unlocked)
    lock_checked: BTreeSet<String>,
    /// The accounts with rules that do not exist, and for how many ticks
    missing: BTreeMap<String, u32>,
    /// The accounts past their screen time with only a warning (logged
    /// when it changes)
    over: BTreeSet<String>,
    /// The time used that could not be written in its file (a full disk):
    /// counted on from here until a write works again
    unsaved: BTreeMap<String, Usage>,
    /// The accounts with rules that are administrators (logged once)
    admins: BTreeSet<String>,
    /// The children closed out of Downloads' video tool
    video_tool: parental_video_tool::VideoTool,
}

/// Ticks in a row an account with rules must be missing before its rules
/// are let go (let_go)
const GONE_TICKS: u32 = 2;

impl Applied {
    /// The sessions to lock for real: those on screen that say they are
    /// locked, at every tick while the lock screen runs. A no-op for a
    /// session the lock screen locked. One whose owner only set the
    /// LockedHint, even again right after unlocking, gets the lock screen
    /// within a tick. Each comes with whether it is newly seen, to log it
    /// once. While the lock screen does not run (stopped), the time counts
    /// (see counts) and they are seen anew once it runs again.
    fn sessions_to_lock(&mut self, sessions: &[Session], locker: bool) -> Vec<(String, bool)> {
        let mut ids = Vec::new();
        for session in sessions.iter().filter(|s| s.shown && s.locked) {
            if locker {
                let new = self.lock_checked.insert(session.id.clone());
                ids.push((session.id.clone(), new));
            } else {
                self.lock_checked.remove(&session.id);
            }
        }
        ids
    }

    /// Follows the clock from a turn to the next, `elapsed` seconds later:
    /// one that goes back while the computer runs was set by an
    /// administrator or by network time (a child cannot)
    fn note_clock(&mut self, now: &Now, elapsed: u64) {
        let elapsed = i64::try_from(elapsed).unwrap_or(i64::MAX);
        if self
            .clock
            .is_some_and(|last| now.unix + 60 < last.saturating_add(elapsed))
        {
            println!("The clock was set back: its date is the right one");
            self.clock_set = true;
        }
        self.clock = Some(now.unix);
    }

    /// Locks the boot menu while an account has rules (parental_boot.rs),
    /// at the first turn and when that changes
    fn lock_boot_menu(&mut self, children: bool) {
        if self.boot_menu == Some(children) {
            return;
        }
        self.boot_menu = Some(children);
        self.menu_open = false;
        let change = match parental_boot::to_change(children) {
            Ok(None) => return,
            Ok(Some(change)) => change,
            Err(error) => {
                self.menu_open = children;
                return eprintln!("The boot menu is not locked: {error}");
            }
        };
        let (action, done) = match change {
            Change::Lock => ("lock", "asks for a password to edit an entry"),
            Change::Unlock if children => ("unlock", "is not locked, for another system's entry"),
            Change::Unlock => ("unlock", "is no longer locked: no account has rules"),
        };
        let unit = format!("sterenn-boot-menu@{action}.service");
        let started = run_quiet("systemctl", &["start", &unit]);
        self.menu_open = children && !(started && change == Change::Lock);
        if started {
            println!("The boot menu {done}");
        } else {
            eprintln!("The boot menu stays as it is ({unit} failed)");
        }
    }

    /// Forgets the sessions no longer locked, or gone
    fn forget_locks(&mut self, locked: &BTreeSet<String>) {
        self.lock_checked.retain(|id| locked.contains(id));
    }

    /// Keeps the time used that could not be written for the next turns
    /// (parental_turn.rs). True at the first failure in a row, to log it
    fn note_written(&mut self, user: &str, usage: &Usage, written: bool) -> bool {
        if written {
            self.unsaved.remove(user);
            return false;
        }
        self.unsaved
            .insert(user.to_owned(), usage.clone())
            .is_none()
    }

    /// Counts a tick for an account with rules: true once it has not
    /// existed for GONE_TICKS ticks in a row (`exists`: see account_exists)
    fn gone(&mut self, user: &str, exists: Option<bool>) -> bool {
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
}

fn run() {
    // Before the second thread starts: the environment is only safe to
    // change while nothing else reads it
    system_language();
    std::thread::spawn(|| {
        let _ = std::panic::catch_unwind(watch_apps);
        // It never ends otherwise: the whole service stops, and systemd
        // starts it again (Restart=always), rather than going on without it
        eprintln!("The applications check stopped: starting again");
        std::process::exit(1);
    });
    protect_usage();
    // (the sessions' agents watch its folder from now on)
    sterenn_core::parental_news::tell();
    let mut applied = Applied::default();
    let mut last = Instant::now();
    loop {
        let elapsed = last.elapsed().as_secs();
        last = Instant::now();
        match Now::date() {
            Some(now) => {
                applied.note_clock(&now, elapsed);
                tick(&now, elapsed.min(60), &mut applied);
            }
            None => eprintln!("Could not read the time: no rules applied"),
        }
        parental_asks::wait(TICK);
    }
}

/// The other children do not read a child's screen time, history, rules
/// nor the time given: files written before (open to the accounts outside the children's
/// group) are written again, or given the parents' group
fn protect_usage() {
    use std::os::unix::fs::MetadataExt;
    let Some(group) = gid(ADMINS) else {
        return;
    };
    let open = |path: &Path| {
        std::fs::metadata(path)
            .is_ok_and(|metadata| metadata.gid() != group || metadata.mode() & 0o007 != 0)
    };
    for user in parental_rules::children() {
        if open(&parental_rules::usage_path(&user))
            && let Some(uid) = uid(&user)
            && let Err(error) = write_usage(&user, uid, &Usage::load(&user))
        {
            eprintln!("{user}: could not protect the time used: {error}");
        }
        // In place: a parent may be changing them at this moment
        let rules = parental_rules::config_path(&user);
        if open(&rules)
            && let Some(uid) = uid(&user)
            && let Err(error) = restrict(&rules, group, uid)
        {
            eprintln!("{user}: could not protect the rules: {error}");
        }
        let extra = parental_rules::extra_path(&user);
        if open(&extra)
            && let Some(uid) = uid(&user)
            && let Err(error) = restrict(&extra, group, uid)
        {
            eprintln!("{user}: could not protect the time given: {error}");
        }
        if let Err(error) = parental_days::restrict_history(&user, Some(group)) {
            eprintln!("{user}: could not protect the history: {error}");
        }
    }
}

/// Erases the rules of an account removed (in COSMIC Settings): one made
/// later with the same name must not get them. Those of an account that
/// only another version of the system has are set aside (parental_aside.rs).
fn let_go(user: &str, now: &Now) {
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

fn tick(now: &Now, elapsed: u64, applied: &mut Applied) {
    let mut filtered = Filtered::new();
    let mut locked = BTreeSet::new();
    let mut schooling = BTreeSet::new();
    // The children who may not save videos or download torrents
    // (Downloads), until their rules say they may
    let mut no_videos = BTreeSet::new();
    let mut no_torrents = BTreeSet::new();
    let mut child_uids = BTreeSet::new();
    let children = children();
    for user in parental_rules::children() {
        // Made an administrator since (COSMIC Settings): an adult is never
        // held by rules, which it could remove anyway
        if !children.contains(&user) {
            if applied.admins.insert(user.clone()) {
                println!("{user}: an administrator now, its rules are not applied");
            }
            continue;
        }
        applied.admins.remove(&user);
        let Some(uid) = uid(&user) else {
            if applied.gone(&user, account_exists(&user)) {
                let_go(&user, now);
            }
            continue;
        };
        no_videos.insert(uid);
        no_torrents.insert(uid);
        child_uids.insert(uid);
        let Some(rules) = Rules::load(&user) else {
            continue;
        };
        if rules.videos {
            no_videos.remove(&uid);
        }
        if rules.torrents_allowed() {
            no_torrents.remove(&uid);
        }
        parental_session::missions_seen(&user);
        parental_session::own_flatpaks_seen(&user);
        // With what a parent allowed for today only
        let rules = parental_requests::Requests::load(&user).with_grants(rules, &now.date);
        let mine = sessions(&user);
        let locker = mine.iter().any(|s| s.shown && s.locked) && locker_running(uid);
        for (id, new) in applied.sessions_to_lock(&mine, locker) {
            if new {
                println!("{user}: session {id} says it is locked: locking it");
            }
            if !run_quiet("loginctl", &["lock-session", &id]) {
                eprintln!("{user}: could not lock the session {id}");
            }
        }
        locked.extend(
            mine.iter()
                .filter(|s| s.shown && s.locked)
                .map(|s| s.id.clone()),
        );
        let on_screen = counts(&mine, locker);
        if applied.on_screen.get(&user) != Some(&on_screen) {
            println!(
                "{user}: {} session(s), {}",
                mine.len(),
                match (on_screen, locker) {
                    (true, _) if mine.iter().any(|s| s.shown && s.locked) =>
                        "says it is locked, but no lock screen holds it: counting",
                    (true, _) => "on screen: counting",
                    (false, true) => "locked",
                    (false, false) => "not on screen",
                }
            );
            applied.on_screen.insert(user.clone(), on_screen);
        }

        let extra = parental_rules::load_extra(&user);
        let by_hand = applied.clock_set;
        let turn = parental_turn::turn(
            parental_turn::Seen {
                rules: &rules,
                usage: Usage::load(&user),
                unsaved: applied.unsaved.get(&user),
                extra: &extra,
                on_screen,
                elapsed,
            },
            now,
            || by_hand || clock_set(),
            || parental_session::focused_app(&user),
        );
        let usage = turn.usage;
        // A day ended: the week's days go in the history too, kept a year
        // (parental_days.rs, again each day, so a failure is made up for)
        if turn.rolled
            && let Err(error) =
                parental_days::archive(&user, &usage.history, &now.date, gid(ADMINS))
        {
            eprintln!("{user}: could not save the history: {error}");
        }
        if turn.changed {
            let written = write_usage(&user, uid, &usage);
            if applied.note_written(&user, &usage, written.is_ok())
                && let Err(error) = written
            {
                eprintln!("{user}: could not save the time used in its file, counting on: {error}");
            }
        }

        let verdict = turn.verdict;
        if verdict.over != applied.over.contains(&user) {
            if verdict.over {
                println!("{user}: screen time used up, the session stays open (only a warning)");
                applied.over.insert(user.clone());
            } else {
                applied.over.remove(&user);
            }
        }
        if turn.school {
            schooling.insert(user.clone());
        }
        let rules = if turn.school {
            rules.for_school()
        } else {
            rules
        };
        if rules.filters_web() {
            filtered.insert(uid, (user.clone(), rules.clone(), Ids::of(&user, uid)));
        }
        if let Some(block) = verdict.blocked
            && !mine.is_empty()
        {
            println!(
                "{user}: {}, closing the sessions {}",
                match block {
                    Block::Limit => "screen time used up",
                    Block::Bedtime => "bedtime",
                },
                mine.iter()
                    .map(|s| s.id.as_str())
                    .collect::<Vec<_>>()
                    .join(" ")
            );
            if !run_quiet("loginctl", &["terminate-user", &user]) {
                eprintln!("{user}: could not close the sessions");
            }
        }
    }
    {
        let mut school = SCHOOL.lock().unwrap_or_else(|e| e.into_inner());
        for user in schooling.difference(&school) {
            println!("{user}: screen time used up, only the applications for school");
        }
        for user in school.difference(&schooling) {
            println!("{user}: no longer only the applications for school");
        }
        *school = schooling;
    }
    applied.forget_locks(&locked);
    applied.web_filter(filtered, now);
    applied.video_tool.apply(no_videos);
    parental_torrents::stop(&no_torrents, &child_uids);
    sync_group(&children);
    parental_outbox::tick();
    parental_code_check::date_right(now.unix);
    let told = parental_rules::tell_alive(now, applied.filter_working(), !applied.menu_open);
    if let Err(error) = told {
        eprintln!("Could not tell the check-up that the service runs: {error}");
    }
    applied.lock_boot_menu(!children.is_empty());
}

/// The group of the child accounts, which polkit and D-Bus rules use: no
/// network connections of their own (VPN), no time zone change, no direct
/// systemd-resolved lookups. Its members are the accounts with rules (the
/// helper adds a new child at once, this also removes former ones).
const GROUP: &str = "sterenn-children";

fn sync_group(children: &[String]) {
    let Ok(output) = host::program("getent").args(["group", GROUP]).output() else {
        return;
    };
    if !output.status.success() {
        eprintln!("No {GROUP} group (systemd-sysusers)");
        return;
    }
    let line = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    let members: BTreeSet<&str> = line
        .rsplit(':')
        .next()
        .unwrap_or_default()
        .split(',')
        .filter(|member| !member.is_empty())
        .collect();
    for child in children {
        if !members.contains(child.as_str())
            && uid(child).is_some()
            && run_quiet("gpasswd", &["-a", child, GROUP])
        {
            println!("{child}: added to {GROUP}");
        }
    }
    for member in members {
        if !children.iter().any(|child| child == member)
            && run_quiet("gpasswd", &["-d", member, GROUP])
        {
            println!("{member}: removed from {GROUP}");
        }
    }
}

/// The language of the system (/etc/locale.conf), for the login check: PAM
/// modules do not get the greeter's
fn system_language() {
    if let Some(lang) = language_to_set() {
        // SAFETY: every caller is still single-threaded (run() calls this
        // before it starts the applications thread), and no translation
        // was read
        unsafe { std::env::set_var("LANG", lang) };
    }
}

/// The system's language, when the program was given none
fn language_to_set() -> Option<String> {
    if host::env("LANG").is_some() {
        return None;
    }
    std::fs::read_to_string(host::file("/etc/locale.conf"))
        .unwrap_or_default()
        .lines()
        .find_map(|line| {
            line.strip_prefix("LANG=")
                .map(|value| value.trim_matches('"').to_owned())
        })
}

/// The message of a login without a desktop (a text console), when the
/// child may use no terminal: its shell would run any program
fn no_terminal(user: &str) -> Option<String> {
    let rules = Rules::load(user)?;
    let rules = parental_requests::with_grants_now(user, rules);
    let allowed = !rules.apps_enabled
        || parental_apps::installed("")
            .iter()
            .any(|app| app.is_terminal() && rules.allowed_apps.contains(&app.id));
    (!allowed).then(|| tr("No terminal is allowed on this account. Ask a parent.").to_owned())
}

/// The message shown on the login screen, when the rules refuse the login
fn refusal(user: &str) -> Option<String> {
    let rules = Rules::load(user)?;
    let now = Now::date()?;
    let usage = Usage::load(user);
    let extra = parental_rules::load_extra(user);
    let verdict = parental_rules::verdict(&rules, usage.used_today(&now), &extra, &now);
    let block = verdict.blocked?;
    Some(refusal_message(block, verdict.back_at.unwrap_or(0)))
}

/// Why the login is refused, and when the child can log in again (`back`,
/// in minutes after midnight, 0 after a day's limit: any time tomorrow)
fn refusal_message(block: Block, back: u32) -> String {
    match block {
        Block::Bedtime => format!(
            "{}\n{}",
            tr("It is bedtime."),
            tr("You can log in again at {}.").replacen("{}", &parental_rules::clock(back), 1)
        ),
        Block::Limit if back == 0 => format!(
            "{}\n{}",
            tr("Screen time is over for today."),
            tr("You can log in again tomorrow.")
        ),
        Block::Limit => format!(
            "{}\n{}",
            tr("Screen time is over for today."),
            tr("You can log in again tomorrow at {}.").replacen(
                "{}",
                &parental_rules::clock(back),
                1
            )
        ),
    }
}

fn login_check() -> i32 {
    let Some(user) = host::env("PAM_USER") else {
        return 0;
    };
    system_language();
    if admins().contains(&user) {
        return 0;
    }
    let text = host::env("PAM_SERVICE").is_some_and(|service| is_text_login(&service));
    // stderr goes to the journal of the login screen
    match refusal(&user).or_else(|| text.then(|| no_terminal(&user)).flatten()) {
        Some(message) => {
            eprintln!("sterenn-parental-daemon: login refused for {user}");
            println!("{message}");
            1
        }
        None => {
            if Rules::load(&user).is_some() {
                eprintln!("sterenn-parental-daemon: login allowed for {user}");
            }
            0
        }
    }
}

/// `forget <user>`: 0 once nothing is kept about the account any more
fn forget(user: Option<&String>) -> i32 {
    let Some(user) = user.filter(|user| parental_rules::valid_user(user)) else {
        eprintln!("Usage: sterenn-parental-daemon forget <user>");
        return 2;
    };
    match parental_rules::forget(user) {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("The rules of {user} could not be erased: {error}");
            1
        }
    }
}

fn status() -> i32 {
    let Some(now) = Now::date() else {
        eprintln!("Could not read the time");
        return 1;
    };
    for line in status_lines(&now) {
        println!("{line}");
    }
    0
}

/// What `status` prints, two or three lines a child
fn status_lines(now: &Now) -> Vec<String> {
    let mut lines = Vec::new();
    for user in parental_rules::children() {
        let Some(rules) = Rules::load(&user) else {
            continue;
        };
        let usage = Usage::load(&user);
        let extra = parental_rules::load_extra(&user);
        let verdict = parental_rules::verdict(&rules, usage.used_today(now), &extra, now);
        lines.push(format!(
            "{user}: used {}s, allowed {}, remaining {}, blocked {}, web filter {}",
            usage.used_today(now),
            verdict
                .allowed_today
                .map_or("unlimited".to_owned(), |s| format!("{s}s")),
            verdict
                .remaining
                .map_or("unlimited".to_owned(), |s| format!("{s}s")),
            match verdict.blocked {
                Some(Block::Limit) => "limit",
                Some(Block::Bedtime) => "bedtime",
                None if verdict.school => "no (only the applications for school)",
                None if verdict.over => "no (only a warning)",
                None => "no",
            },
            if rules.web_filter { "on" } else { "off" },
        ));
        if rules.filters_web() {
            lines.push(format!(
                "{user}: sites: {} blocked, social networks {}, {} filter exception(s), {} allowed, only allowed sites {}",
                rules.blocked_sites.len(),
                if rules.block_social {
                    "blocked"
                } else {
                    "not blocked"
                },
                rules.exception_sites.len(),
                rules.allowed_sites.len(),
                if rules.only_allowed { "on" } else { "off" },
            ));
        }
        if rules.apps_enabled {
            lines.push(format!(
                "{user}: applications validated by a parent: {}",
                rules.allowed_apps.len()
            ));
        }
    }
    lines
}

#[cfg(test)]
#[path = "parental_daemon_tests.rs"]
mod tests;
