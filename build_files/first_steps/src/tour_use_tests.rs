// The tours and their windows, used as a person does (use_check.rs)

use super::*;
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
