// "Add links" as a person goes through it: the first video of a page, a
// torrent of which two files are wanted, links that give nothing.

use super::*;
use cosmic::iced::keyboard::{Modifiers, key::Named};

const PAGE: &str = "https://videos.example.org/sky";
const MAGNET: &str = "magnet:?xt=urn:btih:0123456789012345678901234567890123456789&dn=Atlas";

/// The answer to "look": a file for each link, a page for PAGE
fn looks(request: &Value) -> Value {
    let links = request["links"].as_array().cloned().unwrap_or_default();
    let files: Vec<Value> = links
        .iter()
        .map(|link| {
            let problem = if link == PAGE { "page" } else { "" };
            json!({ "link": link, "name": "atlas.zip", "size": 1_000_000_000, "problem": problem })
        })
        .collect();
    json!({ "ok": true, "files": files })
}

/// Léa pastes the address of a page. She thinks about it, then says yes to
/// the tool: it comes, and the page is in a list she takes whole
#[test]
fn the_first_video_of_a_page() {
    let test = "use_tests::add::the_first_video_of_a_page";
    on_a_new_account(test, |host| {
        i18n::init(&i18n::DOWNLOADS);
        use_check::gives_all(host);
        let says = json!({ "tool": { "state": "absent" } });
        let asked = engine_that_says(says, |request, says| {
            match request["do"].as_str().unwrap_or_default() {
                "look" => looks(request),
                "tool" => {
                    let got =
                        json!({ "state": "fetching", "got": 12_000_000, "total": 46_000_000 });
                    says["tool"] = got;
                    json!({ "ok": true })
                }
                // Absent at the first look
                "video" if says["tool"]["state"] == "absent" => {
                    json!({ "ok": true, "videos": [{ "link": PAGE, "tool": "absent" }] })
                }
                "video" => json!({ "ok": true, "videos": [{
                    "link": PAGE, "title": "The night sky", "site": "videos.example.org",
                    "duration": 62, "top": 2160,
                    "sizes": { "best": 900_000_000, "1080": 300_000_000, "720": 90_000_000, "sound": 5_000_000 },
                    "list": { "title": "Sky nights", "count": 12, "duration": 3_720 },
                }] }),
                _ => json!({ "ok": true, "ids": [1] }),
            }
        });
        let mut lea = Person::<App>::opens(NEW(), SIZE);
        lea.clicks("Add links…");
        lea.types(PAGE);
        lea.sees("Save videos from web pages?");
        lea.clicks("Not now");
        // The page is left aside, and nothing was asked of the site
        lea.sees("Add links");
        lea.until(|lea| {
            lea.texts()
                .iter()
                .any(|words| words.starts_with("videos.example.org: "))
        });
        let asks = |what: &str| {
            asked
                .lock()
                .unwrap()
                .iter()
                .any(|request| request["do"] == what)
        };
        assert!(!asks("video") && !asks("set"));
        lea.clicks("Cancel");

        lea.clicks("Add links…");
        lea.types(PAGE);
        lea.clicks("Continue");
        lea.sees("The night sky");
        assert!(asks("set") && asks("tool"));
        lea.sees("videos.example.org · 1 min · In the list “Sky nights”");
        lea.sees("About 300\u{a0}MB · 120\u{a0}GB free");
        lea.clicks("Best available (4K)");
        lea.sees("About 900\u{a0}MB · 120\u{a0}GB free");
        lea.clicks("Sound only");
        lea.sees("About 5.0\u{a0}MB · 120\u{a0}GB free");
        lea.clicks("Video");
        lea.clicks("HD (720p)");
        lea.clicks("The whole list: 12 videos");
        lea.sees("12 videos · 1 h 02 min in all · 120\u{a0}GB free");
        lea.sees("They download one after the other.");
        lea.clicks("Download");
        let add = json!({
            "do": "add_video", "link": PAGE, "whole": true, "quality": "720", "sound": false,
        });
        lea.until(|_| asked.lock().unwrap().last() == Some(&add));
        assert!(!lea.shows("Add links"));
    });
}

/// Two files of a torrent, then one less while it downloads
#[test]
fn the_files_of_a_torrent_are_chosen() {
    let test = "use_tests::add::the_files_of_a_torrent_are_chosen";
    on_a_new_account(test, |host| {
        i18n::init(&i18n::DOWNLOADS);
        use_check::gives_all(host);
        let says = json!({ "torrents": "on", "settings": { "send": true } });
        let asked = engine_that_says(says, |request, says| {
            let files = |chosen: &[bool]| -> Vec<Value> {
                ["maps.pdf", "stars.pdf", "notes.txt"]
                    .iter()
                    .zip(chosen)
                    .map(|(name, chosen)| json!({ "name": name, "size": 2_000_000, "chosen": chosen }))
                    .collect()
            };
            match request["do"].as_str().unwrap_or_default() {
                "set" => says["settings"]["torrents"] = json!(true),
                "torrent" => {
                    return json!({ "ok": true, "torrents": [{ "link": MAGNET, "torrent": {
                        "hash": "0123", "name": "Atlas", "size": 6_000_000, "folder": true,
                        "count": 3, "files": files(&[true; 3]),
                    }}]});
                }
                "add_torrent" => {
                    let mut line = file(1, "Atlas", "running");
                    line["torrent"] = json!({ "hash": "0123", "folder": true });
                    says["items"] = json!([line]);
                }
                "torrent_choose" => says["fewer"] = json!(true),
                "torrent_files" => {
                    let first = says["fewer"] != true;
                    return json!({ "ok": true, "files": files(&[first, true, false]) });
                }
                _ => {}
            }
            json!({ "ok": true, "ids": [1] })
        });
        let mut lea = Person::<App>::opens(NEW(), SIZE);
        lea.clicks("Add links…");
        lea.types(MAGNET);
        lea.sees("Download torrents?");
        lea.clicks("Continue");
        lea.sees("Atlas");
        lea.sees("Files: 3 · 6.0\u{a0}MB in all · 120\u{a0}GB free");
        lea.clicks("Choose the files");
        lea.sees("Tick the files to download.");
        // Nothing ticked: "Download" does nothing
        lea.clicks("Download");
        lea.clicks("maps.pdf");
        lea.clicks("stars.pdf");
        lea.sees("Files: 2 · 4.0\u{a0}MB in all · 120\u{a0}GB free");
        lea.clicks("Download");
        let add = json!({
            "do": "add_torrent", "hash": "0123", "link": MAGNET, "files": [0, 1],
        });
        lea.until(|_| asked.lock().unwrap().last() == Some(&add));
        lea.sees("Atlas");
        assert!(lea.presses_named("More actions"));
        lea.clicks("Details");
        lea.sees("Files of this torrent");
        lea.clicks("maps.pdf");
        let less = json!({ "do": "torrent_choose", "id": 1, "file": 0, "chosen": false });
        lea.until(|_| asked.lock().unwrap().contains(&less));
        // The last one stays
        let before = asked.lock().unwrap().len();
        lea.clicks("stars.pdf");
        assert_eq!(asked.lock().unwrap().len(), before);
    });
}

/// Links that give nothing, or that are here already: the dialog says so
#[test]
fn what_cannot_come_is_said() {
    let test = "use_tests::add::what_cannot_come_is_said";
    on_a_new_account(test, |host| {
        i18n::init(&i18n::DOWNLOADS);
        use_check::gives_all(host);
        let says = json!({ "videos": "off", "torrents": "off", "free": 400_000_000 });
        let asked = engine_that_says(says, |request, _| {
            let mut answer = looks(request);
            for look in answer["files"].as_array_mut().into_iter().flatten() {
                match look["link"].as_str().unwrap_or_default() {
                    "https://gone.example.org/a" => look["problem"] = json!("missing"),
                    "https://away.example.org/a" => look["problem"] = json!("offline"),
                    "https://example.org/here.zip" => {
                        look["duplicate"] = json!("/home/lea/Downloads/here.zip");
                    }
                    _ => {}
                }
            }
            if request["do"] == "look" {
                answer
            } else {
                json!({ "ok": true, "ids": [1] })
            }
        });
        // (links that another app opens with Downloads)
        let opens = |links: &[&str]| {
            let links = links.iter().map(|link| (*link).to_owned()).collect();
            Person::<App>::opens(Flags { open: None, links }, SIZE)
        };
        // A parent allows neither videos nor torrents
        let mut lea = opens(&[
            PAGE,
            MAGNET,
            "https://gone.example.org/a",
            "https://away.example.org/a",
        ]);
        lea.sees("Starts once the connection to the site is back: away.example.org");
        let says = |lea: &mut Person<App>, start: &str| {
            assert!(
                lea.texts().iter().any(|words| words.starts_with(start)),
                "{:#?}",
                lea.texts()
            );
        };
        says(&mut lea, "Torrents are turned off for your account.");
        says(&mut lea, "gone.example.org: ");
        says(
            &mut lea,
            "Not enough room on this computer: 800\u{a0}MB missing.",
        );

        // One of two files is here: only the other comes
        let mut lea = opens(&[
            "https://example.org/here.zip",
            "https://example.org/new.zip",
        ]);
        lea.sees("Files: 2 · 2.0\u{a0}GB in all · 400\u{a0}MB free");
        lea.clicks("Download");
        lea.sees("You already have this file");
        // Cancel, Escape: back to the links typed
        lea.clicks("Cancel");
        lea.sees("Files: 2 · 2.0\u{a0}GB in all · 400\u{a0}MB free");
        lea.clicks("Download");
        lea.presses(Named::Escape);
        lea.sees("Files: 2 · 2.0\u{a0}GB in all · 400\u{a0}MB free");
        lea.clicks("Download");
        lea.clicks("Show the file");
        let add = json!({ "do": "add", "links": ["https://example.org/new.zip"] });
        lea.until(|_| asked.lock().unwrap().contains(&add));
    });
}

/// Léa pastes more links than one request takes: every one is looked at and
/// comes, in the order pasted. The list has no room for the last ones: that is
/// said, and they are there again to try later
#[test]
fn every_link_pasted_comes() {
    let test = "use_tests::add::every_link_pasted_comes";
    on_a_new_account(test, |host| {
        i18n::init(&i18n::DOWNLOADS);
        use_check::gives_all(host);
        let asked = engine_that_says(json!({}), |request, says| {
            let links = request["links"].as_array().cloned().unwrap_or_default();
            let taken = &links[..links.len().min(list::MOST_LINKS)];
            let first: Vec<Value> = taken
                .iter()
                .map(|link| json!({ "link": link, "name": "a.jpg", "size": 1_000_000 }))
                .collect();
            if request["do"] == "look" {
                return json!({ "ok": true, "files": first });
            }
            // (the list takes 100 more)
            let had = says["added"].as_u64().unwrap_or_default() as usize;
            let room = taken.len().min(100 - had);
            says["added"] = json!(had + room);
            json!({ "ok": room > 0, "ids": vec![1; room], "left": taken[room..] })
        });
        let links: Vec<String> = (0..102)
            .map(|at| format!("https://example.org/{at}.jpg"))
            .collect();
        let mut lea = Person::<App>::opens(NEW(), SIZE);
        lea.is_answered(Message::Pasted(Some(links.join("\n"))));
        lea.sees("Files: 102 · 102\u{a0}MB in all · 120\u{a0}GB free");
        lea.clicks("Download");
        lea.sees(
            "2 links left aside: too many downloads are waiting. Try again once some have arrived.",
        );
        let added: Vec<Value> = asked
            .lock()
            .unwrap()
            .iter()
            .filter(|request| request["do"] == "add")
            .flat_map(|request| request["links"].as_array().cloned().unwrap_or_default())
            .collect();
        assert_eq!(added, links);
        lea.clicks("Try again");
        lea.sees("Files: 2 · 2.0\u{a0}MB in all · 120\u{a0}GB free");
        let Some(Dialog::Add(adding)) = &lea.window.app.dialog else {
            panic!("Add links is closed");
        };
        assert_eq!(adding.links.text().trim(), links[100..].join("\n"));
    });
}

/// The engine stops while the links are added: those it did not get are there
/// again with "Try again"
#[test]
fn links_come_back_from_a_lost_engine() {
    let test = "use_tests::add::links_come_back_from_a_lost_engine";
    on_a_new_account(test, |host| {
        i18n::init(&i18n::DOWNLOADS);
        use_check::gives_all(host);
        let says = json!({ "torrents": "on", "settings": { "torrents": true } });
        engine_that_says(says, |request, _| {
            let links = request["links"].as_array().cloned().unwrap_or_default();
            if request["do"] == "add" {
                std::fs::remove_file(list::socket_path()).expect("its socket");
                return json!({ "ok": true, "ids": links, "left": [links[0]] });
            }
            if request["do"] == "torrent" {
                let film = json!({
                    "hash": "0123", "name": "Atlas", "size": 1_000_000, "count": 1, "files": [],
                });
                return json!({ "ok": true, "torrents": [{ "link": MAGNET, "torrent": film }] });
            }
            let files: Vec<Value> = links
                .iter()
                .map(|link| json!({ "link": link, "name": "a.jpg", "size": 1_000_000 }))
                .collect();
            json!({ "ok": true, "files": files })
        });
        let links: Vec<String> = (0..=list::MOST_LINKS)
            .map(|at| format!("https://example.org/{at}.jpg"))
            .collect();
        let mut lea = Person::<App>::opens(NEW(), SIZE);
        lea.is_answered(Message::Pasted(Some(format!(
            "{}\n{MAGNET}",
            links.join("\n")
        ))));
        lea.sees("Files: 52 · 52.0\u{a0}MB in all · 120\u{a0}GB free");
        lea.clicks("Download");
        lea.sees("“Add links” did not work");
        lea.sees("The downloads could not be reached.");
        lea.clicks("Try again");
        lea.until(|lea| match &lea.window.app.dialog {
            Some(Dialog::Add(adding)) => {
                let last = [&*links[0], &*links[list::MOST_LINKS], MAGNET].join("\n");
                adding.links.text().trim() == last
            }
            _ => false,
        });
    });
}

/// Léa comes back to "Add links" long after: the engine no longer knows the
/// torrent. Its link is there again, a file whose name has a space too
#[test]
fn a_torrent_forgotten_comes_back() {
    let test = "use_tests::add::a_torrent_forgotten_comes_back";
    on_a_new_account(test, |host| {
        const FILM: &str = "/home/lea/Downloads/My film.torrent";
        i18n::init(&i18n::DOWNLOADS);
        use_check::gives_all(host);
        let says = json!({ "torrents": "on", "settings": { "torrents": true } });
        engine_that_says(says, |request, _| match request["do"].as_str() {
            Some("torrent") => {
                let film = json!({
                    "hash": "0123", "name": "Atlas", "size": 1_000_000, "count": 1, "files": [],
                });
                json!({ "ok": true, "torrents": [{ "link": FILM, "torrent": film }] })
            }
            Some("add_torrent") => json!({ "ok": false, "ids": [] }),
            _ => json!({ "ok": true }),
        });
        let links = vec!["file:///home/lea/Downloads/My%20film.torrent".to_owned()];
        let flags = Flags {
            open: None,
            links: links.clone(),
        };
        let mut lea = Person::<App>::opens(flags, SIZE);
        lea.sees("Atlas");
        lea.clicks("Download");
        lea.sees("“Add links” did not work");
        lea.sees("The download stopped. Try again.");
        lea.clicks("Try again");
        lea.until(|lea| match &lea.window.app.dialog {
            Some(Dialog::Add(adding)) => adding.links.text().trim() == links[0],
            _ => false,
        });
    });
}

/// The engine cannot be reached to look at a link: only what says so closes,
/// the link typed stays
#[test]
fn a_link_typed_stays_under_what_did_not_work() {
    let test = "use_tests::add::a_link_typed_stays_under_what_did_not_work";
    on_a_new_account(test, |_| {
        i18n::init(&i18n::DOWNLOADS);
        engine_that_says(json!({}), |_, _| json!({ "ok": true }));
        let socket = list::socket_path();
        let aside = socket.with_extension("aside");
        let ways: [fn(&mut Person<App>); 2] = [
            |lea| lea.presses(Named::Escape),
            |lea| lea.presses_with(Modifiers::ALT, Named::ArrowLeft),
        ];
        for way in ways {
            let mut lea = Person::<App>::opens(NEW(), SIZE);
            lea.clicks("Add links…");
            std::fs::rename(&socket, &aside).expect("its socket aside");
            lea.types("https://example.org/atlas.zip");
            lea.sees("“Downloads” did not work");
            std::fs::rename(&aside, &socket).expect("its socket");
            // (a slow computer looks before the end of the link)
            let typed = |lea: &Person<App>| match &lea.window.app.dialog {
                Some(Dialog::Add(adding)) => adding.links.text(),
                _ => panic!("Add links closed"),
            };
            let before = typed(&lea);
            assert!(before.starts_with("https://"), "{before}");
            way(&mut lea);
            lea.sees("Add links");
            assert_eq!(typed(&lea), before);
        }
    });
}

/// What a site answers late, once its link was given up, does not come with
/// the next link
#[test]
fn a_link_given_up_does_not_come_back() {
    let test = "use_tests::add::a_link_given_up_does_not_come_back";
    on_a_new_account(test, |host| {
        i18n::init(&i18n::DOWNLOADS);
        // (each file as soon as it is there)
        let root = host.root.clone();
        engine_that_says(json!({}), move |request, _| {
            let link = request["links"][0].as_str().unwrap_or_default().to_owned();
            let name = link.rsplit('/').next().unwrap_or_default();
            while !root.join(name).exists() {
                std::thread::sleep(Duration::from_millis(5));
            }
            json!({ "ok": true, "files": [{ "link": link, "name": name, "size": 1_000_000 }] })
        });
        let looking = |lea: &mut Person<App>| {
            lea.until(|lea| matches!(&lea.window.app.dialog, Some(Dialog::Add(it)) if it.looking));
        };
        let mut lea = Person::<App>::opens(NEW(), SIZE);
        lea.clicks("Add links…");
        lea.types("https://example.org/slow.zip");
        looking(&mut lea);
        lea.clicks("Cancel");
        lea.clicks("Add links…");
        lea.types("https://example.org/next.zip");
        looking(&mut lea);
        host.write("/slow.zip", "");
        for _ in 0..use_check::LATE {
            lea.waits::<()>();
        }
        let Some(Dialog::Add(adding)) = &lea.window.app.dialog else {
            panic!("Add links closed");
        };
        assert!(adding.looked.is_none(), "{:?}", adding.looked);
    });
}
