// Downloads, used as a person does (use_check.rs), with an engine that says
// what it is told to

use super::*;
use cosmic::iced::keyboard::key::Named;
use press_check::nothing_goes_wrong;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use use_check::{Person, on_a_new_account};

#[path = "downloads_add_use_tests.rs"]
mod add;

const NEW: fn() -> Flags = || Flags {
    open: None,
    links: Vec::new(),
};

fn file(id: u64, name: &str, state: &str) -> Value {
    json!({
        "id": id, "link": format!("https://example.org/{name}"),
        "url": format!("https://example.org/{name}"), "name": name,
        "folder": "/home/lea/Downloads", "size": 2_700_000_000_u64,
        "got": 1_200_000_000_u64, "state": state, "mime": "", "added": 1_765_000_000,
        "ended": 1_765_003_600, "speed": 12_400_000, "left": 185, "resumable": true,
    })
}

/// An engine that has `items`. Each request changes them with `does`, which
/// gives the answer. Gives back the requests
fn engine(items: Value, does: fn(&Value, &mut Value) -> Value) -> Arc<Mutex<Vec<Value>>> {
    let says = json!({ "torrents": "on", "items": items });
    engine_that_says(says, move |request, says| does(request, &mut says["items"]))
}

/// The same with all that it says of itself: its settings, the video tool
fn engine_that_says(
    says: Value,
    does: impl Fn(&Value, &mut Value) -> Value + Send + Sync + 'static,
) -> Arc<Mutex<Vec<Value>>> {
    let does = Arc::new(does);
    let socket = list::socket_path();
    std::fs::create_dir_all(socket.parent().expect("its folder")).expect("its folder");
    let listener = UnixListener::bind(socket).expect("its socket");
    let asked: Arc<Mutex<Vec<Value>>> = Arc::default();
    let heard = Arc::clone(&asked);
    let mut said = json!({
        "place": { "downloads": "/home/lea/Downloads" },
        "free": 120_000_000_000_u64,
        "total": 500_000_000_000_u64,
        "items": [],
    });
    for (key, value) in says.as_object().expect("what it says") {
        said[key] = value.clone();
    }
    let said = Arc::new(Mutex::new(said));
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let (heard, said) = (Arc::clone(&heard), Arc::clone(&said));
            let does = Arc::clone(&does);
            std::thread::spawn(move || {
                let mut line = String::new();
                let _ = BufReader::new(&stream).read_line(&mut line);
                let request: Value = serde_json::from_str(&line).unwrap_or_default();
                if request["do"] != "watch" {
                    heard.lock().unwrap().push(request.clone());
                    use_check::answers_late(&format!("engine {}", request["do"]));
                    let answer = does(&request, &mut said.lock().unwrap());
                    let _ = writeln!(stream, "{answer}");
                    return;
                }
                let mut last = Value::Null;
                loop {
                    let now = said.lock().unwrap().clone();
                    if now != last && writeln!(stream, "{now}").is_err() {
                        return;
                    }
                    last = now;
                    std::thread::sleep(Duration::from_millis(5));
                }
            });
        }
    });
    asked
}

#[test]
fn everything_can_be_pressed() {
    let test = "use_tests::everything_can_be_pressed";
    let busy = |_: &_| {
        i18n::init(&i18n::DOWNLOADS);
        let items = json!([
            file(1, "lesson.mp4", "running"),
            file(2, "music.flac", "paused"),
            file(3, "photos.zip", "done"),
        ]);
        engine(items, |_, _| json!({ "ok": true }));
    };
    nothing_goes_wrong::<App>(test, SIZE, busy, NEW);
}

/// With no engine to answer
#[test]
fn everything_can_fail() {
    let test = "use_tests::everything_can_fail";
    nothing_goes_wrong::<App>(test, SIZE, |_| i18n::init(&i18n::DOWNLOADS), NEW);
}

#[test]
fn a_link_is_downloaded() {
    on_a_new_account("use_tests::a_link_is_downloaded", |host| {
        i18n::init(&i18n::DOWNLOADS);
        use_check::gives_all(host);
        let asked = engine(json!([]), |request, items| match request["do"].as_str() {
            Some("look") => json!({ "ok": true, "files": [{
                "link": request["links"][0], "name": "atlas.zip",
                "size": 2_700_000_000_u64, "mime": "application/zip", "problem": "",
            }]}),
            Some("add") => {
                *items = json!([file(1, "atlas.zip", "running")]);
                json!({ "ok": true, "ids": [1] })
            }
            Some("pause") => {
                *items = json!([file(1, "atlas.zip", "paused")]);
                json!({ "ok": true })
            }
            Some("resume") => {
                *items = json!([file(1, "atlas.zip", "running")]);
                json!({ "ok": true })
            }
            _ => json!({ "ok": true }),
        });
        let mut lea = Person::<App>::opens(NEW(), SIZE);
        lea.clicks("Add links…");
        lea.types("https://example.org/atlas.zip");
        lea.sees("Files: 1 · 2.7\u{a0}GB in all · 120\u{a0}GB free");
        lea.clicks("Download");
        lea.sees("atlas.zip");
        lea.clicks("Pause");
        lea.clicks("Resume");
        lea.sees("Pause");
        let asked = asked.lock().unwrap();
        let link = json!({ "do": "add", "links": ["https://example.org/atlas.zip"] });
        assert!(asked.contains(&link), "{asked:?}");
    });
}

/// The browsers' files come from the size picked, while they come here
#[test]
fn the_browsers_minimum_size_is_picked() {
    let test = "use_tests::the_browsers_minimum_size_is_picked";
    on_a_new_account(test, |host| {
        i18n::init(&i18n::DOWNLOADS);
        use_check::gives_all(host);
        let says = json!({
            "settings": { "take": true, "minimum": 100_000_000 },
            "browsers": [{ "id": "org.mozilla.firefox", "shown": true, "connected": true }],
        });
        let asked = engine_that_says(says, |request, says| {
            for (key, value) in request.as_object().expect("a request") {
                says["settings"][key] = value.clone();
            }
            json!({ "ok": true })
        });
        let mut lea = Person::<App>::opens(NEW(), SIZE);
        // (the menu is drawn by COSMIC, not here)
        lea.window.app.select(Page::Browsers);
        for (size, minimum) in [
            ("500\u{a0}MB", 500_000_000),
            ("1\u{a0}GB", 1_000_000_000),
            ("100\u{a0}MB", 100_000_000),
        ] {
            lea.clicks(size);
            let set = json!({ "do": "set", "minimum": minimum });
            lea.until(|_| asked.lock().unwrap().last() == Some(&set));
            lea.until(|lea| {
                let snapshot = lea.window.app.snapshot.as_ref();
                snapshot.is_some_and(|snapshot| snapshot.settings.minimum == minimum)
            });
        }
        let greyed = |lea: &mut Person<App>| {
            let mut all = lea.all_controls().into_iter();
            all.any(|control| control.words == "1\u{a0}GB" && control.disabled)
        };
        assert!(!greyed(&mut lea));
        assert!(lea.presses_named("Download large files here"));
        lea.until(greyed);
    });
}

/// A file leaves the list from its menu, then the message gives it back
#[test]
fn a_file_removed_comes_back() {
    let test = "use_tests::a_file_removed_comes_back";
    on_a_new_account(test, |host| {
        i18n::init(&i18n::DOWNLOADS);
        use_check::gives_all(host);
        let asked = engine(json!([file(1, "photos.zip", "done")]), |request, items| {
            match request["do"].as_str() {
                Some("forget") => *items = json!([]),
                Some("restore") => *items = json!([file(1, "photos.zip", "done")]),
                _ => {}
            }
            json!({ "ok": true })
        });
        let mut lea = Person::<App>::opens(NEW(), SIZE);
        lea.sees("photos.zip");
        assert!(lea.presses_named("More actions"));
        lea.clicks("Remove from the list");
        lea.until(|lea| !lea.shows("photos.zip"));
        lea.clicks_in_message();
        lea.sees("photos.zip");
        let of = |what: &str| json!({ "do": what, "id": 1 });
        lea.until(|_| {
            asked
                .lock()
                .unwrap()
                .ends_with(&[of("forget"), of("restore")])
        });
    });
}

/// A message stays for as long as the pointer is over it, past its 5 seconds,
/// then goes
#[test]
fn a_message_waits_for_the_pointer() {
    let test = "use_tests::a_message_waits_for_the_pointer";
    on_a_new_account(test, |host| {
        i18n::init(&i18n::DOWNLOADS);
        use_check::gives_all(host);
        engine(json!([file(1, "photos.zip", "done")]), |_, _| json!({}));
        let away = cosmic::iced::Point::ORIGIN;
        let on_it = cosmic::iced::Point::new(SIZE.0 / 2.0, SIZE.1 - 35.0);
        let mut lea = Person::<App>::opens(NEW(), SIZE);
        lea.sees("photos.zip");
        lea.moves_to(away);
        // The lines of pixels where it shows
        let bottom = |lea: &mut Person<App>| {
            let line = 4 * SIZE.0 as usize;
            lea.pixels()[(SIZE.1 as usize - 70) * line..].to_vec()
        };
        let without = bottom(&mut lea);
        assert!(lea.presses_named("More actions"));
        lea.clicks("Copy the address");
        lea.until(|lea| bottom(lea) != without);
        lea.moves_to(on_it);
        let start = std::time::Instant::now();
        lea.until(|_| start.elapsed() > Duration::from_secs(7));
        assert!(bottom(&mut lea) != without);
        lea.moves_to(away);
        // (a moment to come back to it)
        let start = std::time::Instant::now();
        lea.until(|lea| bottom(lea) == without);
        assert!(start.elapsed() > Duration::from_millis(1500));
        // A finger that touched the place where it shows, before or while it
        // does, is not there any more
        lea.taps(on_it);
        lea.is_answered(Message::Row(1, Act::CopyLink));
        lea.until(|lea| bottom(lea) != without);
        lea.until(|lea| bottom(lea) == without);
        assert!(lea.presses_named("More actions"));
        lea.clicks("Copy the address");
        lea.until(|lea| bottom(lea) != without);
        lea.taps(on_it);
        lea.until(|lea| bottom(lea) == without);
    });
}

/// A file opens with its app. One that no app opens shows in its folder
#[test]
fn a_file_opens_or_shows() {
    let test = "use_tests::a_file_opens_or_shows";
    on_a_new_account(test, |host| {
        i18n::init(&i18n::DOWNLOADS);
        use_check::gives_all(host);
        let part = host.write("/home/lea/Downloads/part.blend", "");
        let mut item = file(1, "part.blend", "done");
        item["folder"] = json!(part.parent());
        engine(json!([item]), |_, _| json!({}));
        let open = format!("gio open {}", part.display());
        let opens = || {
            let before = host.calls().len();
            Person::<App>::opens(NEW(), SIZE).clicks("Open");
            // (long enough for one call too many)
            std::thread::sleep(Duration::from_millis(300));
            let mut calls = host.calls().split_off(before);
            // (the window asks for the time zone)
            calls.retain(|call| !call.starts_with("date"));
            calls
        };
        assert_eq!(opens(), std::slice::from_ref(&open));
        use_check::gives(host, "gio", "exit 2");
        let calls = opens();
        assert_eq!((calls.len(), &calls[0]), (2, &open), "{calls:?}");
        assert!(calls[1].contains("FileManager1.ShowItems"), "{calls:?}");
        assert!(calls[1].contains("part.blend"), "{calls:?}");
    });
}

/// What a button with only a picture does shows over it, under the pointer
#[test]
fn a_button_says_what_it_does() {
    let test = "use_tests::a_button_says_what_it_does";
    on_a_new_account(test, |host| {
        i18n::init(&i18n::DOWNLOADS);
        use_check::gives_all(host);
        engine(json!([file(1, "photos.zip", "done")]), |_, _| json!({}));
        let mut lea = Person::<App>::opens(NEW(), SIZE);
        let button = lea.sees("More actions").at;
        // The lines of pixels just above the button
        let above = |lea: &mut Person<App>| {
            let line = 4 * SIZE.0 as usize;
            let bottom = button.y as usize - 4;
            lea.pixels()[(bottom - 20) * line..bottom * line].to_vec()
        };
        let before = above(&mut lea);
        lea.moves_to(button.center());
        assert!(above(&mut lea) != before);
        lea.moves_to(cosmic::iced::Point::ORIGIN);
        assert!(above(&mut lea) == before);
    });
}

/// The engine is lost while a line's menu is open: the menu closes, and one
/// Escape is enough for the card that says so
#[test]
fn a_menu_closes_under_what_did_not_work() {
    let test = "use_tests::a_menu_closes_under_what_did_not_work";
    on_a_new_account(test, |host| {
        i18n::init(&i18n::DOWNLOADS);
        use_check::gives_all(host);
        engine(
            json!([file(1, "photos.zip", "done")]),
            |_, _| json!({ "ok": true }),
        );
        let mut lea = Person::<App>::opens(NEW(), SIZE);
        lea.sees("photos.zip");
        assert!(lea.presses_named("More actions"));
        assert!(lea.window.app.menu.is_some());
        lea.is_answered(Message::Answered(Err("lost".to_owned())));
        lea.sees("“Downloads” did not work");
        lea.presses(Named::Escape);
        assert!(lea.window.app.menu.is_none() && lea.window.app.cards.is_empty());
    });
}
