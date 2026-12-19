// A child asks a parent for what it was just refused: what it may ask for,
// how many, and the parents' answers.

use super::*;
use crate::tests::{family, me};
use sterenn_core::parental_requests::MAX_WAITING;

fn args(words: &[&str]) -> Vec<String> {
    words.iter().map(|word| (*word).to_owned()).collect()
}

const UNIX: u64 = 1_797_523_200;

fn site(name: &str) -> Item {
    Item::new("site", name).unwrap()
}

/// Only what was refused lately can be asked for, once; a parent's answer
/// is kept and wakes the service
#[test]
fn asks_for_what_was_refused() {
    let host = family("asks");
    let me = me();
    let games = args(&["lea", "site", "games.example"]);
    assert_eq!(ask(&games), 20);
    // Refused: noted for the child and the parents, the agent is not there
    assert!(!note("lea", me, site("games.example"), UNIX));
    let blocked = "/var/lib/sterenn/parental-controls/lea.blocked";
    assert!(host.exists(blocked));
    assert!(host.exists("/run/sterenn/parental-news/changed"));
    assert!(host.calls().contains(&format!("chown 0:10 {blocked}.tmp")));
    assert_eq!(ask(&games), 0);
    let requests = "/var/lib/sterenn/parental-controls/lea.requests";
    assert!(
        std::fs::read_to_string(host.path(requests))
            .unwrap()
            .contains("games.example")
    );
    // Asked again: kept once
    assert_eq!(ask(&games), 0);
    assert_eq!(Requests::load("lea").waiting.len(), 1);
    // Allowed today: the service is woken
    assert_eq!(answer(&args(&["lea", "site", "games.example", "today"])), 0);
    assert!(host.exists("/run/sterenn/parental-answered"));
    assert!(Requests::load("lea").waiting.is_empty());
    // Refused by a parent: the service is not woken for it, and the child
    // does not ask again today
    std::fs::remove_file(host.path("/run/sterenn/parental-answered")).unwrap();
    assert_eq!(ask(&games), 0);
    let no = args(&["lea", "site", "games.example", "no"]);
    assert_eq!(answer(&no), 0);
    assert!(!host.exists("/run/sterenn/parental-answered"));
    // "Undo" just after: the request waits again, once
    let undo = args(&["lea", "site", "games.example", "undo"]);
    assert_eq!(answer(&undo), 0);
    assert_eq!(Requests::load("lea").waiting.len(), 1);
    assert_eq!(answer(&undo), 1);
    assert_eq!(
        answer(&args(&["lea", "site", "games.example", "undo", "here"])),
        1
    );
    assert_eq!(answer(&no), 0);
    assert_eq!(ask(&games), 22);
}

/// On the child's screen, a parent allows only today, only what was
/// refused
#[test]
fn allowed_here_only_today_and_only_what_was_refused() {
    let host = family("asks-here");
    let here = |word: &str, name: &str| answer(&args(&["lea", "site", name, word, "here"]));
    assert_eq!(here("today", "games.example"), 1);
    assert!(!note("lea", me(), site("games.example"), UNIX));
    assert_eq!(here("always", "games.example"), 1);
    assert_eq!(here("today", "games.example"), 0);
    assert!(host.exists("/run/sterenn/parental-answered"));
    // Not an answer, or one word too many
    assert_eq!(answer(&args(&["lea", "site", "games.example", "maybe"])), 2);
    assert_eq!(
        answer(&args(&["lea", "site", "games.example", "today", "there"])),
        2
    );
}

/// Ten requests wait at most
#[test]
fn ten_requests_at_most() {
    let _host = family("asks-full");
    for n in 0..=MAX_WAITING {
        let name = format!("site{n}.example");
        assert!(!note("lea", me(), site(&name), UNIX));
        let asked = ask(&args(&["lea", "site", &name]));
        assert_eq!(asked, if n < MAX_WAITING { 0 } else { 21 }, "{name}");
    }
}

/// What cannot be a request
#[test]
fn refuses_what_is_not_a_request() {
    let host = family("asks-wrong");
    assert_eq!(ask(&args(&["lea"])), 2);
    assert_eq!(ask(&args(&["lea", "song", "x"])), 2);
    assert_eq!(ask(&args(&["../lea", "site", "a.example"])), 2);
    // No rules, no such account, no clock
    assert_eq!(ask(&args(&["max", "site", "a.example"])), 2);
    std::fs::remove_file(host.path("/bin/id")).unwrap();
    assert_eq!(ask(&args(&["lea", "site", "a.example"])), 2);
    host.program("id", &format!("echo {}", me()));
    host.program("date", "exit 1");
    assert_eq!(answer(&args(&["lea", "site", "a.example", "today"])), 2);
}

/// A request that cannot be written, or a refusal that cannot be noted
#[test]
fn says_when_it_cannot_write() {
    let host = family("asks-unwritable");
    let blocked = host.path("/var/lib/sterenn/parental-controls/lea.blocked.tmp");
    std::fs::create_dir_all(blocked.join("x")).unwrap();
    assert!(!note("lea", me(), site("games.example"), UNIX));
    std::fs::remove_dir_all(&blocked).unwrap();
    assert!(!note("lea", me(), site("games.example"), UNIX));
    let requests = host.path("/var/lib/sterenn/parental-controls/lea.requests.tmp");
    std::fs::create_dir_all(requests.join("x")).unwrap();
    assert_eq!(ask(&args(&["lea", "site", "games.example"])), 1);
}

/// The service's wait ends early once a parent allowed something
#[test]
fn an_answer_ends_the_wait() {
    let host = family("asks-wait");
    host.write("/run/sterenn/parental-answered", "");
    let start = Instant::now();
    wait_with(Duration::from_secs(30), None);
    assert!(start.elapsed() < Duration::from_secs(5));
    assert!(!host.exists("/run/sterenn/parental-answered"));
    let start = Instant::now();
    wait_with(Duration::from_millis(50), None);
    assert!(start.elapsed() >= Duration::from_millis(50));
    let start = Instant::now();
    wait(Duration::from_millis(50));
    assert!(start.elapsed() >= Duration::from_millis(50));
}

/// Requests are written one at a time, under a lock only root can take
#[test]
fn one_request_at_a_time() {
    use std::os::unix::fs::PermissionsExt;
    let host = family("asks-lock");
    let lock = locked().unwrap();
    let mode = std::fs::metadata(host.path(LOCK))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
    drop(lock);
}

fn time_rules(host: &sterenn_core::host::Host, user: &str) {
    let mut rules = Rules::default();
    rules.limit_enabled = true;
    crate::tests::set_rules(host, user, &rules);
}

/// More time is asked for with a limit or a bedtime; a parent's answer gives
/// the time chosen, written as sterenn-parental-extend writes it
#[test]
fn asks_for_more_time() {
    let host = family("asks-time");
    host.program("sterenn-parental-extend", "exit 0");
    let mut rules = Rules::default();
    rules.limit_enabled = false;
    rules.bedtime_enabled = false;
    crate::tests::set_rules(&host, "lea", &rules);
    assert_eq!(ask(&args(&["lea", "time", "30"])), 20);
    time_rules(&host, "lea");
    assert_eq!(ask(&args(&["lea", "time", "30"])), 0);
    assert_eq!(ask(&args(&["lea", "time", "31-early"])), 2);
    let waiting = Requests::load("lea").waiting;
    assert_eq!(waiting.len(), 1);
    assert_eq!(waiting[0].item.name, "30");
    // Never for good; another amount than asked is given
    assert_eq!(answer(&args(&["lea", "time", "30", "always"])), 1);
    assert_eq!(answer(&args(&["lea", "time", "60-late", "today"])), 0);
    assert!(
        host.calls()
            .contains(&"sterenn-parental-extend lea 60 late".to_owned())
    );
    assert!(Requests::load("lea").waiting.is_empty());
    assert!(host.exists("/run/sterenn/parental-answered"));
    // Given on the child's screen with nothing waiting: nothing to note
    let before = Requests::load("lea");
    assert_eq!(answer(&args(&["lea", "time", "15", "today", "here"])), 0);
    assert_eq!(Requests::load("lea"), before);
    // Waiting, then given on the child's screen: answered, not given twice
    assert_eq!(ask(&args(&["lea", "time", "15"])), 0);
    assert_eq!(answer(&args(&["lea", "time", "15", "today", "here"])), 0);
    assert!(Requests::load("lea").waiting.is_empty());
    let given = host
        .calls()
        .iter()
        .filter(|call| call.starts_with("sterenn-parental-extend"))
        .count();
    assert_eq!(given, 1);
}

/// A linked computer's answer applies to the request it names, once
#[test]
fn a_linked_computer_answers_by_the_request_s_id() {
    let host = family("asks-remote");
    host.program("sterenn-parental-extend", "exit 0");
    time_rules(&host, "lea");
    assert_eq!(ask(&args(&["lea", "time", "30"])), 0);
    let id = Requests::load("lea").waiting[0].id.clone();
    let from = |name: &str, word: &str, id: &str| {
        answer(&args(&[
            "lea",
            "time",
            name,
            word,
            "from",
            "0123456789abcdef",
            id,
            "Marie",
        ]))
    };
    assert_eq!(from("30", "today", "0000000000000000"), 23);
    assert_eq!(from("30", "today", "not-an-id"), 2);
    assert_eq!(from("30", "always", &id), 1);
    assert_eq!(from("30", "undo", &id), 1);
    assert_eq!(from("30", "today", &id), 0);
    let requests = Requests::load("lea");
    let who = requests.answered[0].who.clone().unwrap();
    assert_eq!(
        (who.by.as_str(), who.from.as_str()),
        ("Marie", "0123456789abcdef")
    );
    assert!(
        host.calls()
            .contains(&"sterenn-parental-extend lea 30 bedtime".to_owned())
    );
    // Sent again: it no longer waits
    assert_eq!(from("30", "today", &id), 23);
}

/// Once linked, the children and their requests are written for the
/// other computer at each request; never before
#[test]
fn the_list_for_the_linked_computers() {
    let host = family("asks-outbox");
    time_rules(&host, "lea");
    let outbox = "/var/lib/sterenn/family-link/outbox.json";
    assert_eq!(ask(&args(&["lea", "time", "30"])), 0);
    assert!(!host.exists(outbox));
    host.write("/var/lib/sterenn/family-link/id", "fedcba9876543210\n");
    host.write(
        "/var/lib/sterenn/family-link/peers.json",
        &sterenn_core::parental_links::peers_json(&[sterenn_core::parental_links::Peer {
            id: "0123456789abcdef".into(),
            name: "Office".into(),
            link_key: "ab".repeat(32),
        }]),
    );
    host.write("/proc/sys/kernel/hostname", "leas-laptop\n");
    host.write("/var/lib/AccountsService/icons/lea", "rocket");
    host.write("/usr/share/pixmaps/faces/rocket.png", "rocket");
    host.write("/usr/share/pixmaps/faces/comet.png", "comet!");
    assert_eq!(ask(&args(&["lea", "time", "60"])), 0);
    let text = std::fs::read_to_string(host.path(outbox)).unwrap();
    let list = sterenn_core::parental_links::List::from_json(&text).unwrap();
    assert_eq!(list.name, "leas-laptop");
    let lea = list
        .children
        .iter()
        .find(|child| child.user == "lea")
        .unwrap();
    assert_eq!(lea.picture.as_deref(), Some("rocket.png"));
    assert_eq!(lea.requests.waiting[0].item.name, "60");
    assert!(host.calls().iter().any(|call| call.contains("outbox.json")));
    // Unlinked: gone
    host.write("/var/lib/sterenn/family-link/peers.json", "{}");
    assert_eq!(ask(&args(&["lea", "time", "15"])), 0);
    assert!(!host.exists(outbox));
}
