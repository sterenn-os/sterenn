// The login sessions of an account, as loginctl shows them: which one is on
// screen, and whether it is locked. Screen time counts from it
// (parental_daemon.rs), and the family board waits for it before it says a
// note was received (watch_board.rs).

use crate::host;

/// The PAM services of a login without a desktop: a text console, a
/// connection from another computer
const TEXT_LOGINS: [&str; 2] = ["login", "sshd"];

/// Whether a login with this PAM service opens a shell, not a desktop
pub fn is_text_login(service: &str) -> bool {
    TEXT_LOGINS.contains(&service)
}

/// One login session
pub struct Session {
    pub id: String,
    /// The session on screen (the active session of its seat), locked or not
    pub shown: bool,
    /// What the session says (logind's LockedHint): the lock screen sets
    /// it, but so can any program of the session's owner
    pub locked: bool,
    /// A desktop, not a terminal nor a connection from another computer
    pub desktop: bool,
}

/// The login sessions of an account (none when it is not logged in)
pub fn sessions(user: &str) -> Vec<Session> {
    let Ok(output) = host::program("loginctl")
        .args(["show-user", user, "-p", "Sessions", "--value"])
        .output()
    else {
        return Vec::new();
    };
    String::from_utf8_lossy(&output.stdout)
        .split_whitespace()
        .filter_map(|id| {
            let props = host::program("loginctl")
                .args([
                    "show-session",
                    id,
                    "-p",
                    "State",
                    "-p",
                    "LockedHint",
                    "-p",
                    "Class",
                    "-p",
                    "Type",
                    "-p",
                    "Service",
                ])
                .output()
                .ok()?;
            Some(session(id, &String::from_utf8_lossy(&props.stdout)))
        })
        .collect()
}

/// A session from its State, LockedHint, Class, Type and Service (loginctl
/// show-session): on screen when it is its seat's active session and a
/// user's (not one left open behind another account's, "Switch user", nor
/// the login screen's own), locked or not
pub fn session(id: &str, props: &str) -> Session {
    let prop = |name: &str| {
        props
            .lines()
            .find_map(|line| line.strip_prefix(name)?.strip_prefix('='))
            .unwrap_or_default()
    };
    Session {
        id: id.to_owned(),
        shown: prop("State") == "active" && prop("Class").starts_with("user"),
        locked: prop("LockedHint") == "yes",
        // (its owner can change the type, not the service)
        desktop: matches!(prop("Type"), "wayland" | "x11") && !is_text_login(prop("Service")),
    }
}

/// Whether an account's desktop is before someone's eyes: on screen, and
/// not locked
pub fn on_screen(user: &str) -> bool {
    sessions(user)
        .iter()
        .any(|session| session.desktop && session.shown && !session.locked)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_desktop_before_someone() {
        let host = host::Host::new("login-sessions");
        host.program(
            "loginctl",
            r#"case "$1" in
  show-user) echo "3 4";;
  show-session) cat "$ROOT/session-$2" 2>/dev/null;;
esac"#,
        );
        // (a connection from another computer is always "active")
        host.write(
            "/session-3",
            "State=active\nLockedHint=no\nClass=user\nType=tty\n",
        );
        for (state, locked, kind, service, seen) in [
            ("active", "no", "wayland", "cosmic-greeter", true),
            ("active", "no", "x11", "cosmic-greeter", true),
            ("active", "yes", "wayland", "cosmic-greeter", false),
            ("online", "no", "wayland", "cosmic-greeter", false),
            ("active", "no", "tty", "login", false),
            // A console that says it is a desktop
            ("active", "no", "wayland", "login", false),
        ] {
            host.write(
                "/session-4",
                &format!(
                    "State={state}\nLockedHint={locked}\nClass=user\nType={kind}\n\
                     Service={service}\n"
                ),
            );
            assert_eq!(on_screen("lea"), seen, "{state} {locked} {kind} {service}");
        }
        assert!(
            host.calls().contains(
                &"loginctl show-session 4 -p State -p LockedHint -p Class -p Type -p Service"
                    .to_owned()
            )
        );
    }
}
