// A child's own window, "More time" and "Ask a parent", in each state it goes
// through: what everything_fits (parental_tests.rs) lays out

use super::parental_ask::Delivery;
use super::parental_code_view::{Check, now_unix};
use super::parental_more_time::ChildTime;
use super::parental_requests::{Answer, Answered, Item, Who};
use super::*;

/// When the request was sent, and what it is now
const SENT: u64 = 1_797_523_100;
const NOW: &str = "2026-12-17 16 00 4 1797523200";
const NIGHT: &str = "2026-12-17 22 00 4 1797544800";

/// The time of a child allowed 1 h a day, with a bedtime
fn time(now: &str, used: u64, change: fn(&mut Rules)) -> ChildTime {
    let mut rules = Rules::none();
    rules.limit_enabled = true;
    rules.limits = [60; 7];
    rules.bedtime_enabled = true;
    rules.bedtime_start = 21 * 60;
    rules.bedtime_start_weekend = 21 * 60;
    rules.bedtime_end = 7 * 60;
    change(&mut rules);
    ChildTime::of(&sterenn_apps::parental_links::Child {
        user: "maximilian".to_owned(),
        name: "Maximilian".to_owned(),
        picture: None,
        rules,
        used: used * 60,
        extra: Vec::new(),
        now: Now::parse(now).expect("a time"),
        requests: parental_requests::Requests::default(),
    })
}

/// Before the end, at bedtime, with the apps for school, then with only a
/// warning
fn times() -> [(&'static str, ChildTime); 5] {
    let school = |rules: &mut Rules| rules.school_enabled = true;
    [
        (", 10 min left", time(NOW, 50, |_| ())),
        (", at bedtime", time(NIGHT, 50, |_| ())),
        (", then the apps for school", time(NOW, 50, school)),
        (", the apps for school", time(NOW, 61, school)),
        (", over", time(NOW, 95, |rules| rules.warn_only = true)),
    ]
}

fn computer(name: &str) -> parental_linked::Computer {
    parental_linked::Computer {
        id: "0".repeat(16),
        name: name.to_owned(),
        seen: None,
        delivered: None,
        refused: false,
        newer: false,
    }
}

/// "More time": what is chosen, then a parent's code or password
pub fn more_time(mut app: App, mut look: impl FnMut(&App, String)) {
    let mut draw = |app: &App, state: &str| look(app, format!("More time{state}"));
    draw(&app, "");
    for (state, time) in times() {
        app.child = Some(time);
        draw(&app, state);
    }
    app.child = Some(time(NOW, 50, |_| ()));
    app.no_limit = true;
    draw(&app, ", no limit");
    app.no_limit = false;
    app.keep_bedtime = false;
    draw(&app, ", past the bedtime");
    app.linked.computers = vec![computer("Paul’s laptop"), computer("Living room")];
    draw(&app, ", two linked computers");
    app.linked.computers.truncate(1);
    draw(&app, ", a linked computer");
    a_parent(&mut app, draw);
}

/// The steps where a parent types the code or their password
fn a_parent(app: &mut App, mut draw: impl FnMut(&App, &str)) {
    let checked = |app: &mut App, answer: Check| {
        let _ = app.update(Message::Code(CodeMessage::Checked(answer)));
    };
    let wait = || Check::Wait(now_unix() + 3600);
    // (the same time at each run, as the language shown writes it)
    let clock = parental_rules::clock(16 * 60 + 5);
    app.code.exists = true;
    app.accounts.push(account(("Marie", true)));
    app.code.step = true;
    draw(app, ", the code");
    app.code.typed = "123456".to_owned();
    draw(app, ", the code typed");
    // Sent, it is no longer in the field
    app.code.typed.clear();
    app.busy = true;
    draw(app, ", the code checked");
    checked(app, Check::Wrong(4));
    draw(app, ", a wrong code");
    checked(app, wait());
    app.code.code_wait.clock.clone_from(&clock);
    draw(app, ", too many codes");
    app.code.password = Some((None, "password".to_owned()));
    draw(app, ", a password");
    app.accounts.push(account(("Alexandre", true)));
    draw(app, ", two parents");
    app.code.password = Some((None, String::new()));
    checked(app, Check::Wrong(4));
    draw(app, ", a wrong password");
    checked(app, wait());
    app.code.password_wait.clock = clock;
    draw(app, ", too many passwords");
    checked(app, Check::Failed(failure::local("pkexec: not found")));
    draw(app, ", a failure");
}

/// "Ask a parent" for a site, an app and more time. `child`: that window,
/// with the child's account
pub fn requests(child: impl Fn(Item) -> App, mut look: impl FnMut(&App, String)) {
    for (kind, name) in [
        ("site", "example.com"),
        ("app", "org.example.App"),
        ("time", "30"),
    ] {
        let item = Item::new(kind, name).expect("a request");
        let mut app = child(item.clone());
        app.now = Now::parse(NOW);
        let mut draw = |app: &App, state: &str| look(app, format!("Ask a parent ({kind}){state}"));
        draw(&app, "");
        if kind == "time" {
            for (state, time) in times() {
                app.child = Some(time);
                draw(&app, state);
            }
        }
        for (state, sent) in [
            (", not sent", Delivery::Failed),
            (", too many", Delivery::Full),
            (", no today", Delivery::NoToday),
            (", sent", Delivery::Sent(SENT)),
        ] {
            app.sent = sent;
            draw(&app, state);
        }
        // To another computer: away, then there
        app.linked.computers = vec![computer("Paul’s laptop")];
        app.code.exists = true;
        draw(&app, ", the other computer away");
        app.linked.computers[0].delivered = Some(SENT + 5);
        draw(&app, ", on the other computer");
        for (state, answer) in [
            (", given", Answer::Today),
            (", always", Answer::Always),
            (", refused", Answer::No),
        ] {
            app.accounts[0].requests.answered = vec![Answered {
                item: item.clone(),
                answer,
                unix: SENT + 10,
                day: "2026-12-17".to_owned(),
                here: false,
                asked: Some(SENT),
                id: Some("1".to_owned()),
                who: Some(Who {
                    by: "Marie".to_owned(),
                    from: "0".repeat(16),
                }),
            }];
            draw(&app, state);
        }
        a_parent(&mut app, draw);
    }
}
