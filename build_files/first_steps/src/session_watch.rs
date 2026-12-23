// The session's watch: a service without a window in each person's session
// (sterenn-session-watch.service runs `sterenn-tools --session-watch` through
// the link /usr/libexec/sterenn-session-watch). It says why an app closed
// when the computer ran out of memory (watch_memory.rs), looks after USB
// sticks and memory cards: what is saved to them is written within seconds,
// and a notification says when one can be unplugged (watch_usb.rs), and
// tells about the notes left on the family board (watch_board.rs).
// Everything comes and goes by D-Bus: the session's systemd and
// notifications on the session bus, UDisks and the login sessions on the
// system's. Only the family board is watched on disk. One loop handles it
// all, so the state needs no lock.

use futures_util::StreamExt;
use std::collections::HashMap;
use std::time::Duration;
use tokio::time::Instant;
use zbus::message::Type;
use zbus::{Connection, MatchRule, Message, MessageStream, Variant};

#[path = "watch_board.rs"]
mod board;
#[path = "watch_memory.rs"]
mod memory;
#[path = "watch_usb.rs"]
mod usb;

pub use board::TEXTS as BOARD_TEXTS;
pub use memory::TEXTS as MEMORY_TEXTS;
pub use usb::TEXTS as USB_TEXTS;

/// `--session-watch`: the service's only command
pub fn command_line(options: &[String]) -> Option<i32> {
    options.iter().any(|arg| arg == "--session-watch").then(run)
}

fn run() -> i32 {
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("session watch: {error}");
            return 1;
        }
    };
    // (it only ends when a bus goes away: systemd starts it again)
    match runtime.block_on(watch()) {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("session watch: {error}");
            1
        }
    }
}

async fn watch() -> zbus::Result<()> {
    let session = Connection::session().await?;
    let system = Connection::system().await?;
    let notices = Notices {
        connection: session.clone(),
    };
    let mut actions = signals(
        &session,
        MatchRule::builder()
            .msg_type(Type::Signal)
            .sender("org.freedesktop.Notifications")
            .interface("org.freedesktop.Notifications")
            .member("ActionInvoked"),
    )
    .await?;
    let mut units = memory::subscribe(&session).await?;
    let mut disks = usb::subscribe(&system).await?;
    // This account's session comes on screen, or another's, or is unlocked
    let mut logins = signals(
        &system,
        MatchRule::builder()
            .msg_type(Type::Signal)
            .sender("org.freedesktop.login1")
            .interface("org.freedesktop.DBus.Properties")
            .member("PropertiesChanged")
            .path_namespace("/org/freedesktop/login1/session"),
    )
    .await?;
    let mut memory = memory::Memory::default();
    let mut usb = usb::Usb::new(system.clone()).await?;
    let (flushed, mut flushes) = tokio::sync::mpsc::unbounded_channel();
    let mut board = board::Board::new();
    let (changed, mut changes) = tokio::sync::mpsc::unbounded_channel();
    board::follow(changed);
    loop {
        let deadline = [memory.deadline(), usb.deadline(), board.deadline()]
            .into_iter()
            .flatten()
            .min()
            .unwrap_or_else(|| Instant::now() + Duration::from_secs(3600));
        tokio::select! {
            message = units.next() => memory.message(&received(message)?),
            message = disks.next() => usb.message(&received(message)?, &notices).await,
            message = actions.next() => {
                if let Ok((id, action)) = received(message)?.body().deserialize::<(u32, String)>() {
                    memory.action(id, &action, &session).await;
                    board.action(id, &action);
                }
            }
            message = logins.next() => {
                received(message)?;
                board.session_changed(&notices).await;
            }
            Some(()) = changes.recv() => board.look(&notices).await,
            Some(done) = flushes.recv() => usb.flushed(done, &notices).await,
            () = tokio::time::sleep_until(deadline) => {
                memory.due(&notices).await;
                usb.due(&notices, &flushed).await;
                board.due(&notices).await;
            }
        }
    }
}

/// The next message of a stream: an error once its bus is gone
fn received(message: Option<zbus::Result<Message>>) -> zbus::Result<Message> {
    message.unwrap_or_else(|| Err(zbus::Error::Failure("the bus went away".to_owned())))
}

/// The signals a match rule lets through, on one bus
async fn signals(
    connection: &Connection,
    rule: zbus::match_rule::Builder<'_>,
) -> zbus::Result<MessageStream> {
    MessageStream::for_match_rule(rule.build()?, connection, None).await
}

/// Where a signal comes from (its object), and its interface and member
fn header(message: &Message) -> (String, String, String) {
    let header = message.header();
    (
        header
            .path()
            .map(|p| p.as_str().to_owned())
            .unwrap_or_default(),
        header
            .interface()
            .map(|i| i.as_str().to_owned())
            .unwrap_or_default(),
        header
            .member()
            .map(|m| m.as_str().to_owned())
            .unwrap_or_default(),
    )
}

/// The notifications this service shows. Each replaces an earlier one in
/// place when it says what became of the same thing (an app, a stick), and
/// its button comes back as an action (ActionInvoked).
pub struct Notices {
    connection: Connection,
}

/// One notification: its sender, as the notification shows it (an app's name
/// and icon, or Sterenn OS), its texts and its button
pub struct Notice<'a> {
    pub app: &'a str,
    pub icon: &'a str,
    pub title: &'a str,
    pub body: &'a str,
    /// The button's word; its action is "open"
    pub button: Option<&'a str>,
    /// The notification it replaces (0: a new one)
    pub replaces: u32,
    /// The launcher of the app it is about, which the notification server
    /// may use for its icon
    pub desktop_entry: Option<&'a str>,
}

impl Notices {
    /// Closes a notification, on screen or in the list
    pub async fn close(&self, id: u32) {
        let closed = self
            .connection
            .call_method(
                Some("org.freedesktop.Notifications"),
                "/org/freedesktop/Notifications",
                Some("org.freedesktop.Notifications"),
                "CloseNotification",
                &(id,),
            )
            .await;
        if let Err(error) = closed {
            eprintln!("notification: {error}");
        }
    }

    /// Shows a notification: its id (0 when the server did not answer)
    pub async fn show(&self, notice: &Notice<'_>) -> u32 {
        let actions: Vec<&str> = match notice.button {
            Some(button) => vec!["open", button],
            None => Vec::new(),
        };
        let mut hints: HashMap<&str, Variant<'_>> = HashMap::new();
        if let Some(entry) = notice.desktop_entry {
            hints.insert("desktop-entry", Variant::from(entry));
        }
        let reply = self
            .connection
            .call_method(
                Some("org.freedesktop.Notifications"),
                "/org/freedesktop/Notifications",
                Some("org.freedesktop.Notifications"),
                "Notify",
                &(
                    notice.app,
                    notice.replaces,
                    notice.icon,
                    notice.title,
                    notice.body,
                    actions,
                    hints,
                    // (the server's own time on screen, then its list)
                    -1i32,
                ),
            )
            .await;
        match reply.and_then(|reply| reply.body().deserialize::<u32>()) {
            Ok(id) => id,
            Err(error) => {
                eprintln!("notification: {error}");
                0
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_where_a_signal_comes_from() {
        let path = "/org/freedesktop/UDisks2/block_devices/sdb1";
        let message = Message::signal(path, "org.freedesktop.DBus.Properties", "PropertiesChanged")
            .build(&())
            .unwrap();
        assert_eq!(
            header(&message),
            (
                path.to_owned(),
                "org.freedesktop.DBus.Properties".to_owned(),
                "PropertiesChanged".to_owned()
            )
        );
        assert!(received(Some(Ok(message))).is_ok());
        // A bus gone: the watch ends, and systemd starts it again
        assert!(received(None).is_err());
        assert_eq!(command_line(&["--housekeeping".to_owned()]), None);
    }
}
