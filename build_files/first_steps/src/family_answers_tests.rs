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

/// The real clock, at noon (the answers of a test are signed now)
const DATE: &str = r#"echo "2026-12-19 12 00 6 $(/bin/date +%s)""#;

#[test]
fn only_a_linked_computer_s_signed_answer_is_applied() {
    let _host = host("keys-check");
    let office = SigningKey::from_bytes(&[7; 32]);
    let stranger = SigningKey::from_bytes(&[8; 32]);
    // (the day began ten hours ago)
    let now = 1_797_704_760;
    let clock = Clock {
        now,
        midnight: now - 10 * 3600,
    };
    let id = "aaaaaaaaaaaaaaaa";
    // Not linked yet
    assert_eq!(
        check(&signed(&office, &body(id, "today", now), OFFICE), ME, clock).err(),
        Some("from a computer not linked")
    );
    link_office(&office);
    let checked = check(&signed(&office, &body(id, "today", now), OFFICE), ME, clock).unwrap();
    assert_eq!((checked.id.as_str(), checked.by.as_str()), (id, "Marie"));
    // Another key, another computer, a changed word, too old
    assert_eq!(
        check(
            &signed(&stranger, &body(id, "today", now), OFFICE),
            ME,
            clock
        )
        .err(),
        Some("a wrong signature")
    );
    assert_eq!(
        check(
            &signed(&office, &body(id, "today", now), OFFICE),
            "1111222233334444",
            clock
        )
        .err(),
        Some("for another computer")
    );
    assert_eq!(
        check(
            &signed(&office, &body(id, "today", now), "5555666677778888"),
            ME,
            clock
        )
        .err(),
        Some("from another computer than the one that sent it")
    );
    let text = signed(&office, &body(id, "today", now), OFFICE).replace("today", "no");
    assert_eq!(check(&text, ME, clock).err(), Some("a wrong signature"));
    assert_eq!(
        check(
            &signed(&office, &body(id, "today", now - 8 * 86_400), OFFICE),
            ME,
            clock
        )
        .err(),
        Some("too old, or ahead of this clock")
    );
    // "Today" is the day the parent said it: an answer that comes later is
    // not given on another one, while a refusal or "always" still counts
    let late = now - 11 * 3600;
    let mut site = body(id, "today", late);
    site["kind"] = json!("site");
    site["name"] = json!("scratch.mit.edu");
    assert_eq!(
        check(&signed(&office, &site, OFFICE), ME, clock).err(),
        Some("for today, given on an earlier day")
    );
    for answer in ["always", "no"] {
        site["answer"] = json!(answer);
        assert!(check(&signed(&office, &site, OFFICE), ME, clock).is_ok());
    }
    // A clock a little ahead of this one
    assert!(
        check(
            &signed(&office, &body(id, "today", now + 90), OFFICE),
            ME,
            clock
        )
        .is_ok()
    );
    // A week old at most, a day ahead at most
    for (unix, taken) in [
        (now - 604_800, true),
        (now - 604_801, false),
        (now + 86_400, true),
        (now + 86_401, false),
    ] {
        let answer = signed(&office, &body(id, "no", unix), OFFICE);
        assert_eq!(check(&answer, ME, clock).is_ok(), taken, "{unix}");
    }
    let midnight = signed(&office, &body(id, "today", clock.midnight), OFFICE);
    assert!(check(&midnight, ME, clock).is_ok());
    // Time is never given for good
    assert_eq!(
        check(
            &signed(&office, &body(id, "always", now), OFFICE),
            ME,
            clock
        )
        .err(),
        Some("not an answer")
    );
    assert_eq!(check("{}", ME, clock).err(), Some("no body"));
}

#[test]
fn applying_runs_the_service_once_per_answer() {
    let host = host("keys-apply");
    let office = SigningKey::from_bytes(&[7; 32]);
    link_office(&office);
    // The service applies a request once, then says it no longer waits
    host.program(
        "sterenn-parental-daemon",
        r#"cat >> "$ROOT/names"; [ -e "$ROOT/applied" ] && exit 23; touch "$ROOT/applied"; exit 0"#,
    );
    host.program("sterenn-parental-helper", "cat >> \"$ROOT/names\"");
    host.program("date", DATE);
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
            "sterenn-parental-daemon answer lea time - today from 0123456789abcdef aaaaaaaaaaaaaaaa Marie",
            "sterenn-parental-daemon answer lea time - today from 0123456789abcdef aaaaaaaaaaaaaaaa Marie",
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
            .contains(&"sterenn-parental-helper allow lea site -".to_owned())
    );
    assert_eq!(
        std::fs::read_to_string(host.path("names")).unwrap(),
        "30\n30\nscratch.mit.edu\nscratch.mit.edu\n"
    );
}

/// The service has no room for one more site: asked once, and the rules
/// stay as they are
#[test]
fn a_full_list_is_not_added_to() {
    let host = host("keys-full");
    let office = SigningKey::from_bytes(&[7; 32]);
    link_office(&office);
    host.program("sterenn-parental-daemon", "exit 24");
    host.program("sterenn-parental-helper", "");
    host.program("date", DATE);
    let mut site = body("aaaaaaaaaaaaaaaa", "always", unix_now());
    site["kind"] = json!("site");
    site["name"] = json!("scratch.mit.edu");
    host.write(
        "/var/lib/sterenn/family-link/inbox/a.json",
        &signed(&office, &site, OFFICE),
    );
    assert_eq!(apply(), 0);
    let calls = host.calls();
    let run = |program: &str| {
        calls
            .iter()
            .filter(|call| call.starts_with(program))
            .count()
    };
    assert_eq!(run("sterenn-parental-daemon"), 1);
    assert_eq!(run("sterenn-parental-helper"), 0);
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
    // Two answers given before: the window keeps them for two days
    let given = |id: &str, ago: u64| Given {
        id: id.into(),
        peer: OFFICE.into(),
        user: "lea".into(),
        answer: "no".into(),
        by: "Marie".into(),
        unix: unix_now() - ago,
    };
    write_given(&[
        given("dddddddddddddddd", 172_860),
        given("eeeeeeeeeeeeeeee", 172_740),
    ])
    .unwrap();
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
    let after = file["after"].as_u64().unwrap();
    assert!((unix_now() + 5..=unix_now() + 15).contains(&after));
    assert!(host.calls().iter().any(|call| call.contains("chown 0:972")));
    let given = parental_links::load_given();
    let ids: Vec<&str> = given.iter().map(|given| given.id.as_str()).collect();
    assert_eq!(ids, ["eeeeeeeeeeeeeeee", id.as_str()]);
    assert_eq!(given[1].answer, "no");
    // Undo before it left: gone, and no longer noted
    assert_eq!(undo(&id), 0);
    assert_eq!(undo(&id), 1);
    assert_eq!(parental_links::load_given().len(), 1);
}

/// Whatever the link service leaves in its folders, root neither follows a
/// link nor waits for a pipe, and the inbox empties
#[test]
fn only_plain_files_are_read_from_the_link_service() {
    let host = host("keys-plain");
    let office = SigningKey::from_bytes(&[7; 32]);
    link_office(&office);
    host.program("date", DATE);
    host.program("sterenn-parental-daemon", "exit 0");
    let answer = signed(
        &office,
        &body("aaaaaaaaaaaaaaaa", "today", unix_now()),
        OFFICE,
    );
    let elsewhere = host.write("/root/answer.json", &answer);
    let inbox = "/var/lib/sterenn/family-link/inbox";
    host.write(&format!("{inbox}/folder.json/x"), "");
    host.write(&format!("{inbox}/large.json"), &" ".repeat(20_000));
    let hidden = host.write(&format!("{inbox}/.1.json.tmp"), &answer);
    std::os::unix::fs::symlink(&elsewhere, host.path(&format!("{inbox}/link.json"))).unwrap();
    let pipe = host.path(&format!("{inbox}/pipe.json"));
    assert!(
        std::process::Command::new("mkfifo")
            .arg(&pipe)
            .status()
            .unwrap()
            .success()
    );
    assert_eq!(apply(), 0);
    assert!(!host.calls().iter().any(|call| call.contains("answer")));
    // Only the file still being written stays, and what the link led to
    let left: Vec<PathBuf> = std::fs::read_dir(host.path(inbox))
        .unwrap()
        .map(|file| file.unwrap().path())
        .collect();
    assert_eq!(left, [hidden]);
    assert!(elsewhere.exists());
    // Nor the list a linked computer sent
    let id = office_list(&host);
    let words = Words::new("lea", "time", "30", "today").unwrap();
    assert!(waits(OFFICE, &id, &words));
    let list = host.path(&format!(
        "/var/lib/sterenn/family-link/remote/{OFFICE}.json"
    ));
    let moved = host.path("/root/list.json");
    std::fs::rename(&list, &moved).unwrap();
    std::os::unix::fs::symlink(&moved, &list).unwrap();
    assert!(!waits(OFFICE, &id, &words));
}

#[test]
fn an_answer_the_service_cannot_write_is_given_again() {
    let host = host("keys-again");
    let office = SigningKey::from_bytes(&[7; 32]);
    link_office(&office);
    host.program("date", DATE);
    host.program(
        "sterenn-parental-daemon",
        r#"echo x >> "$ROOT/tries"; [ "$(wc -l < "$ROOT/tries")" -ge "$(cat "$ROOT/works")" ]"#,
    );
    let answer = signed(
        &office,
        &body("aaaaaaaaaaaaaaaa", "today", unix_now()),
        OFFICE,
    );
    let tries = |works: &str| {
        let _ = std::fs::remove_file(host.path("tries"));
        host.write("/works", works);
        host.write("/var/lib/sterenn/family-link/inbox/a.json", &answer);
        assert_eq!(apply(), 0);
        assert!(!host.exists("/var/lib/sterenn/family-link/inbox/a.json"));
        std::fs::read_to_string(host.path("tries"))
            .unwrap()
            .lines()
            .count()
    };
    assert_eq!(tries("1"), 1);
    assert_eq!(tries("2"), 2);
    assert_eq!(tries("9"), 3);
}
