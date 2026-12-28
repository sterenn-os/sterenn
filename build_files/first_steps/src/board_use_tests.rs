// The family board, used as a family does (use_check.rs): each box is its
// account's, so these tests need root, as in the image build

use super::*;
use crate::use_check::{self, Person, on_a_new_account};
use cosmic::iced::Point;
use cosmic::iced::keyboard::{Modifiers, key::Named};
use sterenn_apps::host::Host;

const PAUL: u32 = 1001;
const TOM: u32 = 1002;

/// The second tab, as wide as the first (use_check.rs)
const SENT: &str = "Tab 5";
const RECEIVED: &str = "Tab 1";

fn owned_by(path: &Path, uid: u32) -> bool {
    std::os::unix::fs::chown(path, Some(uid), None).is_ok()
}

fn box_of(who: &str) -> PathBuf {
    family_board::box_of(who).expect("a box")
}

/// Léa, Paul and Tom, each with a box. False: this cannot be tested here
fn family(host: &Host) -> bool {
    crate::i18n::init(&crate::i18n::TOOLS);
    use_check::gives_all(host);
    use_check::gives(host, "date", r#"exec /usr/bin/date "$@""#);
    host.write(
        "/etc/passwd",
        "lea:x:1000:1000:Léa:/home/lea:/bin/bash\n\
         paul:x:1001:1001:Paul:/home/paul:/bin/bash\n\
         tom:x:1002:1002:Tom:/home/tom:/bin/bash\n",
    );
    for who in ["lea", "paul", "tom"] {
        std::fs::create_dir_all(box_of(who)).expect("a box");
    }
    let ours = owned_by(&box_of("paul"), PAUL) && owned_by(&box_of("tom"), TOM);
    if !ours {
        sterenn_apps::host::left_out("the family board, whose boxes only root can give");
    }
    ours
}

/// Tom leaves a note in Léa's box
fn tom_writes(words: &str) -> String {
    let mine = box_of("lea");
    let id = family_board::drop_note(&mine, me().1, false, words, None).expect("a note");
    assert!(owned_by(&mine.join(format!("{id}.note")), TOM));
    id
}

/// The notes in a box, each as its file holds it
fn notes_in(who: &str) -> Vec<(String, String)> {
    let files = std::fs::read_dir(box_of(who)).expect("the box");
    files
        .flatten()
        .filter_map(|file| {
            let name = file.file_name().into_string().ok()?;
            let id = name.strip_suffix(".note")?.to_owned();
            Some((id, std::fs::read_to_string(file.path()).ok()?))
        })
        .collect()
}

/// Tom shows or reads the note `id`, which Léa left
fn tom_marks(id: &str, tells: fn(&Path, u32, &str) -> std::io::Result<()>, kind: &str) {
    let mine = box_of("lea");
    tells(&mine, me().1, id).expect("a mark");
    assert!(owned_by(&mine.join(format!("{id}.{kind}")), TOM));
}

fn opens() -> Person<Board> {
    Person::<Board>::opens(Flags, SIZE)
}

/// Types in the page's note, under its label
fn writes(lea: &mut Person<Board>, label: &str, words: &str) {
    lea.clicks(label);
    let label = lea.sees(label).at;
    lea.clicks_at(Point::new(label.x + 40.0, label.y + label.height + 40.0));
    lea.types(words);
}

/// A note of Tom's waits each time the board opens
#[test]
fn everything_can_be_pressed() {
    let test = "board::use_tests::everything_can_be_pressed";
    let waits = || {
        if owned_by(&box_of("tom"), TOM) && notes_in("lea").is_empty() {
            tom_writes("Can we have pizza?");
        }
        Flags
    };
    crate::press_check::nothing_goes_wrong::<Board>(test, SIZE, |host| _ = family(host), waits);
}

#[test]
fn a_note_is_read_and_answered() {
    let test = "board::use_tests::a_note_is_read_and_answered";
    on_a_new_account(test, |host| {
        if !family(host) {
            return;
        }
        let mut lea = opens();
        lea.sees("No notes for now.");
        // (left while the board is open)
        tom_writes("Can we have pizza?");
        lea.sees("Can we have pizza?");
        lea.clicks("Reply…");
        lea.sees("Reply to Tom");
        lea.sees("Their note will be marked as read.");
        writes(&mut lea, "Your reply", "Yes");
        lea.clicks("Reply");
        lea.sees("In reply to “Can we have pizza?”");
        lea.presses_named(RECEIVED);
        lea.sees("Already read");
        let notes = notes_in("tom");
        assert_eq!(notes.len(), 1);
        let answer = &notes[0].1;
        assert!(
            answer.contains("Yes") && answer.contains("Can we have pizza?"),
            "{answer}"
        );
        assert!(notes_in("lea").is_empty());

        tom_writes("Thank you");
        let mut lea = opens();
        lea.sees("New");
        lea.clicks("Mark as read");
        assert!(notes_in("lea").is_empty());

        // Both are read: the first one goes, for Léa alone
        lea.clicks("Remove…");
        lea.sees("It only goes from your own board.");
        lea.clicks("Cancel");
        lea.clicks("Remove…");
        lea.clicks("Remove");
        lea.waits::<()>();
        assert!(!lea.shows("Thank you"));
        lea.sees("Can we have pizza?");
    });
}

#[test]
fn a_note_goes_to_everyone_and_is_followed() {
    let test = "board::use_tests::a_note_goes_to_everyone_and_is_followed";
    on_a_new_account(test, |host| {
        if !family(host) {
            return;
        }
        let mut lea = opens();
        lea.clicks("Write a note…");
        lea.presses_named("The whole family");
        writes(&mut lea, "The note", "Dinner at 7");
        lea.clicks("Leave the note");
        lea.sees("For the whole family");
        lea.sees("Not received yet.");
        let notes = notes_in("tom");
        assert_eq!(notes.len(), 1);
        assert!(notes[0].1.contains("Dinner at 7"));
        assert_eq!(notes_in("paul").len(), 1);

        let id = &notes[0].0;
        tom_marks(id, family_board::drop_seen, "seen");
        let mut lea = opens();
        lea.presses_named(SENT);
        lea.sees("Received by Tom. Not received yet by Paul.");
        tom_marks(id, family_board::drop_receipt, "read");
        let mut lea = opens();
        lea.presses_named(SENT);
        lea.sees("Read by Tom. Not received yet by Paul.");

        // Taken back where it was not read
        lea.clicks("Remove…");
        lea.sees("It also goes from the boards where it has not been read.");
        lea.clicks("Remove");
        lea.waits::<()>();
        assert!(!lea.shows("Dinner at 7"));
        assert!(notes_in("paul").is_empty());
    });
}

/// From a note being written or answered: the link above the title leads
/// back to the board, as Cancel and Escape do, and nothing is left
#[test]
fn a_note_not_left_leads_back() {
    let test = "board::use_tests::a_note_not_left_leads_back";
    on_a_new_account(test, |host| {
        if !family(host) {
            return;
        }
        tom_writes("Can we have pizza?");
        let mut lea = opens();
        for (opens_it, title, field) in [
            ("Write a note…", "Write a note", "The note"),
            ("Reply…", "Reply to Tom", "Your reply"),
        ] {
            let ways: [fn(&mut Person<Board>); 3] = [
                |lea| assert!(lea.presses_named("Family board")),
                |lea| lea.clicks("Cancel"),
                |lea| lea.presses(Named::Escape),
            ];
            for way in ways {
                lea.clicks(opens_it);
                lea.sees(title);
                writes(&mut lea, field, "Yes");
                way(&mut lea);
                lea.sees("Notes left on this computer.");
                assert!(!lea.shows(title));
            }
        }
        assert!(notes_in("tom").is_empty());
    });
}

/// The disk refuses to keep that Tom's note was read: Escape and Alt + Left
/// close what says so, and the answer being written stays
#[test]
fn what_did_not_work_closes_alone() {
    let test = "board::use_tests::what_did_not_work_closes_alone";
    on_a_new_account(test, |host| {
        if !family(host) {
            return;
        }
        tom_writes("Can we have pizza?");
        let mut lea = opens();
        let kept = sterenn_apps::system::xdg("XDG_STATE_HOME", ".local/state").join("sterenn");
        std::fs::create_dir_all(kept.parent().expect("a folder")).expect("a folder");
        std::fs::write(&kept, "").expect("a file in its place");
        let ways: [fn(&mut Person<Board>); 2] = [
            |lea| lea.presses(Named::Escape),
            |lea| lea.presses_with(Modifiers::ALT, Named::ArrowLeft),
        ];
        for way in ways {
            lea.clicks("Mark as read");
            lea.sees("“Mark as read” did not work");
            way(&mut lea);
            assert!(!lea.shows("“Mark as read” did not work"));
            lea.sees("Can we have pizza?");
        }
    });
}

#[test]
fn the_board_says_why_it_is_empty() {
    let test = "board::use_tests::the_board_says_why_it_is_empty";
    on_a_new_account(test, |host| {
        if !family(host) {
            return;
        }
        let mut lea = opens();
        lea.clicks("Write a note…");
        lea.clicks("Leave the note");
        lea.sees("Choose who it is for.");
        lea.presses_named("Tom");
        lea.clicks("Leave the note");
        lea.sees("Write a few words first.");
        // Ten notes wait for Tom, then one more
        for n in 0..=family_board::PENDING {
            if n > 0 {
                lea.presses_named("Tom");
            }
            writes(&mut lea, "The note", &format!("Note {n}"));
            lea.clicks("Leave the note");
            if n < family_board::PENDING {
                lea.sees(&format!("Note {n}"));
                lea.clicks("Write a note…");
            }
        }
        lea.sees("Tom already has 10 notes from you waiting. Wait until some are read.");

        let off = format!("{}/lea.{}", family_board::OFF, me().1);
        host.write(&off, "");
        let rules = sterenn_apps::parental_rules::Rules {
            board: false,
            ..Default::default()
        };
        host.write("/var/lib/sterenn/parental-rules/lea.json", &rules.to_json());
        opens().sees("A parent turned the family board off.");
        std::fs::remove_file(host.path(&off)).expect("the mark");
        std::fs::remove_file(host.path("/var/lib/sterenn/parental-rules/lea.json")).expect("rules");
        std::fs::remove_dir_all(host.path(family_board::BOXES)).expect("the boxes");
        opens().sees("The family board is not ready yet. It will be after the computer restarts.");
        host.write("/etc/passwd", "lea:x:1000:1000:Léa:/home/lea:/bin/bash\n");
        opens().sees("The family board is for computers with several accounts.");
    });
}
