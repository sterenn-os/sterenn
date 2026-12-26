// Downloads, used as a person does (use_check.rs), with an engine that says
// what it is told to

use super::*;
use press_check::nothing_goes_wrong;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use use_check::{Person, on_a_new_account};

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
    let socket = list::socket_path();
    std::fs::create_dir_all(socket.parent().expect("its folder")).expect("its folder");
    let listener = UnixListener::bind(socket).expect("its socket");
    let asked: Arc<Mutex<Vec<Value>>> = Arc::default();
    let heard = Arc::clone(&asked);
    let said = Arc::new(Mutex::new(json!({
        "place": { "downloads": "/home/lea/Downloads" },
        "free": 120_000_000_000_u64,
        "total": 500_000_000_000_u64,
        "torrents": "on",
        "items": items,
    })));
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let (heard, said) = (Arc::clone(&heard), Arc::clone(&said));
            std::thread::spawn(move || {
                let mut line = String::new();
                let _ = BufReader::new(&stream).read_line(&mut line);
                let request: Value = serde_json::from_str(&line).unwrap_or_default();
                if request["do"] != "watch" {
                    let answer = does(&request, &mut said.lock().unwrap()["items"]);
                    heard.lock().unwrap().push(request);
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
