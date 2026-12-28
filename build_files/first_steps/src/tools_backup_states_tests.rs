// Protect your files in the states its copies can take, and the pages it
// opens in place of its own, for the test that lays them out
// (tools_fits_tests.rs)

use super::*;
use status::backup_files::Problem;

fn page(view: View) -> Page {
    Page {
        family: preview().family,
        read: true,
        people: ["Marie", "Paul", "Léa", "Tom"]
            .map(|name| Person {
                login: name.to_lowercase(),
                name: name.to_owned(),
                picture: None,
            })
            .into(),
        sizes: Some(sizes("marie 48000000000\npaul 9000000000\ntom 3000000000")),
        view,
        ..Page::new()
    }
}

/// The set-up before and after a drive is plugged in, and Get files back
/// with more copies than it lists at first, a date picked
pub fn all() -> [(&'static str, Page); 3] {
    let drive = r#"{"type": "disk", "tran": "usb", "uuid": "1B2C-3D4E", "fstype": "exfat",
        "label": "SanDisk Extreme", "size": 1000204886016, "fsavail": 870000000000}"#;
    let set_up = |drives: &str| {
        let mut page = page(View::SetUp(form::Form::new(None)));
        let plugged = form::parse_drives(&format!(r#"{{"blockdevices": [{drives}]}}"#));
        let _ = page.form_update(form::Message::Drives(plugged));
        page
    };
    let mut get_back = restore::Restore::new("marie".to_owned());
    let days = (0..7).map(|day| format!("{} {day}aaa1111\n", now() - day * 86_400));
    get_back.copies = Some(Ok(copies(&days.collect::<String>())));
    let mut get_back = page(View::Restore(get_back));
    let _ = get_back.restore_update(restore::Message::Pick(1));
    [
        ("Backup, set up, no drive", set_up("")),
        ("Backup, set up", set_up(drive)),
        ("Backup, get files back", get_back),
    ]
}

/// The family's backup as it can stand, from the first copy to a drive that
/// does not work any more. None: not set up
pub fn families() -> Vec<(&'static str, Option<Family>)> {
    let family = |plugged, days, state: State| Family {
        state: State {
            size: 212_000_000_000,
            ..state
        },
        plugged,
        last: match days {
            None => None,
            Some(days) => Some((days, "18:02".to_owned())),
        },
        ..preview().family.expect("a backup set up")
    };
    let copying = State {
        copying: true,
        who: "marie".to_owned(),
        index: 1,
        count: 5,
        done: 31_000_000_000,
        total: 48_000_000_000,
        left: Some(2_400),
        ..State::default()
    };
    let checking = State {
        copying: true,
        checking: true,
        ..State::default()
    };
    let problem = |problem| State {
        problem: Some(problem),
        ..State::default()
    };
    let unread = State {
        unread: 12,
        ..State::default()
    };
    let little_room = State {
        free: Some(3_000_000_000),
        ..State::default()
    };
    let damaged = State {
        damaged: Some(1),
        ..State::default()
    };
    let all = [
        ("no copy yet", family(false, None, State::default())),
        ("the first copy", family(true, None, copying.clone())),
        ("a copy under way", family(true, Some(1), copying)),
        ("the copies being checked", family(true, Some(0), checking)),
        ("copied today", family(true, Some(0), State::default())),
        ("the drive away", family(false, Some(5), State::default())),
        ("too old", family(false, Some(23), State::default())),
        ("failed", family(true, Some(3), problem(Problem::Failed))),
        ("full", family(true, Some(3), problem(Problem::Full))),
        (
            "other copies",
            family(true, Some(3), problem(Problem::Other)),
        ),
        ("files missing", family(true, Some(1), unread)),
        ("almost full", family(true, Some(1), little_room)),
        ("damaged", family(true, Some(1), damaged)),
    ];
    std::iter::once(("not set up", None))
        .chain(all.map(|(what, family)| (what, Some(family))))
        .collect()
}

/// The page itself in each of them, then its settings unreadable, a copy
/// open in Files, and the Backups app's own copies
pub fn standing() -> Vec<(String, Page)> {
    let shown = |family| Page {
        family,
        ..page(View::Status)
    };
    let mut pages: Vec<(String, Page)> = families()
        .into_iter()
        .map(|(what, family)| (format!("Backup, {what}"), shown(family)))
        .collect();
    let lost = Page {
        lost: true,
        ..shown(None)
    };
    let elsewhere = Page {
        deja_dup: Some(Backup::Last(1)),
        ..shown(None)
    };
    let open = Page {
        open: Some(("marie".to_owned(), 1)),
        open_day: crate::when::day(12, 24).unwrap_or_default(),
        ..shown(preview().family)
    };
    pages.extend([
        ("Backup, settings unreadable".to_owned(), lost),
        ("Backup, the Backups app".to_owned(), elsewhere),
        ("Backup, a copy open".to_owned(), open),
    ]);
    pages
}
