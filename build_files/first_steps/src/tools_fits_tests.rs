// Control Center: what shows at its default size

use super::*;
use std::collections::BTreeSet;

/// The narrowest window, high enough for its page to fit whole
const NARROW: (f32, f32) = (520.0, 1400.0);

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
/// of the menu, then each tool's page, once read
#[test]
fn everything_fits() {
    fits_check::each_language("fits_tests::everything_fits", || {
        i18n::init(&i18n::TOOLS);
        know_the_computer();
        let mut app = opened_on(None);
        let mut wrong = fits_check::menu_pages(&mut app, SIZE.0, SIZE.1);
        // (Parental controls is an app of its own)
        for tool in Tool::ALL.into_iter().filter(|t| *t != Tool::Parental) {
            look_at(&mut wrong, &opened_on(Some(tool)), tool, "");
        }
        update_states(&mut wrong);
        computers(&mut wrong);
        essentials(&mut wrong);
        cleaning_up_and_repairing(&mut wrong);
        tiles(&mut wrong);
        opened_in_a_tool(&mut wrong);
        // The lists of Install apps
        let mut app = opened_on(Some(Tool::Apps));
        for (n, category) in apps::CATEGORIES.iter().enumerate() {
            let _ = app.update(Message::More(more::Message::ListOpen(Some(n))));
            fits_check::look(&mut wrong, &app, SIZE, category.title);
        }
        let nvidia = "an NVIDIA card";
        let (_, _, state) = more::states::pages()
            .into_iter()
            .find(|(_, what, _)| *what == nvidia)
            .expect("a computer with this card");
        let _ = app.update(Message::More(more::Message::State(state)));
        let games = more::Message::ListOpen(Some(apps::GAMES));
        let _ = app.update(Message::More(games));
        let what = format!("Games, {nvidia}");
        fits_check::look(&mut wrong, &app, SIZE, &what);
        wrong
    });
}

/// What's inside says the same whatever computer runs the tests: its model,
/// processor and memory are read once for the whole process
fn know_the_computer() {
    let host = sterenn_apps::host::Host::new("fits-hardware");
    host.write("/sys/class/dmi/id/sys_vendor", "LENOVO\n");
    host.write(
        "/sys/class/dmi/id/product_version",
        "ThinkPad X1 Carbon Gen 11\n",
    );
    let processors: String = (0..10)
        .map(|core| {
            format!(
                "processor : {core}\nmodel name : 13th Gen Intel(R) Core(TM) i7-1355U\n\
                physical id : 0\ncore id : {core}\n\n"
            )
        })
        .collect();
    host.write("/proc/cpuinfo", &processors);
    host.write("/proc/meminfo", "MemTotal: 32459012 kB\n");
    host.write("/sys/firmware/efi/efivars/none", "");
    let card = host.write("/sys/bus/pci/devices/0000:00:02.0/vendor", "0x8086\n");
    host.write("/sys/class/drm/card0/dev", "226:0\n");
    let link = host.path("/sys/class/drm/card0/device");
    std::os::unix::fs::symlink(card.parent().expect("the card"), link).expect("the card's link");
    host.program(
        "lspci",
        r#"echo '00:02.0 "VGA" "Intel Corporation" "Raptor Lake-P [Iris Xe Graphics]"'"#,
    );
    host.program("systemd-detect-virt", "echo none");
    let read = hardware::hardware();
    assert_eq!(read.model, "Lenovo ThinkPad X1 Carbon Gen 11");
    assert_eq!(read.gpus, ["Intel Iris Xe Graphics"]);
}

/// The window opened on a tool, or on the menu's first page, once all that
/// its pages show was read: a page not read yet is only its title
fn opened_on(tool: Option<Tool>) -> App {
    let start = tools_start::Start { tool, then: None };
    let (mut app, _) = App::init(Core::default(), start);
    let found = tools_remote::Found {
        installed: true,
        running: false,
    };
    app.backup = tools_backup::states::standing().remove(0).1;
    let (_, facts) = overview::states::facts().remove(0);
    for message in [
        updated(&update_statuses()[0].1),
        Message::Maintenance(maintenance::Message::State(housekeeping(0))),
        Message::More(more::Message::State(more::states::new())),
        Message::Remote(tools_remote::Message::Read(found)),
        Message::Overview(overview::Message::Facts(Box::new(facts))),
        Message::Overview(overview::Message::Firmware(Some(0))),
    ] {
        let _ = app.update(message);
    }
    for tool in Tool::ALL {
        assert!(app.ready(tool) && app.tile_read(tool), "{tool:?}");
    }
    app
}

/// What does not fit on a tool's page in the state `what`
fn look_at(wrong: &mut Vec<String>, app: &App, tool: Tool, what: &str) {
    let name = match what {
        "" => format!("{tool:?}"),
        _ => format!("{tool:?}, {what}"),
    };
    // (these are the menu's own pages: no way back above their title)
    match tool {
        Tool::Apps | Tool::Look | Tool::Advanced => {
            fits_check::look_first(wrong, app, SIZE, &name);
        }
        _ => fits_check::look(wrong, app, SIZE, &name),
    }
}

/// The disk space, the trash and the apps, `missing` of them removed
fn housekeeping(missing: usize) -> maintenance::State {
    maintenance::State {
        disk: Some(maintenance::Disk {
            total: 512_000_000_000,
            used: 298_000_000_000,
            free: 214_000_000_000,
        }),
        missing: vec!["org.example.App".to_owned(); missing],
        trash: 1_400_000_000,
        trash_auto: true,
        disk_warning: true,
        disk_usage_app: true,
        firmware_app: true,
    }
}

/// What one of the backup's states says once read
fn backup(what: &str) -> Message {
    let mut facts = overview::states::facts().into_iter();
    let (_, facts) = facts.find(|(name, _)| name == what).expect("the backup");
    Message::Overview(overview::Message::Facts(Box::new(facts)))
}

/// The pages that change with the computer, on each of them, and the row
/// that leads there
fn computers(wrong: &mut Vec<String>) {
    let mut cards = 0;
    for (tool, what, state) in more::states::pages() {
        let mut app = opened_on(Some(tool));
        let _ = app.update(Message::More(more::Message::State(state)));
        look_at(wrong, &app, tool, what);
        let section = Section::of(tool);
        if section.page().is_none() {
            let _ = app.update(Message::Section(section));
            let what = format!("{section:?}, {tool:?}, {what}");
            fits_check::look_first(wrong, &app, SIZE, &what);
        }
        let what = format!("Essentials, {tool:?}, {what}");
        cards += usize::from(essentials_card(wrong, app, &what));
    }
    assert!(cards > 2, "{cards} cards");
}

/// The card of The essentials, when the computer needs attention: alone, in a
/// narrow window, then with apps to put back. Whether there is one
fn essentials_card(wrong: &mut Vec<String>, mut app: App, what: &str) -> bool {
    for message in [
        backup("backup, copied today"),
        Message::Section(Section::Essentials),
    ] {
        let _ = app.update(message);
    }
    if app.alerts_of(|_| true).expect("all is read").is_empty() {
        return false;
    }
    fits_check::look_first(wrong, &app, SIZE, what);
    app.show_menu(false);
    app.tiles.fit(NARROW.0);
    fits_check::look_first(wrong, &app, NARROW, &format!("{what}, narrow"));
    app.show_menu(true);
    app.tiles.fit(SIZE.0);
    let removed = maintenance::Message::State(housekeeping(12));
    let _ = app.update(Message::Maintenance(removed));
    fits_check::look_first(wrong, &app, SIZE, &format!("{what}, apps removed"));
    true
}

/// The essentials, whatever the backup, the disk, the devices and the
/// children say, and Protect your files in the same states
fn essentials(wrong: &mut Vec<String>) {
    let mut app = opened_on(None);
    for (what, facts) in overview::states::facts() {
        let read = overview::Message::Facts(Box::new(facts));
        let _ = app.update(Message::Overview(read));
        fits_check::look_first(wrong, &app, SIZE, &format!("Essentials, {what}"));
    }
    let _ = app.update(Message::Overview(overview::Message::Firmware(Some(3))));
    fits_check::look_first(wrong, &app, SIZE, "Essentials, devices to update");
    let mut app = opened_on(Some(Tool::Backup));
    for (what, page) in tools_backup::states::standing() {
        app.backup = page;
        fits_check::look(wrong, &app, SIZE, &what);
    }
}

/// Free up space on an almost full disk and while it works, Repair with
/// apps to put back
fn cleaning_up_and_repairing(wrong: &mut Vec<String>) {
    use maintenance::Message as Do;
    let mut app = opened_on(Some(Tool::Space));
    let mut full = housekeeping(0);
    full.trash = 0;
    full.disk = Some(maintenance::Disk {
        total: 512_000_000_000,
        used: 489_000_000_000,
        free: 23_000_000_000,
    });
    let _ = app.update(Message::Maintenance(Do::State(full)));
    look_at(wrong, &app, Tool::Space, "almost full");
    let _ = app.update(Message::Maintenance(Do::State(housekeeping(0))));
    let _ = app.update(Message::Maintenance(Do::CleanUp));
    look_at(wrong, &app, Tool::Space, "cleaning up");
    for missing in [1, 3] {
        let mut app = opened_on(Some(Tool::Repair));
        let _ = app.update(Message::Maintenance(Do::State(housekeeping(missing))));
        let what = format!("{missing} missing");
        look_at(wrong, &app, Tool::Repair, &what);
        let _ = app.update(Message::Section(Section::Trouble));
        fits_check::look_first(wrong, &app, SIZE, &format!("Trouble, {what}"));
        let _ = app.update(Message::Section(Section::Essentials));
        fits_check::look_first(wrong, &app, SIZE, &format!("Essentials, {what}"));
    }
    let mut app = opened_on(Some(Tool::Repair));
    let _ = app.update(Message::Maintenance(Do::State(housekeeping(3))));
    let _ = app.update(Message::Maintenance(Do::Reinstall));
    look_at(wrong, &app, Tool::Repair, "putting back");
    // Help with this computer: RustDesk there or not, then open
    for (what, installed, running) in [("not installed", false, false), ("open", true, true)] {
        let mut app = opened_on(Some(Tool::RemoteHelp));
        let found = tools_remote::Found { installed, running };
        let _ = app.update(Message::Remote(tools_remote::Message::Read(found)));
        look_at(wrong, &app, Tool::RemoteHelp, what);
    }
}

/// The pages that a tool opens in place of its own: the backup's set-up and
/// Get files back, then "Another phone"
fn opened_in_a_tool(wrong: &mut Vec<String>) {
    let mut app = opened_on(Some(Tool::Backup));
    for (what, page) in tools_backup::states::all() {
        app.backup = page;
        fits_check::look(wrong, &app, SIZE, what);
    }
    let mut app = opened_on(Some(Tool::Phone));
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

/// What the card of the tiles says of each thing that needs attention, alone
/// (what to do) then with others (the next one)
fn tiles_card(wrong: &mut Vec<String>) {
    let firmware = |devices| Message::Overview(overview::Message::Firmware(Some(devices)));
    let computer = |state| Message::More(more::Message::State(state));
    let removed = |apps| Message::Maintenance(maintenance::Message::State(housekeeping(apps)));
    // (what is less urgent than most: a tablet, and an old backup)
    let tablet = || {
        let mut states = more::states::pages().into_iter();
        let unknown = states.find(|(tool, what, _)| *tool == Tool::Tablet && *what == "not known");
        computer(unknown.expect("a tablet").2)
    };
    let mut all: Vec<Vec<Message>> = Vec::new();
    for (_, facts) in overview::states::facts() {
        let facts = Message::Overview(overview::Message::Facts(Box::new(facts)));
        all.push(vec![facts, tablet(), firmware(2)]);
    }
    for (_, _, state) in more::states::pages() {
        all.push(vec![
            computer(state),
            backup("backup, too old"),
            firmware(2),
        ]);
    }
    for apps in [1, 12] {
        all.push(vec![removed(apps), tablet(), firmware(2)]);
    }
    for devices in [1, 12] {
        all.push(vec![firmware(devices), tablet()]);
    }
    for (_, status) in update_statuses() {
        all.push(vec![updated(&status), backup("backup, too old"), tablet()]);
        all.push(vec![updated(&status), tablet()]);
    }
    let mut said = BTreeSet::new();
    let mut looks = |app: &mut App| {
        let alerts = app.alerts_of(|_| true).expect("all is read");
        let Some(first) = alerts.first() else {
            return;
        };
        if !said.insert((first.title.clone(), alerts.len() > 1)) {
            return;
        }
        for size in [(1000.0, 693.0), NARROW] {
            app.tiles.fit(size.0);
            let mut found = Vec::new();
            let alone = if alerts.len() == 1 { "only " } else { "" };
            let what = format!("tiles, {alone}{}, {size:?}", first.title);
            fits_check::look_first(&mut found, app, size, &what);
            // (a tile has the room for two lines, and so has a narrow card)
            found.retain(|line| !line.contains(" takes 2 lines "));
            wrong.append(&mut found);
        }
    };
    for messages in all {
        let mut app = opened_on(None);
        for message in [backup("backup, copied today"), Message::Tiles(true)] {
            let _ = app.update(message);
        }
        let mut messages = messages.into_iter();
        let _ = app.update(messages.next().expect("what needs attention"));
        looks(&mut app);
        for message in messages {
            let _ = app.update(message);
        }
        looks(&mut app);
    }
    let count = |others: bool| said.iter().filter(|(_, with)| *with == others).count();
    assert!(count(false) > 15 && count(true) > 15, "{said:#?}");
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
        for (width, height) in [SIZE, (1000.0, 693.0), NARROW] {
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
    tiles_card(wrong);
    let _ = app.update(Message::Tiles(false));
    assert!(new().nav_model().is_some());
}

/// What Update reads, up to date first, then the states it can take
fn update_statuses() -> Vec<(&'static str, updates_status::Status)> {
    use crate::updates_checked::{Checked, Ended, Health};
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
    let checked = Checked {
        month: 12,
        day: 5,
        time: "14:05".to_owned(),
        days_ago: 12,
    };
    vec![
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
            "set aside by hand",
            Status {
                held: Some(newer.version.clone()),
                previous: Some(newer),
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
            "not checked yet",
            Status {
                health: Health::NotYet,
                ..usual.clone()
            },
        ),
        (
            "not checked lately",
            Status {
                health: Health::NotRecently(checked),
                ..usual.clone()
            },
        ),
        (
            "automatic updates off",
            Status {
                health: Health::Off(None),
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
    ]
}

/// Update read again
fn updated(status: &updates_status::Status) -> Message {
    let read = updates_page::Message::Status(Box::new(Ok(status.clone())));
    Message::Updates(read)
}

/// Update, Go back and the first page in the states they can take
fn update_states(wrong: &mut Vec<String>) {
    for tool in [None, Some(Tool::Update), Some(Tool::Rollback)] {
        let mut app = opened_on(tool);
        for (state, status) in &update_statuses() {
            let _ = app.update(updated(status));
            let what = format!("{tool:?}, {state}");
            match tool {
                None => fits_check::look_first(wrong, &app, SIZE, &what),
                Some(_) => fits_check::look(wrong, &app, SIZE, &what),
            }
        }
    }
}
