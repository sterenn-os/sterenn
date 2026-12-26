// Starting other programs from the apps, shared by the tour, Tools and
// Parental controls.

use std::cell::{Cell, RefCell};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// The two presses of a double click are closer than this
pub const DOUBLE_CLICK: Duration = Duration::from_millis(400);

/// What a button did last
struct Started {
    command: Vec<String>,
    at: Instant,
    failed: Arc<AtomicBool>,
}

thread_local! {
    static STARTED: RefCell<Option<Started>> = const { RefCell::new(None) };
    static CLICK_TIME: Cell<Option<Instant>> = const { Cell::new(None) };
}

/// For the tests: the time that the clicks see (None: the real one), as the
/// two of a double click can be far apart on a slow computer
pub fn set_click_time(at: Option<Instant>) {
    CLICK_TIME.set(at);
}

/// The time, for a click
pub fn click_time() -> Instant {
    CLICK_TIME.get().unwrap_or_else(Instant::now)
}

/// Whether a button does this now, such as starting a program with these
/// arguments: a double click does it once (None: its second click). What it
/// gives is set if the program does not start, so that "Try again" does at
/// once
pub fn once<S: AsRef<str>>(program: &str, args: &[S]) -> Option<Arc<AtomicBool>> {
    let mut command = vec![program.to_owned()];
    command.extend(args.iter().map(|arg| arg.as_ref().to_owned()));
    let now = click_time();
    STARTED.with_borrow_mut(|last| {
        let again = last.as_ref().is_some_and(|last| {
            last.command == command
                && now.saturating_duration_since(last.at) < DOUBLE_CLICK
                && !last.failed.load(Ordering::Relaxed)
        });
        if again {
            return None;
        }
        let failed = Arc::new(AtomicBool::new(false));
        *last = Some(Started {
            command,
            at: now,
            failed: Arc::clone(&failed),
        });
        Some(failed)
    })
}

/// For the tests: the last click was long ago
pub fn is_long_ago() {
    STARTED.set(None);
    CLICK_TIME.set(None);
}

/// Starts a program without waiting for it (a browser, another app)
pub fn spawn(program: &str, args: &[&str]) {
    spawn_with(program, args, None);
}

/// The same, with one more environment variable for the program
pub fn spawn_with(program: &str, args: &[&str], env: Option<(&str, &str)>) {
    start(program, args, env, || {});
}

/// The same as `spawn`, with what to do (aside) when the program ends with an
/// error
pub fn spawn_or(program: &str, args: &[&str], fails: impl FnOnce() + Send + 'static) {
    start(program, args, None, fails);
}

fn start(
    program: &str,
    args: &[&str],
    env: Option<(&str, &str)>,
    fails: impl FnOnce() + Send + 'static,
) {
    // (the second click of a double click)
    let Some(failed) = once(program, args) else {
        return;
    };
    let mut command = crate::host::program(program);
    command.args(args);
    if let Some((key, value)) = env {
        command.env(key, value);
    }
    match command.spawn() {
        // Waited for aside, so that a program that ends before this window
        // does not stay in the process list as a zombie
        Ok(mut child) => {
            std::thread::spawn(move || {
                if child.wait().is_ok_and(|status| !status.success()) {
                    fails();
                }
            });
        }
        Err(error) => {
            failed.store(true, Ordering::Relaxed);
            eprintln!("Could not start {program}: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::Host;

    #[test]
    fn starts_without_waiting() {
        let host = Host::new("process");
        host.program(
            "browser",
            "printf 'LANG=%s\\n' \"$LANG\" >> \"$ROOT/calls\"",
        );
        spawn_with(
            "browser",
            &["https://example.org"],
            Some(("LANG", "fr_FR.UTF-8")),
        );
        for _ in 0..500 {
            if host.calls().len() == 2 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(
            host.calls(),
            ["browser https://example.org", "LANG=fr_FR.UTF-8"]
        );
        // A program that is not there: nothing starts, nothing stops
        spawn("missing", &[]);
        assert_eq!(host.calls().len(), 2);
    }

    #[test]
    fn a_program_starts_once() {
        assert!(once("guide", &["backup"]).is_some());
        assert!(once("guide", &["backup"]).is_none());
        // Another page, then the first one again
        assert!(once("guide", &["phone"]).is_some());
        let first = once("guide", &["backup"]).expect("it starts");
        // It did not work: "Try again" starts it at once
        first.store(true, Ordering::Relaxed);
        assert!(once("guide", &["backup"]).is_some());
        set_click_time(Some(Instant::now() + DOUBLE_CLICK));
        assert!(once("guide", &["backup"]).is_some());
        assert!(once("guide", &["backup"]).is_none());
    }
}
