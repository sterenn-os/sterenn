// Control Center: what the family board keeps in the account (board.rs):
// the notes it left and who was shown or read them, the notes already announced,
// whether the board opens at sign-in, and whether its window is open.
// The boxes themselves: family_board.rs.

use crate::system::xdg;
use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use sterenn_apps::family_board::{self, KEPT, Kind, Receipt};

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
    pub at: i64,
    pub copies: Vec<Copy>,
}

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
                "all": entry.all, "text": entry.text, "at": entry.at, "copies": copies,
            })
        })
        .collect();
    serde_json::json!({"v": 1, "sent": entries}).to_string()
}

/// Writes a state file whole: a new file renamed over the old one (one of
/// a newer version stays as it is: state_files)
fn write_state(name: &str, text: &str) -> io::Result<()> {
    let path = state_file(name);
    if sterenn_apps::state_files::newer_on_disk(&path, "v", 1) {
        return Ok(());
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let new = path.with_extension("new");
    fs::write(&new, text)?;
    fs::rename(&new, &path)
}

pub fn save_sent(sent: &[Sent]) -> io::Result<()> {
    write_state("board-sent.json", &sent_json(sent))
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
        let kind = if receipt.read {
            Kind::Receipt
        } else {
            Kind::Seen
        };
        let _ = family_board::remove(my_box, &receipt.id, kind);
    }
    changed
}

/// The notes left more than a week ago go, their copies still unread taken
/// out of the boxes. Whether something changed.
pub fn expire(sent: &mut Vec<Sent>, now: i64) -> bool {
    let before = sent.len();
    sent.retain(|entry| {
        let kept = now - entry.at <= KEPT;
        if !kept {
            take_out(entry);
        }
        kept
    });
    sent.len() != before
}

/// Takes a note's copies still unread out of the boxes
pub fn take_out(entry: &Sent) {
    for copy in entry.copies.iter().filter(|copy| copy.read.is_none()) {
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

/// The notes already announced, or shown in the window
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
    if let Err(error) = write_state("board-announced", &text) {
        eprintln!("Family board: {error}");
    }
}

/// Where the open window leaves its process id, while it is open
fn window_file() -> PathBuf {
    xdg("XDG_RUNTIME_DIR", ".cache").join("sterenn-board-window")
}

/// The window says it is open (Some(pid)) or closed (None)
pub fn mark_window(pid: Option<u32>) {
    let path = window_file();
    let _ = match pid {
        Some(pid) => fs::write(path, pid.to_string()),
        None => fs::remove_file(path),
    };
}

/// Whether the board's window is open in this session: its process is
/// still Control Center's
pub fn window_open() -> bool {
    fs::read_to_string(window_file())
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
                at: 1_700_000_000,
                copies: vec![note("a", 1001, Some(1_700_000_100)), note("b", 1002, None)],
            },
            Sent {
                all: false,
                text: "Can I have my earphones back?\nPlease".into(),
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

    #[test]
    fn receipts_and_a_week() {
        let mut sent = vec![Sent {
            all: true,
            text: "Hi".into(),
            at: 1_000,
            copies: vec![note("a", 1001, None), note("b", 1002, None)],
        }];
        let dir = std::env::temp_dir().join(format!("sterenn-board-state-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        // Read by 1001, shown to 1002; a receipt from someone else for "b"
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
        assert!(!expire(&mut sent, 1_000 + KEPT));
        assert!(expire(&mut sent, 1_001 + KEPT));
        assert!(sent.is_empty());
        fs::remove_dir_all(&dir).unwrap();
    }
}
