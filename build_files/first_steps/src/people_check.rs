//! For the tests of each window, once a week (press_check.rs): goes through
//! its screens as people who are not at ease do. One double-clicks
//! everything, one has only a keyboard, one has a slow computer, and one has
//! a computer where nothing works. Lists what goes wrong for them.

use super::signature;
use crate::use_check::{self, Clicking, Person, Shown};
use cosmic::Application;
use cosmic::iced::keyboard::key::Named;
use cosmic::iced::mouse::Interaction;
use std::collections::{HashMap, HashSet, VecDeque};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::time::{Duration, Instant};
use sterenn_apps::host::Host;

/// How long each of them stays, the screens near the first one first
const STAYS: Duration = Duration::from_secs(25);

/// The same when the programs are slow, as each press takes longer
const STAYS_WHEN_SLOW: Duration = Duration::from_secs(300);

/// From how many screens a control of the same name is pressed: some show on
/// every page
const SCREENS: usize = 3;

/// What a button opens, as itself or as another window
const OPENS: &[&str] = &[
    "cosmic-files",
    "cosmic-osd",
    "cosmic-settings",
    "cosmic-store",
    "cosmic-term",
    "gio",
    "sterenn-ai-assistant",
    "sterenn-capsule",
    "sterenn-docs",
    "sterenn-downloads",
    "sterenn-parental-controls",
    "sterenn-report-bug",
    "sterenn-sky",
    "sterenn-tools",
    "sterenn-tour",
    "xdg-open",
];

/// These come with the system, and the windows start them without waiting
/// (process::spawn): nothing says that one of them did not open
const UNTOLD: &[&str] = &[
    "cosmic-settings users",
    "sterenn-docs ",
    "sterenn-report-bug ",
    "sterenn-tools --tool ",
];

/// How long a program takes on a slow computer
const SLOW: Duration = Duration::from_secs(2);

/// These answer at once on any computer: a window may wait for them
const AT_ONCE: &[&str] = &["date", "df", "getent", "pkill"];

/// What changes the system, or opens something
fn acts(call: &str) -> bool {
    let program = call.split(' ').next().unwrap_or_default();
    OPENS.contains(&program) || matches!(program, "pkexec" | "ujust")
}

/// The window after the presses that lead to a screen (None: it closed)
fn goes<A: Application>(open: &impl Fn() -> Person<A>, way: &[String]) -> Option<Person<A>>
where
    A::Message: Send + 'static,
{
    let mut person = open();
    let there = catch_unwind(AssertUnwindSafe(|| {
        way.iter().all(|step| person.presses_named(step))
    }));
    (matches!(there, Ok(true)) && !person.left()).then_some(person)
}

fn presses<A: Application>(person: &mut Person<A>, name: &str)
where
    A::Message: Send + 'static,
{
    // (a window that ends by itself is for presses_everything to tell)
    let _ = catch_unwind(AssertUnwindSafe(|| person.presses_named(name)));
}

/// Goes from screen to screen: `each` one is seen once, with the way to it
/// and what can be pressed there
fn visits<A: Application>(
    open: &impl Fn() -> Person<A>,
    stays: Duration,
    mut each: impl FnMut(&[String], Person<A>, &[Shown]),
) where
    A::Message: Send + 'static,
{
    let start = Instant::now();
    let mut seen = HashSet::new();
    let mut pressed: HashMap<String, usize> = HashMap::new();
    let mut ways = VecDeque::from([Vec::<String>::new()]);
    while let Some(way) = ways.pop_front()
        && start.elapsed() < stays
    {
        let Some(mut person) = goes(open, &way) else {
            continue;
        };
        let now = person.screen();
        if !seen.insert(signature(&now)) {
            continue;
        }
        let mut offers = now.1;
        offers.retain(|control| {
            let times = pressed.entry(control.words.clone()).or_default();
            *times += 1;
            !control.disabled && *times <= SCREENS
        });
        each(&way, person, &offers);
        for control in offers.into_iter().filter(|control| !control.field) {
            let mut next = way.clone();
            next.push(control.words);
            ways.push_back(next);
        }
    }
    eprintln!("{} screens, {} ways left", seen.len(), ways.len());
}

pub fn goes_wrong<A: Application>(host: &Host, open: &impl Fn() -> Person<A>) -> Vec<String>
where
    A::Message: Send + 'static,
{
    let mut wrong = with_the_keyboard(open);
    wrong.extend(in_a_hurry(host, open));
    wrong.extend(when_all_is_slow(host, open));
    wrong.extend(when_nothing_works(host, open));
    wrong
}

/// Tab reaches every control and brings it into view, and a screen that
/// starts with a field has the keyboard in it
fn with_the_keyboard<A: Application>(open: &impl Fn() -> Person<A>) -> Vec<String>
where
    A::Message: Send + 'static,
{
    let mut wrong = Vec::new();
    visits(open, STAYS, |way, mut person, offers| {
        let mut tells = |control: &Shown, what: &str| {
            wrong.push(format!("{} > {}: {what}", way.join(" > "), control.words));
        };
        // An open menu has its own keys (menu_keys.rs)
        if !person.window.app.core().keyboard_nav() {
            return;
        }
        let first = offers.iter().find(|control| !control.around);
        if let Some(field) = first.filter(|control| control.field)
            && !person.all_controls().iter().any(|control| control.focused)
        {
            tells(field, "typing goes nowhere until a click");
        }
        let mut reached = HashSet::new();
        for _ in 0..person.all_controls().len() + 3 {
            person.presses(Named::Tab);
            let focused = person.all_controls().into_iter().find(|it| it.focused);
            if let Some(control) = focused {
                if control.hidden_by() != 0.0 && !reached.contains(&control.words) {
                    tells(&control, "Tab reaches it out of view");
                }
                reached.insert(control.words);
            }
        }
        for control in offers {
            // (the arrows go from tab to tab)
            if !control.by_arrows
                && !reached.contains(&control.words)
                && person.moves_to(control.at.center()) == Interaction::Pointer
            {
                tells(control, "Tab does not reach it");
            }
        }
    });
    wrong
}

/// The programs that `done` starts
fn starts<A: Application>(
    host: &Host,
    person: &mut Person<A>,
    done: impl FnOnce(&mut Person<A>),
) -> Vec<String>
where
    A::Message: Send + 'static,
{
    let before = host.calls().len();
    done(person);
    std::thread::sleep(Duration::from_millis(15));
    let mut calls = host.calls().split_off(before);
    calls.retain(|call| acts(call));
    calls
}

/// A double click opens things once, and its second click does nothing on
/// what the first one brought under the pointer
fn in_a_hurry<A: Application>(host: &Host, open: &impl Fn() -> Person<A>) -> Vec<String>
where
    A::Message: Send + 'static,
{
    let mut wrong = Vec::new();
    visits(open, STAYS, |way, _, offers| {
        for control in offers.iter().filter(|control| !control.field) {
            let name = &control.words;
            let (Some(mut once), Some(mut twice)) = (goes(open, way), goes(open, way)) else {
                return;
            };
            twice.clicking = Clicking::TwiceAtOnce;
            let first = starts(host, &mut once, |person| presses(person, name));
            let both = starts(host, &mut twice, |person| presses(person, name));
            let opened = |calls: &[String]| {
                let opens =
                    |call: &&String| !matches!(call.split(' ').next(), Some("pkexec" | "ujust"));
                calls.iter().filter(opens).count()
            };
            if opened(&both) > opened(&first) {
                wrong.push(format!("{} > {name}, twice: {both:?}", way.join(" > ")));
            }
            if once.left() {
                continue;
            }
            let place = once.pointer();
            let under = once.all_controls().into_iter().find(|it| {
                it.at.contains(place) && it.within.is_none_or(|area| area.contains(place))
            });
            let alike = |all: &[Shown]| all.iter().filter(|it| it.words == *name).count();
            let next_row = alike(&once.all_controls()) < alike(offers);
            // (the same button takes both clicks, the one of the next row
            // does not)
            let other = |it: &Shown| (it.words != *name || next_row) && !it.field && !it.disabled;
            if let Some(under) = under.filter(other)
                && (twice.left() || signature(&twice.screen()) != signature(&once.screen()))
            {
                let way = way.join(" > ");
                wrong.push(format!(
                    "{way} > {name}, twice: presses {} too",
                    under.words
                ));
            }
        }
    });
    wrong
}

/// A window never waits for a program: it would look frozen
fn when_all_is_slow<A: Application>(host: &Host, open: &impl Fn() -> Person<A>) -> Vec<String>
where
    A::Message: Send + 'static,
{
    let mut quick = Vec::new();
    for file in std::fs::read_dir(host.path("bin")).expect("the programs") {
        let file = file.expect("a program").path();
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        if !AT_ONCE.contains(&name.as_ref()) {
            let script = std::fs::read_to_string(&file).expect("a program");
            let noted = "\"$ROOT/calls\"\n";
            let slow = script.replacen(noted, &format!("{noted}sleep {}\n", SLOW.as_secs()), 1);
            assert_ne!(slow, script, "{name} is not slower");
            std::fs::write(&file, slow).expect("a program");
            quick.push((file, script));
        }
    }
    let mut wrong = Vec::new();
    visits(open, STAYS_WHEN_SLOW, |way, first, offers| {
        let way = way.to_vec();
        if first.frozen >= SLOW {
            wrong.push(format!("{} > the window waits", way.join(" > ")));
        }
        for control in offers.iter().filter(|control| !control.field) {
            let Some(mut person) = goes(open, &way) else {
                return;
            };
            let calls = starts(host, &mut person, |person| presses(person, &control.words));
            if person.frozen >= SLOW {
                let way = way.join(" > ");
                wrong.push(format!(
                    "{way} > {}, the window waits: {calls:?}",
                    control.words
                ));
            }
        }
    });
    for (file, script) in quick {
        std::fs::write(file, script).expect("a program");
    }
    // (the last ones started end)
    std::thread::sleep(SLOW);
    wrong
}

/// Makes what the buttons start fail as long as the file `works` is missing
fn breaks(host: &Host, works: &Path) {
    let programs = host.path("bin");
    for name in OPENS.iter().chain(&["pkexec", "ujust"]) {
        let whole = programs.join(format!("{name}.whole"));
        if std::fs::rename(programs.join(name), &whole).is_err() {
            continue;
        }
        let script = format!(
            r#"[ -e "{}" ] && exec /bin/sh "{}" "$@"
               echo "cp: error writing: No space left on device" >&2; exit 1"#,
            works.display(),
            whole.display()
        );
        use_check::gives(host, name, &script);
    }
}

/// What a button does fails: the window does not say the same as when it
/// goes well
fn when_nothing_works<A: Application>(host: &Host, open: &impl Fn() -> Person<A>) -> Vec<String>
where
    A::Message: Send + 'static,
{
    let works = host.path("works");
    breaks(host, &works);
    let mut wrong = Vec::new();
    visits(open, STAYS, |way, _, offers| {
        for control in offers.iter().filter(|control| !control.field) {
            let name = &control.words;
            let (Some(mut failed), Some(mut well)) = (goes(open, way), goes(open, way)) else {
                return;
            };
            let calls = starts(host, &mut failed, |person| presses(person, name));
            let untold = |call: &String| UNTOLD.iter().any(|start| call.starts_with(start));
            if calls.iter().all(untold) || failed.left() {
                continue;
            }
            std::fs::write(&works, "").expect("the file");
            presses(&mut well, name);
            well.waits::<()>();
            let _ = std::fs::remove_file(&works);
            let told = well.left()
                || (0..use_check::LATE).any(|_| {
                    failed.waits::<()>();
                    failed.texts() != well.texts()
                });
            if !told {
                wrong.push(format!(
                    "{} > {name} fails, not told: {calls:?}",
                    way.join(" > ")
                ));
            }
        }
    });
    wrong
}
