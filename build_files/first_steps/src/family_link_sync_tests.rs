// The link service's loop: what an exchange says of a computer, when one
// is due, and the waits after a computer could not be reached.

use super::*;

fn report(exchanged: Option<Exchanged>, own: bool, refused: bool) -> Report {
    Report {
        peer: "0123456789abcdef".into(),
        exchanged,
        hash: Some(7),
        refused,
        own,
        started: Instant::now(),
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
    // Then out of reach (its service stopped): still said so
    note(&mut state, &mut seen, report(None, true, false), now, 1000);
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
        next: None,
    };
    let mut state = State::default();
    assert!(due(&state, &out(1, 0), now));
    state.delivered = Some(1);
    state.last = Some(now);
    assert!(!due(&state, &out(1, 0), now));
    assert!(due(&state, &out(2, 0), now));
    assert!(due(&state, &out(1, 1), now));
    assert!(due(&state, &out(1, 0), now + Duration::from_secs(60)));
}

#[test]
fn a_list_that_an_older_one_can_have_followed_is_sent_again() {
    let start = Instant::now();
    let at = |ms: u64| start + Duration::from_millis(ms);
    let sent = |hash: u64, started: Instant, through: bool| Report {
        hash: Some(hash),
        started,
        ..report(
            through.then(|| Exchanged {
                delivered: true,
                ..Exchanged::default()
            }),
            false,
            false,
        )
    };
    let unreached = || Report {
        hash: None,
        ..sent(1, at(0), false)
    };
    // Noted one after the other, 10 ms apart
    let delivered = |reports: Vec<Report>| {
        let (mut state, mut seen) = (State::default(), Seen::default());
        for (report, end) in reports.into_iter().zip([10, 20, 30]) {
            note(&mut state, &mut seen, report, at(end), 1000);
        }
        state.delivered
    };
    let (old, new) = (|| sent(1, at(0), true), || sent(2, at(5), true));
    let cut = || sent(1, at(0), false);
    // One after the other, or together with the same list
    assert_eq!(delivered(vec![old(), sent(2, at(15), true)]), Some(2));
    assert_eq!(delivered(vec![new(), new()]), Some(2));
    // Together, the list changed in between: whichever ends last, even cut
    for reports in [
        vec![old(), new()],
        vec![new(), old()],
        vec![new(), cut()],
        vec![cut(), new()],
        vec![new(), unreached(), cut()],
    ] {
        assert_eq!(delivered(reports), None);
    }
    // A computer that was not reached got nothing
    assert_eq!(delivered(vec![new(), unreached()]), Some(2));
}

#[test]
fn a_computer_that_says_goodbye_is_no_longer_linked() {
    let now = Instant::now();
    let mut state = State::default();
    let mut seen = Seen::default();
    let said = |unlinked: bool, left: bool| Exchanged {
        unlinked,
        left,
        ..Exchanged::default()
    };
    note(
        &mut state,
        &mut seen,
        report(Some(said(true, false)), false, false),
        now,
        1000,
    );
    assert!(seen.refused);
    assert_eq!(state.next_try, Some(now + Duration::from_secs(20)));
    // An exchange that began before the goodbye ends after it: still said so
    let before = || Report {
        started: now.checked_sub(Duration::from_millis(1)).unwrap(),
        ..report(Some(said(false, false)), true, false)
    };
    note(&mut state, &mut seen, before(), now, 1000);
    assert!(seen.refused);
    assert_eq!(state.next_try, Some(now + Duration::from_secs(40)));
    // The same when it only refused this computer's key
    let mut refusing = State::default();
    seen.refused = false;
    note(
        &mut refusing,
        &mut seen,
        report(None, true, true),
        now,
        1000,
    );
    note(&mut refusing, &mut seen, before(), now, 1000);
    assert!(seen.refused);
    // Linked again: forgotten at the first exchange
    note(
        &mut state,
        &mut seen,
        report(Some(said(false, false)), true, false),
        now,
        2000,
    );
    assert!(!seen.refused && state.next_try.is_none());
    // An answer it could not keep: sent again later, not at once
    note(
        &mut state,
        &mut seen,
        report(Some(said(false, true)), true, false),
        now,
        3000,
    );
    assert_eq!(state.next_try, Some(now + Duration::from_secs(20)));
    assert_eq!(seen.seen, Some(3000));
}

#[test]
fn the_service_sleeps_until_something_is_due() {
    let now = Instant::now();
    let secs = Duration::from_secs;
    let mut state = State::default();
    // Never seen: at once
    assert_eq!(idle(&state, None, now, 1000), secs(0));
    state.last = Some(now);
    assert_eq!(idle(&state, None, now, 1000), KEEP_IN_TOUCH);
    assert_eq!(idle(&state, None, now + secs(50), 1000), secs(10));
    // A refusal that leaves after the window's Undo
    assert_eq!(idle(&state, Some(1015), now, 1000), secs(15));
    assert_eq!(idle(&state, Some(990), now, 1000), secs(0));
    assert_eq!(idle(&state, Some(9000), now, 1000), KEEP_IN_TOUCH);
    // Out of reach: when it is tried again
    state.next_try = Some(now + secs(80));
    assert_eq!(idle(&state, Some(1000), now, 1000), secs(80));
    assert_eq!(idle(&state, None, now + secs(80), 1000), secs(0));
    // An exchange under way ends with a word of its own
    state.busy = true;
    assert_eq!(idle(&state, Some(1000), now, 1000), KEEP_IN_TOUCH);
}

#[test]
fn without_avahi_the_announcement_waits_longer_each_time() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    runtime.block_on(async {
        let mut now = Instant::now();
        let id = "0123456789abcdef".to_owned();
        let mut presence = Presence::default();
        let mut waits = Vec::new();
        for _ in 0..5 {
            presence.keep(&Network::None, Some(&id), 1, now).await;
            waits.push(presence.next_try.unwrap().duration_since(now).as_secs());
            // (asked again too early: nothing is tried)
            presence.keep(&Network::None, Some(&id), 1, now).await;
            now = presence.next_try.unwrap();
        }
        assert_eq!(waits, [20, 40, 80, 120, 120]);
        assert_eq!(presence.failures, 5);
        let table = crate::family_link_avahi::tests::Table::default();
        let network = Network::Table(table.clone());
        presence.keep(&network, Some(&id), 7, now).await;
        assert_eq!(table.browse(LINK_TYPE), std::slice::from_ref(&id));
        assert_eq!((presence.failures, presence.next_try), (0, None));
        // Avahi restarted and forgot it: seen at the next look, a minute
        // after the last one
        table.remove(&id);
        let looked = presence.checked.unwrap();
        let soon = looked + KEEP_IN_TOUCH - Duration::from_secs(1);
        presence.keep(&network, Some(&id), 7, soon).await;
        assert!(table.browse(LINK_TYPE).is_empty());
        now = looked + KEEP_IN_TOUCH;
        presence.keep(&network, Some(&id), 7, now).await;
        assert_eq!(table.browse(LINK_TYPE), std::slice::from_ref(&id));
        // (looked at again within a minute: nothing to wait for)
        assert_eq!(presence.idle(now), KEEP_IN_TOUCH);
        presence.keep(&network, None, 7, now).await;
        assert!(table.browse(LINK_TYPE).is_empty());
    });
}

/// A TLS server that answers one connection after the other, by its key
async fn answers(tls: Arc<crate::family_link_tls::Tls>, listener: tokio::net::TcpListener) {
    while let Ok((tcp, _)) = listener.accept().await {
        let _ = tls.acceptor.accept(tcp).await;
    }
}

#[test]
fn another_computer_at_the_last_address_is_not_the_linked_one() {
    use crate::tests::{loopback, side};
    let _host = sterenn_core::host::Host::new("sync-address");
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let id = "0123456789abcdef";
        let (tls, own_key) = side(&[]);
        let (stranger, _) = side(&[(own_key.clone(), id)]);
        let (linked, linked_key) = side(&[(own_key, id)]);
        // (the key's 32 bytes, after the 12 that say what it is)
        let link_key = sterenn_core::family_messages::hex(&linked_key[12..]);
        let (at_stranger, stranger_address) = loopback().await;
        let (at_linked, linked_address) = loopback().await;
        tokio::spawn(answers(Arc::new(stranger), at_stranger));
        tokio::spawn(answers(Arc::new(linked), at_linked));
        let table = crate::family_link_avahi::tests::Table::default();
        let (reports, _received) = unbounded_channel();
        let shared = Shared {
            tls,
            network: Network::Table(table.clone()),
            port: 1,
            pairing: Default::default(),
            found: Default::default(),
            addresses: Default::default(),
            reports,
        };
        let last = |shared: &Shared| locked(&shared.addresses).get(id).copied();

        // Nowhere else to look: not reached, which is no refusal
        locked(&shared.addresses).insert(id.to_owned(), stranger_address);
        assert_eq!(connect(&shared, id, &link_key).await.err(), Some(false));
        assert_eq!(last(&shared), None);
        // The network says where it is now
        table.announce(id, LINK_TYPE, linked_address.port(), Vec::new());
        locked(&shared.addresses).insert(id.to_owned(), stranger_address);
        assert!(connect(&shared, id, &link_key).await.is_ok());
        assert_eq!(last(&shared), Some(linked_address));
        assert_eq!(connect(&shared, id, "no key").await.err(), Some(false));
    });
}
