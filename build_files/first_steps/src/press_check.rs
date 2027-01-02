#![allow(dead_code, reason = "each window's tests use the part they need")]
//! For the tests of each window: presses every control of every screen a
//! person can reach (use_check.rs), and lists what goes wrong on the way: a
//! window that ends by itself, a control that does nothing or has no name.

use crate::use_check::{self, Person, Shown};
use std::collections::{HashMap, HashSet, hash_map::Entry};
use std::panic::{AssertUnwindSafe, catch_unwind};
use sterenn_apps::host::Host;

/// The people who go through each window once a week
#[path = "people_check.rs"]
mod people;

/// What a screen says and offers, without its numbers (a time, a percentage)
pub fn signature((says, offers): &(Vec<String>, Vec<Shown>)) -> String {
    let offers = offers.iter().map(|control| &control.words);
    let mut words = String::new();
    for word in says.iter().chain(offers) {
        words.extend(word.chars().filter(|letter| !letter.is_ascii_digit()));
        words.push('\n');
    }
    words
}

/// The screens found, with the way to each and what is left to press there
struct Known {
    way: Vec<String>,
    left: Vec<String>,
}

/// How many controls the image build presses in each window at most
const EACH_BUILD: usize = 150;

/// The same here. The image build has little time, the weekly tests press
/// everything (test-measures.yml)
fn most() -> usize {
    std::env::var("STERENN_PRESSES")
        .ok()
        .and_then(|most| most.parse().ok())
        .unwrap_or(EACH_BUILD)
}

/// Everything in a window on a new account can be pressed. `test`: see
/// `on_a_new_account`. `system` gives it its programs and its files
pub fn nothing_goes_wrong<A: cosmic::Application>(
    test: &str,
    size: (f32, f32),
    system: impl FnOnce(&Host),
    flags: impl Fn() -> A::Flags,
) where
    A::Message: Send + 'static,
{
    use_check::on_a_new_account(test, |host| {
        use_check::gives_all(host);
        system(host);
        let open = || {
            use_check::forgets();
            Person::<A>::opens(flags(), size)
        };
        let mut wrong = presses_everything(&open, |_| false, most());
        if most() > EACH_BUILD {
            wrong.extend(people::goes_wrong(host, &open));
        }
        assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
    });
}

/// Presses everything in the window that `open` opens, but what `spares`
/// says. `most` presses at most
pub fn presses_everything<A: cosmic::Application>(
    open: &impl Fn() -> Person<A>,
    spares: impl Fn(&str) -> bool,
    most: usize,
) -> Vec<String>
where
    A::Message: Send + 'static,
{
    let mut wrong = Vec::new();
    let mut screens: HashMap<String, Known> = HashMap::new();
    let mut lost: HashSet<String> = HashSet::new();
    let mut person = open();
    let mut way: Vec<String> = Vec::new();
    let mut presses = 0;
    let mut greyed = 0;
    let mut changed = 0;
    let mut unnamed: HashSet<String> = HashSet::new();
    // The header bar's controls and the menu's, on every page: pressed from
    // two of them
    let mut around: HashMap<String, usize> = HashMap::new();
    // What closes the window, on every page too: pressed from three
    let mut closes: HashMap<String, usize> = HashMap::new();
    let started = std::time::Instant::now();
    loop {
        let now = person.screen();
        let here = signature(&now);
        let known = match screens.entry(here.clone()) {
            Entry::Occupied(known) => known.into_mut(),
            Entry::Vacant(new) => {
                let mut left = Vec::new();
                for control in now.1.iter().cloned() {
                    if control.around {
                        let times = around.entry(control.words.clone()).or_insert(0);
                        *times += 1;
                        if *times > 2 {
                            continue;
                        }
                    }
                    if control.words.starts_with("? ")
                        && !control.around
                        && control.id.is_some()
                        && !person.is_typed_in(&control)
                        && unnamed.insert(format!("{:?}", control.at))
                    {
                        wrong.push(format!(
                            "{}: no name: {} {:?} {:?}",
                            way.join(" > "),
                            control.words,
                            control.at,
                            control.id
                        ));
                    }
                    left.push(control);
                }
                left.retain(|control| !control.disabled && !spares(&control.words));
                // (the page first, then what goes to another)
                left.sort_by_key(|control| !control.around);
                let left: Vec<String> = left.into_iter().map(|control| control.words).collect();
                new.insert(Known {
                    way: way.clone(),
                    left,
                })
            }
        };
        known
            .left
            .retain(|name| closes.get(name).is_none_or(|times| *times < 3));
        if let Some(next) = known.left.pop() {
            // (the same screen with another number: "3 h 15" is "3 h" now)
            if !now.1.iter().any(|control| control.words == next) {
                changed += 1;
                continue;
            }
            presses += 1;
            if presses > most {
                break;
            }
            way.push(next.clone());
            let before = person.messages();
            let done = catch_unwind(AssertUnwindSafe(|| person.presses_named(&next)));
            let ended = done.is_err();
            if matches!(done, Ok(false)) {
                way.pop();
                greyed += 1;
                continue;
            }
            if ended {
                wrong.push(format!("{}: the window ends", way.join(" > ")));
            } else if person.messages() == before && signature(&person.screen()) == here {
                // (else the window changed by itself just before the press)
                wrong.push(format!("{}: does nothing", way.join(" > ")));
            }
            if ended || person.left() {
                *closes.entry(next).or_default() += 1;
                person = open();
                way.clear();
            }
            continue;
        }
        // Nothing left here: the nearest screen that has something left
        let Some((name, known)) = screens
            .iter()
            .filter(|(name, known)| !known.left.is_empty() && !lost.contains(*name))
            .min_by_key(|(_, known)| known.way.len())
        else {
            break;
        };
        let name = name.clone();
        let to = known.way.clone();
        person = open();
        way.clear();
        for step in &to {
            let there = catch_unwind(AssertUnwindSafe(|| person.presses_named(step)));
            way.push(step.clone());
            if there.is_err() {
                break;
            }
        }
        let found = (0..use_check::LATE)
            .any(|_| signature(&person.screen()) == name || person.waits::<()>().is_some());
        if !found {
            lost.insert(name);
        }
    }
    eprintln!(
        "{presses} presses ({greyed} greyed, {changed} changed), {} screens, {} not found again, {:?}",
        screens.len(),
        lost.len(),
        started.elapsed()
    );
    wrong
}
