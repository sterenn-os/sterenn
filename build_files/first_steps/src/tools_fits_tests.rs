// Control Center: what shows at its default size

use super::*;

/// The check itself sees a page that scrolls, a text cut and a caption on
/// two lines, and nothing wrong with what fits
#[test]
fn sees_what_does_not_fit() {
    use cosmic::iced::core::text::{Ellipsize, EllipsizeHeightLimit};
    const LONG: &str = "A caption far longer than the room that its row has for it";
    let look = |content: Element<'static, Message>| fits_check::unfit_in(content, 300.0, 200.0);
    let row = |title, caption: &str| common::two_lines(title, caption.to_owned());
    let title = || style::row_title("A title").into();
    assert!(look(row(title(), "Short.")).is_empty());
    let wrong = look(row(title(), LONG));
    assert!(
        wrong.len() == 1 && wrong[0].contains(" 2 lines ("),
        "{wrong:?}"
    );
    let one_line = Ellipsize::End(EllipsizeHeightLimit::Lines(1));
    let cut = look(dim_caption(LONG).ellipsize(one_line).into());
    assert!(cut.len() == 1 && cut[0].contains(" is cut "), "{cut:?}");
    let narrow = widget::button::standard(LONG).width(Length::Fixed(150.0));
    let cut = look(narrow.on_press(Message::Settings).into());
    assert!(cut.len() == 1 && cut[0].contains(" is cut "), "{cut:?}");
    let tall = widget::space::vertical().height(Length::Fixed(300.0));
    let scrolls = look(widget::scrollable(tall).into());
    assert!(
        scrolls.len() == 1 && scrolls[0].contains(" scrolls by "),
        "{scrolls:?}"
    );
}

/// At the default size, in every language, on a new account: each page
/// of the menu, then each tool's page
#[test]
fn everything_fits() {
    fits_check::each_language("fits_tests::everything_fits", || {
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
        update_states(&mut wrong);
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

/// Update, Go back and the first page in the states they can take
fn update_states(wrong: &mut Vec<String>) {
    use crate::updates_checked::{Ended, Health};
    use crate::updates_status::{Status, parse_found, parse_status};
    let version = |day: u8, booted: bool| {
        serde_json::json!({
            "version": format!("45.202612{day}.1"),
            "container-image-reference":
                "ostree-image-signed:docker://ghcr.io/sterenn-os/sterenn:stable",
            "booted": booted,
        })
    };
    let two = serde_json::json!({"deployments": [version(17, true), version(10, false)]});
    let usual = parse_status(&two.to_string(), None).expect("a status");
    let mut newer = usual.booted.clone();
    newer.version = "45.20261224.1".to_owned();
    let states = [
        ("up to date", usual.clone()),
        (
            "a newer version",
            Status {
                found: parse_found(r#"{"version": "45.20261224.1"}"#),
                metered: true,
                ..usual.clone()
            },
        ),
        (
            "an earlier version of the same day",
            Status {
                found: parse_found(r#"{"version": "45.20261217"}"#),
                ..usual.clone()
            },
        ),
        (
            "an update waits",
            Status {
                staged: Some(newer.clone()),
                ..usual.clone()
            },
        ),
        (
            "going back",
            Status {
                rollback_queued: true,
                held: Some(usual.booted.version.clone()),
                ..usual.clone()
            },
        ),
        (
            "chosen at startup",
            Status {
                rollback_queued: true,
                started_by_hand: true,
                ..usual.clone()
            },
        ),
        (
            "went back by itself",
            Status {
                held: Some(newer.version.clone()),
                held_by_itself: true,
                ..usual.clone()
            },
        ),
        (
            "failing",
            Status {
                health: Health::Failing(None),
                ..usual.clone()
            },
        ),
        (
            "too old",
            Status {
                health: Health::Ended(Ended::Weeks(9)),
                ..usual.clone()
            },
        ),
        (
            "turned off",
            Status {
                health: Health::Off(Some(Ended::Support(5, 13))),
                ..usual
            },
        ),
    ];
    for tool in [None, Some(Tool::Update), Some(Tool::Rollback)] {
        let start = tools_start::Start { tool, then: None };
        let (mut app, _) = App::init(Core::default(), start);
        for (state, status) in &states {
            let read = updates_page::Message::Status(Box::new(Ok(status.clone())));
            let _ = app.update(Message::Updates(read));
            fits_check::look(wrong, &app, SIZE, &format!("{tool:?}, {state}"));
        }
    }
}
