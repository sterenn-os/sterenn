// What a child asks a parent for: items, ids, the requests waiting and the
// answers kept, the refusals that can be asked about.

use super::*;

const DAY: &str = "2026-12-08";
const NOON: u64 = 1_765_191_600;

fn site(name: &str) -> Item {
    Item::new("site", name).expect("a site")
}

#[test]
fn only_a_site_or_an_application_can_be_named() {
    // Its name is no argument of a program
    let asked = site("scratch.mit.edu");
    assert_eq!(asked.args(), ["site", "-"]);
    let host = crate::host::Host::new("requests-item");
    assert_eq!(Item::read("site", "-"), None);
    host.set_input(&asked.line());
    assert_eq!(Item::read("site", "-"), Some(asked.clone()));
    assert_eq!(Item::read("site", "scratch.mit.edu"), Some(asked));
    assert!(Item::new("app", "com.discordapp.Discord").is_some());
    // Only as the lists keep them: no address, path, word or space
    for (kind, name) in [
        ("site", "https://scratch.mit.edu/"),
        ("site", "www.scratch.mit.edu"),
        ("site", "Scratch.mit.edu"),
        ("site", "localhost"),
        ("site", "1.2.3.4"),
        ("app", "../../etc/passwd"),
        ("app", "com.example.App\nsite"),
        ("app", ""),
        ("game", "minecraft.net"),
    ] {
        assert_eq!(Item::new(kind, name), None, "{kind} {name}");
    }
}

#[test]
fn a_child_cannot_fill_a_parent_s_screen() {
    let mut requests = Requests::default();
    assert_eq!(requests.ask(site("scratch.mit.edu"), NOON, DAY), Ok(true));
    // The same twice: one request, the first time kept
    assert_eq!(
        requests.ask(site("scratch.mit.edu"), NOON + 60, DAY),
        Ok(false)
    );
    assert_eq!(requests.waiting.len(), 1);
    assert_eq!(requests.waiting[0].unix, NOON);
    for n in 1..MAX_WAITING {
        assert_eq!(
            requests.ask(site(&format!("site{n}.org")), NOON, DAY),
            Ok(true)
        );
    }
    assert_eq!(
        requests.ask(site("one-more.org"), NOON, DAY),
        Err(Refused::Full)
    );
    // Answered: room again
    requests.answer(site("site1.org"), Answer::Today, false, NOON + 10, DAY);
    assert_eq!(requests.ask(site("one-more.org"), NOON, DAY), Ok(true));
}

#[test]
fn what_a_parent_refused_cannot_be_asked_again_that_day() {
    let mut requests = Requests::default();
    requests.ask(site("discord.com"), NOON, DAY).expect("asked");
    requests.answer(site("discord.com"), Answer::No, false, NOON + 60, DAY);
    assert!(requests.waiting.is_empty());
    assert_eq!(
        requests.ask(site("discord.com"), NOON + 120, DAY),
        Err(Refused::NoToday)
    );
    // The next day, again
    assert_eq!(
        requests.ask(site("discord.com"), NOON + 86_400, "2026-12-09"),
        Ok(true)
    );
}

#[test]
fn undo_puts_the_request_back_as_it_was() {
    let mut requests = Requests::default();
    requests.ask(site("discord.com"), NOON, DAY).expect("asked");
    requests
        .ask(site("scratch.mit.edu"), NOON + 30, DAY)
        .expect("asked");
    requests.answer(site("discord.com"), Answer::No, false, NOON + 60, DAY);
    assert!(requests.take_back(&site("discord.com"), DAY));
    assert_eq!(requests.waiting.len(), 2);
    assert_eq!(requests.waiting[0].item, site("discord.com"));
    assert_eq!(requests.waiting[0].unix, NOON);
    assert!(requests.answered.is_empty());
    // Nothing more to take back
    assert!(!requests.take_back(&site("discord.com"), DAY));
}

#[test]
fn a_grant_for_today_ends_at_midnight() {
    let mut requests = Requests::default();
    requests
        .ask(site("scratch.mit.edu"), NOON, DAY)
        .expect("asked");
    requests.answer(site("scratch.mit.edu"), Answer::Today, true, NOON + 60, DAY);
    let app = Item::new("app", "com.discordapp.Discord").expect("an app");
    requests.answer(app, Answer::Today, false, NOON + 90, DAY);
    // Refused or allowed for good: nothing to add for the day
    requests.answer(site("roblox.com"), Answer::No, false, NOON, DAY);
    requests.answer(site("wikipedia.org"), Answer::Always, false, NOON, DAY);
    let mut rules = Rules::none();
    rules.only_allowed = true;
    let today = requests.with_grants(rules.clone(), DAY);
    assert_eq!(today.allowed_sites, ["scratch.mit.edu".to_owned()].into());
    assert_eq!(
        today.allowed_apps,
        ["com.discordapp.Discord".to_owned()].into()
    );
    // The next day: the rules as the parent left them
    assert_eq!(requests.with_grants(rules.clone(), "2026-12-09"), rules);
}

#[test]
fn requests_and_answers_are_kept_a_while() {
    let mut requests = Requests::default();
    requests
        .ask(site("old.org"), NOON - 8 * 86_400, DAY)
        .expect("asked");
    requests.ask(site("new.org"), NOON, DAY).expect("asked");
    requests
        .ask(site("ahead.org"), NOON + 3600, DAY)
        .expect("asked");
    requests.answer(
        site("a.org"),
        Answer::No,
        false,
        NOON - 3 * 86_400,
        "2026-12-05",
    );
    requests.answer(site("b.org"), Answer::Today, false, NOON - 3600, DAY);
    requests.trim(NOON, DAY);
    let names: Vec<&str> = requests
        .waiting
        .iter()
        .map(|a| a.item.name.as_str())
        .collect();
    assert_eq!(names, ["new.org", "ahead.org"]);
    assert_eq!(requests.answered.len(), 1);
    // Written and read back the same
    let read = Requests::from_json(&requests.to_json()).expect("read");
    assert_eq!(read, requests);
    // A damaged entry is left out, the others are kept
    let text = r#"{"waiting":[{"kind":"site","name":"a b","unix":1},{"kind":"site","name":"a.org","unix":2}]}"#;
    assert_eq!(Requests::from_json(text).expect("read").waiting.len(), 1);
    // A newer version's: what is known of it is read, a kind of request that
    // is not is left out
    let text = r#"{"waiting":[{"kind":"game","name":"a.org","unix":1},
        {"kind":"site","name":"a.org","unix":2,"why":"school"}],
        "answered":[{"kind":"site","name":"b.org","answer":"maybe","unix":3,"day":"2027-04-01"}],
        "plans":[]}"#;
    let read = Requests::from_json(text).expect("read");
    assert_eq!((read.waiting.len(), read.answered.len()), (1, 0));
    assert_eq!(read.waiting[0].item, site("a.org"));
}

#[test]
fn only_what_was_refused_lately_can_be_asked_for() {
    let mut blocked = Vec::new();
    note_blocked(&mut blocked, site("scratch.mit.edu"), NOON - 2 * 86_400);
    note_blocked(&mut blocked, site("roblox.com"), NOON - 60);
    note_blocked(&mut blocked, site("scratch.mit.edu"), NOON);
    assert_eq!(blocked.len(), 2);
    assert_eq!(blocked[0].item, site("scratch.mit.edu"));
    assert!(askable(&blocked, &site("scratch.mit.edu"), NOON + 60));
    assert!(askable(&blocked, &site("roblox.com"), NOON));
    assert!(!askable(&blocked, &site("roblox.com"), NOON + 86_400));
    assert!(!askable(&blocked, &site("youtube.com"), NOON));
    assert_eq!(blocked_from_json(&blocked_json(&blocked)), blocked);
    for n in 0..30 {
        note_blocked(&mut blocked, site(&format!("site{n}.org")), NOON + n);
    }
    assert_eq!(blocked.len(), BLOCKED_KEPT);
}

#[test]
fn how_long_each_thing_is_kept() {
    let mut requests = Requests::default();
    for (name, age) in [("week.org", WAITING_FOR), ("six.org", 6 * 86_400)] {
        requests.ask(site(name), NOON - age, DAY).expect("asked");
    }
    for (name, age) in [("two.org", ANSWERS_FOR), ("day.org", 86_400 + 43_200)] {
        requests.answer(site(name), Answer::No, false, NOON - age, "2026-12-07");
    }
    requests.trim(NOON, DAY);
    assert_eq!(requests.waiting.len(), 1);
    assert_eq!(requests.waiting[0].item, site("six.org"));
    assert_eq!(requests.answered.len(), 1);
    assert_eq!(requests.answered[0].item, site("day.org"));
    // Refused a day ago: no longer. An hour from now, just before the clock
    // was put right: still
    let mut blocked = Vec::new();
    note_blocked(&mut blocked, site("month.org"), NOON + 30 * 86_400);
    note_blocked(&mut blocked, site("day.org"), NOON - BLOCKED_FOR);
    note_blocked(&mut blocked, site("ahead.org"), NOON + 3600);
    note_blocked(&mut blocked, site("hours.org"), NOON - 7200);
    note_blocked(&mut blocked, site("now.org"), NOON);
    assert_eq!(
        blocked
            .iter()
            .map(|b| b.item.name.as_str())
            .collect::<Vec<_>>(),
        ["now.org", "hours.org", "ahead.org"]
    );
    assert!(askable(&blocked, &site("ahead.org"), NOON));
    assert!(askable(&blocked, &site("hours.org"), NOON));
    assert!(!askable(&blocked, &site("now.org"), NOON + BLOCKED_FOR));
}

#[test]
fn more_time_is_asked_once_and_ends_at_midnight() {
    for name in ["5", "30", "30-late", "240", "day"] {
        assert!(Item::new("time", name).is_some(), "{name}");
    }
    for name in [
        "0", "4", "241", "030", "30-early", "late", "-late", "day-late", "",
    ] {
        assert!(Item::new("time", name).is_none(), "{name}");
    }
    let time = |name: &str| Item::new("time", name).unwrap();
    assert_eq!(time("30-late").as_time(), Some(Time::Minutes(30, true)));
    assert_eq!(Time::Minutes(30, true).extend_args(), ["30", "late"]);
    assert_eq!(Time::Day.extend_args(), ["day"]);
    assert_eq!(Time::Minutes(30, false).grant(), "30 bedtime");
    assert_eq!(Time::Day.grant(), "0");
    let mut requests = Requests::default();
    assert_eq!(requests.ask(time("30"), NOON, DAY), Ok(true));
    let first = requests.waiting[0].id.clone();
    assert_eq!(requests.ask(time("30"), NOON + 5, DAY), Ok(false));
    // Another amount takes its place, under a new id
    assert_eq!(requests.ask(time("60"), NOON + 10, DAY), Ok(true));
    assert_eq!(requests.waiting.len(), 1);
    assert_eq!(requests.waiting[0].item, time("60"));
    assert_ne!(requests.waiting[0].id, first);
    // A full list still takes the new amount
    for n in 1..MAX_WAITING {
        requests
            .ask(site(&format!("site{n}.org")), NOON, DAY)
            .unwrap();
    }
    assert_eq!(requests.ask(time("15"), NOON + 20, DAY), Ok(true));
    assert_eq!(requests.waiting.len(), MAX_WAITING);
    // The parent gives another amount: the request is answered
    requests.answer(time("120"), Answer::Today, false, NOON + 30, DAY);
    assert!(
        requests
            .waiting
            .iter()
            .all(|asked| asked.item.kind != Kind::Time)
    );
    let answered = requests.answered.last().unwrap();
    assert_eq!(answered.item, time("120"));
    assert_eq!(answered.asked, Some(NOON + 20));
    // Time given is not an allowed site or application
    assert_eq!(requests.with_grants(Rules::none(), DAY), Rules::none());
    // Refused: no more time asked for today, whatever the amount
    requests.ask(time("15"), NOON + 40, DAY).unwrap();
    requests.answer(time("15"), Answer::No, false, NOON + 50, DAY);
    assert_eq!(
        requests.ask(time("5"), NOON + 60, DAY),
        Err(Refused::NoToday)
    );
    // Asked yesterday: gone at midnight, unlike a site
    let mut requests = Requests::default();
    requests.ask(time("30"), NOON, "2026-12-07").unwrap();
    requests.ask(site("a.org"), NOON, "2026-12-07").unwrap();
    requests.trim(NOON + 3600, DAY);
    assert_eq!(requests.waiting.len(), 1);
    assert_eq!(requests.waiting[0].item, site("a.org"));
}

/// The clock is behind until network time sets it: what was asked and
/// answered is kept meanwhile, each for its own day
#[test]
fn a_clock_behind_erases_nothing() {
    let time = |name: &str| Item::new("time", name).unwrap();
    let (before, day_before) = (NOON - 3 * 86_400, "2026-12-05");
    let mut requests = Requests::default();
    requests.ask(site("a.org"), NOON, DAY).unwrap();
    requests.ask(time("30"), NOON, DAY).unwrap();
    requests.answer(site("b.org"), Answer::Today, false, NOON, DAY);
    requests.answer(site("c.org"), Answer::No, false, NOON, DAY);
    let kept = requests.clone();
    requests.trim(before, day_before);
    assert_eq!(requests, kept);
    // Neither the time asked for another day nor an answer counts yet
    assert!(!requests.asks_for_time(day_before));
    assert_eq!(
        requests.with_grants(Rules::none(), day_before),
        Rules::none()
    );
    requests.answer(time("60"), Answer::Today, true, before, day_before);
    assert!(requests.asks_for_time(DAY));
    assert_eq!(requests.answered.last().unwrap().asked, None);
    // Back on time
    requests.trim(NOON + 60, DAY);
    assert_eq!(requests, kept);
    assert!(requests.asks_for_time(DAY));
    assert_eq!(
        requests.ask(site("c.org"), NOON + 60, DAY),
        Err(Refused::NoToday)
    );
    // The same amount asked on the day the clock reads is a new request
    let first = requests.waiting[1].id.clone();
    assert_eq!(requests.ask(time("30"), before, day_before), Ok(true));
    assert_eq!(requests.waiting.len(), 2);
    assert_ne!(requests.waiting[1].id, first);
    assert!(requests.asks_for_time(day_before));
}

#[test]
fn a_linked_computer_answers_one_request_by_its_id() {
    let mut requests = Requests::default();
    requests.ask(site("scratch.mit.edu"), NOON, DAY).unwrap();
    requests
        .ask(Item::new("time", "30").unwrap(), NOON, DAY)
        .unwrap();
    let ids: Vec<String> = requests.waiting.iter().map(|a| a.id.clone()).collect();
    assert!(ids.iter().all(|id| valid_id(id)));
    assert_ne!(ids[0], ids[1]);
    let who = || Who {
        by: "Marie".into(),
        from: "0123456789abcdef".into(),
    };
    // Another id, or another item under this id: nothing
    let unknown = "0000000000000000";
    assert!(!requests.answer_from(
        unknown,
        site("scratch.mit.edu"),
        Answer::Today,
        who(),
        NOON,
        DAY
    ));
    assert!(!requests.answer_from(&ids[0], site("roblox.com"), Answer::Today, who(), NOON, DAY));
    assert!(!requests.answer_from(
        &ids[1],
        site("scratch.mit.edu"),
        Answer::Today,
        who(),
        NOON,
        DAY
    ));
    // Time is never given for good, nor for another day than its own: the
    // request would wait again for the same answer
    let time = Item::new("time", "60").unwrap();
    for day in ["2026-01-01", "2099-01-01"] {
        assert!(!requests.answer_from(&ids[1], time.clone(), Answer::Today, who(), NOON, day));
    }
    assert!(requests.answered.is_empty());
    assert!(!requests.answer_from(&ids[1], time.clone(), Answer::Always, who(), NOON, DAY));
    assert!(requests.answer_from(&ids[1], time, Answer::Today, who(), NOON + 60, DAY));
    assert!(requests.answer_from(
        &ids[0],
        site("scratch.mit.edu"),
        Answer::No,
        who(),
        NOON + 60,
        DAY
    ));
    assert!(requests.waiting.is_empty());
    // Once: the same answer again finds nothing waiting
    assert!(!requests.answer_from(
        &ids[0],
        site("scratch.mit.edu"),
        Answer::Today,
        who(),
        NOON,
        DAY
    ));
    assert_eq!(requests.answered[1].who, Some(who()));
    assert_eq!(requests.answered[1].id.as_deref(), Some(ids[0].as_str()));
    // A refusal from there is not taken back here
    assert!(!requests.take_back(&site("scratch.mit.edu"), DAY));
    let read = Requests::from_json(&requests.to_json()).unwrap();
    assert_eq!(read, requests);
}

#[test]
fn requests_kept_before_ids_get_the_same_one_each_time() {
    let text = r#"{"waiting":[{"kind":"site","name":"a.org","unix":5},{"kind":"site","name":"b.org","unix":5}]}"#;
    let first = Requests::from_json(text).unwrap();
    let again = Requests::from_json(text).unwrap();
    assert_eq!(first.waiting[0].id, again.waiting[0].id);
    assert_ne!(first.waiting[0].id, first.waiting[1].id);
    assert!(valid_id(&first.waiting[0].id));
}

#[test]
fn every_child_s_requests() {
    let _host = crate::host::Host::new("parental-requests-all");
    assert!(all_waiting(NOON, DAY).is_empty());
    std::fs::create_dir_all(crate::parental_rules::state_dir()).unwrap();
    for (user, name, unix) in [
        ("lea", "b.org", NOON - 60),
        ("tom", "a.org", NOON - 120),
        ("lea", "c.org", NOON),
    ] {
        let mut requests = Requests::load(user);
        requests.ask(site(name), unix, DAY).expect("asked");
        std::fs::write(path(user), requests.to_json()).unwrap();
    }
    // Time asked for tomorrow (the clock was ahead) does not show today
    let mut requests = Requests::load("tom");
    let time = Item::new("time", "30").unwrap();
    requests.ask(time, NOON, "2026-12-09").expect("asked");
    std::fs::write(path("tom"), requests.to_json()).unwrap();
    std::fs::write(
        crate::parental_rules::state_dir().join("Bad.requests"),
        "{}",
    )
    .unwrap();
    let waiting: Vec<(String, String)> = all_waiting(NOON, DAY)
        .into_iter()
        .map(|(user, asked)| (user, asked.item.name))
        .collect();
    let line = |user: &str, name: &str| (user.to_owned(), name.to_owned());
    assert_eq!(
        waiting,
        [
            line("tom", "a.org"),
            line("lea", "b.org"),
            line("lea", "c.org")
        ]
    );
}

/// Each kind of name, as the root helper takes it (parental_names.txt,
/// which tests/helpers/parental.sh tries in the helper)
#[test]
fn names_are_those_of_the_helper() {
    let mut tried = 0;
    let lines = include_str!("parental_names.txt").lines();
    for line in lines.filter(|line| !line.starts_with('#')) {
        let (kind, rest) = line.split_once(' ').unwrap();
        let (wanted, name) = rest.split_once(' ').unwrap();
        let taken = match kind {
            "user" => crate::parental_rules::valid_user(name),
            "code" => crate::parental_code::valid(name),
            _ => Item::new(kind, name).is_some(),
        };
        assert_eq!(taken, wanted == "yes", "{line}");
        if kind == "site" {
            let list = json!({"sites": {"blocked": [name]}}).to_string();
            let read = Rules::from_json(&list).unwrap().blocked_sites;
            assert_eq!(read.contains(name), taken, "{line}");
        }
        tried += 1;
    }
    assert!(tried > 60);
}
