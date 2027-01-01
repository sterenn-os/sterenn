// The tour and its windows: what shows at their default size

use super::*;

#[path = "tour_states_tests.rs"]
mod states;

/// At their default size, in every language: each page of the first
/// steps tour, whatever the person came from and for the short tour
/// too, then on several computers (tour_states_tests.rs). The live
/// session's tour, the same way. The keyboard shortcuts and the window
/// that brings your things
#[test]
fn everything_fits() {
    fits_check::each_language("tests::everything_fits", || {
        i18n::init(&i18n::TOUR);
        let _host = states::host();
        let mut wrong = Vec::new();
        let (mut tour, _) = App::<FirstStepsTour>::init(Core::default(), Mode::FirstSteps);
        tour.display_read = true;
        // Its opening, in place of the first page's content
        for (at, what) in [(1.3, "Tour, its opening"), (2.1, "Tour, its opening drawn")] {
            tour.opening = Some(Opening::sample(at, &fits_check::theme()));
            fits_check::look_first(&mut wrong, &tour, TOUR_SIZE, what);
        }
        tour.opening = None;
        let origins = [
            None,
            Some(Origin::Windows),
            Some(Origin::Mac),
            Some(Origin::Linux),
            Some(Origin::Phone),
        ];
        for origin in origins {
            for experienced in [false, true] {
                tour.origin = origin;
                tour.experienced = experienced;
                tour.rebuild_pages();
                for at in 0..tour.pages.len() {
                    tour.page_i = at;
                    let what = format!("Tour ({origin:?}, short: {experienced}), page {}", at + 1);
                    fits_check::look_first(&mut wrong, &tour, TOUR_SIZE, &what);
                }
            }
        }
        // On a screen with a choice of size
        tour.page_i = 0;
        tour.display = Some(false);
        fits_check::look_first(&mut wrong, &tour, TOUR_SIZE, "Tour, a big screen");
        // The lists of its apps, Homebrew not set up yet
        for at in 0..tour.pages.len() {
            if !matches!(tour.pages[at].body, Body::Profiles) {
                continue;
            }
            tour.page_i = at;
            for (n, category) in CATEGORIES.iter().enumerate() {
                tour.sub = Some(n);
                fits_check::look_first(&mut wrong, &tour, TOUR_SIZE, category.title);
            }
            tour.sub = None;
        }
        states::first_steps(&mut tour, |tour, what| {
            wrong.append(&mut states::wrong(tour, &what));
        });
        // A child's, with every rule, and each app of its last page
        for first in [0, 6, 8] {
            tour.child = Some(tour_child::sample(
                sterenn_apps::parental_rules::Rules::default(),
                first,
            ));
            tour.rebuild_pages();
            for at in 0..tour.pages.len() {
                tour.page_i = at;
                let what = format!("A child's tour, page {}, apps from {first}", at + 1);
                fits_check::look_first(&mut wrong, &tour, TOUR_SIZE, &what);
            }
        }
        let (mut live, _) = App::<LiveTour>::init(Core::default(), Mode::Live);
        live.display_read = true;
        for at in 0..live.pages.len() {
            live.page_i = at;
            fits_check::look_first(
                &mut wrong,
                &live,
                TOUR_SIZE,
                &format!("Live tour, page {}", at + 1),
            );
        }
        live.page_i = 0;
        live.display = Some(true);
        fits_check::look_first(&mut wrong, &live, TOUR_SIZE, "Live tour, a big screen");
        states::live(&mut live, |live, what| {
            wrong.append(&mut states::wrong(live, &what));
        });
        // Its language screen, opened from that tour
        let (mut screen, _) = live_start::LanguageScreen::init(Core::default(), true);
        screen.logo = Some(widget::svg::Handle::from_memory(&b"<svg/>"[..]));
        fits_check::look_first(
            &mut wrong,
            &screen,
            live_start::WINDOW_SIZE,
            "Language and keyboard",
        );
        let (mut sheet, _) = App::<ShortcutsApp>::init(Core::default(), Mode::Shortcuts);
        fits_check::look_first_at_width(&mut wrong, &sheet, SHORTCUTS_SIZE, "Keyboard shortcuts");
        // Its narrowest window, then the narrowest with two columns
        for width in [480.0, 2.0 * shortcuts::COLUMN] {
            sheet.width = width;
            let what = format!("Keyboard shortcuts, {width} px");
            fits_check::look_first(&mut wrong, &sheet, (width, 1600.0), &what);
        }
        let (things, _) = App::<BelongingsDialog>::init(Core::default(), Mode::Belongings);
        fits_check::look_first(&mut wrong, &things, BELONGINGS_SIZE, "Bring your things");
        wrong
    });
}

/// As the build of the image checks (`--check`)
#[test]
fn every_text_is_translated() {
    assert!(i18n::check(&i18n::TOUR, &all_texts()));
}
