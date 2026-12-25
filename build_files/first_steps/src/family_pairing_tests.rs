// Linking two computers: what each says of itself, the codes, and a whole
// run on both sides, with the right code and with a wrong one.

use super::*;
use crate::tests::{ME, OFFICE};
use std::sync::mpsc::Sender;

/// One side of a run, on its own computer (a thread with its own host):
/// what it says of itself, and how the run ended there. `run` keeps the
/// hosts of tests running at the same time apart.
fn side(
    run: &str,
    name: &str,
    id: &'static str,
    other: &'static str,
    code: &'static str,
    stream: UnixStream,
    shows: bool,
) -> std::thread::JoinHandle<(End, bool)> {
    let name = name.to_owned();
    let host_name = format!("{name}-{run}");
    std::thread::spawn(move || {
        let host = sterenn_core::host::Host::new(&host_name);
        stream
            .set_read_timeout(Some(Duration::from_millis(250)))
            .unwrap();
        let mut control = Control {
            stream,
            buffer: Vec::new(),
        };
        // (the window stays open: its sender lives to the end)
        let (_window, lines): (Sender<Option<String>>, _) = std::sync::mpsc::channel();
        let key = SigningKey::from_bytes(&[if shows { 1 } else { 2 }; 32]);
        let about = json!({
            "id": id, "name": name, "link_key": "ab".repeat(32),
            "answer_key": hex(key.verifying_key().as_bytes()),
        })
        .to_string();
        let sid = [9u8; 16];
        let end = if shows {
            show(&mut control, &lines, code, &sid, id, &about)
        } else {
            join(&mut control, &lines, STEP, code, &sid, id, &about)
        };
        let kept = host.exists(&format!("/var/lib/sterenn/family-link/links/{other}.json"));
        (end, kept)
    })
}

/// Both sides of a run, the root of each talking straight to the other's
/// (in place of the two link services)
fn run_both(shown: &'static str, typed: &'static str) -> ((End, bool), (End, bool)) {
    let (a, b) = UnixStream::pair().unwrap();
    let showing = side(typed, "pair-office", OFFICE, ME, shown, a, true);
    let typing = side(typed, "pair-laptop", ME, OFFICE, typed, b, false);
    (showing.join().unwrap(), typing.join().unwrap())
}

#[test]
fn the_same_code_links_both_computers() {
    let (office, laptop) = run_both("482915", "482915");
    assert_eq!(office, (End::Linked("pair-laptop".into()), true));
    assert_eq!(laptop, (End::Linked("pair-office".into()), true));
}

#[test]
fn a_wrong_code_links_neither() {
    let (office, laptop) = run_both("482915", "482916");
    assert_eq!(office, (End::Wrong, false));
    assert_eq!(laptop, (End::Wrong, false));
}

#[test]
fn what_the_other_computer_says_of_itself_is_checked() {
    let key = SigningKey::from_bytes(&[7; 32]);
    let good = json!({
        "id": OFFICE, "name": "Office", "link_key": "ab".repeat(32),
        "answer_key": hex(key.verifying_key().as_bytes()),
    });
    assert!(about_them(&good.to_string(), ME).is_some());
    for (field, value) in [
        ("id", json!(ME)),
        ("id", json!("../../etc")),
        ("name", json!("")),
        ("link_key", json!("zz")),
        ("answer_key", json!("00".repeat(31))),
    ] {
        let mut bad = good.clone();
        bad[field] = value;
        assert!(about_them(&bad.to_string(), ME).is_none(), "{field}");
    }
}

#[test]
fn a_code_has_six_random_digits_for_ten_minutes() {
    let codes: Vec<String> = (0..50).map(|_| new_code()).collect();
    for code in &codes {
        assert_eq!(code.len(), 6);
        assert!(code.bytes().all(|b| b.is_ascii_digit()));
    }
    // (each first digit as likely: all fifty under 100000, never)
    assert!(codes.iter().any(|code| !code.starts_with('0')));
    assert_eq!(CODE_FOR.as_secs(), 600);
}

#[test]
fn this_computer_says_its_name_and_keys() {
    let host = sterenn_core::host::Host::new("pair-about");
    let key = SigningKey::from_bytes(&[7; 32]);
    assert!(about_me(ME, &key).is_none());
    let link_key = "/var/lib/sterenn/family-link/service/link.pub";
    host.write(link_key, "not a key");
    assert!(about_me(ME, &key).is_none());
    host.write(link_key, &format!("{}\n", "ab".repeat(32)));
    let about = about_me(ME, &key).unwrap();
    // The other computer takes it
    assert!(about_them(&about, OFFICE).is_some());
}

/// A computer that shows a code it does not know, or that never says the
/// link is made, is not kept
#[test]
fn only_a_computer_that_proves_the_code_is_kept() {
    for (proves, end) in [(false, End::Wrong), (true, End::Failed)] {
        let (mine, theirs) = UnixStream::pair().unwrap();
        let typing = side("proof", "pair-proof", ME, OFFICE, "482915", mine, false);
        let (_window, lines): (Sender<Option<String>>, _) = std::sync::mpsc::channel();
        theirs
            .set_read_timeout(Some(Duration::from_millis(250)))
            .unwrap();
        let mut control = Control {
            stream: theirs,
            buffer: Vec::new(),
        };
        let first = control.next_data(STEP, &lines).unwrap();
        let about = json!({
            "id": OFFICE, "name": "Office", "link_key": "ab".repeat(32),
            "answer_key": hex(SigningKey::from_bytes(&[1; 32]).verifying_key().as_bytes()),
        })
        .to_string();
        let party = Party::new(
            b"482915",
            CHANNEL,
            &[9; 16],
            about.as_bytes(),
            random(),
            false,
        );
        let point = hex(&party.point);
        let said = first["ad"].as_str().unwrap().as_bytes();
        let keys = party.finish(&bytes(&first["y"]).unwrap(), said).unwrap();
        let tag = if proves {
            keys.tag().to_vec()
        } else {
            vec![0; 64]
        };
        control.send_data(&json!({"y": point, "ad": about, "tag": hex(&tag)}));
        control.next_data(STEP, &lines).ok();
        control.send_data(&json!({"done": false}));
        assert_eq!(typing.join().unwrap(), (end, false), "{proves}");
    }
}

#[test]
fn a_message_is_whole_short_and_in_time() {
    let (mine, mut theirs) = UnixStream::pair().unwrap();
    mine.set_read_timeout(Some(Duration::from_millis(50)))
        .unwrap();
    let mut control = Control {
        stream: mine,
        buffer: Vec::new(),
    };
    let (_window, lines): (Sender<Option<String>>, _) = std::sync::mpsc::channel();
    // Nothing comes
    let start = Instant::now();
    assert_eq!(control.next(Duration::from_millis(200), &lines), Err(false));
    assert!(start.elapsed() >= Duration::from_millis(200));
    // 100 KB is a message, 300 KB without an end is none
    let sent = std::thread::spawn(move || {
        let long = json!({"data": "ab".repeat(50_000)});
        writeln!(theirs, "{long}").unwrap();
        let _ = theirs.write_all(&vec![b'a'; 300 * 1024]);
        theirs
    });
    assert!(control.next(STEP, &lines).unwrap()["data"].is_string());
    assert_eq!(control.next(STEP, &lines), Err(false));
    drop(control);
    sent.join().unwrap();
}

/// A computer where a parent chose Link…: root's run on a thread with its
/// own host (its name, its link service's key), the window's lines coming
/// from `window`. Gives its link service's control socket.
fn computer(
    name: &'static str,
    window: std::sync::mpsc::Receiver<Option<String>>,
) -> (std::path::PathBuf, std::thread::JoinHandle<End>) {
    let (socket, place) = std::sync::mpsc::channel();
    let run = std::thread::spawn(move || {
        // (its socket's path must stay under 108 bytes: a short name)
        let host = sterenn_core::host::Host::new(name);
        host.write(
            "/etc/machine-info",
            &format!("PRETTY_HOSTNAME=\"{name}\"\n"),
        );
        host.write(
            &format!("{}/service/link.pub", parental_links::DIR),
            &"ab".repeat(32),
        );
        socket.send(host.path(CONTROL)).unwrap();
        run(&window)
    });
    (place.recv().unwrap(), run)
}

/// The link services of both computers: the first finds nobody and shows
/// a code, the second finds it and joins, then each run's messages go to
/// the other. `told` hears "shown" once the code shows and "joined" once
/// the second asked to join. Gives the requests the services had.
fn link_services(
    showing: std::path::PathBuf,
    joining: std::sync::mpsc::Receiver<std::path::PathBuf>,
    told: Sender<&'static str>,
) -> std::thread::JoinHandle<Vec<String>> {
    use std::io::{BufRead, BufReader};
    std::thread::spawn(move || {
        let listen = |path: &std::path::Path| {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::os::unix::net::UnixListener::bind(path).unwrap()
        };
        let next = |lines: &mut std::io::Lines<BufReader<UnixStream>>| -> Value {
            serde_json::from_str(&lines.next().unwrap().unwrap()).unwrap()
        };
        let mut requests = Vec::new();
        let (mut first, _) = listen(&showing).accept().unwrap();
        let mut first_lines = BufReader::new(first.try_clone().unwrap()).lines();
        requests.push(next(&mut first_lines)["op"].to_string());
        writeln!(first, "{}", json!({"op": "found", "list": []})).unwrap();
        let show = next(&mut first_lines);
        requests.push(show["op"].to_string());
        told.send("shown").unwrap();
        let Ok(joining) = joining.recv() else {
            return requests;
        };
        let joining = listen(&joining);
        let accept = || {
            let (stream, _) = joining.accept().unwrap();
            let lines = BufReader::new(stream.try_clone().unwrap()).lines();
            (stream, lines)
        };
        let (mut second, mut second_lines) = accept();
        requests.push(next(&mut second_lines)["op"].to_string());
        // Another computer says that it shows a code too, and is not there
        let found = json!([
            {"session": "ee".repeat(16), "name": "Nobody"},
            {"session": show["session"], "name": show["name"]},
        ]);
        writeln!(second, "{}", json!({"op": "found", "list": found})).unwrap();
        // (each join on a connection of its own)
        let (mut second, mut second_lines) = accept();
        let join = next(&mut second_lines);
        told.send("joined").unwrap();
        requests.push(join["op"].to_string());
        assert_eq!(join["session"], "ee".repeat(16));
        writeln!(second, "{}", json!({"error": "unreachable"})).unwrap();
        let (mut second, mut second_lines) = accept();
        let join = next(&mut second_lines);
        requests.push(join["op"].to_string());
        assert_eq!(join["session"], show["session"]);
        writeln!(second, "{}", json!({"op": "peer"})).unwrap();
        writeln!(first, "{}", json!({"op": "peer"})).unwrap();
        let mut to_second = second.try_clone().unwrap();
        let forward = std::thread::spawn(move || {
            for line in first_lines.map_while(Result::ok) {
                let _ = writeln!(to_second, "{line}");
            }
        });
        for line in second_lines.map_while(Result::ok) {
            let _ = writeln!(first, "{line}");
        }
        forward.join().unwrap();
        requests
    })
}

#[test]
fn two_computers_meet_through_their_link_services() {
    let (_office_window, office_lines) = std::sync::mpsc::channel();
    let (laptop_window, laptop_lines) = std::sync::mpsc::channel();
    let (office_socket, office) = computer("pair-office", office_lines);
    let (joining, laptop_socket) = std::sync::mpsc::channel();
    let (told, hear) = std::sync::mpsc::channel();
    let services = link_services(office_socket, laptop_socket, told);
    assert_eq!(hear.recv(), Ok("shown"));
    let (socket, laptop) = computer("pair-laptop", laptop_lines);
    joining.send(socket).unwrap();
    // The laptop finds the office showing its code, and a code is typed
    // there (not the one shown, which only the office's window sees). The
    // window types once the run found the office: typed again until the
    // run took it.
    let typing = std::thread::spawn(move || {
        while hear.recv_timeout(Duration::from_millis(20)) == Err(RecvTimeoutError::Timeout) {
            let _ = laptop_window.send(Some("12 34 56".into()));
        }
        laptop_window
    });
    let (office, laptop) = (office.join().unwrap(), laptop.join().unwrap());
    drop(typing.join().unwrap());
    // (one chance in a million that it was the code shown)
    assert!(
        matches!(
            (&office, &laptop),
            (End::Wrong, End::Wrong) | (End::Linked(_), End::Linked(_))
        ),
        "{office:?} {laptop:?}"
    );
    assert_eq!(
        services.join().unwrap(),
        ["\"find\"", "\"show\"", "\"find\"", "\"join\"", "\"join\""]
    );
}

#[test]
fn closing_the_window_while_the_code_shows_cancels() {
    let (window, lines) = std::sync::mpsc::channel();
    let (socket, office) = computer("pair-cancel", lines);
    let (nobody_else, nobody) = std::sync::mpsc::channel();
    let (told, hear) = std::sync::mpsc::channel();
    let services = link_services(socket, nobody, told);
    assert_eq!(hear.recv(), Ok("shown"));
    drop(window);
    assert_eq!(office.join().unwrap(), End::Cancelled);
    drop(nobody_else);
    assert_eq!(services.join().unwrap(), ["\"find\"", "\"show\""]);
}

/// A link service that found these computers, for one connection of root's:
/// `told` hears of each request
fn one_that_found(
    socket: std::path::PathBuf,
    found: Value,
    told: Sender<()>,
) -> std::thread::JoinHandle<Vec<Value>> {
    use std::io::{BufRead, BufReader};
    std::thread::spawn(move || {
        std::fs::create_dir_all(socket.parent().unwrap()).unwrap();
        let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        let (mut stream, _) = listener.accept().unwrap();
        let mut asked = Vec::new();
        for line in BufReader::new(stream.try_clone().unwrap()).lines() {
            let Ok(line) = line else {
                break;
            };
            asked.push(serde_json::from_str::<Value>(&line).unwrap());
            told.send(()).unwrap();
            if asked.len() == 1 {
                writeln!(stream, "{}", json!({"op": "found", "list": found})).unwrap();
            }
        }
        asked
    })
}

#[test]
fn a_code_can_show_here_whatever_was_found() {
    let (window, lines) = std::sync::mpsc::channel();
    let (socket, office) = computer("pair-show", lines);
    let found = json!([{"session": "ee".repeat(16), "name": "Nobody"}]);
    let (told, hear) = std::sync::mpsc::channel();
    let service = one_that_found(socket, found, told);
    // The search, then the code showing here: asked for again until the
    // run took it
    hear.recv().unwrap();
    while hear.recv_timeout(Duration::from_millis(20)).is_err() {
        window.send(Some("show".into())).unwrap();
    }
    drop(window);
    assert_eq!(office.join().unwrap(), End::Cancelled);
    let asked = service.join().unwrap();
    assert_eq!(asked.len(), 2);
    assert_eq!(asked[1]["op"], "show");
    assert_eq!(asked[1]["name"], "pair-show");
}

#[test]
fn a_computer_that_could_not_be_told_is_not_kept() {
    let host = sterenn_core::host::Host::new("pair-untold");
    let (stream, other) = UnixStream::pair().unwrap();
    stream
        .set_read_timeout(Some(Duration::from_millis(50)))
        .unwrap();
    let mut control = Control {
        stream,
        buffer: Vec::new(),
    };
    let (_window, lines) = std::sync::mpsc::channel();
    let key = SigningKey::from_bytes(&[2; 32]);
    let about = json!({
        "id": OFFICE, "name": "Office", "link_key": "ab".repeat(32),
        "answer_key": hex(key.verifying_key().as_bytes()),
    })
    .to_string();
    // The other side types the right code, then goes before "done"
    let typing = std::thread::spawn(move || {
        use std::io::{BufRead, BufReader};
        let sid = [9u8; 16];
        let party = Party::new(b"482915", CHANNEL, &sid, about.as_bytes(), random(), true);
        let mut out = other.try_clone().unwrap();
        let mut send = |data: Value| {
            let line = json!({"data": hex(data.to_string().as_bytes())});
            writeln!(out, "{line}").unwrap();
        };
        send(json!({"y": hex(&party.point), "ad": about}));
        let mut line = String::new();
        BufReader::new(&other).read_line(&mut line).unwrap();
        let line: Value = serde_json::from_str(&line).unwrap();
        let reply: Value =
            serde_json::from_slice(&unhex(line["data"].as_str().unwrap()).unwrap()).unwrap();
        let keys = party
            .finish(
                &bytes(&reply["y"]).unwrap(),
                reply["ad"].as_str().unwrap().as_bytes(),
            )
            .unwrap();
        // (reads nothing more: what root says next does not go through)
        other.shutdown(std::net::Shutdown::Read).unwrap();
        send(json!({"tag": hex(&keys.tag())}));
    });
    let end = show(&mut control, &lines, "482915", &[9; 16], ME, "{}");
    typing.join().unwrap();
    assert_eq!(end, End::Failed);
    assert!(!host.exists(&format!("/var/lib/sterenn/family-link/links/{OFFICE}.json")));
    assert!(parental_links::load_peers().is_empty());
}
