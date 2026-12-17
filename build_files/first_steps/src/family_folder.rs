// The Family folder: /var/home/Family, which every account of the computer
// sees. The accounts of its group, sterenn-family, add and change files
// there: everyone but a child whose parent turned "Family folder" off in
// Parental controls, who can only open them.
//
// sterenn-family-folder sync     as root: the folder, the group's members,
//                                the family board's boxes (family_board.rs)
// sterenn-family-folder session  as each person, at login: the folder among
//                                the file manager's places, the person's
//                                files there kept writable by the group
//
// What starts them and how the rights work: docs/architecture.md.

use std::collections::{BTreeSet, HashMap};
use std::ffi::{CString, OsStr};
use std::fs::{self, File, OpenOptions, Permissions};
use std::io::{self, Read};
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use sterenn_core::family_board;
use sterenn_core::parental_rules::Rules;

/// The folder, and the group of the accounts that may write in it
const FOLDER: &str = "/var/home/Family";
const GROUP: &str = "sterenn-family";
/// Downloads' torrents, a folder per account's uid (sterenn-torrent@.service)
const TORRENTS: &str = "/var/lib/sterenn-torrent";

// (no libc crate here: Linux's values)
const IN_CLOEXEC: i32 = 0o2_000_000;
const IN_ATTRIB: u32 = 0x4;
const IN_MOVED_TO: u32 = 0x80;
const IN_CREATE: u32 = 0x100;
const IN_Q_OVERFLOW: u32 = 0x4000;
const IN_IGNORED: u32 = 0x8000;
const IN_ONLYDIR: u32 = 0x0100_0000;
const IN_DONT_FOLLOW: u32 = 0x0200_0000;
const IN_EXCL_UNLINK: u32 = 0x0400_0000;
const IN_ISDIR: u32 = 0x4000_0000;
/// struct inotify_event, before its name
const EVENT_HEADER: usize = 16;
const O_NOCTTY: i32 = 0o400;
const O_NONBLOCK: i32 = 0o4000;

unsafe extern "C" {
    fn inotify_init1(flags: i32) -> i32;
    fn inotify_add_watch(fd: i32, path: *const std::ffi::c_char, mask: u32) -> i32;
    fn inotify_rm_watch(fd: i32, wd: i32) -> i32;
    fn lckpwdf() -> i32;
    fn ulckpwdf() -> i32;
}

fn main() -> ExitCode {
    let result = match std::env::args().nth(1).as_deref() {
        Some("sync") => sync(),
        Some("session") => session(),
        _ => {
            eprintln!("Usage: sterenn-family-folder sync | session");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Family folder: {error}");
            ExitCode::FAILURE
        }
    }
}

// ---------------------------------------------------------------------------
// The folder and its group (root)
// ---------------------------------------------------------------------------

/// Makes the folder and sets the group's members: at startup, and when an
/// account or a child's rules change (the sterenn-family-folder path units).
/// A change reaches a session at its next login.
fn sync() -> io::Result<()> {
    // Looks again once the group is set: the path unit does not watch
    // while this runs, so an account that changes meanwhile would wait for
    // the next change. A few times at most, should something else keep
    // changing the group.
    for _ in 0..5 {
        let (gid, members, writers) = accounts()?;
        make_folder(gid)?;
        if writers == members {
            break;
        }
        let list = writers.iter().cloned().collect::<Vec<_>>().join(",");
        let status = Command::new("gpasswd")
            .args(["-M", &list, GROUP])
            .status()?;
        if !status.success() {
            return Err(io::Error::other("gpasswd failed"));
        }
        println!("Accounts that may write in {FOLDER}: {list}");
    }
    // The family board's boxes: every person's, but a child's whose parent
    // turned "Family board" off
    let passwd = getent(&["passwd"])?;
    let people: Vec<_> = family_board::people(&passwd)
        .into_iter()
        .filter(|person| Rules::load(&person.user).is_none_or(|rules| rules.board))
        .collect();
    forget_torrents(Path::new(TORRENTS), &passwd);
    family_board::sync(Path::new(family_board::BOXES), &people)
}

/// The torrents of a removed account: their folder goes, else the next
/// account given the same uid would find them
fn forget_torrents(root: &Path, passwd: &str) {
    let uids: BTreeSet<&str> = passwd
        .lines()
        .filter_map(|line| line.split(':').nth(2))
        .collect();
    for entry in fs::read_dir(root).into_iter().flatten().flatten() {
        let name = entry.file_name();
        let Some(uid) = name.to_str().filter(|name| name.parse::<u32>().is_ok()) else {
            continue;
        };
        let folder = fs::symlink_metadata(entry.path()).is_ok_and(|data| data.is_dir());
        if !folder || uids.contains(uid) {
            continue;
        }
        let path = entry.path();
        match fs::remove_dir_all(&path) {
            Ok(()) => println!("{}: removed, no account has this uid now", path.display()),
            Err(error) => eprintln!("{}: {error}", path.display()),
        }
    }
}

/// The group's id and members, and the accounts that may write in the
/// folder. Read with the account files locked: useradd and the like hold
/// that lock until all their files are written, and the path unit starts
/// this as soon as they close the first one, before the new account is in
/// it.
fn accounts() -> io::Result<(u32, BTreeSet<String>, BTreeSet<String>)> {
    // SAFETY: no argument; waits for the lock, 15 s at most
    let locked = unsafe { lckpwdf() } == 0;
    if !locked {
        eprintln!("Family folder: the account files are read without their lock");
    }
    let read = || {
        let (gid, members) = group(&getent(&["group", GROUP])?)
            .ok_or_else(|| io::Error::other(format!("no {GROUP} group (systemd-sysusers)")))?;
        let writers = people(&getent(&["passwd"])?)
            .into_iter()
            .filter(|user| Rules::load(user).is_none_or(|rules| rules.family_folder))
            .collect();
        Ok((gid, members, writers))
    };
    let accounts = read();
    if locked {
        // SAFETY: no argument; gpasswd takes the lock itself
        unsafe { ulckpwdf() };
    }
    accounts
}

/// The accounts or groups of the system (/etc's files and the system's own
/// in /usr/lib)
fn getent(args: &[&str]) -> io::Result<String> {
    let output = Command::new("getent").args(args).output()?;
    // (2: not found)
    if !output.status.success() && output.status.code() != Some(2) {
        return Err(io::Error::other(format!(
            "getent {} failed",
            args.join(" ")
        )));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// The folder, root's, in the group, setgid (what is made in it gets the
/// group too); the others may open it
fn make_folder(gid: u32) -> io::Result<()> {
    let folder = Path::new(FOLDER);
    match fs::symlink_metadata(folder) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            fs::create_dir(folder)?;
            // The security label of its place
            let _ = Command::new("restorecon").arg(folder).status();
        }
        Err(error) => return Err(error),
        Ok(metadata) if !metadata.is_dir() => {
            return Err(io::Error::other(format!("{FOLDER} is not a folder")));
        }
        Ok(_) => {}
    }
    // (/var/home is root's: no one else can put something else there)
    let metadata = fs::symlink_metadata(folder)?;
    if metadata.uid() != 0 || metadata.gid() != gid {
        std::os::unix::fs::lchown(folder, Some(0), Some(gid))?;
    }
    if metadata.mode() & 0o7777 != 0o2775 {
        fs::set_permissions(folder, Permissions::from_mode(0o2775))?;
    }
    Ok(())
}

/// The accounts of people (not the system's), from the passwd database: regular
/// ids, a home under /home, a shell to log in with
fn people(passwd: &str) -> Vec<String> {
    passwd
        .lines()
        .filter_map(|line| {
            let fields: Vec<&str> = line.split(':').collect();
            let [user, _, uid, _, _, home, shell] = fields[..] else {
                return None;
            };
            let uid: u32 = uid.parse().ok()?;
            ((1000..60000).contains(&uid)
                && (home.starts_with("/home/") || home.starts_with("/var/home/"))
                && !shell.ends_with("/nologin")
                && !shell.ends_with("/false"))
            .then(|| user.to_owned())
        })
        .collect()
}

/// The group's id and members, from the group database
fn group(text: &str) -> Option<(u32, BTreeSet<String>)> {
    text.lines().find_map(|line| {
        let mut fields = line.split(':');
        if fields.next()? != GROUP {
            return None;
        }
        let gid = fields.nth(1)?.parse().ok()?;
        let members = fields
            .next()
            .unwrap_or_default()
            .split(',')
            .filter(|member| !member.is_empty())
            .map(str::to_owned)
            .collect();
        Some((gid, members))
    })
}

// ---------------------------------------------------------------------------
// Each session
// ---------------------------------------------------------------------------

/// Once the computer has two accounts, puts the folder in COSMIC Files'
/// sidebar and in GTK's bookmarks, once: a place the user removes stays
/// removed. Then gives the user's files there the group and its rights as
/// they arrive: a file moved in keeps its own (rw-r--r--, the user's
/// group), a copy those of the original. Each session sees to its own
/// files, so nothing runs as root on them.
fn session() -> io::Result<()> {
    let folder = Path::new(FOLDER);
    let Ok(metadata) = fs::metadata(folder) else {
        // (not made yet: at the next login)
        return Ok(());
    };
    let home =
        PathBuf::from(std::env::var_os("HOME").ok_or_else(|| io::Error::other("no home folder"))?);
    // Alone on the computer, the folder would be one more place for nothing
    if people(&getent(&["passwd"])?).len() >= 2
        && let Err(error) = add_places(&home)
    {
        eprintln!("Family folder: the places could not be added: {error}");
    }
    let me = fs::metadata("/proc/self")?.uid();
    if !in_group(&fs::read_to_string("/proc/self/status")?, metadata.gid()) {
        // Only open the files: nothing to keep writable
        return Ok(());
    }
    watch(folder, me, metadata.gid())
}

/// The folder in COSMIC Files' sidebar and GTK's bookmarks, once
fn add_places(home: &Path) -> io::Result<()> {
    let state =
        xdg_dir("XDG_STATE_HOME", home, ".local/state").join("sterenn/family-folder-places");
    if state.exists() {
        return Ok(());
    }
    let name = folder_name(&language());
    let config = xdg_dir("XDG_CONFIG_HOME", home, ".config");
    let favorites = config.join("cosmic/com.system76.CosmicFiles/v1/favorites");
    let text = fs::read_to_string(&favorites).ok();
    if let Some(text) = with_favorite(text.as_deref(), name) {
        write(&favorites, &text)?;
    }
    let bookmarks = config.join("gtk-3.0/bookmarks");
    if let Some(text) = with_bookmark(&fs::read_to_string(&bookmarks).unwrap_or_default(), name) {
        write(&bookmarks, &text)?;
    }
    write(&state, "")
}

fn xdg_dir(variable: &str, home: &Path, default: &str) -> PathBuf {
    std::env::var_os(variable)
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute())
        .unwrap_or_else(|| home.join(default))
}

/// Written whole or not at all (COSMIC Files reads its settings again as
/// soon as they change)
fn write(path: &Path, text: &str) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let new = path.with_extension("new");
    fs::write(&new, text)?;
    fs::rename(&new, path)
}

fn language() -> String {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|variable| std::env::var(variable).ok().filter(|v| !v.is_empty()))
        .unwrap_or_default()
}

/// The folder's name in the user's language: those of the Sterenn OS
/// website, like the Games folder (/usr/libexec/sterenn-games-folder)
fn folder_name(language: &str) -> &'static str {
    match language.get(..2) {
        Some("fr") => "Famille",
        Some("de") => "Familie",
        Some("es") => "Familia",
        Some("it") => "Famiglia",
        Some("nl") => "Familie",
        Some("pl") => "Rodzina",
        Some("pt") => "Família",
        _ => "Family",
    }
}

/// COSMIC Files' favorites with the folder after the home: None when it is
/// there already, or the file is not understood. Without a file, COSMIC
/// Files' own list (config.rs, Config::default)
fn with_favorite(text: Option<&str>, name: &str) -> Option<String> {
    let mut entries = match text {
        Some(text) if text.contains(FOLDER) => return None,
        Some(text) => entries(text)?,
        None => [
            "Home",
            "Documents",
            "Downloads",
            "Music",
            "Pictures",
            "Videos",
        ]
        .map(str::to_owned)
        .to_vec(),
    };
    let after_home = entries
        .iter()
        .position(|entry| entry == "Home")
        .map_or(0, |at| at + 1);
    entries.insert(
        after_home,
        format!("Named(\n        path: \"{FOLDER}\",\n        name: \"{name}\",\n    )"),
    );
    let mut text = String::from("[\n");
    for entry in entries {
        text.push_str(&format!("    {entry},\n"));
    }
    text.push_str("]\n");
    Some(text)
}

/// The entries of a RON list, as written (split at its own commas, not
/// those in an entry's parentheses or strings)
fn entries(text: &str) -> Option<Vec<String>> {
    let inner = text.trim().strip_prefix('[')?.strip_suffix(']')?;
    let mut entries = Vec::new();
    let mut entry = String::new();
    let (mut depth, mut in_string, mut escaped) = (0_i32, false, false);
    for c in inner.chars() {
        if in_string {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_string = false;
            }
        } else {
            match c {
                '"' => in_string = true,
                '(' | '[' | '{' => depth += 1,
                ')' | ']' | '}' => depth -= 1,
                ',' if depth == 0 => {
                    entries.push(std::mem::take(&mut entry));
                    continue;
                }
                _ => {}
            }
        }
        entry.push(c);
    }
    if depth != 0 || in_string {
        return None;
    }
    entries.push(entry);
    Some(
        entries
            .into_iter()
            .map(|entry| entry.trim().to_owned())
            .filter(|entry| !entry.is_empty())
            .collect(),
    )
}

/// GTK's bookmarks ("URI name" lines) with the folder at the end, or None
/// when it is there already
fn with_bookmark(text: &str, name: &str) -> Option<String> {
    let uri = format!("file://{FOLDER}");
    if text
        .lines()
        .any(|line| line.split(' ').next() == Some(uri.as_str()))
    {
        return None;
    }
    let mut text = text.to_owned();
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(&format!("{uri} {name}\n"));
    Some(text)
}

/// Whether the process has the group (the "Groups:" line of
/// /proc/self/status)
fn in_group(status: &str, gid: u32) -> bool {
    status
        .lines()
        .find_map(|line| line.strip_prefix("Groups:"))
        .is_some_and(|groups| {
            groups
                .split_whitespace()
                .any(|group| group.parse() == Ok(gid))
        })
}

// ---------------------------------------------------------------------------
// The user's files in the folder
// ---------------------------------------------------------------------------

/// The rights a file or folder of the folder gets: read and write for the
/// group, read for the others (a child who may only open them); folders
/// setgid, so that what is made in them is in the group. A program keeps
/// its execute rights, never setuid or setgid ones.
fn wanted_mode(mode: u32, dir: bool) -> u32 {
    let mode = mode & 0o7777;
    if dir {
        mode | 0o2775
    } else {
        let execute = if mode & 0o100 != 0 { 0o011 } else { 0 };
        (mode & !0o6000) | 0o664 | execute
    }
}

/// Gives a file or folder of the user the group and its rights. Symbolic
/// links are left alone (never followed), and so are files with other hard
/// links (the same file elsewhere would get the rights too); a file
/// replaced between the check and the change is left alone too.
fn fix(path: &Path, me: u32, group: u32) -> io::Result<()> {
    let before = fs::symlink_metadata(path)?;
    let kind = before.file_type();
    let dir = kind.is_dir();
    if before.uid() != me || !(kind.is_file() || dir) || (kind.is_file() && before.nlink() > 1) {
        return Ok(());
    }
    if before.gid() == group && before.mode() & 0o7777 == wanted_mode(before.mode(), dir) {
        return Ok(());
    }
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(O_NOCTTY | O_NONBLOCK)
        .open(path)?;
    let now = file.metadata()?;
    if (now.dev(), now.ino()) != (before.dev(), before.ino()) {
        return Ok(());
    }
    if now.gid() != group {
        std::os::unix::fs::fchown(&file, None, Some(group))?;
    }
    // (after the group: changing it drops a file's setgid right)
    file.set_permissions(Permissions::from_mode(wanted_mode(now.mode(), dir)))
}

struct Watcher {
    events: File,
    /// The watched folders, by watch descriptor
    dirs: HashMap<i32, PathBuf>,
    me: u32,
    group: u32,
}

impl Watcher {
    /// Watches a folder and all those in it, and fixes what they hold.
    /// Each folder is watched before it is read, so that nothing made in
    /// between is missed.
    fn scan(&mut self, top: &Path) {
        let mut stack = vec![top.to_path_buf()];
        while let Some(dir) = stack.pop() {
            self.fix(&dir);
            if !self.add_watch(&dir) {
                continue;
            }
            let Ok(entries) = fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                match entry.file_type() {
                    Ok(kind) if kind.is_dir() => stack.push(entry.path()),
                    Ok(kind) if kind.is_file() => self.fix(&entry.path()),
                    _ => {}
                }
            }
        }
    }

    fn add_watch(&mut self, dir: &Path) -> bool {
        let Ok(path) = CString::new(dir.as_os_str().as_bytes()) else {
            return false;
        };
        let mask =
            IN_CREATE | IN_MOVED_TO | IN_ATTRIB | IN_ONLYDIR | IN_DONT_FOLLOW | IN_EXCL_UNLINK;
        // SAFETY: the path is a NUL-terminated string that lives until the
        // call returns
        let wd = unsafe { inotify_add_watch(self.events.as_raw_fd(), path.as_ptr(), mask) };
        if wd < 0 {
            return false;
        }
        self.dirs.insert(wd, dir.to_path_buf());
        true
    }

    /// Everything again: after lost events, or a folder moved (the paths
    /// of the folders in it changed). Folders no longer there are no
    /// longer watched.
    fn rescan(&mut self, top: &Path) {
        let before = std::mem::take(&mut self.dirs);
        self.scan(top);
        for wd in before.keys().filter(|wd| !self.dirs.contains_key(wd)) {
            // SAFETY: plain integers
            unsafe { inotify_rm_watch(self.events.as_raw_fd(), *wd) };
        }
    }

    fn fix(&self, path: &Path) {
        if let Err(error) = fix(path, self.me, self.group)
            && !matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::PermissionDenied
            )
        {
            eprintln!("Family folder: {}: {error}", path.display());
        }
    }
}

fn watch(folder: &Path, me: u32, group: u32) -> io::Result<()> {
    // SAFETY: inotify_init1() takes a plain flag
    let fd = unsafe { inotify_init1(IN_CLOEXEC) };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: a descriptor just opened, which nothing else holds: the File
    // owns it and closes it
    let events = unsafe { File::from_raw_fd(fd) };
    let mut watcher = Watcher {
        events,
        dirs: HashMap::new(),
        me,
        group,
    };
    watcher.scan(folder);
    let mut buffer = vec![0_u8; 64 * 1024];
    loop {
        let read = watcher.events.read(&mut buffer)?;
        let mut rescan = false;
        for (wd, mask, name) in parse_events(&buffer[..read]) {
            if mask & IN_Q_OVERFLOW != 0 {
                rescan = true;
            } else if mask & IN_IGNORED != 0 {
                watcher.dirs.remove(&wd);
            } else if let Some(dir) = watcher.dirs.get(&wd)
                && !name.is_empty()
            {
                let path = dir.join(OsStr::from_bytes(name));
                if mask & IN_ISDIR != 0 && mask & IN_MOVED_TO != 0 {
                    rescan = true;
                } else if mask & IN_ISDIR != 0 && mask & IN_CREATE != 0 {
                    watcher.scan(&path);
                } else {
                    watcher.fix(&path);
                }
            }
        }
        if rescan {
            watcher.rescan(folder);
        }
    }
}

/// The events read at once: watch descriptor, mask and name (without its
/// NUL padding)
fn parse_events(buffer: &[u8]) -> Vec<(i32, u32, &[u8])> {
    let mut events = Vec::new();
    let mut at = 0;
    while at + EVENT_HEADER <= buffer.len() {
        let field = |offset: usize| {
            let bytes = &buffer[at + offset..at + offset + 4];
            u32::from_ne_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
        };
        let (wd, mask, length) = (field(0) as i32, field(4), field(12) as usize);
        let end = (at + EVENT_HEADER + length).min(buffer.len());
        let name = &buffer[at + EVENT_HEADER..end];
        let name = &name[..name.iter().position(|&b| b == 0).unwrap_or(name.len())];
        events.push((wd, mask, name));
        at += EVENT_HEADER + length;
    }
    events
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn people_are_the_accounts_to_log_in_with() {
        let passwd = "root:x:0:0:root:/root:/bin/bash\n\
                      lea:x:1001:1001:Léa:/var/home/lea:/bin/bash\n\
                      tom:x:1000:1000:Tom:/home/tom:/usr/bin/zsh\n\
                      gone:x:1002:1002::/var/home/gone:/usr/sbin/nologin\n\
                      nobody:x:65534:65534:Kernel Overflow User:/:/usr/sbin/nologin\n\
                      service:x:1003:1003::/var/lib/service:/bin/bash\n";
        assert_eq!(people(passwd), ["lea", "tom"]);
    }

    #[test]
    fn group_members() {
        let text = "wheel:x:10:tom\nsterenn-family:x:975:lea,tom\nfamily:x:1005:\n";
        let (gid, members) = group(text).unwrap();
        assert_eq!(gid, 975);
        assert_eq!(members.into_iter().collect::<Vec<_>>(), ["lea", "tom"]);
        assert!(group("sterenn-family:x:975:\n").unwrap().1.is_empty());
        assert!(group("wheel:x:10:tom\n").is_none());
    }

    #[test]
    fn names_in_the_website_languages() {
        assert_eq!(folder_name("fr_CH.UTF-8"), "Famille");
        assert_eq!(folder_name("nl_BE.UTF-8"), "Familie");
        assert_eq!(folder_name("pl_PL.UTF-8"), "Rodzina");
        assert_eq!(folder_name("pt_BR.UTF-8"), "Família");
        assert_eq!(folder_name("C.UTF-8"), "Family");
        assert_eq!(folder_name(""), "Family");
    }

    #[test]
    fn favorite_after_the_home() {
        let named =
            "    Named(\n        path: \"/var/home/Family\",\n        name: \"Famille\",\n    ),\n";
        // COSMIC Files' own list
        assert_eq!(
            with_favorite(None, "Famille").unwrap(),
            format!(
                "[\n    Home,\n{named}    Documents,\n    Downloads,\n    Music,\n    Pictures,\n    Videos,\n]\n"
            )
        );
        // The user's, as written, with its own places
        let text = "[\n    Home,\n    Path(\"/var/home/tom/Projets, 2026\"),\n    Named(\n        path: \"/mnt/photos\",\n        name: \"Photos (NAS)\",\n    ),\n]";
        assert_eq!(
            with_favorite(Some(text), "Famille").unwrap(),
            format!(
                "[\n    Home,\n{named}    Path(\"/var/home/tom/Projets, 2026\"),\n    Named(\n        path: \"/mnt/photos\",\n        name: \"Photos (NAS)\",\n    ),\n]\n"
            )
        );
        // No home in the list: first
        assert!(
            with_favorite(Some("[Documents]"), "Family")
                .unwrap()
                .starts_with("[\n    Named(")
        );
        // Once, and never in a file not understood
        let added = with_favorite(None, "Famille").unwrap();
        assert_eq!(with_favorite(Some(&added), "Famille"), None);
        assert_eq!(with_favorite(Some("[Home, Path(\"/x\""), "Famille"), None);
        assert_eq!(with_favorite(Some("Home"), "Famille"), None);
    }

    #[test]
    fn bookmark_once() {
        assert_eq!(
            with_bookmark("", "Famille").unwrap(),
            "file:///var/home/Family Famille\n"
        );
        let text = with_bookmark("file:///var/home/tom/Projets Projets", "Famille").unwrap();
        assert_eq!(
            text,
            "file:///var/home/tom/Projets Projets\nfile:///var/home/Family Famille\n"
        );
        assert_eq!(with_bookmark(&text, "Family"), None);
    }

    #[test]
    fn groups_of_the_process() {
        let status = "Name:\tsterenn-family\nGid:\t1000\t1000\t1000\t1000\nGroups:\t10 975 1000 \n";
        assert!(in_group(status, 975));
        assert!(!in_group(status, 97));
        assert!(!in_group("Groups:\n", 975));
    }

    #[test]
    fn rights_in_the_folder() {
        assert_eq!(wanted_mode(0o100_644, false), 0o664);
        assert_eq!(wanted_mode(0o600, false), 0o664);
        assert_eq!(wanted_mode(0o755, false), 0o775);
        assert_eq!(wanted_mode(0o6755, false), 0o775);
        assert_eq!(wanted_mode(0o040_755, true), 0o2775);
        assert_eq!(wanted_mode(0o700, true), 0o2775);
    }

    #[test]
    fn events_from_the_kernel() {
        let mut buffer = Vec::new();
        for (wd, mask, name) in [(1_i32, IN_CREATE, &b"photo.jpg"[..]), (2, IN_IGNORED, b"")] {
            let length = if name.is_empty() { 0 } else { 16 };
            buffer.extend(wd.to_ne_bytes());
            buffer.extend(mask.to_ne_bytes());
            buffer.extend(0_u32.to_ne_bytes());
            buffer.extend((length as u32).to_ne_bytes());
            let mut padded = name.to_vec();
            padded.resize(length, 0);
            buffer.extend(padded);
        }
        assert_eq!(
            parse_events(&buffer),
            [(1, IN_CREATE, &b"photo.jpg"[..]), (2, IN_IGNORED, &b""[..])]
        );
    }

    #[test]
    fn cut_events() {
        // A header cut short, a name longer than what was read, a length
        // that would go past the end of memory: no panic, nothing past the
        // buffer
        let event = |length: u32, name: &[u8]| {
            let mut bytes = Vec::new();
            bytes.extend(7_i32.to_ne_bytes());
            bytes.extend(IN_CREATE.to_ne_bytes());
            bytes.extend(0_u32.to_ne_bytes());
            bytes.extend(length.to_ne_bytes());
            bytes.extend(name);
            bytes
        };
        assert!(parse_events(&[]).is_empty());
        assert!(parse_events(&event(0, b"")[..10]).is_empty());
        assert_eq!(
            parse_events(&event(16, b"cut")),
            [(7, IN_CREATE, &b"cut"[..])]
        );
        assert_eq!(
            parse_events(&event(u32::MAX, b"x\0")),
            [(7, IN_CREATE, &b"x"[..])]
        );
        let mut two = event(16, b"a.txt\0\0\0\0\0\0\0\0\0\0\0");
        two.extend(&event(0, b"")[..12]);
        assert_eq!(parse_events(&two), [(7, IN_CREATE, &b"a.txt"[..])]);
    }

    #[test]
    fn a_gone_account_s_torrents_go() {
        let root = std::env::temp_dir().join(format!("sterenn-torrents-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for name in ["1001/files", "1002/files", "config"] {
            fs::create_dir_all(root.join(name)).unwrap();
        }
        fs::write(root.join("1003"), "").unwrap();
        forget_torrents(&root, "lea:x:1001:1001::/var/home/lea:/bin/bash\n");
        assert!(root.join("1001/files").is_dir());
        assert!(!root.join("1002").exists());
        // (what is not an account's folder stays)
        assert!(root.join("config").is_dir());
        assert!(root.join("1003").is_file());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn own_files_get_the_rights() {
        let dir = std::env::temp_dir().join(format!("sterenn-family-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("sub")).unwrap();
        let me = fs::metadata("/proc/self").unwrap().uid();
        // (the user's own group: changing to it needs no other right)
        let group = fs::metadata(&dir).unwrap().gid();
        let file = dir.join("sub/list.txt");
        fs::write(&file, "milk").unwrap();
        fs::set_permissions(&file, Permissions::from_mode(0o600)).unwrap();
        fs::set_permissions(dir.join("sub"), Permissions::from_mode(0o700)).unwrap();
        // A link to a private file is not followed
        let private = dir.join("private.txt");
        fs::write(&private, "secret").unwrap();
        fs::set_permissions(&private, Permissions::from_mode(0o600)).unwrap();
        std::os::unix::fs::symlink(&private, dir.join("sub/link")).unwrap();
        // Nor is a file with another hard link
        let linked = dir.join("sub/linked.txt");
        fs::hard_link(&private, &linked).unwrap();

        // (only the fixes: no watches on /dev/null)
        let watcher = Watcher {
            events: File::open("/dev/null").unwrap(),
            dirs: HashMap::new(),
            me,
            group,
        };
        for path in [dir.join("sub"), file.clone(), dir.join("sub/link"), linked] {
            watcher.fix(&path);
        }
        let mode = |path: &Path| fs::symlink_metadata(path).unwrap().mode() & 0o7777;
        assert_eq!(mode(&file), 0o664);
        assert_eq!(mode(&dir.join("sub")), 0o2775);
        assert_eq!(mode(&private), 0o600);
        fs::remove_dir_all(&dir).unwrap();
    }
}
