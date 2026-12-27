// Videos saved as a person does, from the page's link to the file in the
// Downloads folder, and everything a site can answer instead. The tool and
// its sandbox are stood in for by a shell script: each page of a site is a
// few lines of shell that write what the tool would.

use super::*;
use crate::downloads_state::{Event, PAUSE};
use crate::downloads_worker as worker;
use std::sync::Arc;
use sterenn_core::host::{Host, wait_for};
use sterenn_core::parental_rules::{CONFIG_DIR, Rules};

/// The tool: it reads the page's link, then does what the page says for a
/// look, for the page's list, or to save it
const TOOL: &str = r#"read -r link
page="${link##*/}"
case " $* " in
    *" --flat-playlist "*) stage=list ;;
    *" --skip-download "*) stage=look ;;
    *) stage=save ;;
esac
if [ ! -f "$ROOT/site/$page.$stage" ]; then
    echo "ERROR: [generic] Unsupported URL: $link" >&2
    exit 1
fi
. "$ROOT/site/$page.$stage"
"#;

/// A picture as the tool makes them: a JPEG
const PICTURE: &str = r"printf '\377\330\377\340picture'";

/// A page with one video of a minute, in two heights, and its sound
const LOOK: &str = r#" > thumb.jpg
echo '{"title": "Night / sky", "duration": 62.4, "webpage_url": "https://www.videos.example.org/night",
 "webpage_url_domain": "www.videos.example.org", "formats": [
 {"vcodec": "avc1", "acodec": "none", "height": 1080, "filesize": 9000},
 {"vcodec": "avc1", "acodec": "none", "height": 720, "filesize": 4000},
 {"vcodec": "none", "acodec": "mp4a", "filesize": 500}]}' | tr -d '\n'
"#;

/// The video saved: its picture and its sound come, then are put together
const SAVE: &str = r#" > video.jpg
echo '{"title": "Night / sky", "duration": 62.4}'
echo '{"s": "downloading", "d": "4000", "t": "9000", "e": "NA", "v": "1000", "f": "137"}'
echo '{"s": "finished", "d": "9000", "t": "9000", "e": "NA", "v": "NA", "f": "137"}'
echo '{"s": "finished", "d": "500", "t": "NA", "e": "500.0", "v": "2000", "f": "140"}'
echo '{"p": "Merger", "s": "started"}'
printf 'the video' > video.mp4
"#;

fn link(page: &str) -> String {
    format!("https://www.videos.example.org/{page}")
}

/// A computer where the tool is there and up to date, with the page
/// "night", and Downloads open on it, videos accepted
fn computer(name: &str) -> (Host, Arc<Shared>) {
    let host = Host::new(name);
    host.set_env("USER", "lea");
    host.set_env(
        "XDG_RUNTIME_DIR",
        &host.path("/run/user/1000").to_string_lossy(),
    );
    host.program("sh", TOOL);
    tool_arrives("1");
    page(&host, "night.look", &format!("{PICTURE}{LOOK}"));
    page(&host, "night.save", &format!("{PICTURE}{SAVE}"));
    let mut engine = Engine::load(&host.path("/home/lea/Downloads"), &list::state_folder());
    engine.settings.videos = true;
    (host, Arc::new(Shared::new(engine)))
}

/// The tool as its service leaves it
fn tool_arrives(version: &str) {
    let folder = host::file(tool::FOLDER).join("tools").join(version);
    std::fs::create_dir_all(&folder).expect("the tool's folder");
    std::fs::write(folder.join("yt-dlp"), "").expect("the tool");
    let state = json!({ "folder": folder, "version": version, "checked": list::now() });
    let file = host::file(tool::FOLDER).join("state.json");
    std::fs::write(file, state.to_string()).expect("its state");
}

fn page(host: &Host, name: &str, does: &str) {
    host.write(&format!("/site/{name}"), does);
}

/// The window's request
fn asks(shared: &Arc<Shared>, what: &str, request: Value) -> Value {
    crate::answer(shared, what, &request, true)
}

fn looks_at(shared: &Arc<Shared>, page: &str) -> Value {
    asks(shared, "video", json!({ "links": [link(page)] }))["videos"][0].clone()
}

/// "Download" on the page's video, in 1080: its lines
fn saves(shared: &Arc<Shared>, page: &str, whole: bool) -> Vec<u64> {
    let request = json!({ "link": link(page), "whole": whole, "quality": "1080" });
    let answer = asks(shared, "add_video", request);
    let ids = answer["ids"].as_array().expect("lines").iter();
    ids.filter_map(Value::as_u64).collect()
}

/// The lines whose turn it is start
fn starts(shared: &Arc<Shared>) -> Vec<u64> {
    let plan = shared.lock().plan(Instant::now(), true);
    worker::start(shared, plan.clone());
    plan
}

/// The same, to their end
fn runs(shared: &Arc<Shared>) -> Vec<u64> {
    let started = starts(shared);
    wait_for("the end of the lines", || shared.lock().jobs.is_empty());
    started
}

fn line(shared: &Shared, id: u64) -> Item {
    shared.lock().item(id).expect("the line").clone()
}

/// The tool's service: it answers each request in turn, the first after a
/// while, with the tool in place. Gives what it was asked
fn service(first: Duration, answers: Vec<Value>) -> std::thread::JoinHandle<Vec<String>> {
    use std::io::{BufRead, BufReader, Write};
    let socket = host::file(tool::SOCKET);
    std::fs::create_dir_all(socket.parent().expect("a folder")).expect("/run");
    let listener = std::os::unix::net::UnixListener::bind(&socket).expect("the socket");
    std::thread::spawn(host::carried(move || {
        let mut asked = Vec::new();
        for answer in answers {
            let (mut engine, _) = listener.accept().expect("a request");
            let mut request = String::new();
            let mut reader = BufReader::new(engine.try_clone().expect("the request"));
            reader.read_line(&mut request).expect("a line");
            if asked.is_empty() {
                std::thread::sleep(first);
                tool_arrives("2");
            }
            asked.push(request.trim().to_owned());
            // (nobody listens any more after a pause)
            let _ = writeln!(engine, "{answer}");
        }
        asked
    }))
}

#[test]
fn a_page_s_video_arrives_under_its_title() {
    let (host, shared) = computer("video-arrives");
    let seen = looks_at(&shared, "night");
    assert_eq!(seen["title"], "Night / sky");
    assert_eq!(seen["site"], "videos.example.org");
    assert_eq!(
        (&seen["duration"], &seen["top"]),
        (&json!(62), &json!(1080))
    );
    assert_eq!(seen["sizes"]["720"], 4500);
    assert!(seen["picture"].is_string() && seen["list"].is_null());
    let ids = saves(&shared, "night", false);
    // The line is ready before the tool starts: name, size and picture
    let waiting = line(&shared, ids[0]);
    assert_eq!(waiting.name, "Night - sky.mp4");
    assert_eq!(waiting.size, Some(9500));
    assert!(waiting.video.expect("a video").picture);
    assert_eq!(runs(&shared), ids);
    let arrived = line(&shared, ids[0]);
    assert_eq!((arrived.state, arrived.size), (State::Done, Some(9)));
    assert_eq!(arrived.mime, "video/mp4");
    let downloads = host.path("/home/lea/Downloads");
    let video = downloads.join("Night - sky.mp4");
    assert_eq!(std::fs::read(&video).expect("the file"), b"the video");
    assert!(!arrived.part_path().exists());
    assert!(checked_picture(&list::picture_path(ids[0])));
    assert!(matches!(
        shared.lock().events.last(),
        Some(Event::Arrived(_))
    ));
    // The height asked, and the link where no other account can read it
    let calls = host.calls();
    assert!(calls.iter().any(|call| call.contains("res:1080,")));
    assert!(!calls.iter().any(|call| call.contains("videos.example.org")));
    // The page once more: it is known, and comes beside the first one
    assert_eq!(looks_at(&shared, "night")["duplicate"], json!(video));
    assert!(shared.lock().command("again", ids[0]));
    let second = runs(&shared)[0];
    assert_ne!(second, ids[0]);
    let again = line(&shared, second);
    assert_eq!(again.state, State::Done);
    assert!(again.path() != video && again.path().exists() && video.exists());
}

#[test]
fn a_whole_list_comes_one_video_at_a_time() {
    let (host, shared) = computer("video-list");
    page(
        &host,
        "night.list",
        r#"echo '{"_type": "playlist", "title": "Sky nights", "entries": [{"url": "https://www.videos.example.org/night", "title": "Night / sky", "duration": 62}, {"url": "https://www.videos.example.org/moon", "title": "The moon", "duration": 30}]}'"#,
    );
    page(
        &host,
        "moon.save",
        "echo '{\"p\": \"Thumbnail\", \"s\": \"started\"}'\nprintf moon > video.mkv",
    );
    let list = looks_at(&shared, "night")["list"].clone();
    assert_eq!(
        list,
        json!({ "title": "Sky nights", "count": 2, "duration": 92 })
    );
    let ids = saves(&shared, "night", true);
    assert_eq!(ids.len(), 2);
    assert_eq!(line(&shared, ids[1]).name, "The moon.mp4");
    // The same site: one after the other
    assert_eq!(runs(&shared), ids[..1]);
    assert_eq!(runs(&shared), ids[1..]);
    let moon = line(&shared, ids[1]);
    assert_eq!(
        (moon.name.as_str(), moon.state),
        ("The moon.mkv", State::Done)
    );
}

/// What a site answers instead of its video, and what the line then says
#[test]
fn a_video_that_does_not_come_says_why() {
    let (host, shared) = computer("video-refused");
    let says = |words: &str| format!("echo 'ERROR: [site] {words}' >&2; exit 1");
    let id = saves(&shared, "night", false)[0];
    let failures = [
        (says("Private video. Sign in"), Problem::SignIn),
        (says("Video unavailable"), Problem::Missing),
        (says("not available in your country"), Problem::Country),
        // It ends well, with no video, or not one alone
        (
            "echo 'does not pass filter (!is_live)'".into(),
            Problem::Live,
        ),
        (String::new(), Problem::Other),
        ("touch video.mp4 video.mkv".into(), Problem::Other),
        ("touch video.mp4 video.f140.m4a".into(), Problem::Other),
        ("touch video.mp4; chmod +x video.mp4".into(), Problem::Other),
        ("ln -s /etc/passwd video.mp4".into(), Problem::Other),
    ];
    for (does, problem) in failures {
        page(&host, "night.save", &does);
        runs(&shared);
        let failed = line(&shared, id);
        assert_eq!(
            (failed.state, failed.problem),
            (State::Failed, problem),
            "{does}"
        );
        assert!(!failed.part_path().exists(), "{does}");
        assert!(shared.lock().command("again", id));
    }
    // The site asks to slow down, the internet is off, the disk is full:
    // the line waits
    page(
        &host,
        "night.save",
        &says("HTTP Error 429: Too Many Requests"),
    );
    runs(&shared);
    let slow = line(&shared, id);
    assert_eq!(
        (slow.state, slow.step.as_str()),
        (State::Offline, step::SLOW)
    );
    assert_eq!(slow.wait, Some(SLOW_DOWN));
    for (words, state) in [
        ("Unable to download webpage: timed out", State::Offline),
        ("No space left on device", State::Full),
    ] {
        assert!(shared.lock().command("pause", id) && shared.lock().command("resume", id));
        page(&host, "night.save", &says(words));
        runs(&shared);
        assert_eq!(line(&shared, id).state, state, "{words}");
    }
    // Then the site answers
    assert!(shared.lock().command("pause", id) && shared.lock().command("resume", id));
    page(&host, "night.save", &format!("{PICTURE}{SAVE}"));
    runs(&shared);
    assert_eq!(line(&shared, id).state, State::Done);
}

#[test]
fn a_page_without_a_video_says_so() {
    let (host, shared) = computer("video-looks");
    let problem = |page: &str| looks_at(&shared, page)["problem"].clone();
    // A page the tool does not know, or cannot read
    assert_eq!(problem("nothing"), "novideo");
    page(
        &host,
        "odd.look",
        "echo 'ERROR: Unable to extract title' >&2; exit 1",
    );
    assert_eq!(problem("odd"), "novideo");
    page(
        &host,
        "away.look",
        "echo 'ERROR: Connection refused' >&2; exit 1",
    );
    assert_eq!(problem("away"), "offline");
    page(
        &host,
        "now.look",
        r#"echo '{"title": "Now", "live_status": "is_live"}'"#,
    );
    assert_eq!(problem("now"), "live");
    assert_eq!(
        super::look(&shared, "file:///etc/passwd")["problem"],
        "link"
    );
    // Nothing of these looks stays
    let left = std::fs::read_dir(looks_folder())
        .expect("the folder")
        .count();
    assert_eq!(left, 0);
    // The sound alone, without a look before: the name comes with the tool
    page(
        &host,
        "song.save",
        "echo '{\"title\": \"A song\"}'; printf song > video.m4a",
    );
    let request = json!({ "link": link("song"), "sound": true });
    let id = asks(&shared, "add_video", request)["ids"][0]
        .as_u64()
        .expect("a line");
    runs(&shared);
    assert_eq!(line(&shared, id).name, "A song.m4a");
    assert!(
        host.calls()
            .iter()
            .any(|call| call.contains("--audio-format"))
    );
}

/// The site changed its pages: a newer tool is asked for once, and the
/// line starts again with it
#[test]
fn a_site_that_changed_gets_a_newer_tool_once() {
    let (host, shared) = computer("video-changed");
    let changed = "echo 'ERROR: Unable to extract data' >&2; exit 1";
    page(&host, "night.save", changed);
    let id = saves(&shared, "night", false)[0];
    let updated = json!({ "ok": true, "updated": true });
    let nothing = json!({ "ok": true, "updated": false });
    let asked = service(Duration::ZERO, vec![updated.clone(), updated, nothing]);
    runs(&shared);
    assert_eq!(line(&shared, id).state, State::Waiting);
    // It reads the page: the video arrives
    page(&host, "night.save", &format!("{PICTURE}{SAVE}"));
    runs(&shared);
    assert_eq!(line(&shared, id).state, State::Done);
    // The newer one does not either, then there is none
    page(&host, "moon.save", changed);
    let id = saves(&shared, "moon", false)[0];
    runs(&shared);
    runs(&shared);
    assert_eq!(line(&shared, id).problem, Problem::Unreadable);
    assert!(shared.lock().command("again", id));
    runs(&shared);
    assert_eq!(line(&shared, id).problem, Problem::Unreadable);
    assert_eq!(
        asked.join().expect("the service"),
        [r#"{"do":"changed"}"#; 3]
    );
}

/// The newer tool came meanwhile, for another video or since a pause: the
/// service has nothing newer, and the video starts again with it
#[test]
fn a_newer_tool_came_meanwhile() {
    let (host, shared) = computer("video-meanwhile");
    page(
        &host,
        "night.save",
        "echo 'ERROR: Unable to extract data' >&2; exit 1",
    );
    let id = saves(&shared, "night", false)[0];
    let nothing = json!({ "ok": true, "updated": false });
    let asked = service(Duration::ZERO, vec![nothing.clone(), nothing]);
    runs(&shared);
    assert_eq!(line(&shared, id).state, State::Waiting);
    page(&host, "night.save", &format!("{PICTURE}{SAVE}"));
    runs(&shared);
    assert_eq!(line(&shared, id).state, State::Done);
    // Paused as the answer comes: the answer no longer counts
    let paused = tool::ask(Why::Daily, Duration::from_secs(10), &|| true);
    assert_eq!(paused, Err("stopped".to_owned()));
    // ... nor does the newer tool start a paused line again
    shared.lock().ended(id, Err(Failure::Updated), PAUSE);
    assert_eq!(line(&shared, id).state, State::Paused);
    assert_eq!(asked.join().expect("the service").len(), 2);
}

/// Pause, then stop, while a video arrives: the tool ends at once, as the
/// unit it runs in
#[test]
fn a_video_is_paused_then_stopped() {
    let (host, shared) = computer("video-stops");
    host.set_env("INVOCATION_ID", "1");
    // The unit: the program after "--", ended with the unit
    host.program(
        "systemd-run",
        r#"while [ "$1" != -- ]; do shift; done; shift 2
exec /bin/sh "$ROOT/bin/sh" "$@""#,
    );
    host.program("systemctl", "");
    page(
        &host,
        "night.save",
        r#"echo '{"s": "downloading", "d": "4000", "t": "9000", "v": "1000", "f": "137"}'
printf piece > video.f137.mp4.part
exec sleep 100"#,
    );
    let id = saves(&shared, "night", false)[0];
    for command in ["pause", "stop"] {
        starts(&shared);
        wait_for("the first bytes", || line(&shared, id).speed == 1000);
        let running = line(&shared, id);
        assert_eq!((running.got, running.left), (4000, Some(5)));
        let pieces = running.part_path();
        wait_for("the piece", || pieces.join("video.f137.mp4.part").exists());
        let since = Instant::now();
        assert!(shared.lock().command(command, id));
        wait_for(command, || shared.lock().jobs.is_empty());
        assert!(since.elapsed() < Duration::from_secs(5), "{command}");
        // What came stays for later, or goes with the line
        assert_eq!(pieces.exists(), command == "pause");
        if command == "pause" {
            assert_eq!(line(&shared, id).state, State::Paused);
            assert!(shared.lock().command("resume", id));
        }
    }
    assert!(shared.lock().item(id).is_none());
    let calls = host.calls();
    let called = |words: &str| calls.iter().any(|call| call.contains(words));
    assert!(called("--property=MemoryMax=3G"));
    assert!(called(
        "systemctl --user stop --no-block sterenn-downloads-video-"
    ));
    assert!(!called("videos.example.org"));
}

/// The first video of all: the line waits for the tool, and can be paused
/// meanwhile
#[test]
fn the_first_video_waits_for_the_tool() {
    let (host, shared) = computer("video-first");
    std::fs::remove_dir_all(host.path(tool::FOLDER)).expect("no tool");
    assert_eq!(looks_at(&shared, "night")["tool"], "absent");
    let id = saves(&shared, "night", false)[0];
    // Its service does not answer
    runs(&shared);
    assert_eq!(line(&shared, id).state, State::Offline);
    let done = json!({ "ok": true, "updated": true });
    let asked = service(Duration::from_secs(5), vec![done.clone(), done]);
    assert!(shared.lock().command("pause", id) && shared.lock().command("resume", id));
    starts(&shared);
    wait_for("the tool", || line(&shared, id).step == step::LOOK);
    let since = Instant::now();
    assert!(shared.lock().command("pause", id));
    wait_for("the pause", || shared.lock().jobs.is_empty());
    assert!(
        since.elapsed() < Duration::from_secs(3),
        "{:?}",
        since.elapsed()
    );
    assert_eq!(line(&shared, id).state, State::Paused);
    assert!(shared.lock().command("resume", id));
    runs(&shared);
    assert_eq!(line(&shared, id).state, State::Done);
    assert_eq!(asked.join().expect("the service"), [r#"{"do":"get"}"#; 2]);
}

/// A child saves videos when a parent said yes, never one for adults
#[test]
fn a_child_s_videos() {
    let (host, shared) = computer("video-child");
    let rules = |videos: bool| {
        let rules = Rules {
            videos,
            ..Rules::default()
        };
        host.write(&format!("{CONFIG_DIR}/lea.json"), &rules.to_json());
    };
    rules(true);
    let id = saves(&shared, "night", false)[0];
    runs(&shared);
    assert_eq!(line(&shared, id).state, State::Done);
    assert!(
        host.calls()
            .iter()
            .any(|call| call.contains("--age-limit 17"))
    );
    page(
        &host,
        "adults.look",
        r#"echo '{"title": "No", "age_limit": 18}'"#,
    );
    assert_eq!(looks_at(&shared, "adults")["problem"], "adult");
    page(&host, "adults.save", "echo 'Skipping: age limit'");
    let adults = saves(&shared, "adults", false)[0];
    runs(&shared);
    assert_eq!(line(&shared, adults).problem, Problem::Adult);
    // The parent takes it back: nothing starts
    rules(false);
    assert_eq!(looks_at(&shared, "night")["problem"], "off");
    assert!(shared.lock().command("again", adults));
    runs(&shared);
    assert_eq!(line(&shared, adults).problem, Problem::Off);
}

/// A file far larger than the site said is not the video asked for
#[test]
fn a_video_that_never_ends_is_stopped() {
    let (host, shared) = computer("video-large");
    page(
        &host,
        "night.save",
        "echo '{\"title\": \"Night\"}'; truncate -s 600M video.mp4.part; exec sleep 100",
    );
    looks_at(&shared, "night");
    let id = saves(&shared, "night", false)[0];
    runs(&shared);
    assert_eq!(line(&shared, id).problem, Problem::Other);
    assert!(!line(&shared, id).part_path().exists());
}
