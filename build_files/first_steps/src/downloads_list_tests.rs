// The list of downloads: its lines in JSON, the kind of a file, where the
// engine keeps things, and the programs that show a file.

use super::*;
use crate::host::Host;
use std::os::unix::fs::MetadataExt;

#[test]
fn sites() {
    assert_eq!(site("https://www.example.org/a/b?c=d"), "example.org");
    assert_eq!(
        site("http://user:key@files.example.org:8080/x"),
        "files.example.org"
    );
    assert_eq!(site("https://[::1]:8000/x"), "[::1]");
    assert_eq!(site("https://example.org"), "example.org");
}

#[test]
fn web_links() {
    assert!(is_web_link("https://example.org/file.iso"));
    assert!(is_web_link("HTTP://example.org/"));
    assert!(!is_web_link("ftp://example.org/file"));
    assert!(!is_web_link("file:///etc/passwd"));
    assert!(!is_web_link("magnet:?xt=urn:btih:abc"));
    assert!(!is_web_link("https:///nothing"));
    assert!(!is_web_link("https://example.org/a b"));
    assert!(!is_web_link("javascript:alert(1)"));
}

#[test]
fn kinds() {
    assert_eq!(kind("film.MKV", ""), Kind::Video);
    assert_eq!(kind("download", "audio/mpeg"), Kind::Music);
    assert_eq!(kind("x.bin", "image/png; charset=binary"), Kind::Picture);
    assert_eq!(
        kind("report.pdf", "application/octet-stream"),
        Kind::Document
    );
    assert_eq!(kind("fedora.iso", ""), Kind::Other);
    assert_eq!(kind(".mp4", ""), Kind::Other);
    assert!(is_program("setup.EXE"));
    assert!(is_program("tool.AppImage"));
    assert!(!is_program("holiday.jpg"));
    assert!(!is_program("sh"));
}

#[test]
fn lines_read_back() {
    let mut item = Item::new(
        7,
        "https://example.org/f.iso",
        Path::new("/home/a/Downloads"),
        100,
    );
    item.name = "f.iso".into();
    item.size = Some(400_000_000);
    item.state = State::Paused;
    item.parts = vec![
        Part {
            start: 0,
            end: 200,
            got: 50,
        },
        Part {
            start: 200,
            end: 400,
            got: 0,
        },
    ];
    item.speed = 12;
    item.connections = 3;
    let back = Item::from_json(&item.to_json(false)).unwrap();
    assert_eq!(back, item);
    // A line from a browser keeps where it came from
    item.browser = "org.mozilla.firefox".into();
    item.key = 4;
    item.mirror = true;
    assert_eq!(Item::from_json(&item.to_json(true)).unwrap().key, 4);
    assert!(Item::from_json(&item.to_json(true)).unwrap().mirror);
    // The journal leaves the speed and the connections out
    let kept = Item::from_json(&item.to_json(true)).unwrap();
    assert_eq!((kept.speed, kept.connections), (0, 0));
    // A part that says more than it holds is dropped
    let mut value = item.to_json(true);
    value["parts"] = json!([[0, 10, 11], [10, 5, 0], [0, 10, 3]]);
    assert_eq!(
        Item::from_json(&value).unwrap().parts,
        vec![Part {
            start: 0,
            end: 10,
            got: 3
        }]
    );
    assert!(Item::from_json(&json!({"id": 1, "state": "nonsense"})).is_none());
    // A video keeps what it was asked. Its step only matters now
    item.video = Some(Video {
        quality: "720".into(),
        duration: Some(3120),
        picture: true,
    });
    item.step = step::FINISH.into();
    assert!(item.is_large());
    let back = Item::from_json(&item.to_json(false)).unwrap();
    assert_eq!(back.video, item.video);
    assert_eq!(back.step, step::FINISH);
    assert_eq!(Item::from_json(&item.to_json(true)).unwrap().step, "");
    let mut value = item.to_json(true);
    value["video"]["quality"] = json!("8k");
    assert_eq!(
        Item::from_json(&value).unwrap().video.unwrap().quality,
        "best"
    );
    assert_eq!(Problem::from_word("signin"), Problem::SignIn);
    assert_eq!(Problem::from_word("nosource"), Problem::NoSource);
    // A torrent keeps what makes it one
    item.video = None;
    item.torrent = Some(Torrent {
        hash: "ab".repeat(20),
        files: 3,
        chosen: 2,
        folder: true,
        ..Torrent::default()
    });
    assert!(item.is_large());
    assert_eq!(
        Item::from_json(&item.to_json(true)).unwrap().torrent,
        item.torrent
    );
    assert_eq!(Problem::Unreadable.word(), "unreadable");
}

#[test]
fn settings_default() {
    assert_eq!(Settings::from_json(&json!({})), Settings::default());
    assert!(Settings::from_json(&json!({"room": true})).room);
    assert!(Settings::from_json(&json!({})).take);
    let mut settings = Settings::default();
    assert_eq!(QUALITIES[settings.quality], "1080");
    settings.quality = 2;
    settings.sound = true;
    settings.videos = true;
    settings.torrents = true;
    settings.send = true;
    settings.tell_start = false;
    settings.ask = true;
    settings.minimum = 1_000_000_000;
    assert_eq!(Settings::from_json(&settings.to_json()), settings);
    assert!(Settings::default().tell_start && Settings::default().tell_arrival);
    assert!(!Settings::default().send && !Settings::default().torrents);
    assert_eq!(Settings::from_json(&json!({"quality": "sound"})).quality, 1);
    // From 100 MB, also when the list has a size that is not offered
    assert_eq!(Settings::default().minimum, 100_000_000);
    for minimum in [json!(0), json!(250_000_000), json!("1 GB"), json!(null)] {
        let kept = json!({ "minimum": minimum });
        assert_eq!(Settings::from_json(&kept), Settings::default());
    }
}

/// The host's calls once `count` have come: a program started without
/// waiting runs aside
fn calls_soon(host: &Host, count: usize) -> Vec<String> {
    for _ in 0..500 {
        if host.calls().len() >= count {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    host.calls()
}

#[test]
fn states_parts_and_kinds_of_lines() {
    let states = STATES.map(|(state, _)| state);
    let coming: Vec<State> = states.into_iter().filter(|s| s.is_coming()).collect();
    assert_eq!(coming, [State::Waiting, State::Running, State::Offline]);
    let kept: Vec<State> = states.into_iter().filter(|s| s.is_unfinished()).collect();
    assert_eq!(
        kept,
        [
            State::Waiting,
            State::Running,
            State::Offline,
            State::Paused,
            State::Expired,
            State::Full
        ]
    );
    // What is left of a part: never more than it holds
    let part = |got| Part {
        start: 100,
        end: 400,
        got,
    };
    assert_eq!(part(50).left(), 250);
    assert_eq!(part(500).left(), 0);
    assert!(now() > 1_700_000_000);
}

#[test]
fn where_a_line_s_file_is() {
    let folder = Path::new("/home/lea/Downloads");
    let mut item = Item::new(9, "https://files.example.org/a.iso?key=1", folder, 0);
    item.name = "a.iso".into();
    assert_eq!(item.path(), folder.join("a.iso"));
    assert_eq!(item.part_path(), folder.join("a.iso.part"));
    assert_eq!(item.site(), "files.example.org");
    item.private = true;
    assert_eq!(item.part_path(), folder.join(".sterenn-private-9.part"));
    // Large: from 100 MB, or a video, or a torrent
    item.size = Some(LARGE - 1);
    assert!(!item.is_large());
    item.size = Some(LARGE);
    assert!(item.is_large());
    item.size = None;
    item.video = Some(Video::default());
    assert!(item.is_large());
    item.video = None;
    item.torrent = Some(Torrent::default());
    assert!(item.is_large());
    // A video line, until the video tool gives its title: what was asked
    item.torrent = None;
    item.name = String::new();
    item.video = Some(Video {
        quality: "sound".into(),
        ..Video::default()
    });
    assert_eq!(item.kind(), Kind::Music);
    item.video = Some(Video {
        quality: "720".into(),
        ..Video::default()
    });
    assert_eq!(item.kind(), Kind::Video);
    item.name = "talk.mp3".into();
    assert_eq!(item.kind(), Kind::Music);
    // The MIME type first
    assert_eq!(kind("clip", "video/webm"), Kind::Video);
    assert_eq!(kind("paper", "application/pdf"), Kind::Document);
    assert_eq!(
        kind("paper", "application/vnd.oasis.opendocument.text"),
        Kind::Document
    );
    // A part that holds more than its bytes is dropped
    let mut value = item.to_json(true);
    value["parts"] = json!([[10, 20, 15], [10, 20, 10]]);
    assert_eq!(
        Item::from_json(&value).unwrap().parts,
        [Part {
            start: 10,
            end: 20,
            got: 10
        }]
    );
}

#[test]
fn where_things_are() {
    let host = Host::new("downloads-places");
    host.unset_env("HOME");
    assert_eq!(downloads_folder(), Path::new("/Downloads"));
    let home = host.path("/home/lea");
    host.set_env("HOME", &home.to_string_lossy());
    assert_eq!(downloads_folder(), home.join("Downloads"));
    // The account's own name for it, in its language
    let dirs = "/home/lea/.config/user-dirs.dirs";
    host.write(
        dirs,
        "# A comment\nXDG_DOWNLOAD_DIR=\"$HOME/Téléchargements\"\n",
    );
    assert_eq!(downloads_folder(), home.join("Téléchargements"));
    // Never outside the home folder, nor the home folder itself
    for value in ["$HOME/../tom", "/srv/files", "$HOME/"] {
        host.write(dirs, &format!("XDG_DOWNLOAD_DIR=\"{value}\"\n"));
        assert_eq!(downloads_folder(), home.join("Downloads"), "{value}");
    }
    // Settings elsewhere, when that is a full path
    host.write(
        "/config/user-dirs.dirs",
        "XDG_DOWNLOAD_DIR=\"$HOME/Pobrane\"\n",
    );
    host.set_env("XDG_CONFIG_HOME", &host.path("/config").to_string_lossy());
    assert_eq!(downloads_folder(), home.join("Pobrane"));
    host.set_env("XDG_CONFIG_HOME", "config");
    assert_eq!(downloads_folder(), home.join("Downloads"));
    // The engine's own folders
    assert_eq!(state_folder(), home.join(".local/state/sterenn-downloads"));
    host.set_env("XDG_STATE_HOME", &host.path("/state").to_string_lossy());
    assert_eq!(
        picture_path(4),
        host.path("/state/sterenn-downloads/pictures/4.jpg")
    );
    let uid = std::fs::metadata("/proc/self").unwrap().uid();
    assert_eq!(
        socket_path(),
        std::env::temp_dir()
            .join(format!("sterenn-downloads-{uid}"))
            .join("sterenn-downloads/app.sock")
    );
    host.set_env("XDG_RUNTIME_DIR", "/run/user/1001");
    assert_eq!(
        socket_path(),
        Path::new("/run/user/1001/sterenn-downloads/app.sock")
    );
    assert_eq!(
        file_uri(Path::new("/home/lea/Mes films/été 2026.mkv")),
        "file:///home/lea/Mes%20films/%C3%A9t%C3%A9%202026.mkv"
    );
}

#[test]
fn shows_and_opens_files() {
    let host = Host::new("downloads-show");
    let folder = host.path("/home/lea/Downloads");
    let film = host.write("/home/lea/Downloads/film.mkv", "");
    let setup = host.write("/home/lea/Downloads/setup.exe", "");
    host.program("gio", "");
    let shown = |path: &Path| {
        format!(
            "gdbus call --session --dest org.freedesktop.FileManager1 \
             --object-path /org/freedesktop/FileManager1 \
             --method org.freedesktop.FileManager1.ShowItems ['{}'] ",
            file_uri(path)
        )
    };
    let opened = |path: &Path| format!("gio open {}", path.display());
    // The file manager shows the file, selected
    host.program("gdbus", "exit 0");
    show_in_folder(&film);
    assert_eq!(host.calls(), [shown(&film)]);
    // Without it, the folder opens
    host.program("gdbus", "exit 1");
    show_in_folder(&film);
    assert_eq!(calls_soon(&host, 3)[1..], [shown(&film), opened(&folder)]);
    // A file opens with its app. A program and a folder are only shown
    open_file(&film);
    assert_eq!(calls_soon(&host, 4)[3], opened(&film));
    open_file(&setup);
    assert_eq!(calls_soon(&host, 6)[4..], [shown(&setup), opened(&folder)]);
    open_file(&folder);
    assert_eq!(
        calls_soon(&host, 8)[6..],
        [shown(&folder), opened(&host.path("/home/lea"))]
    );
    // Nothing more
    std::thread::sleep(std::time::Duration::from_millis(200));
    assert_eq!(host.calls().len(), 8);
}
