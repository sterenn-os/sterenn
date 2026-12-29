// The family backup: one copy (sterenn-backup.service, as root, in a mount
// namespace of its own: the drive it mounts is seen by no one else). Each
// account's home, then the Family folder, each its own restic snapshot
// named after it and this computer, then the oldest copies go: one a day
// for a week, one a week for a month, one a month for a year. Once a
// month, a twelfth of the copies is read again: in a year, all of them.

use std::collections::BTreeSet;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Instant;

use sterenn_core::accounts_seen::Accounts;
use sterenn_core::backup_files::{self, Config, FAMILY, FAMILY_FOLDER, Problem, State};
use sterenn_core::state_files;

use crate::backup_restore::tag;
use crate::{backup_disk, host, now, people, restic, save};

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
/// elsewhere (caches, the trash, Steam and the tools that run games, the
/// AI assistant's models, containers, virtual machines' disks). For the
/// folders of games, see GAMES.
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
    ".var/app/net.lutris.Lutris/data/lutris/runners",
    ".config/heroic/tools",
    ".var/app/com.heroicgameslauncher.hgl/config/heroic/tools",
    ".ollama/models",
];

/// The folders of games in a home, of which only the saves are copied
/// (saves): the one that Heroic, Lutris and umu use, and Bottles'. The
/// account's own Games folder is added to them (games).
const GAMES: &[&str] = &["Games", ".var/app/com.usebottles.bottles/data/bottles"];
/// Heroic's Wine prefixes, in the folder of games: further down than the
/// others (default/<game>/pfx)
const HEROIC: &str = "Heroic/Prefixes";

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

/// What a copy of `top` leaves out, but in the folders of games, as restic's
/// patterns (--exclude). Nothing in the Family folder: its names are those
/// its members chose, and any of them can write a user-dirs.dirs there.
pub(crate) fn excluded(top: &Path) -> Vec<String> {
    if shared(top) {
        return Vec::new();
    }
    let mut patterns: Vec<String> = LEFT_OUT
        .iter()
        .map(|path| top.join(path).to_string_lossy().into_owned())
        .collect();
    for steam in STEAM {
        patterns.extend(
            STEAM_LEFT_OUT
                .iter()
                .map(|path| top.join(steam).join(path).to_string_lossy().into_owned()),
        );
    }
    patterns.extend(
        LEFT_OUT_ANYWHERE
            .iter()
            .map(|pattern| (*pattern).to_owned()),
    );
    patterns
}

/// What it leaves out whatever the case (--iexclude): in the Downloads
/// folder, at any depth
pub(crate) fn excluded_any_case(top: &Path) -> Vec<String> {
    if shared(top) {
        return Vec::new();
    }
    let downloads = user_folder(top, "XDG_DOWNLOAD_DIR").unwrap_or_else(|| top.join("Downloads"));
    DOWNLOADS_LEFT_OUT
        .iter()
        .map(|name| format!("{}/**/{name}", downloads.to_string_lossy()))
        .collect()
}

/// Whether it is the Family folder, not a home
fn shared(top: &Path) -> bool {
    top == host::file(FAMILY_FOLDER)
}

/// The folders of games in `top`
fn games(top: &Path) -> BTreeSet<PathBuf> {
    if shared(top) {
        return BTreeSet::new();
    }
    GAMES
        .iter()
        .map(|path| top.join(path))
        .chain(user_folder(top, "XDG_GAMES_DIR"))
        .collect()
}

/// A folder's filesystem. None when it is not there, or is a link to one
fn filesystem(folder: &Path) -> Option<u64> {
    use std::os::unix::fs::MetadataExt;
    let metadata = std::fs::symlink_metadata(folder).ok()?;
    metadata.is_dir().then(|| metadata.dev())
}

/// Where the Windows games in the folders of games of `top` keep their
/// saves: `drive_c/users` in each Wine prefix
fn saves(top: &Path) -> BTreeSet<PathBuf> {
    let mut found = BTreeSet::new();
    let here = filesystem(top);
    for folder in games(top) {
        // (Lutris: <game> or <game>/pfx, umu: umu/<game>, Bottles:
        // bottles/<bottle>. No further: a game can have thousands of folders)
        look_for_saves(&folder, here, 2, &mut found);
        look_for_saves(&folder.join(HEROIC), here, 3, &mut found);
    }
    found
}

/// The ones in `folder` and `depth` folders down, on the filesystem `here`
/// (a copy does not go to another one)
fn look_for_saves(folder: &Path, here: Option<u64>, depth: u8, found: &mut BTreeSet<PathBuf>) {
    let there = |path: &Path| here.is_some() && filesystem(path) == here;
    if !there(folder) {
        return;
    }
    let drive = folder.join("drive_c");
    let users = drive.join("users");
    if there(&drive) && there(&users) {
        found.insert(users);
    } else if depth > 0 {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            look_for_saves(&entry.path(), here, depth - 1, found);
        }
    }
}

/// What a copy leaves out of the folders of games: all but the saves. To go
/// before the other patterns: the last one that matches wins, and "!" takes
/// back. restic does not look into a folder left out, so each one on the way
/// to a save is taken back, then what it holds left out.
fn games_excluded(top: &Path) -> Vec<String> {
    let games = games(top);
    let saves = saves(top);
    let on_the_way: BTreeSet<&Path> = saves
        .iter()
        .flat_map(|save| save.ancestors().skip(1))
        .filter(|way| {
            games
                .iter()
                .any(|games| way.starts_with(games) && way != games)
        })
        .collect();
    let all_of = |folder: &Path| format!("{}/*", literal(folder));
    let back = |path: &Path| format!("!{}", literal(path));
    let mut patterns: Vec<String> = games.iter().map(|folder| all_of(folder)).collect();
    // (from the top)
    patterns.extend(on_the_way.iter().flat_map(|way| [back(way), all_of(way)]));
    patterns.extend(saves.iter().map(|save| back(save)));
    patterns
}

/// A path as a pattern of restic's that matches it alone, whatever its
/// folders are called ("Game [GOG]")
fn literal(path: &Path) -> String {
    let mut pattern = String::new();
    for c in path.to_string_lossy().chars() {
        match c {
            '\\' | '*' | '?' | '[' | ']' => pattern.extend(['\\', c]),
            // (not text: whatever it is)
            char::REPLACEMENT_CHARACTER => pattern.push('*'),
            _ => pattern.push(c),
        }
    }
    pattern
}

/// One of the account's folders in its language (the Games folder made by
/// sterenn-games-folder, Downloads), from its user-dirs.dirs
fn user_folder(home: &Path, key: &str) -> Option<PathBuf> {
    let dirs = state_files::read_theirs(&home.join(".config/user-dirs.dirs"), 64 * 1024).ok()?;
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
    let games = games(top);
    let saves = saves(top);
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
                if games.contains(&path) {
                    folders.extend(saves.iter().filter(|save| save.starts_with(&path)).cloned());
                } else if metadata.dev() == device {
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
    let accounts = Accounts::load();
    let mut parts: Vec<Part> = people()
        .into_iter()
        .filter(|(user, _, home)| config.includes(user) && home.is_dir())
        .map(|(user, _, home)| Part {
            tag: tag(&user, &accounts),
            who: user,
            folder: home.canonicalize().unwrap_or(home),
            bytes: 0,
        })
        .collect();
    let family = host::file(FAMILY_FOLDER);
    if config.family && family.is_dir() {
        parts.push(Part {
            who: FAMILY.to_owned(),
            tag: FAMILY.to_owned(),
            folder: family,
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
    let Some(config) = crate::config() else {
        return false;
    };
    let state = crate::state();
    // (a moment ahead of now, from a clock that was wrong: not known)
    let since = |moment: Option<u64>| moment.and_then(|moment| now().checked_sub(moment));
    crate::device(&config.disk).exists()
        && !state.copying
        && since(state.last).is_none_or(|elapsed| elapsed >= DAY)
        && since(state.tried).is_none_or(|elapsed| elapsed >= retry_after(state.problem))
}

/// A day, give or take the hour the timer waits
const DAY: u64 = 23 * 3600;

/// How long the next try waits after one that did not end: a day after
/// Stop or a full drive (nothing would change sooner), three hours after
/// another failure, none once the computer or the drive is back
fn retry_after(problem: Option<Problem>) -> u64 {
    match problem {
        // (and nothing changes for copies the drive does not hold until a
        // parent starts a new backup, or the drive is plugged in again)
        Some(Problem::Stopped | Problem::Full | Problem::Other) => DAY,
        Some(Problem::Failed) => 3 * 3600,
        Some(Problem::Gone | Problem::Cut) | None => 0,
    }
}

/// A copy now, when the chosen drive is plugged in
pub(crate) fn run() -> u8 {
    let Some(mut config) = crate::config() else {
        // (its file damaged: the drive is known, the rest is not)
        if host::file(backup_files::CONFIG).exists() {
            eprintln!("The family backup's set-up cannot be read: set it up again");
            return 1;
        }
        return 0;
    };
    let device = crate::device(&config.disk);
    if !device.exists() {
        println!("The drive of the family backup is not plugged in");
        return 0;
    }
    if config.computer.is_empty() {
        config.computer = crate::computer();
        crate::save_config(&config);
    }
    let _ = std::fs::remove_file(host::file(STOPPING));
    let _ = std::fs::create_dir_all(host::file(RUN));
    let _ = std::fs::write(host::file(backup_files::COPYING), "");
    let mut state = crate::state();
    // (a drive that wakes up and homes to measure can take minutes)
    state.copying = true;
    state.who.clear();
    (state.index, state.count, state.done, state.total) = (0, 0, 0, 0);
    state.left = None;
    save(&state);
    let mounted = host::file(MOUNTED);
    let Some(disk) = backup_disk::mount(&device, &mounted) else {
        return ended_with(state, Some(Problem::Failed));
    };
    // (only on the drive that holds this backup's copies)
    if let Err(problem) = backup_disk::ours(&disk, &config) {
        backup_disk::unmount(&mounted);
        return ended_with(state, Some(problem));
    }
    backup_disk::read_me(&disk);
    let first = state.last.is_none();
    let parts = parts(&config);
    state.count = u32::try_from(parts.len()).unwrap_or(u32::MAX);
    state.total = parts.iter().map(|part| part.bytes).sum();
    // (locks left by a copy cut short: restic only removes stale ones)
    let _ = restic(&disk, &config).arg("unlock").status();
    let mut problem = room(&disk, &config, state.size);
    let started = Instant::now();
    let mut before = 0;
    let mut made = Vec::new();
    let mut unread = 0;
    for (n, part) in parts.iter().enumerate() {
        if problem.is_some() {
            break;
        }
        state.who.clone_from(&part.who);
        state.index = u32::try_from(n + 1).unwrap_or(u32::MAX);
        save(&state);
        match copy(&disk, &config, part, &mut state, before, started) {
            Ok((id, missing)) => {
                made.extend(id);
                unread += missing;
            }
            Err(found) => {
                problem = Some(found);
                break;
            }
        }
        before += part.bytes;
        state.done = before;
    }
    if problem.is_none() {
        match would_lose(&disk, &config, &made) {
            Some(false) => forget(&disk, &config, false),
            Some(true) => {
                println!("The clock is behind the copies on the drive: none of them goes");
            }
            None => eprintln!("restic does not say which copies are too old: none of them goes"),
        }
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
    backup_disk::unmount(&mounted);
    if problem.is_none() {
        state.last = Some(now());
        state.size = state.total;
        state.unread = unread;
    }
    ended_with(state, problem)
}

/// Whether so many days passed since this moment (one ahead of now, from a
/// clock that was wrong, says nothing: they did)
fn days_since(moment: Option<u64>, days: u64) -> bool {
    moment
        .and_then(|moment| now().checked_sub(moment))
        .is_none_or(|elapsed| elapsed >= days * 86_400)
}

/// Whether a month passed since a part of the copies was read again (none
/// while they are known to be damaged: a new backup is what helps)
fn checks_due(state: &State) -> bool {
    state.damaged.is_none() && days_since(state.checked, 30)
}

/// The next twelfth of the copies read again. Damage found twice in a row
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

/// Ends a try: writes how it went, then tells the windows
fn ended_with(mut state: State, problem: Option<Problem>) -> u8 {
    state.copying = false;
    state.checking = false;
    state.left = None;
    state.problem = problem;
    state.tried = Some(now());
    save(&state);
    let _ = std::fs::remove_file(host::file(backup_files::COPYING));
    let _ = std::fs::write(host::file(backup_files::ENDED), now().to_string());
    u8::from(problem.is_some())
}

/// Room for the copy: with little left, the copies too old go first, then
/// what a copy that filled the drive left behind (no copy holds it: only a
/// prune frees it). With next to none still, the copy does not start (the
/// drive is full).
fn room(disk: &Path, config: &Config, size: u64) -> Option<Problem> {
    let mut free = backup_disk::free(disk)?;
    if backup_files::almost_full(free, size) {
        forget(disk, config, true);
        free = backup_disk::free(disk).unwrap_or(free);
    }
    if free < backup_files::ROOM_FLOOR {
        // (what it writes again meanwhile fits in the room there is)
        let _ = restic(disk, config)
            .arg("prune")
            .arg(format!("--max-repack-size={}", free / 2))
            .status();
        free = backup_disk::free(disk).unwrap_or(free);
    }
    (free < backup_files::ROOM_FLOOR).then_some(Problem::Full)
}

/// One part's copy, telling how far it is: its id on the drive, and how
/// many files this computer's disk could not read
fn copy(
    disk: &Path,
    config: &Config,
    part: &Part,
    state: &mut State,
    before: u64,
    started: Instant,
) -> Result<(Option<String>, u32), Problem> {
    let mut command = restic(disk, config);
    command
        .args(["backup", "--json", "--one-file-system"])
        .args(["--host", &config.computer, "--tag", &part.tag]);
    // (a program marks its cache with a file: anyone could, in the Family
    // folder)
    if !shared(&part.folder) {
        command.arg("--exclude-caches");
    }
    for pattern in games_excluded(&part.folder)
        .iter()
        .chain(&excluded(&part.folder))
    {
        command.args(["--exclude", pattern]);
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
    let mut id = None;
    if let Some(stdout) = child.stdout.take() {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            id = copy_made(&line).or(id);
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
    eprint!("{errors}");
    // (3: a file could not be read, the copy of the rest was made)
    if status.success() || status.code() == Some(3) {
        return Ok((id, unread_files(&errors)));
    }
    Err(if host::file(STOPPING).exists() {
        Problem::Stopped
    } else if !crate::device(&config.disk).exists() {
        Problem::Gone
    } else if errors.contains("no space left on device") {
        Problem::Full
    } else {
        Problem::Failed
    })
}

/// How many files the disk could not read, from restic's error lines. Not
/// those that went meanwhile, nor the folders of other programs' own file
/// systems, closed to root: the copy misses nothing there.
fn unread_files(errors: &str) -> u32 {
    let files: BTreeSet<String> = errors
        .lines()
        .filter_map(|line| {
            let line: serde_json::Value = serde_json::from_str(line).ok()?;
            let error = line["error"]["message"].as_str()?.to_lowercase();
            [
                "input/output error",
                "structure needs cleaning",
                "bad message",
            ]
            .iter()
            .any(|words| error.contains(words))
            .then(|| line["item"].as_str().map(str::to_owned))?
        })
        .collect();
    u32::try_from(files.len()).unwrap_or(u32::MAX)
}

/// The bytes looked at so far, from one of restic's status lines
fn bytes_done(line: &str) -> Option<u64> {
    let value: serde_json::Value = serde_json::from_str(line).ok()?;
    (value["message_type"] == "status").then(|| value["bytes_done"].as_u64().unwrap_or(0))
}

/// The id of the copy made, from restic's last line
fn copy_made(line: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(line).ok()?;
    (value["message_type"] == "summary")
        .then(|| value["snapshot_id"].as_str().map(str::to_owned))
        .flatten()
}

/// The seconds left at the speed so far (none in the first half minute:
/// too early to tell)
fn seconds_left(done: u64, total: u64, elapsed: u64) -> Option<u64> {
    (elapsed >= 30 && done > 0).then(|| total.saturating_sub(done).saturating_mul(elapsed) / done)
}

/// Whether KEEP would remove a copy just made: the clock is behind the
/// copies on the drive, and the newest looks like the oldest. None when
/// restic does not say (11: the drive's copies are locked)
fn would_lose(disk: &Path, config: &Config, made: &[String]) -> Option<bool> {
    let output = restic(disk, config)
        .arg("forget")
        .args(KEEP)
        .args(["--dry-run", "--json"])
        .output()
        .ok()?;
    eprint!("{}", String::from_utf8_lossy(&output.stderr));
    if !output.status.success() {
        return None;
    }
    let groups: serde_json::Value = serde_json::from_slice(&output.stdout).ok()?;
    let lost = groups
        .as_array()?
        .iter()
        .filter_map(|group| group["remove"].as_array())
        .flatten()
        .filter_map(|copy| copy["id"].as_str())
        .any(|id| made.iter().any(|made| id.starts_with(made.as_str())));
    Some(lost)
}

/// The copies too old to keep. Once a week, or `now` when room is short,
/// the room they took
fn forget(disk: &Path, config: &Config, now_too: bool) {
    let last = std::fs::read_to_string(host::file(PRUNED))
        .ok()
        .and_then(|text| text.trim().parse::<u64>().ok());
    let prune = now_too || days_since(last, 7);
    let mut command = restic(disk, config);
    command.arg("forget").args(KEEP);
    if prune {
        command.arg("--prune");
    }
    // (a copy open in Files keeps a lock: the room is taken back next time)
    if command.status().is_ok_and(|status| status.success()) && prune {
        let _ = std::fs::write(host::file(PRUNED), now().to_string());
    }
}

/// Whether the computer is shutting down or restarting
fn shutting_down() -> bool {
    host::program("systemctl")
        .arg("is-system-running")
        .output()
        .is_ok_and(|output| String::from_utf8_lossy(&output.stdout).trim() == "stopping")
}

/// After a copy (ExecStopPost): one stopped in the middle (Stop) or cut
/// short (the computer shut down) says so. One that broke off, that it did
/// not work
pub(crate) fn ended() -> u8 {
    let state = crate::state();
    if state.copying {
        let problem = if host::file(STOPPING).exists() {
            Problem::Stopped
        } else if shutting_down() {
            Problem::Cut
        } else {
            Problem::Failed
        };
        ended_with(state, Some(problem));
    }
    let _ = std::fs::remove_file(host::file(backup_files::COPYING));
    let _ = std::fs::remove_file(host::file(STOPPING));
    backup_disk::unmount(&host::file(MOUNTED));
    0
}

#[cfg(test)]
#[path = "backup_copy_tests.rs"]
mod tests;
