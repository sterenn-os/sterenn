// The keys of the linked computers: unlinking. What the tests of the
// answers and of linking share.

use super::*;
use sterenn_core::host::Host;
use sterenn_core::parental_links::{Child, List};
use sterenn_core::parental_requests::{Item, Requests};
use sterenn_core::parental_rules::{Now, Rules};

pub(crate) const ME: &str = "fedcba9876543210";
pub(crate) const OFFICE: &str = "0123456789abcdef";

pub(crate) fn host(name: &str) -> Host {
    let host = Host::new(name);
    host.program(
        "getent",
        r#"case "$2" in wheel) echo "wheel:x:10:marie";; sterenn-link) echo "sterenn-link:x:972:";; *) exit 2;; esac"#,
    );
    host.write("/var/lib/sterenn/family-link/id", &format!("{ME}\n"));
    host
}

/// Office linked, with this answer key
pub(crate) fn link_office(key: &SigningKey) {
    save_link(&Link {
        id: OFFICE.into(),
        name: "Office".into(),
        link_key: "ab".repeat(32),
        answer_key: hex(key.verifying_key().as_bytes()),
        linked: 1,
    })
    .unwrap();
}

/// The list Office sent, with Léa's request for time waiting
pub(crate) fn office_list(host: &Host) -> String {
    let mut requests = Requests::default();
    requests
        .ask(Item::new("time", "30").unwrap(), 100, "2026-12-19")
        .unwrap();
    let id = requests.waiting[0].id.clone();
    let list = List {
        id: OFFICE.into(),
        name: "Office".into(),
        children: vec![Child {
            user: "lea".into(),
            name: "Léa".into(),
            picture: None,
            rules: Rules::none(),
            used: 0,
            extra: Vec::new(),
            now: Now {
                date: "2026-12-19".into(),
                minute: 0,
                weekday: 6,
                unix: 100,
            },
            requests,
        }],
    };
    host.write(
        &format!("/var/lib/sterenn/family-link/remote/{OFFICE}.json"),
        &list.to_json(),
    );
    id
}

#[test]
fn unlinking_forgets_at_once() {
    let host = host("keys-unlink");
    link_office(&SigningKey::from_bytes(&[7; 32]));
    office_list(&host);
    host.write(
        &format!("/var/lib/sterenn/family-link/send/{OFFICE}-1.json"),
        "{}",
    );
    assert_eq!(parental_links::load_peers().len(), 1);
    assert_eq!(unlink(OFFICE), 0);
    assert!(parental_links::load_peers().is_empty());
    assert!(load_link(OFFICE).is_none());
    assert!(!host.exists(&format!(
        "/var/lib/sterenn/family-link/remote/{OFFICE}.json"
    )));
    assert!(!host.exists(&format!(
        "/var/lib/sterenn/family-link/send/{OFFICE}-1.json"
    )));
    assert_eq!(unlink("../x"), 2);
}

#[test]
fn the_other_computer_is_told_once_forgotten() {
    use std::io::{BufRead, BufReader};
    let host = host("keys-told");
    link_office(&SigningKey::from_bytes(&[7; 32]));
    let socket = host.path("/run/sterenn-family-link/control");
    std::fs::create_dir_all(socket.parent().unwrap()).unwrap();
    let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
    let kept = link_path(OFFICE);
    let service = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut line = String::new();
        BufReader::new(stream.try_clone().unwrap())
            .read_line(&mut line)
            .unwrap();
        // (forgotten first: the answer is not waited for to do it)
        assert!(!kept.exists());
        writeln!(stream, "{}", json!({"op": "away"})).unwrap();
        serde_json::from_str::<Value>(&line).unwrap()
    });
    assert_eq!(unlink(OFFICE), 0);
    let asked = service.join().unwrap();
    assert_eq!(
        (&asked["op"], &asked["id"]),
        (&json!("bye"), &json!(OFFICE))
    );
    assert_eq!(asked["link_key"], "ab".repeat(32));
}

#[test]
fn a_key_that_stays_is_said() {
    let host = host("keys-stays");
    // (a folder in the place of the computer's keys: it cannot be removed
    // as a file)
    host.write(
        &format!("/var/lib/sterenn/family-link/links/{OFFICE}.json/x"),
        "",
    );
    assert_eq!(unlink(OFFICE), 1);
}

#[test]
fn a_shared_file_is_read_up_to_its_limit() {
    let host = host("keys-shared");
    let file = host.write("/shared", "12345");
    assert_eq!(read_shared(&file, 5).as_deref(), Some("12345"));
    assert_eq!(read_shared(&file, 4), None);
    assert_eq!(read_shared(&host.path("/none"), 5), None);
}

#[test]
fn an_id_is_random_and_made_once() {
    let first = random::<8>();
    assert!((0..3).all(|_| random::<8>() != first));
    let _host = Host::new("keys-id");
    let id = this_id().unwrap();
    assert_eq!(id.len(), 16, "{id}");
    assert!(unhex(&id).is_some(), "{id}");
    assert_eq!(this_id().unwrap(), id);
    assert_eq!(parental_links::this_id(), Some(id));
    // (nothing of that computer here)
    assert!(forget(OFFICE).is_ok());
}

/// A command with a word too many or too few changes nothing
#[test]
fn only_whole_commands_run() {
    let host = host("keys-commands");
    host.program("date", r#"echo "2026-12-19 12 00 6 $(/bin/date +%s)""#);
    link_office(&SigningKey::from_bytes(&[7; 32]));
    let run = |line: &str| {
        let words: Vec<String> = line.split_whitespace().map(str::to_owned).collect();
        command(&words)
    };
    let request = "cccccccccccccccc";
    for line in [
        "",
        "link now",
        "unlink",
        &format!("unlink {OFFICE} now"),
        &format!("answer {OFFICE} {request} lea time 30 today"),
        "undo",
        &format!("undo {request} now"),
        "apply now",
    ] {
        assert_eq!(run(line), 2, "{line}");
    }
    assert_eq!(links().len(), 1);
    let answer = format!("answer {OFFICE} {request} lea time 30 today Marie");
    assert_eq!(run(&answer), 23);
    assert_eq!(run(&format!("undo {request}")), 1);
    assert_eq!(run("apply"), 0);
    assert_eq!(run(&format!("unlink {OFFICE}")), 0);
    assert!(links().is_empty());
}

#[test]
fn a_damaged_answer_key_is_kept_beside() {
    let host = Host::new("keys-answer");
    let key = answer_key().unwrap();
    assert_eq!(answer_key().unwrap(), key);
    let path = parental_links::path("answer.key");
    std::fs::write(&path, "12ab").unwrap();
    let new = answer_key().unwrap();
    assert!(new != key && answer_key().unwrap() == new);
    let aside = path.with_file_name("answer.key.unreadable");
    assert_eq!(std::fs::read_to_string(aside).unwrap(), "12ab");
    drop(host);
}
