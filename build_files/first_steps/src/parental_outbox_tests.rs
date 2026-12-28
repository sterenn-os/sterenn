// The list of this computer's children and their requests, for the linked
// computers: written once linked, with what the other computer may show.

use super::*;
use crate::tests::{family, set_rules};
use sterenn_core::parental_links::{List, Peer, peers_json};
use sterenn_core::parental_requests::Item;

const OUTBOX: &str = "/var/lib/sterenn/family-link/outbox.json";

fn link(host: &sterenn_core::host::Host) {
    host.write("/var/lib/sterenn/family-link/id", "fedcba9876543210\n");
    host.write(
        "/var/lib/sterenn/family-link/peers.json",
        &peers_json(&[Peer {
            id: "0123456789abcdef".into(),
            name: "Office".into(),
            link_key: "ab".repeat(32),
        }]),
    );
}

/// Once linked, the children and their requests are written for the other
/// computer. Never before, and no more once unlinked
#[test]
fn the_list_for_the_linked_computers() {
    let host = family("outbox");
    let rules = Rules {
        limit_enabled: true,
        ..Rules::default()
    };
    set_rules(&host, "lea", &rules);
    let mut requests = Requests::default();
    requests
        .ask(Item::new("time", "60").unwrap(), 100, "2026-12-19")
        .unwrap();
    host.write(
        "/var/lib/sterenn/parental-controls/lea.requests",
        &requests.to_json(),
    );
    write_now();
    assert!(!host.exists(OUTBOX));
    link(&host);
    host.write("/proc/sys/kernel/hostname", "leas-laptop\n");
    host.write("/var/lib/AccountsService/icons/lea", "rocket");
    host.write("/usr/share/pixmaps/faces/rocket.png", "rocket");
    host.write("/usr/share/pixmaps/faces/comet.png", "comet!");
    write_now();
    let list = List::from_json(&std::fs::read_to_string(host.path(OUTBOX)).unwrap()).unwrap();
    assert_eq!(list.name, "leas-laptop");
    let lea = list
        .children
        .iter()
        .find(|child| child.user == "lea")
        .unwrap();
    assert_eq!(lea.name, "Léa Martin");
    assert_eq!(lea.picture.as_deref(), Some("rocket.png"));
    assert!(lea.rules.limit_enabled);
    // Readable by the link service alone, not by the children
    assert!(host.calls().iter().any(|call| call.contains("outbox.json")));
    // Unlinked: gone at the next tick
    host.write("/var/lib/sterenn/family-link/peers.json", "{}");
    tick();
    assert!(!host.exists(OUTBOX));
}

/// A picture that is none of the system's faces does not cross
#[test]
fn only_a_face_of_the_system_crosses() {
    let host = family("outbox-face");
    host.write("/var/lib/AccountsService/icons/lea", "a photo");
    host.write("/usr/share/pixmaps/faces/rocket.png", "rocket");
    assert_eq!(face("lea"), None);
    assert_eq!(face("tom"), None);
}

/// The service, and the requests of two children, write the same list: one
/// at a time. The service does not wait, it comes back to it
#[test]
fn one_list_at_a_time() {
    let host = family("outbox-lock");
    set_rules(&host, "lea", &Rules::default());
    link(&host);
    let lock = host.path("/run/sterenn/parental-outbox.lock");
    let held = parental_alone::alone(&lock, Duration::ZERO).unwrap();
    tick();
    assert!(!host.exists(OUTBOX));
    let wait = Duration::from_millis(100);
    let holder = std::thread::spawn(move || {
        std::thread::sleep(wait);
        drop(held);
    });
    let start = Instant::now();
    write_now();
    assert!(start.elapsed() >= wait);
    assert!(host.exists(OUTBOX));
    holder.join().unwrap();
}
