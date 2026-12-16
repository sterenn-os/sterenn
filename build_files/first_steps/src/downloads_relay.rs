// The relay between a browser and the downloads' engine. A browser in a
// Flatpak sandbox can only start a program inside it: its extension starts
// this one, which reaches the socket systemd keeps in the folder Flatpak
// shares with that browser ($XDG_RUNTIME_DIR/app/<id>), and copies the
// bytes both ways without reading them, until either side closes. The gate
// on the other side knows the browser by that socket (downloads_gate.rs).

use std::io::{ErrorKind, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;

fn main() {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
    let id = std::env::var("FLATPAK_ID").ok().or_else(flatpak_info);
    let Some(path) = socket(id.as_deref(), runtime) else {
        eprintln!("sterenn-downloads-relay: not in a Flatpak sandbox");
        std::process::exit(1);
    };
    let stream = match UnixStream::connect(&path) {
        Ok(stream) => stream,
        Err(error) => {
            eprintln!("sterenn-downloads-relay: {}: {error}", path.display());
            std::process::exit(1);
        }
    };
    let Ok(mut to_engine) = stream.try_clone() else {
        std::process::exit(1);
    };
    // The browser closed its side: nothing can reach it any more
    std::thread::spawn(move || {
        copy(&mut std::io::stdin().lock(), &mut to_engine);
        std::process::exit(0);
    });
    copy(&mut &stream, &mut std::io::stdout().lock());
}

/// Each block goes on at once: the browser waits for whole messages
fn copy(from: &mut impl Read, to: &mut impl Write) {
    let mut block = [0u8; 64 * 1024];
    loop {
        match from.read(&mut block) {
            Ok(0) => return,
            Ok(n) => {
                if to.write_all(&block[..n]).and_then(|()| to.flush()).is_err() {
                    return;
                }
            }
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(_) => return,
        }
    }
}

/// $XDG_RUNTIME_DIR/app/<id>/sterenn-downloads.sock, for a sane app id
fn socket(id: Option<&str>, runtime: Option<PathBuf>) -> Option<PathBuf> {
    let id = id?;
    let sane = !id.is_empty()
        && id.len() <= 255
        && !id.starts_with('.')
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c));
    let runtime = runtime.filter(|runtime| runtime.is_absolute())?;
    sane.then(|| runtime.join("app").join(id).join("sterenn-downloads.sock"))
}

/// The app's id, as Flatpak wrote it in the sandbox
fn flatpak_info() -> Option<String> {
    let info = std::fs::read_to_string("/.flatpak-info").ok()?;
    let mut application = false;
    for line in info.lines().map(str::trim) {
        if line.starts_with('[') {
            application = line == "[Application]";
        } else if application && let Some(name) = line.strip_prefix("name=") {
            return Some(name.to_owned());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_browser_s_socket() {
        let runtime = Some(PathBuf::from("/run/user/1000"));
        assert_eq!(
            socket(Some("org.mozilla.firefox"), runtime.clone()),
            Some(PathBuf::from(
                "/run/user/1000/app/org.mozilla.firefox/sterenn-downloads.sock"
            ))
        );
        assert_eq!(socket(Some("../evil"), runtime.clone()), None);
        assert_eq!(socket(Some("a/b"), runtime.clone()), None);
        assert_eq!(socket(None, runtime), None);
        assert_eq!(
            socket(Some("org.mozilla.firefox"), Some(PathBuf::from("run"))),
            None
        );
    }

    #[test]
    fn bytes_go_through_whole() {
        let data: Vec<u8> = (0..200_000u32).map(|n| n as u8).collect();
        let mut out = Vec::new();
        copy(&mut data.as_slice(), &mut out);
        assert_eq!(out, data);
    }
}
