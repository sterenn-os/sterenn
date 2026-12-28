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

/// Only what was refused lately can be asked for, once. A parent's answer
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

/// 500 sites allowed: one more for good is not given, and its request goes
/// on waiting. A site of the list, or only today, is
#[test]
fn a_full_list_takes_no_more_sites() {
    let host = family("asks-full-list");
    let rules = Rules {
        allowed_sites: (0..parental_sites::MAX_SITES)
            .map(|n| format!("s{n}.example"))
            .collect(),
        ..Rules::default()
    };
    crate::tests::set_rules(&host, "lea", &rules);
    for name in ["games.example", "s7.example"] {
        assert!(!note("lea", me(), site(name), UNIX));
        assert_eq!(ask(&args(&["lea", "site", name])), 0);
    }
    let given = |name: &str, word: &str| answer(&args(&["lea", "site", name, word]));
    assert_eq!(given("games.example", "always"), 24);
    assert_eq!(Requests::load("lea").waiting.len(), 2);
    assert!(!host.exists("/run/sterenn/parental-answered"));
    assert_eq!(given("s7.example", "always"), 0);
    assert_eq!(given("games.example", "today"), 0);
    assert!(Requests::load("lea").waiting.is_empty());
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

/// A child's requests are written one at a time, under a lock only root can
/// take. What the service refuses is noted all the same
#[test]
fn one_request_at_a_time() {
    use std::os::unix::fs::PermissionsExt;
    let host = family("asks-lock");
    let lock = locked("lea", Duration::ZERO).unwrap();
    let mode = std::fs::metadata(host.path("/run/sterenn/parental-requests-lea.lock"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
    let start = Instant::now();
    assert!(!note("lea", me(), site("games.example"), UNIX));
    assert!(start.elapsed() < OTHER_WITHIN / 2);
    assert!(askable("lea", &site("games.example"), UNIX));
    // A request waits for the one being written, but not for ever. Another
    // child's do not wait for it
    assert!(locked("lea", Duration::from_millis(50)).is_none());
    assert!(locked("tom", Duration::ZERO).is_some());
    drop(lock);
    assert_eq!(ask(&args(&["lea", "site", "games.example"])), 0);
}

fn time_rules(host: &sterenn_core::host::Host, user: &str) {
    let rules = Rules {
        limit_enabled: true,
        ..Rules::default()
    };
    crate::tests::set_rules(host, user, &rules);
}

/// More time is asked for with a limit or a bedtime. A parent's answer gives
/// the time chosen, written as sterenn-parental-extend writes it
#[test]
fn asks_for_more_time() {
    let host = family("asks-time");
    let rules = Rules {
        limit_enabled: false,
        bedtime_enabled: false,
        ..Rules::default()
    };
    crate::tests::set_rules(&host, "lea", &rules);
    assert_eq!(ask(&args(&["lea", "time", "30"])), 20);
    time_rules(&host, "lea");
    assert_eq!(ask(&args(&["lea", "time", "30"])), 0);
    assert_eq!(ask(&args(&["lea", "time", "31-early"])), 2);
    let waiting = Requests::load("lea").waiting;
    assert_eq!(waiting.len(), 1);
    assert_eq!(waiting[0].item.name, "30");
    // Never for good. Another amount than asked is given
    assert_eq!(answer(&args(&["lea", "time", "30", "always"])), 1);
    assert_eq!(answer(&args(&["lea", "time", "60-late", "today"])), 0);
    let extra = "/var/lib/sterenn/parental-controls/lea.extra";
    let grants = std::fs::read_to_string(host.path(extra)).unwrap();
    assert!(grants.contains(" 60 late "));
    assert_eq!(grants.lines().count(), 1);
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
    let grants = std::fs::read_to_string(host.path(extra)).unwrap();
    assert_eq!(grants.lines().count(), 1);
}

/// What was asked and given while the clock was ahead, or before it went
/// behind, is still there after another request and another answer
#[test]
fn what_is_dated_ahead_is_kept() {
    let host = family("asks-ahead");
    time_rules(&host, "lea");
    let now = Now::date().unwrap();
    let ahead = now.unix + 3 * 86_400;
    let extra = "/var/lib/sterenn/parental-controls/lea.extra";
    let old = now.unix - 3 * 86_400;
    let given = format!("{ahead} 30 late 2099-01-02");
    host.write(extra, &format!("{old} 60 2020-01-02\n{given}\n"));
    let mut requests = Requests::default();
    let (unix, day) = (u64::try_from(ahead).unwrap(), "2099-01-02");
    requests.ask(site("games.example"), unix, day).unwrap();
    requests
        .ask(Item::new("time", "15").unwrap(), unix, day)
        .unwrap();
    let requests_file = "/var/lib/sterenn/parental-controls/lea.requests";
    host.write(requests_file, &requests.to_json());
    // Time asked for another day: nothing waits for today's
    let waiting = parental_requests::all_waiting(UNIX, &now.date);
    let waiting: Vec<&str> = waiting.iter().map(|w| w.1.item.name.as_str()).collect();
    assert_eq!(waiting, ["games.example"]);
    assert_eq!(answer(&args(&["lea", "time", "45", "today", "here"])), 0);
    assert_eq!(Requests::load("lea"), requests);
    assert_eq!(answer(&args(&["lea", "time", "45", "today"])), 0);
    assert_eq!(Requests::load("lea").waiting, requests.waiting);
    let grants = std::fs::read_to_string(host.path(extra)).unwrap();
    assert_eq!(grants.lines().next(), Some(given.as_str()));
    assert_eq!(grants.lines().count(), 2);
}

/// A linked computer's answer applies to the request it names, once
#[test]
fn a_linked_computer_answers_by_the_request_s_id() {
    let host = family("asks-remote");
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
    let extra = "/var/lib/sterenn/parental-controls/lea.extra";
    let grants = std::fs::read_to_string(host.path(extra)).unwrap();
    assert!(grants.contains(" 30 bedtime "));
    // Sent again: it no longer waits
    assert_eq!(from("30", "today", &id), 23);
}
