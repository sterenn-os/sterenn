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
            let what = format!("{tool:?}");
            match tool {
                Tool::Apps | Tool::Look | Tool::Advanced => {
                    fits_check::look_first(&mut wrong, &app, SIZE, &what);
                }
                _ => fits_check::look(&mut wrong, &app, SIZE, &what),
            }
        }
        update_states(&mut wrong);
        tiles(&mut wrong);
        opened_in_a_tool(&mut wrong);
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

/// The pages that a tool opens in place of its own: the backup's set-up and
/// Get files back, then "Another phone"
fn opened_in_a_tool(wrong: &mut Vec<String>) {
    let on = |tool| tools_start::Start {
        tool: Some(tool),
        then: None,
    };
    let (mut app, _) = App::init(Core::default(), on(Tool::Backup));
    for (what, page) in tools_backup::states::all() {
        app.backup = page;
        fits_check::look(wrong, &app, SIZE, what);
    }
    let (mut app, _) = App::init(Core::default(), on(Tool::Phone));
    let _ = app.update(Message::Phone(tools_phone::Message::Add));
    assert!(app.phone.heading().is_some());
    fits_check::look(wrong, &app, SIZE, "Phone, another");
    // Found, linked, then away
    let phone = |pair, reachable, battery| phone_link::Phone {
        id: "a1".to_owned(),
        name: "Galaxy S24".to_owned(),
        reachable,
        pair,
        code: "8F3A21C7".to_owned(),
        battery,
        notifications: true,
    };
    for (what, phone) in [
        ("found", phone(phone_link::Pair::No, true, None)),
        ("asks", phone(phone_link::Pair::AskedByPhone, true, None)),
        ("linked", phone(phone_link::Pair::Linked, true, Some(100))),
        ("away", phone(phone_link::Pair::Linked, false, None)),
    ] {
        let state = phone_link::State {
            computer: "sterenn".to_owned(),
            phones: vec![phone],
        };
        let _ = app.update(Message::Phone(tools_phone::Message::Read(Ok(state))));
        // (a phone that asks shows a dialog)
        let look = match what {
            "asks" => fits_check::look_first,
            _ => fits_check::look,
        };
        look(wrong, &app, SIZE, &format!("Phone, {what}"));
    }
}

/// The page of tiles, in windows of several widths, then the pages it opens,
/// with their way back to it. The window opens on it from then on, until the
/// menu is chosen again.
fn tiles(wrong: &mut Vec<String>) {
    let new = || App::init(Core::default(), tools_start::Start::default()).0;
    let mut app = new();
    let _ = app.update(Message::Tiles(true));
    assert!(new().on_tiles() && new().nav_model().is_none());
    // All is well, then every tool that can needs attention
    for warns in [false, true] {
        app.kept.tiles = tools_menu::rows()
            .map(|tool| match tool {
                Tool::Parental | Tool::Help | Tool::Phone => (tool, Summary::Unknown),
                _ if warns => (tool, Summary::Warns(tr("Updates are paused").to_owned())),
                _ => (tool, Summary::Says(tr("Up to date").to_owned())),
            })
            .collect();
        for (width, height) in [SIZE, (1000.0, 693.0), (520.0, 1400.0)] {
            app.tiles.fit(width);
            let what = format!("tiles, {width} × {height}, warnings: {warns}");
            let mut found = Vec::new();
            fits_check::look_first(&mut found, &app, (width, height), &what);
            // (a tile has the room for two lines)
            found.retain(|line| !line.contains(" takes 2 lines "));
            wrong.append(&mut found);
        }
    }
    app.tiles.fit(SIZE.0);
    for section in SECTIONS {
        if section == Section::Essentials || !tools_account::section_offered(section) {
            continue;
        }
        let _ = app.update(Message::Section(section));
        assert!(!app.on_tiles());
        fits_check::look(wrong, &app, SIZE, &format!("under the tiles, {section:?}"));
        let _ = app.on_escape();
        assert!(app.on_tiles(), "{section:?}");
    }
    let _ = app.update(Message::Tiles(false));
    assert!(new().nav_model().is_some());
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
            let what = format!("{tool:?}, {state}");
            match tool {
                None => fits_check::look_first(wrong, &app, SIZE, &what),
                Some(_) => fits_check::look(wrong, &app, SIZE, &what),
            }
        }
    }
}
