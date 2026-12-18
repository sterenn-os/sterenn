// The family board's boxes: notes left between the accounts of the
// computer (the window: board.rs). No service of its own: each account
// that takes part has a box in BOXES, its own folder, where the others may
// drop a file but neither list nor read the box (mode 1733, sticky), made
// by `sterenn-family-folder sync` as root. A note's author is the owner of
// its file, never something written in it.
//
// A box holds notes, <32 hex>.note (JSON {"v": 1, "all": bool, "text"},
// 0644), and receipts: <32 hex>.seen (the note of that id, left by the
// box's owner, was shown to the receipt's owner) and <32 hex>.read (they
// read it). Whoever reads a box checks every file before trusting it, and
// deletes what does not belong.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, OpenOptions, Permissions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

/// Where the boxes are, one folder per account
pub const BOXES: &str = "/var/lib/sterenn/board";
/// A note's length, in characters, and its lines at most
pub const MAX_CHARS: usize = 140;
pub const MAX_LINES: usize = 4;
/// How long a note stays, unread, on the board: a week
pub const KEPT: i64 = 7 * 24 * 3600;
/// The notes of one author waiting in one box, at most
pub const PENDING: usize = 10;
/// A file's size at most: the JSON of the longest note, with room
const MAX_BYTES: u64 = 2048;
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

/// What one's box holds, once checked
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Contents {
    /// Newest first
    pub notes: Vec<Note>,
    pub receipts: Vec<Receipt>,
}

/// The box of an account (None: not a name a box can have)
pub fn box_of(user: &str) -> Option<PathBuf> {
    let fits = !user.is_empty() && !user.starts_with('.') && !user.contains('/');
    fits.then(|| Path::new(BOXES).join(user))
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
fn note_json(all: bool, text: &str) -> String {
    serde_json::json!({"v": 1, "all": all, "text": text}).to_string()
}

/// A note's words and whether it went to everyone, from its file (one of a
/// newer version too, for what it holds that this one knows)
fn parse_note(content: &str) -> Option<(bool, String)> {
    let value: serde_json::Value = serde_json::from_str(content).ok()?;
    if !value["v"].as_u64().is_some_and(|version| version >= 1) {
        return None;
    }
    let all = value["all"].as_bool()?;
    let text = valid_text(value["text"].as_str()?)?;
    Some((all, text))
}

/// Reads one's own box: the notes of the accounts that take part
/// (`authors`, those with a box) and the receipts of the notes one left.
/// Deletes what has no place there: a file that is not a note or a
/// receipt, of someone else, older than a week, and the notes of one
/// author past the PENDING newest.
pub fn read(dir: &Path, me: u32, authors: &BTreeSet<u32>, now: i64) -> io::Result<Contents> {
    let mut contents = Contents::default();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name();
        let path = entry.path();
        let parsed = name.to_str().and_then(parse_name);
        match parsed.and_then(|(id, kind)| check(&path, id, kind, me, authors, now)) {
            Some(Found::Note(note)) => contents.notes.push(note),
            Some(Found::Receipt(receipt)) => contents.receipts.push(receipt),
            None => throw_away(&path),
        }
    }
    // Newest first; past PENDING notes of one author, the oldest go
    contents
        .notes
        .sort_by(|a, b| b.written.cmp(&a.written).then(a.id.cmp(&b.id)));
    let mut per_author: BTreeMap<u32, usize> = BTreeMap::new();
    contents.notes.retain(|note| {
        let count = per_author.entry(note.from).or_default();
        *count += 1;
        if *count > PENDING {
            throw_away(&dir.join(format!("{}.note", note.id)));
        }
        *count <= PENDING
    });
    Ok(contents)
}

enum Found {
    Note(Note),
    Receipt(Receipt),
}

/// One file of one's box, checked on what was opened, never on its name
/// alone: a link, a pipe or a device opens as something else
fn check(
    path: &Path,
    id: String,
    kind: Kind,
    me: u32,
    authors: &BTreeSet<u32>,
    now: i64,
) -> Option<Found> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(O_NOFOLLOW | O_NONBLOCK | O_NOCTTY)
        .open(path)
        .ok()?;
    let metadata = file.metadata().ok()?;
    let from = metadata.uid();
    let changed = metadata.ctime();
    if !metadata.is_file()
        || metadata.nlink() != 1
        || metadata.len() > MAX_BYTES
        || from == me
        || !authors.contains(&from)
        || now - changed > KEPT
    {
        return None;
    }
    let written = metadata.mtime().min(changed);
    match kind {
        Kind::Note => {
            let mut content = String::new();
            (&file).take(MAX_BYTES).read_to_string(&mut content).ok()?;
            let (all, text) = parse_note(&content)?;
            Some(Found::Note(Note {
                id,
                from,
                all,
                text,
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

/// Deletes an entry of one's box; what cannot go (another's folder that
/// is not empty) stays, never read
fn throw_away(path: &Path) {
    if fs::remove_file(path).is_err() {
        let _ = fs::remove_dir(path);
    }
}

/// The box of another account, checked before a file is dropped there:
/// a folder owned by that account
fn their_box(dir: &Path, owner: u32) -> io::Result<()> {
    let metadata = fs::symlink_metadata(dir)?;
    if metadata.is_dir() && metadata.uid() == owner {
        Ok(())
    } else {
        Err(io::Error::other("not that account's box"))
    }
}

/// Drops a file in another account's box, readable by its owner
fn drop_file(dir: &Path, owner: u32, id: &str, kind: Kind, content: &str) -> io::Result<()> {
    their_box(dir, owner)?;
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

/// Leaves a note in the box of the account `owner`: its id
pub fn drop_note(dir: &Path, owner: u32, all: bool, text: &str) -> io::Result<String> {
    let text = valid_text(text).ok_or_else(|| io::Error::other("not a note"))?;
    let id = new_id()?;
    drop_file(dir, owner, &id, Kind::Note, &note_json(all, &text))?;
    Ok(id)
}

/// Tells a note's author, in their box, that it was read
pub fn drop_receipt(dir: &Path, owner: u32, id: &str) -> io::Result<()> {
    drop_mark(dir, owner, id, Kind::Receipt)
}

/// Tells a note's author, in their box, that it was shown (a notification,
/// the window). Told already is fine.
pub fn drop_seen(dir: &Path, owner: u32, id: &str) -> io::Result<()> {
    match drop_mark(dir, owner, id, Kind::Seen) {
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(()),
        told => told,
    }
}

fn drop_mark(dir: &Path, owner: u32, id: &str, kind: Kind) -> io::Result<()> {
    if parse_name(&format!("{id}.{}", kind.extension())).is_none() {
        return Err(io::Error::other("not a note's id"));
    }
    drop_file(dir, owner, id, kind, "")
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
            })
        })
        .collect()
}

/// Gives each of `people` its box in `root`, owned by them, and removes
/// every other entry there, with what it holds. A box found with another
/// owner (an account made again under the same name) starts empty.
pub fn sync(root: &Path, people: &[Person]) -> io::Result<()> {
    match fs::symlink_metadata(root) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            if let Some(parent) = root.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::create_dir(root)?;
        }
        Err(error) => return Err(error),
        Ok(metadata) if !metadata.is_dir() => {
            return Err(io::Error::other(format!(
                "{} is not a folder",
                root.display()
            )));
        }
        Ok(_) => {}
    }
    if fs::symlink_metadata(root)?.mode() & 0o7777 != 0o755 {
        fs::set_permissions(root, Permissions::from_mode(0o755))?;
    }
    let wanted: BTreeMap<&str, &Person> = people.iter().map(|p| (p.user.as_str(), p)).collect();
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let path = entry.path();
        let metadata = fs::symlink_metadata(&path)?;
        let keep = entry
            .file_name()
            .to_str()
            .and_then(|name| wanted.get(name))
            .is_some_and(|person| metadata.is_dir() && metadata.uid() == person.uid);
        if !keep {
            if metadata.is_dir() {
                fs::remove_dir_all(&path)?;
            } else {
                fs::remove_file(&path)?;
            }
        }
    }
    for person in people {
        let path = root.join(&person.user);
        if fs::symlink_metadata(&path).is_err() {
            fs::create_dir(&path)?;
        }
        let metadata = fs::symlink_metadata(&path)?;
        if metadata.uid() != person.uid || metadata.gid() != person.gid {
            crate::host::lchown(&path, Some(person.uid), Some(person.gid))?;
        }
        if metadata.mode() & 0o7777 != BOX_MODE {
            fs::set_permissions(&path, Permissions::from_mode(BOX_MODE))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    fn me() -> (u32, u32) {
        let metadata = fs::metadata("/proc/self").unwrap();
        (metadata.uid(), metadata.gid())
    }

    fn now() -> i64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64
    }

    /// A folder of the test's own, under the build's temporary folder
    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("sterenn-board-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_newer_note_is_read_for_what_it_knows() {
        let newer = r#"{"v":2,"all":true,"text":"Dinner at 7","seen":[]}"#;
        assert_eq!(parse_note(newer), Some((true, "Dinner at 7".to_owned())));
        assert_eq!(parse_note(r#"{"v":0,"all":true,"text":"Hi"}"#), None);
        assert_eq!(parse_note(r#"{"all":true,"text":"Hi"}"#), None);
    }

    #[test]
    fn words_of_a_note() {
        assert_eq!(
            valid_text("  Sunday lunch is at Grandma’s. \n"),
            Some("Sunday lunch is at Grandma’s.".into())
        );
        assert_eq!(valid_text("a\r\nb"), Some("a\nb".into()));
        assert_eq!(
            valid_text(&"é".repeat(MAX_CHARS)).map(|t| t.chars().count()),
            Some(MAX_CHARS)
        );
        assert_eq!(valid_text(&"é".repeat(MAX_CHARS + 1)), None);
        assert_eq!(valid_text("   "), None);
        assert_eq!(valid_text("1\n2\n3\n4"), Some("1\n2\n3\n4".into()));
        assert_eq!(valid_text("1\n2\n3\n4\n5"), None);
        assert_eq!(valid_text("bell\u{7}"), None);
        assert_eq!(valid_text("tab\there"), None);
        assert_eq!(valid_text("abc\u{202e}fed"), None);
    }

    #[test]
    fn names_of_files() {
        let id = "0123456789abcdef0123456789abcdef";
        assert_eq!(
            parse_name(&format!("{id}.note")),
            Some((id.into(), Kind::Note))
        );
        assert_eq!(
            parse_name(&format!("{id}.read")),
            Some((id.into(), Kind::Receipt))
        );
        assert_eq!(
            parse_name(&format!("{id}.seen")),
            Some((id.into(), Kind::Seen))
        );
        assert_eq!(parse_name(&format!("{id}.txt")), None);
        assert_eq!(parse_name(&format!("{}.note", id.to_uppercase())), None);
        assert_eq!(parse_name("../x.note"), None);
        assert_eq!(parse_name("short.note"), None);
        assert!(box_of("lea").is_some());
        assert!(box_of("..").is_none() && box_of("a/b").is_none() && box_of("").is_none());
    }

    #[test]
    fn people_of_passwd() {
        let passwd = "root:x:0:0:root:/root:/bin/bash\n\
                      lea:x:1001:1001:Léa:/var/home/lea:/bin/bash\n\
                      tom:x:1002:1002::/home/tom:/usr/sbin/nologin\n\
                      gdm:x:42:42::/var/lib/gdm:/sbin/nologin";
        assert_eq!(
            people(passwd),
            vec![Person {
                user: "lea".into(),
                uid: 1001,
                gid: 1001
            }]
        );
    }

    #[test]
    fn notes_and_receipts() {
        let (uid, _) = me();
        let dir = scratch("box");
        // Another account's note, as the box's owner sees it: the test is
        // both, so "me" is someone else here
        let authors = BTreeSet::from([uid]);
        let id = drop_note(&dir, uid, true, " Sunday lunch is at Grandma’s. ").unwrap();
        drop_seen(&dir, uid, &id).unwrap();
        // (shown again: told already)
        drop_seen(&dir, uid, &id).unwrap();
        drop_receipt(&dir, uid, &id).unwrap();
        let mut found = read(&dir, uid + 1, &authors, now()).unwrap();
        found.receipts.sort_by_key(|receipt| receipt.read);
        assert_eq!(found.notes.len(), 1);
        assert_eq!(found.notes[0].text, "Sunday lunch is at Grandma’s.");
        assert!(found.notes[0].all);
        assert_eq!(
            found.receipts,
            vec![
                Receipt {
                    id: id.clone(),
                    reader: uid,
                    at: found.receipts[0].at,
                    read: false,
                },
                Receipt {
                    id: id.clone(),
                    reader: uid,
                    at: found.receipts[1].at,
                    read: true,
                }
            ]
        );
        assert_eq!(
            fs::metadata(dir.join(format!("{id}.note"))).unwrap().mode() & 0o777,
            0o644
        );
        // The same id again: never over another file
        assert!(drop_file(&dir, uid, &id, Kind::Note, "{}").is_err());
        // Taken out, then gone already
        remove(&dir, &id, Kind::Note).unwrap();
        remove(&dir, &id, Kind::Note).unwrap();
        assert!(remove(&dir, "../../x", Kind::Note).is_err());
        // Not a box of that account
        assert!(drop_note(&dir, uid + 1, false, "Hi").is_err());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn what_has_no_place_in_a_box() {
        let (uid, _) = me();
        let dir = scratch("junk");
        let authors = BTreeSet::from([uid]);
        let note = |id: &str, content: &str| {
            fs::write(dir.join(format!("{id}.note")), content).unwrap();
        };
        let good = note_json(false, "Can I have my earphones back?");
        note("00000000000000000000000000000001", &good);
        // Another name, too big, not JSON, too long a text, a link, a pipe,
        // a second link to a file, a folder
        fs::write(dir.join("hello.txt"), "hi").unwrap();
        note("00000000000000000000000000000002", &" ".repeat(3000));
        note("00000000000000000000000000000003", "not json");
        note(
            "00000000000000000000000000000004",
            &note_json(false, &"x".repeat(200)),
        );
        symlink(
            dir.join("00000000000000000000000000000001.note"),
            dir.join("00000000000000000000000000000005.note"),
        )
        .unwrap();
        let fifo = dir.join("00000000000000000000000000000006.note");
        assert!(
            std::process::Command::new("mkfifo")
                .arg(&fifo)
                .status()
                .unwrap()
                .success()
        );
        let elsewhere = scratch("elsewhere");
        let other = elsewhere.join("note");
        fs::write(&other, &good).unwrap();
        fs::hard_link(&other, dir.join("00000000000000000000000000000007.note")).unwrap();
        fs::create_dir(dir.join("00000000000000000000000000000008.note")).unwrap();
        let found = read(&dir, uid + 1, &authors, now()).unwrap();
        assert_eq!(found.notes.len(), 1);
        assert_eq!(found.notes[0].id, "00000000000000000000000000000001");
        let left: Vec<String> = fs::read_dir(&dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(left.len(), 1, "{left:?}");
        // An author without a box, oneself, a note past a week
        assert!(
            read(&dir, uid + 1, &BTreeSet::new(), now())
                .unwrap()
                .notes
                .is_empty()
        );
        note("00000000000000000000000000000001", &good);
        assert!(read(&dir, uid, &authors, now()).unwrap().notes.is_empty());
        note("00000000000000000000000000000001", &good);
        assert!(
            read(&dir, uid + 1, &authors, now() + KEPT + 60)
                .unwrap()
                .notes
                .is_empty()
        );
        fs::remove_dir_all(&dir).unwrap();
        fs::remove_dir_all(&elsewhere).unwrap();
    }

    #[test]
    fn ten_notes_of_one_author() {
        let (uid, _) = me();
        let dir = scratch("ten");
        for i in 0..PENDING + 2 {
            drop_note(&dir, uid, false, &format!("Note {i}")).unwrap();
        }
        let found = read(&dir, uid + 1, &BTreeSet::from([uid]), now()).unwrap();
        assert_eq!(found.notes.len(), PENDING);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), PENDING);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn boxes_made_and_removed() {
        let (uid, gid) = me();
        let root = scratch("root").join("board");
        let lea = Person {
            user: "lea".into(),
            uid,
            gid,
        };
        sync(&root, std::slice::from_ref(&lea)).unwrap();
        let metadata = fs::metadata(root.join("lea")).unwrap();
        assert_eq!(metadata.mode() & 0o7777, BOX_MODE);
        assert_eq!(fs::metadata(&root).unwrap().mode() & 0o7777, 0o755);
        // Its mode put back; what is not a box goes
        fs::set_permissions(root.join("lea"), Permissions::from_mode(0o777)).unwrap();
        fs::create_dir_all(root.join("tom/inside")).unwrap();
        fs::write(root.join("stray"), "").unwrap();
        sync(&root, std::slice::from_ref(&lea)).unwrap();
        assert_eq!(
            fs::metadata(root.join("lea")).unwrap().mode() & 0o7777,
            BOX_MODE
        );
        let left: Vec<_> = fs::read_dir(&root)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(left, vec![std::ffi::OsString::from("lea")]);
        // No one left: no box
        sync(&root, &[]).unwrap();
        assert_eq!(fs::read_dir(&root).unwrap().count(), 0);
        fs::remove_dir_all(root.parent().unwrap()).unwrap();
    }

    #[test]
    fn a_note_stays_a_week() {
        let (uid, _) = me();
        let dir = scratch("week");
        let authors = BTreeSet::from([uid]);
        let id = drop_note(&dir, uid, false, "Back at six").unwrap();
        let changed = fs::metadata(dir.join(format!("{id}.note")))
            .unwrap()
            .ctime();
        let notes = |now| read(&dir, uid + 1, &authors, now).unwrap().notes.len();
        // Six days on, then a week to the second: still there; then gone
        assert_eq!(notes(changed + 6 * 24 * 3600), 1);
        assert_eq!(notes(changed + KEPT), 1);
        assert_eq!(notes(changed + KEPT + 1), 0);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_largest_file_a_box_takes() {
        let (uid, _) = me();
        let dir = scratch("largest");
        let note = note_json(false, "Fits");
        let padded = |bytes: u64| format!("{note}{}", " ".repeat(bytes as usize - note.len()));
        fs::write(
            dir.join("0000000000000000000000000000000a.note"),
            padded(MAX_BYTES),
        )
        .unwrap();
        fs::write(
            dir.join("0000000000000000000000000000000b.note"),
            padded(MAX_BYTES + 1),
        )
        .unwrap();
        let found = read(&dir, uid + 1, &BTreeSet::from([uid]), now()).unwrap();
        assert_eq!(found.notes.len(), 1);
        assert_eq!(found.notes[0].id, "0000000000000000000000000000000a");
        // What is not a file stays in its place: an error
        fs::create_dir(dir.join("0000000000000000000000000000000c.note")).unwrap();
        assert!(remove(&dir, "0000000000000000000000000000000c", Kind::Note).is_err());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn boxes_only_in_a_folder() {
        let dir = scratch("in-a-folder");
        // A file in its place is left as it is
        let file = dir.join("board");
        fs::write(&file, "").unwrap();
        fs::set_permissions(&file, Permissions::from_mode(0o600)).unwrap();
        assert!(sync(&file, &[]).is_err());
        assert_eq!(fs::metadata(&file).unwrap().mode() & 0o7777, 0o600);
        assert_eq!(
            sync(&file.join("board"), &[]).unwrap_err().kind(),
            io::ErrorKind::NotADirectory
        );
        // Its rights put back
        let root = dir.join("boxes");
        fs::create_dir(&root).unwrap();
        fs::set_permissions(&root, Permissions::from_mode(0o700)).unwrap();
        sync(&root, &[]).unwrap();
        assert_eq!(fs::metadata(&root).unwrap().mode() & 0o7777, 0o755);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn each_box_is_its_owner_s() {
        let host = crate::host::Host::new("board-owners");
        let (uid, gid) = me();
        let root = host.path("/var/lib/sterenn/board");
        let person = |user: &str, uid, gid| Person {
            user: user.into(),
            uid,
            gid,
        };
        // Its owner already: nothing to change; another group: given to it
        sync(
            &root,
            &[person("lea", uid, gid), person("tom", uid, gid + 1)],
        )
        .unwrap();
        assert_eq!(
            host.calls(),
            [format!(
                "lchown {uid}:{} /var/lib/sterenn/board/tom",
                gid + 1
            )]
        );
        // Found with another owner (an account made again under the same
        // name): it starts empty
        fs::write(root.join("lea/0000000000000000000000000000000d.note"), "{}").unwrap();
        sync(&root, &[person("lea", uid + 1, gid)]).unwrap();
        assert_eq!(fs::read_dir(root.join("lea")).unwrap().count(), 0);
        assert_eq!(
            host.calls()[1..],
            [format!(
                "lchown {}:{gid} /var/lib/sterenn/board/lea",
                uid + 1
            )]
        );
    }
}
