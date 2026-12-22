// Linking two computers: what each says of itself, the codes, and a whole
// run on both sides, with the right code and with a wrong one.

use super::*;
use crate::tests::{ME, OFFICE};
use std::sync::mpsc::Sender;

/// One side of a run, on its own computer (a thread with its own host):
/// what it says of itself, and how the run ended there. `run` keeps the
/// hosts of tests running at the same time apart.
fn side(
    run: &str,
    name: &str,
    id: &'static str,
    other: &'static str,
    code: &'static str,
    stream: UnixStream,
    shows: bool,
) -> std::thread::JoinHandle<(End, bool)> {
    let name = name.to_owned();
    let host_name = format!("{name}-{run}");
    std::thread::spawn(move || {
        let host = sterenn_core::host::Host::new(&host_name);
        stream
            .set_read_timeout(Some(Duration::from_millis(250)))
            .unwrap();
        let mut control = Control {
            stream,
            buffer: Vec::new(),
        };
        // (the window stays open: its sender lives to the end)
        let (_window, lines): (Sender<Option<String>>, _) = std::sync::mpsc::channel();
        let key = SigningKey::from_bytes(&[if shows { 1 } else { 2 }; 32]);
        let about = json!({
            "id": id, "name": name, "link_key": "ab".repeat(32),
            "answer_key": hex(key.verifying_key().as_bytes()),
        })
        .to_string();
        let sid = [9u8; 16];
        let end = if shows {
            show(&mut control, &lines, code, &sid, id, &about)
        } else {
            join(&mut control, &lines, code, &sid, id, &about)
        };
        let kept = host.exists(&format!("/var/lib/sterenn/family-link/links/{other}.json"));
        (end, kept)
    })
}

/// Both sides of a run, the root of each talking straight to the other's
/// (in place of the two link services)
fn run_both(shown: &'static str, typed: &'static str) -> ((End, bool), (End, bool)) {
    let (a, b) = UnixStream::pair().unwrap();
    let showing = side(typed, "pair-office", OFFICE, ME, shown, a, true);
    let typing = side(typed, "pair-laptop", ME, OFFICE, typed, b, false);
    (showing.join().unwrap(), typing.join().unwrap())
}

#[test]
fn the_same_code_links_both_computers() {
    let (office, laptop) = run_both("482915", "482915");
    assert_eq!(office, (End::Linked("pair-laptop".into()), true));
    assert_eq!(laptop, (End::Linked("pair-office".into()), true));
}

#[test]
fn a_wrong_code_links_neither() {
    let (office, laptop) = run_both("482915", "482916");
    assert_eq!(office, (End::Wrong, false));
    assert_eq!(laptop, (End::Wrong, false));
}

#[test]
fn what_the_other_computer_says_of_itself_is_checked() {
    let key = SigningKey::from_bytes(&[7; 32]);
    let good = json!({
        "id": OFFICE, "name": "Office", "link_key": "ab".repeat(32),
        "answer_key": hex(key.verifying_key().as_bytes()),
    });
    assert!(about_them(&good.to_string(), ME).is_some());
    for (field, value) in [
        ("id", json!(ME)),
        ("id", json!("../../etc")),
        ("name", json!("")),
        ("link_key", json!("zz")),
        ("answer_key", json!("00".repeat(31))),
    ] {
        let mut bad = good.clone();
        bad[field] = value;
        assert!(about_them(&bad.to_string(), ME).is_none(), "{field}");
    }
    for _ in 0..50 {
        let code = new_code();
        assert_eq!(code.len(), 6);
        assert!(code.bytes().all(|b| b.is_ascii_digit()));
    }
}
