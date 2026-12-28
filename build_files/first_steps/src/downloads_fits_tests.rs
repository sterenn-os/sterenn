// Downloads: what shows at its default size, and its translations

use super::*;
use crate::downloads_client::{Known, Snapshot};
use serde_json::{Value, json};

/// The window with what the engine says
fn window(said: &Value) -> App {
    let flags = Flags {
        open: None,
        links: Vec::new(),
    };
    let (mut app, _) = App::init(Core::default(), flags);
    app.snapshot = Some(Snapshot::read(said, &mut Known::new()));
    app
}

/// At the default size, in every language: each page of the menu on a new
/// account, with files under way and arrived, with the chosen folder on a
/// disk that was unplugged, and on a child's account without Downloads
#[test]
fn everything_fits() {
    fits_check::each_language("fits_tests::everything_fits", || {
        i18n::init(&i18n::DOWNLOADS);
        let new = json!({
            "place": { "downloads": "/home/lea/Downloads" },
            "free": 120_000_000_000_u64,
            "total": 500_000_000_000_u64,
            "torrents": "on",
            "browsers": [
                { "id": "org.mozilla.firefox", "shown": true, "seen": 1, "open": true, "connected": true },
            ],
        });
        let file = |id: u64, name: &str, state: &str| {
            json!({
                "id": id, "link": format!("https://example.org/{name}"),
                "url": format!("https://example.org/{name}"), "name": name,
                "folder": "/home/lea/Downloads", "size": 2_700_000_000_u64,
                "got": 1_200_000_000_u64, "state": state, "mime": "", "added": 1_765_000_000,
                "ended": 1_765_003_600, "speed": 12_400_000, "left": 185, "resumable": true,
            })
        };
        let mut busy = new.clone();
        busy["items"] = json!([
            file(1, "lesson.mp4", "running"),
            file(2, "music.flac", "paused"),
            file(3, "photos.zip", "done"),
        ]);
        let mut unplugged = new.clone();
        unplugged["place"]["chosen"] = json!("/run/media/lea/Videos");
        unplugged["place"]["missing"] = json!(true);
        let mut child = new.clone();
        child["allowed"] = json!(false);
        let mut wrong = Vec::new();
        for (what, said) in [
            ("New account", new),
            ("Files under way", busy),
            ("Unplugged disk", unplugged),
            ("Not allowed", child),
        ] {
            let mut app = window(&said);
            wrong.extend(
                fits_check::menu_pages(&mut app, SIZE.0, SIZE.1)
                    .into_iter()
                    .map(|line| format!("{what}, {line}")),
            );
        }
        wrong
    });
}

/// As the build of the image checks (`--check`)
#[test]
fn every_text_is_translated() {
    assert!(checked());
}
