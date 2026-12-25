// Parental controls' tests: the names of a child's tabs, the choices of
// More time and what to type instead of a time fit their room in every
// language

use super::*;
use crate::text_width::{catalogs, in_catalog, width};

/// Each tab of a child's page fits once chosen: the page is 640 px wide,
/// five tabs share it, and a tab keeps 2 px on each side, the 16 px mark
/// and 4 px after it. The chosen name is semibold, a little wider than the
/// table's regular letters. A new tab goes in this list, and its name
/// needs a short form in each language.
#[test]
fn tab_names_fit() {
    const NAMES: [&str; 5] = ["Screen time", "Bedtime", "Apps", "Internet", "History"];
    const ROOM: f32 = 640.0 / NAMES.len() as f32 - 2.0 * 2.0 - 16.0 - 4.0;
    let mut too_long = Vec::new();
    for (lang, catalog) in &catalogs("po/parental") {
        for name in NAMES {
            let shown = in_catalog(catalog, name);
            let px = width(shown, 14.0) * 1.05;
            if px > ROOM {
                too_long.push(format!("{lang}: {shown} ({px:.0} px of {ROOM:.0})"));
            }
        }
    }
    assert!(
        too_long.is_empty(),
        "tab names cut:\n{}",
        too_long.join("\n")
    );
}

/// The amounts of More time and "No limit", each as wide as its words
/// and 16 px on each side, fit on one line of the window's 460 px of
/// content, less its 24 px on each side and 8 px to spare
#[test]
fn more_time_choices_fit() {
    const ROOM: f32 = 460.0 - 2.0 * 24.0 - 8.0;
    let mut too_long = Vec::new();
    for (lang, catalog) in &catalogs("po/parental") {
        let mut labels: Vec<String> = EXTRA_CHOICES
            .iter()
            .map(|minutes| match (minutes / 60, minutes % 60) {
                (0, m) => in_catalog(catalog, "{m} min").replace("{m}", &m.to_string()),
                (h, 0) => in_catalog(catalog, "{h} h").replace("{h}", &h.to_string()),
                _ => panic!("an amount of more time in hours and minutes: {minutes}"),
            })
            .collect();
        labels.push(in_catalog(catalog, "No limit").to_owned());
        let px: f32 = labels.iter().map(|label| width(label, 14.0) + 32.0).sum();
        if px > ROOM {
            too_long.push(format!(
                "{lang}: {} ({px:.0} px of {ROOM:.0})",
                labels.join(" · ")
            ));
        }
    }
    assert!(
        too_long.is_empty(),
        "More time cut:\n{}",
        too_long.join("\n")
    );
}

/// What to type instead of a time that could not be read fits on one line
/// under the time's field and its buttons (parental_view.rs, error_room)
#[test]
fn time_errors_fit() {
    let mut too_long = Vec::new();
    for (lang, catalog) in &catalogs("po/parental") {
        for text in ["For example 45 or 1:20.", "For example {}."] {
            let hour = if lang == "en" {
                "8:45\u{a0}PM"
            } else {
                "20:45"
            };
            let shown = in_catalog(catalog, text).replace("{}", hour);
            let px = width(&shown, sterenn_apps::style::CAPTION);
            if px > STEPPER_WIDTH {
                too_long.push(format!(
                    "{lang}: {shown} ({px:.0} px of {STEPPER_WIDTH:.0})"
                ));
            }
        }
    }
    assert!(
        too_long.is_empty(),
        "time errors cut:\n{}",
        too_long.join("\n")
    );
}

/// What a parent who is there can do fits in its room, at the bottom of the
/// child's window (about 5 % of each line is lost where it breaks)
#[test]
fn the_note_for_a_parent_fits_in_its_room() {
    let room = parental_ask::HERE_LINES * (SMALL.0 - 55.0) * 0.95;
    let mut too_long = Vec::new();
    for (lang, catalog) in &catalogs("po/parental") {
        for text in parental_ask::TEXTS {
            let shown = in_catalog(catalog, text);
            let px = width(shown, sterenn_apps::style::CAPTION);
            if text.starts_with("Is a parent here?") && px > room {
                too_long.push(format!("{lang}: {shown} ({px:.0} px of {room:.0})"));
            }
        }
    }
    assert!(too_long.is_empty(), "too long:\n{}", too_long.join("\n"));
}

fn parent(family: bool, add: bool, checkup: bool) -> Mode {
    Mode::Parent {
        user: None,
        tab: None,
        family,
        add,
        checkup,
        apps: false,
    }
}

/// At the default size, in every language. On a computer with no child yet:
/// the home page, who uses the computer, adding a child, the check-up and
/// the linked computers. With a family: the home page and a child's pages.
/// A child's More time and Ask a parent windows.
#[test]
fn everything_fits() {
    fits_check::each_language("tests::everything_fits", || {
        i18n::init(&i18n::PARENTAL);
        let mut wrong = Vec::new();
        let windows = [
            ("Home", parent(false, false, false), SIZE),
            ("Who uses this computer", parent(true, false, false), SIZE),
            ("Add a child", parent(false, true, false), SIZE),
            ("Check-up", parent(false, false, true), SIZE),
            ("More time", Mode::MoreTime, SMALL),
        ];
        for (what, mode, size) in windows {
            let (mut app, _) = App::init(Core::default(), mode);
            app.accounts_read = true;
            fits_check::look(&mut wrong, &app, size, what);
        }
        let (mut app, _) = App::init(Core::default(), parent(false, false, false));
        app.accounts_read = true;
        app.page = Page::Links;
        app.linked.computers = ["Office", "Paul’s laptop"]
            .iter()
            .enumerate()
            .map(|(n, name)| parental_linked::Computer {
                id: format!("{n:016x}"),
                name: (*name).to_owned(),
                seen: None,
                delivered: None,
                // (the longest caption: unlinked on the other computer)
                refused: n == 1,
                newer: false,
            })
            .collect();
        fits_check::look(&mut wrong, &app, SIZE, "Linked computers");
        app.page = Page::Home;
        fits_check::look(&mut wrong, &app, SIZE, "Home, a link that broke");
        for computer in &mut app.linked.computers {
            (computer.refused, computer.newer) = (false, true);
        }
        app.page = Page::Links;
        fits_check::look(&mut wrong, &app, SIZE, "Linked computers, an update to do");
        app.linked.computers.truncate(1);
        app.page = Page::Home;
        fits_check::look(&mut wrong, &app, SIZE, "Home, an update to do");
        app.link_dialogs(|app, what| {
            fits_check::look(&mut wrong, app, SIZE, &format!("Link a computer, {what}"));
        });
        // A family: two parents and three children, a request waiting or not
        let account = |(user, admin): (&str, bool)| Account {
            user: user.to_lowercase(),
            name: user.to_owned(),
            admin,
            rules: (!admin).then(Rules::default),
            damaged: false,
            usage: Usage::default(),
            extra: Vec::new(),
            requests: parental_requests::Requests::default(),
            avatar: None,
            missions: Default::default(),
        };
        let (mut app, _) = App::init(Core::default(), parent(false, false, false));
        app.accounts_read = true;
        app.accounts = [
            ("Marie", true),
            ("Paul", true),
            ("Léa", false),
            ("Tom", false),
            ("Nina", false),
        ]
        .map(account)
        .to_vec();
        app.now = Now::parse("2026-12-17 16 00 4 1797523200");
        app.apps = Some(Vec::new());
        app.facts = Some(parental_checkup::Facts::all_wrong("paul", "léa"));
        let family = app.accounts.clone();
        fits_check::look(&mut wrong, &app, SIZE, "Home, three children");
        // Two and an adult on a standard account (from four children on, the
        // page scrolls)
        app.accounts.truncate(4);
        app.accounts[1].admin = false;
        app.accounts[1].rules = None;
        fits_check::look(&mut wrong, &app, SIZE, "Home, another adult");
        app.accounts = family;
        app.page = Page::Family;
        fits_check::look(&mut wrong, &app, SIZE, "The family");
        app.page = Page::Child("léa".to_owned());
        let tabs: Vec<_> = app.tabs.iter().collect();
        for tab in tabs {
            app.tabs.activate(tab);
            let what = format!("A child's page, {:?}", app.tabs.active_data::<Tab>());
            fits_check::look(&mut wrong, &app, SIZE, &what);
        }
        app.page = Page::MoreTime("léa".to_owned());
        fits_check::look(&mut wrong, &app, SIZE, "More time for a child");
        // The check-up of a child with everything to see to: the only one
        // that may scroll
        app.page = Page::Checkup;
        app.accounts.truncate(3);
        for account in app.accounts.iter_mut().filter(|account| !account.admin) {
            let date = Some(sterenn_core::parental_usage::Ahead {
                found: "2026-12-16".to_owned(),
                seconds: 7800,
            });
            account.damaged = true;
            account.usage.back = date.clone();
            account.usage.ahead = date;
        }
        let mut all_wrong = Vec::new();
        fits_check::look(&mut all_wrong, &app, SIZE, "Check-up, everything wrong");
        all_wrong.retain(|line| !line.contains("the page scrolls"));
        wrong.append(&mut all_wrong);
        for (kind, name) in [
            ("site", "example.com"),
            ("app", "org.example.App"),
            ("time", "30"),
        ] {
            let item = parental_requests::Item::new(kind, name).expect("a request");
            let (app, _) = App::init(Core::default(), Mode::Ask(item));
            fits_check::look(&mut wrong, &app, SMALL, &format!("Ask a parent ({kind})"));
        }
        wrong
    });
}

/// Every page below the first one shows the way back above its title
#[test]
fn inner_pages_show_the_way_back() {
    let (mut app, _) = App::init(Core::default(), parent(false, false, false));
    let user = || "lea".to_owned();
    for page in [
        Page::Child(user()),
        Page::MoreTime(user()),
        Page::Apps(user()),
        Page::SchoolApps(user()),
        Page::Sites(user(), parental_pages::SiteList::Blocked),
        Page::Checkup,
        Page::Links,
    ] {
        app.page = page;
        assert!(app.page_above().is_some(), "{:?}", app.page);
    }
    app.page = Page::Home;
    assert!(app.page_above().is_none());
}
