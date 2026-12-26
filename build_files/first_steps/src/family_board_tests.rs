// The family board's boxes: what a note may be, what a box holds and
// throws away, and the boxes made by root.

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

/// Later: what has no place in a box goes
fn later() -> i64 {
    now() + WRITING + 1
}

/// The account `uid`, whose board a parent turned off at `off`
fn author(uid: u32, off: Option<i64>) -> Vec<Other> {
    vec![Other {
        user: "lea".into(),
        uid,
        off,
    }]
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
    assert_eq!(
        parse_note(newer),
        Some((true, "Dinner at 7".to_owned(), None))
    );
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
            gid: 1001,
            home: "/var/home/lea".into(),
        }]
    );
}

#[test]
fn notes_and_receipts() {
    let (uid, _) = me();
    let dir = scratch("box");
    // Another account's note, as the box's owner sees it: the test is
    // both, so "me" is someone else here
    let authors = author(uid, None);
    let id = drop_note(&dir, uid, true, " Sunday lunch is at Grandma’s. ", None).unwrap();
    assert!(!gone(&dir, &id));
    drop_seen(&dir, uid, &id).unwrap();
    // (shown again: told already)
    drop_seen(&dir, uid, &id).unwrap();
    drop_receipt(&dir, uid, &id).unwrap();
    drop_receipt(&dir, uid, &id).unwrap();
    let mut found = read(&dir, uid + 1, &authors, later()).unwrap();
    found.receipts.sort_by_key(|receipt| receipt.read);
    assert_eq!(found.notes.len(), 1);
    assert_eq!(found.notes[0].text, "Sunday lunch is at Grandma’s.");
    assert!(found.notes[0].all);
    assert_eq!(found.notes[0].answers, None);
    assert_eq!(found.receipts[0].kind(), Kind::Seen);
    assert_eq!(found.receipts[1].kind(), Kind::Receipt);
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
    assert!(gone(&dir, &id));
    assert!(remove(&dir, "../../x", Kind::Note).is_err());
    // Not a box of that account
    assert!(drop_note(&dir, uid + 1, false, "Hi", None).is_err());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn what_has_no_place_in_a_box() {
    let (uid, _) = me();
    let dir = scratch("junk");
    let authors = author(uid, None);
    let note = |id: &str, content: &str| {
        fs::write(dir.join(format!("{id}.note")), content).unwrap();
    };
    let good = note_json(false, "Can I have my earphones back?", None);
    note("00000000000000000000000000000001", &good);
    // Another name, too big, not JSON, too long a text, a link, a pipe,
    // a second link to a file, a folder
    fs::write(dir.join("hello.txt"), "hi").unwrap();
    note("00000000000000000000000000000002", &" ".repeat(3000));
    note("00000000000000000000000000000003", "not json");
    note(
        "00000000000000000000000000000004",
        &note_json(false, &"x".repeat(200), None),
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
    let found = read(&dir, uid + 1, &authors, later()).unwrap();
    assert_eq!(found.notes.len(), 1);
    assert_eq!(found.notes[0].id, "00000000000000000000000000000001");
    let left: Vec<String> = fs::read_dir(&dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(left.len(), 1, "{left:?}");
    // An author without a box, oneself
    assert!(read(&dir, uid + 1, &[], later()).unwrap().notes.is_empty());
    note("00000000000000000000000000000001", &good);
    assert!(read(&dir, uid, &authors, later()).unwrap().notes.is_empty());
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
    fs::remove_dir_all(&dir).unwrap();
    fs::remove_dir_all(&elsewhere).unwrap();
}

/// A note is made, then written: read in between, it is left alone
#[test]
fn a_note_being_written() {
    let (uid, _) = me();
    let dir = scratch("writing");
    let path = dir.join("0000000000000000000000000000000e.note");
    fs::write(&path, "").unwrap();
    let count = |now| {
        let found = read(&dir, uid + 1, &author(uid, None), now).unwrap();
        found.notes.len()
    };
    assert_eq!(count(now()), 0);
    fs::write(&path, note_json(false, "Dinner at 7", None)).unwrap();
    assert_eq!(count(now()), 1);
    fs::write(&path, "").unwrap();
    let changed = fs::metadata(&path).unwrap().ctime();
    assert_eq!(count(changed + WRITING - 1), 0);
    assert!(path.exists());
    assert_eq!(count(changed + WRITING), 0);
    assert!(!path.exists());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_reply_quotes_the_note_it_answers() {
    let (uid, _) = me();
    let dir = scratch("reply");
    let longest = "😀".repeat(MAX_CHARS);
    // The longest words, twice, fit in a file
    drop_note(&dir, uid, false, &longest, Some(&longest)).unwrap();
    let found = read(&dir, uid + 1, &author(uid, None), later()).unwrap();
    assert_eq!(found.notes[0].text, longest);
    assert_eq!(found.notes[0].answers.as_deref(), Some(longest.as_str()));
    // Words that are no note's: the reply without them
    assert_eq!(
        parse_note(&note_json(false, "Yes", Some("bell\u{7}"))),
        Some((false, "Yes".to_owned(), None))
    );
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_most_one_account_may_leave() {
    let (uid, _) = me();
    let dir = scratch("most");
    for i in 0..PENDING + 2 {
        drop_note(&dir, uid, false, &format!("Note {i}"), None).unwrap();
    }
    for i in 0..RECEIPTS + 3 {
        let id = format!("{i:032x}");
        if i % 2 == 0 {
            drop_seen(&dir, uid, &id).unwrap();
        } else {
            drop_receipt(&dir, uid, &id).unwrap();
        }
    }
    let found = read(&dir, uid + 1, &author(uid, None), later()).unwrap();
    assert_eq!(found.notes.len(), PENDING);
    assert_eq!(found.receipts.len(), RECEIPTS);
    assert_eq!(fs::read_dir(&dir).unwrap().count(), PENDING + RECEIPTS);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn what_a_child_left_once_its_board_is_off() {
    let (uid, _) = me();
    let dir = scratch("off");
    let id = drop_note(&dir, uid, false, "Back at six", None).unwrap();
    let changed = fs::metadata(dir.join(format!("{id}.note")))
        .unwrap()
        .ctime();
    let notes = |off| {
        read(&dir, uid + 1, &author(uid, off), later())
            .unwrap()
            .notes
            .len()
    };
    // Left before a parent turned the board off: it stays. After: it goes
    assert_eq!(notes(Some(changed + 60)), 1);
    assert_eq!(notes(Some(changed)), 1);
    assert_eq!(notes(Some(changed - 1)), 0);
    assert!(gone(&dir, &id));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_boxes_an_account_sees() {
    let host = crate::host::Host::new("board-boxes");
    let (uid, gid) = me();
    let root = host.path(BOXES);
    let marks = host.path(OFF);
    // Nothing made yet
    assert_eq!(boxes("lea", uid), Boxes::default());
    let person = |user: &str| Person {
        user: user.into(),
        uid,
        gid,
        home: format!("/home/{user}"),
    };
    let people = [person("lea"), person("tom")];
    sync(
        &root,
        &marks,
        &people,
        &BTreeSet::from(["tom".to_owned()]),
        &Accounts::default(),
    )
    .unwrap();
    fs::write(root.join("stray"), "").unwrap();
    fs::create_dir(root.join(".hidden")).unwrap();
    // The test owns every box: seen by "lea", another box of the same
    // user id is no one else's
    assert_eq!(
        boxes("lea", uid),
        Boxes {
            mine: Some(root.join("lea")),
            others: Vec::new(),
        }
    );
    // Seen by the child whose board is off: no box
    assert_eq!(boxes("tom", uid).mine, None);
    // Seen by someone else: both, and since when one is off
    let since = fs::metadata(marks.join(format!("tom.{uid}")))
        .unwrap()
        .mtime();
    let seen = boxes("paul", uid + 1);
    assert_eq!(seen.mine, None);
    let others: Vec<_> = seen
        .others
        .iter()
        .map(|other| (other.user.as_str(), other.uid, other.off))
        .collect();
    assert_eq!(others, [("lea", uid, None), ("tom", uid, Some(since))]);
}

#[test]
fn boxes_made_and_removed() {
    let (uid, gid) = me();
    let root = scratch("root").join("board");
    let marks = root.with_file_name("board-off");
    let everyone = BTreeSet::new();
    let lea = Person {
        user: "lea".into(),
        uid,
        gid,
        home: "/home/lea".into(),
    };
    sync(
        &root,
        &marks,
        std::slice::from_ref(&lea),
        &everyone,
        &Accounts::default(),
    )
    .unwrap();
    let metadata = fs::metadata(root.join("lea")).unwrap();
    assert_eq!(metadata.mode() & 0o7777, BOX_MODE);
    assert_eq!(fs::metadata(&root).unwrap().mode() & 0o7777, 0o755);
    // Its mode put back, and what is not a box goes
    fs::set_permissions(root.join("lea"), Permissions::from_mode(0o777)).unwrap();
    fs::create_dir_all(root.join("tom/inside")).unwrap();
    fs::write(root.join("stray"), "").unwrap();
    sync(
        &root,
        &marks,
        std::slice::from_ref(&lea),
        &everyone,
        &Accounts::default(),
    )
    .unwrap();
    assert_eq!(
        fs::metadata(root.join("lea")).unwrap().mode() & 0o7777,
        BOX_MODE
    );
    let left: Vec<_> = fs::read_dir(&root)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(left, vec![std::ffi::OsString::from("lea")]);
    // Turned off by a parent: the box stays with what it holds, and the
    // mark keeps the time it was made at
    let note = root.join("lea/0000000000000000000000000000000d.note");
    fs::write(&note, "{}").unwrap();
    fs::create_dir(marks.join("tom")).unwrap();
    fs::write(marks.join(format!("lea.{}", uid + 1)), "").unwrap();
    let off = BTreeSet::from(["lea".to_owned(), "gone".to_owned()]);
    sync(
        &root,
        &marks,
        std::slice::from_ref(&lea),
        &off,
        &Accounts::default(),
    )
    .unwrap();
    let mark = marks.join(format!("lea.{uid}"));
    let turned_off = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000);
    File::options()
        .write(true)
        .open(&mark)
        .unwrap()
        .set_modified(turned_off)
        .unwrap();
    sync(
        &root,
        &marks,
        std::slice::from_ref(&lea),
        &off,
        &Accounts::default(),
    )
    .unwrap();
    assert_eq!(fs::metadata(&mark).unwrap().mtime(), 1_000);
    assert_eq!(fs::read_dir(&marks).unwrap().count(), 1);
    assert!(note.exists());
    // Turned on again: what came after that time goes
    sync(
        &root,
        &marks,
        std::slice::from_ref(&lea),
        &everyone,
        &Accounts::default(),
    )
    .unwrap();
    assert!(!note.exists() && !mark.exists());
    // No one left: no box, no mark
    sync(
        &root,
        &marks,
        std::slice::from_ref(&lea),
        &off,
        &Accounts::default(),
    )
    .unwrap();
    sync(&root, &marks, &[], &off, &Accounts::default()).unwrap();
    assert_eq!(fs::read_dir(&root).unwrap().count(), 0);
    assert_eq!(fs::read_dir(&marks).unwrap().count(), 0);
    fs::remove_dir_all(root.parent().unwrap()).unwrap();
}

#[test]
fn the_largest_file_a_box_takes() {
    let (uid, _) = me();
    let dir = scratch("largest");
    let note = note_json(false, "Fits", None);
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
    let found = read(&dir, uid + 1, &author(uid, None), later()).unwrap();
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
    let marks = dir.join("board-off");
    let sync = |root: &Path| sync(root, &marks, &[], &BTreeSet::new(), &Accounts::default());
    // A file in its place is left as it is
    let file = dir.join("board");
    fs::write(&file, "").unwrap();
    fs::set_permissions(&file, Permissions::from_mode(0o600)).unwrap();
    assert!(sync(&file).is_err());
    assert_eq!(fs::metadata(&file).unwrap().mode() & 0o7777, 0o600);
    assert_eq!(
        sync(&file.join("board")).unwrap_err().kind(),
        io::ErrorKind::NotADirectory
    );
    // Its rights put back
    let root = dir.join("boxes");
    fs::create_dir(&root).unwrap();
    fs::set_permissions(&root, Permissions::from_mode(0o700)).unwrap();
    sync(&root).unwrap();
    assert_eq!(fs::metadata(&root).unwrap().mode() & 0o7777, 0o755);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn each_box_is_its_owner_s() {
    let host = crate::host::Host::new("board-owners");
    let (uid, gid) = me();
    let root = host.path(BOXES);
    let marks = host.path(OFF);
    let sync = |people: &[Person]| {
        sync(
            &root,
            &marks,
            people,
            &BTreeSet::new(),
            &Accounts::default(),
        )
    };
    let person = |user: &str, uid, gid| Person {
        user: user.into(),
        uid,
        gid,
        home: format!("/home/{user}"),
    };
    // Its owner already: nothing to change. Another group: given to it
    sync(&[person("lea", uid, gid), person("tom", uid, gid + 1)]).unwrap();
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
    sync(&[person("lea", uid + 1, gid)]).unwrap();
    assert_eq!(fs::read_dir(root.join("lea")).unwrap().count(), 0);
    assert_eq!(
        host.calls()[1..],
        [format!(
            "lchown {}:{gid} /var/lib/sterenn/board/lea",
            uid + 1
        )]
    );
}

/// Turned off by a parent, a board's box is root's until it is on again:
/// what came in and out by hand meanwhile is thrown away
#[test]
fn a_board_turned_off_then_on() {
    let host = crate::host::Host::new("board-off");
    // The test's account stands for root here, and for those who drop files
    let (root_uid, _) = me();
    let root = host.path(BOXES);
    let marks = host.path(OFF);
    let person = |user: &str, uid| Person {
        user: user.into(),
        uid,
        gid: uid,
        home: format!("/home/{user}"),
    };
    let (lea, tom) = (person("lea", root_uid + 1), person("tom", root_uid));
    let people = [lea.clone(), tom];
    let sync = |off: bool| {
        let off = off.then(|| "lea".to_owned()).into_iter().collect();
        sync(&root, &marks, &people, &off, &Accounts::default()).unwrap();
    };
    let given = format!("lchown {0}:{0} /var/lib/sterenn/board/lea", root_uid + 1);
    // Off: made root's, never given to her
    sync(true);
    let my_box = root.join("lea");
    let waiting = drop_note(&my_box, root_uid, false, "Dinner at 7", None).unwrap();
    sync(true);
    assert!(!host.calls().contains(&given));
    let mark = marks.join(mark(&lea.user, lea.uid));
    assert!(mark.exists());
    // Her board, seen by herself and by the others
    assert_eq!(boxes("lea", root_uid + 1).mine, None);
    let seen = boxes("paul", root_uid + 2).others;
    assert_eq!((seen[0].uid, seen[0].off.is_some()), (root_uid + 1, true));
    // No note goes there, a receipt does
    let owner = root_uid + 1;
    assert!(drop_note(&my_box, owner, false, "Hello", None).is_err());
    let read = "0000000000000000000000000000000f";
    drop_receipt(&my_box, owner, read).unwrap();
    // By hand: a note in her box, anything else
    let by_hand = my_box.join("0000000000000000000000000000000e.note");
    fs::write(&by_hand, note_json(false, "Hello", None)).unwrap();
    fs::write(my_box.join("hello.txt"), "").unwrap();
    // The waiting note was left before, the rest after
    let written = |path: &Path| fs::metadata(path).unwrap().ctime();
    let note = my_box.join(format!("{waiting}.note"));
    let turned_off = |at: i64| {
        let at = std::time::UNIX_EPOCH + std::time::Duration::from_secs(at as u64);
        let mark = File::options().write(true).open(&mark).unwrap();
        mark.set_modified(at).unwrap();
    };
    turned_off(written(&note));
    std::thread::sleep(std::time::Duration::from_millis(1100));
    for path in [&by_hand, &my_box.join("hello.txt")] {
        fs::set_permissions(path, Permissions::from_mode(0o600)).unwrap();
    }
    let calls = host.calls().len();
    sync(false);
    assert_eq!(host.calls()[calls..], [given]);
    assert!(!mark.exists());
    let mut left: Vec<_> = fs::read_dir(&my_box)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    left.sort();
    let mut kept = vec![format!("{waiting}.note"), format!("{read}.read")];
    kept.sort();
    assert_eq!(left, kept);
}

/// What an account whose board was off left in the others' boxes goes, and
/// what it left before stays
#[test]
fn what_was_left_by_hand_while_off() {
    let (uid, gid) = me();
    let root = scratch("by-hand").join("board");
    let marks = root.with_file_name("board-off");
    let person = |user: &str| Person {
        user: user.into(),
        uid,
        gid,
        home: format!("/home/{user}"),
    };
    let people = [person("lea"), person("tom")];
    let sync = |off: &[&str]| {
        let off = off.iter().map(|user| (*user).to_owned()).collect();
        sync(&root, &marks, &people, &off, &Accounts::default()).unwrap();
    };
    sync(&["lea"]);
    let id = drop_note(&root.join("tom"), uid, false, "Hello", None).unwrap();
    let note = root.join("tom").join(format!("{id}.note"));
    let changed = fs::metadata(&note).unwrap().ctime();
    let turned_off = |at: i64| {
        let at = std::time::UNIX_EPOCH + std::time::Duration::from_secs(at as u64);
        let mark = marks.join(mark("lea", uid));
        let mark = File::options().write(true).open(mark).unwrap();
        mark.set_modified(at).unwrap();
    };
    turned_off(changed);
    sync(&[]);
    assert!(note.exists());
    sync(&["lea"]);
    turned_off(changed - 1);
    sync(&[]);
    assert!(!note.exists());
    fs::remove_dir_all(root.parent().unwrap()).unwrap();
}

/// The box of an account that only another version of the system has waits
/// with its notes, out of the others' sight
#[test]
fn a_box_waits_for_its_account() {
    use crate::accounts_seen::start_version;
    let host = crate::host::Host::new("board-versions");
    let (uid, gid) = me();
    let (root, marks) = (host.path(BOXES), host.path(OFF));
    let person = |user: &str, uid| Person {
        user: user.into(),
        uid,
        gid,
        home: format!("/home/{user}"),
    };
    let note = "lea/0000000000000000000000000000000d.note";
    let off = BTreeSet::from(["lea".to_owned()]);
    start_version(&host, "", "new");
    let people = [person("lea", uid)];
    let new = Accounts::default().with(&people, 1_797_523_200);
    sync(&root, &marks, &people, &off, &new).unwrap();
    fs::write(root.join(note), "{}").unwrap();
    // The version before, twice
    start_version(&host, "new", "old");
    let old = new.with(&[], 1_797_523_200);
    for _ in 0..2 {
        sync(&root, &marks, &[], &BTreeSet::new(), &old).unwrap();
        assert!(!root.join("lea").exists() && root.join(format!(".{note}")).exists());
        assert!(marks.join(mark("lea", uid)).exists());
        assert_eq!(boxes("marie", uid + 1).others.len(), 0);
    }
    // Back in the newer one
    start_version(&host, "old", "new");
    let back = old.with(&people, 1_797_523_200);
    sync(&root, &marks, &people, &off, &back).unwrap();
    assert!(root.join(note).exists() && !root.join(".lea").exists());
    // Removed there: its box goes
    let removed = back.with(&[], 1_797_523_200);
    sync(&root, &marks, &[], &off, &removed).unwrap();
    assert_eq!(fs::read_dir(&root).unwrap().count(), 0);
    assert_eq!(fs::read_dir(&marks).unwrap().count(), 0);
}
