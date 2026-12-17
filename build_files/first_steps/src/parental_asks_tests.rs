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
