//! For the tests of each window, once a week (people_check.rs): two more
//! people go through its screens. One has it in a narrow place, half of a
//! screen. One does something else while a program or the network has not
//! answered yet.

use super::{AT_ONCE, STAYS, goes, place, presses, visits, ways_out};
use crate::press_check::signature;
use crate::use_check::{self, Person};
use cosmic::Application;
use cosmic::iced::Size;
use std::collections::HashSet;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use sterenn_apps::{host::Host, i18n};

/// Half of a screen of 1920 × 1080 at 150 %, under the panel
const NARROW: Size = Size::new(640.0, 600.0);

/// Control Center: all its screens would take the one who does not wait hours.
/// Those near the first one are enough, and the log says how many ways are left
const IN_PART: &str = "io.github.sterenn_os.Tools";

/// How long the answers can take, on a busy computer
const SETTLES: Duration = Duration::from_secs(20);

/// A window that opens another app closes within this time, while that app
/// runs
const CLOSES_ALONE: Duration = Duration::from_secs(3);

/// Every page still shows all it has in a narrow window, by scrolling
pub fn in_a_narrow_place<A: Application>(open: &impl Fn() -> Person<A>) -> Vec<String>
where
    A::Message: Send + 'static,
{
    let narrow = || {
        let mut person = open();
        person.resizes(NARROW);
        person
    };
    let mut wrong = Vec::new();
    let left = visits("narrow", &narrow, STAYS, false, |way, person, _| {
        let app = &person.window.app;
        for line in crate::fits_check::unfit_narrow(app, person.size) {
            wrong.push(format!("{} > {line}", way.join(" > ")));
        }
    });
    wrong.extend(left);
    wrong
}

/// Whether a press changes what the window shows, or starts something. A
/// greyed button of a dialog says by the pointer alone that it is
fn does_something<A: Application>(host: &Host, person: &mut Person<A>, name: &str) -> bool
where
    A::Message: Send + 'static,
{
    let now = |person: &mut Person<A>| (signature(&person.screen()), host.calls().len());
    let before = now(person);
    let pressed = catch_unwind(AssertUnwindSafe(|| person.presses_named(name)));
    if matches!(pressed, Ok(false)) {
        return true;
    }
    if (0..5).any(|_| {
        person.waits::<()>();
        person.left() || now(person) != before
    }) {
        return true;
    }
    // A switch says the same words, and so does a number: it, or the field
    // beside it, is not drawn the same once pressed again (the pointer was
    // over it already), when nothing moves there
    let drawn = |person: &mut Person<A>| person.drawn(|it| it.field || it.words == name);
    let mut still = drawn(person);
    let moves = (0..use_check::LATE).all(|_| {
        person.waits::<()>();
        let before = std::mem::replace(&mut still, drawn(person));
        before != still
    });
    if moves {
        return false;
    }
    presses(person, name);
    person.left() || drawn(person) != still
}

/// Until nothing is under way and nothing starts any more. What lasts, such
/// as the time a toast shows, is not waited for
fn settles<A: Application>(host: &Host, person: &mut Person<A>)
where
    A::Message: Send + 'static,
{
    let (mut calls, mut quiet) = (host.calls().len(), 0);
    let start = Instant::now();
    while start.elapsed() < SETTLES {
        person.waits::<()>();
        let now = host.calls().len();
        quiet = if now == calls { quiet + 1 } else { 0 };
        calls = now;
        let enough = if person.under_way() == 0 { 10 } else { 200 };
        if person.left() || quiet >= enough {
            return;
        }
    }
}

/// The name of a control without what says that it is chosen already, in any
/// language (the language screen speaks the one picked). None: it is not
fn chosen(words: &str) -> Option<&str> {
    let codes = i18n::LANGUAGES.iter().map(|language| language.code);
    ["en"].into_iter().chain(codes).find_map(|code| {
        let says = i18n::tr_in(code, "{}, current choice");
        words.strip_suffix(says.strip_prefix("{}")?)
    })
}

/// What goes wrong twice: a busy computer can be late once
fn twice(check: impl Fn() -> Option<String>) -> Option<String> {
    check().and_then(|_| check())
}

/// Makes every program wait as long as the file `held` is there, but those
/// that answer at once on any computer
fn holds(host: &Host) -> PathBuf {
    let held = host.path("held");
    for file in std::fs::read_dir(host.path("bin")).expect("the programs") {
        let file = file.expect("a program").path();
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        if AT_ONCE.contains(&name.as_ref()) {
            continue;
        }
        let script = std::fs::read_to_string(&file).expect("a program");
        let noted = "\"$ROOT/calls\"\n";
        let waits = "while [ -e \"$ROOT/held\" ]; do sleep 0.01; done\n";
        let slow = script.replacen(noted, &format!("{noted}{waits}"), 1);
        assert_ne!(slow, script, "{name} does not wait");
        std::fs::write(&file, slow).expect("a program");
    }
    held
}

/// While a program or the network has not answered:
///
/// - what can be pressed on the page does something, or is greyed: what it
///   does when nothing waits, or something of its own (Pause, Stop),
/// - the window closes at once,
/// - once the answer comes, the person is still where they went.
///
/// But for a window that closes before any answer, a moment after it opened
/// another app (failure::started): nothing is left to do in it.
pub fn who_does_not_wait<A: Application>(host: &Host, open: &impl Fn() -> Person<A>) -> Vec<String>
where
    A::Message: Send + 'static,
{
    let held = holds(host);
    let let_go = || {
        if std::fs::remove_file(&held).is_err() {
            return;
        }
        // (what a window closed since had asked for goes on without it, and
        // would write in the account of the next one)
        let (mut calls, mut quiet) = (host.calls().len(), 0);
        while quiet < 10 {
            std::thread::sleep(Duration::from_millis(10));
            let now = host.calls().len();
            quiet = if now == calls { quiet + 1 } else { 0 };
            calls = now;
        }
    };
    let (mut waits, mut tried) = (0, 0);
    let mut wrong = Vec::new();
    let mut known = HashSet::new();
    let in_part = A::APP_ID == IN_PART;
    let stays = if in_part { STAYS / 2 } else { STAYS };
    let left = visits("waits", open, stays, false, |way, _, offers| {
        for control in offers.iter().filter(|control| !control.field) {
            let name = &control.words;
            // The page as it is while `name` waits
            let waiting = || {
                let_go();
                let mut person = goes(open, way)?;
                std::fs::write(&held, "").expect("the file");
                let pressed = catch_unwind(AssertUnwindSafe(|| person.presses_named(name)));
                (matches!(pressed, Ok(true)) && !person.left()).then_some(person)
            };
            let before = host.calls().len();
            let Some(mut first) = waiting() else {
                continue;
            };
            let now = first.screen();
            // The same page can wait for something else (the last one asked,
            // as what the page before did may still come)
            let asked = host.calls().split_off(before).pop();
            if asked.is_none() || !known.insert((asked, signature(&now))) {
                continue;
            }
            waits += 1;
            let mut tells = |what: String| {
                wrong.push(format!("{} > {name}, {what}", way.join(" > ")));
            };
            first.closes();
            if !first.left() {
                tells("the window does not close".to_owned());
            }
            // The page once all is there. None: the window closed, or no longer
            // has this button
            let answered = || {
                let_go();
                let mut to = way.to_vec();
                to.push(name.clone());
                let mut person = goes(open, &to)?;
                settles(host, &mut person);
                (!person.left()).then_some(person)
            };
            let closes_alone = || {
                let Some(mut person) = waiting() else {
                    return true;
                };
                let start = Instant::now();
                while !person.left() && start.elapsed() < CLOSES_ALONE {
                    person.waits::<()>();
                }
                person.left()
            };
            // (what is chosen already may do nothing, and the window's own
            // buttons, without a name at its top, are the toolkit's)
            let others = now.1.iter().filter(|it| {
                let own = it.around && it.words.starts_with("? ");
                !it.field && !it.disabled && !own && chosen(&it.words).is_none()
            });
            // Of the menu, which every page has, one page each time, in turn:
            // all of them would take most of an hour
            let (menu, page): (Vec<_>, Vec<_>) = others.partition(|it| it.around);
            let in_turn = menu.get(waits % menu.len().max(1));
            for other in page.iter().chain(in_turn) {
                tried += 1;
                let dead = || {
                    let mut person = waiting()?;
                    if does_something(host, &mut person, &other.words) {
                        return None;
                    }
                    // The same once all is there: "nothing" may be right, as
                    // for the tab that shows already. None: it is not there
                    let nothing = |mut person: Person<A>| {
                        let all = person.all_controls();
                        // (what is chosen already, once that is read, may do nothing)
                        if all.iter().any(|it| chosen(&it.words) == Some(&other.words)) {
                            return Some(true);
                        }
                        let same = all.iter().find(|it| it.words == other.words)?;
                        Some(!same.disabled && !does_something(host, &mut person, &other.words))
                    };
                    // (the answer closed its page: the pages before tell)
                    let nothing = answered().and_then(nothing).unwrap_or_else(|| {
                        let mut pages = (0..=way.len()).rev();
                        pages.any(|to| goes(open, &way[..to]).and_then(nothing) == Some(true))
                    });
                    (!nothing && !closes_alone())
                        .then(|| format!("then {}: does nothing", other.words))
                };
                twice(dead).map(&mut tells);
            }
            let outs = waiting().map(|mut person| ways_out(&mut person));
            for out in outs.unwrap_or_default() {
                let led_back = || {
                    let mut person = waiting()?;
                    let was = signature(&person.screen());
                    super::leaves(&mut person, &out);
                    // (what it opens may come from the app's own service)
                    for _ in 0..5 {
                        person.waits::<()>();
                    }
                    let went = place(&mut person);
                    // (it did nothing: the answer leads where it always does)
                    if person.left() || signature(&person.screen()) == was {
                        return None;
                    }
                    let_go();
                    for _ in 0..use_check::LATE {
                        person.waits::<()>();
                    }
                    if person.left() {
                        return (!closes_alone())
                            .then(|| format!("then {out}: the window closes with the answer"));
                    }
                    let now = place(&mut person);
                    (now != went)
                        .then(|| format!("then {out}: the answer leads from {went:?} to {now:?}"))
                };
                twice(led_back).map(&mut tells);
            }
        }
        // (the next screen opens with its answers)
        let_go();
    });
    if !in_part {
        wrong.extend(left);
    }
    eprintln!(
        "does not wait: {waits} waits, {tried} presses, {} wrong",
        wrong.len()
    );
    wrong
}
