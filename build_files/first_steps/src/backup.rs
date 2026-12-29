// The family backup, as root: the files of every account and the Family
// folder copied with restic to a USB drive, each time it is plugged in and
// once a day while it stays. docs/architecture.md says what starts what.
//
//   sterenn-backup run      a copy, if the chosen drive is plugged in
//   sterenn-backup due      whether a day passed since the last copy
//   sterenn-backup ended    after a copy: where it stands, if it stopped
//   sterenn-backup closed UID   after a copy opened in Files was closed
//
// Control Center asks for the rest through pkexec (one polkit action
// each, io.github.sterenn_os.backup.policy). Each argument is checked again
// here: sizes, set-up, who, password, now, stop, renew, dates, open, close.

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

mod alone;
mod backup_copy;
mod backup_disk;
mod backup_restore;
use sterenn_core::backup_files::{
    self, Config, DIR, DISKS, FAMILY, FAMILY_FOLDER, OTHERS, PASSWORD, State, valid_disk,
    valid_user,
};
use sterenn_core::{host, state_files};

/// What the window is told when the drive has no room for the first copy
/// (the bytes it needs on the output), when it already holds a copy with
/// another password, and when it is not plugged in
const NO_ROOM: u8 = 23;
const OTHER_PASSWORD: u8 = 24;
const NOT_PLUGGED: u8 = 30;
/// A copy the caller may not open
const NOT_YOURS: u8 = 31;

const USAGE: &str = "Usage: sterenn-backup run | due | ended | closed UID | sizes \
    | set-up DISK password|no-password family|no-family [LEFT-OUT-USER...] \
    | who family|no-family [LEFT-OUT-USER...] | password | now | stop | renew \
    | dates WHO | open WHO ID | close";

unsafe extern "C" {
    fn umask(mask: u32) -> u32;
}

fn main() -> ExitCode {
    // (pkexec keeps the one of the account that asks)
    // SAFETY: umask() takes a plain number and always succeeds
    unsafe { umask(0o022) };
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    ExitCode::from(command(&args))
}

/// What a request does, and what it exits with
fn command(args: &[&str]) -> u8 {
    match ask(args, allowed) {
        Ask::Run => backup_copy::run(),
        Ask::Due => u8::from(!backup_copy::due()),
        Ask::Ended => backup_copy::ended(),
        Ask::Closed(uid) => uid.parse().map_or(2, backup_restore::closed),
        Ask::Sizes => sizes(&mut std::io::stdout()),
        Ask::SetUp {
            disk,
            protected,
            family,
            left_out,
        } => backup_disk::set_up(disk, protected, family, left_out),
        Ask::Who { family, left_out } => who(family, left_out),
        Ask::Password => password(&mut std::io::stdout()),
        Ask::Now => start_copy(),
        Ask::Stop => stop(),
        Ask::Renew => backup_disk::renew(caller().1),
        Ask::Dates(who) => backup_restore::dates(who),
        Ask::Open(who, id) => backup_restore::open(who, id),
        Ask::NotYours => NOT_YOURS,
        Ask::Close => backup_restore::close(caller().1),
        Ask::Usage => usage(),
    }
}

/// A request, its arguments checked
#[derive(Debug, PartialEq)]
enum Ask<'a> {
    Run,
    Due,
    Ended,
    Closed(&'a str),
    Sizes,
    SetUp {
        disk: &'a str,
        protected: bool,
        family: bool,
        left_out: &'a [&'a str],
    },
    Who {
        family: bool,
        left_out: &'a [&'a str],
    },
    Password,
    Now,
    Stop,
    Renew,
    Dates(&'a str),
    Open(&'a str, &'a str),
    /// Dates or open, for copies the caller may not open
    NotYours,
    Close,
    Usage,
}

/// What the arguments ask. `allowed` says whose copies the caller may open
fn ask<'a>(args: &'a [&'a str], allowed: impl Fn(&str) -> bool) -> Ask<'a> {
    match *args {
        ["run"] => Ask::Run,
        ["due"] => Ask::Due,
        ["ended"] => Ask::Ended,
        ["closed", uid] => Ask::Closed(uid),
        ["sizes"] => Ask::Sizes,
        ["set-up", disk, password, family, ref left_out @ ..]
            if matches!(password, "password" | "no-password")
                && matches!(family, "family" | "no-family")
                && valid_disk(disk)
                && left_out.iter().all(|user| valid_user(user)) =>
        {
            Ask::SetUp {
                disk,
                protected: password == "password",
                family: family == "family",
                left_out,
            }
        }
        ["who", family, ref left_out @ ..]
            if matches!(family, "family" | "no-family")
                && left_out.iter().all(|user| valid_user(user)) =>
        {
            Ask::Who {
                family: family == "family",
                left_out,
            }
        }
        ["password"] => Ask::Password,
        ["now"] => Ask::Now,
        ["stop"] => Ask::Stop,
        ["renew"] => Ask::Renew,
        ["dates", who] if allowed(who) => Ask::Dates(who),
        ["open", who, id] if allowed(who) && valid_id(id) => Ask::Open(who, id),
        ["dates" | "open", ..] => Ask::NotYours,
        ["close"] => Ask::Close,
        _ => Ask::Usage,
    }
}

fn usage() -> u8 {
    eprintln!("{USAGE}");
    2
}

/// A snapshot's id as restic writes it, short or long
fn valid_id(id: &str) -> bool {
    (8..=64).contains(&id.len()) && id.chars().all(|c| c.is_ascii_hexdigit())
}

pub(crate) fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |now| now.as_secs())
}

/// The copy under way stopped, if there is one
pub(crate) fn stop() -> u8 {
    // (what `ended` reads: a copy stopped on purpose)
    let _ = std::fs::create_dir_all(host::file(backup_copy::RUN));
    let _ = std::fs::write(host::file(backup_copy::STOPPING), "");
    systemctl(&["stop", "sterenn-backup.service"])
}

pub(crate) fn systemctl(args: &[&str]) -> u8 {
    match host::program("systemctl").args(args).status() {
        Ok(status) if status.success() => 0,
        _ => 1,
    }
}

/// How long a copy asked for has to say that it is under way
const UNDER_WAY_WITHIN: Duration = Duration::from_secs(2);

/// A copy now. Done once it is under way, for the window that asked to show
/// it (its service checks a few things first)
pub(crate) fn start_copy() -> u8 {
    let code = systemctl(&["start", "--no-block", "sterenn-backup.service"]);
    let asked = Instant::now();
    while code == 0 && !state().copying && asked.elapsed() < UNDER_WAY_WITHIN {
        std::thread::sleep(Duration::from_millis(20));
    }
    code
}

/// The accounts of people, with their uid and home
pub(crate) fn people() -> Vec<(String, u32, PathBuf)> {
    let passwd = host::program("getent")
        .arg("passwd")
        .output()
        .map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
        .unwrap_or_default();
    backup_files::people(&passwd)
        .into_iter()
        .map(|(user, uid, home)| (user, uid, host::file(&home.to_string_lossy())))
        .collect()
}

/// The members of a group
fn members(group: &str) -> Vec<String> {
    host::program("getent")
        .args(["group", group])
        .output()
        .map(|output| group_members(&String::from_utf8_lossy(&output.stdout)))
        .unwrap_or_default()
}

/// The members on a group's line ("wheel:x:10:marie,paul")
fn group_members(line: &str) -> Vec<String> {
    line.trim()
        .split(':')
        .nth(3)
        .unwrap_or_default()
        .split(',')
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Who asked through pkexec: their user name and uid (root when run
/// without pkexec)
fn caller() -> (String, u32) {
    let uid: u32 = host::env("PKEXEC_UID")
        .and_then(|uid| uid.parse().ok())
        .unwrap_or(0);
    (name_of(uid, &people()), uid)
}

/// The user name of `uid` among the accounts (root when none has it)
fn name_of(uid: u32, people: &[(String, u32, PathBuf)]) -> String {
    people
        .iter()
        .find(|(_, id, _)| *id == uid)
        .map_or_else(|| "root".to_owned(), |(user, ..)| user.clone())
}

/// Whether the caller may open these copies
fn allowed(who: &str) -> bool {
    let (user, uid) = caller();
    let accounts: Vec<String> = people().into_iter().map(|(account, ..)| account).collect();
    let groups = Groups {
        admins: members("wheel"),
        children: members("sterenn-children"),
    };
    may_open(&user, uid, who, &groups, &accounts)
}

/// The administrators and the children
struct Groups {
    admins: Vec<String>,
    children: Vec<String>,
}

/// Whether `user` may open the copies of `who`: an administrator (or root)
/// everyone's, the other copies of the drive included, another adult their
/// own and the Family folder's, a child none
fn may_open(user: &str, uid: u32, who: &str, groups: &Groups, accounts: &[String]) -> bool {
    if uid == 0 || groups.admins.iter().any(|admin| admin == user) {
        return who == FAMILY || who == OTHERS || accounts.iter().any(|account| account == who);
    }
    !groups.children.iter().any(|child| child == user) && (who == FAMILY || who == user)
}

/// This computer's name in its copies: its host name and the start of its
/// machine id (installed again, it is another computer)
pub(crate) fn computer() -> String {
    let read = |path: &str| std::fs::read_to_string(host::file(path)).unwrap_or_default();
    let name: String = read("/proc/sys/kernel/hostname")
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.'))
        .take(60)
        .collect();
    let name = name.trim_start_matches('-');
    let id: String = read("/etc/machine-id")
        .chars()
        .filter(char::is_ascii_hexdigit)
        .take(6)
        .collect();
    format!("{}_{id}", if name.is_empty() { "computer" } else { name })
}

/// The accounts and the Family folder, with their size as a copy would
/// take them: "<user> <bytes>" on a line, then "family-folder <bytes>"
fn sizes(out: &mut impl std::io::Write) -> u8 {
    let _ = out.write_all(size_lines().as_bytes());
    0
}

/// The copies' password, on a line, for the window that shows it
fn password(out: &mut impl std::io::Write) -> u8 {
    match std::fs::read_to_string(host::file(PASSWORD)) {
        Ok(password) => {
            let _ = out.write_all(format!("{password}\n").as_bytes());
            0
        }
        Err(_) => 1,
    }
}

fn size_lines() -> String {
    let mut lines: String = people()
        .into_iter()
        .map(|(user, _, home)| format!("{user} {}\n", backup_copy::measure(&home)))
        .collect();
    let family = host::file(FAMILY_FOLDER);
    if family.is_dir() {
        lines += &format!("{FAMILY} {}\n", backup_copy::measure(&family));
    }
    lines
}

/// Writes the set-up, with what a newer version of the system added to it
pub(crate) fn save_config(config: &Config) -> bool {
    let text = state_files::with_unknown_keys(&host::file(backup_files::CONFIG), config.to_json());
    write(backup_files::CONFIG, text.to_string().as_bytes(), 0o644)
}

/// Who is in the copy, changed
fn who(family: bool, left_out: &[&str]) -> u8 {
    let Some(mut config) = config() else {
        eprintln!("The family backup is not set up");
        return 1;
    };
    config.family = family;
    config.left_out = left_out.iter().map(|user| (*user).to_owned()).collect();
    if save_config(&config) { 0 } else { 1 }
}

/// A file of the backup's folder, written whole (a reader never sees half
/// of it, and a power cut leaves the old one or the new), with its mode
pub(crate) fn write(path: &str, contents: &[u8], mode: u32) -> bool {
    write_in(&host::file(DIR), &host::file(path), contents, mode)
}

/// The same, the backup's folder being `dir`
fn write_in(dir: &Path, path: &Path, contents: &[u8], mode: u32) -> bool {
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let mut new = path.as_os_str().to_owned();
    new.push(".new");
    let written = std::fs::create_dir_all(dir).is_ok()
        && std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o755)).is_ok()
        && {
            let _ = std::fs::remove_file(&new);
            std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(mode)
                .open(&new)
                .and_then(|mut file| {
                    std::io::Write::write_all(&mut file, contents)?;
                    file.sync_all()
                })
                .is_ok()
        }
        && std::fs::rename(&new, path).is_ok();
    if !written {
        eprintln!("Could not write {}", path.display());
    }
    written
}

/// The chosen drive, while it is plugged in
pub(crate) fn device(disk: &str) -> PathBuf {
    backup_files::disk_path(disk)
}

/// The backup's set-up (None: not set up, or its file is damaged)
pub(crate) fn config() -> Option<Config> {
    Config::load()
}

/// Where the copy stands (nothing copied yet when unreadable)
pub(crate) fn state() -> State {
    State::load()
}

/// Where the copy stands, written for the windows
pub(crate) fn save(state: &State) {
    write(backup_files::STATE, state.to_json().as_bytes(), 0o644);
}

/// The chosen drive, for the udev rule: only its marker
pub(crate) fn mark_disk(disk: &str) -> bool {
    let disks = host::file(DISKS);
    let _ = std::fs::remove_dir_all(&disks);
    std::fs::create_dir_all(&disks).is_ok() && std::fs::write(disks.join(disk), "").is_ok()
}

/// The password typed in the window, from the standard input
pub(crate) fn read_password() -> Option<String> {
    let password = host::input()?;
    let password = password.trim_end_matches('\n').to_owned();
    (!password.is_empty()).then_some(password)
}

/// restic, on the copies of a drive mounted at `disk`
pub(crate) fn restic(disk: &Path, config: &Config) -> Command {
    restic_with(
        disk,
        config.protected.then(|| host::file(PASSWORD)).as_deref(),
    )
}

/// restic, its password in this file (None: copies without one)
pub(crate) fn restic_with(disk: &Path, password: Option<&Path>) -> Command {
    let mut command = host::program("restic");
    command
        .env_clear()
        .env("PATH", "/usr/bin:/usr/sbin")
        .env("HOME", "/root")
        .env("LANG", "C.UTF-8")
        // (a status line every two seconds)
        .env("RESTIC_PROGRESS_FPS", "0.5")
        .arg("--repo")
        .arg(disk.join(backup_files::FOLDER))
        .arg("--cache-dir")
        .arg(host::file("/var/cache/sterenn-backup"))
        .stdin(Stdio::null());
    match password {
        Some(file) => command.arg("--password-file").arg(file),
        None => command.arg("--insecure-no-password"),
    };
    command
}

#[cfg(test)]
#[path = "backup_tests.rs"]
mod tests;
