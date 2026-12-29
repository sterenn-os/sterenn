// `sterenn-notify`, a link to sterenn-tools: shows a notification as
// notify-send does, with its title and its body on the standard input
// instead of the command line, which every account can read (notice.rs).
//
// It prints the notification's number (--print-id), and with --wait stays
// until it closes, then prints the button pressed, if one was.
//
// With --after-close alone, it is in the place of an app whose window was
// closed while something it started still ran: it waits for the end, and
// tells it (after_close.rs).

use futures_util::StreamExt;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::Path;
use std::time::Duration;
use sterenn_apps::after_close::{self, Ended, Left};
use sterenn_apps::i18n::{self, fill, tr};
use sterenn_apps::notice;
use zbus::message::Type;
use zbus::{Connection, MatchRule, Message, MessageStream, Variant};

const SERVER: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";

pub const TEXTS: &[&str] = &[
    "“{}” is done",
    "“{}” is not finished",
    "Its window was closed before the end. Open it again to go on.",
];

/// What went well this soon after its window is not told
const SOON: Duration = Duration::from_secs(3);

/// How the notification shows, from the command line
#[derive(Debug, Default, PartialEq)]
struct Options {
    app: String,
    icon: String,
    critical: bool,
    /// The number of the one it replaces (0: none)
    replaces: u32,
    /// In milliseconds (-1: the server's own time, 0: until it is closed)
    expires: i32,
    /// Each button's key, then its words
    actions: Vec<String>,
    print: bool,
    wait: bool,
}

/// Runs when it is started under this name, with its exit code
pub fn command_line(args: &[String]) -> Option<i32> {
    let (name, options) = args.split_first()?;
    if Path::new(name).file_name() != Path::new(notice::PROGRAM).file_name() {
        return None;
    }
    if options == [after_close::OPTION] {
        i18n::init(&i18n::TOOLS);
        let mut left = Left::read();
        let (app, icon) = left.app.take().unwrap_or_else(|| {
            let app = tr("Control Center").to_owned();
            (app, "sterenn-tools".to_owned())
        });
        let options = Options {
            app,
            icon,
            expires: -1,
            ..Options::default()
        };
        left.each_end(|ended| {
            if let Some((title, body)) = end(ended) {
                sends(&options, (&title, &body));
            }
        });
        return Some(0);
    }
    let Some(options) = Options::parse(options) else {
        eprintln!(
            "Usage: sterenn-notify [--app-name NAME] [--icon ICON] [--urgency normal|critical] \
             [--expire-time MS] [--replace-id ID] [--action KEY=WORDS]... [--print-id] [--wait] < WORDS"
        );
        return Some(2);
    };
    let mut text = String::new();
    if let Err(error) = std::io::stdin().take(64 * 1024).read_to_string(&mut text) {
        eprintln!("sterenn-notify: {error}");
        return Some(1);
    }
    Some(sends(&options, notice::words(&text)))
}

/// What is told of a work that ended after its window: a title and a body.
/// None: nothing, the person took it back or it is soon done
fn end(ended: Ended) -> Option<(String, String)> {
    let (title, body) = match ended.outcome {
        None => return None,
        Some(Err(failure)) => ("“{}” did not work", failure.reason()),
        Some(Ok(())) if ended.more => (
            "“{}” is not finished",
            tr("Its window was closed before the end. Open it again to go on.").to_owned(),
        ),
        Some(Ok(())) if ended.after < SOON => return None,
        Some(Ok(())) => ("“{}” is done", ended.done),
    };
    Some((fill(tr(title), &ended.title), body))
}

/// Sends a notification, and gives the exit code
fn sends(options: &Options, words: (&str, &str)) -> i32 {
    let shown = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(zbus::Error::from)
        .and_then(|runtime| {
            runtime.block_on(async {
                let bus = Connection::session().await?;
                show(&bus, options, words, &mut std::io::stdout()).await
            })
        });
    match shown {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("sterenn-notify: {error}");
            1
        }
    }
}

impl Options {
    fn parse(args: &[String]) -> Option<Options> {
        let mut options = Options {
            expires: -1,
            ..Options::default()
        };
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--print-id" => options.print = true,
                "--wait" => options.wait = true,
                "--app-name" => options.app.clone_from(args.next()?),
                "--icon" => options.icon.clone_from(args.next()?),
                "--urgency" => options.critical = args.next()? == "critical",
                "--expire-time" => options.expires = args.next()?.parse().ok()?,
                "--replace-id" => options.replaces = args.next()?.parse().ok()?,
                "--action" => {
                    let (key, words) = args.next()?.split_once('=')?;
                    options.actions.extend([key.to_owned(), words.to_owned()]);
                }
                _ => return None,
            }
        }
        Some(options)
    }
}

async fn show(
    bus: &Connection,
    options: &Options,
    (title, body): (&str, &str),
    out: &mut impl Write,
) -> zbus::Result<()> {
    // (before it shows: it could close at once)
    let mut signals = MessageStream::for_match_rule(
        MatchRule::builder()
            .msg_type(Type::Signal)
            .interface(SERVER)
            .path(PATH)
            .build()?,
        bus,
        None,
    )
    .await?;
    let mut owners = MessageStream::for_match_rule(
        MatchRule::builder()
            .msg_type(Type::Signal)
            .interface("org.freedesktop.DBus")
            .member("NameOwnerChanged")
            .arg(0, SERVER)
            .build()?,
        bus,
        None,
    )
    .await?;
    let urgency: u8 = if options.critical { 2 } else { 1 };
    let hints: HashMap<&str, Variant<'_>> = HashMap::from([("urgency", Variant::from(urgency))]);
    let reply = bus
        .call_method(
            Some(SERVER),
            PATH,
            Some(SERVER),
            "Notify",
            &(
                options.app.as_str(),
                options.replaces,
                options.icon.as_str(),
                title,
                body,
                &options.actions,
                hints,
                options.expires,
            ),
        )
        .await?;
    let id: u32 = reply.body().deserialize()?;
    if options.print {
        writeln!(out, "{id}")?;
        out.flush()?;
    }
    if !options.wait {
        return Ok(());
    }
    loop {
        let message = tokio::select! {
            message = signals.next() => message,
            // The service of the notifications ended, and this one with it
            _ = owners.next() => None,
        };
        let Some(message) = message else {
            return Ok(());
        };
        let message = message?;
        // (any program of the session can send a signal like the server's)
        if message.header().sender() != reply.header().sender() {
            continue;
        }
        match ended(&message, id) {
            None => {}
            Some(None) => return Ok(()),
            Some(Some(action)) => return Ok(writeln!(out, "{action}")?),
        }
    }
}

/// What a signal says of the notification `id`: nothing, or its end, with
/// the button pressed if one was
fn ended(signal: &Message, id: u32) -> Option<Option<String>> {
    let member = signal.header().member()?.as_str().to_owned();
    let body = signal.body();
    match member.as_str() {
        "ActionInvoked" => {
            let (about, action) = body.deserialize::<(u32, String)>().ok()?;
            (about == id).then_some(Some(action))
        }
        "NotificationClosed" => {
            let (about, _reason) = body.deserialize::<(u32, u32)>().ok()?;
            (about == id).then_some(None)
        }
        _ => None,
    }
}

#[cfg(test)]
#[path = "notify_tests.rs"]
mod tests;
