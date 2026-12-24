// Parental controls' service: tells systemd that it still turns. Without
// word of it for WatchdogSec (its unit), systemd starts it again: a service
// that hangs would leave the children without rules.

use std::os::unix::net::{SocketAddr, UnixDatagram};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use sterenn_core::host;

/// The applications thread turns every 2 s: past this, it hangs
const APPS_WITHIN: Duration = Duration::from_secs(120);

/// When the applications thread last turned
static APPS: Mutex<Option<Instant>> = Mutex::new(None);

/// A turn of the applications thread (parental_watch.rs)
pub(super) fn apps_turned() {
    *APPS.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
}

/// A turn of the service
pub(super) fn turned() {
    let apps = *APPS.lock().unwrap_or_else(|e| e.into_inner());
    if apps.is_some_and(|last| last.elapsed() > APPS_WITHIN) {
        return eprintln!("The applications check no longer turns");
    }
    if let Some(socket) = host::env("NOTIFY_SOCKET")
        && let Err(error) = tell(&socket, b"WATCHDOG=1")
    {
        eprintln!("Could not tell systemd that the service runs: {error}");
    }
}

/// A word to systemd (sd_notify): its socket is a path, or a name after "@"
fn tell(socket: &str, word: &[u8]) -> std::io::Result<()> {
    use std::os::linux::net::SocketAddrExt;
    let address = match socket.strip_prefix('@') {
        Some(name) => SocketAddr::from_abstract_name(name)?,
        None => SocketAddr::from_pathname(socket)?,
    };
    UnixDatagram::unbound()?
        .send_to_addr(word, &address)
        .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use sterenn_core::host::Host;

    #[test]
    fn tells_systemd_while_it_turns() {
        use std::os::linux::net::SocketAddrExt;
        let host = Host::new("alive");
        // (started by hand: nobody to tell)
        turned();
        let path = host.path("/notify");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let name = format!("sterenn-alive-{}", std::process::id());
        let sockets = [
            (
                path.to_string_lossy().into_owned(),
                UnixDatagram::bind(&path).unwrap(),
            ),
            (
                format!("@{name}"),
                UnixDatagram::bind_addr(&SocketAddr::from_abstract_name(&name).unwrap()).unwrap(),
            ),
        ];
        let mut word = [0; 32];
        for (address, socket) in &sockets {
            socket
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            host.set_env("NOTIFY_SOCKET", address);
            apps_turned();
            turned();
            let size = socket.recv(&mut word).unwrap();
            assert_eq!(&word[..size], b"WATCHDOG=1");
        }
        // The applications thread hangs, then turns again
        let (_, socket) = &sockets[1];
        socket.set_nonblocking(true).unwrap();
        *APPS.lock().unwrap() = Instant::now().checked_sub(APPS_WITHIN + Duration::from_secs(1));
        turned();
        assert!(socket.recv(&mut word).is_err());
        apps_turned();
        turned();
        assert!(socket.recv(&mut word).is_ok());
        assert!(tell("/nowhere/notify", b"WATCHDOG=1").is_err());
    }
}
