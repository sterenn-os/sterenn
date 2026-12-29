// The family backup's drive: mounting it where only root goes, the first
// set-up (sterenn-backup set-up, through pkexec): the copies go in a folder
// of their own on the drive, which is neither erased nor formatted. The
// check that a drive holds these copies, and a new start when the copies
// are damaged or not there (renew): their folder set aside.

use std::path::{Path, PathBuf};
use std::process::Stdio;

use sterenn_core::backup_files::{self, Config, PASSWORD, Problem, REPOSITORY, State};

use crate::{
    NO_ROOM, NOT_PLUGGED, OTHER_PASSWORD, device, host, mark_disk, restic_with, save, save_config,
    write,
};

/// Where set-up mounts the drive, and keeps the new password until the
/// drive took it
const SETTING_UP: &str = "/run/sterenn-backup/set-up";
const NEW_PASSWORD: &str = "/var/lib/sterenn/backup/password.new-set-up";
/// Where a new folder of copies is made on the drive, before it takes its
/// place
const NEW: &str = ".sterenn-backup-new";

/// The drive mounted at `at` (made root's alone first). None when it could
/// not be. A drive already mounted there is used as it is. Its links are
/// not followed: whoever wrote on the drive cannot point root elsewhere.
pub(crate) fn mount(device: &Path, at: &Path) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    let parent = at.parent()?;
    std::fs::create_dir_all(at).ok()?;
    std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o755)).ok()?;
    std::fs::set_permissions(at, std::fs::Permissions::from_mode(0o700)).ok()?;
    if mounted(at) {
        return Some(at.to_path_buf());
    }
    let status = host::program("mount")
        .args(["-o", "nosuid,nodev,noexec,nosymfollow"])
        .arg(device)
        .arg(at)
        .stdin(Stdio::null())
        .status()
        .ok()?;
    if status.success() {
        Some(at.to_path_buf())
    } else {
        eprintln!("Could not mount {}", device.display());
        None
    }
}

/// Whether something is mounted at `at`
pub(crate) fn mounted(at: &Path) -> bool {
    host::program("mountpoint")
        .arg("-q")
        .arg(at)
        .status()
        .is_ok_and(|status| status.success())
}

/// What mountpoint exits with for a folder where nothing is mounted
const NOT_MOUNTED: i32 = 32;

/// Unmounted, even when busy or gone: the drive pulled out, or restic ended
/// while a file of its copy was open. No program can read that folder then,
/// mountpoint neither.
pub(crate) fn unmount(at: &Path) {
    let status = host::program("mountpoint").arg("-q").arg(at).status();
    let missing = std::fs::symlink_metadata(at)
        .is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound);
    if !missing && !status.is_ok_and(|status| status.code() == Some(NOT_MOUNTED)) {
        let _ = host::program("umount").arg("--lazy").arg(at).status();
    }
}

/// The free bytes where `at` is
pub(crate) fn free(at: &Path) -> Option<u64> {
    let output = host::program("df")
        .args(["--output=avail", "-B1"])
        .arg(at)
        .output()
        .ok()?;
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .nth(1)?
        .trim()
        .parse()
        .ok()
}

/// A drive's name as Files shows it, its label (else its maker and model),
/// and its size
fn name(device: &Path) -> (String, u64) {
    let read = |program: &str, args: &[&str], device: &Path| {
        host::program(program)
            .args(args)
            .arg(device)
            .output()
            .map(|output| {
                String::from_utf8_lossy(&output.stdout)
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .unwrap_or_default()
    };
    let lsblk = |column: &str, device: &Path| {
        read(
            "lsblk",
            &["--noheadings", "--nodeps", "--bytes", "--output", column],
            device,
        )
    };
    let size = lsblk("SIZE", device).parse().unwrap_or_default();
    let label = read(
        "blkid",
        &["--match-tag", "LABEL", "--output", "value"],
        device,
    );
    if !label.is_empty() {
        return (label, size);
    }
    // (a partition's maker and model are its disk's)
    let disk = host::file("/dev").join(lsblk("PKNAME", device));
    (lsblk("VENDOR,MODEL", &disk), size)
}

/// Whether the drive is one the system itself uses (mounted elsewhere
/// than under /run/media, where Files puts the drives plugged in)
fn system_disk(disk: &str) -> bool {
    host::program("findmnt")
        .args(["--noheadings", "--output", "TARGET", "--source"])
        .arg(format!("UUID={disk}"))
        .output()
        .map(|output| {
            String::from_utf8_lossy(&output.stdout)
                .lines()
                .any(|target| {
                    !target.starts_with("/run/media/")
                        && !target.starts_with("/run/sterenn-backup/")
                })
        })
        .unwrap_or(true)
}

/// The backup set up on the drive `disk`: its folder made (or the copies
/// it holds kept, when the password matches), the choice written, then
/// the first copy started
pub(crate) fn set_up(disk: &str, protected: bool, family: bool, left_out: &[&str]) -> u8 {
    let device = device(disk);
    if !device.exists() {
        return NOT_PLUGGED;
    }
    if system_disk(disk) {
        eprintln!("This drive is the system's");
        return 2;
    }
    // (nothing on the standard input: the password already set stays)
    let password = if protected {
        match crate::read_password().or_else(|| std::fs::read_to_string(host::file(PASSWORD)).ok())
        {
            Some(password) => Some(password),
            None => {
                eprintln!("No password on the standard input");
                return 2;
            }
        }
    } else {
        None
    };
    let (name, capacity) = name(&device);
    // (another drive: this computer keeps its name in the copies)
    let computer = crate::config()
        .map(|config| config.computer)
        .filter(|computer| !computer.is_empty())
        .unwrap_or_else(crate::computer);
    let config = Config {
        disk: disk.to_owned(),
        name,
        capacity,
        left_out: left_out.iter().map(|user| (*user).to_owned()).collect(),
        family,
        protected,
        computer,
    };
    // The password in a file of its own until the drive took it: a wrong
    // one leaves the backup as it was
    if let Some(password) = &password
        && !write(NEW_PASSWORD, password.as_bytes(), 0o600)
    {
        return 1;
    }
    let new_password = host::file(NEW_PASSWORD);
    let key = password.is_some().then_some(new_password.as_path());
    let setting_up = host::file(SETTING_UP);
    let made = match mount(&device, &setting_up) {
        Some(at) => {
            let made = make_folder(&at, &config, key);
            unmount(&setting_up);
            made
        }
        None => Err(1),
    };
    // (a copy under way goes to the drive chosen before: it stops, or its
    // end would be written down as this drive's)
    let made = made.and_then(|id| match crate::stop() {
        0 => Ok(id),
        code => {
            eprintln!("The copy under way could not be stopped");
            Err(code)
        }
    });
    let old = host::file(PASSWORD);
    let kept = made.is_ok()
        && match key {
            Some(key) => std::fs::rename(key, &old).is_ok(),
            None => std::fs::remove_file(&old).is_ok() || !old.exists(),
        };
    let _ = std::fs::remove_file(&new_password);
    let id = match made {
        Ok(id) => id,
        Err(code) => return code,
    };
    if !kept || !remember(&id) || !save_config(&config) || !mark_disk(disk) {
        return 1;
    }
    // (another drive: its copies start again)
    save(&State::default());
    crate::start_copy()
}

/// The copies' folder on the drive mounted at `at`: a new one when there is
/// room for the first copy, or the one there when the password opens it.
/// One without its "config" holds no copy that opens (a set-up cut short):
/// a new one takes its place. The copies' id
fn make_folder(at: &Path, config: &Config, key: Option<&Path>) -> Result<String, u8> {
    let folder = at.join(backup_files::FOLDER);
    if folder.join("config").symlink_metadata().is_ok() {
        return match repository(at, key) {
            Ok(id) => Ok(id),
            Err(Problem::Other) => {
                eprintln!("The drive holds copies made with another password");
                Err(OTHER_PASSWORD)
            }
            Err(_) => Err(1),
        };
    }
    let needed: u64 = crate::people()
        .iter()
        .filter(|(user, ..)| config.includes(user))
        .map(|(_, _, home)| crate::backup_copy::measure(home))
        .sum::<u64>()
        + if config.family {
            crate::backup_copy::measure(&host::file(backup_files::FAMILY_FOLDER))
        } else {
            0
        };
    if free(at).is_some_and(|free| free < needed) {
        println!("{needed}");
        return Err(NO_ROOM);
    }
    // (its id is kept once all is ready: see set_up)
    start_again(at, key, crate::caller().1, |_| true).ok_or(1)
}

/// A new backup on the same drive, its copies being damaged: a new folder of
/// copies made, the damaged ones set aside, then the first copy started
pub(crate) fn renew(uid: u32) -> u8 {
    let Some(config) = crate::config() else {
        eprintln!("The family backup is not set up");
        return 1;
    };
    let device = device(&config.disk);
    if !device.exists() {
        return NOT_PLUGGED;
    }
    if crate::state().copying {
        eprintln!("A copy is under way");
        return 1;
    }
    // (a copy open in Files reads the old folder)
    let _ = host::program("systemctl")
        .args(["stop", "sterenn-backup-open-*.service"])
        .status();
    let setting_up = host::file(SETTING_UP);
    let Some(at) = mount(&device, &setting_up) else {
        return 1;
    };
    let password = config.protected.then(|| host::file(PASSWORD));
    let made = start_again(&at, password.as_deref(), uid, remember);
    unmount(&setting_up);
    if made.is_none() {
        eprintln!("No new backup could be made on the drive");
        return 1;
    }
    let mut state = crate::state();
    state.last = None;
    state.problem = None;
    state.tried = None;
    state.damaged = None;
    state.checked = None;
    state.check_part = 0;
    save(&state);
    crate::start_copy()
}

/// A new folder of copies on the drive mounted at `at`, and its id. The
/// copies there stay in their place until it is ready, then are set aside
/// (renamed: nothing is deleted, and `uid`, who asked, may delete them).
/// They are back when `keep` could not keep the new id.
fn start_again(
    at: &Path,
    key: Option<&Path>,
    uid: u32,
    keep: impl Fn(&str) -> bool,
) -> Option<String> {
    let folder = at.join(backup_files::FOLDER);
    let apart = at.join(NEW);
    // (one cut short)
    let _ = std::fs::remove_dir_all(&apart).or_else(|_| std::fs::remove_file(&apart));
    std::fs::create_dir(&apart).ok()?;
    let new = apart.join(backup_files::FOLDER);
    let made = init(&apart, key).filter(|id| replace(at, &new, &folder, uid, || keep(id)));
    let _ = std::fs::remove_dir_all(&apart);
    if made.is_some() {
        read_me(at);
    }
    made
}

/// Puts the `new` folder of copies in its place, the one there set aside,
/// or back when that or `keep` failed
fn replace(at: &Path, new: &Path, folder: &Path, uid: u32, keep: impl Fn() -> bool) -> bool {
    let mut aside = None;
    // (a link in its place is set aside as it is)
    if folder.symlink_metadata().is_ok() {
        aside = name_aside(at).filter(|aside| std::fs::rename(folder, aside).is_ok());
        if aside.is_none() {
            return false;
        }
    }
    let done = std::fs::rename(new, folder).is_ok() && keep();
    if !done {
        let _ = std::fs::rename(folder, new);
    }
    let Some(aside) = aside else {
        return done;
    };
    if done {
        // (on a Linux drive, root's files: theirs to delete now)
        let _ = host::program("chown")
            .args(["-R", "--no-dereference", &uid.to_string()])
            .arg(&aside)
            .status();
    } else if let Err(error) = std::fs::rename(&aside, folder) {
        eprintln!("The copies stay in {}: {error}", aside.display());
    }
    done
}

/// A name for the folder of copies set aside today, that nothing has
fn name_aside(at: &Path) -> Option<PathBuf> {
    let day = host::program("date")
        .arg("+%F")
        .output()
        .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned())
        .unwrap_or_default();
    (1..100)
        .map(|n| match n {
            1 => at.join(format!("{} - set aside {day}", backup_files::FOLDER)),
            n => at.join(format!("{} - set aside {day} ({n})", backup_files::FOLDER)),
        })
        .find(|aside| aside.symlink_metadata().is_err())
}

/// A new folder of copies on the drive mounted at `at`, with the password
/// in `key` (None: none). Their id
fn init(at: &Path, key: Option<&Path>) -> Option<String> {
    let made = restic_with(at, key)
        .arg("init")
        .stdout(Stdio::null())
        .status()
        .is_ok_and(|status| status.success());
    made.then(|| repository(at, key).ok())?
}

/// The id of the copies on the drive mounted at `at`, opened with the
/// password in `key`: Other when their folder is missing, not a folder,
/// or opens with another password
fn repository(at: &Path, key: Option<&Path>) -> Result<String, Problem> {
    let folder = at.join(backup_files::FOLDER);
    let real = |path: &Path, folder: bool| {
        path.symlink_metadata().is_ok_and(|found| {
            if folder {
                found.is_dir()
            } else {
                found.is_file()
            }
        })
    };
    if !real(&folder, true) || !real(&folder.join("config"), false) {
        eprintln!("The drive holds no folder of copies");
        return Err(Problem::Other);
    }
    let output = restic_with(at, key)
        .args(["cat", "config", "--no-lock"])
        .output()
        .map_err(|_| Problem::Failed)?;
    if !output.status.success() {
        let said = String::from_utf8_lossy(&output.stderr);
        eprint!("{said}");
        // (another password: 12 since restic 0.17)
        return Err(
            if output.status.code() == Some(12) || said.contains("wrong password") {
                Problem::Other
            } else {
                Problem::Failed
            },
        );
    }
    let config: serde_json::Value =
        serde_json::from_slice(&output.stdout).map_err(|_| Problem::Failed)?;
    config["id"]
        .as_str()
        .filter(|id| id.len() == 64 && id.chars().all(|c| c.is_ascii_hexdigit()))
        .map(str::to_owned)
        .ok_or(Problem::Failed)
}

/// The copies' id kept, for the next copies to check against
fn remember(id: &str) -> bool {
    write(REPOSITORY, id.as_bytes(), 0o600)
}

/// Whether the drive mounted at `at` holds this backup's copies: the ones
/// made at set-up, with its password. (A backup set up before the id was
/// kept writes it down at its next copy.)
pub(crate) fn ours(at: &Path, config: &Config) -> Result<(), Problem> {
    let password = config.protected.then(|| host::file(PASSWORD));
    let id = repository(at, password.as_deref())?;
    match std::fs::read_to_string(host::file(REPOSITORY)) {
        Ok(known) if known.trim() == id => Ok(()),
        Ok(_) => {
            eprintln!("The drive holds other copies than this backup's");
            Err(Problem::Other)
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            if remember(&id) {
                Ok(())
            } else {
                Err(Problem::Failed)
            }
        }
        Err(error) => {
            eprintln!("The id of this backup's copies cannot be read: {error}");
            Err(Problem::Failed)
        }
    }
}

/// The note next to the copies' folder, for whoever opens the drive
pub(crate) const READ_ME: &str = "Sterenn backup - read me.txt";
const READ_ME_TEXT: &str = include_str!("backup_read_me.txt");

/// The note written, if nothing is there yet (O_EXCL: never over what is
/// there, a link included, wherever it points)
pub(crate) fn read_me(at: &Path) {
    use std::os::unix::fs::OpenOptionsExt;
    let _ = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o644)
        .open(at.join(READ_ME))
        .and_then(|mut note| std::io::Write::write_all(&mut note, READ_ME_TEXT.as_bytes()));
}

#[cfg(test)]
#[path = "backup_disk_tests.rs"]
mod tests;
