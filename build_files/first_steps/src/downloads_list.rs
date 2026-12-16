// The list of downloads, shared by the engine (sterenn-downloads-engine,
// which keeps it) and the window (sterenn-downloads, which shows it): what a
// line holds, how it reads in JSON on the engine's socket and in its
// journal, the kind of a file, and where things are.

use crate::downloads_torrent_list::Torrent;
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};

/// The launcher's id, also the app's id for the parental controls
pub const APP_ID: &str = "io.github.sterenn_os.Downloads";
/// From this size on a file is "large": two of them at a time
pub const LARGE: u64 = 100_000_000;
/// Finished lines leave the list after this many days
pub const KEPT_DAYS: u64 = 90;

/// The engine's texts (its notifications), for the window's list of
/// texts: both programs share the catalog po/downloads
pub const ENGINE_TEXTS: &[&str] = &[
    "Downloads",
    "Arrived in your Downloads folder.",
    "Your files arrived",
    "notification|Open",
    "notification|Show in folder",
    "notification|Show",
    "The link expired. Start the download again from its site: what arrived is kept.",
    "Not enough room on this computer: {} missing.",
    "A file is arriving",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Its turn has not come yet
    Waiting,
    Running,
    /// No network, or the site did not answer: it starts again by itself
    Offline,
    Paused,
    /// The link no longer gives the file: a new link from the site resumes it
    Expired,
    /// Not enough room on the disk
    Full,
    /// Stopped for good: `problem` says why
    Failed,
    Done,
}

/// Why a download failed
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    None,
    /// The site has no such file (404, 410)
    Missing,
    /// The site wants the person signed in (401, 403)
    Denied,
    /// The link gives a web page, not a file
    Page,
    /// The connection could not be checked, or went from https to http
    Insecure,
    /// The site kept answering with an error
    Server,
    /// The file could not be written in the Downloads folder
    Disk,
    /// Not an http or https link
    Link,
    Other,
    /// A video of a web page: protected against copies (DRM)
    Protected,
    /// Only for people signed in to the site
    SignIn,
    /// A live broadcast, not over yet
    Live,
    /// Not shown in this country
    Country,
    /// For adults only: never saved on a child's account
    Adult,
    /// Videos of web pages are turned off for this account (a parent)
    Off,
    /// The site changed its pages and the video tool cannot read them yet
    Unreadable,
    /// The page holds no video the tool can see
    NoVideo,
    /// A torrent found no source for a day
    NoSource,
    /// A torrent that cannot be read (damaged, or no file to give)
    Torrent,
}

/// What the file is, for the window's menu
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Video,
    Music,
    Picture,
    Document,
    Other,
}

const STATES: [(State, &str); 8] = [
    (State::Waiting, "waiting"),
    (State::Running, "running"),
    (State::Offline, "offline"),
    (State::Paused, "paused"),
    (State::Expired, "expired"),
    (State::Full, "full"),
    (State::Failed, "failed"),
    (State::Done, "done"),
];

const PROBLEMS: [(Problem, &str); 19] = [
    (Problem::None, ""),
    (Problem::Missing, "missing"),
    (Problem::Denied, "denied"),
    (Problem::Page, "page"),
    (Problem::Insecure, "insecure"),
    (Problem::Server, "server"),
    (Problem::Disk, "disk"),
    (Problem::Link, "link"),
    (Problem::Other, "other"),
    (Problem::Protected, "protected"),
    (Problem::SignIn, "signin"),
    (Problem::Live, "live"),
    (Problem::Country, "country"),
    (Problem::Adult, "adult"),
    (Problem::Off, "off"),
    (Problem::Unreadable, "unreadable"),
    (Problem::NoVideo, "novideo"),
    (Problem::NoSource, "nosource"),
    (Problem::Torrent, "torrent"),
];

impl State {
    pub fn word(self) -> &'static str {
        STATES
            .iter()
            .find(|(state, _)| *state == self)
            .map_or("", |(_, word)| word)
    }

    pub fn from_word(word: &str) -> Option<State> {
        STATES
            .iter()
            .find(|(_, w)| *w == word)
            .map(|(state, _)| *state)
    }

    /// Still to arrive, without anyone having to act: the engine stays and
    /// starts again at the next sign-in
    pub fn is_coming(self) -> bool {
        matches!(self, State::Waiting | State::Running | State::Offline)
    }

    /// Not arrived, but kept: the part received is on the disk
    pub fn is_unfinished(self) -> bool {
        !matches!(self, State::Done | State::Failed)
    }
}

impl Problem {
    pub fn word(self) -> &'static str {
        PROBLEMS
            .iter()
            .find(|(problem, _)| *problem == self)
            .map_or("", |(_, word)| word)
    }

    pub fn from_word(word: &str) -> Problem {
        PROBLEMS
            .iter()
            .find(|(_, w)| *w == word)
            .map_or(Problem::Other, |(p, _)| *p)
    }
}

/// One part of a file received at once: bytes start..end, `got` of them
/// already on the disk
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    pub start: u64,
    pub end: u64,
    pub got: u64,
}

impl Part {
    pub fn left(&self) -> u64 {
        self.end - self.start - self.got.min(self.end - self.start)
    }
}

/// What a line saved from a web page holds besides a file's
/// (downloads_video.rs)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Video {
    /// The height asked: "1080", "720", "480", "best"; "sound" for the
    /// sound alone
    pub quality: String,
    /// Seconds, when the site tells
    pub duration: Option<u64>,
    /// Its picture is kept with the list (picture_path)
    pub picture: bool,
}

/// What a video line is doing, beyond its state (not kept)
pub mod step {
    /// The video tool looks at the page
    pub const LOOK: &str = "look";
    /// Picture and sound are put together
    pub const FINISH: &str = "finish";
    /// The site asked to slow down: it resumes by itself (Item::wait)
    pub const SLOW: &str = "slow";
    /// The site changed its pages: the video tool is updated first
    pub const UPDATE: &str = "update";
}

/// A line of the list
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub id: u64,
    /// The link as it was given (for "Copy the address", the duplicates)
    pub link: String,
    /// Where the file comes from once redirected: what the parts ask for
    pub url: String,
    /// The file's name in its folder (its final name once it arrived)
    pub name: String,
    /// The folder it goes to: the Downloads folder
    pub folder: PathBuf,
    pub size: Option<u64>,
    pub got: u64,
    pub state: State,
    pub problem: Problem,
    pub mime: String,
    /// Seconds since 1970 when it was added, and when it arrived (0 before)
    pub added: u64,
    pub ended: u64,
    /// Place in the queue: the smaller comes first
    pub order: u64,
    /// The server sends a part of the file when asked (206)
    pub resumable: bool,
    /// What tells that the server's file did not change (a strong ETag, or
    /// Last-Modified), sent with each resumption (If-Range)
    pub validator: String,
    pub parts: Vec<Part>,
    /// Bytes a second, and seconds left (the engine's estimate, not kept)
    pub speed: u64,
    pub left: Option<u64>,
    /// Connections at work now (not kept)
    pub connections: usize,
    /// The browser it came from (its Flatpak id), "" for a link added here
    pub browser: String,
    /// The browser's own number for it, while the browser runs
    pub key: u64,
    /// The browser receives it itself: the line only shows how it goes
    pub mirror: bool,
    /// The video of a web page, saved by the video tool
    pub video: Option<Video>,
    /// A torrent, received through the account's torrent service
    /// (downloads_torrent_list.rs)
    pub torrent: Option<Torrent>,
    /// What a video line is doing (step::LOOK...), and the seconds before
    /// it resumes by itself (not kept)
    pub step: String,
    pub wait: Option<u64>,
}

impl Item {
    pub fn new(id: u64, link: &str, folder: &Path, added: u64) -> Item {
        Item {
            id,
            link: link.to_owned(),
            url: link.to_owned(),
            name: String::new(),
            folder: folder.to_owned(),
            size: None,
            got: 0,
            state: State::Waiting,
            problem: Problem::None,
            mime: String::new(),
            added,
            ended: 0,
            order: id,
            resumable: false,
            validator: String::new(),
            parts: Vec::new(),
            speed: 0,
            left: None,
            connections: 0,
            browser: String::new(),
            key: 0,
            mirror: false,
            video: None,
            torrent: None,
            step: String::new(),
            wait: None,
        }
    }

    /// The file once arrived
    pub fn path(&self) -> PathBuf {
        self.folder.join(&self.name)
    }

    /// The file while it arrives: "name.part", as the browsers do (a
    /// video's is a folder: the video tool's pieces)
    pub fn part_path(&self) -> PathBuf {
        self.folder.join(format!("{}.part", self.name))
    }

    pub fn kind(&self) -> Kind {
        match &self.video {
            // Until the video tool gives its title: what was asked
            Some(video) if self.name.is_empty() => {
                if video.quality == "sound" {
                    Kind::Music
                } else {
                    Kind::Video
                }
            }
            _ => kind(&self.name, &self.mime),
        }
    }

    /// A video or a torrent counts as a large file, whatever its size
    pub fn is_large(&self) -> bool {
        self.video.is_some()
            || self.torrent.is_some()
            || self.size.is_some_and(|size| size >= LARGE)
    }

    /// The site's name, all the window and the logs show of the link (a
    /// link may hold a key)
    pub fn site(&self) -> &str {
        site(&self.link)
    }

    /// The line in JSON; `kept` leaves out what only matters now (speed,
    /// time left), for the journal
    pub fn to_json(&self, kept: bool) -> Value {
        let mut map = Map::new();
        map.insert("id".into(), json!(self.id));
        map.insert("link".into(), json!(self.link));
        map.insert("url".into(), json!(self.url));
        map.insert("name".into(), json!(self.name));
        map.insert("folder".into(), json!(self.folder.to_string_lossy()));
        map.insert("size".into(), json!(self.size));
        map.insert("got".into(), json!(self.got));
        map.insert("state".into(), json!(self.state.word()));
        map.insert("problem".into(), json!(self.problem.word()));
        map.insert("mime".into(), json!(self.mime));
        map.insert("added".into(), json!(self.added));
        map.insert("ended".into(), json!(self.ended));
        map.insert("order".into(), json!(self.order));
        map.insert("resumable".into(), json!(self.resumable));
        map.insert("validator".into(), json!(self.validator));
        let parts: Vec<Value> = self
            .parts
            .iter()
            .map(|part| json!([part.start, part.end, part.got]))
            .collect();
        map.insert("parts".into(), Value::Array(parts));
        if !self.browser.is_empty() {
            map.insert("browser".into(), json!(self.browser));
            map.insert("key".into(), json!(self.key));
            map.insert("mirror".into(), json!(self.mirror));
        }
        if let Some(video) = &self.video {
            map.insert(
                "video".into(),
                json!({
                    "quality": video.quality,
                    "duration": video.duration,
                    "picture": video.picture,
                }),
            );
        }
        if let Some(torrent) = &self.torrent {
            map.insert("torrent".into(), torrent.to_json(kept));
        }
        if !kept {
            map.insert("speed".into(), json!(self.speed));
            map.insert("left".into(), json!(self.left));
            map.insert("connections".into(), json!(self.connections));
            map.insert("step".into(), json!(self.step));
            map.insert("wait".into(), json!(self.wait));
        }
        Value::Object(map)
    }

    /// A line read back; None when it misses what makes it a line
    pub fn from_json(value: &Value) -> Option<Item> {
        let text = |key: &str| {
            value
                .get(key)
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned()
        };
        let number = |key: &str| value.get(key).and_then(Value::as_u64);
        let parts = value
            .get("parts")
            .and_then(Value::as_array)
            .map(|parts| {
                parts
                    .iter()
                    .filter_map(|part| {
                        let part = part.as_array()?;
                        let at = |n: usize| part.get(n).and_then(Value::as_u64);
                        let (start, end, got) = (at(0)?, at(1)?, at(2)?);
                        (start <= end && got <= end - start).then_some(Part { start, end, got })
                    })
                    .collect()
            })
            .unwrap_or_default();
        let folder = PathBuf::from(text("folder"));
        Some(Item {
            id: number("id")?,
            link: text("link"),
            url: text("url"),
            name: text("name"),
            folder,
            size: number("size"),
            got: number("got").unwrap_or(0),
            state: State::from_word(&text("state"))?,
            problem: Problem::from_word(&text("problem")),
            mime: text("mime"),
            added: number("added").unwrap_or(0),
            ended: number("ended").unwrap_or(0),
            order: number("order").unwrap_or(0),
            resumable: value
                .get("resumable")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            validator: text("validator"),
            parts,
            speed: number("speed").unwrap_or(0),
            left: number("left"),
            connections: number("connections").map_or(0, |n| n.min(64) as usize),
            browser: text("browser"),
            key: number("key").unwrap_or(0),
            mirror: value
                .get("mirror")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            video: value
                .get("video")
                .filter(|video| video.is_object())
                .map(|video| Video {
                    quality: video
                        .get("quality")
                        .and_then(Value::as_str)
                        .filter(|quality| QUALITIES.contains(quality))
                        .unwrap_or("best")
                        .to_owned(),
                    duration: video.get("duration").and_then(Value::as_u64),
                    picture: video.get("picture").and_then(Value::as_bool) == Some(true),
                }),
            torrent: value.get("torrent").and_then(Torrent::from_json),
            step: text("step"),
            wait: number("wait"),
        })
    }
}

/// What the video tool weighs the first time it is fetched, about (yt-dlp
/// and Deno, downloads_tool.rs)
pub const VIDEO_TOOL_SIZE: u64 = 46_000_000;

/// The heights a video can be asked in, the sharpest first, then its sound
/// alone
pub const QUALITIES: &[&str] = &["best", "1080", "720", "480", "sound"];

/// The engine's settings, kept with the list
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    /// "Leave room for the others": about half of the speed measured
    pub room: bool,
    /// "Keep the computer awake" while a file arrives
    pub awake: bool,
    /// "Take over large downloads" from the browsers
    pub take: bool,
    /// The person said yes to saving the videos of web pages (asked once)
    pub videos: bool,
    /// The person said yes to torrents (asked once), and "Also send
    /// torrent pieces" (never on a child's account)
    pub torrents: bool,
    pub send: bool,
    /// The last height picked for a video (QUALITIES), and whether only its
    /// sound was asked: offered first the next time
    pub quality: usize,
    pub sound: bool,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            room: false,
            awake: true,
            take: true,
            videos: false,
            torrents: false,
            send: false,
            // Full HD
            quality: 1,
            sound: false,
        }
    }
}

impl Settings {
    pub fn to_json(self) -> Value {
        json!({
            "room": self.room,
            "awake": self.awake,
            "take": self.take,
            "videos": self.videos,
            "torrents": self.torrents,
            "send": self.send,
            "quality": QUALITIES.get(self.quality).copied().unwrap_or("1080"),
            "sound": self.sound,
        })
    }

    pub fn from_json(value: &Value) -> Settings {
        let default = Settings::default();
        let flag =
            |key: &str, default: bool| value.get(key).and_then(Value::as_bool).unwrap_or(default);
        let quality = value
            .get("quality")
            .and_then(Value::as_str)
            .and_then(|quality| QUALITIES.iter().position(|q| *q == quality))
            .filter(|at| QUALITIES[*at] != "sound")
            .unwrap_or(default.quality);
        Settings {
            room: flag("room", default.room),
            awake: flag("awake", default.awake),
            take: flag("take", default.take),
            videos: flag("videos", default.videos),
            torrents: flag("torrents", default.torrents),
            send: flag("send", default.send),
            quality,
            sound: flag("sound", default.sound),
        }
    }
}

/// The host of a link, without "www.": "example.org"
pub fn site(link: &str) -> &str {
    let rest = link.split_once("://").map_or(link, |(_, rest)| rest);
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = host.rsplit_once('@').map_or(host, |(_, host)| host);
    let host = if host.starts_with('[') {
        host.split_inclusive(']').next().unwrap_or(host)
    } else {
        host.split(':').next().unwrap_or(host)
    };
    host.strip_prefix("www.").unwrap_or(host)
}

/// Only web links: http and https
pub fn is_web_link(link: &str) -> bool {
    let link = link.trim();
    let lower = link.get(..8).unwrap_or(link).to_ascii_lowercase();
    (lower.starts_with("http://") || lower.starts_with("https://"))
        && !site(link).is_empty()
        && !link.chars().any(|c| c.is_whitespace() || c.is_control())
}

const VIDEOS: &[&str] = &[
    "3gp", "avi", "flv", "m2ts", "m4v", "mkv", "mov", "mp4", "mpeg", "mpg", "mts", "ogv", "webm",
    "wmv",
];
const MUSIC: &[&str] = &[
    "aac", "aif", "aiff", "alac", "ape", "flac", "m4a", "mid", "midi", "mka", "mp3", "oga", "ogg",
    "opus", "wav", "wma",
];
const PICTURES: &[&str] = &[
    "avif", "bmp", "cr2", "dng", "gif", "heic", "heif", "ico", "jpeg", "jpg", "jxl", "nef", "png",
    "svg", "tif", "tiff", "webp",
];
const DOCUMENTS: &[&str] = &[
    "csv", "doc", "docx", "epub", "md", "odg", "odp", "ods", "odt", "pdf", "ppt", "pptx", "rtf",
    "txt", "xls", "xlsx",
];
/// Files the system could run: "Open" shows them in their folder instead
const PROGRAMS: &[&str] = &[
    "appimage", "bash", "bat", "bin", "cmd", "com", "csh", "deb", "desktop", "exe", "jar", "js",
    "ksh", "msi", "pl", "ps1", "py", "rb", "rpm", "run", "scr", "sh", "vbs", "zsh",
];

/// The file's extension in lower case ("" without one)
pub fn extension(name: &str) -> String {
    match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() => extension.to_ascii_lowercase(),
        _ => String::new(),
    }
}

/// The kind of a file: its MIME type first, then its extension
pub fn kind(name: &str, mime: &str) -> Kind {
    let mime = mime
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    match mime.split('/').next() {
        Some("video") => return Kind::Video,
        Some("audio") => return Kind::Music,
        Some("image") => return Kind::Picture,
        _ => {}
    }
    if mime == "application/pdf" || mime.starts_with("application/vnd.oasis.opendocument") {
        return Kind::Document;
    }
    let extension = extension(name);
    let extension = extension.as_str();
    if VIDEOS.contains(&extension) {
        Kind::Video
    } else if MUSIC.contains(&extension) {
        Kind::Music
    } else if PICTURES.contains(&extension) {
        Kind::Picture
    } else if DOCUMENTS.contains(&extension) {
        Kind::Document
    } else {
        Kind::Other
    }
}

/// A file the system could run: never opened, only shown in its folder
pub fn is_program(name: &str) -> bool {
    PROGRAMS.contains(&extension(name).as_str())
}

fn home() -> PathBuf {
    std::env::var_os("HOME").map_or_else(|| PathBuf::from("/"), PathBuf::from)
}

fn xdg(variable: &str, default: &str) -> PathBuf {
    std::env::var_os(variable)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| home().join(default))
}

/// The Downloads folder, in the account's language (its user-dirs.dirs)
pub fn downloads_folder() -> PathBuf {
    let home = home();
    let dirs = std::fs::read_to_string(xdg("XDG_CONFIG_HOME", ".config").join("user-dirs.dirs"));
    let named = dirs.ok().and_then(|dirs| {
        let value = dirs
            .lines()
            .find_map(|line| {
                line.trim()
                    .strip_prefix("XDG_DOWNLOAD_DIR")?
                    .trim_start()
                    .strip_prefix('=')
            })?
            .trim()
            .trim_matches('"')
            .to_owned();
        let relative = value.strip_prefix("$HOME/")?;
        let safe = !relative.is_empty() && !relative.split('/').any(|part| part == "..");
        safe.then(|| home.join(relative))
    });
    named.unwrap_or_else(|| home.join("Downloads"))
}

/// The engine's own folder: the list, and the mark that something is still
/// to come (~/.local/state/sterenn-downloads)
pub fn state_folder() -> PathBuf {
    xdg("XDG_STATE_HOME", ".local/state").join("sterenn-downloads")
}

/// The list's file in that folder
pub const LIST: &str = "list.json";

/// The picture of a video line, kept with the list (a JPEG the video tool
/// made from the site's)
pub fn picture_path(id: u64) -> PathBuf {
    state_folder().join("pictures").join(format!("{id}.jpg"))
}

/// Present while a download is still to come: the engine starts at sign-in
/// only then (its unit's ConditionPathExists)
pub const UNFINISHED: &str = "unfinished";

/// The engine's socket for the window, in a folder only the account opens
pub fn socket_path() -> PathBuf {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| std::env::temp_dir().join(format!("sterenn-downloads-{}", uid())));
    runtime.join("sterenn-downloads").join("app.sock")
}

/// A browser whose downloads come here, as Flatpak installs it
pub struct Browser {
    /// Its Flatpak id
    pub id: &'static str,
    pub name: &'static str,
    /// Where, in its own folder (~/.var/app/<id>), it looks for the
    /// programs its extensions may start (native messaging hosts)
    pub hosts: &'static [&'static str],
    /// Our extension, signed for it, where the image installs it from
    pub extension: &'static str,
}

/// The browsers connected so far. Ours comes with its extension (the
/// Firefox policies); the sockets are sterenn-downloads-browser@<id>.socket
pub const BROWSERS: &[Browser] = &[Browser {
    id: "org.mozilla.firefox",
    name: "Firefox",
    hosts: &[
        ".mozilla/native-messaging-hosts",
        "config/mozilla/native-messaging-hosts",
    ],
    extension: "/usr/share/sterenn/firefox/sterenn-downloads.xpi",
}];

pub fn browser(id: &str) -> Option<&'static Browser> {
    BROWSERS.iter().find(|browser| browser.id == id)
}

/// The browser's name for a line ("" for a link added here)
pub fn browser_name(id: &str) -> &str {
    browser(id).map_or(id, |browser| browser.name)
}

/// The extension's id, and the name its browser knows the relay by
pub const EXTENSION_ID: &str = "downloads@sterenn-os.github.io";
pub const HOST_NAME: &str = "io.github.sterenn_os.downloads";

/// Where a browser's relay reaches the engine: a folder Flatpak shares with
/// that browser only ($XDG_RUNTIME_DIR/app/<id>)
pub const BROWSER_SOCKET: &str = "sterenn-downloads.sock";

fn uid() -> String {
    std::fs::metadata("/proc/self")
        .map(|meta| std::os::unix::fs::MetadataExt::uid(&meta).to_string())
        .unwrap_or_default()
}

/// A path as a file:// link, its bytes escaped as RFC 8089 wants
pub fn file_uri(path: &Path) -> String {
    let mut uri = String::from("file://");
    for byte in path.as_os_str().as_encoded_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'-' | b'.' | b'_' | b'~' => {
                uri.push(*byte as char);
            }
            _ => uri.push_str(&format!("%{byte:02X}")),
        }
    }
    uri
}

/// Opens the file manager on the file's folder with the file selected
/// (org.freedesktop.FileManager1), else the folder alone
pub fn show_in_folder(path: &Path) {
    let items = format!("['{}']", file_uri(path).replace('\'', "%27"));
    let shown = std::process::Command::new("gdbus")
        .args([
            "call",
            "--session",
            "--dest",
            "org.freedesktop.FileManager1",
            "--object-path",
            "/org/freedesktop/FileManager1",
            "--method",
            "org.freedesktop.FileManager1.ShowItems",
            &items,
            "",
        ])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success());
    if !shown && let Some(folder) = path.parent() {
        crate::process::spawn("gio", &["open", &folder.to_string_lossy()]);
    }
}

/// Opens a file with its usual app; a file the system could run is only
/// shown in its folder, never run
pub fn open_file(path: &Path) {
    if is_program(&path.to_string_lossy()) || !path.is_file() {
        show_in_folder(path);
    } else {
        crate::process::spawn("gio", &["open", &path.to_string_lossy()]);
    }
}

/// Seconds since 1970
pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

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
        // A video keeps what it was asked; its step only matters now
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
        assert_eq!(Settings::from_json(&settings.to_json()), settings);
        assert!(!Settings::default().send && !Settings::default().torrents);
        assert_eq!(Settings::from_json(&json!({"quality": "sound"})).quality, 1);
    }
}
