// The answers to a linked computer's requests: signed for a request that
// waits, checked and applied once.

use super::*;
use crate::tests::{ME, OFFICE, host, link_office, office_list};

/// An answer as `sign` writes it, signed by this key
fn signed(key: &SigningKey, body: &Value, peer: &str) -> String {
    let body = body.to_string();
    let signature = key.sign(&[SIGNED, body.as_bytes()].concat());
    json!({"peer": peer, "signed": {"body": body, "sig": hex(&signature.to_bytes())}}).to_string()
}

fn body(id: &str, answer: &str, unix: u64) -> Value {
    json!({
        "v": 1, "from": OFFICE, "to": ME, "id": id, "user": "lea", "kind": "time",
        "name": "30", "answer": answer, "by": "Marie", "unix": unix, "msg": "1111111111111111",
    })
}

#[test]
fn only_a_linked_computer_s_signed_answer_is_applied() {
    let _host = host("keys-check");
    let office = SigningKey::from_bytes(&[7; 32]);
    let stranger = SigningKey::from_bytes(&[8; 32]);
    let now = 1_797_704_760;
    let id = "aaaaaaaaaaaaaaaa";
    // Not linked yet
    assert_eq!(
        check(&signed(&office, &body(id, "today", now), OFFICE), ME, now).err(),
        Some("from a computer not linked")
    );
    link_office(&office);
    let checked = check(&signed(&office, &body(id, "today", now), OFFICE), ME, now).unwrap();
    assert_eq!((checked.id.as_str(), checked.by.as_str()), (id, "Marie"));
    // Another key, another computer, a changed word, too old
    assert_eq!(
        check(&signed(&stranger, &body(id, "today", now), OFFICE), ME, now).err(),
        Some("a wrong signature")
    );
    assert_eq!(
        check(
            &signed(&office, &body(id, "today", now), OFFICE),
            "1111222233334444",
            now
        )
        .err(),
        Some("for another computer")
    );
    assert_eq!(
        check(
            &signed(&office, &body(id, "today", now), "5555666677778888"),
            ME,
            now
        )
        .err(),
        Some("from another computer than the one that sent it")
    );
    let text = signed(&office, &body(id, "today", now), OFFICE).replace("today", "no");
    assert_eq!(check(&text, ME, now).err(), Some("a wrong signature"));
    assert_eq!(
        check(
            &signed(&office, &body(id, "today", now - 8 * 86_400), OFFICE),
            ME,
            now
        )
        .err(),
        Some("too old, or ahead of this clock")
    );
    // Time is never given for good
    assert_eq!(
        check(&signed(&office, &body(id, "always", now), OFFICE), ME, now).err(),
        Some("not an answer")
    );
    assert_eq!(check("{}", ME, now).err(), Some("no body"));
}

#[test]
fn applying_runs_the_service_once_per_answer() {
    let host = host("keys-apply");
    let office = SigningKey::from_bytes(&[7; 32]);
    link_office(&office);
    // The service applies a request once, then says it no longer waits
    host.program(
        "sterenn-parental-daemon",
        r#"[ -e "$ROOT/applied" ] && exit 23; touch "$ROOT/applied"; exit 0"#,
    );
    host.program("sterenn-parental-helper", "exit 0");
    let now = unix_now();
    let answer = signed(&office, &body("aaaaaaaaaaaaaaaa", "today", now), OFFICE);
    host.write("/var/lib/sterenn/family-link/inbox/a.json", &answer);
    host.write("/var/lib/sterenn/family-link/inbox/b.json", &answer);
    host.write("/var/lib/sterenn/family-link/inbox/c.json", "not an answer");
    assert_eq!(apply(), 0);
    let calls: Vec<String> = host
        .calls()
        .into_iter()
        .filter(|call| call.starts_with("sterenn-parental"))
        .collect();
    assert_eq!(
        calls,
        [
            "sterenn-parental-daemon answer lea time 30 today from 0123456789abcdef aaaaaaaaaaaaaaaa Marie",
            "sterenn-parental-daemon answer lea time 30 today from 0123456789abcdef aaaaaaaaaaaaaaaa Marie",
        ]
    );
    assert_eq!(
        std::fs::read_dir(host.path("/var/lib/sterenn/family-link/inbox"))
            .unwrap()
            .count(),
        0
    );
    // A site for good: added to the rules too
    std::fs::remove_file(host.path("applied")).unwrap();
    let mut site = body("bbbbbbbbbbbbbbbb", "always", now);
    site["kind"] = json!("site");
    site["name"] = json!("scratch.mit.edu");
    host.write(
        "/var/lib/sterenn/family-link/inbox/d.json",
        &signed(&office, &site, OFFICE),
    );
    assert_eq!(apply(), 0);
    assert!(
        host.calls()
            .contains(&"sterenn-parental-helper allow lea site scratch.mit.edu".to_owned())
    );
}

#[test]
fn an_answer_is_signed_for_a_request_that_waits() {
    let host = host("keys-sign");
    link_office(&SigningKey::from_bytes(&[7; 32]));
    let id = office_list(&host);
    let sign = |id: &str, name: &str, answer: &str| {
        sign(&[
            OFFICE.into(),
            id.into(),
            "lea".into(),
            "time".into(),
            name.into(),
            answer.into(),
            "Marie".into(),
        ])
    };
    assert_eq!(sign("cccccccccccccccc", "30", "today"), 23);
    assert_eq!(sign(&id, "30", "always"), 2);
    assert_eq!(sign(&id, "60", "no"), 0);
    let sent: Vec<PathBuf> = std::fs::read_dir(host.path("/var/lib/sterenn/family-link/send"))
        .unwrap()
        .map(|file| file.unwrap().path())
        .collect();
    assert_eq!(sent.len(), 1);
    let file: Value = serde_json::from_str(&std::fs::read_to_string(&sent[0]).unwrap()).unwrap();
    // A refusal leaves after the window's Undo
    assert!(file["after"].as_u64().unwrap() >= unix_now() + 14);
    assert!(host.calls().iter().any(|call| call.contains("chown 0:972")));
    let given = parental_links::load_given();
    assert_eq!(given.len(), 1);
    assert_eq!(given[0].answer, "no");
    // Undo before it left: gone, and no longer noted
    assert_eq!(undo(&id), 0);
    assert_eq!(undo(&id), 1);
    assert!(parental_links::load_given().is_empty());
}
