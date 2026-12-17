// The family backup: one copy (sterenn-backup.service, as root, in a mount
// namespace of its own: the drive it mounts is seen by no one else). Each
// account's home, then the Family folder, each its own restic snapshot
// named after it and this computer; then the oldest copies go: one a day
// for a week, one a week for a month, one a month for a year. Once a
// month, a twelfth of the copies is read again: in a year, all of them.

use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Instant;

use sterenn_core::backup_files::{self, Config, FAMILY, FAMILY_FOLDER, Problem, State};

use crate::{backup_disk, now, people, restic, save};

/// The copy's own files in /run: Stop pressed, the drive's mount point
pub(crate) const RUN: &str = "/run/sterenn-backup";
pub(crate) const STOPPING: &str = "/run/sterenn-backup/stopping";
const MOUNTED: &str = "/run/sterenn-backup/copy";
/// When the copies that are too old were last removed from the drive
const PRUNED: &str = "/var/lib/sterenn/backup/pruned";

/// What is kept (restic forget), for each computer's copies of each
/// person
pub(crate) const KEEP: &[&str] = &[
    "--group-by",
    "host,tags",
    "--keep-daily",
    "7",
    "--keep-weekly",
    "4",
    "--keep-monthly",
    "12",
];

/// What a copy leaves out, in a home: what downloads again or is of no use
/// elsewhere (caches, the trash, games and the tools that run them, the
/// AI assistant's models, containers, virtual machines' disks). The Games
/// folder is added per account (user_folder).
const LEFT_OUT: &[&str] = &[
    ".cache",
    ".local/share/Trash",
    ".local/share/flatpak",
    ".local/share/containers",
    ".local/share/gnome-boxes",
    ".local/share/libvirt",
    ".local/share/llmman",
    ".local/share/umu",
    ".steam",
    ".var/app/*/cache",
    ".var/app/com.usebottles.bottles/data/bottles",
    ".var/app/net.lutris.Lutris/data/lutris/runners",
    ".config/heroic/tools",
    ".var/app/com.heroicgameslauncher.hgl/config/heroic/tools",
    ".ollama/models",
    "Games",
];

/// Steam's folders in a home: its games and its own program are left out,
/// the saves and settings kept (userdata, and Proton's in compatdata)
const STEAM: &[&str] = &[
    ".local/share/Steam",
    ".var/app/com.valvesoftware.Steam/.local/share/Steam",
    ".var/app/com.valvesoftware.Steam/data/Steam",
];
const STEAM_LEFT_OUT: &[&str] = &[
    "steamapps/common",
    "steamapps/shadercache",
    "steamapps/downloading",
    "steamapps/temp",
    "steamapps/workshop",
    "steamapps/compatdata/*/pfx/drive_c/windows",
    "appcache",
    "compatibilitytools.d",
    "depotcache",
    "linux32",
    "linux64",
    "logs",
    "package",
    "steamrt64",
    "steamui",
    "ubuntu12_32",
    "ubuntu12_64",
];

/// What is left out anywhere: virtual machines' disks
const LEFT_OUT_ANYWHERE: &[&str] = &["*.qcow2", "*.vdi", "*.vmdk"];

/// What is left out of the Downloads folder, whatever the letters' case:
/// disks' images and installers, that download again
const DOWNLOADS_LEFT_OUT: &[&str] = &["*.iso", "*.img", "*.exe", "*.msi", "*.dmg"];

/// What a copy of `home` leaves out, as restic's patterns (--exclude)
pub(crate) fn excluded(home: &Path) -> Vec<String> {
    let mut patterns: Vec<String> = LEFT_OUT
        .iter()
        .map(|path| home.join(path).to_string_lossy().into_owned())
        .collect();
    for steam in STEAM {
        patterns.extend(
            STEAM_LEFT_OUT
                .iter()
                .map(|path| home.join(steam).join(path).to_string_lossy().into_owned()),
        );
    }
    patterns
        .extend(user_folder(home, "XDG_GAMES_DIR").map(|path| path.to_string_lossy().into_owned()));
    patterns.extend(
        LEFT_OUT_ANYWHERE
            .iter()
            .map(|pattern| (*pattern).to_owned()),
    );
    patterns
}

/// What it leaves out whatever the case (--iexclude): in the Downloads
/// folder, at any depth
pub(crate) fn excluded_any_case(home: &Path) -> Vec<String> {
    let downloads = user_folder(home, "XDG_DOWNLOAD_DIR").unwrap_or_else(|| home.join("Downloads"));
    DOWNLOADS_LEFT_OUT
        .iter()
        .map(|name| format!("{}/**/{name}", downloads.to_string_lossy()))
        .collect()
}

/// One of the account's folders in its language (the Games folder made by
/// sterenn-games-folder, Downloads), from its user-dirs.dirs
fn user_folder(home: &Path, key: &str) -> Option<PathBuf> {
    let dirs = std::fs::read_to_string(home.join(".config/user-dirs.dirs")).ok()?;
    let value = dirs
        .lines()
        .find_map(|line| line.strip_prefix(key)?.strip_prefix('='))?
        .trim_matches('"');
    let relative = value.strip_prefix("$HOME/")?;
    (!relative.is_empty() && !relative.contains("..")).then(|| home.join(relative))
}

/// Whether restic's pattern leaves `path` out (the patterns above: a path,
/// a path with "*" folders, a file name with "*" in front, a folder then
/// "**" then such a file name)
fn matches(pattern: &str, path: &Path) -> bool {
    if let Some((folder, name)) = pattern.split_once("/**/") {
        return path.starts_with(folder) && matches(name, path);
    }
    if let Some(end) = pattern.strip_prefix('*') {
        return !pattern.contains('/')
            && path
                .file_name()
                .is_some_and(|name| name.to_string_lossy().ends_with(end));
    }
    let wanted: Vec<&str> = pattern.split('/').collect();
    let parts: Vec<String> = path
        .to_string_lossy()
        .split('/')
        .map(str::to_owned)
        .collect();
    parts.len() == wanted.len()
        && parts
            .iter()
            .zip(&wanted)
            .all(|(part, want)| *want == "*" || part == want)
}

/// How many bytes a copy of `top` reads: its files, without what it leaves
/// out, other filesystems or the links' targets
pub(crate) fn measure(top: &Path) -> u64 {
    use std::os::unix::fs::MetadataExt;
    let patterns = excluded(top);
    let any_case: Vec<String> = excluded_any_case(top)
        .iter()
        .map(|pattern| pattern.to_lowercase())
        .collect();
    let Ok(device) = std::fs::symlink_metadata(top).map(|metadata| metadata.dev()) else {
        return 0;
    };
    let mut bytes = 0;
    let mut folders = vec![top.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            let path = entry.path();
            let Ok(metadata) = entry.metadata() else {
                continue;
            };
            let lower = PathBuf::from(path.to_string_lossy().to_lowercase());
            if patterns.iter().any(|pattern| matches(pattern, &path))
                || any_case.iter().any(|pattern| matches(pattern, &lower))
            {
                continue;
            }
            if metadata.is_dir() {
                if metadata.dev() == device {
                    folders.push(path);
                }
            } else if metadata.is_file() {
                bytes += metadata.len();
            }
        }
    }
    bytes
}

/// What one copy takes: whose files ("" for the Family folder's tag), and
/// their folder
struct Part {
    who: String,
    tag: String,
    folder: PathBuf,
    bytes: u64,
}

/// What the copy takes, in order: the accounts chosen, then the Family
/// folder
fn parts(config: &Config) -> Vec<Part> {
    let mut parts: Vec<Part> = people()
        .into_iter()
        .filter(|(user, _, home)| config.includes(user) && home.is_dir())
        .map(|(user, _, home)| Part {
            tag: backup_files::account_tag(&user),
            who: user,
            folder: home.canonicalize().unwrap_or(home),
            bytes: 0,
        })
        .collect();
    if config.family && Path::new(FAMILY_FOLDER).is_dir() {
        parts.push(Part {
            who: FAMILY.to_owned(),
            tag: FAMILY.to_owned(),
            folder: PathBuf::from(FAMILY_FOLDER),
            bytes: 0,
        });
    }
    for part in &mut parts {
        part.bytes = measure(&part.folder);
    }
    parts
}

/// Whether a day passed since the last whole copy, with the drive plugged
/// in, and the next try after one that did not end came (every hour:
/// sterenn-backup-daily.service). Plugging the drive in and Back up now
/// start a copy at once.
pub(crate) fn due() -> bool {
    let Some(config) = Config::load() else {
        return false;
    };
    let state = State::load();
    // (a moment ahead of now, from a clock that was wrong: not known)
    let since = |moment: Option<u64>| moment.and_then(|moment| now().checked_sub(moment));
    backup_files::disk_path(&config.disk).exists()
        && !state.copying
        && since(state.last).is_none_or(|elapsed| elapsed >= DAY)
        && since(state.tried).is_none_or(|elapsed| elapsed >= retry_after(state.problem))
}

/// A day, give or take the hour the timer waits
const DAY: u64 = 23 * 3600;

/// How long the next try waits after one that did not end: a day after
/// Stop or a full drive (nothing would change sooner), three hours after
/// another failure
fn retry_after(problem: Option<Problem>) -> u64 {
    match problem {
        // (and nothing changes for copies the drive does not hold until a
        // parent starts a new backup, or the drive is plugged in again)
        Some(Problem::Stopped | Problem::Full | Problem::Other) => DAY,
        Some(Problem::Failed) => 3 * 3600,
        Some(Problem::Gone) | None => 0,
    }
}

/// A copy now, when the chosen drive is plugged in
pub(crate) fn run() -> u8 {
    let Some(mut config) = Config::load() else {
        // (its file damaged: the drive is known, the rest is not)
        if Path::new(backup_files::CONFIG).exists() {
            eprintln!("The family backup's set-up cannot be read: set it up again");
            return 1;
        }
        return 0;
    };
    let device = backup_files::disk_path(&config.disk);
    if !device.exists() {
        println!("The drive of the family backup is not plugged in");
        return 0;
    }
    if config.computer.is_empty() {
        config.computer = crate::computer();
        crate::write(backup_files::CONFIG, config.to_json().as_bytes(), 0o644);
    }
    let _ = std::fs::remove_file(STOPPING);
    let _ = std::fs::create_dir_all(RUN);
    let _ = std::fs::write(backup_files::COPYING, "");
    let mut state = State::load();
    let Some(disk) = backup_disk::mount(&device, Path::new(MOUNTED)) else {
        return ended_with(state, Some(Problem::Failed));
    };
    // (only on the drive that holds this backup's copies)
    if let Err(problem) = backup_disk::ours(&disk, &config) {
        backup_disk::unmount(Path::new(MOUNTED));
        return ended_with(state, Some(problem));
    }
    backup_disk::read_me(&disk);
    let first = state.last.is_none();
    let parts = parts(&config);
    state.copying = true;
    state.count = u32::try_from(parts.len()).unwrap_or(u32::MAX);
    state.total = parts.iter().map(|part| part.bytes).sum();
    state.done = 0;
    state.left = None;
    save(&state);
    // (locks left by a copy cut short: restic only removes stale ones)
    let _ = restic(&disk, &config).arg("unlock").status();
    let mut problem = room(&disk, &config, state.size);
    let started = Instant::now();
    let mut before = 0;
    for (n, part) in parts.iter().enumerate() {
        if problem.is_some() {
            break;
        }
        state.who.clone_from(&part.who);
        state.index = u32::try_from(n + 1).unwrap_or(u32::MAX);
        save(&state);
        if let Err(found) = copy(&disk, &config, part, &mut state, before, started) {
            problem = Some(found);
            break;
        }
        before += part.bytes;
        state.done = before;
    }
    if problem.is_none() {
        forget(&disk, &config, false);
        if first {
            // (the first check a month after the first copy)
            state.checked = Some(now());
        } else if checks_due(&state) {
            state.checking = true;
            save(&state);
            check(&disk, &config, &mut state);
            state.checking = false;
        }
    }
    state.free = backup_disk::free(&disk);
    backup_disk::unmount(Path::new(MOUNTED));
    if problem.is_none() {
        state.last = Some(now());
        state.size = state.total;
    }
    ended_with(state, problem)
}

/// Whether a month passed since a part of the copies was read again (none
/// while they are known to be damaged: a new backup is what helps)
fn checks_due(state: &State) -> bool {
    state.damaged.is_none()
        && state
            .checked
            .is_none_or(|checked| now().saturating_sub(checked) >= 30 * 86_400)
}

/// The next twelfth of the copies read again; damage found twice in a row
/// is kept (once could be the drive's hiccup). A check that could not run
/// (a copy open in Files, Stop) is made after the next copy.
fn check(disk: &Path, config: &Config, state: &mut State) {
    let part = state.check_part % 12 + 1;
    for _ in 0..2 {
        match read_again(disk, config, part) {
            Some(true) => {
                state.checked = Some(now());
                state.check_part = part;
                return;
            }
            Some(false) => {}
            None => return,
        }
    }
    eprintln!("The copies on the drive are damaged");
    state.damaged = Some(now());
    state.checked = Some(now());
    state.check_part = part;
}

/// One twelfth of the copies read again: whether they are sound (None: the
/// check did not run)
fn read_again(disk: &Path, config: &Config, part: u32) -> Option<bool> {
    let output = restic(disk, config)
        .arg("check")
        .arg(format!("--read-data-subset={part}/12"))
        .output()
        .ok()?;
    if output.status.success() {
        return Some(true);
    }
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    eprint!("{said}");
    said.contains("repository contains errors").then_some(false)
}

/// A try that ended: where it stands written, the windows told
fn ended_with(mut state: State, problem: Option<Problem>) -> u8 {
    state.copying = false;
    state.checking = false;
    state.left = None;
    state.problem = problem;
    state.tried = Some(now());
    save(&state);
    let _ = std::fs::remove_file(backup_files::COPYING);
    let _ = std::fs::write(backup_files::ENDED, now().to_string());
    u8::from(problem.is_some())
}

/// Room for the copy: with little left, the copies too old go first; with
/// next to none, the copy does not start (the drive is full)
fn room(disk: &Path, config: &Config, size: u64) -> Option<Problem> {
    let free = backup_disk::free(disk)?;
    let free = if backup_files::almost_full(free, size) {
        forget(disk, config, true);
        backup_disk::free(disk).unwrap_or(free)
    } else {
        free
    };
    (free < backup_files::ROOM_FLOOR).then_some(Problem::Full)
}

/// One part's copy, telling how far it is
fn copy(
    disk: &Path,
    config: &Config,
    part: &Part,
    state: &mut State,
    before: u64,
    started: Instant,
) -> Result<(), Problem> {
    let mut command = restic(disk, config);
    command
        .args(["backup", "--json", "--one-file-system", "--exclude-caches"])
        .args(["--host", &config.computer, "--tag", &part.tag]);
    for pattern in excluded(&part.folder) {
        command.args(["--exclude", &pattern]);
    }
    for pattern in excluded_any_case(&part.folder) {
        command.args(["--iexclude", &pattern]);
    }
    let mut child = command
        .arg(&part.folder)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| Problem::Failed)?;
    let mut errors = String::new();
    let stderr = child.stderr.take();
    let reader = std::thread::spawn(move || {
        if let Some(mut stderr) = stderr {
            let _ = stderr.read_to_string(&mut errors);
        }
        errors
    });
    if let Some(stdout) = child.stdout.take() {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            let Some(done) = bytes_done(&line) else {
                continue;
            };
            state.done = before + done.min(part.bytes);
            state.left = seconds_left(state.done, state.total, started.elapsed().as_secs());
            save(state);
        }
    }
    let status = child.wait().map_err(|_| Problem::Failed)?;
    let errors = reader.join().unwrap_or_default();
    // (3: a file could not be read, the copy of the rest was made)
    if status.success() || status.code() == Some(3) {
        return Ok(());
    }
    eprint!("{errors}");
    Err(if Path::new(STOPPING).exists() {
        Problem::Stopped
    } else if !backup_files::disk_path(&config.disk).exists() {
        Problem::Gone
    } else if errors.contains("no space left on device") {
        Problem::Full
    } else {
        Problem::Failed
    })
}

/// The bytes looked at so far, from one of restic's status lines
fn bytes_done(line: &str) -> Option<u64> {
    let value: serde_json::Value = serde_json::from_str(line).ok()?;
    (value["message_type"] == "status").then(|| value["bytes_done"].as_u64().unwrap_or(0))
}

/// The seconds left at the speed so far (none in the first half minute:
/// too early to tell)
fn seconds_left(done: u64, total: u64, elapsed: u64) -> Option<u64> {
    (elapsed >= 30 && done > 0).then(|| total.saturating_sub(done).saturating_mul(elapsed) / done)
}

/// The copies too old to keep; once a week, or `now` when room is short,
/// the room they took
fn forget(disk: &Path, config: &Config, now_too: bool) {
    let last = std::fs::read_to_string(PRUNED)
        .ok()
        .and_then(|text| text.trim().parse::<u64>().ok());
    let prune = now_too || last.is_none_or(|last| now().saturating_sub(last) >= 7 * 86_400);
    let mut command = restic(disk, config);
    command.arg("forget").args(KEEP);
    if prune {
        command.arg("--prune");
    }
    // (a copy open in Files keeps a lock: the room is taken back next time)
    if command.status().is_ok_and(|status| status.success()) && prune {
        let _ = std::fs::write(PRUNED, now().to_string());
    }
}

/// Whether the computer is shutting down or restarting
fn shutting_down() -> bool {
    std::process::Command::new("systemctl")
        .arg("is-system-running")
        .output()
        .is_ok_and(|output| String::from_utf8_lossy(&output.stdout).trim() == "stopping")
}

/// After a copy (ExecStopPost): one stopped in the middle (Stop, the
/// computer shut down) says so; one that broke off, that it did not work
pub(crate) fn ended() -> u8 {
    let state = State::load();
    if state.copying {
        let problem = if Path::new(STOPPING).exists() || shutting_down() {
            Problem::Stopped
        } else {
            Problem::Failed
        };
        ended_with(state, Some(problem));
    }
    let _ = std::fs::remove_file(backup_files::COPYING);
    let _ = std::fs::remove_file(STOPPING);
    backup_disk::unmount(Path::new(MOUNTED));
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn games_caches_and_machines_are_left_out() {
        let home = Path::new("/var/home/lea");
        let out = excluded(home);
        let left_out = |path: &str| out.iter().any(|pattern| matches(pattern, Path::new(path)));
        assert!(left_out("/var/home/lea/.cache"));
        assert!(left_out("/var/home/lea/.var/app/org.mozilla.firefox/cache"));
        assert!(left_out("/var/home/lea/Games"));
        assert!(left_out("/var/home/lea/vm/windows.qcow2"));
        assert!(!left_out("/var/home/lea/Documents"));
        assert!(!left_out("/var/home/lea/.var/app/org.mozilla.firefox/data"));
        assert!(!left_out("/var/home/lea/Pictures/cache"));
        // Steam: the games and Steam itself go, the saves and settings stay
        assert!(left_out(
            "/var/home/lea/.local/share/Steam/steamapps/common"
        ));
        assert!(left_out("/var/home/lea/.local/share/Steam/ubuntu12_64"));
        assert!(left_out(
            "/var/home/lea/.local/share/Steam/steamapps/compatdata/620/pfx/drive_c/windows"
        ));
        assert!(!left_out("/var/home/lea/.local/share/Steam/userdata"));
        assert!(!left_out(
            "/var/home/lea/.local/share/Steam/steamapps/compatdata/620/pfx/drive_c/users"
        ));
        assert!(left_out("/var/home/lea/.local/share/llmman"));
        assert!(left_out("/var/home/lea/.config/heroic/tools"));
    }

    #[test]
    fn downloads_keep_all_but_disks_images_and_installers() {
        let home = Path::new("/var/home/lea");
        let out = excluded_any_case(home);
        let left_out = |path: &str| {
            let lower = PathBuf::from(path.to_lowercase());
            out.iter()
                .any(|pattern| matches(&pattern.to_lowercase(), &lower))
        };
        assert!(left_out("/var/home/lea/Downloads/Fedora.ISO"));
        assert!(left_out("/var/home/lea/Downloads/old/setup.exe"));
        assert!(!left_out("/var/home/lea/Downloads/invoice.pdf"));
        assert!(!left_out("/var/home/lea/Documents/disk.iso"));
        assert_eq!(out[0], "/var/home/lea/Downloads/**/*.iso");
    }

    #[test]
    fn a_part_of_the_copies_is_read_again_each_month() {
        let state = |checked: Option<u64>, damaged: Option<u64>| State {
            checked,
            damaged,
            ..State::default()
        };
        assert!(checks_due(&state(None, None)));
        assert!(checks_due(&state(Some(now() - 31 * 86_400), None)));
        assert!(!checks_due(&state(Some(now() - 86_400), None)));
        // Known to be damaged: nothing more to learn
        assert!(!checks_due(&state(None, Some(now()))));
    }

    #[test]
    fn a_try_that_did_not_end_waits_before_the_next() {
        assert_eq!(retry_after(None), 0);
        assert_eq!(retry_after(Some(Problem::Failed)), 3 * 3600);
        assert_eq!(retry_after(Some(Problem::Stopped)), DAY);
        assert_eq!(retry_after(Some(Problem::Full)), DAY);
    }

    #[test]
    fn the_games_folder_in_its_language_is_left_out() {
        let home = std::env::temp_dir().join(format!("backup-games-{}", std::process::id()));
        std::fs::create_dir_all(home.join(".config")).unwrap();
        std::fs::write(
            home.join(".config/user-dirs.dirs"),
            "XDG_DOCUMENTS_DIR=\"$HOME/Documents\"\nXDG_GAMES_DIR=\"$HOME/Jeux\"\n",
        )
        .unwrap();
        assert_eq!(user_folder(&home, "XDG_GAMES_DIR"), Some(home.join("Jeux")));
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn a_home_is_measured_without_what_is_left_out() {
        let home = std::env::temp_dir().join(format!("backup-measure-{}", std::process::id()));
        std::fs::create_dir_all(home.join("Documents")).unwrap();
        std::fs::create_dir_all(home.join(".cache/thumbnails")).unwrap();
        std::fs::write(home.join("Documents/letter.txt"), [0u8; 1000]).unwrap();
        std::fs::write(home.join(".cache/thumbnails/big.png"), [0u8; 5000]).unwrap();
        assert_eq!(measure(&home), 1000);
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn restic_says_how_far_it_is() {
        let status =
            r#"{"message_type":"status","percent_done":0.5,"total_bytes":2000,"bytes_done":1000}"#;
        assert_eq!(bytes_done(status), Some(1000));
        assert_eq!(bytes_done(r#"{"message_type":"summary"}"#), None);
        assert_eq!(seconds_left(100, 300, 60), Some(120));
        assert_eq!(seconds_left(100, 300, 10), None);
    }

    #[test]
    fn a_week_of_copies_then_weeks_then_months() {
        assert_eq!(
            KEEP.join(" "),
            "--group-by host,tags --keep-daily 7 --keep-weekly 4 --keep-monthly 12"
        );
    }
}
