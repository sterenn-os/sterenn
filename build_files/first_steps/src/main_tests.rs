// The tour and its windows: what shows at their default size

use super::*;

/// At their default size, in every language: each page of the first
/// steps tour, whatever the person came from and for the short tour
/// too; the live session's tour; the keyboard shortcuts and the window
/// that brings your things
#[test]
fn no_page_scrolls() {
    fits_check::each_language("tests::no_page_scrolls", || {
        i18n::init(&i18n::TOUR);
        let mut wrong = Vec::new();
        let (mut tour, _) = App::<FirstStepsTour>::init(Core::default(), Mode::FirstSteps);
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
                    fits_check::look(&mut wrong, &tour, TOUR_SIZE, &what);
                }
            }
        }
        // The lists of its apps, Homebrew not set up yet
        for at in 0..tour.pages.len() {
            if !matches!(tour.pages[at].body, Body::Profiles) {
                continue;
            }
            tour.page_i = at;
            for (n, category) in CATEGORIES.iter().enumerate() {
                tour.sub = Some(n);
                fits_check::look(&mut wrong, &tour, TOUR_SIZE, category.title);
            }
            tour.sub = None;
        }
        let (mut live, _) = App::<LiveTour>::init(Core::default(), Mode::Live);
        for at in 0..live.pages.len() {
            live.page_i = at;
            fits_check::look(
                &mut wrong,
                &live,
                TOUR_SIZE,
                &format!("Live tour, page {}", at + 1),
            );
        }
        let (sheet, _) = App::<ShortcutsApp>::init(Core::default(), Mode::Shortcuts);
        fits_check::look(&mut wrong, &sheet, SHORTCUTS_SIZE, "Keyboard shortcuts");
        let (things, _) = App::<BelongingsDialog>::init(Core::default(), Mode::Belongings);
        fits_check::look(&mut wrong, &things, BELONGINGS_SIZE, "Bring your things");
        wrong
    });
}
