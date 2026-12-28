// Control Center: what the family board keeps in the account (board.rs):
// the notes it left and who was shown or read them, the notes it read, those
// already announced, whether the board opens at sign-in, and whether its
// window shows the notes received. The boxes themselves: family_board.rs.

use crate::system::xdg;
use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use sterenn_apps::family_board::{self, KEPT, Kind, Note, Receipt};

/// A copy of a note left in one box
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Copy {
    pub user: String,
    pub uid: u32,
    pub id: String,
    /// When their session showed it (seconds since 1970)
    pub seen: Option<i64>,
    /// When it was read (seconds since 1970)
    pub read: Option<i64>,
}

/// A note this account left: one copy, or one per box for the whole family
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sent {
    pub all: bool,
    pub text: String,
    /// The words of the note it answers
    pub answers: Option<String>,
    pub at: i64,
    pub copies: Vec<Copy>,
}

impl Sent {
    /// Whether this is the note whose first copy has this id
    pub fn is(&self, id: &str) -> bool {
        self.copies.first().is_some_and(|copy| copy.id == id)
    }
}

/// A note this account read: its own copy
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Received {
    pub note: Note,
    /// Its author's login: a name to show once the account is gone
    pub user: String,
    /// When it was read (seconds since 1970)
    pub read: i64,
}

/// The formats of the state files. A version of the system that knows an
/// older one leaves the file as it is
const SENT_FORMAT: u64 = 2;
const RECEIVED_FORMAT: u64 = 1;

fn state_file(name: &str) -> PathBuf {
    xdg("XDG_STATE_HOME", ".local/state")
        .join("sterenn")
        .join(name)
}

/// The notes this account left, newest first (none when the file is not
/// there or damaged)
pub fn load_sent() -> Vec<Sent> {
    fs::read_to_string(state_file("board-sent.json"))
        .ok()
        .map(|text| parse_sent(&text))
        .unwrap_or_default()
}

fn parse_sent(text: &str) -> Vec<Sent> {
    let value: serde_json::Value = serde_json::from_str(text).unwrap_or_default();
    let entries = value["sent"].as_array().cloned().unwrap_or_default();
    entries
        .iter()
        .filter_map(|entry| {
            let copies: Vec<Copy> = entry["copies"]
                .as_array()?
                .iter()
                .filter_map(|copy| {
                    Some(Copy {
                        user: copy["user"].as_str()?.to_owned(),
                        uid: u32::try_from(copy["uid"].as_u64()?).ok()?,
                        id: copy["id"].as_str()?.to_owned(),
                        seen: copy["seen"].as_i64(),
                        read: copy["read"].as_i64(),
                    })
                })
                .collect();
            (!copies.is_empty()).then_some(Sent {
                all: entry["all"].as_bool().unwrap_or(false),
                text: entry["text"].as_str()?.to_owned(),
                answers: entry["answers"].as_str().map(str::to_owned),
                at: entry["at"].as_i64()?,
                copies,
            })
        })
        .collect()
}

fn sent_json(sent: &[Sent]) -> String {
    let entries: Vec<serde_json::Value> = sent
        .iter()
        .map(|entry| {
            let copies: Vec<serde_json::Value> = entry
                .copies
                .iter()
                .map(|copy| {
                    serde_json::json!({
                        "user": copy.user, "uid": copy.uid, "id": copy.id, "seen": copy.seen,
                        "read": copy.read,
                    })
                })
                .collect();
            serde_json::json!({
                "all": entry.all, "text": entry.text, "answers": entry.answers,
                "at": entry.at, "copies": copies,
            })
        })
        .collect();
    serde_json::json!({"v": SENT_FORMAT, "sent": entries}).to_string()
}

/// The notes this account read, the latest left first (none when the file
/// is not there or damaged)
pub fn load_received() -> Vec<Received> {
    fs::read_to_string(state_file("board-received.json"))
        .ok()
        .map(|text| parse_received(&text))
        .unwrap_or_default()
}

fn parse_received(text: &str) -> Vec<Received> {
    let value: serde_json::Value = serde_json::from_str(text).unwrap_or_default();
    let entries = value["received"].as_array().cloned().unwrap_or_default();
    entries
        .iter()
        .filter_map(|entry| {
            Some(Received {
                note: Note {
                    id: entry["id"].as_str()?.to_owned(),
                    from: u32::try_from(entry["uid"].as_u64()?).ok()?,
                    all: entry["all"].as_bool().unwrap_or(false),
                    text: entry["text"].as_str()?.to_owned(),
                    answers: entry["answers"].as_str().map(str::to_owned),
                    written: entry["at"].as_i64()?,
                },
                user: entry["user"].as_str()?.to_owned(),
                read: entry["read"].as_i64()?,
            })
        })
        .collect()
}

fn received_json(received: &[Received]) -> String {
    let entries: Vec<serde_json::Value> = received
        .iter()
        .map(|entry| {
            let note = &entry.note;
            serde_json::json!({
                "id": note.id, "user": entry.user, "uid": note.from, "all": note.all,
                "text": note.text, "answers": note.answers, "at": note.written,
                "read": entry.read,
            })
        })
        .collect();
    serde_json::json!({"v": RECEIVED_FORMAT, "received": entries}).to_string()
}

pub fn save_received(received: &[Received]) -> io::Result<()> {
    write_state(
        &state_file("board-received.json"),
        RECEIVED_FORMAT,
        &received_json(received),
    )
}

/// The notes read more than 30 days ago go, once network time set the clock
/// (`clock_set`, asked only then): it may be ahead until then. Whether
/// something changed.
pub fn expire_received(
    received: &mut Vec<Received>,
    now: i64,
    clock_set: impl FnOnce() -> bool,
) -> bool {
    // (a note is read after it was written, whatever the clock said)
    let old = |entry: &Received| now - entry.read.max(entry.note.written) > KEPT;
    let some = received.iter().any(old) && clock_set();
    if some {
        received.retain(|entry| !old(entry));
    }
    some
}

/// Writes a state file in the format `known`, whole: a new file renamed
/// over the old one (one in a newer format stays as it is: state_files)
fn write_state(path: &Path, known: u64, text: &str) -> io::Result<()> {
    if sterenn_apps::state_files::newer_on_disk(path, "v", known) {
        return Ok(());
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let new = path.with_extension("new");
    fs::write(&new, text)?;
    fs::rename(&new, path)
}

pub fn save_sent(sent: &[Sent]) -> io::Result<()> {
    write_state(
        &state_file("board-sent.json"),
        SENT_FORMAT,
        &sent_json(sent),
    )
}

/// The receipts found in this account's box: who was shown or read which
/// note, then the receipts taken out. Whether something changed.
pub fn apply_receipts(sent: &mut [Sent], receipts: &[Receipt], my_box: &Path) -> bool {
    let mut changed = false;
    for receipt in receipts {
        let copy = sent
            .iter_mut()
            .flat_map(|entry| entry.copies.iter_mut())
            .find(|copy| copy.id == receipt.id && copy.uid == receipt.reader);
        if let Some(copy) = copy {
            let moment = if receipt.read {
                &mut copy.read
            } else {
                &mut copy.seen
            };
            if moment.is_none() {
                *moment = Some(receipt.at);
                changed = true;
            }
        }
        let _ = family_board::remove(my_box, &receipt.id, receipt.kind());
    }
    changed
}

/// The notes that everyone they were for read more than 30 days ago go, as
/// those received do. Whether something changed.
pub fn expire_sent(sent: &mut Vec<Sent>, now: i64, clock_set: impl FnOnce() -> bool) -> bool {
    let old = |entry: &Sent| {
        let unread = entry.copies.iter().any(|copy| copy.read.is_none());
        let last = entry.copies.iter().filter_map(|copy| copy.read).max();
        !unread && last.is_none_or(|read| now - read.max(entry.at) > KEPT)
    };
    let some = sent.iter().any(old) && clock_set();
    if some {
        sent.retain(|entry| !old(entry));
    }
    some
}

/// The copies unread as far as this account knows, but out of the boxes: to
/// ask before the receipts are read, as a note leaves a box after its
/// receipt is dropped
pub fn gone(sent: &[Sent]) -> BTreeSet<String> {
    sent.iter()
        .flat_map(|entry| &entry.copies)
        .filter(|copy| copy.read.is_none())
        .filter(|copy| {
            family_board::box_of(&copy.user).is_some_and(|dir| family_board::gone(&dir, &copy.id))
        })
        .map(|copy| copy.id.clone())
        .collect()
}

/// Leaves out the copies still unread though out of the boxes (`gone`): of
/// an account that was removed. Whether something changed.
pub fn leave_out(sent: &mut Vec<Sent>, gone: &BTreeSet<String>) -> bool {
    let mut changed = false;
    for entry in sent.iter_mut() {
        let before = entry.copies.len();
        entry
            .copies
            .retain(|copy| copy.read.is_some() || !gone.contains(&copy.id));
        changed |= entry.copies.len() != before;
    }
    sent.retain(|entry| !entry.copies.is_empty());
    changed
}

/// Whether a note to the whole family waits, unread, in a person's box
pub fn has_family_note(sent: &[Sent], uid: u32) -> bool {
    sent.iter()
        .filter(|entry| entry.all)
        .flat_map(|entry| &entry.copies)
        .any(|copy| copy.uid == uid && copy.read.is_none())
}

/// Makes room for one more note to the whole family in a person's box that
/// has all it may take: the oldest one still unread there is taken out.
/// Whether there was one.
pub fn make_room(sent: &mut Vec<Sent>, uid: u32) -> bool {
    let waits = |copy: &Copy| copy.uid == uid && copy.read.is_none();
    let oldest = sent
        .iter_mut()
        .filter(|entry| entry.all && entry.copies.iter().any(waits))
        .min_by_key(|entry| entry.at);
    let Some(entry) = oldest else {
        return false;
    };
    let (out, kept) = entry.copies.drain(..).partition(waits);
    entry.copies = kept;
    take_out(&out);
    sent.retain(|entry| !entry.copies.is_empty());
    true
}

/// Takes a note's copies still unread out of the boxes
pub fn take_out(copies: &[Copy]) {
    for copy in copies.iter().filter(|copy| copy.read.is_none()) {
        if let Some(dir) = family_board::box_of(&copy.user)
            && let Err(error) = family_board::remove(&dir, &copy.id, Kind::Note)
        {
            eprintln!("Family board: a note could not be taken out: {error}");
        }
    }
}

/// This account's notes waiting, unread, in one person's box
pub fn waiting_for(sent: &[Sent], uid: u32) -> usize {
    sent.iter()
        .flat_map(|entry| &entry.copies)
        .filter(|copy| copy.uid == uid && copy.read.is_none())
        .count()
}

/// Whether the board stays shut at sign-in, a notification telling about
/// new notes instead (a file there when so: nothing written by default)
pub fn quiet() -> bool {
    quiet_file().exists()
}

fn quiet_file() -> PathBuf {
    crate::system::config_dir().join("sterenn/board-quiet")
}

pub fn set_quiet(quiet: bool) -> io::Result<()> {
    let path = quiet_file();
    if quiet {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        fs::write(path, "")
    } else {
        match fs::remove_file(path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }
}

/// The notes already announced, by a notification or the window
pub fn announced() -> BTreeSet<String> {
    fs::read_to_string(state_file("board-announced"))
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect()
}

/// Keeps the ids of the notes still in the box, and adds `shown`
pub fn save_announced(ids: &BTreeSet<String>) {
    let text: String = ids.iter().map(|id| format!("{id}\n")).collect();
    if let Err(error) = write_state(&state_file("board-announced"), 1, &text) {
        eprintln!("Family board: {error}");
    }
}

/// Where the window leaves its process id while the notes received are
/// before the person's eyes
fn in_view_file() -> PathBuf {
    xdg("XDG_RUNTIME_DIR", ".cache").join("sterenn-board-in-view")
}

/// The window says whether it shows the notes received, in front of the
/// others
pub fn set_in_view(in_view: bool) {
    let path = in_view_file();
    let _ = if in_view {
        fs::write(path, std::process::id().to_string())
    } else {
        fs::remove_file(path)
    };
}

/// Whether the window shows the notes received, in front of the others: its
/// process is still Control Center's
pub fn in_view() -> bool {
    fs::read_to_string(in_view_file())
        .ok()
        .and_then(|pid| pid.trim().parse::<u32>().ok())
        .and_then(|pid| fs::read(format!("/proc/{pid}/cmdline")).ok())
        .is_some_and(|cmdline| {
            let program = cmdline.split(|byte| *byte == 0).next().unwrap_or_default();
            program.ends_with(b"sterenn-tools")
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(id: &str, uid: u32, read: Option<i64>) -> Copy {
        Copy {
            user: format!("user{uid}"),
            uid,
            id: id.to_owned(),
            seen: None,
            read,
        }
    }

    #[test]
    fn sent_notes_kept() {
        let sent = vec![
            Sent {
                all: true,
                text: "Sunday lunch is at Grandma’s.".into(),
                answers: None,
                at: 1_700_000_000,
                copies: vec![note("a", 1001, Some(1_700_000_100)), note("b", 1002, None)],
            },
            Sent {
                all: false,
                text: "Can I have my earphones back?\nPlease".into(),
                answers: Some("Where are you?".into()),
                at: 1_700_000_200,
                copies: vec![note("c", 1003, None)],
            },
        ];
        assert_eq!(parse_sent(&sent_json(&sent)), sent);
        // Damaged: nothing, or what can be read
        assert!(parse_sent("").is_empty());
        assert!(parse_sent(r#"{"sent": [{"text": "x", "at": 1, "copies": []}]}"#).is_empty());
        assert_eq!(waiting_for(&sent, 1002), 1);
        assert_eq!(waiting_for(&sent, 1001), 0);
    }

    /// The list of the versions before "answers" and "seen" is read, then
    /// kept in a format that they do not write over
    #[test]
    fn a_format_of_its_own() {
        let older = r#"{"v": 1, "sent": [{"all": false, "text": "Hi", "at": 5,
            "copies": [{"user": "lea", "uid": 1001, "id": "a", "read": null}]}]}"#;
        let sent = parse_sent(older);
        assert_eq!((sent.len(), sent[0].copies[0].seen), (1, None));
        let dir = scratch("format");
        let path = dir.join("board-sent.json");
        fs::write(&path, older).unwrap();
        write_state(&path, SENT_FORMAT, &sent_json(&sent)).unwrap();
        write_state(&path, 1, older).unwrap();
        let kept = fs::read_to_string(&path).unwrap();
        assert_eq!(kept, sent_json(&sent));
        assert_eq!(parse_sent(&kept), sent);
        // The same version again: written, as a new file renamed over the
        // old one, which stays whole until then
        let before = dir.join("before.json");
        fs::hard_link(&path, &before).unwrap();
        write_state(&path, SENT_FORMAT, &sent_json(&[])).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), sent_json(&[]));
        assert_eq!(fs::read_to_string(&before).unwrap(), kept);
        fs::remove_dir_all(&dir).unwrap();
    }

    /// A folder of the test's own
    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("sterenn-board-{name}-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn receipts_and_thirty_days() {
        let mut sent = vec![Sent {
            all: true,
            text: "Hi".into(),
            answers: None,
            at: 1_000,
            copies: vec![note("a", 1001, None), note("b", 1002, None)],
        }];
        let dir = scratch("state");
        // Read by 1001, shown to 1002. A receipt from someone else for "b"
        // changes nothing
        let receipt = |id: &str, reader, at, read| Receipt {
            id: id.into(),
            reader,
            at,
            read,
        };
        let receipts = [
            receipt("a", 1001, 2_000, true),
            receipt("b", 1002, 1_500, false),
            receipt("b", 1005, 2_000, true),
        ];
        assert!(apply_receipts(&mut sent, &receipts, &dir));
        assert_eq!(sent[0].copies[0].read, Some(2_000));
        assert_eq!(sent[0].copies[1].seen, Some(1_500));
        assert_eq!(sent[0].copies[1].read, None);
        assert!(!apply_receipts(&mut sent, &receipts[..2], &dir));
        // Kept and read back with what it holds
        assert_eq!(parse_sent(&sent_json(&sent)), sent);
        // Someone has not read it: it stays, however old. Then 30 days
        // from the last one who read it
        assert!(!expire_sent(&mut sent, 1_000 + 20 * KEPT, || true));
        sent[0].copies[1].read = Some(9_000);
        assert!(!expire_sent(&mut sent, 9_000 + KEPT, || panic!(
            "nothing is old"
        )));
        // The clock may be ahead until network time sets it
        assert!(!expire_sent(&mut sent, 9_001 + KEPT, || false));
        assert_eq!(sent.len(), 1);
        assert!(expire_sent(&mut sent, 9_001 + KEPT, || true));
        assert!(sent.is_empty());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn notes_read_are_kept_thirty_days() {
        let entry = |id: &str, read, answers: Option<&str>| Received {
            note: Note {
                id: id.into(),
                from: 1001,
                all: answers.is_none(),
                text: "Your swimming bag is in the hall.\nSee you".into(),
                answers: answers.map(str::to_owned),
                written: 500,
            },
            user: "lea".into(),
            read,
        };
        let mut received = vec![
            entry("a", 2_000, None),
            entry("b", 1_000, Some("Is it packed?")),
        ];
        assert_eq!(parse_received(&received_json(&received)), received);
        assert!(parse_received("").is_empty());
        assert!(parse_received(r#"{"received": [{"id": "x", "text": "Hi"}]}"#).is_empty());
        assert!(!expire_received(&mut received, 1_000 + KEPT, || {
            panic!("nothing is old")
        }));
        // The clock may be ahead until network time sets it
        assert!(!expire_received(&mut received, 1_001 + KEPT, || false));
        assert_eq!(received.len(), 2);
        assert!(expire_received(&mut received, 1_001 + KEPT, || true));
        assert_eq!(received.len(), 1);
        assert_eq!(received[0].note.id, "a");
    }

    #[test]
    fn copies_out_of_the_boxes() {
        let family = |at, copies| Sent {
            all: true,
            text: "Hi".into(),
            answers: None,
            at,
            copies,
        };
        let mut sent = vec![
            family(
                2_000,
                vec![note("a", 1001, Some(2_500)), note("b", 1002, None)],
            ),
            family(1_000, vec![note("c", 1002, None)]),
        ];
        // "a" was read before it left the box: its reader still counts
        let gone = BTreeSet::from(["a".to_owned(), "c".to_owned()]);
        assert!(leave_out(&mut sent, &gone));
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].copies.len(), 2);
        assert!(!leave_out(&mut sent, &gone));
    }

    #[test]
    fn room_for_a_note_to_the_family() {
        let sent = |all, at, copies| Sent {
            all,
            text: "Hi".into(),
            answers: None,
            at,
            copies,
        };
        let mut all = vec![
            sent(true, 3_000, vec![note("a", 1002, None)]),
            sent(
                true,
                2_000,
                vec![note("b", 1001, Some(2_100)), note("c", 1002, None)],
            ),
            // (only this person's, or read already: left alone)
            sent(false, 1_000, vec![note("d", 1002, None)]),
            sent(true, 500, vec![note("e", 1002, Some(600))]),
        ];
        assert!(has_family_note(&all, 1002) && !has_family_note(&all, 1001));
        assert!(make_room(&mut all, 1002));
        assert_eq!(all.len(), 4);
        assert_eq!(all[1].copies, vec![note("b", 1001, Some(2_100))]);
        assert!(make_room(&mut all, 1002));
        assert_eq!(all.len(), 3);
        assert!(!make_room(&mut all, 1002) && !has_family_note(&all, 1002));
        assert_eq!(waiting_for(&all, 1002), 1);
    }
}
