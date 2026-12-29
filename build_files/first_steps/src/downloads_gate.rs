// The browsers' way in. A browser in a Flatpak sandbox can only start a
// program inside it, and Flatpak shares one folder of the runtime folder
// with each app ($XDG_RUNTIME_DIR/app/<id>). So `--browsers`, at sign-in,
// puts the relay (sterenn-downloads-relay) in the own folder of each browser
// installed, with the card that lets our extension alone start it (native
// messaging), as "Connect…" does at once (downloads_connect.rs).
// systemd keeps a socket in each browser's shared folder
// (sterenn-downloads-browser@<id>.socket) and starts `--browser`, the gate,
// for each connection. The gate knows the browser by the socket's place,
// never by what it says, and turns its messages (a length, then JSON) into
// the engine's lines and back. Nothing is added to the browser's sandbox,
// but its own ~/.mozilla for Zen and Floorp (keep_mozilla).

use crate::same_account;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::Shutdown;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use sterenn_core::downloads_browser_list::{self as browsers, Browser, Family};
use sterenn_core::downloads_list as list;

/// A browser's message, at most (the engine's own limit)
const MOST_MESSAGE: u32 = 256 * 1024;
/// The relay, as the image has it
const RELAY: &str = "/usr/libexec/sterenn-downloads-relay";

/// The gate of one browser connection, given by systemd as descriptor 0
/// (sterenn-downloads-browser@.service). Returns the exit code
pub fn gate() -> i32 {
    use std::os::fd::FromRawFd;
    // SAFETY: systemd starts this process for one accepted connection
    // (Accept=yes, StandardInput=socket): descriptor 0 is that socket, and
    // nothing else in the program uses it
    let browser = unsafe { UnixStream::from_raw_fd(0) };
    let Some(id) = browser_of(&browser) else {
        eprintln!("Downloads gate: not a browser's socket");
        return 1;
    };
    if !same_account(&browser) {
        return 1;
    }
    let engine = match UnixStream::connect(list::socket_path()) {
        Ok(engine) => engine,
        Err(error) => {
            eprintln!("Downloads gate: the engine: {error}");
            return 1;
        }
    };
    let (Ok(mut to_engine), Ok(mut to_browser)) = (engine.try_clone(), browser.try_clone()) else {
        return 1;
    };
    if writeln!(to_engine, "{}", json!({ "do": "browser", "id": id })).is_err() {
        return 1;
    }
    std::thread::spawn(move || {
        let mut browser = browser;
        while let Some(message) = read_message(&mut browser) {
            if writeln!(to_engine, "{message}").is_err() {
                break;
            }
        }
        let _ = to_engine.shutdown(Shutdown::Write);
    });
    for line in BufReader::new(engine).lines() {
        let Ok(line) = line else {
            break;
        };
        if write_message(&mut to_browser, line.as_bytes()).is_err() {
            break;
        }
    }
    0
}

/// The browser behind the socket: its place,
/// $XDG_RUNTIME_DIR/app/<id>/sterenn-downloads.sock, for a browser we know
fn browser_of(stream: &UnixStream) -> Option<&'static str> {
    let address = stream.local_addr().ok()?;
    let path = address.as_pathname()?;
    let runtime = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?);
    browser_at(path, &runtime)
}

fn browser_at(path: &Path, runtime: &Path) -> Option<&'static str> {
    browsers::browsers()
        .find(|browser| path == browser_socket(runtime, browser.id))
        .map(|browser| browser.id)
}

fn browser_socket(runtime: &Path, id: &str) -> PathBuf {
    runtime.join("app").join(id).join(browsers::BROWSER_SOCKET)
}

/// A browser's message: its length (4 bytes, in the computer's order),
/// then a JSON object. None once the browser goes or says too much.
pub fn read_message(from: &mut impl Read) -> Option<Value> {
    let mut length = [0u8; 4];
    from.read_exact(&mut length).ok()?;
    let length = u32::from_ne_bytes(length);
    if length > MOST_MESSAGE {
        return None;
    }
    let mut body = vec![0u8; length as usize];
    from.read_exact(&mut body).ok()?;
    let message: Value = serde_json::from_slice(&body).ok()?;
    message.is_object().then_some(message)
}

fn write_message(to: &mut impl Write, body: &[u8]) -> std::io::Result<()> {
    let length = u32::try_from(body.len()).map_err(std::io::Error::other)?;
    to.write_all(&length.to_ne_bytes())?;
    to.write_all(body)?;
    to.flush()
}

/// At sign-in (sterenn-downloads-browsers.service): the relay, as the
/// image has it, and its card, for each browser installed that this
/// account may open. Returns the exit code
pub fn prepare() -> i32 {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return 1;
    };
    let Ok(relay) = std::fs::read(RELAY) else {
        eprintln!("Downloads: no relay at {RELAY}");
        return 1;
    };
    let rules = rules();
    let mut done = 0;
    for browser in browsers::browsers() {
        if !browser.installed(&home) || !may_open(rules.as_ref(), browser.id) {
            continue;
        }
        if let Err(error) = prepare_browser(&home, browser, &relay) {
            eprintln!("Downloads: {}: {error}", browser.name);
            done = 1;
        }
    }
    done
}

/// The account's parental rules, if it has any
pub fn rules() -> Option<sterenn_core::parental_rules::Rules> {
    let user = std::env::var("USER").unwrap_or_default();
    sterenn_core::parental_rules::Rules::load(&user)
}

/// A parent lets this account open the browser
pub fn may_open(rules: Option<&sterenn_core::parental_rules::Rules>, id: &str) -> bool {
    !rules.is_some_and(|rules| rules.apps_enabled && !rules.allowed_apps.contains(id))
}

/// The browser's own folder: the same path inside its sandbox
pub fn own_folder(home: &Path, id: &str) -> PathBuf {
    home.join(".var/app")
        .join(id)
        .join("data/sterenn-downloads")
}

pub fn prepare_browser(home: &Path, browser: &Browser, relay: &[u8]) -> std::io::Result<()> {
    let own = home.join(".var/app").join(browser.id);
    let program = own_folder(home, browser.id).join("sterenn-downloads-relay");
    write_if_changed(&program, relay, 0o755)?;
    let card = card(&program, browser.family);
    for hosts in browser.hosts {
        let path = own
            .join(hosts)
            .join(format!("{}.json", browsers::HOST_NAME));
        write_if_changed(&path, card.as_bytes(), 0o644)?;
    }
    if browser.keep_mozilla {
        keep_mozilla(home, browser.id)?;
    }
    Ok(())
}

/// A Flatpak override of this account, as Firefox's own package has it:
/// ~/.mozilla in the browser's sandbox is the .mozilla of its own folder,
/// with the card. No other access. Added once.
fn keep_mozilla(home: &Path, id: &str) -> std::io::Result<()> {
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|data| data.is_absolute())
        .unwrap_or_else(|| home.join(".local/share"));
    let file = data.join("flatpak/overrides").join(id);
    if kept(&std::fs::read_to_string(file).unwrap_or_default()) {
        return Ok(());
    }
    let done = std::process::Command::new("flatpak")
        .args(["override", "--user", "--persist=.mozilla", id])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .status()?;
    if done.success() {
        Ok(())
    } else {
        Err(std::io::Error::other(
            "flatpak override did not keep ~/.mozilla",
        ))
    }
}

/// An override file already keeps ~/.mozilla
fn kept(overrides: &str) -> bool {
    let mut context = false;
    overrides.lines().map(str::trim).any(|line| {
        if line.starts_with('[') {
            context = line == "[Context]";
            return false;
        }
        context
            && line
                .strip_prefix("persistent=")
                .is_some_and(|list| list.split(';').any(|folder| folder == ".mozilla"))
    })
}

/// The relay's file, as the image has it
pub fn relay() -> std::io::Result<Vec<u8>> {
    std::fs::read(RELAY)
}

/// The native messaging host's card: the relay, for our extension only
/// (Mozilla's id, or the Chrome Web Store's item)
fn card(program: &Path, family: Family) -> String {
    let mut card = json!({
        "name": browsers::HOST_NAME,
        "description": "Sterenn OS Downloads",
        "path": program.to_string_lossy(),
        "type": "stdio",
    });
    match family {
        Family::Firefox => card["allowed_extensions"] = json!([browsers::EXTENSION_ID]),
        Family::Chrome => {
            card["allowed_origins"] =
                json!([format!("chrome-extension://{}/", browsers::CHROME_ITEM)]);
        }
    }
    serde_json::to_string_pretty(&card).unwrap_or_default() + "\n"
}

/// Written whole then put in place, only when it differs
pub fn write_if_changed(path: &Path, bytes: &[u8], mode: u32) -> std::io::Result<()> {
    if std::fs::read(path).ok().as_deref() == Some(bytes) {
        return Ok(());
    }
    let folder = path
        .parent()
        .ok_or_else(|| std::io::Error::other("no folder"))?;
    std::fs::create_dir_all(folder)?;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let temporary = folder.join(format!(".{name}.tmp"));
    let _ = std::fs::remove_file(&temporary);
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(mode)
        .custom_flags(libc::O_NOFOLLOW)
        .open(&temporary)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    std::fs::set_permissions(&temporary, std::fs::Permissions::from_mode(mode))?;
    std::fs::rename(&temporary, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_browser_is_the_socket_s_place() {
        let runtime = Path::new("/run/user/1000");
        let firefox = runtime.join("app/org.mozilla.firefox/sterenn-downloads.sock");
        assert_eq!(browser_at(&firefox, runtime), Some("org.mozilla.firefox"));
        let zen = runtime.join("app/app.zen_browser.zen/sterenn-downloads.sock");
        assert_eq!(browser_at(&zen, runtime), Some("app.zen_browser.zen"));
        let other = runtime.join("app/com.example.Evil/sterenn-downloads.sock");
        assert_eq!(browser_at(&other, runtime), None);
        // Not before the Chrome Web Store has our extension
        let chrome = runtime.join("app/com.google.Chrome/sterenn-downloads.sock");
        assert_eq!(
            browser_at(&chrome, runtime).is_some(),
            !browsers::CHROME_ITEM.is_empty()
        );
        let deeper = runtime.join("app/org.mozilla.firefox/x/sterenn-downloads.sock");
        assert_eq!(browser_at(&deeper, runtime), None);
    }

    #[test]
    fn messages_both_ways() {
        let mut framed = Vec::new();
        write_message(&mut framed, br#"{"type":"hello"}"#).unwrap();
        assert_eq!(framed[..4], 16u32.to_ne_bytes());
        let message = read_message(&mut framed.as_slice()).unwrap();
        assert_eq!(message["type"], "hello");
        // Too long, not an object, cut short: the gate closes
        let mut long = (MOST_MESSAGE + 1).to_ne_bytes().to_vec();
        long.extend(std::iter::repeat_n(b' ', 8));
        assert!(read_message(&mut long.as_slice()).is_none());
        let mut array = Vec::new();
        write_message(&mut array, b"[1]").unwrap();
        assert!(read_message(&mut array.as_slice()).is_none());
        assert!(read_message(&mut &framed[..10]).is_none());
    }

    #[test]
    fn the_relay_and_its_card() {
        let home = std::env::temp_dir().join(format!("sterenn-dl-gate-{}", std::process::id()));
        let firefox = browsers::browser("org.mozilla.firefox").unwrap();
        prepare_browser(&home, firefox, b"relay").unwrap();
        let own = home.join(".var/app/org.mozilla.firefox");
        let program = own.join("data/sterenn-downloads/sterenn-downloads-relay");
        assert_eq!(std::fs::read(&program).unwrap(), b"relay");
        let mode = std::fs::metadata(&program).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o755);
        for hosts in firefox.hosts {
            let card = std::fs::read_to_string(
                own.join(hosts)
                    .join(format!("{}.json", browsers::HOST_NAME)),
            )
            .unwrap();
            let card: Value = serde_json::from_str(&card).unwrap();
            assert_eq!(card["path"], program.to_string_lossy().as_ref());
            assert_eq!(card["allowed_extensions"], json!([browsers::EXTENSION_ID]));
            assert!(card.get("allowed_origins").is_none());
        }
        // A newer relay replaces the old one
        prepare_browser(&home, firefox, b"relay 2").unwrap();
        assert_eq!(std::fs::read(&program).unwrap(), b"relay 2");
        // A fork: its own folder, and Firefox's place in it. Never ~/.mozilla
        let waterfox = browsers::browser("net.waterfox.waterfox").unwrap();
        prepare_browser(&home, waterfox, b"relay").unwrap();
        let own = home.join(".var/app/net.waterfox.waterfox");
        for hosts in [".waterfox", ".mozilla"] {
            let card = own
                .join(hosts)
                .join("native-messaging-hosts/io.github.sterenn_os.downloads.json");
            assert!(card.is_file(), "{hosts}");
        }
        assert!(!home.join(".mozilla").exists());
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn an_override_that_keeps_mozilla() {
        assert!(kept("[Context]\npersistent=.zen;.mozilla;\n"));
        assert!(!kept("[Context]\npersistent=.zen;\n"));
        assert!(!kept("[Environment]\npersistent=.mozilla;\n"));
        assert!(!kept(""));
    }

    #[test]
    fn a_card_per_family() {
        let program =
            Path::new("/home/a/.var/app/x/data/sterenn-downloads/sterenn-downloads-relay");
        let card: Value = serde_json::from_str(&card(program, Family::Chrome)).unwrap();
        assert_eq!(
            card["allowed_origins"],
            json!([format!("chrome-extension://{}/", browsers::CHROME_ITEM)])
        );
        assert!(card.get("allowed_extensions").is_none());
        assert_eq!(card["name"], browsers::HOST_NAME);
        assert_eq!(card["type"], "stdio");
    }

    #[test]
    fn a_parent_decides_which_browsers() {
        let mut rules = sterenn_core::parental_rules::Rules::default();
        assert!(may_open(None, "app.zen_browser.zen"));
        assert!(may_open(Some(&rules), "app.zen_browser.zen"));
        rules.apps_enabled = true;
        rules.allowed_apps = ["org.mozilla.firefox".to_owned()].into();
        assert!(may_open(Some(&rules), "org.mozilla.firefox"));
        assert!(!may_open(Some(&rules), "app.zen_browser.zen"));
    }
}
