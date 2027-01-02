// The engine's answers to the window: the links it looks at before adding
// them, the settings, and the whole list at once.

use super::{LARGE, Server, ask, folder};
use crate::downloads_state::Engine;
use crate::downloads_worker::Shared;
use serde_json::json;
use std::sync::Arc;
use sterenn_core::downloads_list::State;

/// What Add links shows before anything arrives, each link in its place
#[test]
fn looks_at_the_window_s_links() {
    let server = Server::start();
    let folder = folder("looks");
    let shared = Arc::new(Shared::new(Engine::load(&folder, &folder.join(".state"))));
    let (good, gone, page) = (
        server.link("/good.bin"),
        server.link("/gone"),
        server.link("/page"),
    );
    let links = json!([good, gone, "ftp://example.org/a.iso", page]);
    let looked = ask(&shared, &json!({"do": "look", "links": links}));
    let file = &looked["files"][0];
    assert_eq!(
        (&file["name"], &file["size"], &file["problem"]),
        (&json!("good.bin"), &json!(LARGE), &json!(""))
    );
    let problems: Vec<_> = (1..4)
        .map(|at| looked["files"][at]["problem"].clone())
        .collect();
    assert_eq!(problems, ["missing", "link", "page"]);
    assert!(shared.lock().items.is_empty());
    // The videos of pages, only once the person said yes
    let videos = json!({"do": "video", "links": ["ftp://example.org/a"]});
    assert_eq!(ask(&shared, &videos), json!({"ok": false, "ask": true}));
    ask(&shared, &json!({"do": "set", "videos": true}));
    assert_eq!(ask(&shared, &videos)["videos"][0]["problem"], "link");
    let long = format!("https://example.org/{}", "x".repeat(crate::MOST_LINK));
    assert_eq!(
        ask(&shared, &json!({"do": "add_video", "link": long})),
        json!({"ok": false, "ids": [], "left": []})
    );
    std::fs::remove_dir_all(&folder).unwrap();
}

/// A list that is full takes no more, and says which links it left. What is on
/// its way already is not one of them
#[test]
fn a_full_list_says_what_it_leaves() {
    let folder = folder("full");
    let shared = Arc::new(Shared::new(Engine::load(&folder, &folder.join(".state"))));
    let add = |links: &[String]| ask(&shared, &json!({"do": "add", "links": links}));
    let link = |at: usize| format!("https://example.org/{at}");
    let links: Vec<String> = (0..199).map(link).collect();
    for part in links.chunks(crate::list::MOST_LINKS) {
        let answer = add(part);
        assert_eq!(answer["ids"].as_array().unwrap().len(), part.len());
        assert_eq!(answer["left"], json!([]));
    }
    let answer = add(&[199, 200, 0, 201].map(link));
    assert_eq!(answer["ids"].as_array().unwrap().len(), 2);
    assert_eq!(answer["left"], json!([link(200), link(201)]));
    // A page's video neither
    ask(&shared, &json!({"do": "set", "videos": true}));
    let video = json!({"do": "add_video", "link": link(202)});
    assert_eq!(ask(&shared, &video)["left"], json!([link(202)]));
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn keeps_the_window_s_settings() {
    let folder = folder("settings");
    let shared = Arc::new(Shared::new(Engine::load(&folder, &folder.join(".state"))));
    for on in [true, false] {
        let set = json!({"do": "set", "room": on, "ask": on, "tell_start": on, "tell_arrival": on});
        assert_eq!(ask(&shared, &set)["ok"], json!(true));
        let settings = shared.lock().settings;
        assert_eq!(
            [
                settings.room,
                settings.ask,
                settings.tell_start,
                settings.tell_arrival
            ],
            [on; 4]
        );
    }
    // The browsers' files from one of the sizes offered, never another
    for (asked, kept) in [
        (500_000_000_u64, 500_000_000),
        (1, 500_000_000),
        (LARGE, 500_000_000),
        (1_000_000_000, 1_000_000_000),
        (100_000_000, 100_000_000),
    ] {
        ask(&shared, &json!({"do": "set", "minimum": asked}));
        assert_eq!(shared.lock().settings.minimum, kept);
    }
    // A folder that cannot take files: said, and the one before stays
    let target = shared.lock().target();
    assert_eq!(
        ask(&shared, &json!({"do": "set", "folder": "/proc"})),
        json!({"ok": false, "why": "folder"})
    );
    assert_eq!(shared.lock().target(), target);
    // The whole list at once
    let id = shared.lock().add("https://example.org/a.iso").unwrap();
    assert_eq!(ask(&shared, &json!({"do": "pause_all"}))["ok"], json!(true));
    assert_eq!(shared.lock().item(id).unwrap().state, State::Paused);
    assert_eq!(
        ask(&shared, &json!({"do": "resume_all"}))["ok"],
        json!(true)
    );
    assert_eq!(shared.lock().item(id).unwrap().state, State::Waiting);
    // A line that did not finish is not cleared
    assert_eq!(ask(&shared, &json!({"do": "clear"}))["ok"], json!(true));
    assert!(shared.lock().item(id).is_some());
    std::fs::remove_dir_all(&folder).unwrap();
}
