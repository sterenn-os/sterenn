// What two link services say to each other: the frames, what is kept of
// what the other computer sent, and what is due for it.

use super::*;
use sterenn_core::host::Host;

const ME: &str = "aaaaaaaaaaaaaaaa";
const PEER: &str = "bbbbbbbbbbbbbbbb";

fn host(name: &str) -> Host {
    let host = Host::new(name);
    for dir in ["remote", "inbox", "send"] {
        std::fs::create_dir_all(host.path(&format!("/var/lib/sterenn/family-link/{dir}"))).unwrap();
    }
    host
}

fn list(id: &str) -> List {
    List {
        id: id.into(),
        name: "Office".into(),
        children: Vec::new(),
    }
}

#[test]
fn a_frame_goes_through_and_a_huge_one_is_refused() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    runtime.block_on(async {
        let (mut a, mut b) = tokio::io::duplex(4096);
        let message = json!({"t": "hello", "name": "Léa’s laptop"});
        write_frame(&mut a, &message).await.unwrap();
        assert_eq!(read_frame(&mut b).await.unwrap(), message);
        a.write_u32(u32::try_from(LARGEST).unwrap() + 1)
            .await
            .unwrap();
        assert!(read_frame(&mut b).await.is_err());
        // (the largest one goes: 1 MiB)
        let (mut a, mut b) = tokio::io::duplex(LARGEST + 4);
        let largest = json!("x".repeat(1024 * 1024 - 2));
        write_frame(&mut a, &largest).await.unwrap();
        assert_eq!(read_frame(&mut b).await.unwrap(), largest);
        let (mut a, mut b) = tokio::io::duplex(64);
        a.write_u32(3).await.unwrap();
        a.write_all(b"{{{").await.unwrap();
        assert!(read_frame(&mut b).await.is_err());
    });
}

#[test]
fn only_the_computer_s_own_list_and_answers_are_kept() {
    let host = host("wire-keep");
    // A list that says it is another computer's
    let other =
        json!({"t": "list", "list": serde_json::from_str::<Value>(&list(ME).to_json()).unwrap()});
    assert_eq!(keep(PEER, &other), None);
    assert!(!host.exists(&format!("/var/lib/sterenn/family-link/remote/{PEER}.json")));
    let own =
        json!({"t": "list", "list": serde_json::from_str::<Value>(&list(PEER).to_json()).unwrap()});
    assert_eq!(keep(PEER, &own), Some(json!({"t": "got-list"})));
    assert!(host.exists(&format!("/var/lib/sterenn/family-link/remote/{PEER}.json")));
    // An answer under a name that is no message id
    let answer =
        |msg: &str| json!({"t": "answer", "msg": msg, "signed": {"body": "{}", "sig": "00"}});
    assert_eq!(keep(PEER, &answer("../../x")), None);
    assert_eq!(
        keep(PEER, &answer("0123456789abcdef")),
        Some(json!({"t": "ack", "msg": "0123456789abcdef"}))
    );
    let kept: Value = serde_json::from_str(
        &std::fs::read_to_string(
            host.path("/var/lib/sterenn/family-link/inbox/0123456789abcdef.json"),
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(kept["peer"], PEER);
    assert_eq!(keep(PEER, &json!({"t": "other"})), None);
    // Neither one that root would drop as too large, nor more than it takes
    // at once
    let large = json!({"t": "answer", "msg": "fedcba9876543210", "signed": "x".repeat(17_000)});
    assert_eq!(keep(PEER, &large), None);
    for n in 0..150 {
        keep(PEER, &answer(&format!("{n:016x}")));
    }
    let inbox = host.path("/var/lib/sterenn/family-link/inbox");
    assert_eq!(std::fs::read_dir(inbox).unwrap().count(), 100);
}

#[test]
fn what_is_due_for_a_computer() {
    let host = host("wire-due");
    // No list written by the service (no children): an empty one
    let out = outgoing(ME, PEER, 1000);
    let empty = List::from_json(&out.list).unwrap();
    assert_eq!((empty.id.as_str(), empty.children.len()), (ME, 0));
    assert_eq!(out.hash, fnv(out.list.as_bytes()));
    // Another computer's list is never sent as this one's
    host.write(
        "/var/lib/sterenn/family-link/outbox.json",
        &list(PEER).to_json(),
    );
    assert_eq!(
        List::from_json(&outgoing(ME, PEER, 1000).list).unwrap().id,
        ME
    );
    host.write(
        "/var/lib/sterenn/family-link/outbox.json",
        &list(ME).to_json(),
    );
    assert_eq!(
        List::from_json(&outgoing(ME, PEER, 1000).list)
            .unwrap()
            .name,
        "Office"
    );
    // The answers for this computer whose time came, in order
    let send = |name: &str, msg: &str, after: u64| {
        host.write(
            &format!("/var/lib/sterenn/family-link/send/{name}.json"),
            &json!({"msg": msg, "after": after, "signed": {"sig": msg}}).to_string(),
        );
    };
    send(&format!("{PEER}-2"), "2222222222222222", 900);
    send(&format!("{PEER}-1"), "1111111111111111", 0);
    send(&format!("{PEER}-3"), "3333333333333333", 1015);
    send("cccccccccccccccc-4", "4444444444444444", 0);
    send(&format!("{PEER}-5"), "not an id", 0);
    let due: Vec<String> = outgoing(ME, PEER, 1000)
        .answers
        .into_iter()
        .map(|(msg, _, _)| msg)
        .collect();
    assert_eq!(due, ["1111111111111111", "2222222222222222"]);
    assert_eq!(outgoing(ME, PEER, 1015).answers.len(), 3);
    // When the next one leaves, for the loop to wake then
    send(&format!("{PEER}-6"), "6666666666666666", 1030);
    assert_eq!(outgoing(ME, PEER, 1000).next, Some(1015));
    assert_eq!(outgoing(ME, PEER, 1015).next, Some(1030));
    assert_eq!(outgoing(ME, PEER, 1030).next, None);
}

#[test]
fn an_answer_that_is_not_confirmed_does_not_fail_the_rest() {
    let _host = host("wire-unconfirmed");
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let (ours, mut theirs) = tokio::io::duplex(64 * 1024);
        let answer = |msg: &str| (msg.to_owned(), json!({}), PathBuf::from("x"));
        let out = Outgoing {
            list: list(ME).to_json(),
            answers: vec![answer("1111111111111111"), answer("2222222222222222")],
            ..Outgoing::default()
        };
        let other = async {
            for message in [
                json!({"t": "hello", "v": 1, "id": PEER, "name": "Office"}),
                json!({"t": "end"}),
                json!({"t": "got-list"}),
                json!({"t": "ack", "msg": "2222222222222222"}),
            ] {
                write_frame(&mut theirs, &message).await.unwrap();
            }
            // (it stays there and says nothing more)
            while read_frame(&mut theirs).await.is_ok() {}
        };
        let (done, ()) = tokio::join!(exchange(ours, ME, PEER, out), other);
        let done = done.unwrap();
        assert!(done.delivered && done.left && !done.unlinked);
        assert_eq!(done.acked, BTreeSet::from(["2222222222222222".to_owned()]));
        assert_eq!(done.name.as_deref(), Some("Office"));
    });
}

#[test]
fn a_goodbye_is_understood() {
    let _host = host("wire-goodbye");
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let (ours, theirs) = tokio::io::duplex(64 * 1024);
        let out = Outgoing {
            list: list(ME).to_json(),
            ..Outgoing::default()
        };
        let (done, told) = tokio::join!(exchange(ours, ME, PEER, out), goodbye(theirs, PEER));
        told.unwrap();
        let done = done.unwrap();
        assert!(done.unlinked && !done.delivered);
        // From another computer than the one TLS proved: an error
        let (ours, theirs) = tokio::io::duplex(64 * 1024);
        let (done, _) = tokio::join!(
            exchange(ours, ME, PEER, Outgoing::default()),
            goodbye(theirs, ME)
        );
        assert!(done.is_err());
    });
}

#[tokio::test]
async fn a_computer_says_hello_first() {
    let _host = host("wire-hello");
    let hello = |v: u64| json!({"t": "hello", "v": v, "id": PEER, "name": "Office"});
    let exchanged = async |messages: Vec<Value>| {
        let (ours, mut theirs) = tokio::io::duplex(64 * 1024);
        let other = async {
            for message in messages {
                write_frame(&mut theirs, &message).await.unwrap();
            }
            while read_frame(&mut theirs).await.is_ok() {}
        };
        let out = Outgoing::default();
        tokio::join!(exchange(ours, ME, PEER, out), other).0
    };
    let ends = [json!({"t": "got-list"}), json!({"t": "end"})];
    assert!(exchanged(ends.to_vec()).await.is_err());
    // Its version: this one, an earlier one, a later one
    let now = parental_links::VERSION;
    for (v, newer) in [(now, false), (0, false), (now + 1, true)] {
        let done = exchanged([&[hello(v)][..], &ends].concat()).await.unwrap();
        assert_eq!((done.newer, done.left), (newer, false), "version {v}");
    }
}

#[tokio::test]
async fn a_computer_that_leaves_before_reading_is_no_success() {
    let _host = host("wire-leaves");
    // (too small for the list: this side is still writing it)
    let (ours, mut theirs) = tokio::io::duplex(256);
    let mut long = list(ME);
    long.name = "x".repeat(4096);
    let out = Outgoing {
        list: long.to_json(),
        ..Outgoing::default()
    };
    let other = async {
        for message in [
            json!({"t": "hello", "v": 1, "id": PEER, "name": "Office"}),
            json!({"t": "got-list"}),
            json!({"t": "end"}),
        ] {
            write_frame(&mut theirs, &message).await.unwrap();
        }
        drop(theirs);
    };
    let (done, ()) = tokio::join!(exchange(ours, ME, PEER, out), other);
    assert!(done.is_err());
}
