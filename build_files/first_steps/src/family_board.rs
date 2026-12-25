// The family board's boxes: notes left between the accounts of the
// computer (the window: board.rs). Each account has a box in BOXES, where
// the others may drop a file but neither list nor read (mode 1733, sticky),
// made by `sterenn-family-folder sync` as root. A note's author is the
// owner of its file, never something written in it.
//
// A box holds notes, <32 hex>.note (JSON {"v": 1, "all": bool, "text",
// "answers"}, 0644), and receipts: <32 hex>.seen and <32 hex>.read, left by
// the one who was shown, or who read, the note of that id. Whoever reads a
// box checks every file before trusting it, and deletes what does not
// belong.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, OpenOptions, Permissions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use crate::accounts_seen::Accounts;
use crate::host;

/// Where the boxes are, one folder per account
pub const BOXES: &str = "/var/lib/sterenn/board";
/// Whose board a parent turned off: an empty file per account, made then,
/// <login>.<user id>. Its box is root's until the board is on again: it
/// keeps what it holds, and its person no longer sees it
pub const OFF: &str = "/var/lib/sterenn/board-off";
/// A note's length, in characters, and its lines at most
pub const MAX_CHARS: usize = 140;
pub const MAX_LINES: usize = 4;
/// How long a note stays once read, with its reader and its author: 30 days
pub const KEPT: i64 = 30 * 24 * 3600;
/// The notes of one author waiting in one box, at most
pub const PENDING: usize = 10;
/// The receipts of one reader in one box, at most: two for each note
const RECEIPTS: usize = 2 * PENDING;
/// A file's size at most: the JSON of the longest note, with room
const MAX_BYTES: u64 = 2048;
/// How long a file that has no place in a box is left there, in seconds:
/// one read while its author writes it is whole a moment later
const WRITING: i64 = 60;
/// A box: others drop files and cannot list it
const BOX_MODE: u32 = 0o1733;

// (no libc crate here: Linux's values)
const O_NOFOLLOW: i32 = 0o400_000;
const O_NONBLOCK: i32 = 0o4000;
const O_NOCTTY: i32 = 0o400;

/// What a file of a box is
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Note,
    /// A note was read
    Receipt,
    /// A note was shown: a notification, the window
    Seen,
}

impl Kind {
    fn extension(self) -> &'static str {
        match self {
            Kind::Note => "note",
            Kind::Receipt => "read",
            Kind::Seen => "seen",
        }
    }
}

/// A note found in one's box
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    pub id: String,
    /// Its author: the file's owner
    pub from: u32,
    /// Left for the whole family (one copy in each box)
    pub all: bool,
    pub text: String,
    /// The words of the note it answers, as its author quotes them
    pub answers: Option<String>,
    /// When it was left (seconds since 1970), never later than the file's
    /// change time, which its author cannot set
    pub written: i64,
}

/// A note one left was shown to someone, or read
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Receipt {
    pub id: String,
    pub reader: u32,
    pub at: i64,
    /// Read (else only shown)
    pub read: bool,
}

impl Receipt {
    pub fn kind(&self) -> Kind {
        if self.read { Kind::Receipt } else { Kind::Seen }
    }
}

/// What one's box holds, once checked
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Contents {
    /// Newest first
    pub notes: Vec<Note>,
    pub receipts: Vec<Receipt>,
}

/// Another account with a box
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Other {
    pub user: String,
    pub uid: u32,
    /// When a parent turned its board off (None: it takes part)
    pub off: Option<i64>,
}

/// The boxes there are
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Boxes {
    /// This account's (None: it has none, or a parent turned it off)
    pub mine: Option<PathBuf>,
    /// The others', by login
    pub others: Vec<Other>,
}

/// The boxes as the account `login` (user id `me`) sees them
pub fn boxes(login: &str, me: u32) -> Boxes {
    let mut found = Boxes::default();
    let off = turned_off(&host::file(OFF));
    for entry in fs::read_dir(host::file(BOXES))
        .into_iter()
        .flatten()
        .flatten()
    {
        let Ok(metadata) = fs::symlink_metadata(entry.path()) else {
            continue;
        };
        let Ok(user) = entry.file_name().into_string() else {
            continue;
        };
        if !metadata.is_dir() || box_of(&user).is_none() {
            continue;
        }
        let (uid, off) = match off.get(&user) {
            Some((uid, since)) => (*uid, Some(*since)),
            None => (metadata.uid(), None),
        };
        if user == login {
            found.mine = (uid == me && off.is_none()).then(|| entry.path());
        } else if uid != me {
            found.others.push(Other { user, uid, off });
        }
    }
    found.others.sort_by(|a, b| a.user.cmp(&b.user));
    found
}

/// The boards turned off, by login: the account's user id, and since when
fn turned_off(marks: &Path) -> BTreeMap<String, (u32, i64)> {
    fs::read_dir(marks)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|mark| {
            let name = mark.file_name().into_string().ok()?;
            let (user, uid) = name.rsplit_once('.')?;
            let since = fs::symlink_metadata(mark.path()).ok()?.mtime();
            Some((user.to_owned(), (uid.parse().ok()?, since)))
        })
        .collect()
}

/// The box of an account (None: not a name a box can have)
pub fn box_of(user: &str) -> Option<PathBuf> {
    let fits = !user.is_empty() && !user.starts_with('.') && !user.contains('/');
    fits.then(|| host::file(BOXES).join(user))
}

/// A note's words as they are kept: trimmed, at most MAX_CHARS characters
/// on MAX_LINES lines, no control characters but the line break, none of
/// the marks that turn text around (None: not a note)
pub fn valid_text(text: &str) -> Option<String> {
    let text = text.replace("\r\n", "\n");
    let text = text.trim();
    let count = text.chars().count();
    let fits = (1..=MAX_CHARS).contains(&count) && text.lines().count() <= MAX_LINES;
    let clean = text
        .chars()
        .all(|c| c == '\n' || !(c.is_control() || turns_text(c)));
    (fits && clean).then(|| text.to_owned())
}

/// The invisible marks that change the direction of the text after them
/// (also kept out of downloaded files' names: downloads_files.rs)
pub fn turns_text(c: char) -> bool {
    matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

/// A file's id and kind from its name (None: no file of a box)
fn parse_name(name: &str) -> Option<(String, Kind)> {
    let (id, extension) = name.split_once('.')?;
    let kind = match extension {
        "note" => Kind::Note,
        "read" => Kind::Receipt,
        "seen" => Kind::Seen,
        _ => return None,
    };
    let hex = id.len() == 32
        && id
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase());
    hex.then(|| (id.to_owned(), kind))
}

/// A new id: 16 random bytes, in hex
fn new_id() -> io::Result<String> {
    let mut bytes = [0u8; 16];
    File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// The note's JSON as its file holds it
fn note_json(all: bool, text: &str, answers: Option<&str>) -> String {
    let mut note = serde_json::json!({"v": 1, "all": all, "text": text});
    if let Some(answers) = answers {
        note["answers"] = answers.into();
    }
    note.to_string()
}

/// Whether a note went to everyone, its words and those it answers, from
/// its file (one of a newer version too, for what it holds that this one
/// knows)
fn parse_note(content: &str) -> Option<(bool, String, Option<String>)> {
    let value: serde_json::Value = serde_json::from_str(content).ok()?;
    if !value["v"].as_u64().is_some_and(|version| version >= 1) {
        return None;
    }
    let all = value["all"].as_bool()?;
    let text = valid_text(value["text"].as_str()?)?;
    let answers = value["answers"].as_str().and_then(valid_text);
    Some((all, text, answers))
}

/// Reads one's own box: the notes of the accounts with a box (`others`) and
/// the receipts of the notes one left. Deletes what has no place there: a
/// file that is not a note or a receipt, of someone else, dropped by
/// someone whose board was off, and what one account left past the newest
/// PENDING notes and RECEIPTS receipts.
pub fn read(dir: &Path, me: u32, others: &[Other], now: i64) -> io::Result<Contents> {
    let mut contents = Contents::default();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name();
        let path = entry.path();
        let parsed = name.to_str().and_then(parse_name);
        match parsed.and_then(|(id, kind)| check(&path, id, kind, me, others)) {
            Some(Found::Note(note)) => contents.notes.push(note),
            Some(Found::Receipt(receipt)) => contents.receipts.push(receipt),
            None if being_written(&path, now) => {}
            None => throw_away(&path),
        }
    }
    // Newest first. Past the most one account may leave, the oldest go
    contents
        .notes
        .sort_by(|a, b| b.written.cmp(&a.written).then(a.id.cmp(&b.id)));
    contents
        .receipts
        .sort_by(|a, b| b.at.cmp(&a.at).then(a.id.cmp(&b.id)));
    let mut room = Room::of(PENDING);
    contents
        .notes
        .retain(|note| room.take(note.from) || dropped(dir, &note.id, Kind::Note));
    let mut room = Room::of(RECEIPTS);
    contents
        .receipts
        .retain(|receipt| room.take(receipt.reader) || dropped(dir, &receipt.id, receipt.kind()));
    Ok(contents)
}

/// Whether an entry of a box changed so lately that its author may still
/// be writing it
fn being_written(path: &Path, now: i64) -> bool {
    fs::symlink_metadata(path).is_ok_and(|metadata| now - metadata.ctime() < WRITING)
}

/// How many files each account may still have in a box
struct Room {
    most: usize,
    taken: BTreeMap<u32, usize>,
}

impl Room {
    fn of(most: usize) -> Room {
        Room {
            most,
            taken: BTreeMap::new(),
        }
    }

    /// One more file of `uid`: whether it fits
    fn take(&mut self, uid: u32) -> bool {
        let count = self.taken.entry(uid).or_default();
        *count += 1;
        *count <= self.most
    }
}

/// Deletes a file past the most its author may leave: not kept (false)
fn dropped(dir: &Path, id: &str, kind: Kind) -> bool {
    throw_away(&dir.join(format!("{id}.{}", kind.extension())));
    false
}

enum Found {
    Note(Note),
    Receipt(Receipt),
}

/// One file of one's box, checked on what was opened, never on its name
/// alone: a link, a pipe or a device opens as something else
fn check(path: &Path, id: String, kind: Kind, me: u32, others: &[Other]) -> Option<Found> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(O_NOFOLLOW | O_NONBLOCK | O_NOCTTY)
        .open(path)
        .ok()?;
    let metadata = file.metadata().ok()?;
    let from = metadata.uid();
    let changed = metadata.ctime();
    let author = others.iter().find(|other| other.uid == from)?;
    if !metadata.is_file()
        || metadata.nlink() != 1
        || metadata.len() > MAX_BYTES
        || from == me
        || author.off.is_some_and(|since| changed > since)
    {
        return None;
    }
    let written = metadata.mtime().min(changed);
    match kind {
        Kind::Note => {
            let mut content = String::new();
            (&file).take(MAX_BYTES).read_to_string(&mut content).ok()?;
            let (all, text, answers) = parse_note(&content)?;
            Some(Found::Note(Note {
                id,
                from,
                all,
                text,
                answers,
                written,
            }))
        }
        Kind::Receipt | Kind::Seen => Some(Found::Receipt(Receipt {
            id,
            reader: from,
            at: written,
            read: kind == Kind::Receipt,
        })),
    }
}

/// Deletes an entry of one's box. What cannot go (another's folder that
/// is not empty) stays, never read
fn throw_away(path: &Path) {
    if fs::remove_file(path).is_err() {
        let _ = fs::remove_dir(path);
    }
}

/// The box of another account, checked before a file is dropped there: a
/// folder owned by that account. A receipt also goes in one owned by root,
/// as the boxes' folder is: its board is off, and gets it once on again
fn their_box(dir: &Path, owner: u32, kind: Kind) -> io::Result<()> {
    let metadata = fs::symlink_metadata(dir)?;
    let off = || {
        let boxes = dir
            .parent()
            .and_then(|boxes| fs::symlink_metadata(boxes).ok());
        kind != Kind::Note && boxes.is_some_and(|boxes| boxes.uid() == metadata.uid())
    };
    if metadata.is_dir() && (metadata.uid() == owner || off()) {
        Ok(())
    } else {
        Err(io::Error::other("not that account's box"))
    }
}

/// Drops a file in another account's box, readable by its owner
fn drop_file(dir: &Path, owner: u32, id: &str, kind: Kind, content: &str) -> io::Result<()> {
    their_box(dir, owner, kind)?;
    let path = dir.join(format!("{id}.{}", kind.extension()));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .custom_flags(O_NOFOLLOW)
        .mode(0o644)
        .open(&path)?;
    // (whatever the umask: the box's owner reads it)
    file.set_permissions(Permissions::from_mode(0o644))?;
    file.write_all(content.as_bytes())
}

/// Leaves a note in the box of the account `owner`, with the words of the
/// note it answers: its id
pub fn drop_note(
    dir: &Path,
    owner: u32,
    all: bool,
    text: &str,
    answers: Option<&str>,
) -> io::Result<String> {
    let text = valid_text(text).ok_or_else(|| io::Error::other("not a note"))?;
    let id = new_id()?;
    let content = note_json(all, &text, answers);
    drop_file(dir, owner, &id, Kind::Note, &content)?;
    Ok(id)
}

/// Whether a note left in a box is there no more: read, or gone with the
/// box (false when that cannot be said)
pub fn gone(dir: &Path, id: &str) -> bool {
    let path = dir.join(format!("{id}.{}", Kind::Note.extension()));
    fs::symlink_metadata(path).is_err_and(|error| error.kind() == io::ErrorKind::NotFound)
}

/// Tells a note's author, in their box, that it was read. Told already is
/// fine.
pub fn drop_receipt(dir: &Path, owner: u32, id: &str) -> io::Result<()> {
    drop_mark(dir, owner, id, Kind::Receipt)
}

/// Tells a note's author, in their box, that it was shown (a notification,
/// the window). Told already is fine.
pub fn drop_seen(dir: &Path, owner: u32, id: &str) -> io::Result<()> {
    drop_mark(dir, owner, id, Kind::Seen)
}

fn drop_mark(dir: &Path, owner: u32, id: &str, kind: Kind) -> io::Result<()> {
    if parse_name(&format!("{id}.{}", kind.extension())).is_none() {
        return Err(io::Error::other("not a note's id"));
    }
    match drop_file(dir, owner, id, kind, "") {
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(()),
        told => told,
    }
}

/// Takes a note or a receipt out of a box: the box's owner, or the one who
/// dropped it (the box is sticky). Gone already is fine.
pub fn remove(dir: &Path, id: &str, kind: Kind) -> io::Result<()> {
    if parse_name(&format!("{id}.{}", kind.extension())).is_none() {
        return Err(io::Error::other("not a note's id"));
    }
    match fs::remove_file(dir.join(format!("{id}.{}", kind.extension()))) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

// ---------------------------------------------------------------------------
// The boxes, as root (sterenn-family-folder sync)
// ---------------------------------------------------------------------------

/// An account that may have a box
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Person {
    pub user: String,
    pub uid: u32,
    pub gid: u32,
    /// Its home folder
    pub home: String,
}

/// The accounts of people (not the system's), from the passwd database:
/// regular ids, a home under /home, a shell to log in with (the Family
/// folder's rule)
pub fn people(passwd: &str) -> Vec<Person> {
    passwd
        .lines()
        .filter_map(|line| {
            let fields: Vec<&str> = line.split(':').collect();
            let [user, _, uid, gid, _, home, shell] = fields[..] else {
                return None;
            };
            let uid: u32 = uid.parse().ok()?;
            let gid: u32 = gid.parse().ok()?;
            ((1000..60000).contains(&uid)
                && (home.starts_with("/home/") || home.starts_with("/var/home/"))
                && !shell.ends_with("/nologin")
                && !shell.ends_with("/false")
                && box_of(user).is_some())
            .then(|| Person {
                user: user.to_owned(),
                uid,
                gid,
                home: home.to_owned(),
            })
        })
        .collect()
}

/// The name of an account's mark in OFF
fn mark(user: &str, uid: u32) -> String {
    format!("{user}.{uid}")
}

/// Gives each of `people` its box in `root`, owned by them, and removes
/// every other entry there, with what it holds. A box found with another
/// owner (an account made again under the same name) starts empty. For
/// `off`, the logins whose board a parent turned off, the box is root's and
/// `marks` gets a file. The box of an account that only another version of
/// the system has (`seen`) stays, hidden: no one is offered to write to it.
pub fn sync(
    root: &Path,
    marks: &Path,
    people: &[Person],
    off: &BTreeSet<String>,
    seen: &Accounts,
) -> io::Result<()> {
    folder(root)?;
    folder(marks)?;
    let wanted: BTreeMap<&str, &Person> = people.iter().map(|p| (p.user.as_str(), p)).collect();
    let waiting: BTreeMap<&str, u32> = seen.waiting().collect();
    // A mark already there stays: its time is when the board was turned off
    let names: BTreeSet<String> = people
        .iter()
        .map(|person| mark(&person.user, person.uid))
        .chain(seen.waiting().map(|(user, uid)| mark(user, uid)))
        .collect();
    clear(marks, |name, metadata| {
        metadata.is_file() && names.contains(name)
    })?;
    let marked = turned_off(marks);
    let admin = fs::symlink_metadata(root)?;
    // (root's while its board is off)
    let is_box = |metadata: &fs::Metadata, user: &str, uid: u32| {
        metadata.is_dir()
            && (metadata.uid() == uid
                || (metadata.uid() == admin.uid() && marked.contains_key(user)))
    };
    let there = |path: &Path, user: &str, uid: u32| {
        fs::symlink_metadata(path).is_ok_and(|metadata| is_box(&metadata, user, uid))
    };
    for person in people {
        let (hidden, path) = (hidden_box(root, &person.user), root.join(&person.user));
        if there(&hidden, &person.user, person.uid) && fs::symlink_metadata(&path).is_err() {
            fs::rename(hidden, path)?;
        }
    }
    for (user, uid) in seen.waiting() {
        let (hidden, path) = (hidden_box(root, user), root.join(user));
        if there(&path, user, uid) && fs::symlink_metadata(&hidden).is_err() {
            fs::rename(path, hidden)?;
        }
    }
    clear(root, |name, metadata| match name.strip_prefix('.') {
        Some(user) => waiting
            .get(user)
            .is_some_and(|uid| is_box(metadata, user, *uid)),
        None => wanted
            .get(name)
            .is_some_and(|person| is_box(metadata, name, person.uid)),
    })?;
    for person in people {
        let path = root.join(&person.user);
        let mark = marks.join(mark(&person.user, person.uid));
        let since = marked.get(&person.user).map(|(_, since)| *since);
        let is_off = off.contains(&person.user);
        if is_off && since.is_none() {
            File::create_new(&mark)?;
        }
        if fs::symlink_metadata(&path).is_err() {
            fs::create_dir(&path)?;
        }
        let metadata = fs::symlink_metadata(&path)?;
        if let Some(since) = since
            && !is_off
            && metadata.uid() == admin.uid()
        {
            forget_since(root, person, since)?;
        }
        let (uid, gid) = if is_off {
            (admin.uid(), admin.gid())
        } else {
            (person.uid, person.gid)
        };
        if metadata.uid() != uid || metadata.gid() != gid {
            host::lchown(&path, Some(uid), Some(gid))?;
        }
        if metadata.mode() & 0o7777 != BOX_MODE {
            fs::set_permissions(&path, Permissions::from_mode(BOX_MODE))?;
        }
        // (last: until then, its board is off)
        if !is_off && since.is_some() {
            fs::remove_file(&mark)?;
        }
    }
    Ok(())
}

/// Throws away what was dropped by hand while the board of `person` was
/// off, since `since`: notes in its box, and all that it left in the
/// others'. The receipts in its box stay.
fn forget_since(root: &Path, person: &Person, since: i64) -> io::Result<()> {
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let own = entry.file_name() == person.user.as_str();
        for file in fs::read_dir(entry.path())? {
            let file = file?;
            // (taken out meanwhile)
            let Ok(metadata) = fs::symlink_metadata(file.path()) else {
                continue;
            };
            let receipt = file
                .file_name()
                .to_str()
                .and_then(parse_name)
                .is_some_and(|(_, kind)| kind != Kind::Note);
            let barred = if own {
                !receipt
            } else {
                metadata.uid() == person.uid
            };
            if barred && metadata.ctime() > since {
                throw_away(&file.path());
            }
        }
    }
    Ok(())
}

/// Where the box of an account of another version waits (a name box_of
/// refuses)
fn hidden_box(root: &Path, user: &str) -> PathBuf {
    root.join(format!(".{user}"))
}

/// A folder of root's that everyone can read, made when it is not there
fn folder(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::create_dir(path)?;
        }
        Err(error) => return Err(error),
        Ok(metadata) if !metadata.is_dir() => {
            return Err(io::Error::other(format!(
                "{} is not a folder",
                path.display()
            )));
        }
        Ok(_) => {}
    }
    if fs::symlink_metadata(path)?.mode() & 0o7777 != 0o755 {
        fs::set_permissions(path, Permissions::from_mode(0o755))?;
    }
    Ok(())
}

/// Removes the entries of a folder that `keep` does not want
fn clear(folder: &Path, keep: impl Fn(&str, &fs::Metadata) -> bool) -> io::Result<()> {
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let path = entry.path();
        let metadata = fs::symlink_metadata(&path)?;
        let kept = entry
            .file_name()
            .to_str()
            .is_some_and(|name| keep(name, &metadata));
        if kept {
            continue;
        }
        if metadata.is_dir() {
            fs::remove_dir_all(&path)?;
        } else {
            fs::remove_file(&path)?;
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "family_board_tests.rs"]
mod tests;
