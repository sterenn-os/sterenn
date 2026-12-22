// Torrents in the engine against a stand-in for the account's torrent
// service: Transmission's JSON-RPC on the account's socket, answered from
// the torrents each test offers, and the root gate that starts and stops
// it. What the engine asks of the service, what the window is told and the
// files that arrive in the Downloads folder are checked.

use super::*;
use crate::downloads_state::PAUSE;
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use sterenn_core::downloads_torrent_gate as gate;
use sterenn_core::host::Host;

pub(crate) const FILM: &str = "c9e15763f722f23e98a29decdfae341b98d53056";
const LINUX: &str = "08ada5a7a6183aae1e09d831df6748d566095a10";
const EVIL: &str = "dd8255ecdc7ca55fb0bbf81323d87062db1f6d1c";

/// One test of the service at a time: its session token and who may
/// download torrents are the engine's (statics), not a test's
static ONE: Mutex<()> = Mutex::new(());

pub(crate) fn one_at_a_time() -> MutexGuard<'static, ()> {
    ONE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Who may download torrents, as the parental rule would say
pub(crate) fn set_permission(permission: Permission) {
    let number = match permission {
        Permission::Adult => 0,
        Permission::Child => 1,
        Permission::Off => 2,
    };
    PERMISSION.store(number, Ordering::Relaxed);
}

/// What the stand-in service holds and was asked
#[derive(Default)]
pub(crate) struct Fake {
    /// Torrents it can add: by the .torrent's base64, or by the hash of a
    /// magnet link
    offered: Vec<(String, Value)>,
    /// The torrents in it, by hash
    pub torrents: BTreeMap<String, Value>,
    pub session: Value,
    /// Each call: its method and parameters
    pub calls: Vec<(String, Value)>,
    /// The session token it wants
    pub token: String,
    /// HTTP statuses the next calls get instead of an answer
    pub fail: Vec<u32>,
    closing: bool,
}

impl Fake {
    fn answer(&mut self, request_line: &str, token: &str, body: &[u8]) -> (u32, String, String) {
        assert!(request_line.starts_with("POST /transmission/rpc "));
        if token != self.token {
            return (
                409,
                format!("X-Transmission-Session-Id: {}\r\n", self.token),
                String::new(),
            );
        }
        if !self.fail.is_empty() {
            return (self.fail.remove(0), String::new(), String::new());
        }
        let request: Value = serde_json::from_slice(body).unwrap();
        assert_eq!(request["jsonrpc"], "2.0");
        let method = request["method"].as_str().unwrap().to_owned();
        let params = request["params"].clone();
        self.calls.push((method.clone(), params.clone()));
        let answer = match self.call(&method, &params) {
            Ok(result) => json!({ "jsonrpc": "2.0", "result": result, "id": request["id"] }),
            Err(said) => json!({
                "jsonrpc": "2.0",
                "error": { "code": -32000, "message": "error", "data": { "error_string": said } },
                "id": request["id"],
            }),
        };
        (200, String::new(), answer.to_string())
    }

    fn call(&mut self, method: &str, params: &Value) -> Result<Value, String> {
        let ids: Vec<String> = params["ids"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_ascii_lowercase)
            .collect();
        match method {
            "session_get" => Ok(self.session.clone()),
            "session_set" => {
                for (key, value) in params.as_object().into_iter().flatten() {
                    self.session[key] = value.clone();
                }
                Ok(json!({}))
            }
            "torrent_add" => {
                let key = params["metainfo"]
                    .as_str()
                    .map(str::to_owned)
                    .or_else(|| torrent_list::magnet_hash(params["filename"].as_str()?))
                    .unwrap_or_default();
                let offered = self
                    .offered
                    .iter()
                    .find(|(known, _)| *known == key)
                    .map(|(_, torrent)| torrent.clone())
                    .ok_or("invalid or corrupt torrent file")?;
                let hash = offered["hash_string"].as_str().unwrap().to_owned();
                // (Transmission writes the hash as it likes: the engine
                // reads it in lower case)
                let told = json!({ "hash_string": hash.to_ascii_uppercase() });
                if self.torrents.contains_key(&hash) {
                    return Ok(json!({ "torrent_duplicate": told }));
                }
                let mut torrent = offered;
                torrent["status"] = json!(0);
                torrent["download_dir"] = params["download_dir"].clone();
                for at in params["files_unwanted"].as_array().into_iter().flatten() {
                    torrent["file_stats"][at.as_u64().unwrap() as usize]["wanted"] = json!(false);
                }
                self.torrents.insert(hash, torrent);
                Ok(json!({ "torrent_added": told }))
            }
            "torrent_get" => Ok(json!({
                "torrents": self
                    .torrents
                    .iter()
                    .filter(|(hash, _)| ids.is_empty() || ids.contains(hash))
                    .map(|(_, torrent)| torrent.clone())
                    .collect::<Vec<_>>(),
            })),
            "torrent_start" | "torrent_stop" | "torrent_set" | "torrent_set_location" => {
                for (_, torrent) in self
                    .torrents
                    .iter_mut()
                    .filter(|(hash, _)| ids.contains(hash))
                {
                    match method {
                        "torrent_start" => torrent["status"] = json!(4),
                        "torrent_stop" => torrent["status"] = json!(0),
                        "torrent_set_location" => {
                            torrent["download_dir"] = params["location"].clone();
                        }
                        _ => set(torrent, params),
                    }
                }
                Ok(json!({}))
            }
            "torrent_remove" => {
                for id in &ids {
                    self.torrents.remove(id);
                }
                Ok(json!({}))
            }
            _ => Err(format!("unknown method {method}")),
        }
    }
}

/// torrent_set: the files wanted or not, and the other settings as given
fn set(torrent: &mut Value, params: &Value) {
    for (key, value) in params.as_object().into_iter().flatten() {
        match key.as_str() {
            "ids" => {}
            "files_wanted" | "files_unwanted" => {
                for at in value.as_array().into_iter().flatten() {
                    let at = at.as_u64().unwrap() as usize;
                    torrent["file_stats"][at]["wanted"] = json!(key == "files_wanted");
                }
            }
            _ => torrent[key] = value.clone(),
        }
    }
}

/// The service, listening on the account's socket
pub(crate) struct Service {
    fake: Arc<Mutex<Fake>>,
    socket: PathBuf,
    serving: Option<std::thread::JoinHandle<()>>,
}

impl Service {
    /// On the socket of the test's host
    pub(crate) fn start() -> Service {
        Service::at(&rpc::socket())
    }

    fn at(socket: &Path) -> Service {
        std::fs::create_dir_all(socket.parent().unwrap()).unwrap();
        let _ = std::fs::remove_file(socket);
        let listener = UnixListener::bind(socket).unwrap();
        let fake = Arc::new(Mutex::new(Fake {
            token: "first".into(),
            session: json!({}),
            ..Fake::default()
        }));
        let serving = {
            let fake = fake.clone();
            std::thread::spawn(move || {
                for stream in listener.incoming() {
                    if !stream.is_ok_and(|stream| serve(&fake, stream)) {
                        break;
                    }
                }
            })
        };
        Service {
            fake,
            socket: socket.to_owned(),
            serving: Some(serving),
        }
    }

    pub(crate) fn lock(&self) -> MutexGuard<'_, Fake> {
        self.fake.lock().unwrap()
    }

    /// The torrent `key` gives (a .torrent's base64, a magnet link's hash)
    pub(crate) fn offer(&self, key: &str, torrent: Value) {
        self.lock().offered.push((key.to_owned(), torrent));
    }

    /// The methods called so far, in order
    pub(crate) fn methods(&self) -> Vec<String> {
        self.lock()
            .calls
            .iter()
            .map(|(method, _)| method.clone())
            .collect()
    }

    /// The parameters of the last call of `method`
    pub(crate) fn last(&self, method: &str) -> Value {
        let fake = self.lock();
        let found = fake.calls.iter().rev().find(|(called, _)| called == method);
        found.map(|(_, params)| params.clone()).unwrap_or_default()
    }
}

impl Drop for Service {
    fn drop(&mut self) {
        self.lock().closing = true;
        let _ = UnixStream::connect(&self.socket);
        if let Some(serving) = self.serving.take() {
            serving.join().unwrap();
        }
        let _ = std::fs::remove_file(&self.socket);
    }
}

/// One HTTP exchange, as curl makes it. False once the service closes
fn serve(fake: &Mutex<Fake>, mut stream: UnixStream) -> bool {
    if fake.lock().unwrap().closing {
        return false;
    }
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut request_line = String::new();
    let _ = reader.read_line(&mut request_line);
    let (mut length, mut token) = (0, String::new());
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 {
            return true;
        }
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        match key.to_ascii_lowercase().as_str() {
            "content-length" => length = value.trim().parse().unwrap(),
            "x-transmission-session-id" => value.trim().clone_into(&mut token),
            "expect" => stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n").unwrap(),
            _ => {}
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).unwrap();
    let (code, headers, answer) = fake.lock().unwrap().answer(&request_line, &token, &body);
    let _ = write!(
        stream,
        "HTTP/1.1 {code} X\r\nContent-Type: application/json\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n{answer}",
        answer.len()
    );
    true
}

/// The root gate (downloads_torrent_gate.rs): starts the service, unless a
/// parent did not allow torrents, and stops it
struct Gate {
    words: Arc<Mutex<Vec<String>>>,
    path: PathBuf,
    serving: Option<std::thread::JoinHandle<()>>,
}

impl Gate {
    fn open(host: &Host, off: bool) -> Gate {
        let path = host.path(gate::SOCKET);
        let _ = std::fs::remove_file(&path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let listener = UnixListener::bind(&path).unwrap();
        let socket = rpc::socket();
        let words = Arc::new(Mutex::new(Vec::new()));
        let heard = words.clone();
        let serving = std::thread::spawn(move || {
            let mut service = None;
            for mut stream in listener.incoming().map_while(Result::ok) {
                let mut line = String::new();
                BufReader::new(&stream).read_line(&mut line).unwrap();
                let word = line.trim().to_owned();
                if word.is_empty() {
                    break;
                }
                let answer = match word.as_str() {
                    _ if off => json!({ "ok": false, "error": "off" }),
                    "start" => {
                        service = Some(Service::at(&socket));
                        json!({ "ok": true })
                    }
                    "stop" => {
                        service = None;
                        json!({ "ok": true })
                    }
                    _ => json!({ "ok": false, "error": "what" }),
                };
                heard.lock().unwrap().push(word);
                writeln!(stream, "{answer}").unwrap();
            }
            drop(service);
        });
        Gate {
            words,
            path,
            serving: Some(serving),
        }
    }

    fn words(&self) -> Vec<String> {
        self.words.lock().unwrap().clone()
    }
}

impl Drop for Gate {
    fn drop(&mut self) {
        if let Ok(mut stream) = UnixStream::connect(&self.path) {
            let _ = writeln!(stream);
        }
        if let Some(serving) = self.serving.take() {
            serving.join().unwrap();
        }
        let _ = std::fs::remove_file(&self.path);
    }
}

/// A torrent as the service tells it, every file arrived
pub(crate) fn torrent(hash: &str, files: &[(&str, u64)]) -> Value {
    let size: u64 = files.iter().map(|(_, size)| size).sum();
    json!({
        "hash_string": hash,
        "metadata_percent_complete": 1.0,
        "files": files
            .iter()
            .map(|(name, size)| json!({ "name": name, "length": size, "bytes_completed": size }))
            .collect::<Vec<_>>(),
        "file_stats": files.iter().map(|_| json!({ "wanted": true })).collect::<Vec<_>>(),
        "left_until_done": 0,
        "size_when_done": size,
        "error": 0,
        "error_string": "",
        "rate_download": 0,
        "rate_upload": 0,
        "uploaded_ever": 0,
        "peers_sending_to_us": 0,
        "eta": -1,
    })
}

pub(crate) fn film() -> Value {
    torrent(FILM, &[("Film/film.mkv", 700), ("Film/film.srt", 3)])
}

pub(crate) fn magnet(hash: &str) -> String {
    format!("magnet:?xt=urn:btih:{hash}&dn=Film")
}

/// An account's engine in the host: its Downloads folder, its state
/// folder, torrents allowed
pub(crate) fn engine(host: &Host) -> Engine {
    host.set_env("HOME", &host.path("/home/lea").to_string_lossy());
    let downloads = host.path("/home/lea/Downloads");
    std::fs::create_dir_all(&downloads).unwrap();
    let mut engine = Engine::load(&downloads, &list::state_folder());
    engine.settings.torrents = true;
    engine
}

/// The window looked at the film by its magnet link, then downloads the
/// files chosen (all: None)
pub(crate) fn film_added(host: &Host, chosen: Option<Vec<u32>>) -> (Service, Shared, u64) {
    let service = Service::start();
    service.offer(FILM, film());
    let shared = Shared::new(engine(host));
    look(&shared, &magnet(FILM), None);
    let ids = add(&mut shared.lock(), FILM, chosen);
    (service, shared, ids[0])
}

/// The service's files of a torrent, as it writes them
fn arrived_in_service(hash: &str, files: &[(&str, usize)]) {
    for (path, size) in files {
        let path = holding(hash).join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, vec![b'x'; *size]).unwrap();
    }
}

#[test]
fn calls_carry_the_service_s_token() {
    let _one = one_at_a_time();
    let _host = Host::new("rpc-token");
    assert!(!rpc::up());
    assert_eq!(rpc::call("session_get", json!({})), Err(Error::Down));
    let service = Service::start();
    assert!(rpc::up());
    service.lock().token = "own".into();
    service.lock().session = json!({ "speed_limit_up": 7 });
    // The token comes with the service's first refusal (409)
    assert_eq!(
        rpc::call("session_get", json!({})).unwrap()["speed_limit_up"],
        7
    );
    // A restarted service has a new one: asked again once
    service.lock().token = "restarted".into();
    assert!(rpc::call("session_get", json!({})).is_ok());
    assert_eq!(service.methods(), ["session_get", "session_get"]);
    // What the service refused, and why
    assert_eq!(
        rpc::call("torrent_nonsense", json!({})),
        Err(Error::Refused("unknown method torrent_nonsense".into()))
    );
    service.lock().fail.push(500);
    assert_eq!(
        rpc::call("session_get", json!({})),
        Err(Error::Refused("HTTP 500".into()))
    );
    // A refusal without a token
    service.lock().fail.push(409);
    assert_eq!(
        rpc::call("session_get", json!({})),
        Err(Error::Refused("no session token".into()))
    );
}

#[test]
fn the_gate_starts_and_stops_the_service() {
    let _one = one_at_a_time();
    let host = Host::new("rpc-gate");
    // No gate: the service cannot start
    assert_eq!(rpc::start(), Err(Error::Down));
    let gate = Gate::open(&host, true);
    assert_eq!(rpc::start(), Err(Error::Off));
    assert_eq!(gate.words(), ["start"]);
    drop(gate);
    let gate = Gate::open(&host, false);
    assert_eq!(rpc::start(), Ok(()));
    assert!(rpc::up());
    // Already up: the gate is not asked again
    assert_eq!(rpc::start(), Ok(()));
    rpc::stop();
    assert!(!rpc::up());
    // Down already: nothing to stop
    rpc::stop();
    assert_eq!(gate.words(), ["start", "stop"]);
}

#[test]
fn a_magnet_link_looked_at() {
    let _one = one_at_a_time();
    let host = Host::new("look-magnet");
    let service = Service::start();
    let mut film = film();
    // The .torrent the service made from the list the others sent
    let made = host.write(
        &format!(
            "/var/lib/sterenn-torrent/{}/torrents/{FILM}.torrent",
            crate::uid()
        ),
        "d4:infod4:name4:Filmee",
    );
    film["torrent_file"] = json!(made);
    service.offer(FILM, film);
    let shared = Shared::new(engine(&host));
    let answer = look(&shared, &magnet(FILM), None);
    assert_eq!(
        answer,
        json!({
            "link": magnet(FILM),
            "torrent": {
                "hash": FILM, "name": "Film", "size": 703, "count": 2, "folder": true,
                "files": [{ "name": "film.mkv", "size": 700 }, { "name": "film.srt", "size": 3 }],
                "line": null,
            },
        })
    );
    // Added stopped, in a folder named by its hash, run only for its list
    assert_eq!(
        service.methods(),
        [
            "torrent_add",
            "torrent_start",
            "torrent_get",
            "torrent_stop"
        ]
    );
    let added = service.last("torrent_add");
    assert_eq!(added["paused"], true);
    assert_eq!(added["filename"], magnet(FILM));
    assert_eq!(added["download_dir"], json!(holding(FILM)));
    assert_eq!(service.lock().torrents[FILM]["status"], 0);
    // Kept for a restart, and for "Download"
    assert_eq!(
        std::fs::read_to_string(saved(FILM, "torrent")).unwrap(),
        "d4:infod4:name4:Filmee"
    );
    assert!(shared.lock().torrent.looks.contains_key(FILM));
    // Looked at again: the service already has it
    assert_eq!(look(&shared, &magnet(FILM), None)["torrent"]["count"], 2);
    assert_eq!(service.methods().len(), 8);
}

#[test]
fn a_torrent_file_looked_at() {
    let _one = one_at_a_time();
    let host = Host::new("look-file");
    let service = Service::start();
    let bytes = b"d8:announce3:url4:infod4:name9:linux.isoee";
    let file = host.write(
        "/home/lea/linux.torrent",
        std::str::from_utf8(bytes).unwrap(),
    );
    service.offer(&base64(bytes), torrent(LINUX, &[("linux.iso", 4000)]));
    let shared = Shared::new(engine(&host));
    let answer = look(&shared, "", Some(&file));
    assert_eq!(answer["link"], json!(file));
    assert_eq!(answer["torrent"]["name"], "linux.iso");
    assert_eq!(answer["torrent"]["folder"], false);
    // Its list is known: never started. Then moved to a folder named by
    // its hash, which only the service could tell
    assert_eq!(
        service.methods(),
        ["torrent_add", "torrent_set_location", "torrent_get"]
    );
    assert_eq!(
        service.last("torrent_set_location")["location"],
        json!(holding(LINUX))
    );
    assert_eq!(std::fs::read(saved(LINUX, "torrent")).unwrap(), bytes);
    // Downloaded, it gets a magnet link to copy
    let ids = add(&mut shared.lock(), LINUX, None);
    let engine = shared.lock();
    let item = engine.item(ids[0]).unwrap();
    assert!(
        item.link
            .starts_with(&format!("magnet:?xt=urn:btih:{LINUX}"))
    );
    assert_eq!(item.size, Some(4000));
}

#[test]
fn torrents_that_cannot_be_looked_at() {
    let _one = one_at_a_time();
    let host = Host::new("look-refused");
    let service = Service::start();
    // Paths that would leave its folder: refused, and it leaves the service
    service.offer(EVIL, torrent(EVIL, &[("../evil", 1)]));
    let shared = Shared::new(engine(&host));
    let problem = |link: &str, file: Option<&Path>| look(&shared, link, file)["problem"].clone();
    assert_eq!(problem(&magnet(EVIL), None), "torrent");
    assert!(service.lock().torrents.is_empty());
    assert_eq!(service.last("torrent_remove")["delete_local_data"], true);
    // One the service does not take, a magnet link without a hash, a web
    // page, a file too large or not there
    assert_eq!(problem(&magnet(LINUX), None), "torrent");
    assert_eq!(problem("magnet:?dn=Film", None), "torrent");
    assert_eq!(problem("https://example.org/page", None), "other");
    assert_eq!(
        problem("", Some(&host.path("/home/lea/none.torrent"))),
        "torrent"
    );
    // A parent did not allow torrents
    set_permission(Permission::Off);
    assert_eq!(problem(&magnet(FILM), None), "off");
    set_permission(Permission::Adult);
    // The service does not start
    drop(service);
    assert_eq!(problem(&magnet(FILM), None), "offline");
    assert_eq!(shared.lock().torrent.looking, 0);
}

#[test]
fn the_files_chosen_make_one_line() {
    let _one = one_at_a_time();
    let host = Host::new("add");
    let (_service, shared, id) = film_added(&host, Some(vec![1, 1, 5]));
    {
        let engine = shared.lock();
        let item = engine.item(id).unwrap();
        assert_eq!(item.name, "Film");
        assert_eq!(item.size, Some(3));
        assert_eq!(item.state, State::Waiting);
        let line = item.torrent.as_ref().unwrap();
        assert_eq!((line.files, line.chosen, line.folder), (2, 1, true));
    }
    assert_eq!(saved_chosen(FILM), Some(vec![1]));
    assert_eq!(unwanted(FILM, 2), [0]);
    // The same torrent again: the same line, brought forward
    assert_eq!(add(&mut shared.lock(), FILM, None), [id]);
    assert_eq!(shared.lock().items.len(), 1);
    // Not looked at, or no file chosen: nothing
    assert!(add(&mut shared.lock(), LINUX, None).is_empty());
    let mut engine = shared.lock();
    engine.items.clear();
    assert!(add(&mut engine, FILM, Some(vec![7])).is_empty());
    // Every file chosen: nothing left out
    let ids = add(&mut engine, FILM, Some(vec![0, 1]));
    assert_eq!(engine.item(ids[0]).unwrap().size, Some(703));
    engine.items.clear();
    // Torrents not turned on yet
    engine.settings.torrents = false;
    assert!(add(&mut engine, FILM, None).is_empty());
}

#[test]
fn a_torrent_arrives_in_the_downloads_folder() {
    let _one = one_at_a_time();
    let host = Host::new("fetch");
    let (service, shared, id) = film_added(&host, Some(vec![0]));
    arrived_in_service(FILM, &[("Film/film.mkv", 700)]);
    assert_eq!(fetch(&shared, id, &Job::new()), Ok(()));
    // Only the file chosen, held to the engine's settings, started
    let set = service.last("torrent_set");
    assert_eq!(set["files_wanted"], json!([0]));
    assert_eq!(set["files_unwanted"], json!([1]));
    assert_eq!(set["honors_session_limits"], true);
    assert_eq!(set["peer_limit"], 40);
    // Stopped at 100 %, and gone from the service with what it held
    let methods = service.methods();
    let stopped = methods.iter().rposition(|method| method == "torrent_stop");
    let removed = methods
        .iter()
        .rposition(|method| method == "torrent_remove");
    assert!(stopped.unwrap() < removed.unwrap());
    assert!(service.lock().torrents.is_empty());
    assert!(!holding(FILM).exists());
    assert!(!saved(FILM, "json").exists());
    let downloads = host.path("/home/lea/Downloads");
    assert_eq!(
        std::fs::read(downloads.join("Film/film.mkv"))
            .unwrap()
            .len(),
        700
    );
    assert!(!downloads.join("Film/film.srt").exists());
    let engine = shared.lock();
    let item = engine.item(id).unwrap();
    assert_eq!(item.state, State::Done);
    assert_eq!((item.got, item.size), (700, Some(700)));
    assert!(item.step.is_empty());
    assert!(matches!(&engine.events[..], [Event::Arrived(arrived)] if arrived.id == id));
}

#[test]
fn a_line_the_service_lost_comes_back() {
    let _one = one_at_a_time();
    let host = Host::new("fetch-lost");
    let service = Service::start();
    service.offer(FILM, film());
    let shared = Shared::new(engine(&host));
    // A line from before a restart, its list of files still to come
    let id = {
        let mut engine = shared.lock();
        let id = engine.next_id();
        let folder = engine.folder.clone();
        let mut item = Item::new(id, &magnet(FILM), &folder, list::now());
        item.torrent = Some(Torrent {
            hash: FILM.into(),
            ..Torrent::default()
        });
        engine.items.push(item);
        id
    };
    arrived_in_service(FILM, &[("Film/film.mkv", 700), ("Film/film.srt", 3)]);
    assert_eq!(fetch(&shared, id, &Job::new()), Ok(()));
    // Added again from its magnet link, straight into its own folder
    let added = service.last("torrent_add");
    assert_eq!(added["filename"], magnet(FILM));
    assert_eq!(added["download_dir"], json!(holding(FILM)));
    assert!(!service.methods().contains(&"torrent_set_location".into()));
    let engine = shared.lock();
    let item = engine.item(id).unwrap();
    assert_eq!(item.state, State::Done);
    assert_eq!(item.size, Some(703));
    let line = item.torrent.as_ref().unwrap();
    assert_eq!((line.files, line.chosen, line.folder), (2, 2, true));
    let downloads = host.path("/home/lea/Downloads");
    assert!(downloads.join("Film/film.srt").is_file());
}

#[test]
fn a_torrent_on_its_way() {
    let _one = one_at_a_time();
    let host = Host::new("fetch-running");
    let (service, shared, id) = film_added(&host, None);
    {
        let mut fake = service.lock();
        let film = fake.torrents.get_mut(FILM).unwrap();
        film["left_until_done"] = json!(503);
        film["rate_download"] = json!(40_000);
        film["peers_sending_to_us"] = json!(3);
        film["eta"] = json!(12);
    }
    let job = Job::new();
    let fetched = std::thread::scope(|scope| {
        scope.spawn(|| {
            std::thread::sleep(Duration::from_millis(1200));
            job.stop.store(PAUSE, Ordering::Relaxed);
        });
        fetch(&shared, id, &job)
    });
    assert_eq!(fetched, Err(Failure::Stopped));
    // Paused: stopped in the service, what arrived kept
    assert_eq!(service.lock().torrents[FILM]["status"], 0);
    let engine = shared.lock();
    let item = engine.item(id).unwrap();
    assert_eq!((item.got, item.size), (200, Some(703)));
    assert_eq!((item.speed, item.left), (40_000, Some(12)));
    assert!(item.step.is_empty());
    assert_eq!(item.torrent.as_ref().unwrap().sources, 3);
}

#[test]
fn a_torrent_that_cannot_go_on() {
    let _one = one_at_a_time();
    let host = Host::new("fetch-failed");
    let (service, shared, id) = film_added(&host, None);
    // The service could not write: the disk is full
    {
        let mut fake = service.lock();
        let film = fake.torrents.get_mut(FILM).unwrap();
        film["left_until_done"] = json!(503);
        film["error"] = json!(3);
        film["error_string"] = json!("No space left on device");
    }
    assert_eq!(fetch(&shared, id, &Job::new()), Err(Failure::Full));
    assert_eq!(service.lock().torrents[FILM]["status"], 0);
    // A parent's rule: it waits, with what arrived
    set_permission(Permission::Off);
    assert_eq!(
        fetch(&shared, id, &Job::new()),
        Err(Failure::Problem(Problem::Off))
    );
    set_permission(Permission::Adult);
    // Removed from the list while it downloads: gone from the service
    let job = Job::new();
    job.stop.store(DELETE, Ordering::Relaxed);
    assert_eq!(fetch(&shared, id, &job), Err(Failure::Stopped));
    assert!(service.lock().torrents.is_empty());
    // Not a torrent's hash: never sent to the service
    shared
        .lock()
        .item_mut(id)
        .unwrap()
        .torrent
        .as_mut()
        .unwrap()
        .hash = "../x".into();
    assert_eq!(
        fetch(&shared, id, &Job::new()),
        Err(Failure::Problem(Problem::Torrent))
    );
}

#[test]
fn try_again_keeps_only_what_may_resume() {
    let _one = one_at_a_time();
    let host = Host::new("again");
    let (service, shared, id) = film_added(&host, None);
    arrived_in_service(FILM, &[("Film/film.mkv", 700)]);
    let mut engine = shared.lock();
    assert!(!again(&mut engine, id));
    let fail = |engine: &mut Engine, problem: Problem| {
        let item = engine.item_mut(id).unwrap();
        item.state = State::Failed;
        item.problem = problem;
        item.got = 200;
        item.clone()
    };
    // No source for a day: what arrived stays for "Try again"
    let item = fail(&mut engine, Problem::NoSource);
    forget(&item);
    assert!(holding(FILM).exists());
    assert!(again(&mut engine, id));
    let item = engine.item(id).unwrap();
    assert_eq!(
        (item.state, item.problem, item.got),
        (State::Waiting, Problem::None, 200)
    );
    // Any other failure starts again from nothing
    let item = fail(&mut engine, Problem::Torrent);
    assert!(again(&mut engine, id));
    assert_eq!(engine.item(id).unwrap().got, 0);
    forget(&item);
    assert!(!holding(FILM).exists());
    assert!(service.lock().torrents.is_empty());
}

#[test]
fn base64_as_the_service_reads_it() {
    assert_eq!(base64(b""), "");
    assert_eq!(base64(b"f"), "Zg==");
    assert_eq!(base64(b"fo"), "Zm8=");
    assert_eq!(base64(b"foo"), "Zm9v");
    assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    assert_eq!(base64(&[0xff, 0xfe, 0x00]), "//4A");
}

#[test]
fn a_file_gets_a_magnet_link() {
    let hash = "c9e15763f722f23e98a29decdfae341b98d53056";
    let link = magnet_for(hash, "Big Buck Bunny");
    assert_eq!(
        link,
        format!("magnet:?xt=urn:btih:{hash}&dn=Big%20Buck%20Bunny")
    );
    assert_eq!(torrent_list::magnet_hash(&link).as_deref(), Some(hash));
    assert_eq!(torrent_list::magnet_name(&link), "Big Buck Bunny");
    let v2 = "ab".repeat(32);
    assert_eq!(torrent_list::magnet_hash(&magnet_for(&v2, "x")), Some(v2));
}

#[test]
fn what_the_window_lists() {
    assert_eq!(inner("Film/sub/a.srt"), "sub/a.srt");
    assert_eq!(inner("linux.iso"), "linux.iso");
    assert!(!is_folder(&[("linux.iso".into(), 1)]));
    assert!(is_folder(&[("Film/a.mkv".into(), 1)]));
    assert!(readable(&[
        ("Film/a.mkv".into(), 1),
        ("Film/b.srt".into(), 2)
    ]));
    assert!(!readable(&[("../a".into(), 1)]));
    let torrent = json!({
        "files": [{"name": "F/a", "length": 5, "bytes_completed": 5}, {"name": "F/b", "length": 3, "bytes_completed": 0}],
        "file_stats": [{"wanted": true}, {"wanted": false}],
    });
    assert_eq!(
        files_of(&torrent),
        vec![
            ("F/a".into(), 5, true, true),
            ("F/b".into(), 3, false, false)
        ]
    );
}
