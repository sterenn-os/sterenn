// The video tool: yt-dlp, which finds the video of a web page, and Deno,
// which runs the bits of a site's own code some sites need for that. Never
// in the image: a small system service (sterenn-video-tool@.service, its own
// account, no other right) fetches them from their projects the first time
// someone saves a video, keeps them in /var/lib/sterenn-video-tool, readable
// by every account, and updates yt-dlp when videos are saved, at most once a
// day. yt-dlp's list of files is signed by its project (gpgv checks it with
// the key the image holds), Deno's archive is checked against a hash, and a
// version older than the one there is never installed.
//
// Each account's engine asks the service through its socket (one JSON line,
// one answer) and reads where it stands in its state file.

use crate::downloads_fetch::{self as fetch, Take};
use serde_json::{Value, json};
use sha2::Digest;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use sterenn_core::host;

/// The service's folder: the tools, one folder for each version, and its
/// state file
pub const FOLDER: &str = "/var/lib/sterenn-video-tool";
const STATE: &str = "state.json";
/// Where the engines reach the service (sterenn-video-tool.socket)
pub const SOCKET: &str = "/run/sterenn-video-tool.sock";
/// yt-dlp's signing key, as its project publishes it (public.key)
const KEY: &str = "/usr/share/sterenn/video-tool/yt-dlp.asc";
const FINGERPRINT: &str = "AC0CBBE6848D6A873464AF4E57CF65933B5A7581";
/// The nightly builds: the project's advice for people who use it often,
/// as sites change faster than its monthly releases
const YT_DLP: &str = "https://github.com/yt-dlp/yt-dlp-nightly-builds/releases/latest/download/";
/// Deno: the JavaScript runtime yt-dlp prefers, the code it runs has no
/// access to files or the network. Renovate proposes its new releases. The
/// checksum and size of the new zip are written here by hand.
const DENO_VERSION: &str = "2.9.10";
const DENO_SHA256: &str = "8ce63c0f2940d01c56d01c24669876398f2308ace98791f0648e882e09cb2b63";
const DENO_SIZE: u64 = 43_006_120;
/// Where the service finds the tools
struct Source {
    /// The folder of yt-dlp's newest build
    yt_dlp: String,
    /// Deno's archive, its hash and its size
    deno: String,
    deno_sha256: String,
    deno_size: u64,
}

impl Source {
    /// The two projects' own releases
    fn projects() -> Source {
        Source {
            yt_dlp: YT_DLP.to_owned(),
            deno: format!(
                "https://github.com/denoland/deno/releases/download/v{DENO_VERSION}/deno-x86_64-unknown-linux-gnu.zip"
            ),
            deno_sha256: DENO_SHA256.to_owned(),
            deno_size: DENO_SIZE,
        }
    }
}

/// Files fetched, at most
const MOST_LIST: u64 = 64 * 1024;
const MOST_YT_DLP: u64 = 32_000_000;

/// Why the service is asked
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// The tool is needed now: fetched if it is not there
    Get,
    /// A video is saved: a new version, once a day at most
    Daily,
    /// A site no longer reads: a new version, once an hour at most
    Changed,
    /// "Check now" in Settings
    Now,
}

impl Why {
    fn word(self) -> &'static str {
        match self {
            Why::Get => "get",
            Why::Daily => "daily",
            Why::Changed => "changed",
            Why::Now => "now",
        }
    }

    fn from_word(word: &str) -> Option<Why> {
        [Why::Get, Why::Daily, Why::Changed, Why::Now]
            .into_iter()
            .find(|why| why.word() == word)
    }

    /// Seconds since the last check (or the last try) before another one
    fn wait(self, failed: bool) -> u64 {
        match self {
            Why::Get => u64::MAX,
            Why::Daily if failed => 15 * 60,
            Why::Daily => 24 * 3600,
            Why::Changed => 3600,
            Why::Now => 30,
        }
    }
}

/// Where the tool stands, from the service's state file
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    /// The tools' folder, None while they are not there (or this account
    /// may not see them)
    pub folder: Option<PathBuf>,
    /// yt-dlp's version ("2026.12.15.233456") and Deno's
    pub version: String,
    pub deno: String,
    /// When it was last found up to date, and last tried (seconds since 1970)
    pub checked: u64,
    pub tried: u64,
    /// Bytes received and expected, while it fetches
    pub fetching: Option<(u64, u64)>,
    /// The last try failed: "offline", "signature", "disk", "other"
    pub failed: String,
}

impl Status {
    fn from_json(value: &Value) -> Status {
        let text = |key: &str| {
            value
                .get(key)
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned()
        };
        let number = |key: &str| value.get(key).and_then(Value::as_u64).unwrap_or(0);
        let folder = Some(text("folder"))
            .filter(|folder| !folder.is_empty())
            .map(PathBuf::from)
            .filter(|folder| {
                folder.starts_with(host::file(FOLDER)) && folder.join("yt-dlp").is_file()
            });
        let fetching = value.get("fetching").and_then(|fetching| {
            Some((
                fetching.get("got")?.as_u64()?,
                fetching.get("total")?.as_u64()?,
            ))
        });
        Status {
            folder,
            version: text("version"),
            deno: text("deno"),
            checked: number("checked"),
            tried: number("tried"),
            fetching,
            failed: text("failed"),
        }
    }

    fn to_json(&self) -> Value {
        json!({
            "folder": self.folder.as_ref().map(|folder| folder.to_string_lossy()),
            "version": self.version,
            "deno": self.deno,
            "checked": self.checked,
            "tried": self.tried,
            "fetching": self.fetching.map(|(got, total)| json!({ "got": got, "total": total })),
            "failed": self.failed,
        })
    }

    /// Whether the service would look for a newer version now (`now`:
    /// seconds since 1970)
    pub fn due(&self, why: Why, now: u64) -> bool {
        let failed = !self.failed.is_empty();
        let last = if failed { self.tried } else { self.checked };
        // (dated after now, by a clock that was ahead: not known)
        let waited = now
            .checked_sub(last)
            .is_none_or(|since| since >= why.wait(failed));
        why != Why::Get && waited
    }

    /// For the window: "absent", "fetching", "ready"
    pub fn for_window(&self) -> Value {
        let state = if self.fetching.is_some() {
            "fetching"
        } else if self.folder.is_some() {
            "ready"
        } else {
            "absent"
        };
        let (got, total) = self.fetching.unwrap_or((0, 0));
        json!({
            "state": state,
            "here": self.folder.is_some(),
            "version": self.version,
            "checked": self.checked,
            "got": got,
            "total": total,
            "failed": self.failed,
        })
    }
}

/// The tool as the service left it. A child a parent did not allow cannot
/// read the folder: nothing is there for that account.
pub fn status() -> Status {
    status_in(&host::file(FOLDER))
}

fn status_in(folder: &Path) -> Status {
    std::fs::read_to_string(folder.join(STATE))
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .map(|value| Status::from_json(&value))
        .unwrap_or_default()
}

/// Asks the service and waits for its answer: Ok(true) when a new version
/// came, Err with its word when it failed. `stop` is asked three times a
/// second: the service goes on alone ("stopped")
pub fn ask(why: Why, most: Duration, stop: &dyn Fn() -> bool) -> Result<bool, String> {
    let stream = UnixStream::connect(host::file(SOCKET)).map_err(|_| "offline".to_owned())?;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(300)));
    let start = Instant::now();
    let mut writing = &stream;
    writeln!(writing, "{}", json!({ "do": why.word() })).map_err(|_| "other".to_owned())?;
    let mut reader = BufReader::new(&stream);
    let mut line = Vec::new();
    while let Err(error) = reader.read_until(b'\n', &mut line) {
        use std::io::ErrorKind::{TimedOut, WouldBlock};
        if stop() {
            return Err("stopped".to_owned());
        }
        if !matches!(error.kind(), WouldBlock | TimedOut) || start.elapsed() >= most {
            return Err("other".to_owned());
        }
    }
    if stop() {
        return Err("stopped".to_owned());
    }
    let answer: Value = serde_json::from_slice(&line).unwrap_or(Value::Null);
    if answer.get("ok").and_then(Value::as_bool) == Some(true) {
        Ok(answer.get("updated").and_then(Value::as_bool) == Some(true))
    } else {
        Err(answer
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("other")
            .to_owned())
    }
}

/// The most a request may take to come: an engine writes it as it connects,
/// and a connection that says nothing would keep the others out
const ASKED_WITHIN: Duration = Duration::from_secs(5);

/// What was asked on this connection, on one line. None when it did not
/// come in time
fn first_line(mut socket: UnixStream, within: Duration) -> Option<String> {
    let start = Instant::now();
    let mut line = Vec::new();
    let mut byte = [0];
    while line.len() < 1024 {
        let left = within.checked_sub(start.elapsed())?;
        socket
            .set_read_timeout(Some(left.max(Duration::from_millis(1))))
            .ok()?;
        match socket.read(&mut byte) {
            Ok(0) => break,
            Ok(_) if byte[0] == b'\n' => break,
            Ok(_) => line.push(byte[0]),
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return None,
        }
    }
    String::from_utf8(line).ok()
}

/// The service (sterenn-video-tool@.service): one request on its socket
/// (standard input and output), then it ends. Two at once wait for each
/// other (a lock in its folder): the second finds the work done. Its
/// output is the answer alone: what it tells the journal goes to stderr.
pub fn serve() -> i32 {
    use std::os::fd::AsFd;
    let Some(line) = std::io::stdin()
        .as_fd()
        .try_clone_to_owned()
        .ok()
        .and_then(|fd| first_line(UnixStream::from(fd), ASKED_WITHIN))
    else {
        return 1;
    };
    let Some(answer) = answer(&line, Source::projects()) else {
        return 1;
    };
    let mut stdout = std::io::stdout();
    let _ = writeln!(stdout, "{answer}");
    0
}

/// The answer to one request, None when it is not one
fn answer(line: &str, source: Source) -> Option<Value> {
    let request: Value = serde_json::from_str(line).ok()?;
    let why = request
        .get("do")
        .and_then(Value::as_str)
        .and_then(Why::from_word)?;
    let done = Service::new(&host::file(FOLDER), source).and_then(|mut service| service.run(why));
    Some(match done {
        Ok(updated) => json!({ "ok": true, "updated": updated }),
        Err(error) => {
            eprintln!("Video tool: {}", error.0);
            json!({ "ok": false, "error": error.1 })
        }
    })
}

/// A failure: what the journal says, and the word for the engines
#[derive(Debug)]
struct Failed(String, &'static str);

impl Failed {
    fn disk(error: std::io::Error) -> Failed {
        Failed(format!("could not write: {error}"), "disk")
    }
}

struct Service {
    folder: PathBuf,
    source: Source,
    state: Status,
    /// Held while it works: the lock file
    _lock: std::fs::File,
    shown: Instant,
}

impl Service {
    fn new(folder: &Path, source: Source) -> Result<Service, Failed> {
        let lock = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW)
            .open(folder.join("lock"))
            .map_err(Failed::disk)?;
        use std::os::fd::AsRawFd;
        // SAFETY: the file is open for the whole call. flock only reads its
        // descriptor
        if unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX) } != 0 {
            return Err(Failed::disk(std::io::Error::last_os_error()));
        }
        Ok(Service {
            folder: folder.to_owned(),
            source,
            state: status_in(folder),
            _lock: lock,
            shown: Instant::now(),
        })
    }

    fn save(&self) -> Result<(), Failed> {
        write_new(
            &self.folder.join(STATE),
            self.state.to_json().to_string().as_bytes(),
            0o644,
        )
        .map_err(Failed::disk)
    }

    fn run(&mut self, why: Why) -> Result<bool, Failed> {
        let now = sterenn_core::downloads_list::now();
        let here = self.state.folder.is_some() && self.state.deno == DENO_VERSION;
        if here && !self.state.due(why, now) {
            return Ok(false);
        }
        // Not there and failed a moment ago: not 46 MB again at once
        if !here && !self.state.failed.is_empty() && now.abs_diff(self.state.tried) < 60 {
            let word = ["offline", "signature", "disk"]
                .into_iter()
                .find(|word| *word == self.state.failed)
                .unwrap_or("other");
            return Err(Failed("failed a moment ago".into(), word));
        }
        self.state.tried = now;
        let result = self.update();
        self.state.fetching = None;
        match &result {
            Ok(_) => {
                self.state.checked = now;
                self.state.failed.clear();
            }
            Err(error) => self.state.failed = error.1.to_owned(),
        }
        self.save()?;
        self.tidy();
        result
    }

    /// Fetches what is missing or newer, checks it, then puts it in place
    /// in one step: a folder of its own, named after both versions
    fn update(&mut self) -> Result<bool, Failed> {
        let work = self.folder.join(format!("new-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&work);
        std::fs::create_dir(&work).map_err(Failed::disk)?;
        let result = self.update_in(&work);
        let _ = std::fs::remove_dir_all(&work);
        result
    }

    fn update_in(&mut self, work: &Path) -> Result<bool, Failed> {
        let current = self.state.folder.clone();
        let deno_needed = self.state.deno != DENO_VERSION || current.is_none();
        let deno_size = self.source.deno_size;
        let mut expected = if deno_needed { deno_size } else { 0 };
        // A new nightly may come out between the list and the file: the
        // list once more
        let mut fetched = None;
        let nightly = work.join("nightly");
        for _ in 0..2 {
            empty_folder(&nightly).map_err(Failed::disk)?;
            let sums = self.fetch(
                &format!("{}SHA2-256SUMS", self.source.yt_dlp),
                &nightly,
                MOST_LIST,
                (0, 0),
            )?;
            let signature = self.fetch(
                &format!("{}SHA2-256SUMS.sig", self.source.yt_dlp),
                &nightly,
                MOST_LIST,
                (0, 0),
            )?;
            verify_signature(&nightly, &signature, &sums)?;
            let listed = listed_hash(
                &std::fs::read_to_string(&sums).unwrap_or_default(),
                "yt-dlp",
            )
            .ok_or_else(|| Failed("yt-dlp is not in its list".into(), "other"))?;
            let installed = current
                .as_ref()
                .and_then(|folder| sha256_of(&folder.join("yt-dlp")).ok());
            if installed.as_deref() == Some(listed.as_str()) && !deno_needed {
                return Ok(false);
            }
            expected += 3_200_000;
            let file = self.fetch(
                &format!("{}yt-dlp", self.source.yt_dlp),
                &nightly,
                MOST_YT_DLP,
                (0, expected),
            )?;
            if sha256_of(&file).map_err(Failed::disk)? == listed {
                fetched = Some(file);
                break;
            }
            expected -= 3_200_000;
        }
        let file =
            fetched.ok_or_else(|| Failed("yt-dlp is not the file listed".into(), "signature"))?;
        let fresh = yt_dlp_version(&file)?;
        // Never back to an older version (an old file, served again)
        let keep = current
            .as_ref()
            .filter(|_| !self.state.version.is_empty() && !newer(&fresh, &self.state.version));
        if keep.is_some() {
            if newer(&self.state.version, &fresh) {
                eprintln!(
                    "Video tool: {fresh} is older than {}, kept the latter",
                    self.state.version
                );
            }
            if !deno_needed {
                return Ok(false);
            }
        }
        let version = match keep {
            Some(_) => self.state.version.clone(),
            None => fresh,
        };
        let target = work.join("tool");
        std::fs::create_dir(&target).map_err(Failed::disk)?;
        match keep {
            Some(folder) => link_or_copy(&folder.join("yt-dlp"), &target.join("yt-dlp")),
            None => std::fs::rename(&file, target.join("yt-dlp")),
        }
        .map_err(Failed::disk)?;
        let deno = target.join("deno");
        match current.as_ref().filter(|_| !deno_needed) {
            Some(folder) => link_or_copy(&folder.join("deno"), &deno).map_err(Failed::disk)?,
            None => {
                let got = expected.saturating_sub(deno_size);
                let link = self.source.deno.clone();
                let archive = self.fetch(&link, work, deno_size + 1, (got, expected))?;
                if sha256_of(&archive).map_err(Failed::disk)? != self.source.deno_sha256 {
                    return Err(Failed(
                        "Deno is not the archive expected".into(),
                        "signature",
                    ));
                }
                unzip_deno(&archive, &deno)?;
                let _ = std::fs::remove_file(&archive);
            }
        }
        // Read by every account, only Deno runs as a program (yt-dlp is
        // read by python3)
        for (path, mode) in [
            (target.join("yt-dlp"), 0o644),
            (deno, 0o755),
            (target.clone(), 0o755),
        ] {
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
                .map_err(Failed::disk)?;
        }
        let place = self
            .folder
            .join("tools")
            .join(format!("{version}-{DENO_VERSION}"));
        std::fs::create_dir_all(self.folder.join("tools")).map_err(Failed::disk)?;
        if place.exists() {
            let _ = std::fs::remove_dir_all(&place);
        }
        std::fs::rename(&target, &place).map_err(Failed::disk)?;
        let updated = current.as_deref() != Some(place.as_path());
        self.state.folder = Some(place);
        self.state.version = version;
        self.state.deno = DENO_VERSION.to_owned();
        eprintln!(
            "Video tool: yt-dlp {} and Deno {DENO_VERSION} in place",
            self.state.version
        );
        Ok(updated)
    }

    /// A file of the release into the work folder, `most` bytes at most.
    /// `progress`: what came before it and all that is expected, for the
    /// state file the windows follow
    fn fetch(
        &mut self,
        link: &str,
        work: &Path,
        most: u64,
        progress: (u64, u64),
    ) -> Result<PathBuf, Failed> {
        let name = link.rsplit('/').next().unwrap_or("file");
        let path = work.join(name);
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)
            .map_err(Failed::disk)?;
        let mut got = 0u64;
        let mut error = None;
        let shown = progress.1 > 0;
        let result = fetch::request(link, None, "", &mut |_, data| {
            got += data.len() as u64;
            if got > most {
                return Take::Fail(fetch::Failure::Other(0));
            }
            if let Err(failure) = file.write_all(data) {
                error = Some(failure);
                return Take::Fail(fetch::Failure::Disk(std::io::ErrorKind::Other));
            }
            if shown && self.shown.elapsed() >= Duration::from_millis(500) {
                self.shown = Instant::now();
                self.state.fetching = Some((progress.0 + got, progress.1.max(progress.0 + got)));
                let _ = self.save();
            }
            Take::More
        });
        if let Some(error) = error {
            return Err(Failed::disk(error));
        }
        match result {
            Ok(answer) if !answer.cut => Ok(path),
            Ok(_) | Err(fetch::Failure::Other(0)) => {
                Err(Failed(format!("{name}: larger than expected"), "other"))
            }
            Err(failure) => Err(Failed(format!("{name}: {failure:?}"), "offline")),
        }
    }

    /// Only the tools in use and the ones before stay: an engine may still
    /// run the older for a while
    fn tidy(&self) {
        let Ok(entries) = std::fs::read_dir(self.folder.join("tools")) else {
            return;
        };
        let mut folders: Vec<(std::time::SystemTime, PathBuf)> = entries
            .flatten()
            .filter_map(|entry| Some((entry.metadata().ok()?.modified().ok()?, entry.path())))
            .filter(|(_, path)| Some(path) != self.state.folder.as_ref())
            .collect();
        folders.sort();
        let older = folders.len().saturating_sub(1);
        for (_, path) in folders.into_iter().take(older) {
            let _ = std::fs::remove_dir_all(path);
        }
    }
}

/// A folder with nothing in it, whether it was there or not
fn empty_folder(path: &Path) -> std::io::Result<()> {
    if path.exists() {
        std::fs::remove_dir_all(path)?;
    }
    std::fs::create_dir(path)
}

/// The same file in the new folder: a second name for it (Deno weighs
/// 100 MB), a copy where the file system has none
fn link_or_copy(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::hard_link(from, to).or_else(|_| std::fs::copy(from, to).map(|_| ()))
}

/// A file written whole under another name, then put in place
fn write_new(path: &Path, bytes: &[u8], mode: u32) -> std::io::Result<()> {
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(".tmp");
    let temporary = PathBuf::from(temporary);
    let _ = std::fs::remove_file(&temporary);
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(mode)
        .custom_flags(libc::O_NOFOLLOW)
        .open(&temporary)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    std::fs::rename(temporary, path)
}

/// The SHA-256 of a file, in hexadecimal
fn sha256_of(path: &Path) -> std::io::Result<String> {
    use std::io::Read;
    let mut file = std::fs::File::open(path)?;
    let mut hasher = sha2::Sha256::new();
    let mut block = vec![0; 64 * 1024];
    loop {
        let read = file.read(&mut block)?;
        if read == 0 {
            break;
        }
        hasher.update(&block[..read]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

/// A file's hash in a SHA2-256SUMS list ("<hash>  <name>" lines)
fn listed_hash(list: &str, name: &str) -> Option<String> {
    list.lines().find_map(|line| {
        let (hash, file) = line.split_once(char::is_whitespace)?;
        let file = file.trim_start().trim_start_matches('*');
        (file == name && hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()))
            .then(|| hash.to_ascii_lowercase())
    })
}

/// The list is the one yt-dlp's project signed: gpgv with its key alone,
/// and the key's fingerprint in what gpgv says
fn verify_signature(work: &Path, signature: &Path, sums: &Path) -> Result<(), Failed> {
    let armored = std::fs::read_to_string(host::file(KEY))
        .map_err(|error| Failed(format!("{KEY}: {error}"), "other"))?;
    let key = dearmored(&armored).ok_or_else(|| Failed(format!("{KEY}: not a key"), "other"))?;
    let keyring = work.join("yt-dlp.gpg");
    let home = work.join("gnupg");
    std::fs::create_dir(&home).map_err(Failed::disk)?;
    std::fs::set_permissions(&home, std::fs::Permissions::from_mode(0o700))
        .map_err(Failed::disk)?;
    write_new(&keyring, &key, 0o600).map_err(Failed::disk)?;
    let output = host::program("gpgv")
        .arg("--homedir")
        .arg(&home)
        .args(["--status-fd", "1", "--keyring"])
        .arg(&keyring)
        .arg(signature)
        .arg(sums)
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|error| Failed(format!("gpgv: {error}"), "other"))?;
    let said = String::from_utf8_lossy(&output.stdout);
    if output.status.success() && signed_by(&said, FINGERPRINT) {
        Ok(())
    } else {
        Err(Failed(
            "the list of yt-dlp's files is not signed by its project".into(),
            "signature",
        ))
    }
}

/// gpgv's status lines say the signature is good and from this key
fn signed_by(status: &str, fingerprint: &str) -> bool {
    let good = status
        .lines()
        .any(|line| line.starts_with("[GNUPG:] GOODSIG "));
    let valid = status.lines().any(|line| {
        let mut words = line.split_whitespace();
        words.next() == Some("[GNUPG:]")
            && words.next() == Some("VALIDSIG")
            && line
                .split_whitespace()
                .skip(2)
                .any(|word| word.eq_ignore_ascii_case(fingerprint))
    });
    good && valid
}

/// An OpenPGP key in ASCII armor, as bytes (gpgv reads only those)
fn dearmored(text: &str) -> Option<Vec<u8>> {
    let mut lines = text.lines().map(str::trim);
    lines.find(|line| *line == "-----BEGIN PGP PUBLIC KEY BLOCK-----")?;
    // Headers, up to an empty line
    for line in lines.by_ref() {
        if line.is_empty() {
            break;
        }
    }
    let body: String = lines
        .take_while(|line| !line.starts_with('=') && !line.starts_with("-----"))
        .collect();
    let bytes = base64(&body)?;
    (!bytes.is_empty()).then_some(bytes)
}

fn base64(text: &str) -> Option<Vec<u8>> {
    let value = |c: u8| match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    };
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let (mut bits, mut count) = (0u32, 0);
    for c in text.bytes().filter(|c| *c != b'=') {
        bits = (bits << 6) | u32::from(value(c)?);
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push((bits >> count) as u8);
            bits &= (1 << count) - 1;
        }
    }
    Some(out)
}

/// yt-dlp's version, read in its archive (never by running it)
fn yt_dlp_version(file: &Path) -> Result<String, Failed> {
    let output = python(
        "import sys, zipfile\n\
         sys.stdout.write(zipfile.ZipFile(sys.argv[1]).read('yt_dlp/version.py').decode())",
        &[file],
    )?;
    version_in(&output).ok_or_else(|| Failed("yt-dlp's version is not in it".into(), "other"))
}

/// "__version__ = '2026.12.15.233456'": its numbers only
fn version_in(source: &str) -> Option<String> {
    let line = source
        .lines()
        .find(|line| line.starts_with("__version__"))?;
    let version = line.split_once('=')?.1.trim().trim_matches(['\'', '"']);
    (!version.is_empty() && version.split('.').all(|part| part.parse::<u64>().is_ok()))
        .then(|| version.to_owned())
}

/// Whether version `a` came after `b` (dates: 2026.12.15.233456)
fn newer(a: &str, b: &str) -> bool {
    let numbers = |v: &str| -> Vec<u64> { v.split('.').filter_map(|p| p.parse().ok()).collect() };
    numbers(a) > numbers(b)
}

/// Deno's program, out of its checked archive
fn unzip_deno(archive: &Path, deno: &Path) -> Result<(), Failed> {
    python(
        "import shutil, sys, zipfile\n\
         with zipfile.ZipFile(sys.argv[1]) as z, z.open('deno') as src, open(sys.argv[2], 'xb') as out:\n    \
         shutil.copyfileobj(src, out)",
        &[archive, deno],
    )
    .map(|_| ())
}

fn python(script: &str, args: &[&Path]) -> Result<String, Failed> {
    let output = host::program("python3")
        .args(["-I", "-c", script])
        .args(args)
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|error| Failed(format!("python3: {error}"), "other"))?;
    if !output.status.success() {
        return Err(Failed(
            format!(
                "python3: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            ),
            "other",
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The second try starts with nothing of the first
    #[test]
    fn an_empty_folder() {
        let folder = std::env::temp_dir().join(format!("sterenn-nightly-{}", std::process::id()));
        for _ in 0..2 {
            empty_folder(&folder).unwrap();
            assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0);
            std::fs::create_dir(folder.join("gnupg")).unwrap();
            std::fs::write(folder.join("SHA2-256SUMS"), "").unwrap();
        }
        std::fs::remove_dir_all(&folder).unwrap();
    }

    /// A connection that says nothing, or never ends its line, is let go
    #[test]
    fn a_request_comes_at_once() {
        let short = Duration::from_millis(200);
        let (mut engine, service) = UnixStream::pair().unwrap();
        engine.write_all(b"{\"do\":\"get\"}\nmore").unwrap();
        assert_eq!(
            first_line(service, short).as_deref(),
            Some("{\"do\":\"get\"}")
        );
        let (mut engine, service) = UnixStream::pair().unwrap();
        engine.write_all(b"{\"do\"").unwrap();
        let start = Instant::now();
        assert_eq!(first_line(service, short), None);
        assert!(start.elapsed() < Duration::from_secs(3));
    }

    #[test]
    fn signatures_and_lists() {
        let good = "[GNUPG:] NEWSIG\n\
            [GNUPG:] GOODSIG 57CF65933B5A7581 Someone\n\
            [GNUPG:] VALIDSIG AC0CBBE6848D6A873464AF4E57CF65933B5A7581 2026-12-15 1797292984 0 4 0 1 10 00 AC0CBBE6848D6A873464AF4E57CF65933B5A7581\n";
        assert!(signed_by(good, FINGERPRINT));
        // Another key, however good its signature
        assert!(!signed_by(
            &good.replace("AC0CBBE6", "BC0CBBE6"),
            FINGERPRINT
        ));
        assert!(!signed_by(
            "[GNUPG:] BADSIG 57CF65933B5A7581 Someone\n",
            FINGERPRINT
        ));
        let list = format!(
            "{}  yt-dlp.exe\n{}  yt-dlp\n",
            "a".repeat(64),
            "B".repeat(64)
        );
        assert_eq!(listed_hash(&list, "yt-dlp"), Some("b".repeat(64)));
        assert_eq!(listed_hash(&list, "yt-dlp_linux"), None);
        assert_eq!(listed_hash("short  yt-dlp", "yt-dlp"), None);
    }

    #[test]
    fn keys_and_versions() {
        let armored = "-----BEGIN PGP PUBLIC KEY BLOCK-----\nComment: x\n\naGVsbG8g\nd29ybGQ=\n=abcd\n-----END PGP PUBLIC KEY BLOCK-----\n";
        assert_eq!(dearmored(armored).unwrap(), b"hello world");
        assert!(dearmored("no key here").is_none());
        assert_eq!(
            version_in("# x\n__version__ = '2026.12.15.233456'\n").as_deref(),
            Some("2026.12.15.233456")
        );
        assert_eq!(version_in("__version__ = 'x; rm -rf'"), None);
        assert!(newer("2026.12.15.233456", "2026.12.12"));
        assert!(!newer("2026.12.12", "2026.12.15.233456"));
        assert!(!newer("2026.12.12", "2026.12.12"));
    }

    #[test]
    fn checks_spread_out() {
        assert_eq!(Why::Daily.wait(false), 86_400);
        assert!(Why::Changed.wait(false) < Why::Daily.wait(false));
        assert_eq!(Why::from_word("changed"), Some(Why::Changed));
        assert_eq!(Why::from_word("rm"), None);
        // A state file pointing elsewhere is not followed
        let status = Status::from_json(&json!({ "folder": "/tmp/elsewhere", "version": "1" }));
        assert!(status.folder.is_none());
        assert_eq!(status.for_window()["state"], "absent");
        let fetching = Status::from_json(&json!({ "fetching": { "got": 1, "total": 2 } }));
        assert_eq!(fetching.for_window()["state"], "fetching");
    }
}

#[cfg(test)]
#[path = "downloads_tool_tests.rs"]
mod use_tests;
