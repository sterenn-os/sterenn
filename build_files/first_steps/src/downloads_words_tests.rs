// What the list says of each line, in each state, and when files arrived.
// Checked in English (no session language): the other languages come from
// the same code.

use super::*;
use crate::Message;
use crate::downloads_client::{Known, Page, Snapshot, Sort};
use cosmic::app::Core;
use serde_json::json;
use std::path::Path;
use sterenn_apps::downloads_list::Video;
use sterenn_apps::downloads_torrent_list::Torrent;
use sterenn_apps::i18n::language;
use sterenn_apps::toasts::Toasts;

const FIREFOX: &str = "org.mozilla.firefox";

/// The window, showing these lines, with `free` bytes left on the disk
fn window(items: Vec<Item>, free: u64) -> App {
    let mut snapshot = Snapshot::read(&json!({ "free": free }), &mut Known::new());
    snapshot.lines = items
        .into_iter()
        .map(|item| Line {
            item,
            gone: false,
            thumbnail: None,
        })
        .collect();
    App {
        core: Core::default(),
        nav: crate::menu(),
        page: Page::All,
        query: String::new(),
        sort: Sort::Newest,
        snapshot: Some(snapshot),
        lost: false,
        lost_card: None,
        menu: None,
        menu_at: 0,
        details: None,
        technical: false,
        dialog: None,
        toasts: Toasts::new(Message::CloseToast),
        cards: Vec::new(),
        offset: 0,
        width: 1000.0,
        torrent_files: None,
        connecting: Vec::new(),
        folder_refused: false,
        add_folder: None,
    }
}

fn line(id: u64, state: State, edit: impl FnOnce(&mut Item)) -> Item {
    let folder = Path::new("/home/lea/Downloads");
    let mut item = Item::new(id, "https://example.org/file.iso", folder, 0);
    item.state = state;
    edit(&mut item);
    item
}

fn video() -> Option<Video> {
    Some(Video::default())
}

fn torrent(sources: u32) -> Option<Torrent> {
    Some(Torrent {
        hash: "c9e15763f722f23e98a29decdfae341b98d53056".into(),
        sources,
        ..Torrent::default()
    })
}

/// The words in English (in another session language, only that there are
/// some)
fn check(said: &str, english: &str) {
    if sterenn_core::host::in_english(language()) {
        assert_eq!(said, english);
    } else {
        assert!(!said.is_empty());
    }
}

#[test]
fn what_each_line_says() {
    let app = window(
        vec![
            line(1, State::Running, |item| {
                item.size = Some(2_000_000);
                item.got = 500_000;
                item.speed = 100_000;
                item.left = Some(15);
            }),
            line(2, State::Running, |item| item.size = Some(4_000_000)),
            line(3, State::Running, |item| {
                item.torrent = torrent(3);
                item.got = 100;
                item.speed = 10;
                item.left = Some(7_200);
            }),
            line(4, State::Running, |item| {
                item.mirror = true;
                item.browser = FIREFOX.into();
                item.got = 1_000;
            }),
            line(5, State::Waiting, |item| item.size = Some(4_000_000)),
            line(6, State::Waiting, |item| item.video = video()),
            line(7, State::Running, |item| item.video = video()),
            line(8, State::Offline, |_| {}),
            line(9, State::Paused, |item| {
                item.mirror = true;
                item.browser = FIREFOX.into();
            }),
            line(10, State::Paused, |item| item.size = Some(1_000)),
            line(11, State::Expired, |_| {}),
            line(12, State::Full, |item| item.size = Some(1_000_000_000)),
            line(13, State::Failed, |item| {
                item.torrent = torrent(0);
                item.problem = Problem::Off;
            }),
            line(14, State::Failed, |item| {
                item.video = video();
                item.problem = Problem::Missing;
            }),
            line(15, State::Failed, |item| item.problem = Problem::Missing),
            line(16, State::Done, |_| {}),
        ],
        900_000_000,
    );
    let says = |id: u64, english: &str, problem: bool| {
        let (said, shown_as_problem) = stands(&app, app.line(id).unwrap());
        check(&said, english);
        assert_eq!(shown_as_problem, problem, "line {id}");
    };
    says(
        1,
        "25% · 500\u{a0}kB of 2.0\u{a0}MB · about 1 min left",
        false,
    );
    says(2, "4.0\u{a0}MB · Starting…", false);
    // A torrent: the computers sending it pieces too
    says(3, "100\u{a0}B · about 2 h left · 3 sources", false);
    // A browser's own download
    says(4, "Via Firefox · 1.0\u{a0}kB", false);
    says(5, "4.0\u{a0}MB · Waiting for its turn.", false);
    // Two large files already on their way (the torrent and the video)
    says(
        6,
        "Waiting for its turn: two large files download at a time.",
        false,
    );
    says(
        8,
        "Waiting for the connection. It resumes by itself.",
        false,
    );
    // Only its browser can resume it, and it is not open
    says(9, "Via Firefox · Open Firefox to resume it.", false);
    says(10, "1.0\u{a0}kB · Paused", false);
    says(
        11,
        "This link has expired. Paste a new link from its site: it resumes from here.",
        true,
    );
    // What it still needs, with the room the engine keeps free
    says(
        12,
        "Not enough room on this computer: 300\u{a0}MB missing.",
        true,
    );
    says(
        13,
        "Torrents are turned off for your account. A parent can turn them on in Parental controls.",
        true,
    );
    says(14, "This video is no longer on its site.", true);
    says(15, "The site no longer has this file.", true);
    says(16, "", false);
}

#[test]
fn what_videos_and_torrents_are_doing() {
    let step = |state: State, kind: &str, word: &str| {
        line(1, state, |item| {
            item.step = word.into();
            item.wait = Some(90);
            if kind == "video" {
                item.video = video();
            } else {
                item.torrent = torrent(0);
            }
        })
    };
    let says = |item: Item, english: &str| {
        let app = window(vec![item], 0);
        let (said, problem) = stands(&app, &app.lines()[0]);
        check(&said, english);
        assert!(!problem);
    };
    says(
        step(State::Running, "video", list::step::LOOK),
        "Looking at the page…",
    );
    says(
        step(State::Running, "video", list::step::FINISH),
        "Finishing: picture and sound are put together…",
    );
    says(
        step(State::Running, "video", list::step::UPDATE),
        "This site changed its pages. The video tool is updated, then it starts again.",
    );
    says(
        step(State::Offline, "video", list::step::SLOW),
        "The site asks to slow down. It resumes by itself in 2 min.",
    );
    for (word, english) in [
        (torrent_step::LIST, "Looking for the list of files…"),
        (torrent_step::SOURCES, "Looking for sources…"),
        (
            torrent_step::NOSOURCE,
            "No source for now. It resumes by itself.",
        ),
        (torrent_step::CHECK, "Checking what is already here…"),
        (torrent_step::FINISH, "Finishing: the files are checked…"),
    ] {
        says(step(State::Running, "torrent", word), english);
    }
    // A step it does not know, or not running: as a file's line
    says(step(State::Running, "torrent", "other"), "Starting…");
    says(
        step(State::Waiting, "torrent", torrent_step::SOURCES),
        "Waiting for its turn.",
    );
    check(&sources(1), "1 source");
}

#[test]
fn why_a_line_failed() {
    let problems = [
        Problem::None,
        Problem::Missing,
        Problem::Denied,
        Problem::Page,
        Problem::Insecure,
        Problem::Server,
        Problem::Disk,
        Problem::Link,
        Problem::Other,
        Problem::Protected,
        Problem::SignIn,
        Problem::Live,
        Problem::Country,
        Problem::Adult,
        Problem::Off,
        Problem::Unreadable,
        Problem::NoVideo,
        Problem::NoSource,
        Problem::Torrent,
    ];
    for problem in problems {
        for video in [false, true] {
            assert!(!problem_words(problem, video).is_empty(), "{problem:?}");
        }
    }
    // A video's own words where a file's would not fit
    assert_ne!(
        problem_words(Problem::SignIn, true),
        problem_words(Problem::SignIn, false)
    );
    check(
        problem_words(Problem::Denied, false),
        "The site asks you to sign in: download it from your browser.",
    );
    check(
        problem_words(Problem::Other, false),
        "The download stopped. Try again.",
    );
    // A torrent turned off has its own words, the rest as a file's
    assert_ne!(
        torrent_problem_words(Problem::Off),
        problem_words(Problem::Off, false)
    );
    assert_eq!(
        torrent_problem_words(Problem::Disk),
        problem_words(Problem::Disk, false)
    );
}

#[test]
fn when_files_arrived() {
    let mut app = window(Vec::new(), 0);
    let now = list::now();
    let midnight = now - now % 86_400;
    // Under the Today heading: the time alone
    let time = |at: u64| format!("{:02}:{:02}", at % 86_400 / 3600, at % 3600 / 60);
    assert_eq!(moment(&app, midnight, true), "00:00");
    check(&moment(&app, midnight, false), "Today at 00:00");
    check(&arrived(&app, now), &format!("Today at {}", time(now)));
    let yesterday = midnight - 3_600;
    check(&moment(&app, yesterday, false), "Yesterday at 23:00");
    check(&checked(&app, yesterday), "checked yesterday at 23:00");
    check(
        &checked(&app, now),
        &format!("checked today at {}", time(now)),
    );
    // Searching: no headings, the day said
    app.query = "iso".into();
    check(&moment(&app, midnight, true), "Today at 00:00");
    // Long ago: its date (2025-12-14), with the year when it is another one
    let long_ago = 20_436 * 86_400 + 14 * 3_600 + 32 * 60;
    check(&moment(&app, long_ago, true), "December 14, 2025");
    check(&arrived(&app, long_ago), "December 14, 2025 · 14:32");
    check(&checked(&app, long_ago), "checked on December 14, 2025");
    let year = calendar::date_of(list::now() as i64 / 86_400).0;
    let march = calendar::day_number_of(year, 3, 1).unwrap();
    check(&date(&app, march), "March 1");
    // In the session's time zone
    app.offset = 3_600;
    check(&arrived(&app, long_ago), "December 14, 2025 · 15:32");
}

#[test]
fn versions() {
    assert_eq!(version_day("2026.12.14.235905"), Some(20_801));
    assert_eq!(version_day("1970.01.01"), Some(0));
    assert_eq!(version_day("2024.02.29"), Some(19_782));
    assert_eq!(version_day("nightly"), None);
    assert_eq!(version_day("2026.13.01"), None);
    if sterenn_core::host::in_english(language()) {
        assert_eq!(
            version_spoken("2026.12.14.235905").as_deref(),
            Some("December 14")
        );
    }
}

#[test]
fn dates() {
    if sterenn_core::host::in_english(language()) {
        assert_eq!(time_left(61), "about 2 min left");
        assert_eq!(percent(0.999), "99%");
        assert_eq!(length(3_150), "53 min");
        assert_eq!(length(3_900), "1 h 05 min");
        assert_eq!(length(7_200), "2 h");
        assert_eq!(best_name(2160), "Best available (4K)");
    }
    check(&length(12), "12 s");
    check(&best_name(1440), "Best available (1440p)");
    for (quality, english) in [
        ("best", "Best available"),
        ("1080", "Full HD (1080p)"),
        ("720", "HD (720p)"),
        ("480", "Light (480p)"),
        ("sound", "Sound only"),
    ] {
        check(quality_name(quality), english);
    }
}
