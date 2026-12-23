// Control Center: what shows at its default size

use super::*;

/// At the default size, in every language, on a new account: each page
/// of the menu, then each tool's page
#[test]
fn no_page_scrolls() {
    fits_check::each_language("fits_tests::no_page_scrolls", || {
        i18n::init(&i18n::TOOLS);
        let (mut app, _) = App::init(Core::default(), tools_start::Start::default());
        let mut wrong = fits_check::menu_pages(&mut app, SIZE.0, SIZE.1);
        for tool in Tool::ALL {
            let start = tools_start::Start {
                tool: Some(tool),
                then: None,
            };
            let (app, _) = App::init(Core::default(), start);
            fits_check::look(&mut wrong, &app, SIZE, &format!("{tool:?}"));
        }
        // The lists of Install apps, Homebrew not set up yet
        let start = tools_start::Start {
            tool: Some(Tool::Apps),
            then: None,
        };
        let (mut app, _) = App::init(Core::default(), start);
        app.more.read_now();
        for (n, category) in apps::CATEGORIES.iter().enumerate() {
            let _ = app.update(Message::More(more::Message::ListOpen(Some(n))));
            fits_check::look(&mut wrong, &app, SIZE, category.title);
        }
        wrong
    });
}
