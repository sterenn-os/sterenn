// The family board: every page fits in its window, in every language.

use super::*;
use crate::fits_check;

/// At the default size, in every language, for a family of four: a new
/// note and two read, one of them to the whole family, then three notes
/// sent, the last one read by one of three and shown to another, then a
/// note being written, and a reply. More notes may scroll.
#[test]
fn everything_fits() {
    fits_check::each_language("board::fits_tests::everything_fits", || {
        crate::i18n::init(&crate::i18n::TOOLS);
        let (mut app, _) = Board::init(Core::default(), Flags);
        app.without = None;
        app.people = ["Léa", "Tom", "Maximilian"]
            .iter()
            .zip(1001..)
            .map(|(name, uid)| Person {
                user: name.to_lowercase(),
                uid,
                name: (*name).to_owned(),
                picture: None,
                off: false,
            })
            .collect();
        let words = "Pizza at half past seven!".to_owned();
        let note = |at: u32| Note {
            id: format!("note-{at}"),
            from: 1001 + at,
            all: at == 2,
            text: words.clone(),
            answers: None,
            written: 1_765_000_000 + i64::from(at) * 60,
        };
        app.notes = vec![note(0)];
        app.received = [1, 2]
            .map(|at| Received {
                note: note(at),
                user: String::new(),
                read: 1_765_000_500,
            })
            .into();
        app.sent = [false, false, true]
            .iter()
            .zip(1..)
            .map(|(all, at)| Sent {
                all: *all,
                text: words.clone(),
                answers: None,
                at: 1_765_000_000 + at,
                // (one read, one received, one not yet: the longest words)
                copies: (1001..if *all { 1004 } else { 1002 })
                    .map(|uid| Copy {
                        user: format!("user{uid}"),
                        uid,
                        id: format!("sent-{at}-{uid}"),
                        seen: (uid < 1003).then_some(1_765_000_050),
                        read: (uid == 1001).then_some(1_765_000_100),
                    })
                    .collect(),
            })
            .collect();
        app.read_times(1_765_000_600);
        let mut wrong = Vec::new();
        fits_check::look_first(&mut wrong, &app, SIZE, "Notes received");
        app.show(Tab::Sent);
        fits_check::look_first(&mut wrong, &app, SIZE, "Notes sent");
        let _ = app.handle(Message::Write);
        fits_check::look(&mut wrong, &app, SIZE, "Write a note");
        // (families of five and six: the choices take two lines)
        let person = app.people[0].clone();
        for more in ["Alexandra", "Ève"] {
            app.people.push(Person {
                user: more.to_lowercase(),
                uid: 1002 + app.people.len() as u32,
                name: more.to_owned(),
                ..person.clone()
            });
            let page = format!("Write a note, {} at home", app.people.len() + 1);
            fits_check::look(&mut wrong, &app, SIZE, &page);
        }
        app.back();
        // (the longest note, answered)
        app.notes[0].text = "Mot ".repeat(35).trim_end().to_owned();
        let _ = app.handle(Message::Reply("note-0".to_owned()));
        assert!(app.answering.is_some());
        fits_check::look(&mut wrong, &app, SIZE, "Reply");
        wrong
    });
}
