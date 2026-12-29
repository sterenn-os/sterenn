// A notification shown to a server at the other end of a private
// connection: what it is sent, and what is printed once it is closed.

use super::*;
use std::time::Duration;
use zbus::connection::Builder;
use zbus::{Guid, OwnedVariant};

fn args(words: &[&str]) -> Vec<String> {
    words.iter().map(|word| (*word).to_owned()).collect()
}

#[test]
fn reads_its_options() {
    let read = Options::parse(&args(&[
        "--app-name",
        "Downloads",
        "--icon",
        "folder",
        "--urgency",
        "critical",
        "--print-id",
        "--wait",
        "--expire-time",
        "0",
        "--replace-id",
        "7",
        "--action",
        "show=Show = it",
    ]))
    .unwrap();
    assert_eq!(
        read,
        Options {
            app: "Downloads".into(),
            icon: "folder".into(),
            critical: true,
            replaces: 7,
            expires: 0,
            actions: args(&["show", "Show = it"]),
            print: true,
            wait: true,
        }
    );
    assert_eq!(Options::parse(&[]).unwrap().expires, -1);
    for wrong in [
        &["a title"][..],
        &["--icon"],
        &["--replace-id", "x"],
        &["--action", "show"],
    ] {
        assert_eq!(Options::parse(&args(wrong)), None, "{wrong:?}");
    }
    // Under another name, it is Control Center
    assert_eq!(command_line(&args(&["/usr/libexec/sterenn-tools"])), None);
    assert_eq!(command_line(&args(&["sterenn-notify", "x"])), Some(2));
}

/// What the server is asked: application, notification to replace, icon,
/// title, body, buttons, hints and time
type Call = (
    String,
    u32,
    String,
    String,
    String,
    Vec<String>,
    HashMap<String, OwnedVariant>,
    i32,
);

/// Shows one with number 5 to a server that then sends these signals.
/// What was printed, and what the server got
async fn shown(options: &Options, signals: &[(&str, u32, &str)]) -> (String, String) {
    let (here, there) = std::os::unix::net::UnixStream::pair().unwrap();
    let server = Builder::unix_stream(there).p2p().server(Guid::generate());
    let bus = Builder::unix_stream(here).p2p();
    let (bus, server) = tokio::join!(bus.build(), server.build());
    let (bus, server) = (bus.unwrap(), server.unwrap());
    let mut out = Vec::new();
    let serve = async {
        let mut calls = MessageStream::from(&server);
        let call = calls.next().await.unwrap().unwrap();
        server.reply(&call.header(), &5u32).await.unwrap();
        for (member, id, action) in signals {
            let sent = match *member {
                "ActionInvoked" => {
                    let body = (id, action);
                    server
                        .emit_signal(None::<&str>, PATH, SERVER, *member, &body)
                        .await
                }
                _ => {
                    let body = (id, 2u32);
                    server
                        .emit_signal(None::<&str>, PATH, SERVER, *member, &body)
                        .await
                }
            };
            sent.unwrap();
        }
        let (app, replaces, icon, title, body, actions, hints, expires): Call =
            call.body().deserialize().unwrap();
        assert_eq!(u8::try_from(&*hints["urgency"]).unwrap(), 1);
        format!("{app} {replaces} {icon} {title} {body} {actions:?} {expires}")
    };
    let show = async {
        show(&bus, options, ("Title", "a.example"), &mut out)
            .await
            .unwrap();
    };
    let ((), got) =
        tokio::time::timeout(Duration::from_secs(20), async { tokio::join!(show, serve) })
            .await
            .expect("the notification ends");
    (String::from_utf8(out).unwrap(), got)
}

#[test]
fn waits_for_its_end() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let mut options =
        Options::parse(&args(&["--print-id", "--wait", "--action", "show=Show"])).unwrap();
    runtime.block_on(async {
        // (another one's button and end are not its own)
        let (out, _) = shown(
            &options,
            &[
                ("ActionInvoked", 4, "show"),
                ("NotificationClosed", 4, ""),
                ("Other", 5, ""),
                ("ActionInvoked", 5, "show"),
            ],
        )
        .await;
        assert_eq!(out, "5\nshow\n");
        let (out, _) = shown(&options, &[("NotificationClosed", 5, "")]).await;
        assert_eq!(out, "5\n");
        options.wait = false;
        options.print = false;
        let (out, _) = shown(&options, &[]).await;
        assert_eq!(out, "");
    });
}

/// What a work says when it ends after its window
#[test]
fn tells_an_end() {
    use sterenn_apps::failure;
    let told = |outcome, more, after| {
        let after = Duration::from_secs(after);
        end(Ended {
            title: "Trash".to_owned(),
            done: "The trash is empty.".to_owned(),
            more,
            after,
            outcome,
        })
    };
    let (words, body) = told(Some(Ok(())), false, 60).unwrap();
    assert_eq!(words, "“Trash” is done");
    assert_eq!(body, "The trash is empty.");
    // At once, or taken back
    assert_eq!(told(Some(Ok(())), false, 1), None);
    assert_eq!(told(None, false, 60), None);
    let (words, body) = told(Some(Ok(())), true, 1).unwrap();
    assert_eq!(words, "“Trash” is not finished");
    assert_eq!(
        body,
        "Its window was closed before the end. Open it again to go on."
    );
    let failure = failure::known("A file is still open on this disk.".to_owned());
    let (words, body) = told(Some(Err(failure)), false, 1).unwrap();
    assert_eq!(words, "“Trash” did not work");
    assert_eq!(body, "A file is still open on this disk.");
}
