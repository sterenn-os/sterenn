// Sterenn OS parental controls: the service that applies the rules of the
// child accounts (parental_rules.rs), as root. docs/architecture.md says
// what it does; each part is explained where it is written.
//
//   sterenn-parental-daemon run            the service
//   sterenn-parental-daemon login-check    the login screen's check (PAM)
//   sterenn-parental-daemon refusal        the login screen's message
//   sterenn-parental-daemon status         what the rules allow now (tests)
//   sterenn-parental-daemon forget <user>  erases all it keeps about an account
//   sterenn-parental-daemon code-set | code-check <user> | password-check <user> <parent>
//   sterenn-parental-daemon code-waits     when a code or a password can be typed again
//   sterenn-parental-daemon ask | answer ...  a child's requests (parental_asks.rs)

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

mod exec_events;
mod parental_asks;
mod parental_code_check;
mod parental_lock;
mod parental_session;
mod parental_torrents;
mod parental_turn;
mod parental_video_tool;
mod parental_watch;
mod parental_web_filter;
// (sterenn_core, core.rs: no libcosmic in this program, which runs as root)
use parental_lock::locker_running;
use parental_watch::watch_apps;
use parental_web_filter::Filtered;
use sterenn_core::i18n::{self, tr};
use sterenn_core::parental_apps;
use sterenn_core::parental_days;
use sterenn_core::parental_ids::{self, Ids};
use sterenn_core::parental_requests;
use sterenn_core::parental_rules::{self, Block, Now, Rules, Usage};
use sterenn_core::parental_sites::{self, TABLE};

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
    match args.first().map(String::as_str) {
        Some("run") => run(),
        Some("login-check") => std::process::exit(login_check()),
        Some("status") => status(),
        Some("forget") => std::process::exit(forget(args.get(1))),
        Some("code-set") => std::process::exit(parental_code_check::set()),
        Some("code-check") => std::process::exit(parental_code_check::check(args.get(1))),
        Some("password-check") => std::process::exit(parental_code_check::check_password(
            args.get(1),
            args.get(2),
        )),
        Some("code-waits") => std::process::exit(parental_code_check::waits()),
        Some("ask") => std::process::exit(parental_asks::ask(&args[1..])),
        Some("answer") => std::process::exit(parental_asks::answer(&args[1..])),
        Some("refusal") => {
            // The login screen's message when the check gives no reason
            system_language();
            println!(
                "{}",
                tr("Parental controls do not allow logging in now. Ask a parent.")
            );
        }
        _ => {
            eprintln!(
                "Usage: sterenn-parental-daemon run | login-check | refusal | status | forget <user> | code-set | code-check <user> | password-check <user> <parent> | code-waits | ask | answer"
            );
            std::process::exit(2);
        }
    }
}

/// The user id of an account
fn uid(user: &str) -> Option<u32> {
    let output = Command::new("id").args(["-u", user]).output().ok()?;
    String::from_utf8_lossy(&output.stdout).trim().parse().ok()
}

/// One login session (loginctl)
struct Session {
    id: String,
    /// The session on screen (the active session of its seat), locked or not
    shown: bool,
    /// What the session says (logind's LockedHint): the lock screen sets
    /// it, but so can any program of the session's owner
    locked: bool,
}

/// Whether an account's screen time counts now: one of its sessions is on
/// screen and not locked, or says it is locked while no lock screen runs
/// (a child can set the LockedHint itself, and stop the lock screen)
fn counts(sessions: &[Session], locker: bool) -> bool {
    sessions.iter().any(|s| s.shown && (!s.locked || !locker))
}

/// The login sessions of an account (none when it is not logged in)
fn sessions(user: &str) -> Vec<Session> {
    let Ok(output) = Command::new("loginctl")
        .args(["show-user", user, "-p", "Sessions", "--value"])
        .output()
    else {
        return Vec::new();
    };
    String::from_utf8_lossy(&output.stdout)
        .split_whitespace()
        .filter_map(|id| {
            let props = Command::new("loginctl")
                .args([
                    "show-session",
                    id,
                    "-p",
                    "State",
                    "-p",
                    "LockedHint",
                    "-p",
                    "Class",
                ])
                .output()
                .ok()?;
            Some(session(id, &String::from_utf8_lossy(&props.stdout)))
        })
        .collect()
}

/// A session from its State, LockedHint and Class (loginctl show-session):
/// on screen when it is its seat's active session and a user's (not one
/// left open behind another account's, "Switch user", nor the login
/// screen's own), locked or not
fn session(id: &str, props: &str) -> Session {
    let prop = |name: &str| {
        props
            .lines()
            .find_map(|line| line.strip_prefix(name)?.strip_prefix('='))
            .unwrap_or_default()
    };
    Session {
        id: id.to_owned(),
        shown: prop("State") == "active" && prop("Class").starts_with("user"),
        locked: prop("LockedHint") == "yes",
    }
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

/// The administrators (group wheel); none when that cannot be read, so that
/// the rules still apply
fn admins() -> BTreeSet<String> {
    Command::new("getent")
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

/// Whether network time set the clock (asked only when the date went back,
/// see Usage::roll)
fn clock_set() -> bool {
    Command::new("timedatectl")
        .args(["show", "-p", "NTPSynchronized", "--value"])
        .output()
        .is_ok_and(|output| output.stdout.trim_ascii() == b"yes")
}

/// Whether an account exists; None when that could not be found out
/// (getent's status 2 alone says there is no such account)
fn account_exists(user: &str) -> Option<bool> {
    let status = Command::new("getent")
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
    let output = Command::new("getent")
        .args(["group", group])
        .output()
        .ok()?;
    String::from_utf8_lossy(&output.stdout)
        .split(':')
        .nth(2)?
        .parse()
        .ok()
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
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    // Named after the whole name: the applications' thread may write
    // another file of the same account meanwhile
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = std::path::PathBuf::from(tmp);
    let _ = std::fs::remove_file(&tmp);
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(mode)
        .open(&tmp)?
        .write_all(text.as_bytes())?;
    std::os::unix::fs::chown(&tmp, Some(0), gid(group))?;
    if let Some(uid) = reader
        && !run_quiet(
            "setfacl",
            &["-m", &format!("u:{uid}:r"), &tmp.to_string_lossy()],
        )
    {
        // No ACLs on this file system: the account must still read the file
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o644))?;
    }
    std::fs::rename(tmp, path)
}

/// Gives a file the rights of write_for, in place. Without ACLs the
/// account could no longer read it: it stays as it is.
fn restrict(path: &Path, group: u32, reader: u32) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    if !run_quiet(
        "setfacl",
        &["-m", &format!("u:{reader}:r"), &path.to_string_lossy()],
    ) {
        return Ok(());
    }
    std::os::unix::fs::chown(path, Some(0), Some(group))?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o640))
}

/// The administrators' group: the parents
const ADMINS: &str = "wheel";

/// Writes a file readable by root and the parents only
fn write_private(path: &Path, text: &str) -> std::io::Result<()> {
    write_for(path, text, 0o640, ADMINS, None)
}

/// Writes the time a child used: readable by the child and by the parents
/// only. Rights are given, not taken from the children's group: a process
/// can leave its groups behind (in a container), not join one.
fn write_usage(user: &str, uid: u32, usage: &Usage) -> std::io::Result<()> {
    write_for(
        &parental_rules::usage_path(user),
        &usage.to_json(),
        0o640,
        ADMINS,
        Some(uid),
    )
}

fn run_quiet(program: &str, args: &[&str]) -> bool {
    Command::new(program)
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
    /// The sessions on screen seen saying they are locked, logged once
    /// (until they say they are unlocked)
    lock_checked: BTreeSet<String>,
    /// The accounts with rules that do not exist, and for how many ticks
    missing: BTreeMap<String, u32>,
    /// The accounts past their screen time with only a warning (logged
    /// when it changes)
    over: BTreeSet<String>,
    /// The time used that could not be written (a full disk): counted on
    /// from here until a write works again
    unsaved: BTreeMap<String, Usage>,
    /// The accounts with rules that are administrators (logged once)
    admins: BTreeSet<String>,
    /// The children closed out of Downloads' video tool
    video_tool: parental_video_tool::VideoTool,
}

/// Ticks in a row an account with rules must be missing before its rules
/// are erased
const GONE_TICKS: u32 = 2;

impl Applied {
    /// The sessions to lock for real: those on screen that say they are
    /// locked, at every tick while the lock screen runs. A no-op for a
    /// session the lock screen locked; one whose owner only set the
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

    /// Forgets the sessions no longer locked, or gone
    fn forget_locks(&mut self, locked: &BTreeSet<String>) {
        self.lock_checked.retain(|id| locked.contains(id));
    }

    /// Keeps the time used that could not be written for the next turns
    /// (parental_turn.rs); true at the first failure in a row, to log it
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
        let elapsed = last.elapsed().as_secs().min(60);
        last = Instant::now();
        match Now::read() {
            Some(now) => tick(&now, elapsed, &mut applied),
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
            // An account deleted in COSMIC Settings: an account made later
            // with the same name must not get its rules
            if applied.gone(&user, account_exists(&user)) {
                match parental_rules::forget(&user) {
                    Ok(()) => println!("{user}: no such account any more, its rules are erased"),
                    Err(error) => eprintln!("{user}: could not erase its rules: {error}"),
                }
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
                        "says it is locked, but no lock screen runs: counting",
                    (true, _) => "on screen: counting",
                    (false, true) => "locked",
                    (false, false) => "not on screen",
                }
            );
            applied.on_screen.insert(user.clone(), on_screen);
        }

        let extra = parental_rules::load_extra(&user);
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
            clock_set,
            || parental_session::focused_app(&user),
        );
        let usage = turn.usage;
        // A day ended: the week's days go in the history too, kept a year
        // (parental_days.rs; again each day, so a failure is made up for)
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
                eprintln!("{user}: could not save the time used, counting on in memory: {error}");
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
    if let Err(error) = parental_rules::tell_alive(now, applied.filter_working()) {
        eprintln!("Could not tell the check-up that the service runs: {error}");
    }
}

/// The group of the child accounts, which polkit and D-Bus rules use: no
/// network connections of their own (VPN), no time zone change, no direct
/// systemd-resolved lookups. Its members are the accounts with rules (the
/// helper adds a new child at once; this also removes former ones).
const GROUP: &str = "sterenn-children";

fn sync_group(children: &[String]) {
    let Ok(output) = Command::new("getent").args(["group", GROUP]).output() else {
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
    if std::env::var_os("LANG").is_some() {
        return;
    }
    let lang = std::fs::read_to_string("/etc/locale.conf")
        .unwrap_or_default()
        .lines()
        .find_map(|line| {
            line.strip_prefix("LANG=")
                .map(|value| value.trim_matches('"').to_owned())
        });
    if let Some(lang) = lang {
        // SAFETY: every caller is still single-threaded (run() calls this
        // before it starts the applications thread), and no translation
        // was read
        unsafe { std::env::set_var("LANG", lang) };
    }
}

/// The message shown on the login screen, when the rules refuse the login
fn refusal(user: &str) -> Option<String> {
    let rules = Rules::load(user)?;
    let now = Now::read()?;
    let usage = Usage::load(user);
    let extra = parental_rules::load_extra(user);
    let verdict = parental_rules::verdict(&rules, usage.used_today(&now), &extra, &now);
    let block = verdict.blocked?;
    Some(refusal_message(block, verdict.back_at.unwrap_or(0)))
}

/// Why the login is refused, and when the child can log in again (`back`,
/// in minutes after midnight; 0 after a day's limit: any time tomorrow)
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
    let Ok(user) = std::env::var("PAM_USER") else {
        return 0;
    };
    system_language();
    if admins().contains(&user) {
        return 0;
    }
    // stderr goes to the journal of the login screen
    match refusal(&user) {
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

fn status() {
    let Some(now) = Now::read() else {
        eprintln!("Could not read the time");
        std::process::exit(1);
    };
    for user in parental_rules::children() {
        let Some(rules) = Rules::load(&user) else {
            continue;
        };
        let usage = Usage::load(&user);
        let extra = parental_rules::load_extra(&user);
        let verdict = parental_rules::verdict(&rules, usage.used_today(&now), &extra, &now);
        println!(
            "{user}: used {}s, allowed {}, remaining {}, blocked {}, web filter {}",
            usage.used_today(&now),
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
        );
        if rules.filters_web() {
            println!(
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
            );
        }
        if rules.apps_enabled {
            println!(
                "{user}: applications validated by a parent: {}",
                rules.allowed_apps.len()
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Screen time only counts for the session on screen, not locked by
    /// the lock screen
    #[test]
    fn counts_only_the_session_on_screen() {
        let props = |state: &str, locked: &str, class: &str| {
            format!("State={state}\nLockedHint={locked}\nClass={class}\n")
        };
        let on_screen = |props: &str| counts(&[session("2", props)], true);
        assert!(on_screen(&props("active", "no", "user")));
        // Whatever order loginctl prints them in
        assert!(on_screen("Class=user\nLockedHint=no\nState=active\n"));
        // Locked: the lock screen is up
        assert!(!on_screen(&props("active", "yes", "user")));
        // Behind another account's session ("Switch user"), or ending
        assert!(!on_screen(&props("online", "no", "user")));
        assert!(!on_screen(&props("closing", "no", "user")));
        // The login screen's own session, or a background one
        assert!(!on_screen(&props("active", "no", "greeter")));
        assert!(!on_screen(&props("active", "no", "manager")));
        assert!(!on_screen(&props("active", "no", "background")));
        // Nothing read (the session just ended): not on screen
        assert!(!on_screen(""));
        // A property is found by its whole name
        assert!(!on_screen("StateX=active\nLockedHint=no\nClass=user\n"));
    }

    /// The login screen always says why a login is refused, and when the
    /// child can come back
    #[test]
    fn says_why_and_until_when_a_login_is_refused() {
        if i18n::language().is_some() {
            return;
        }
        assert_eq!(
            refusal_message(Block::Bedtime, 7 * 60),
            "It is bedtime.\nYou can log in again at 07:00."
        );
        assert_eq!(
            refusal_message(Block::Limit, 0),
            "Screen time is over for today.\nYou can log in again tomorrow."
        );
        // Tomorrow starts in bedtime hours
        assert_eq!(
            refusal_message(Block::Limit, 6 * 60 + 30),
            "Screen time is over for today.\nYou can log in again tomorrow at 06:30."
        );
    }

    /// A session, on screen or not, locked or not
    fn test_session(shown: bool, locked: bool) -> Session {
        Session {
            id: "2".to_owned(),
            shown,
            locked,
        }
    }

    #[test]
    fn screen_time_counts() {
        // On screen, unlocked: counts, whether the lock screen runs or not
        assert!(counts(&[test_session(true, false)], true));
        assert!(counts(&[test_session(true, false)], false));
        // Locked by the lock screen: does not count
        assert!(!counts(&[test_session(true, true)], true));
        // Says it is locked, but no lock screen runs: counts
        assert!(counts(&[test_session(true, true)], false));
        // Not on screen (another console, another account's turn)
        assert!(!counts(&[test_session(false, false)], true));
        assert!(!counts(&[test_session(false, true)], false));
        assert!(!counts(&[], false));
        // One of two sessions on screen
        assert!(counts(
            &[test_session(false, false), test_session(true, false)],
            true
        ));
    }

    #[test]
    fn keeps_the_time_used_while_it_cannot_be_written() {
        let mut applied = Applied::default();
        let mut usage = Usage::default();
        usage.today.seconds = 600;
        // The first failure is told, the next ones not; the last time kept
        assert!(applied.note_written("lea", &usage, false));
        usage.today.seconds = 630;
        assert!(!applied.note_written("lea", &usage, false));
        assert_eq!(
            applied.unsaved.get("lea").map(|u| u.today.seconds),
            Some(630)
        );
        // Written again: nothing kept, and a new failure is told
        assert!(!applied.note_written("lea", &usage, true));
        assert!(applied.unsaved.is_empty());
        assert!(applied.note_written("lea", &usage, false));
    }

    /// The rules of an account are erased only once it is known not to
    /// exist, two ticks in a row
    #[test]
    fn erases_the_rules_of_a_deleted_account_only() {
        let mut applied = Applied::default();
        assert!(!applied.gone("lea", Some(false)));
        assert!(applied.gone("lea", Some(false)));
        // Counted from zero again after that
        assert!(!applied.gone("lea", Some(false)));
        // The account is there again, or nothing is known: not counted
        assert!(!applied.gone("lea", Some(true)));
        assert!(!applied.gone("lea", Some(false)));
        assert!(!applied.gone("lea", None));
        assert!(!applied.gone("lea", Some(false)));
        // Each account is counted apart
        assert!(!applied.gone("tom", Some(false)));
        assert!(applied.gone("lea", Some(false)));
    }

    /// A session that says it is locked is locked for real at every tick
    /// while its lock screen runs (logged once per lock), and seen anew once
    /// its lock screen runs again after being stopped
    #[test]
    fn locks_for_real_while_the_lock_screen_runs() {
        let mut applied = Applied::default();
        let locked = [test_session(true, true)];
        let first = ("2".to_owned(), true);
        let again = ("2".to_owned(), false);
        assert_eq!(applied.sessions_to_lock(&locked, true), vec![first.clone()]);
        // Still saying it is locked, even if it was unlocked and said so
        // again between two ticks: asked again
        assert_eq!(applied.sessions_to_lock(&locked, true), vec![again.clone()]);
        assert_eq!(applied.sessions_to_lock(&locked, true), vec![again]);
        // The lock screen stopped, then running again
        assert!(applied.sessions_to_lock(&locked, false).is_empty());
        assert_eq!(applied.sessions_to_lock(&locked, true), vec![first.clone()]);
        // Unlocked, then locked again
        applied.forget_locks(&BTreeSet::new());
        assert_eq!(applied.sessions_to_lock(&locked, true), vec![first]);
        // Not on screen, or not locked
        let mut applied = Applied::default();
        let others = [test_session(false, true), test_session(true, false)];
        assert!(applied.sessions_to_lock(&others, true).is_empty());
    }
}
