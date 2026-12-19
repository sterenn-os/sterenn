// The link service's loop: what an exchange says of a computer, when one
// is due, and the waits after a computer could not be reached.

use super::*;

fn report(exchanged: Option<Exchanged>, own: bool, refused: bool) -> Report {
    Report {
        peer: "0123456789abcdef".into(),
        exchanged,
        hash: 7,
        address: Some("192.168.1.20:48621".parse().unwrap()),
        refused,
        own,
    }
}

#[test]
fn an_exchange_notes_when_the_computer_was_seen() {
    let now = Instant::now();
    let mut state = State {
        busy: true,
        failures: 3,
        ..State::default()
    };
    let mut seen = Seen::default();
    let exchanged = Exchanged {
        name: Some("Office".into()),
        delivered: true,
        ..Exchanged::default()
    };
    note(
        &mut state,
        &mut seen,
        report(Some(exchanged), true, false),
        now,
        1000,
    );
    assert!(!state.busy);
    assert_eq!(
        (state.failures, state.next_try, state.delivered),
        (0, None, Some(7))
    );
    assert!(state.address.is_some());
    assert_eq!((seen.seen, seen.delivered), (Some(1000), Some(1000)));
    assert_eq!(seen.name.as_deref(), Some("Office"));
    // Seen again without getting the list: the last delivery stays
    let mut state_after = State::default();
    note(
        &mut state_after,
        &mut seen,
        report(Some(Exchanged::default()), false, false),
        now,
        2000,
    );
    assert_eq!((seen.seen, seen.delivered), (Some(2000), Some(1000)));
    assert_eq!(seen.name.as_deref(), Some("Office"));
}

#[test]
fn a_computer_out_of_reach_is_tried_less_and_less_often() {
    let now = Instant::now();
    let mut state = State::default();
    let mut seen = Seen::default();
    let mut waits = Vec::new();
    for _ in 0..6 {
        note(&mut state, &mut seen, report(None, true, false), now, 1000);
        waits.push(state.next_try.unwrap().duration_since(now).as_secs());
    }
    assert_eq!(waits, [20, 40, 80, 120, 120, 120]);
    assert!(!seen.refused && seen.seen.is_none());
    // Unlinked over there: said so
    note(&mut state, &mut seen, report(None, true, true), now, 1000);
    assert!(seen.refused);
    // An exchange it started that did not go through changes nothing
    let before = state.failures;
    note(&mut state, &mut seen, report(None, false, false), now, 1000);
    assert_eq!(state.failures, before);
}

#[test]
fn an_exchange_is_due_for_news_or_after_a_minute() {
    let now = Instant::now();
    let out = |hash: u64, answers: usize| wire::Outgoing {
        list: String::new(),
        hash,
        answers: (0..answers)
            .map(|i| (format!("{i:016x}"), serde_json::Value::Null, "x".into()))
            .collect(),
    };
    let mut state = State::default();
    assert!(due(&state, &out(1, 0), now));
    state.delivered = Some(1);
    state.last = Some(now);
    assert!(!due(&state, &out(1, 0), now));
    assert!(due(&state, &out(2, 0), now));
    assert!(due(&state, &out(1, 1), now));
    assert!(due(&state, &out(1, 0), now + Duration::from_secs(61)));
}

#[test]
fn a_link_key_is_read_from_its_hex() {
    assert_eq!(unhex32(&"ab".repeat(32)), Some([0xab; 32]));
    assert_eq!(unhex32(&"ab".repeat(31)), None);
    assert_eq!(unhex32(&"zz".repeat(32)), None);
}
