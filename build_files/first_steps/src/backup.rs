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
// each, io.github.sterenn_os.backup.policy); each argument is checked again
// here: sizes, set-up, who, password, now, stop, renew, dates, open, close.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

mod backup_copy;
mod backup_disk;
mod backup_restore;
use sterenn_core::backup_files::{
    self, Config, DIR, DISKS, FAMILY, FAMILY_FOLDER, OTHERS, PASSWORD, State, valid_disk,
    valid_user,
};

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

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let code = match args[..] {
        ["run"] => backup_copy::run(),
        ["due"] => u8::from(!backup_copy::due()),
        ["ended"] => backup_copy::ended(),
        ["closed", uid] => uid.parse().map_or(2, backup_restore::closed),
        ["sizes"] => sizes(),
        ["set-up", disk, password, family, ref left_out @ ..] => {
            match (password, family, valid_disk(disk)) {
                ("password" | "no-password", "family" | "no-family", true)
                    if left_out.iter().all(|user| valid_user(user)) =>
                {
                    backup_disk::set_up(disk, password == "password", family == "family", left_out)
                }
                _ => usage(),
            }
        }
        ["who", family, ref left_out @ ..]
            if matches!(family, "family" | "no-family")
                && left_out.iter().all(|user| valid_user(user)) =>
        {
            who(family == "family", left_out)
        }
        ["password"] => match std::fs::read_to_string(PASSWORD) {
            Ok(password) => {
                println!("{password}");
                0
            }
            Err(_) => 1,
        },
        ["now"] => systemctl(&["start", "--no-block", "sterenn-backup.service"]),
        ["stop"] => {
            // (what `ended` reads: a copy stopped on purpose)
            let _ = std::fs::create_dir_all(backup_copy::RUN);
            let _ = std::fs::write(backup_copy::STOPPING, "");
            systemctl(&["stop", "sterenn-backup.service"])
        }
        ["renew"] => backup_disk::renew(caller().1),
        ["dates", who] if allowed(who) => backup_restore::dates(who),
        ["open", who, id] if allowed(who) && valid_id(id) => backup_restore::open(who, id),
        ["dates" | "open", ..] => NOT_YOURS,
        ["close"] => backup_restore::close(caller().1),
        _ => usage(),
    };
    ExitCode::from(code)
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

pub(crate) fn systemctl(args: &[&str]) -> u8 {
    match Command::new("systemctl").args(args).status() {
        Ok(status) if status.success() => 0,
        _ => 1,
    }
}

/// The accounts of people, with their uid and home
pub(crate) fn people() -> Vec<(String, u32, PathBuf)> {
    let passwd = Command::new("getent")
        .arg("passwd")
        .output()
        .map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
        .unwrap_or_default();
    backup_files::people(&passwd)
}

/// The members of a group
fn members(group: &str) -> Vec<String> {
    Command::new("getent")
        .args(["group", group])
        .output()
        .map(|output| {
            String::from_utf8_lossy(&output.stdout)
                .trim()
                .split(':')
                .nth(3)
                .unwrap_or_default()
                .split(',')
                .filter(|name| !name.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// Who asked through pkexec: their user name and uid (root when run
/// without pkexec)
fn caller() -> (String, u32) {
    let uid: u32 = std::env::var("PKEXEC_UID")
        .ok()
        .and_then(|uid| uid.parse().ok())
        .unwrap_or(0);
    let user = people()
        .into_iter()
        .find(|(_, id, _)| *id == uid)
        .map_or_else(|| "root".to_owned(), |(user, ..)| user);
    (user, uid)
}

/// Whether the caller may open these copies: an administrator everyone's,
/// the other copies of the drive included, another adult their own and the
/// Family folder's, a child none
fn allowed(who: &str) -> bool {
    let (user, uid) = caller();
    if uid == 0 || members("wheel").contains(&user) {
        return who == FAMILY
            || who == OTHERS
            || people().iter().any(|(account, ..)| account == who);
    }
    !members("sterenn-children").contains(&user) && (who == FAMILY || who == user)
}

/// This computer's name in its copies: its host name and the start of its
/// machine id (installed again, it is another computer)
pub(crate) fn computer() -> String {
    let read = |path: &str| std::fs::read_to_string(path).unwrap_or_default();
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
fn sizes() -> u8 {
    for (user, _, home) in people() {
        println!("{user} {}", backup_copy::measure(&home));
    }
    if Path::new(FAMILY_FOLDER).is_dir() {
        println!(
            "{FAMILY} {}",
            backup_copy::measure(Path::new(FAMILY_FOLDER))
        );
    }
    0
}

/// Who is in the copy, changed
fn who(family: bool, left_out: &[&str]) -> u8 {
    let Some(mut config) = Config::load() else {
        eprintln!("The family backup is not set up");
        return 1;
    };
    config.family = family;
    config.left_out = left_out.iter().map(|user| (*user).to_owned()).collect();
    if write(backup_files::CONFIG, config.to_json().as_bytes(), 0o644) {
        0
    } else {
        1
    }
}

/// A file of the backup's folder, written whole (a reader never sees half
/// of it, and a power cut leaves the old one or the new), with its mode
pub(crate) fn write(path: &str, contents: &[u8], mode: u32) -> bool {
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let new = format!("{path}.new");
    let written = std::fs::create_dir_all(DIR).is_ok()
        && std::fs::set_permissions(DIR, std::fs::Permissions::from_mode(0o755)).is_ok()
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
        eprintln!("Could not write {path}");
    }
    written
}

/// Where the copy stands, written for the windows
pub(crate) fn save(state: &State) {
    write(backup_files::STATE, state.to_json().as_bytes(), 0o644);
}

/// The chosen drive, for the udev rule: only its marker
pub(crate) fn mark_disk(disk: &str) -> bool {
    let _ = std::fs::remove_dir_all(DISKS);
    std::fs::create_dir_all(DISKS).is_ok()
        && std::fs::write(Path::new(DISKS).join(disk), "").is_ok()
}

/// The password typed in the window, from the standard input
pub(crate) fn read_password() -> Option<String> {
    let mut password = String::new();
    std::io::stdin().read_to_string(&mut password).ok()?;
    let password = password.trim_end_matches('\n').to_owned();
    (!password.is_empty()).then_some(password)
}

/// restic, on the copies of a drive mounted at `disk`
pub(crate) fn restic(disk: &Path, config: &Config) -> Command {
    restic_with(disk, config.protected.then_some(Path::new(PASSWORD)))
}

/// restic, its password in this file (None: copies without one)
pub(crate) fn restic_with(disk: &Path, password: Option<&Path>) -> Command {
    let mut command = Command::new("restic");
    command
        .env_clear()
        .env("PATH", "/usr/bin:/usr/sbin")
        .env("HOME", "/root")
        .env("LANG", "C.UTF-8")
        // (a status line every two seconds)
        .env("RESTIC_PROGRESS_FPS", "0.5")
        .arg("--repo")
        .arg(disk.join(backup_files::FOLDER))
        .args(["--cache-dir", "/var/cache/sterenn-backup"])
        .stdin(Stdio::null());
    match password {
        Some(file) => command.arg("--password-file").arg(file),
        None => command.arg("--insecure-no-password"),
    };
    command
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_computer_has_a_name_for_its_copies() {
        assert!(backup_files::valid_host(&computer()));
    }

    #[test]
    fn snapshot_ids_are_checked() {
        assert!(valid_id("4f2a91c0") && valid_id(&"a".repeat(64)));
        assert!(!valid_id("4f2a91") && !valid_id("--help00") && !valid_id("../../x0"));
    }
}
