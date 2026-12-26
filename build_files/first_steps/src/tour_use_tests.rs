// The tours and their windows, used as a person does (use_check.rs)

use super::*;
use cosmic::iced::keyboard::key::Named;
use press_check::nothing_goes_wrong;

fn texts(host: &sterenn_apps::host::Host) {
    i18n::init(&i18n::TOUR);
    // (its answer is waited for by fifths of a second)
    use_check::takes(host, "fwupdmgr");
}

#[test]
fn the_first_steps_can_be_pressed() {
    nothing_goes_wrong::<App<FirstStepsTour>>(
        "use_tests::the_first_steps_can_be_pressed",
        TOUR_SIZE,
        texts,
        || Mode::FirstSteps,
    );
}

#[test]
fn the_live_tour_can_be_pressed() {
    nothing_goes_wrong::<App<LiveTour>>(
        "use_tests::the_live_tour_can_be_pressed",
        TOUR_SIZE,
        texts,
        || Mode::Live,
    );
}

#[test]
fn the_language_screen_can_be_pressed() {
    nothing_goes_wrong::<live_start::LanguageScreen>(
        "use_tests::the_language_screen_can_be_pressed",
        live_start::WINDOW_SIZE,
        texts,
        || true,
    );
}

#[test]
fn the_missions_can_be_pressed() {
    nothing_goes_wrong::<missions::Missions>(
        "use_tests::the_missions_can_be_pressed",
        missions::SIZE,
        texts,
        || (),
    );
}

#[test]
fn the_small_windows_can_be_pressed() {
    nothing_goes_wrong::<App<BelongingsDialog>>(
        "use_tests::the_small_windows_can_be_pressed",
        BELONGINGS_SIZE,
        texts,
        || Mode::Belongings,
    );
}

#[test]
fn the_shortcuts_can_be_pressed() {
    nothing_goes_wrong::<App<ShortcutsApp>>(
        "use_tests::the_shortcuts_can_be_pressed",
        SHORTCUTS_SIZE,
        texts,
        || Mode::Shortcuts,
    );
}

/// From the first page to the last, as someone who comes from Windows. The
/// tour does not come back after it
#[test]
fn the_first_steps_end() {
    use_check::on_a_new_account("use_tests::the_first_steps_end", |host| {
        use_check::gives_all(host);
        texts(host);
        system::tour_write(PENDING, "");
        let mut lea = use_check::Person::<App<FirstStepsTour>>::opens(Mode::FirstSteps, TOUR_SIZE);
        lea.clicks("Windows");
        let mut titles = Vec::new();
        while !lea.shows("Get started") {
            titles.push(lea.texts().swap_remove(0));
            assert!(titles.len() < 20, "no last page: {titles:?}");
            lea.clicks("Next");
        }
        assert!(titles.contains(&"Your bearings from Windows".to_owned()));
        lea.clicks("Get started");
        assert!(lea.left());
        assert_eq!(system::tour_read(PENDING), None);
    });
}

/// Someone who double-clicks everything, as on their old computer: the first
/// choice stays, and no page is missed. Someone quick goes as fast as they
/// like, back too
#[test]
fn a_double_click_turns_one_page() {
    let test = "use_tests::a_double_click_turns_one_page";
    use_check::on_a_new_account(test, |host| {
        use_check::gives_all(host);
        texts(host);
        let mut lea = use_check::Person::<App<FirstStepsTour>>::opens(Mode::FirstSteps, TOUR_SIZE);
        let pages = lea.window.app.pages.len();
        lea.clicking = use_check::Clicking::TwiceAtOnce;
        lea.clicks("Windows");
        assert_eq!(system::tour_read("tour-origin").as_deref(), Some("windows"));
        let turned = |lea: &use_check::Person<App<FirstStepsTour>>| lea.window.app.page_i;
        while !lea.shows("Get started") {
            let before = turned(&lea);
            lea.clicks("Next");
            assert_eq!(turned(&lea), before + 1, "of {pages}");
        }
        lea.clicks("Back");
        assert!(lea.shows("Next"));
        let last = turned(&lea);
        let (back, next) = (lea.sees("Back").at.center(), lea.sees("Next").at.center());
        lea.clicks_fast(&[back; 3], 250);
        assert_eq!(turned(&lea), last - 3);
        lea.clicks_fast(&[next, back], 300);
        assert_eq!(turned(&lea), last - 3);
        for _ in 0..3 {
            lea.presses(Named::Enter);
        }
        assert_eq!(turned(&lea), last);
        // Held down, Enter turns one page
        lea.clicking = use_check::Clicking::Once;
        lea.clicks("Back");
        lea.holds_enter();
        assert_eq!(turned(&lea), last);
        // Later, a click on the chosen card still takes the choice back
        let mut lea = use_check::Person::<App<FirstStepsTour>>::opens(Mode::FirstSteps, TOUR_SIZE);
        lea.clicks("Windows");
        assert_eq!(system::tour_read("tour-origin").as_deref(), Some(""));
    });
}

/// The language screen: a double click in the list of keyboards does not
/// choose the language that is behind it, and Enter answers each dialog
#[test]
fn a_language_and_a_keyboard_are_chosen() {
    let test = "use_tests::a_language_and_a_keyboard_are_chosen";
    use_check::on_a_new_account(test, |host| {
        use_check::gives_all(host);
        texts(host);
        let mut lea =
            use_check::Person::<live_start::LanguageScreen>::opens(true, live_start::WINDOW_SIZE);
        lea.clicking = use_check::Clicking::TwiceAtOnce;
        lea.clicks("Deutsch");
        lea.clicks_in("Tastatur", "Deutsch");
        lea.clicks("Deutsch (Schweiz)");
        lea.sees("Weiter");
        lea.sees("Deutsch (Schweiz)");
        // Enter goes on, then answers the question that comes
        lea.presses(Named::Enter);
        lea.sees("Neu starten");
        lea.presses(Named::Enter);
        let restarted = |call: &String| call.starts_with("pkexec ");
        lea.until(|_| host.calls().iter().any(restarted));
        // On the first screen of the live system, it closes the dialog too
        let mut lea =
            use_check::Person::<live_start::LanguageScreen>::opens(false, live_start::WINDOW_SIZE);
        lea.clicks("Accessibility");
        lea.sees("Screen reader");
        lea.presses(Named::Enter);
        assert!(!lea.shows("Screen reader"));
        lea.sees("Continue");
    });
}
