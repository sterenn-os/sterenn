// The family backup's drive: mounting it where only root goes, the first
// set-up (sterenn-backup set-up, through pkexec): the copies go in a folder
// of their own on the drive, which is neither erased nor formatted; and a
// new start when the copies are damaged (renew): their folder set aside.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use sterenn_core::backup_files::{self, Config, PASSWORD, State};

use crate::{NO_ROOM, NOT_PLUGGED, OTHER_PASSWORD, mark_disk, restic_with, save, write};

/// Where set-up mounts the drive, and keeps the new password until the
/// drive took it
const SETTING_UP: &str = "/run/sterenn-backup/set-up";
const NEW_PASSWORD: &str = "/var/lib/sterenn/backup/password.new-set-up";

/// The drive mounted at `at` (made root's alone first); None when it could
/// not be. A drive already mounted there is used as it is.
pub(crate) fn mount(device: &Path, at: &Path) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    let parent = at.parent()?;
    std::fs::create_dir_all(at).ok()?;
    std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o755)).ok()?;
    std::fs::set_permissions(at, std::fs::Permissions::from_mode(0o700)).ok()?;
    if mounted(at) {
        return Some(at.to_path_buf());
    }
    let status = Command::new("mount")
        .args(["-o", "nosuid,nodev,noexec"])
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
    Command::new("mountpoint")
        .arg("-q")
        .arg(at)
        .status()
        .is_ok_and(|status| status.success())
}

/// Unmounted, even when busy or gone (the drive pulled out)
pub(crate) fn unmount(at: &Path) {
    if mounted(at) {
        let _ = Command::new("umount").arg("--lazy").arg(at).status();
    }
}

/// The free bytes where `at` is
pub(crate) fn free(at: &Path) -> Option<u64> {
    let output = Command::new("df")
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
        Command::new(program)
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
    let disk = Path::new("/dev").join(lsblk("PKNAME", device));
    (lsblk("VENDOR,MODEL", &disk), size)
}

/// Whether the drive is one the system itself uses (mounted elsewhere
/// than under /run/media, where Files puts the drives plugged in)
fn system_disk(disk: &str) -> bool {
    Command::new("findmnt")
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
    let device = backup_files::disk_path(disk);
    if !device.exists() {
        return NOT_PLUGGED;
    }
    if system_disk(disk) {
        eprintln!("This drive is the system's");
        return 2;
    }
    // (nothing on the standard input: the password already set stays)
    let password = if protected {
        match crate::read_password().or_else(|| std::fs::read_to_string(PASSWORD).ok()) {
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
    let computer = Config::load()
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
    let key = password.is_some().then_some(Path::new(NEW_PASSWORD));
    let code = match mount(&device, Path::new(SETTING_UP)) {
        Some(at) => {
            let code = make_folder(&at, &config, key);
            unmount(Path::new(SETTING_UP));
            code
        }
        None => 1,
    };
    let kept = code == 0
        && match key {
            Some(key) => std::fs::rename(key, PASSWORD).is_ok(),
            None => std::fs::remove_file(PASSWORD).is_ok() || !Path::new(PASSWORD).exists(),
        };
    let _ = std::fs::remove_file(NEW_PASSWORD);
    if code != 0 {
        return code;
    }
    if !kept || !write(backup_files::CONFIG, config.to_json().as_bytes(), 0o644) || !mark_disk(disk)
    {
        return 1;
    }
    // (another drive: its copies start again)
    save(&State::default());
    crate::systemctl(&["start", "--no-block", "sterenn-backup.service"])
}

/// The copies' folder on the drive mounted at `at`: a new one when there is
/// room for the first copy, or the one there when the password opens it
fn make_folder(at: &Path, config: &Config, key: Option<&Path>) -> u8 {
    let folder = at.join(backup_files::FOLDER);
    if folder.join("config").exists() {
        // (`cat config` reads it with the password)
        let opened = restic_with(at, key)
            .args(["cat", "config"])
            .stdout(Stdio::null())
            .status()
            .is_ok_and(|status| status.success());
        if opened {
            return 0;
        }
        eprintln!("The drive holds copies made with another password");
        return OTHER_PASSWORD;
    }
    let needed: u64 = crate::people()
        .iter()
        .filter(|(user, ..)| config.includes(user))
        .map(|(_, _, home)| crate::backup_copy::measure(home))
        .sum::<u64>()
        + if config.family {
            crate::backup_copy::measure(Path::new(backup_files::FAMILY_FOLDER))
        } else {
            0
        };
    if free(at).is_some_and(|free| free < needed) {
        println!("{needed}");
        return NO_ROOM;
    }
    let made = restic_with(at, key)
        .arg("init")
        .stdout(Stdio::null())
        .status()
        .is_ok_and(|status| status.success());
    if made {
        read_me(at);
        0
    } else {
        1
    }
}

/// A new backup on the same drive, its copies being damaged: their folder
/// set aside (renamed, the person who asked may delete it), a new one
/// made, then the first copy started. Nothing is deleted.
pub(crate) fn renew(uid: u32) -> u8 {
    let Some(config) = Config::load() else {
        return 1;
    };
    let device = backup_files::disk_path(&config.disk);
    if !device.exists() {
        return NOT_PLUGGED;
    }
    if State::load().copying {
        eprintln!("A copy is under way");
        return 1;
    }
    // (a copy open in Files reads the old folder)
    let _ = Command::new("systemctl")
        .args(["stop", "sterenn-backup-open-*.service"])
        .status();
    let Some(at) = mount(&device, Path::new(SETTING_UP)) else {
        return 1;
    };
    let folder = at.join(backup_files::FOLDER);
    let day = Command::new("date")
        .arg("+%F")
        .output()
        .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned())
        .unwrap_or_default();
    let aside = (1..100)
        .map(|n| match n {
            1 => at.join(format!("{} - set aside {day}", backup_files::FOLDER)),
            n => at.join(format!("{} - set aside {day} ({n})", backup_files::FOLDER)),
        })
        .find(|aside| !aside.exists());
    let set_aside = !folder.exists()
        || aside.is_some_and(|aside| {
            std::fs::rename(&folder, &aside).is_ok() && {
                // (on a Linux drive, root's files: theirs to delete now)
                let _ = Command::new("chown")
                    .args(["-R", "--no-dereference", &uid.to_string()])
                    .arg(&aside)
                    .status();
                true
            }
        });
    let made = set_aside && make_copies(&at, &config);
    unmount(Path::new(SETTING_UP));
    if !made {
        eprintln!("No new backup could be made on the drive");
        return 1;
    }
    let mut state = State::load();
    state.last = None;
    state.problem = None;
    state.tried = None;
    state.restarted = None;
    state.damaged = None;
    state.checked = None;
    state.check_part = 0;
    save(&state);
    crate::systemctl(&["start", "--no-block", "sterenn-backup.service"])
}

/// A new folder of copies on the drive mounted at `at`, with the backup's
/// password
pub(crate) fn make_copies(at: &Path, config: &Config) -> bool {
    let made = crate::restic(at, config)
        .arg("init")
        .stdout(Stdio::null())
        .status()
        .is_ok_and(|status| status.success());
    if made {
        read_me(at);
    }
    made
}

/// The note next to the copies' folder, for whoever opens the drive
const READ_ME: &str = "Sterenn backup - read me.txt";
const READ_ME_TEXT: &str = include_str!("backup_read_me.txt");

/// The note written, if it is not there yet
pub(crate) fn read_me(at: &Path) {
    let note = at.join(READ_ME);
    if !note.exists() {
        let _ = std::fs::write(note, READ_ME_TEXT);
    }
}
