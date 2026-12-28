// The service that fetches the video tool, against a web server of the
// test's own: the first time, a newer version, and everything that must
// leave the tool as it was (a file that is not the one signed, an older
// version, no internet).

use super::*;
use std::collections::HashMap;
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use sterenn_core::host::Host;

/// The files of the two projects, by name, and the names asked for
#[derive(Clone)]
struct Projects {
    address: String,
    files: Arc<Mutex<HashMap<String, Vec<u8>>>>,
    asked: Arc<Mutex<Vec<String>>>,
}

impl Projects {
    fn start() -> Projects {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
        let address = format!("http://{}", listener.local_addr().expect("its address"));
        let projects = Projects {
            address,
            files: Arc::default(),
            asked: Arc::default(),
        };
        let serving = projects.clone();
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let mut request = String::new();
                let mut reader = BufReader::new(stream.try_clone().expect("the request"));
                while matches!(reader.read_line(&mut request), Ok(read) if read > 2) {}
                let path = request.split(' ').nth(1).unwrap_or("");
                let name = path.rsplit('/').next().unwrap_or("").to_owned();
                let file = serving.files.lock().expect("files").get(&name).cloned();
                serving.asked.lock().expect("asked").push(name);
                let (code, body) =
                    file.map_or(("404 Not Found", Vec::new()), |body| ("200 OK", body));
                let length = body.len();
                let _ = write!(
                    stream,
                    "HTTP/1.1 {code}\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n"
                );
                let _ = stream.write_all(&body);
            }
        });
        projects
    }

    fn puts(&self, name: &str, bytes: &[u8]) {
        let mut files = self.files.lock().expect("files");
        files.insert(name.to_owned(), bytes.to_owned());
    }

    /// A new build of yt-dlp, with its list signed
    fn builds(&self, host: &Host, version: &str) {
        let yt_dlp = zip(
            host,
            "yt_dlp/version.py",
            &format!("__version__ = '{version}'\n"),
        );
        self.puts("yt-dlp", &std::fs::read(&yt_dlp).expect("the archive"));
        let list = format!("{}  yt-dlp\n", sha256_of(&yt_dlp).expect("its hash"));
        self.puts("SHA2-256SUMS", list.as_bytes());
        self.puts("SHA2-256SUMS.sig", b"good");
    }

    /// The names asked for since the last time
    fn asked(&self) -> Vec<String> {
        std::mem::take(&mut self.asked.lock().expect("asked"))
    }

    fn source(&self, host: &Host) -> Source {
        let archive = zip(host, "deno", "deno itself");
        let bytes = std::fs::read(&archive).expect("the archive");
        let files = self.files.lock().expect("files");
        let deno = files.get("deno.zip").map_or(bytes.len(), Vec::len);
        Source {
            yt_dlp: format!("{}/latest/", self.address),
            deno: format!("{}/deno.zip", self.address),
            deno_sha256: sha256_of(&archive).expect("its hash"),
            deno_size: deno as u64,
        }
    }
}

/// An archive that holds one file. Always the same bytes for the same file
fn zip(host: &Host, name: &str, text: &str) -> PathBuf {
    let path = host.path("/made.zip");
    let made = std::process::Command::new("python3")
        .args([
            "-I",
            "-c",
            "import sys, zipfile\n\
             with zipfile.ZipFile(sys.argv[1], 'w') as z:\n    \
             z.writestr(zipfile.ZipInfo(sys.argv[2]), sys.argv[3])",
        ])
        .arg(&path)
        .args([name, text])
        .status();
    assert!(made.expect("python3").success());
    path
}

/// A computer without the tool, and the projects' files: yt-dlp 2026.12.1
fn computer(name: &str) -> (Host, Projects) {
    let host = Host::new(name);
    std::fs::create_dir_all(host.path(FOLDER)).expect("the service's folder");
    host.write(
        KEY,
        "-----BEGIN PGP PUBLIC KEY BLOCK-----\n\naGVsbG8g\n=abcd\n-----END PGP PUBLIC KEY BLOCK-----\n",
    );
    host.program("python3", "exec python3 \"$@\"");
    // The signature file says whether it is the project's
    host.program(
        "gpgv",
        &format!(
            r#"for sums; do signature="$signed"; signed="$sums"; done
grep -q good "$signature" || exit 1
echo "[GNUPG:] GOODSIG 57CF65933B5A7581 yt-dlp"
echo "[GNUPG:] VALIDSIG {FINGERPRINT} 2026-12-15""#
        ),
    );
    let projects = Projects::start();
    let deno = std::fs::read(zip(&host, "deno", "deno itself")).expect("the archive");
    projects.puts("deno.zip", &deno);
    projects.builds(&host, "2026.12.1");
    (host, projects)
}

fn asks(host: &Host, projects: &Projects, why: &str) -> Value {
    let request = format!("{{\"do\":\"{why}\"}}");
    answer(&request, projects.source(host)).expect("an answer")
}

/// As if the last look at the projects was days ago
fn days_go_by() {
    let mut state = status();
    state.checked -= 3 * 24 * 3600;
    state.tried -= 3 * 24 * 3600;
    let file = host::file(FOLDER).join(STATE);
    std::fs::write(file, state.to_json().to_string()).expect("the state");
}

#[test]
fn the_tool_comes_and_stays_up_to_date() {
    let (host, projects) = computer("tool-comes");
    assert_eq!(status(), Status::default());
    let updated = |yes: bool| json!({ "ok": true, "updated": yes });
    assert_eq!(asks(&host, &projects, "get"), updated(true));
    let first = status();
    assert_eq!(
        (first.version.as_str(), first.deno.as_str()),
        ("2026.12.1", DENO_VERSION)
    );
    assert_eq!(first.for_window()["state"], "ready");
    let folder = first.folder.expect("the tool");
    let deno = folder.join("deno");
    assert_eq!(std::fs::read(&deno).expect("deno"), b"deno itself");
    let mode = |path: &Path| path.metadata().expect("a file").permissions().mode() & 0o777;
    assert_eq!((mode(&deno), mode(&folder.join("yt-dlp"))), (0o755, 0o644));
    assert_eq!(projects.asked().len(), 4);
    // It is there: nothing is asked for, whoever saves a video today
    for why in ["get", "daily", "changed", "now"] {
        assert_eq!(asks(&host, &projects, why), updated(false));
    }
    assert!(projects.asked().is_empty());
    // Days later: the same version, only its list is read
    days_go_by();
    assert_eq!(asks(&host, &projects, "daily"), updated(false));
    assert_eq!(projects.asked(), ["SHA2-256SUMS", "SHA2-256SUMS.sig"]);
    // Two newer ones, days apart: Deno stays, and the version before for
    // the videos under way
    for version in ["2026.12.2", "2026.12.3"] {
        days_go_by();
        projects.builds(&host, version);
        assert_eq!(asks(&host, &projects, "daily"), updated(true));
        assert_eq!(status().version, version);
        assert!(!projects.asked().contains(&"deno.zip".to_owned()));
    }
    let tools = std::fs::read_dir(host.path(FOLDER).join("tools")).expect("the tools");
    assert_eq!(tools.count(), 2);
    assert!(!folder.exists());
    // An older one served again is not taken
    days_go_by();
    projects.builds(&host, "2026.12.2");
    assert_eq!(asks(&host, &projects, "daily"), updated(false));
    assert_eq!(status().version, "2026.12.3");
}

/// What must never be put in place, and what the engines are told
#[test]
fn a_file_that_is_not_the_projects_is_refused() {
    let (host, projects) = computer("tool-refused");
    let refused = |what: &str, word: &str| {
        let failed = json!({ "ok": false, "error": word });
        assert_eq!(asks(&host, &projects, "get"), failed, "{what}");
        let state = status();
        assert_eq!(
            (state.folder, state.failed.as_str()),
            (None, word),
            "{what}"
        );
        let left = std::fs::read_dir(host.path(FOLDER)).expect("the folder");
        assert_eq!(left.count(), 2, "{what}: the lock and the state alone");
        projects.asked();
        // Asked again at once: the same answer, nothing is fetched
        assert_eq!(asks(&host, &projects, "get"), failed, "{what}");
        assert!(projects.asked().is_empty(), "{what}");
        std::fs::remove_file(host.path(FOLDER).join(STATE)).expect("the state");
    };
    projects.puts("SHA2-256SUMS.sig", b"another key");
    refused("a list signed by someone else", "signature");
    projects.puts("SHA2-256SUMS.sig", b"good");
    projects.puts("yt-dlp", b"not the file listed");
    refused("another yt-dlp", "signature");
    projects.puts("SHA2-256SUMS", b"nothing here\n");
    refused("a list without yt-dlp", "other");
    projects.puts("SHA2-256SUMS", &vec![b'x'; MOST_LIST as usize + 1]);
    refused("a list that never ends", "other");
    projects.builds(&host, "2026.12.1");
    let archive = zip(&host, "deno", "something else");
    projects.puts("deno.zip", &std::fs::read(archive).expect("the archive"));
    refused("another Deno", "signature");
    projects.files.lock().expect("files").clear();
    refused("nothing there", "offline");
    // A request that is not one
    assert!(answer("{\"do\":\"rm\"}", projects.source(&host)).is_none());
}

/// A tool already there goes on when its projects do not answer: the next
/// try comes a quarter of an hour later
#[test]
fn an_update_that_fails_leaves_the_tool() {
    let (host, projects) = computer("tool-offline");
    asks(&host, &projects, "get");
    let before = status();
    days_go_by();
    projects.files.lock().expect("files").clear();
    let failed = json!({ "ok": false, "error": "offline" });
    assert_eq!(asks(&host, &projects, "daily"), failed);
    let state = status();
    assert_eq!(
        (state.folder, state.version),
        (before.folder, before.version)
    );
    projects.builds(&host, "2026.12.2");
    projects.asked();
    assert_eq!(asks(&host, &projects, "daily")["updated"], false);
    assert!(projects.asked().is_empty());
    let state = status();
    assert!(!state.due(Why::Daily, state.tried + 14 * 60));
    assert!(state.due(Why::Daily, state.tried + 16 * 60));
}

/// Looked for by a clock that was years ahead: due again at once, never
/// years later
#[test]
fn a_check_dated_ahead_is_due() {
    const NOW: u64 = 1_798_304_400;
    let ahead = NOW + 1_000 * 86_400;
    for (failed, checked, tried) in [("", ahead, 0), ("offline", 0, ahead)] {
        let state = Status {
            checked,
            tried,
            failed: failed.to_owned(),
            ..Status::default()
        };
        assert!(state.due(Why::Daily, NOW), "{failed}");
        assert!(state.due(Why::Now, NOW), "{failed}");
        assert!(!state.due(Why::Get, NOW), "{failed}");
        assert!(!state.due(Why::Daily, ahead + 60), "{failed}");
    }
}
