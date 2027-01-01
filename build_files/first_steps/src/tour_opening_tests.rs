// The tour's opening: the constellation at each instant, and a person who
// waits for the page, or does not

use super::*;
use crate::motion::PLAYS;
use crate::use_check::{Clicking, Person, gives, gives_all, on_a_new_account};
use cosmic::iced::keyboard::Modifiers;
use std::sync::atomic::Ordering;
use std::time::Duration;
use sterenn_apps::host::Host;
use sterenn_apps::process::DOUBLE_CLICK;

type Tour = Person<App<FirstStepsTour>>;
type Act = fn(&mut Tour, cosmic::iced::Point);

fn all() -> HashMap<String, Figure> {
    serde_json::from_str(FIGURES).expect("the constellations")
}

impl Opening {
    /// `at` seconds after its start, in a window of this theme
    pub fn sample(at: f32, theme: &cosmic::Theme) -> Self {
        Opening {
            figure: all().remove("Polaris").expect("the Little Bear"),
            inks: Inks::of(theme),
            moment: Moment::sample(LASTS, at),
        }
    }
}

/// The light goes from the release's star to the others, line by line
#[test]
fn each_line_starts_where_the_light_is() {
    for (name, (stars, lines)) in all() {
        let mut reached = vec![0];
        for (from, to) in lines {
            assert!(reached.contains(&from), "{name}: {from} to {to}");
            assert!(to < stars.len(), "{name}: {to}");
            reached.push(to);
        }
    }
}

#[test]
fn every_release_draws_itself_in_time() {
    for theme in [cosmic::Theme::dark(), cosmic::Theme::light()] {
        let inks = Inks::of(&theme);
        for (name, figure) in all() {
            let lights = |at: f32| {
                let svg = drawing(&figure, at, &inks);
                crate::figures::sound(&svg);
                svg.matches(&format!(r#"" fill="{}"/>"#, inks.star)).count()
            };
            assert_eq!(lights(0.0), 0, "{name}");
            let mut before = 0;
            for instant in 0..=100 {
                let now = lights(LASTS * instant as f32 / 100.0);
                assert!(now >= before, "{name}: a star goes out");
                before = now;
            }
            // (all there, every line too, before it fades)
            assert_eq!(lights(DRAWN + 0.01), figure.0.len(), "{name}");
            let whole = drawing(&figure, DRAWN + 0.01, &inks);
            assert_eq!(
                whole.matches("<line ").count(),
                2 * figure.1.len(),
                "{name}"
            );
            assert!(whole.contains(r#"<g opacity="1.00">"#));
            assert!(drawing(&figure, LASTS, &inks).contains(r#"<g opacity="0.00">"#));
        }
    }
}

/// An account that has just been made, on the release of the Little Bear
fn a_new_account(test: &str, steps: impl FnOnce(&Host)) {
    on_a_new_account(&format!("tour_opening::tests::{test}"), |host| {
        gives_all(host);
        gives(host, "id", "echo lea wheel");
        host.write("/usr/lib/os-release", "VERSION_CODENAME=polaris\n");
        i18n::init(&i18n::TOUR);
        PLAYS.store(true, Ordering::Relaxed);
        steps(host);
    });
}

fn opens(mode: Mode) -> Tour {
    Tour::opens(mode, TOUR_SIZE)
}

#[test]
fn the_page_comes_after_the_constellation() {
    a_new_account("the_page_comes_after_the_constellation", |_| {
        let mut lea = opens(Mode::FirstLogin);
        let listens = lea.listens();
        for words in ["Welcome to Sterenn OS", "Later", "Next"] {
            assert!(lea.shows(words), "no {words}: {:?}", lea.texts());
        }
        // (the clock starts with the window's first picture)
        let start = Instant::now() + Duration::from_secs(60);
        let mut picture = Vec::new();
        for (at, over) in [(0, false), (1_200, false), (2_490, false), (2_500, true)] {
            assert!(!lea.shows("Windows"), "{at}");
            lea.is_answered(Message::Frame(start + Duration::from_millis(at)));
            assert_eq!(lea.shows("Windows"), over, "{at}: {:?}", lea.texts());
            let before = std::mem::replace(&mut picture, lea.pixels());
            assert!(picture != before, "{at}");
        }
        // No picture is asked for any more, and it does not come back
        // (the pictures, and what skips them)
        assert_eq!(lea.listens() + 2, listens);
        assert_eq!(lea.listens(), opens(Mode::FirstSteps).listens());
        lea.clicks("Next");
        lea.clicks("Back");
        assert!(lea.shows("Windows"));
    });
}

/// A click anywhere or a key shows the page, and does nothing else
#[test]
fn a_click_or_a_key_shows_the_page() {
    a_new_account("a_click_or_a_key_shows_the_page", |_| {
        // (on what comes there)
        let place = opens(Mode::FirstSteps).sees("Windows").at.center();
        let skips: [(&str, Act); 9] = [
            ("a click", |lea, place| lea.clicks_at(place)),
            ("a double click", |lea, place| {
                lea.clicking = Clicking::TwiceSoon;
                lea.clicks_at(place);
            }),
            ("a fast double click", |lea, place| {
                lea.clicking = Clicking::TwiceAtOnce;
                lea.clicks_at(place);
            }),
            ("a finger", |lea, place| lea.taps(place)),
            ("Space", |lea, _| lea.types(" ")),
            ("Tab", |lea, _| lea.presses(Named::Tab)),
            ("Enter", |lea, _| lea.presses(Named::Enter)),
            ("Shift and Enter", |lea, _| {
                lea.presses_with(Modifiers::SHIFT, Named::Enter)
            }),
            ("Escape", |lea, _| lea.presses(Named::Escape)),
        ];
        for (what, skip) in skips {
            let mut lea = opens(Mode::FirstLogin);
            assert!(!lea.shows("Windows"), "{what}");
            skip(&mut lea, place);
            assert!(!lea.left(), "{what}");
            assert!(lea.shows("Windows"), "{what}: {:?}", lea.texts());
            assert_eq!(lea.window.app.page_i, 0, "{what}");
            assert_eq!(lea.window.app.origin, None, "{what}");
        }
    });
}

/// A click or a key to skip it, just after it ended by itself: the page does
/// not take it, its buttons do
#[test]
fn a_skip_that_comes_too_late_does_nothing() {
    a_new_account("a_skip_that_comes_too_late_does_nothing", |_| {
        let card = opens(Mode::FirstSteps).sees("Windows").at.center();
        let next = opens(Mode::FirstSteps).sees("Next").at.center();
        // (soon after: still to come, however slow this computer is)
        let soon = Instant::now() + Duration::from_secs(3_600);
        for (ended, late) in [(soon, true), (Instant::now() - DOUBLE_CLICK, false)] {
            let over = || {
                let mut lea = opens(Mode::FirstLogin);
                lea.is_answered(Message::Frame(ended - Duration::from_secs(3)));
                process::set_click_time(Some(ended));
                lea.is_answered(Message::Frame(ended));
                process::set_click_time(None);
                assert!(lea.shows("Windows"));
                lea
            };
            let mut lea = over();
            lea.clicks_fast(&[card], 0);
            assert_eq!(lea.window.app.origin.is_none(), late);
            let mut lea = over();
            lea.presses(Named::Enter);
            assert_eq!(lea.window.app.page_i == 0, late);
            let mut lea = over();
            lea.presses(Named::Escape);
            assert_eq!(!lea.left(), late);
            let mut lea = over();
            lea.clicks_fast(&[next], 0);
            assert_eq!(lea.window.app.page_i, 1);
        }
    });
}

/// The theme changes while it plays: its colors too
#[test]
fn it_follows_the_theme() {
    let mut opening = Opening::sample(1.0, &cosmic::Theme::light());
    assert!(opening.goes_on(Instant::now()));
    let active = Inks::of(&theme::active()).star;
    assert_ne!(active, Inks::of(&cosmic::Theme::light()).star);
    assert_eq!(opening.inks.star, active);
}

#[test]
fn its_buttons_answer_from_the_start() {
    a_new_account("its_buttons_answer_from_the_start", |_| {
        // (without a press, as a screen reader does it)
        for next in [Message::PageOpen(1), Message::Turn(1)] {
            let mut lea = opens(Mode::FirstLogin);
            lea.is_answered(next);
            assert!(lea.window.app.opening.is_none());
        }

        let mut lea = opens(Mode::FirstLogin);
        lea.clicks("Next");
        assert_eq!(lea.window.app.page_i, 1);
        lea.clicks("Back");
        assert!(lea.shows("Windows"));

        let mut lea = opens(Mode::FirstLogin);
        lea.presses_with(Modifiers::ALT, Named::ArrowRight);
        assert_eq!(lea.window.app.page_i, 1);
        lea.presses_with(Modifiers::ALT, Named::ArrowLeft);
        assert!(lea.shows("Windows"));

        // Later: it opens by itself once more, with its page at once
        let mut lea = opens(Mode::FirstLogin);
        lea.clicks("Later");
        assert!(lea.left());
        assert!(system::tour_read(PENDING).is_some());
        assert!(opens(Mode::FirstLogin).shows("Windows"));
    });
}

/// Not the first steps opened from the app library, the live session's tour,
/// nor a release without its constellation
#[test]
fn only_the_first_steps_that_open_by_themselves() {
    a_new_account("only_the_first_steps_that_open_by_themselves", |host| {
        assert!(opens(Mode::FirstSteps).shows("Windows"));
        let live = Person::<App<LiveTour>>::opens(Mode::Live, TOUR_SIZE);
        assert!(live.window.app.opening.is_none());
        host.write("/usr/lib/os-release", "VERSION_CODENAME=pluto\n");
        assert!(opens(Mode::FirstLogin).shows("Windows"));
    });
}

#[test]
fn a_child_s_first_steps_open_the_same_way() {
    a_new_account("a_child_s_first_steps_open_the_same_way", |host| {
        gives(host, "id", "echo lea");
        let rules = sterenn_apps::parental_rules::Rules::default();
        host.write("/var/lib/sterenn/parental-rules/lea.json", &rules.to_json());
        let page =
            "This computer is ready for you. Start by choosing your picture and your wallpaper.";
        let mut lea = opens(Mode::FirstLogin);
        assert!(lea.window.app.child.is_some());
        assert!(!lea.shows(page));
        lea.types(" ");
        assert!(lea.shows(page), "{:?}", lea.texts());
    });
}
