// The Family folder: /var/home/Family, which every account of the computer
// sees. The accounts of its group, sterenn-family, add and change files
// there: everyone but a child whose parent turned "Family folder" off in
// Parental controls, who can only open them.
//
// sterenn-family-folder sync     as root: the folder, the group's members, the
//                                board's boxes, what removed accounts leave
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
use std::process::ExitCode;

use sterenn_core::accounts_seen::{Accounts, Gone};
use sterenn_core::backup_files;
use sterenn_core::family_board::{self, Person};
use sterenn_core::host;
use sterenn_core::parental_aside::{self, Aside};
use sterenn_core::parental_rules::Rules;

/// The folder, and the group of the accounts that may write in it
const FOLDER: &str = "/var/home/Family";
const GROUP: &str = "sterenn-family";
/// Where every home folder is
const HOMES: &str = "/var/home";
/// Downloads' torrents, a folder per account's uid (sterenn-torrent@.service)
const TORRENTS: &str = "/var/lib/sterenn-torrent";
/// The journal: a folder per machine id, where each account may read the
/// files of its uid
const JOURNALS: &str = "/var/log/journal";
/// The memory of programs that crashed, passwords included: each account may
/// read the files of its uid
const CORES: &str = "/var/lib/systemd/coredump";
/// The rights of a removed account's home folder, root's then
const CLOSED: u32 = 0o700;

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
}

fn main() -> ExitCode {
    ExitCode::from(command(std::env::args().nth(1).as_deref()))
}

/// What a command does, and what it exits with
fn command(name: Option<&str>) -> u8 {
    let result = match name {
        Some("sync") => sync(),
        Some("session") => session(),
        _ => {
            eprintln!("Usage: sterenn-family-folder sync | session");
            return 2;
        }
    };
    match result {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("Family folder: {error}");
            1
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
    let mut done = Ok(());
    // Again when the accounts changed meanwhile (see share), which can also
    // make it fail
    for _ in 0..3 {
        let passwd = getent(&["passwd"])?;
        done = follow(&passwd);
        if getent(&["passwd"])? == passwd {
            break;
        }
    }
    done
}

/// Everything that follows the accounts: the folder, what removed ones
/// leave, and the family board's boxes, every person's
fn follow(passwd: &str) -> io::Result<()> {
    // (a problem with the folder keeps nothing of a removed account open)
    let mut shared = share();
    let people = family_board::people(passwd);
    if people.is_empty() {
        // (a computer not set up yet, or a damaged list: no one was removed)
        return shared;
    }
    let before = Accounts::load();
    wait_for_homes(&before, &people);
    let now = unix_time();
    let seen = now.map_or_else(|| before.clone(), |now| before.with(&people, now));
    let gone = before.gone(&people, &seen);
    let known = known_uids(passwd, &seen);
    // (an account of a directory may be in no list: asked for by its uid)
    let exists = |uid: u32| {
        known.contains(&uid)
            || !getent(&["passwd", &uid.to_string()]).is_ok_and(|account| account.is_empty())
    };
    // (before they are noted: a uid given again is told from there)
    open_homes(&people);
    close_homes(&gone, exists);
    if now.is_some_and(|now| note_accounts(&before, &seen, &people, now)) {
        // (the rules that came back say whether their child may write there)
        shared = share();
    }
    // (whose board a parent turned off, in Parental controls)
    let off = people
        .iter()
        .filter(|person| Rules::load(&person.user).is_some_and(|rules| !rules.board))
        .map(|person| person.user.clone())
        .collect();
    forget_gone(&gone, exists);
    if let Err(error) = backup_files::forget_left_out(|user| is_gone(user, passwd, &seen)) {
        eprintln!("The family backup's set-up could not be written: {error}");
    }
    let boards = family_board::sync(
        &host::file(family_board::BOXES),
        &host::file(family_board::OFF),
        &people,
        &off,
        &seen,
    );
    if let (Err(_), Err(error)) = (&shared, &boards) {
        eprintln!("The family board could not be prepared: {error}");
    }
    shared.and(boards)
}

/// useradd makes an account's home folder after the account, and that folder
/// tells whose account it is (accounts_seen.rs): waits for those of the new
/// accounts, two seconds at most
fn wait_for_homes(before: &Accounts, people: &[Person]) {
    let ready = |person: &Person| {
        before.uid(&person.user) == Some(person.uid) || host::file(&person.home).exists()
    };
    for _ in 0..20 {
        if people.iter().all(ready) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

/// What removed accounts leave, `gone` among them: the next account given
/// the same uid would find it
fn forget_gone(gone: &[Gone], exists: impl Fn(u32) -> bool) {
    // A uid given again is that of a gone account until this is noted: what
    // comes next is the new account's
    let noted = Accounts::load();
    let taken = |uid| {
        gone.iter()
            .any(|gone| gone.taken && gone.uid == uid && noted.uid(gone.user) != Some(uid))
    };
    let left = |uid| taken(uid) || !exists(uid);
    forget(&host::file(TORRENTS), left, torrents_of);
    forget(&host::file(CORES), left, |name, _| core_of(name));
    forget_journals(left);
}

/// The home folder of a removed account stays, as Settings leaves it, and
/// becomes root's alone. Its group is then the account's uid, which tells
/// whose it was (see open_homes)
fn close_homes(gone: &[Gone], exists: impl Fn(u32) -> bool) {
    for entry in fs::read_dir(host::file(HOMES))
        .into_iter()
        .flatten()
        .flatten()
    {
        let path = entry.path();
        // (a link's own)
        let Ok(found) = entry.metadata() else {
            continue;
        };
        let theirs = |gone: &Gone| {
            gone.uid == found.uid() && gone.lived_in(&path) && (gone.taken || !exists(gone.uid))
        };
        if !found.is_dir() || !gone.iter().any(theirs) {
            continue;
        }
        let closed = fs::set_permissions(&path, Permissions::from_mode(CLOSED))
            .and_then(|()| host::lchown(&path, Some(0), Some(found.uid())));
        match closed {
            Ok(()) => println!("{}: root's, its account is gone", path.display()),
            Err(error) => eprintln!("{}: {error}", path.display()),
        }
    }
}

/// Gives a closed home folder back to the account it was made for, there
/// again: in another version of the system, or made again
fn open_homes(people: &[Person]) {
    let Ok(root) = fs::metadata(host::file(HOMES)).map(|homes| homes.uid()) else {
        return;
    };
    for person in people {
        let path = host::file(&person.home);
        let closed = fs::symlink_metadata(&path).is_ok_and(|home| {
            home.is_dir()
                && (home.uid(), home.gid()) == (root, person.uid)
                && home.mode() & 0o7777 == CLOSED
        });
        if closed && let Err(error) = host::lchown(&path, Some(person.uid), Some(person.gid)) {
            eprintln!("{}: {error}", path.display());
        }
    }
}

/// Makes the folder and sets the group's members
fn share() -> io::Result<()> {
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
        let status = host::program("gpasswd")
            .args(["-M", &list, GROUP])
            .status()?;
        if !status.success() {
            return Err(io::Error::other("gpasswd failed"));
        }
        println!("Accounts that may write in {FOLDER}: {list}");
    }
    Ok(())
}

/// Notes the accounts of the version that runs (accounts_seen.rs), and
/// gives a child back the rules set aside while another version ran:
/// whether one got them
fn note_accounts(before: &Accounts, seen: &Accounts, people: &[Person], now: i64) -> bool {
    // (a home folder tells whose account it is: not while none is in reach,
    // on a disk that is not there for example)
    if people.iter().any(|p| host::file(&p.home).exists())
        && let Err(error) = seen.save(before)
    {
        eprintln!("The accounts could not be noted: {error}");
    }
    let uid = |user: &str| people.iter().find(|p| p.user == user).map(|p| p.uid);
    let mut back = false;
    for (user, done) in parental_aside::bring_back(uid, now) {
        match done {
            Ok(Aside::Back) => {
                println!("{user}: the account is there again, and so are its rules");
                back = true;
            }
            Ok(Aside::Erased) => println!("{user}: the rules set aside are erased"),
            Err(error) => eprintln!("{user}: the rules set aside stay there: {error}"),
        }
    }
    // It does not run while no account has rules
    if back {
        let _ = host::program("systemctl")
            .args(["--no-block", "start", "sterenn-parental-controls.service"])
            .status();
    }
    back
}

/// Seconds since 1970
fn unix_time() -> Option<i64> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?;
    i64::try_from(now.as_secs()).ok()
}

/// The uids that are someone's: the accounts of the version that runs, and
/// those of another one (accounts_seen.rs)
fn known_uids(passwd: &str, seen: &Accounts) -> BTreeSet<u32> {
    passwd
        .lines()
        .filter_map(|line| line.split(':').nth(2)?.parse().ok())
        .chain(seen.waiting().map(|(_, uid)| uid))
        .collect()
}

/// Whether no account has this name, in no version
fn is_gone(user: &str, passwd: &str, seen: &Accounts) -> bool {
    !passwd
        .lines()
        .any(|line| line.split(':').next() == Some(user))
        && !seen.waiting().any(|(waiting, _)| waiting == user)
}

/// Removes what `folder` holds for the uids that are no one's any more
/// (`left`). `whose`: the uid that a file or a folder (true) of this name is
/// for
fn forget(folder: &Path, left: impl Fn(u32) -> bool, whose: impl Fn(&str, bool) -> Option<u32>) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        // (a link is no folder)
        let is_folder = entry.file_type().is_ok_and(|kind| kind.is_dir());
        let name = entry.file_name();
        let uid = name.to_str().and_then(|name| whose(name, is_folder));
        if !uid.is_some_and(&left) {
            continue;
        }
        let path = entry.path();
        let removed = if is_folder {
            fs::remove_dir_all(&path)
        } else {
            fs::remove_file(&path)
        };
        match removed {
            Ok(()) => println!("{}: removed, its account is gone", path.display()),
            Err(error) => eprintln!("{}: {error}", path.display()),
        }
    }
}

/// The uid whose torrents a folder holds
fn torrents_of(name: &str, is_folder: bool) -> Option<u32> {
    is_folder.then(|| name.parse().ok())?
}

/// The journal of a removed account goes. The system's own journal stays.
fn forget_journals(left: impl Fn(u32) -> bool) {
    let machine = fs::read_to_string(host::file("/etc/machine-id")).unwrap_or_default();
    let folder = host::file(JOURNALS).join(machine.trim());
    // journald may have the current one open, and would write the next
    // account's lines in it: archived first, an empty one takes its place
    let current = |name: &str| journal_of(name).is_some_and(|(uid, old)| !old && left(uid));
    let lines_left = fs::read_dir(&folder)
        .into_iter()
        .flatten()
        .flatten()
        .any(|entry| entry.file_name().to_str().is_some_and(current) && has_lines(&entry.path()));
    if lines_left {
        let rotated = host::program("journalctl").arg("--rotate").status();
        if !rotated.is_ok_and(|status| status.success()) {
            eprintln!("The journal of a removed account stays: journalctl --rotate failed");
        }
    }
    forget(&folder, &left, |name, _| {
        journal_of(name).and_then(|(uid, old)| old.then_some(uid))
    });
}

/// A uid that a person's account can have
fn person(uid: &str) -> Option<u32> {
    uid.parse().ok().filter(|uid| (1000..60000).contains(uid))
}

/// The uid of the person whose journal a file is, and whether it is an
/// archived one: user-<uid>.journal, user-<uid>@<when>.journal (or .journal~)
fn journal_of(name: &str) -> Option<(u32, bool)> {
    let name = name.strip_prefix("user-")?;
    if let Some(uid) = name.strip_suffix(".journal").and_then(person) {
        return Some((uid, false));
    }
    let (uid, when) = name.split_once('@')?;
    let archived = when.ends_with(".journal") || when.ends_with(".journal~");
    person(uid).filter(|_| archived).map(|uid| (uid, true))
}

/// The uid of the person whose program crashed, from the name of its memory's
/// file (systemd-coredump): core.<program>.<uid>.<start>.<pid>.<when>.zst,
/// where the program's name holds no dot
fn core_of(name: &str) -> Option<u32> {
    person(name.strip_prefix("core.")?.split('.').nth(1)?)
}

/// Whether a journal's file holds lines
fn has_lines(journal: &Path) -> bool {
    host::program("journalctl")
        .args(["--quiet", "--lines=1", "--output=cat", "--file"])
        .arg(journal)
        .output()
        .is_ok_and(|output| !output.stdout.is_empty())
}

/// The group's id and members, and the accounts that may write in the
/// folder. Read with the account files locked: useradd and the like hold
/// that lock until all their files are written, and the path unit starts
/// this as soon as they close the first one, before the new account is in
/// it.
fn accounts() -> io::Result<(u32, BTreeSet<String>, BTreeSet<String>)> {
    let locked = host::lock_accounts();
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
    // (gpasswd takes the lock itself)
    if locked {
        host::unlock_accounts();
    }
    accounts
}

/// The accounts or groups of the system (/etc's files and the system's own
/// in /usr/lib)
fn getent(args: &[&str]) -> io::Result<String> {
    let output = host::program("getent").args(args).output()?;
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
/// group too). The others may open it
fn make_folder(gid: u32) -> io::Result<()> {
    let folder = &host::file(FOLDER);
    match fs::symlink_metadata(folder) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            fs::create_dir(folder)?;
            // The security label of its place
            let _ = host::program("restorecon").arg(folder).status();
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
        host::lchown(folder, Some(0), Some(gid))?;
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
    let folder = &host::file(FOLDER);
    let Ok(metadata) = fs::metadata(folder) else {
        // (not made yet: at the next login)
        return Ok(());
    };
    let home = PathBuf::from(host::env("HOME").ok_or_else(|| io::Error::other("no home folder"))?);
    // Alone on the computer, the folder would be one more place for nothing
    if people(&getent(&["passwd"])?).len() >= 2
        && let Err(error) = add_places(&home)
    {
        eprintln!("Family folder: the places could not be added: {error}");
    }
    let me = fs::metadata(host::file("/proc/self"))?.uid();
    if !in_group(
        &fs::read_to_string(host::file("/proc/self/status"))?,
        metadata.gid(),
    ) {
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
    host::env(variable)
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
        .find_map(|variable| host::env(variable).filter(|v| !v.is_empty()))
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
/// group, read for the others (a child who may only open them). Folders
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
/// links (the same file elsewhere would get the rights too). A file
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
    let mut watcher = Watcher::new(me, group)?;
    watcher.scan(folder);
    let mut buffer = vec![0_u8; 64 * 1024];
    loop {
        let read = watcher.events.read(&mut buffer)?;
        watcher.handle(&buffer[..read], folder);
    }
}

impl Watcher {
    /// For the files of `me`, to give to `group`. Nothing watched yet
    fn new(me: u32, group: u32) -> io::Result<Watcher> {
        // SAFETY: inotify_init1() takes a plain flag
        let fd = unsafe { inotify_init1(IN_CLOEXEC) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: a descriptor just opened, which nothing else holds: the
        // File owns it and closes it
        let events = unsafe { File::from_raw_fd(fd) };
        Ok(Watcher {
            events,
            dirs: HashMap::new(),
            me,
            group,
        })
    }

    /// What the events read at once ask for
    fn handle(&mut self, events: &[u8], folder: &Path) {
        let mut rescan = false;
        for (wd, mask, name) in parse_events(events) {
            if mask & IN_Q_OVERFLOW != 0 {
                rescan = true;
            } else if mask & IN_IGNORED != 0 {
                self.dirs.remove(&wd);
            } else if let Some(dir) = self.dirs.get(&wd)
                && !name.is_empty()
            {
                let path = dir.join(OsStr::from_bytes(name));
                if mask & IN_ISDIR != 0 && mask & IN_MOVED_TO != 0 {
                    rescan = true;
                } else if mask & IN_ISDIR != 0 && mask & IN_CREATE != 0 {
                    self.scan(&path);
                } else {
                    self.fix(&path);
                }
            }
        }
        if rescan {
            self.rescan(folder);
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
#[path = "family_folder_tests.rs"]
mod tests;
