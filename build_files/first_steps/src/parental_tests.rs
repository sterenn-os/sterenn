// Parental controls' tests: the names of a child's tabs, the choices of
// More time and what to type instead of a time fit their room in every
// language

use super::*;
use crate::text_width::{catalogs, in_catalog, width};

#[path = "parental_child_tests.rs"]
mod child_tests;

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
/// child's window (about 5% of each line is lost where it breaks)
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

/// What does not fit on a page below the first one. On another account than
/// an administrator's, each is the first one until a parent unlocks it
fn look(wrong: &mut Vec<String>, app: &App, size: (f32, f32), what: &str) {
    if app.locked() {
        fits_check::look_first(wrong, app, size, what);
    } else {
        fits_check::look(wrong, app, size, what);
    }
}

/// The same as narrow as the window gets
fn look_narrow(wrong: &mut Vec<String>, app: &App, what: &str) {
    look(wrong, app, SIZE, what);
    look(wrong, app, NARROW, &format!("{what}, as narrow as it gets"));
}

/// The same, and in the room that a 1080p screen leaves the window
fn look_smaller(wrong: &mut Vec<String>, app: &App, what: &str) {
    look_narrow(wrong, app, what);
    look(wrong, app, LOW, &format!("{what}, on a 1080p screen"));
}

fn account((user, admin): (&str, bool)) -> Account {
    Account {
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
    }
}

/// At the default size, in every language. On a computer with no child yet:
/// the home page, who uses the computer, adding a child, the check-up and
/// the linked computers. With a family: the home page and a child's pages.
/// A child's More time and Ask a parent windows (parental_child_tests.rs).
#[test]
fn everything_fits() {
    fits_check::each_language("tests::everything_fits", || {
        i18n::init(&i18n::PARENTAL);
        let mut wrong = Vec::new();
        let window = |mode| {
            let (mut app, _) = App::init(Core::default(), mode);
            app.accounts_read = true;
            app
        };
        let home = window(parent(false, false, false));
        fits_check::look_first(&mut wrong, &home, SIZE, "Home");
        let family = window(parent(true, false, false));
        fits_check::look_first(&mut wrong, &family, SIZE, "Who uses this computer");
        let checkup = window(parent(false, false, true));
        look(&mut wrong, &checkup, SIZE, "Check-up");
        // A child's own window: its account is the session's
        let child = |mode| {
            let mut app = window(mode);
            app.accounts = vec![Account {
                user: session_user(),
                ..account(("Maximilian", false))
            }];
            app
        };
        child_tests::more_time(child(Mode::MoreTime), |app, what| {
            fits_check::look_first(&mut wrong, app, SMALL, &what);
        });
        add_a_child(&mut wrong, home);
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
        look(&mut wrong, &app, SIZE, "Linked computers");
        app.page = Page::Home;
        fits_check::look_first(&mut wrong, &app, SIZE, "Home, a link that broke");
        for computer in &mut app.linked.computers {
            (computer.refused, computer.newer) = (false, true);
        }
        app.page = Page::Links;
        look(&mut wrong, &app, SIZE, "Linked computers, an update to do");
        app.linked.computers.truncate(1);
        app.page = Page::Home;
        fits_check::look_first(&mut wrong, &app, SIZE, "Home, an update to do");
        app.link_dialogs(|app, what| {
            fits_check::look_first(&mut wrong, app, SIZE, &format!("Link a computer, {what}"));
        });
        // A family: two parents and three children, a request waiting or not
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
        fits_check::look_first(&mut wrong, &app, SIZE, "Home, three children");
        // A request takes the place of the check-up, whose button goes to
        // the header, before the "?"
        app.accounts[2].requests.waiting = vec![parental_requests::Asked {
            id: "1".to_owned(),
            unix: 1_797_523_000,
            day: "2026-12-17".to_owned(),
            item: parental_requests::Item::new("site", "example.com").expect("a request"),
        }];
        assert!(app.request_card().is_some() && app.checkup_button().is_some());
        fits_check::look_first(&mut wrong, &app, SIZE, "Home, a request");
        app.accounts[2].requests.waiting.clear();
        // Two and an adult on a standard account (from four children on, the
        // page scrolls)
        app.accounts.truncate(4);
        app.accounts[1].admin = false;
        app.accounts[1].rules = None;
        fits_check::look_first(&mut wrong, &app, SIZE, "Home, another adult");
        app.accounts = family;
        app.page = Page::Family;
        fits_check::look_first(&mut wrong, &app, SIZE, "The family");
        app.page = Page::Child("léa".to_owned());
        let tabs: Vec<_> = app.tabs.iter().collect();
        for tab in tabs {
            app.tabs.activate(tab);
            let what = format!("A child's page, {:?}", app.tabs.active_data::<Tab>());
            look_smaller(&mut wrong, &app, &what);
        }
        // (the tab is still History)
        let apps = ["org.mozilla.firefox", "org.kde.gcompris", "org.kde.krita"];
        app.accounts[2].usage.today = day_of_use(&apps);
        app.history.show_week();
        look_smaller(&mut wrong, &app, "A child's page, a week in three apps");
        // The browsers' VPNs allowed, and a browser whose VPN cannot be
        // blocked in the list of apps
        app.accounts[2].rules.as_mut().expect("rules").browser_vpns = true;
        let last = app.tabs.active();
        let internet = app
            .tabs
            .iter()
            .find(|tab| matches!(app.tabs.data::<Tab>(*tab), Some(Tab::Internet)));
        app.tabs.activate(internet.expect("a tab"));
        look(&mut wrong, &app, SIZE, "A child's page, VPNs allowed");
        app.accounts[2].rules.as_mut().expect("rules").browser_vpns = false;
        app.tabs.activate(last);
        app.apps = Some(vec![browser("com.opera.Opera", "Opera")]);
        app.page = Page::Apps("léa".to_owned());
        look(&mut wrong, &app, SIZE, "A child's apps, a browser");
        app.apps = Some(Vec::new());
        app.page = Page::MoreTime("léa".to_owned());
        fits_check::look_first(&mut wrong, &app, SIZE, "More time for a child");
        // Each list of sites, then one that takes no more (it scrolls)
        let site = |n: usize| format!("site{n}.example");
        let rules = app.accounts[2].rules.as_mut().expect("rules");
        for list in SITE_LISTS {
            parental_site_lists::list_mut(rules, list).insert(site(0));
        }
        app.refused = vec![(site(1), tr("today, {}").replace("{}", "16:42"))];
        for list in SITE_LISTS {
            app.page = Page::Sites("léa".to_owned(), list);
            look(
                &mut wrong,
                &app,
                SIZE,
                &format!("A child's sites, {list:?}"),
            );
        }
        let rules = app.accounts[2].rules.as_mut().expect("rules");
        rules.allowed_sites = (0..parental_sites::MAX_SITES).map(site).collect();
        app.page = Page::Sites("léa".to_owned(), SiteList::Allowed);
        let mut full = Vec::new();
        look(&mut full, &app, SIZE, "A child's sites, no room for more");
        full.retain(|line| !line.contains("the page scrolls"));
        wrong.append(&mut full);
        // The check-up of a child with everything to see to: it may scroll
        // too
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
        look(&mut all_wrong, &app, SIZE, "Check-up, everything wrong");
        all_wrong.retain(|line| !line.contains("the page scrolls"));
        wrong.append(&mut all_wrong);
        child_tests::requests(
            |item| child(Mode::Ask(item)),
            |app, what| fits_check::look_first(&mut wrong, app, SMALL, &what),
        );
        wrong
    });
}

const LOW: (f32, f32) = (SIZE.0, 693.0);

const SITE_LISTS: [SiteList; 4] = [
    SiteList::Blocked,
    SiteList::Exceptions,
    SiteList::Allowed,
    SiteList::School,
];

/// An hour in each of `apps`, and one on the desktop
fn day_of_use(apps: &[&str]) -> sterenn_core::parental_usage::Day {
    let mut day = sterenn_core::parental_usage::Day {
        date: "2026-12-17".to_owned(),
        seconds: 3600 * (apps.len() as u64 + 1),
        ..Default::default()
    };
    for app in apps {
        day.add_app(app, 3600);
    }
    day
}

/// An application of the list, by its id and name alone
fn browser(id: &str, name: &str) -> parental_apps::App {
    parental_apps::App {
        id: id.to_owned(),
        name: name.to_owned(),
        comment: String::new(),
        icon: String::new(),
        flatpak: None,
        program: None,
        categories: Vec::new(),
    }
}

/// Both steps of "Add a child account", with every picture of Sterenn OS and
/// one of the usual apps installed
fn add_a_child(wrong: &mut Vec<String>, mut app: App) {
    let _ = app.show_add();
    let pictures: Vec<PathBuf> = (0..22).map(|n| format!("{n}.png").into()).collect();
    app.faces = style::waiting_pictures(&pictures);
    look_smaller(wrong, &app, "Add a child, step 1");
    app.name = "Maximilian".to_owned();
    app.apps = Some(vec![browser("org.mozilla.firefox", "Firefox")]);
    app.add_rules = true;
    look_narrow(wrong, &app, "Add a child, step 2");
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
        Page::Add,
    ] {
        app.page = page;
        assert!(app.page_above().is_some(), "{:?}", app.page);
    }
    app.page = Page::Home;
    assert!(app.page_above().is_none());
}

/// The accounts can be read before a change is saved, and come after it (just
/// after a child is added, on a slow computer): the change stays
#[test]
fn a_change_outlives_the_accounts_read_before_it() {
    let (mut app, _) = App::init(Core::default(), parent(false, false, false));
    let read = |app: &mut App, since, rules: &Rules| {
        let accounts = ["lea", "tom"].map(|user| Account {
            user: user.to_owned(),
            rules: Some(rules.clone()),
            ..account((user, false))
        });
        let _ = app.update(Message::Loaded(since, accounts.into(), Box::default()));
    };
    let ends = |app: &App| {
        ["lea", "tom"].map(|user| {
            app.account(user)
                .unwrap()
                .rules
                .as_ref()
                .unwrap()
                .limit_end()
        })
    };
    let saves = |app: &mut App, user: &str, rules: &Rules, result| {
        let _ = app.update(Message::Saved(user.to_owned(), rules.clone(), result));
    };
    let first = Rules::default();
    let warned = Rules {
        warn_only: true,
        ..Rules::default()
    };
    let (before, warn, close) = (Instant::now(), LimitEnd::Warn, LimitEnd::Close);
    read(&mut app, before, &first);
    app.page = Page::Child("tom".to_owned());
    let _ = app.update(Message::LimitEnd(warn));
    // Not saved yet, then saved. Another child changed meanwhile is next
    read(&mut app, before, &first);
    assert_eq!(ends(&app), [close, warn]);
    app.page = Page::Child("lea".to_owned());
    let _ = app.update(Message::LimitEnd(warn));
    saves(&mut app, "tom", &warned, Some(Ok(Vec::new())));
    assert!(app.saving, "Lea's rules are saved next");
    read(&mut app, before, &first);
    assert_eq!(ends(&app), [warn, warn]);
    saves(&mut app, "lea", &warned, Some(Ok(Vec::new())));
    assert!(!app.saving);
    read(&mut app, before, &first);
    assert_eq!(ends(&app), [warn, warn]);
    // Another child's that is not saved changes nothing to it
    app.page = Page::Child("tom".to_owned());
    let _ = app.update(Message::LimitEnd(close));
    saves(&mut app, "tom", &first, None);
    read(&mut app, before, &first);
    assert_eq!(ends(&app), [warn, close]);
    app.page = Page::Child("lea".to_owned());
    // Read since: what another parent changed shows
    read(&mut app, Instant::now(), &first);
    assert_eq!(ends(&app), [close, close]);
    // Refused (no password): what is on the disk shows, before it is read
    let _ = app.update(Message::LimitEnd(warn));
    saves(&mut app, "lea", &warned, None);
    assert_eq!(app.account("lea").unwrap().rules, Rules::load("lea"));
    read(&mut app, before, &first);
    assert_eq!(ends(&app), [close, close]);
    assert!(!app.saving);
    // Not saved while another change waits: "Try again" saves the last one
    let _ = app.update(Message::LimitEnd(warn));
    let _ = app.update(Message::LimitEnd(close));
    let full = failure::Failure {
        cause: failure::Cause::Other,
        details: String::new(),
    };
    saves(&mut app, "lea", &warned, Some(Err(full)));
    let card = app.card.as_ref().expect("a failure");
    assert!(
        matches!(&card.job, Retry::Save(user, change) if user == "lea" && change.rules == first)
    );
}

/// Each change goes with the rules it was made from: the helper then keeps
/// what another parent changed since
#[test]
fn a_change_says_what_it_was_made_from() {
    let (mut app, _) = App::init(Core::default(), parent(false, false, false));
    app.accounts = ["lea", "tom", "zoe"]
        .map(|user| Account {
            user: user.to_owned(),
            damaged: user == "zoe",
            rules: Some(Rules::default()),
            ..account((user, false))
        })
        .into();
    let first = Rules::default();
    let warned = Rules {
        warn_only: true,
        ..Rules::default()
    };
    let changes = |app: &mut App, user: &str, change: fn(&mut Rules)| {
        app.page = Page::Child(user.to_owned());
        let mut rules = app.shown_rules().expect("rules");
        change(&mut rules);
        let _ = app.update(Message::Rules(rules));
    };
    let from = |app: &App, user: &str| app.changed[user].from.clone();
    changes(&mut app, "tom", |rules| rules.warn_only = true);
    // Two that wait for Tom's count as one
    changes(&mut app, "lea", |rules| rules.warn_only = true);
    changes(&mut app, "lea", |rules| rules.web_filter = false);
    assert_eq!(from(&app, "lea"), Some(first.clone()));
    // Turned back while the first change is saved: from what that one
    changes(&mut app, "tom", |rules| rules.warn_only = false);
    // sent, not from what it found there: another parent's site is not taken
    // away
    let saved = |user: &str, rules| Message::Saved(user.to_owned(), rules, Some(Ok(Vec::new())));
    let merged = Rules {
        blocked_sites: ["other.example".to_owned()].into(),
        ..warned.clone()
    };
    let merged = Some(Ok(merged.to_json().into_bytes()));
    let _ = app.update(Message::Saved("tom".to_owned(), warned.clone(), merged));
    assert_eq!(from(&app, "tom"), Some(warned));
    assert!(app.changed["tom"].saved.is_none());
    // Damaged rules are no start: these take their place whole
    changes(&mut app, "zoe", |rules| rules.warn_only = true);
    assert_eq!(from(&app, "zoe"), None);
    // The window locked meanwhile: each is saved once
    app.accounts.clear();
    for user in ["lea", "tom", "zoe"] {
        let rules = app.changed[user].rules.clone();
        let _ = app.update(saved(user, rules));
    }
    assert!(!app.saving);
}

/// A site removed comes back with Undo, unless it never left the list or the
/// list has no more room
#[test]
fn undo_puts_back_what_was_removed() {
    let (mut app, _) = App::init(Core::default(), parent(false, false, false));
    let site = |n: usize| format!("site{n}.example");
    let with = |sites: std::ops::Range<usize>| {
        vec![Account {
            user: "tom".to_owned(),
            rules: Some(Rules {
                blocked_sites: sites.map(site).collect(),
                ..Rules::default()
            }),
            ..account(("Tom", false))
        }]
    };
    for (sites, saves) in [
        (1..3, true),
        (0..3, false),
        (1..parental_sites::MAX_SITES + 1, false),
    ] {
        app.accounts = with(sites);
        app.saving = false;
        let before = Before::Site(SiteList::Blocked, site(0));
        let _ = app.update(Message::Undo(
            widget::ToastId::default(),
            "tom".to_owned(),
            before,
        ));
        assert_eq!(app.saving, saves);
    }
    // The applications as they were already: no password for nothing
    app.saving = false;
    let apps = |ids: &[&str]| ids.iter().map(|id| (*id).to_owned()).collect();
    let before = Before::Apps(apps(&["org.example.App"]), true);
    let id = widget::ToastId::default();
    let _ = app.update(Message::Undo(id, "tom".to_owned(), before));
    assert!(!app.saving);
    // "Block all" undone: what another parent allowed since stays
    for account in &mut app.accounts {
        let rules = account.rules.as_mut().expect("rules");
        rules.allowed_apps = apps(&["org.example.Since"]);
    }
    let before = Before::Apps(apps(&["org.example.App"]), false);
    let _ = app.update(Message::Undo(id, "tom".to_owned(), before));
    let allowed = &app.changed["tom"].rules.allowed_apps;
    assert_eq!(*allowed, apps(&["org.example.App", "org.example.Since"]));
    app.saving = false;
    // A site is not one of them: their list keeps its groups
    app.accounts = with(1..3);
    app.page = Page::Apps("tom".to_owned());
    app.grouped = Some(["org.example.App".to_owned()].into());
    let before = Before::Site(SiteList::Blocked, site(0));
    let _ = app.update(Message::Undo(id, "tom".to_owned(), before));
    assert!(app.saving && app.grouped.is_some_and(|apps| apps.len() == 1));
}

/// As the build of the image checks (`--check`)
#[test]
fn every_text_is_translated() {
    assert!(i18n::check(&i18n::PARENTAL, &parental_texts::all()));
}
