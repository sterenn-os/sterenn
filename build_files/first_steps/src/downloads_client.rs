// The window's side of the engine: the list it sends (its socket, one JSON
// line each time something changes), the person's commands, and what the
// window works out from the list: the lines of a page, their days, the
// files no longer there, their thumbnails.

use cosmic::iced::futures::{SinkExt, Stream};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use sterenn_apps::downloads_list::{self as list, Item, Kind, Settings, State};
use sterenn_apps::downloads_torrent_list as torrent_list;

/// What the engine said last
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    pub lines: Vec<Line>,
    pub settings: Settings,
    pub free: u64,
    pub total: u64,
    /// A parent allowed the app (false: nothing starts)
    pub allowed: bool,
    pub browsers: Vec<Seen>,
    /// The video tool, as its service left it
    pub tool: Tool,
    /// A parent did not allow the videos of web pages on this account
    pub videos_off: bool,
    /// Nor torrents, and a child's account, which never sends (Settings
    /// does not offer it)
    pub torrents_off: bool,
    pub child: bool,
    /// The Downloads folder and the one chosen in Settings
    pub place: crate::downloads_folder::Place,
}

/// The video tool (yt-dlp), shared by the accounts of the computer
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tool {
    /// On this computer, ready to use
    pub ready: bool,
    /// On this computer, even while a newer one is fetched
    pub here: bool,
    /// Being fetched (got and total say how far)
    pub fetching: bool,
    /// yt-dlp's version ("2026.12.14.235905")
    pub version: String,
    /// When it was last found up to date (seconds since 1970, 0: never)
    pub checked: u64,
    /// Bytes received and expected while it is fetched
    pub got: u64,
    pub total: u64,
    /// The last try failed
    pub failed: bool,
    /// A window of this account asked for it and waits
    pub busy: bool,
}

/// A browser installed, or that the engine heard from
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Seen {
    pub id: String,
    /// Settings shows it: installed, and a parent lets this account open it
    pub shown: bool,
    /// When it last spoke (0: never)
    pub seen: u64,
    /// Its extension speaks to the engine now
    pub open: bool,
    /// Its extension is there (downloads_connect.rs), or it went
    pub connected: bool,
    pub lost: bool,
    /// Its extension may see private windows
    pub private: bool,
}

impl Snapshot {
    /// The same on the screen: the free space only as the window writes it
    fn looks_like(&self, other: &Snapshot) -> bool {
        let shown = |snapshot: &Snapshot| crate::units::size(snapshot.free);
        let rest = |snapshot: &Snapshot| Snapshot {
            free: 0,
            ..snapshot.clone()
        };
        shown(self) == shown(other) && rest(self) == rest(other)
    }

    /// The browser's own downloads can be paused, resumed or stopped
    pub fn reaches(&self, browser: &str) -> bool {
        self.browsers
            .iter()
            .any(|seen| seen.id == browser && seen.open)
    }
}

/// A line as the window shows it
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub item: Item,
    /// Arrived, then moved or deleted
    pub gone: bool,
    /// The system's thumbnail of the file, when Files made one
    pub thumbnail: Option<PathBuf>,
}

/// What the window knows of each arrived file (there or not, its
/// thumbnail), looked at again after a while
pub type Known = HashMap<(u64, String), (Instant, bool, Option<PathBuf>)>;

impl Snapshot {
    pub fn read(value: &Value, known: &mut Known) -> Snapshot {
        let lines = value
            .get("items")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(Item::from_json)
                    .map(|item| {
                        let (gone, thumbnail) = if item.state == State::Done {
                            look_at(&item, known)
                        } else {
                            (false, None)
                        };
                        // A video's picture, made by the video tool, until
                        // the system has a thumbnail of the file
                        let thumbnail = thumbnail.or_else(|| {
                            item.video
                                .as_ref()
                                .filter(|video| video.picture && !gone)
                                .map(|_| list::picture_path(item.id))
                                .filter(|path| path.is_file())
                        });
                        Line {
                            item,
                            gone,
                            thumbnail,
                        }
                    })
                    .collect()
            })
            .unwrap_or_default();
        let number = |key: &str| value.get(key).and_then(Value::as_u64).unwrap_or(0);
        let tool = value.get("tool").unwrap_or(&Value::Null);
        let tool_number = |key: &str| tool.get(key).and_then(Value::as_u64).unwrap_or(0);
        let tool_text = |key: &str| tool.get(key).and_then(Value::as_str).unwrap_or("");
        Snapshot {
            lines,
            place: crate::downloads_folder::Place::from_json(
                value.get("place").unwrap_or(&Value::Null),
            ),
            settings: Settings::from_json(value.get("settings").unwrap_or(&Value::Null)),
            free: number("free"),
            total: number("total"),
            allowed: value
                .get("allowed")
                .and_then(Value::as_bool)
                .unwrap_or(true),
            browsers: value
                .get("browsers")
                .and_then(Value::as_array)
                .map(|browsers| {
                    browsers
                        .iter()
                        .map(|browser| {
                            let flag =
                                |key: &str| browser.get(key).and_then(Value::as_bool) == Some(true);
                            Seen {
                                id: browser
                                    .get("id")
                                    .and_then(Value::as_str)
                                    .unwrap_or("")
                                    .to_owned(),
                                shown: flag("shown"),
                                seen: browser.get("seen").and_then(Value::as_u64).unwrap_or(0),
                                open: flag("open"),
                                connected: flag("connected"),
                                lost: flag("lost"),
                                private: flag("private"),
                            }
                        })
                        .collect()
                })
                .unwrap_or_default(),
            tool: Tool {
                ready: tool_text("state") == "ready",
                here: tool.get("here").and_then(Value::as_bool) == Some(true),
                fetching: tool_text("state") == "fetching",
                version: tool_text("version").to_owned(),
                checked: tool_number("checked"),
                got: tool_number("got"),
                total: tool_number("total"),
                failed: !tool_text("failed").is_empty(),
                busy: tool.get("busy").and_then(Value::as_bool) == Some(true),
            },
            videos_off: value.get("videos").and_then(Value::as_str) == Some("off"),
            torrents_off: value.get("torrents").and_then(Value::as_str) == Some("off"),
            child: value.get("torrents").and_then(Value::as_str) == Some("child"),
        }
    }
}

/// Whether the file is gone, and its thumbnail: from what was seen less
/// than half a minute ago, else from the disk
fn look_at(item: &Item, known: &mut Known) -> (bool, Option<PathBuf>) {
    let key = (item.id, item.name.clone());
    if let Some((at, gone, thumbnail)) = known.get(&key)
        && at.elapsed() < Duration::from_secs(30)
    {
        return (*gone, thumbnail.clone());
    }
    let path = item.path();
    // A torrent of several files gives a folder
    let folder = item.torrent.as_ref().is_some_and(|torrent| torrent.folder);
    let gone = if folder {
        !path.is_dir()
    } else {
        !path.is_file()
    };
    let thumbnail = if gone || folder {
        None
    } else {
        thumbnail(&path)
    };
    known.insert(key, (Instant::now(), gone, thumbnail.clone()));
    (gone, thumbnail)
}

/// What the engine's watch gives the window
#[derive(Clone, Debug)]
pub enum Watched {
    List(Box<Snapshot>),
    /// No engine to speak to (it starts again by its socket at the next try)
    Lost,
}

/// The engine's list, each time it changes, for as long as the window is
/// open. Speaking to the socket starts the engine when it is not running
pub fn watch() -> impl Stream<Item = Watched> {
    cosmic::iced::stream::channel(4, async move |mut output| {
        loop {
            let (sender, mut received) = tokio::sync::mpsc::channel::<Watched>(4);
            let reading = tokio::task::spawn_blocking(move || {
                let Ok(stream) = UnixStream::connect(list::socket_path()) else {
                    return;
                };
                let mut writing = &stream;
                if writeln!(writing, "{}", json!({ "do": "watch" })).is_err() {
                    return;
                }
                // (the engine sends every few seconds: a silence is a lost engine)
                let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
                let mut known = Known::new();
                let mut sent: Option<(Snapshot, Instant)> = None;
                for line in BufReader::new(&stream).lines() {
                    let Ok(line) = line else {
                        return;
                    };
                    let Ok(value) = serde_json::from_str::<Value>(&line) else {
                        continue;
                    };
                    let snapshot = Snapshot::read(&value, &mut known);
                    // (the engine says it again every few seconds: the same
                    // list is drawn again only once a minute, for "Today")
                    if sent.as_ref().is_some_and(|(sent, at)| {
                        sent.looks_like(&snapshot) && at.elapsed() < Duration::from_secs(60)
                    }) {
                        continue;
                    }
                    sent = Some((snapshot.clone(), Instant::now()));
                    if sender
                        .blocking_send(Watched::List(Box::new(snapshot)))
                        .is_err()
                    {
                        return;
                    }
                }
            });
            while let Some(watched) = received.recv().await {
                if output.send(watched).await.is_err() {
                    return;
                }
            }
            let _ = reading.await;
            if output.send(Watched::Lost).await.is_err() {
                return;
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    })
}

/// The engine and the socket that starts it, which systemd leaves off once
/// the engine failed several times in a row
const UNITS: [&str; 2] = ["sterenn-downloads.service", "sterenn-downloads.socket"];

async fn systemctl(args: &[&str]) -> String {
    let output = tokio::process::Command::new("systemctl")
        .arg("--user")
        .args(args)
        .stdin(std::process::Stdio::null())
        .output()
        .await;
    match output {
        Ok(output) => String::from_utf8_lossy(&output.stdout).into_owned(),
        Err(error) => error.to_string(),
    }
}

/// How systemd sees them, for the report of the problem
pub async fn state() -> String {
    let shown = "--property=Id,ActiveState,SubState,Result";
    systemctl(&["show", shown, UNITS[0], UNITS[1]]).await
}

/// "Try again" once the engine was lost: the socket listens again, and the
/// next try of `watch` starts the engine
pub async fn restart() {
    systemctl(&["reset-failed", UNITS[0], UNITS[1]]).await;
    systemctl(&["restart", UNITS[1]]).await;
}

/// Looking at links waits for their sites
pub const WAIT: Duration = Duration::from_secs(60);

/// One request to the engine, and its answer
pub async fn ask(request: Value) -> Result<Value, String> {
    ask_waiting(request, WAIT).await
}

/// A request whose answer takes longer: looking for videos (a minute or
/// two), fetching the video tool (minutes on a slow connection)
pub async fn ask_waiting(request: Value, most: Duration) -> Result<Value, String> {
    tokio::task::spawn_blocking(move || {
        let stream = UnixStream::connect(list::socket_path()).map_err(|error| error.to_string())?;
        stream
            .set_read_timeout(Some(most))
            .map_err(|error| error.to_string())?;
        let mut writing = &stream;
        writeln!(writing, "{request}").map_err(|error| error.to_string())?;
        let mut answer = String::new();
        BufReader::new(&stream)
            .read_line(&mut answer)
            .map_err(|error| error.to_string())?;
        serde_json::from_str::<Value>(&answer).map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

/// A command on a line: "pause", "resume", "first", "stop", "forget",
/// "restore", "again"
pub fn command(what: &str, id: u64) -> Value {
    json!({ "do": what, "id": id })
}

/// What "Add links" found at a link
#[derive(Clone, Debug, PartialEq)]
pub struct Looked {
    pub link: String,
    pub name: String,
    pub size: Option<u64>,
    pub mime: String,
    /// "" when it is a file to download, else why not ("page", "missing"...)
    pub problem: String,
    /// The same file, already in the Downloads folder
    pub duplicate: Option<PathBuf>,
}

impl Looked {
    pub fn read(answer: &Value) -> Vec<Looked> {
        answer
            .get("files")
            .and_then(Value::as_array)
            .map(|files| {
                files
                    .iter()
                    .map(|file| {
                        let text = |key: &str| {
                            file.get(key)
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_owned()
                        };
                        Looked {
                            link: text("link"),
                            name: text("name"),
                            size: file.get("size").and_then(Value::as_u64),
                            mime: text("mime"),
                            problem: text("problem"),
                            duplicate: file
                                .get("duplicate")
                                .and_then(Value::as_str)
                                .map(PathBuf::from),
                        }
                    })
                    .collect()
            })
            .unwrap_or_default()
    }
}

/// What "Add links" found at a torrent's link (or in a .torrent file of
/// this computer)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TorrentLook {
    /// The link as typed (a file's path for a .torrent of this computer)
    pub link: String,
    /// Its info hash, which "Download" names
    pub hash: String,
    pub name: String,
    /// None while a magnet link's list of files has not come
    pub size: Option<u64>,
    /// Several files, or one in a folder: a folder arrives
    pub folder: bool,
    /// Every file's path in the torrent ("sub/file") and size, up to the
    /// number offered one by one (empty beyond)
    pub files: Vec<(String, u64)>,
    pub count: usize,
    /// The line already downloading it
    pub line: Option<u64>,
    /// "" when it can be downloaded, else why not ("torrent", "off"...)
    pub problem: String,
}

impl TorrentLook {
    pub fn read(answer: &Value) -> Vec<TorrentLook> {
        let text = |value: &Value, key: &str| {
            value
                .get(key)
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned()
        };
        let Some(torrents) = answer.get("torrents").and_then(Value::as_array) else {
            return Vec::new();
        };
        torrents
            .iter()
            .map(|look| {
                let torrent = look.get("torrent").unwrap_or(&Value::Null);
                TorrentLook {
                    link: text(look, "link"),
                    hash: text(torrent, "hash"),
                    name: text(torrent, "name"),
                    size: torrent.get("size").and_then(Value::as_u64),
                    folder: torrent.get("folder").and_then(Value::as_bool) == Some(true),
                    files: torrent
                        .get("files")
                        .and_then(Value::as_array)
                        .map(|files| {
                            files
                                .iter()
                                .map(|file| {
                                    let size = file.get("size").and_then(Value::as_u64);
                                    (text(file, "name"), size.unwrap_or(0))
                                })
                                .collect()
                        })
                        .unwrap_or_default(),
                    count: torrent.get("count").and_then(Value::as_u64).unwrap_or(0) as usize,
                    line: torrent.get("line").and_then(Value::as_u64),
                    problem: if torrent.is_object() {
                        text(look, "problem")
                    } else {
                        let problem = text(look, "problem");
                        if problem.is_empty() {
                            "other".to_owned()
                        } else {
                            problem
                        }
                    },
                }
            })
            .collect()
    }
}

/// A torrent's link: a magnet link, a .torrent's web address, or a
/// .torrent file of this computer (file://)
pub fn is_torrent(link: &str) -> bool {
    torrent_list::is_magnet(link)
        || torrent_list::is_torrent_link(link)
        || torrent_file(link).is_some()
}

/// The path of a .torrent file of this computer, from its file:// address
/// or its path
pub fn torrent_file(link: &str) -> Option<PathBuf> {
    let path = match link.strip_prefix("file://") {
        Some(rest) => percent_decoded(rest)?,
        None => link.to_owned(),
    };
    let path = PathBuf::from(path);
    (path.is_absolute()
        && path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("torrent")))
    .then_some(path)
}

/// A path given to the app as one word: its file:// address (a space
/// would cut it in two in Add links). A link stays as it is
pub fn torrent_link(arg: &str) -> String {
    if !arg.starts_with('/') {
        return arg.to_owned();
    }
    let mut link = String::from("file://");
    for byte in arg.bytes() {
        if byte.is_ascii_alphanumeric() || b"/-._~".contains(&byte) {
            link.push(byte as char);
        } else {
            link.push_str(&format!("%{byte:02X}"));
        }
    }
    link
}

/// "%20" and the like, as a file:// address writes them
fn percent_decoded(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'%' {
            let hex = std::str::from_utf8(bytes.get(at + 1..at + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            at += 3;
        } else {
            out.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// What "Add links" found on a web page: its video, or why none
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Video {
    pub link: String,
    pub title: String,
    pub site: String,
    /// Seconds, when the site tells
    pub duration: Option<u64>,
    /// Its picture, made by the video tool
    pub picture: Option<PathBuf>,
    /// The sharpest height it comes in
    pub top: Option<u64>,
    /// What each of the qualities (list::QUALITIES) weighs, when the site
    /// tells
    pub sizes: Vec<Option<u64>>,
    /// The list it is in (two videos at least)
    pub list: Option<VideoList>,
    /// The link is the list's page itself: only the list is offered
    pub list_only: bool,
    /// "" when there is a video to save, else why not ("novideo"...)
    pub problem: String,
    /// The same video, already in the Downloads folder
    pub duplicate: Option<PathBuf>,
    /// The video tool is not on this computer yet
    pub absent: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct VideoList {
    pub title: String,
    pub count: usize,
    /// Every video's length added up, when the site tells them all
    pub duration: Option<u64>,
}

impl Video {
    pub fn read(answer: &Value) -> Vec<Video> {
        let text = |value: &Value, key: &str| {
            value
                .get(key)
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned()
        };
        let Some(videos) = answer.get("videos").and_then(Value::as_array) else {
            return Vec::new();
        };
        videos
            .iter()
            .map(|video| Video {
                link: text(video, "link"),
                title: text(video, "title"),
                site: text(video, "site"),
                duration: video.get("duration").and_then(Value::as_u64),
                picture: video
                    .get("picture")
                    .and_then(Value::as_str)
                    .map(PathBuf::from),
                top: video.get("top").and_then(Value::as_u64),
                sizes: list::QUALITIES
                    .iter()
                    .map(|quality| video["sizes"].get(*quality).and_then(Value::as_u64))
                    .collect(),
                list: video
                    .get("list")
                    .filter(|value| value.is_object())
                    .map(|value| VideoList {
                        title: text(value, "title"),
                        count: value.get("count").and_then(Value::as_u64).unwrap_or(0) as usize,
                        duration: value.get("duration").and_then(Value::as_u64),
                    })
                    .filter(|list| list.count >= 2),
                list_only: video.get("list_only").and_then(Value::as_bool) == Some(true),
                problem: text(video, "problem"),
                duplicate: video
                    .get("duplicate")
                    .and_then(Value::as_str)
                    .map(PathBuf::from),
                absent: video.get("tool").and_then(Value::as_str) == Some("absent"),
            })
            .collect()
    }
}

/// The web links in a text: one per line (or separated by spaces), the
/// same link once
pub fn links_in(text: &str) -> Vec<String> {
    let mut links: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        let word = word.trim_matches(|c: char| matches!(c, '<' | '>' | '"' | '\''));
        let link = list::is_web_link(word) || is_torrent(word);
        if link && !links.iter().any(|link| link == word) {
            links.push(word.to_owned());
        }
    }
    links
}

/// The pages of the window's menu
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    All,
    Kind(Kind),
    Browsers,
    Notifications,
    Settings,
}

/// How a page's arrived files are put in order
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sort {
    Newest,
    Largest,
    Name,
}

/// The lines under way: in the order of the queue, the running first
pub fn under_way<'a>(lines: &'a [Line], page: Page, words: &str) -> Vec<&'a Line> {
    let mut found: Vec<&Line> = lines
        .iter()
        .filter(|line| line.item.state != State::Done)
        .filter(|line| on_page(line, page) && matches(line, words))
        .collect();
    found.sort_by_key(|line| {
        (
            line.item.state != State::Running,
            line.item.order,
            line.item.id,
        )
    });
    found
}

/// The files arrived, in the order asked
pub fn arrived<'a>(lines: &'a [Line], page: Page, words: &str, sort: Sort) -> Vec<&'a Line> {
    let mut found: Vec<&Line> = lines
        .iter()
        .filter(|line| line.item.state == State::Done)
        .filter(|line| on_page(line, page) && matches(line, words))
        .collect();
    match sort {
        Sort::Newest => {
            found.sort_by_key(|line| std::cmp::Reverse((line.item.ended, line.item.id)))
        }
        Sort::Largest => found.sort_by_key(|line| std::cmp::Reverse(line.item.size.unwrap_or(0))),
        Sort::Name => found.sort_by_cached_key(|line| sterenn_apps::i18n::fold(&line.item.name)),
    }
    found
}

fn on_page(line: &Line, page: Page) -> bool {
    match page {
        Page::All | Page::Browsers | Page::Notifications | Page::Settings => true,
        Page::Kind(kind) => line.item.kind() == kind,
    }
}

/// The words searched are in the file's name or its site (case and
/// accents aside)
pub fn matches(line: &Line, words: &str) -> bool {
    let words = sterenn_apps::i18n::fold(words);
    let name = sterenn_apps::i18n::fold(&line.item.name);
    let site = sterenn_apps::i18n::fold(&source(&line.item));
    words
        .split_whitespace()
        .all(|word| name.contains(word) || site.contains(word))
}

/// The days the files arrived, for the groups of a page: today,
/// yesterday, the last seven days, earlier
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum When {
    Today,
    Yesterday,
    ThisWeek,
    Earlier,
}

/// Which group a file that arrived at `ended` (seconds since 1970) is in,
/// `now` and `offset` (the time zone, seconds east of UTC) given
pub fn when(ended: u64, now: u64, offset: i64) -> When {
    let day = |seconds: u64| (seconds as i64 + offset).div_euclid(86_400);
    match day(now) - day(ended) {
        ..=0 => When::Today,
        1 => When::Yesterday,
        2..=6 => When::ThisWeek,
        _ => When::Earlier,
    }
}

/// The time zone's offset now, in seconds east of UTC (date +%z)
pub fn utc_offset() -> i64 {
    let output = std::process::Command::new("date").arg("+%z").output();
    let text = output.map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned());
    let text = text.unwrap_or_default();
    let sign = if text.starts_with('-') { -1 } else { 1 };
    let digits: String = text.chars().filter(char::is_ascii_digit).collect();
    let (hours, minutes) = digits.split_at(digits.len().min(2));
    sign * (hours.parse::<i64>().unwrap_or(0) * 3600 + minutes.parse::<i64>().unwrap_or(0) * 60)
}

/// The thumbnail freedesktop.org's cache holds for a file (made by Files
/// and the other apps that show pictures): its name is the MD5 of the
/// file's link. The window reads only this small picture, never the file.
pub fn thumbnail(path: &Path) -> Option<PathBuf> {
    use md5::Digest;
    let uri = list::file_uri(path);
    let name: String = md5::Md5::digest(uri.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let cache = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| sterenn_apps::system::home().join(".cache"))
        .join("thumbnails");
    ["large", "x-large", "normal"]
        .iter()
        .map(|size| cache.join(size).join(format!("{name}.png")))
        .find(|thumbnail| thumbnail.is_file())
}

/// Where a line comes from, as the list says it: its site, or "Torrent"
pub fn source(item: &Item) -> String {
    if item.torrent.is_some() {
        sterenn_apps::i18n::tr("Torrent").to_owned()
    } else {
        item.site().to_owned()
    }
}

/// A file's icon as COSMIC Files shows it, from its kind and extension. A
/// folder for a torrent of several files
pub fn icon_name(item: &Item) -> &'static str {
    if item.torrent.as_ref().is_some_and(|torrent| torrent.folder) {
        return "folder";
    }
    let extension = list::extension(&item.name);
    match (item.kind(), extension.as_str()) {
        (Kind::Video, _) => "video-x-generic",
        (Kind::Music, _) => "audio-x-generic",
        (Kind::Picture, _) => "image-x-generic",
        (Kind::Document, "pdf") => "application-pdf",
        (Kind::Document, "odt" | "doc" | "docx" | "rtf") => "x-office-document",
        (Kind::Document, "ods" | "xls" | "xlsx" | "csv") => "x-office-spreadsheet",
        (Kind::Document, "odp" | "ppt" | "pptx") => "x-office-presentation",
        (Kind::Document, _) => "text-x-generic",
        (_, "iso" | "img") => "application-x-cd-image",
        (_, "zip" | "7z" | "rar" | "gz" | "xz" | "bz2" | "zst" | "tar") => "package-x-generic",
        _ if list::is_program(&item.name) => "application-x-executable",
        _ => "text-x-generic",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(id: u64, name: &str, state: State, ended: u64) -> Line {
        let mut item = Item::new(
            id,
            &format!("https://www.school.example.org/{name}"),
            Path::new("/d"),
            0,
        );
        item.name = name.to_owned();
        item.state = state;
        item.ended = ended;
        item.size = Some(id * 10);
        Line {
            item,
            gone: false,
            thumbnail: None,
        }
    }

    #[test]
    fn pages_and_search() {
        let lines = vec![
            line(1, "Éclipse.mp4", State::Done, 100),
            line(2, "atlas.pdf", State::Done, 300),
            line(3, "photos.zip", State::Running, 0),
            line(4, "notes.pdf", State::Paused, 0),
        ];
        let names = |found: Vec<&Line>| {
            found
                .iter()
                .map(|line| line.item.name.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            names(arrived(&lines, Page::All, "", Sort::Newest)),
            ["atlas.pdf", "Éclipse.mp4"]
        );
        assert_eq!(
            names(arrived(&lines, Page::All, "", Sort::Largest)),
            ["atlas.pdf", "Éclipse.mp4"]
        );
        assert_eq!(
            names(arrived(&lines, Page::All, "", Sort::Name)),
            ["atlas.pdf", "Éclipse.mp4"]
        );
        assert_eq!(
            names(arrived(&lines, Page::Kind(Kind::Video), "", Sort::Newest)),
            ["Éclipse.mp4"]
        );
        assert_eq!(
            names(under_way(&lines, Page::All, "")),
            ["photos.zip", "notes.pdf"]
        );
        assert_eq!(
            names(arrived(&lines, Page::All, "eclipse", Sort::Newest)),
            ["Éclipse.mp4"]
        );
        // The site counts as well as the name
        assert_eq!(arrived(&lines, Page::All, "school", Sort::Newest).len(), 2);
        assert!(arrived(&lines, Page::All, "nothing", Sort::Newest).is_empty());
    }

    #[test]
    fn days() {
        let noon = 20_800 * 86_400 + 12 * 3600;
        assert_eq!(when(noon - 3600, noon, 0), When::Today);
        assert_eq!(when(noon - 13 * 3600, noon, 0), When::Yesterday);
        assert_eq!(when(noon - 3 * 86_400, noon, 0), When::ThisWeek);
        assert_eq!(when(noon - 8 * 86_400, noon, 0), When::Earlier);
        // 23:30 then 00:30 in Luxembourg (UTC+1): the day changed there
        let late = 20_800 * 86_400 + 22 * 3600 + 1800;
        assert_eq!(when(late, late + 3600, 3600), When::Yesterday);
        assert_eq!(when(late, late + 3600, 0), When::Today);
    }

    #[test]
    fn links_are_found() {
        let text = "https://a.example/x.iso\n  <https://b.example/y.zip>\nnot a link ftp://c/z https://a.example/x.iso";
        assert_eq!(
            links_in(text),
            ["https://a.example/x.iso", "https://b.example/y.zip"]
        );
    }

    #[test]
    fn thumbnail_names() {
        use md5::Digest;
        // A thumbnail is named after the MD5 of its file's URI
        let digest: String = md5::Md5::digest(b"file:///home/demo/photos/me.png")
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        assert_eq!(digest, "25731b45170272a0e9dfce766ce395bf");
        assert_eq!(
            list::file_uri(Path::new("/home/a/My file#1.png")),
            "file:///home/a/My%20file%231.png"
        );
    }

    #[test]
    fn torrent_links() {
        let magnet = "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567&dn=Atlas";
        assert!(is_torrent(magnet));
        assert!(is_torrent("https://school.example.org/atlas.torrent"));
        assert!(!is_torrent("https://school.example.org/atlas.pdf"));
        assert!(!is_torrent("atlas.torrent"));
        // A path with a space and an accent stays one word, and comes back
        let link = torrent_link("/run/user/1000/doc/ab12/Été 2026.torrent");
        assert_eq!(
            link,
            "file:///run/user/1000/doc/ab12/%C3%89t%C3%A9%202026.torrent"
        );
        assert_eq!(
            links_in(&format!("{link}\n{magnet}")),
            [link.as_str(), magnet]
        );
        assert_eq!(
            torrent_file(&link),
            Some(PathBuf::from("/run/user/1000/doc/ab12/Été 2026.torrent"))
        );
        assert_eq!(torrent_link(magnet), magnet);
        assert_eq!(torrent_file("file:///home/a/notes.txt"), None);
        assert_eq!(torrent_file("file:///home/a/bad%zz.torrent"), None);
    }

    #[test]
    fn torrent_looks() {
        let answer = serde_json::json!({ "ok": true, "torrents": [
            { "link": "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567",
              "torrent": { "hash": "0123456789abcdef0123456789abcdef01234567", "name": "Atlas",
                "size": 300, "count": 2, "folder": true,
                "files": [{ "name": "a.pdf", "size": 100 }, { "name": "b.pdf", "size": 200 }] } },
            { "link": "/home/a/broken.torrent", "problem": "torrent" },
            { "link": "/home/a/odd.torrent" },
        ]});
        let looks = TorrentLook::read(&answer);
        assert_eq!(looks.len(), 3);
        assert_eq!(
            looks[0].files,
            [("a.pdf".to_owned(), 100), ("b.pdf".to_owned(), 200)]
        );
        assert_eq!(
            (looks[0].count, looks[0].size, looks[0].folder),
            (2, Some(300), true)
        );
        assert!(looks[0].problem.is_empty());
        assert_eq!(looks[1].problem, "torrent");
        // Nothing found and no reason: left aside all the same
        assert_eq!(looks[2].problem, "other");
    }
}
