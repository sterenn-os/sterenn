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
