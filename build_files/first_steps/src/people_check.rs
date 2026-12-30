//! For the tests of each window, once a week (press_check.rs): goes through
//! its screens as people who are not at ease do. One double-clicks
//! everything, one has only a keyboard, one has a slow computer, one has a
//! computer where nothing works, and one leaves in the middle of everything.
//! Lists what goes wrong for them.

use super::signature;
use crate::use_check::{self, Clicking, Person, Shown};
use cosmic::Application;
use cosmic::iced::keyboard::{Modifiers, key::Named};
use cosmic::iced::mouse::Interaction;
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::time::{Duration, Instant};
use sterenn_apps::{host::Host, i18n};

#[path = "waits_check.rs"]
mod waits;

/// How long each of them stays at most, the screens near the first one first:
/// twice what the longest walk takes on GitHub's machines (15 minutes, Parental
/// controls for the one who does not wait)
const STAYS: Duration = Duration::from_secs(1800);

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
    // (a page reads this one again once a button's program ends)
    let reads = call == "ujust toggle-battery-limit status";
    OPENS.contains(&program) || (matches!(program, "pkexec" | "ujust") && !reads)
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
/// and what can be pressed there. `types`: in the fields too. Tells when `who`
/// had no time for every screen
fn visits<A: Application>(
    who: &str,
    open: &impl Fn() -> Person<A>,
    stays: Duration,
    types: bool,
    mut each: impl FnMut(&[String], Person<A>, &[Shown]),
) -> Option<String>
where
    A::Message: Send + 'static,
{
    let start = Instant::now();
    let mut seen = HashSet::new();
    let mut pressed: HashMap<String, usize> = HashMap::new();
    let mut ways = VecDeque::from([Vec::<String>::new()]);
    while start.elapsed() < stays
        && let Some(way) = ways.pop_front()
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
        for control in offers.into_iter().filter(|it| types || !it.field) {
            let mut next = way.clone();
            next.push(control.words);
            ways.push_back(next);
        }
    }
    let (screens, left) = (seen.len(), ways.len());
    eprintln!(
        "{who}: {screens} screens, {left} ways left, {:?}",
        start.elapsed()
    );
    (left > 0).then(|| format!("{who}: no time for {left} ways, after {screens} screens"))
}

pub fn goes_wrong<A: Application>(host: &Host, open: &impl Fn() -> Person<A>) -> Vec<String>
where
    A::Message: Send + 'static,
{
    let mut wrong = with_the_keyboard(open);
    wrong.extend(in_a_hurry(host, open));
    wrong.extend(when_all_is_slow(host, open));
    wrong.extend(waits::in_a_narrow_place(open));
    wrong.extend(waits::who_does_not_wait(host, open));
    wrong.extend(when_nothing_works(host, open));
    wrong.extend(who_leaves_in_the_middle(host, open));
    wrong
}

/// Tab reaches every control and brings it into view, and a screen that
/// starts with a field has the keyboard in it
fn with_the_keyboard<A: Application>(open: &impl Fn() -> Person<A>) -> Vec<String>
where
    A::Message: Send + 'static,
{
    let mut wrong = Vec::new();
    let left = visits("keyboard", open, STAYS, false, |way, mut person, offers| {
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
    wrong.extend(left);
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
    let left = visits("twice", open, STAYS, false, |way, _, offers| {
        for control in offers.iter().filter(|control| !control.field) {
            let name = &control.words;
            let (Some(mut once), Some(mut twice)) = (goes(open, way), goes(open, way)) else {
                return;
            };
            twice.clicking = Clicking::TwiceAtOnce;
            let first = starts(host, &mut once, |person| presses(person, name));
            let both = starts(host, &mut twice, |person| presses(person, name));
            let opened = |calls: &[String]| {
                // (our helpers and services do the same thing once)
                let ours = |call: &&String| {
                    matches!(call.split(' ').next(), Some("pkexec" | "ujust" | "engine"))
                };
                calls.iter().filter(|call| !ours(call)).count()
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
    wrong.extend(left);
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
    let left = visits("slow", open, STAYS, false, |way, first, offers| {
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
    wrong.extend(left);
    for (file, script) in quick {
        std::fs::write(file, script).expect("a program");
    }
    // (the last ones started end)
    std::thread::sleep(SLOW);
    wrong
}

/// Makes what the buttons start fail as long as the file `works` is missing,
/// and wait first as long as the file `held` is there
fn breaks(host: &Host, works: &Path) {
    let programs = host.path("bin");
    for name in OPENS.iter().chain(&["pkexec", "ujust"]) {
        let whole = programs.join(format!("{name}.whole"));
        // (broken already)
        if whole.exists() || std::fs::rename(programs.join(name), &whole).is_err() {
            continue;
        }
        let script = format!(
            r#"while [ -e "$ROOT/held" ]; do sleep 0.01; done
               [ -e "{}" ] && exec /bin/sh "{}" "$@"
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
    let left = visits("fails", open, STAYS, false, |way, _, offers| {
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
    wrong.extend(left);
    wrong
}

/// The ways out that a person tries: the keys, then the control of a dialog
/// or of a form that leads out of it, where there is one
const ESCAPE: &str = "Escape";
const ALT_LEFT: &str = "Alt + Left";
const LEAVES: &[&str] = &[
    "Cancel",
    "Close",
    "Not now",
    "Refuse",
    "Later",
    "No thanks",
    "Back",
];

/// The way out of a dialog that has none of them: its choices are made at
/// once
const DONE: &[&str] = &["Done"];

/// Whether a control has one of these names, in any language
fn is_one_of(names: &[&'static str], words: &str) -> bool {
    names.iter().any(|name| {
        let said = |language: &i18n::Language| i18n::tr_in(language.code, name) == words;
        *name == words || i18n::LANGUAGES.iter().any(said)
    })
}

/// Closing the window's dialog ends these: nothing fails afterwards
const ENDS_WITH_IT: &[&str] = &["pkexec /usr/libexec/sterenn-parental-helper link"];

/// How the card of what did not work starts and ends (failure.rs)
const DID_NOT_WORK: &str = "” did not work";

fn leaves<A: Application>(person: &mut Person<A>, out: &str)
where
    A::Message: Send + 'static,
{
    match out {
        ESCAPE => person.presses(Named::Escape),
        ALT_LEFT => person.presses_with(Modifiers::ALT, Named::ArrowLeft),
        name => presses(person, name),
    }
}

/// Where a person is: the title of the page, and the dialog's over it
fn place<A: Application>(person: &mut Person<A>) -> (Option<String>, Option<String>)
where
    A::Message: Send + 'static,
{
    let dialog = person.window.app.dialog().is_some();
    let title = dialog.then(|| person.texts().into_iter().next()).flatten();
    (person.page_title().map(|title| title.words), title)
}

/// The link above the page's title, and another page of the menu at the side
fn ways_out<A: Application>(person: &mut Person<A>) -> Vec<String>
where
    A::Message: Send + 'static,
{
    let all = person.all_controls();
    let mut outs = vec![ESCAPE.to_owned(), ALT_LEFT.to_owned()];
    let leads = |it: &&Shown| is_one_of(LEAVES, &it.words) && !it.disabled;
    outs.extend(all.iter().filter(leads).map(|it| it.words.clone()));
    if let Some(title) = person.page_title() {
        let up = |it: &&Shown| {
            !it.around && !it.disabled && (0.0..60.0).contains(&(title.at.y - it.at.y))
        };
        outs.extend(all.iter().filter(up).map(|it| it.words.clone()));
    }
    let open = person
        .window
        .app
        .nav_model()
        .map(|menu| menu.text(menu.active()));
    let other = |it: &&Shown| it.around && it.by_arrows && open != Some(Some(it.words.as_str()));
    outs.extend(all.iter().rev().find(other).map(|it| it.words.clone()));
    outs
}

/// What the person who leaves met and tried
#[derive(Default)]
struct Tried {
    waits: usize,
    dialogs: usize,
    gestures: usize,
    /// The gestures whose screen did not come a second time
    lost: usize,
    /// The controls seen greyed, and those that could be pressed
    greyed: BTreeSet<String>,
    pressed: BTreeSet<String>,
}

/// Someone leaves in the middle, by each way out there is.
///
/// - A dialog, or the card of what did not work: Escape does what its own
///   button does, and Alt + Left the same or nothing.
/// - What a program is doing: once it ends, the window is still open, on the
///   page the person went to, and says when it did not work.
///
/// Not seen here: the password's own dialog (pkexec is a stand-in, which
/// waits as long as the file `held` is there), closing the window itself,
/// and slow answers of the downloads' engine or of the network. The "ways
/// left" are those there was no time for.
pub fn who_leaves_in_the_middle<A: Application>(
    host: &Host,
    open: &impl Fn() -> Person<A>,
) -> Vec<String>
where
    A::Message: Send + 'static,
{
    let (works, held) = (host.path("works"), host.path("held"));
    breaks(host, &works);
    let mut wrong = Vec::new();
    let mut tried = Tried::default();
    let left = visits("leaves", open, STAYS, true, |way, mut here, offers| {
        for control in here.all_controls() {
            let all = if control.disabled {
                &mut tried.greyed
            } else {
                &mut tried.pressed
            };
            all.insert(control.words);
        }
        let mut tells = |what: String| wrong.push(format!("{} > {what}", way.join(" > ")));
        if here.window.app.dialog().is_some() {
            tried.dialogs += 1;
            closes_alone(&|| goes(open, way), &mut tried, &mut tells);
        }
        for control in offers.iter().filter(|control| !control.field) {
            let name = &control.words;
            let Some(mut first) = goes(open, way) else {
                return;
            };
            std::fs::write(&held, "").expect("the file");
            let calls = starts(host, &mut first, |person| presses(person, name));
            let outs = ways_out(&mut first);
            let _ = std::fs::remove_file(&held);
            let untold = |call: &String| UNTOLD.iter().any(|start| call.starts_with(start));
            if calls.iter().all(untold) || first.left() {
                continue;
            }
            tried.waits += 1;
            for out in outs {
                tried.gestures += 2;
                let mut after = |well: bool| {
                    let mut person = goes(open, way)?;
                    std::fs::write(&held, "").expect("the file");
                    presses(&mut person, name);
                    let before = place(&mut person);
                    leaves(&mut person, &out);
                    let went = place(&mut person);
                    let left = person.left();
                    if well {
                        std::fs::write(&works, "").expect("the file");
                    }
                    let _ = std::fs::remove_file(&held);
                    if !left {
                        for _ in 0..use_check::LATE {
                            person.waits::<()>();
                        }
                    }
                    let _ = std::fs::remove_file(&works);
                    // (the person closed it, or it was to close at the end)
                    if left || (person.left() && went == before) {
                        return None;
                    }
                    if person.left() {
                        tells(format!("{name}, {out}: the window closes later: {calls:?}"));
                        return None;
                    }
                    let now = place(&mut person);
                    if well && went != before && now != went {
                        tells(format!("{name}, {out}: taken from {went:?} to {now:?}"));
                    }
                    Some(signature(&(person.texts(), Vec::new())))
                };
                let (failed, well) = (after(false), after(true));
                let ends = |call: &String| ENDS_WITH_IT.contains(&call.as_str());
                if failed.is_some() && failed == well && !calls.iter().all(ends) {
                    tells(format!("{name}, {out}: fails, not told: {calls:?}"));
                }
            }
            // The card of what did not work (not one that is in the page)
            let card = || {
                let mut person = goes(open, way)?;
                presses(&mut person, name);
                (0..use_check::LATE)
                    .any(|_| {
                        person.waits::<()>();
                        person.window.app.dialog().is_some()
                            && person.texts().iter().any(|it| it.ends_with(DID_NOT_WORK))
                    })
                    .then_some(person)
            };
            if card().is_some() {
                tried.dialogs += 1;
                closes_alone(&card, &mut tried, &mut tells);
            }
        }
    });
    wrong.extend(left);
    let greyed: Vec<_> = tried.greyed.difference(&tried.pressed).collect();
    eprintln!(
        "leaves in the middle: {} waits, {} dialogs, {} gestures ({} not reached again), {} wrong, always greyed: {greyed:?}",
        tried.waits,
        tried.dialogs,
        tried.gestures,
        tried.lost,
        wrong.len()
    );
    wrong
}

/// The dialog that `there` shows closes with Escape as with its own button
fn closes_alone<A: Application>(
    there: &impl Fn() -> Option<Person<A>>,
    tried: &mut Tried,
    tells: &mut impl FnMut(String),
) where
    A::Message: Send + 'static,
{
    let Some(mut person) = there() else {
        return;
    };
    let (dialog, all) = (
        place(&mut person).1.unwrap_or_default(),
        person.all_controls(),
    );
    let before = signature(&person.screen());
    let named = |names: &[&'static str]| all.iter().find(|it| is_one_of(names, &it.words));
    let Some(button) = named(LEAVES).or_else(|| named(DONE)) else {
        tells(format!("“{dialog}” has no way out"));
        return;
    };
    let mut after = |out: &str| {
        tried.gestures += 1;
        let Some(mut person) = there() else {
            tried.lost += 1;
            return None;
        };
        leaves(&mut person, out);
        Some(if person.left() {
            "the window closed".to_owned()
        } else {
            signature(&person.screen())
        })
    };
    // (greyed: nothing leads out for now)
    let wanted = if button.disabled {
        Some(before.clone())
    } else {
        after(&button.words)
    };
    let escape = after(ESCAPE);
    if escape.is_some() && wanted.is_some() && escape != wanted {
        tells(format!("“{dialog}”, {ESCAPE}: not as {}", button.words));
    }
    let back = after(ALT_LEFT);
    if back.is_some() && wanted.is_some() && back != wanted && back.as_ref() != Some(&before) {
        tells(format!("“{dialog}”, {ALT_LEFT}: not as {}", button.words));
    }
}
