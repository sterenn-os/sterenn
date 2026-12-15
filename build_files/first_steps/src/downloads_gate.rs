// The browsers' way in. A browser in a Flatpak sandbox can only start a
// program inside it, and Flatpak shares one folder of the account's runtime
// folder with each app ($XDG_RUNTIME_DIR/app/<id>). So:
//   - at sign-in, `--browsers` puts the relay (sterenn-downloads-relay) in
//     each browser's own folder, with the card that lets our extension
//     alone start it (a native messaging host);
//   - systemd keeps a socket in the shared folder of each browser
//     (sterenn-downloads-browser@<id>.socket) and starts `--browser`, the
//     gate, for each connection;
//   - the gate knows the browser by the socket's place, never by what the
//     browser says, opens its session on the engine's socket and turns the
//     browser's messages (a length, then JSON) into lines and back.
// Nothing is added to the browser's sandbox.

use crate::same_account;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::Shutdown;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use sterenn_core::downloads_list as list;

/// A browser's message, at most (the engine's own limit)
const MOST_MESSAGE: u32 = 256 * 1024;
/// The relay, as the image has it
const RELAY: &str = "/usr/libexec/sterenn-downloads-relay";

/// The gate of one browser connection, given by systemd as descriptor 0
/// (sterenn-downloads-browser@.service); returns the exit code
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
    list::BROWSERS
        .iter()
        .find(|browser| path == browser_socket(runtime, browser.id))
        .map(|browser| browser.id)
}

fn browser_socket(runtime: &Path, id: &str) -> PathBuf {
    runtime.join("app").join(id).join(list::BROWSER_SOCKET)
}

/// A browser's message: its length (4 bytes, in the computer's order),
/// then a JSON object. None once the browser goes or says too much.
fn read_message(from: &mut impl Read) -> Option<Value> {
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

/// At sign-in (sterenn-downloads-browsers.service): each browser's relay,
/// as the image has it, and its card; returns the exit code
pub fn prepare() -> i32 {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return 1;
    };
    let Ok(relay) = std::fs::read(RELAY) else {
        eprintln!("Downloads: no relay at {RELAY}");
        return 1;
    };
    let mut done = 0;
    for browser in list::BROWSERS {
        match prepare_browser(&home, browser, &relay) {
            Ok(()) => {}
            Err(error) => {
                eprintln!("Downloads: {}: {error}", browser.name);
                done = 1;
            }
        }
    }
    done
}

fn prepare_browser(home: &Path, browser: &list::Browser, relay: &[u8]) -> std::io::Result<()> {
    // The browser's own folder: the same path inside its sandbox
    let own = home.join(".var/app").join(browser.id);
    let program = own
        .join("data/sterenn-downloads")
        .join("sterenn-downloads-relay");
    write_if_changed(&program, relay, 0o755)?;
    let card = card(&program);
    for hosts in browser.hosts {
        let path = own.join(hosts).join(format!("{}.json", list::HOST_NAME));
        write_if_changed(&path, card.as_bytes(), 0o644)?;
    }
    Ok(())
}

/// The native messaging host's card: the relay, for our extension only
fn card(program: &Path) -> String {
    let card = json!({
        "name": list::HOST_NAME,
        "description": "Sterenn OS Downloads",
        "path": program.to_string_lossy(),
        "type": "stdio",
        "allowed_extensions": [list::EXTENSION_ID],
    });
    serde_json::to_string_pretty(&card).unwrap_or_default() + "\n"
}

/// Written whole then put in place, only when it differs
fn write_if_changed(path: &Path, bytes: &[u8], mode: u32) -> std::io::Result<()> {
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
        let other = runtime.join("app/com.example.Evil/sterenn-downloads.sock");
        assert_eq!(browser_at(&other, runtime), None);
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
        let firefox = list::browser("org.mozilla.firefox").unwrap();
        prepare_browser(&home, firefox, b"relay").unwrap();
        let own = home.join(".var/app/org.mozilla.firefox");
        let program = own.join("data/sterenn-downloads/sterenn-downloads-relay");
        assert_eq!(std::fs::read(&program).unwrap(), b"relay");
        let mode = std::fs::metadata(&program).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o755);
        for hosts in firefox.hosts {
            let card =
                std::fs::read_to_string(own.join(hosts).join(format!("{}.json", list::HOST_NAME)))
                    .unwrap();
            let card: Value = serde_json::from_str(&card).unwrap();
            assert_eq!(card["path"], program.to_string_lossy().as_ref());
            assert_eq!(card["allowed_extensions"], json!([list::EXTENSION_ID]));
        }
        // A newer relay replaces the old one
        prepare_browser(&home, firefox, b"relay 2").unwrap();
        assert_eq!(std::fs::read(&program).unwrap(), b"relay 2");
        std::fs::remove_dir_all(&home).unwrap();
    }
}
