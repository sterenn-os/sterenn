// overview.rs' tests: the web apps' names and captions, the words under
// each app of the lists, and the warnings of the card on The essentials, fit
// in every language. What the rows compare

use super::*;
use crate::i18n::tr_n;
use crate::text_width::{in_catalog, width};

/// The few words under each app of Install apps' lists (and the tour's,
/// the same texts) fit on one line in every language: the 640 px page
/// leaves 536 px beside the groups' names, for two columns 12 px apart.
/// In a column, the checkbox and the spaces around it take 25 px before
/// the words (caption size). Measured on the pages drawn.
#[test]
fn app_words_fit() {
    const ROOM: f32 = (536.0 - crate::apps::HEADING - 12.0) / 2.0 - 25.0;
    let mut too_long = Vec::new();
    for (lang, catalog) in &catalogs() {
        for (name, words) in crate::apps::WHAT {
            let shown = in_catalog(catalog, words);
            let px = width(shown, sterenn_apps::style::CAPTION);
            if px > ROOM {
                too_long.push(format!("{lang}: {name}: {shown} ({px:.0} px)"));
            }
        }
    }
    assert!(
        too_long.is_empty(),
        "app words on two lines:\n{}",
        too_long.join("\n")
    );
}

/// Every web app's name and caption fit on their one line in every
/// language: a tile is a third of the 640 px page, 12 px between tiles,
/// less its padding, its icon with the mark on its corner (38 px) and
/// 12 px after it: 131 px for the name (14 px, semibold) and the
/// caption
#[test]
fn web_app_texts_fit() {
    const ROOM: f32 = (640.0 - 2.0 * 12.0) / 3.0 - 2.0 * 12.0 - 38.0 - 12.0;
    let mut too_long = Vec::new();
    for (lang, catalog) in &catalogs() {
        for (name, _, caption) in crate::webapps::SITES {
            let px = width(name, 14.0) * 1.05;
            if px > ROOM {
                too_long.push(format!("{lang}: {name} ({px:.0} px)"));
            }
            let shown = in_catalog(catalog, caption);
            let px = width(shown, sterenn_apps::style::CAPTION);
            if px > ROOM {
                too_long.push(format!("{lang}: {shown} ({px:.0} px)"));
            }
        }
    }
    assert!(
        too_long.is_empty(),
        "web app texts cut:\n{}",
        too_long.join("\n")
    );
}

/// The kinds of apps' titles hold on one line of a tile at its narrowest,
/// in Control Center and in the tour, in every language
#[test]
fn tile_titles_fit() {
    use sterenn_apps::apps::{CATEGORIES, TILE_TITLE_ROOM, WEB_APPS_TITLE};
    let titles = CATEGORIES.iter().map(|category| category.title);
    let titles: Vec<&str> = titles.chain([WEB_APPS_TITLE]).collect();
    let mut cut = Vec::new();
    for folder in ["po/tools", "po"] {
        for (lang, catalog) in &crate::text_width::catalogs(folder) {
            for title in &titles {
                let shown = in_catalog(catalog, title);
                let px = width(shown, 14.0) * 1.05;
                if px > TILE_TITLE_ROOM {
                    cut.push(format!("{lang}: {shown} ({px:.0} px)"));
                }
            }
        }
    }
    assert!(cut.is_empty(), "longer than {TILE_TITLE_ROOM} px: {cut:#?}");
}

/// English, then the Tools catalogs (po/tools)
fn catalogs() -> Vec<(String, Vec<(String, String)>)> {
    crate::text_width::catalogs("po/tools")
}

/// A warning of the card on The essentials fits on its lines beside the
/// card's two buttons, in every language: its title (14 px, in bold, about 9%
/// wider), and its caption or the next warning's title (caption size). The
/// card is as wide as the page, 640 px. Its padding, symbol and spaces take
/// 88 px (96 for an offer, whose symbol is larger), a button its label (14 px
/// text) and 32 px, and 8 px between them. Only the tools of the other pages
/// warn there (their own rows say the others). A new warning goes in this
/// list, the most urgent first, with its button.
#[test]
fn alert_captions_fit() {
    let alerts = [
        ("NVIDIA’s driver waits for your OK", "", "See the driver"),
        (
            "Allow it once, then restart the computer.",
            "",
            "See the driver",
        ),
        ("A disk did not open at startup", "", "See the disks"),
        ("Other disks tells which one, and why.", "", "See the disks"),
        (
            "An app that comes with Sterenn OS was removed",
            "",
            "Repair",
        ),
        (
            "{} apps that come with Sterenn OS were removed",
            "12",
            "Repair",
        ),
        ("Repair puts them back in one click.", "", "Repair"),
        ("Repair puts it back in one click.", "", "Repair"),
        (
            "{} app that comes with Sterenn OS was removed",
            "1",
            "Repair",
        ),
        ("A drawing tablet is not recognized", "", "See the tablet"),
        ("OpenTabletDriver may know it.", "", "See the tablet"),
        ("NVIDIA’s own driver is available", "", "See the driver"),
        (
            "Faster for games and 3D. About 2 GB to download.",
            "",
            "See the driver",
        ),
    ];
    let offers = [
        "NVIDIA’s own driver is available",
        "Faster for games and 3D. About 2 GB to download.",
    ];
    // The warnings of The essentials' own tools: their rows say them, the
    // card does not
    let own_rows = [
        "The disk is almost full: {} free",
        "Free up space removes what is unused. Your files stay.",
        "This computer stays on the version you chose, without updates.",
        "Open Update to see why.",
    ];
    for text in crate::tools_status::TEXTS {
        assert!(
            alerts.iter().any(|(listed, ..)| listed == text) || own_rows.contains(text),
            "{text}: a new warning, to measure here"
        );
    }
    let mut too_long = Vec::new();
    for (lang, catalog) in &catalogs() {
        let button = |label: &str| width(in_catalog(catalog, label), 14.0) + 32.0;
        let said = |(text, value, _): (&str, &str, &str)| fill(in_catalog(catalog, text), value);
        for (rank, alert) in alerts.into_iter().enumerate() {
            let (text, _, label) = alert;
            let (around, leave) = if offers.contains(&text) {
                (96.0, "No thanks")
            } else {
                (88.0, "Later")
            };
            let room = 640.0 - around - button(label) - 8.0 - button(leave);
            let mut check = |shown: String, px: f32| {
                if px > room {
                    too_long.push(format!("{lang}: {shown} ({px:.0} px of {room:.0})"));
                }
            };
            let caption = |text: &str| width(text, sterenn_apps::style::CAPTION);
            let shown = said(alert);
            if text.ends_with('.') {
                check(shown.clone(), caption(&shown));
                continue;
            }
            check(shown.clone(), width(&shown, 14.0) * 1.09);
            for next in &alerts[rank..] {
                if next.2 != label && !next.0.ends_with('.') {
                    let also = fill(in_catalog(catalog, "Also: {}"), &said(*next));
                    check(also.clone(), caption(&also));
                }
            }
        }
    }
    assert!(
        too_long.is_empty(),
        "warnings cut:\n{}",
        too_long.join("\n")
    );
}

/// A page is drawn again after reading the facts only when a row would
/// say something else: not for the few bytes the disk gains or loses all
/// the time
#[test]
fn facts_compare_as_the_tiles_show_them() {
    let facts = |free: u64, backup: u64| Facts {
        backup: Some(Backup::Last(backup)),
        family: None,
        lost: false,
        disk: Some(Disk {
            total: 500_000_000_000,
            used: 500_000_000_000 - free,
            free,
        }),
        requests: 0,
    };
    assert_eq!(facts(120_000_000_000, 1), facts(120_000_004_096, 1));
    assert_ne!(facts(120_000_000_000, 1), facts(110_000_000_000, 1));
    assert_ne!(facts(120_000_000_000, 1), facts(120_000_000_000, 2));
    // Almost full: the row warns
    assert_ne!(facts(51_000_000_000, 1), facts(49_000_000_000, 1));
}

/// Protect your files' row warns when the drive holds no copies of the
/// backup, or when copies fail with the drive plugged in: the card on The
/// essentials then says what to do
#[test]
fn backup_row_warns_when_copies_fail() {
    use sterenn_apps::backup_status::{Config, State};
    let facts = |problem, plugged| Facts {
        backup: None,
        family: Some(Family {
            config: Config {
                disk: "1b2c-3d4e".to_owned(),
                name: "SanDisk".to_owned(),
                capacity: 64_000_000_000,
                left_out: Vec::new(),
                family: true,
                protected: true,
                computer: "marie-pc_3f9a1c".to_owned(),
            },
            state: State {
                problem,
                ..State::default()
            },
            plugged,
            last: Some((3, "18:02".to_owned())),
        }),
        lost: false,
        disk: None,
        requests: 0,
    };
    let warns = |facts: &Facts| matches!(backup_summary(facts), Summary::Warns(_));
    assert!(!warns(&facts(None, true)));
    assert!(!warns(&facts(Some(Problem::Failed), false)));
    assert!(warns(&facts(Some(Problem::Failed), true)));
    assert!(warns(&facts(Some(Problem::Other), false)));
    // Its settings unreadable: set up again, even with the Backups app's
    // own copy of this account
    let lost = Facts {
        backup: Some(Backup::Last(1)),
        family: None,
        lost: true,
        disk: None,
        requests: 0,
    };
    assert!(warns(&lost));
    // A child is told the same words, without being asked for anything
    assert_eq!(
        for_account(backup_summary(&lost), true),
        Summary::Says(tr("The backup’s settings could not be read.").to_owned())
    );
    assert_eq!(
        for_account(backup_summary(&lost), false),
        backup_summary(&lost)
    );
}

/// Update's row says what its page says: no "Up to date" when no check
/// went through lately, and the devices' updates only when the system
/// itself has nothing more urgent to say (the row's button opens them then)
#[test]
fn update_row_says_what_its_page_says() {
    use crate::updates_checked::Checked;
    let system = |health: Health, staged: Option<&str>| {
        Some(Ok(System {
            version: "45.20261203.2".to_owned(),
            staged: staged.map(str::to_owned),
            paused: false,
            went_back_from: None,
            health,
        }))
    };
    let checked = |days_ago| Checked {
        month: 12,
        day: 1,
        time: "04:02".to_owned(),
        days_ago,
    };
    let says = |text: &str| Summary::Says(text.to_owned());
    let (mut page, _) = Page::new();
    page.firmware = Some(Some(0));
    assert_eq!(
        page.update_summary(system(Health::Checked(checked(0)), None), false),
        says(tr("Up to date"))
    );
    assert_eq!(
        page.update_summary(system(Health::NotYet, None), false),
        says(tr("Not checked yet"))
    );
    assert_eq!(
        page.update_summary(system(Health::NotRecently(checked(9)), None), true),
        says(&fill(
            tr_n("Not checked for {} day", "Not checked for {} days", 9),
            "9"
        ))
    );
    // A device has an update: the row warns, whatever the last check
    page.firmware = Some(Some(1));
    let devices = Summary::Warns(tr("One device has an update.").to_owned());
    for health in [Health::Checked(checked(0)), Health::NotYet] {
        let system = system(health, None);
        assert_eq!(page.devices_waiting(system.as_ref()), Some(1));
        assert_eq!(page.update_summary(system, false), devices);
    }
    // The system first: a version that waits for its restart, updates off
    let staged = system(Health::Checked(checked(0)), Some("45.20261208.1"));
    assert_eq!(page.devices_waiting(staged.as_ref()), None);
    assert_eq!(
        page.update_summary(staged, false),
        says(tr("Ready at the next restart."))
    );
    let off = system(Health::Off(None), None);
    assert_eq!(page.devices_waiting(off.as_ref()), None);
    assert!(matches!(page.update_summary(off, false), Summary::Warns(_)));
    // A version that did not start here, before the devices and "Up to date"
    let went_back = Some(Ok(System {
        went_back_from: Some("45.20261208.1".to_owned()),
        ..system(Health::Checked(checked(0)), None).unwrap().unwrap()
    }));
    assert_eq!(page.devices_waiting(went_back.as_ref()), None);
    assert_eq!(
        page.update_summary(went_back, false),
        Summary::Warns(tr("A version did not start").to_owned())
    );
    // fwupd did not answer: nothing about the devices
    page.firmware = Some(None);
    assert_eq!(
        page.devices_waiting(system(Health::NotYet, None).as_ref()),
        None
    );
}
