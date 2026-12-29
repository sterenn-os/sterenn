// pam_sterenn_parental.so: the parental controls' check of each login, as a
// PAM account module (see build_files/26-parental-controls.sh).
//
// It runs `sterenn-parental-daemon login-check` for the account logging
// in. When the rules refuse it (bedtime, or the day's screen time used up),
// the login screen shows the reason, in the system's language, as a PAM
// error message (pam_exec could only show its own "... failed: exit code 1",
// and the login screen does not show the information messages pam_exec's
// "stdout" option sends). Accounts without rules are not affected, and an
// unexpected failure of the check lets the login go on: the service closes
// the session anyway if the rules say so. So does a check that takes longer
// than CHECK_TIMEOUT: the login screen must never hang on it.

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

const PAM_SUCCESS: c_int = 0;
const PAM_PERM_DENIED: c_int = 6;
const PAM_IGNORE: c_int = 25;
const PAM_ERROR_MSG: c_int = 3;
/// pam_get_item's item: the name of the service that logs in
const PAM_SERVICE: c_int = 1;
const LOG_NOTICE: c_int = 5;

const CHECK: &str = "/usr/libexec/sterenn-parental-daemon";
/// The check only reads a few small files: it answers at once
const CHECK_TIMEOUT: Duration = Duration::from_secs(5);
/// A refusal whose message did not come (the check's own text, untranslated)
const REFUSED: &str = "Parental controls do not allow logging in now. Ask a parent.";

// From libpam, which loads this module. Its name goes in the module: a program
// that opens libpam for itself alone (systemd) finds the functions too. The
// fuzz target has a libpam of its own
#[cfg_attr(not(fuzzing), link(name = "pam"))]
unsafe extern "C" {
    fn pam_get_user(pamh: *mut c_void, user: *mut *const c_char, prompt: *const c_char) -> c_int;
    fn pam_get_item(pamh: *const c_void, item: c_int, value: *mut *const c_void) -> c_int;
    // (pam_error() is a macro over it)
    fn pam_prompt(
        pamh: *mut c_void,
        style: c_int,
        response: *mut *mut c_char,
        fmt: *const c_char,
        ...
    ) -> c_int;
    fn pam_syslog(pamh: *mut c_void, priority: c_int, fmt: *const c_char, ...);
}

/// The output of a command that ends within `timeout`. None if it could
/// not start or took longer (it is then stopped)
fn output_within(command: &mut Command, timeout: Duration) -> Option<Output> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let start = Instant::now();
    loop {
        // (its few lines of output fit in the pipe: it never waits on us)
        match child.try_wait() {
            Ok(Some(_)) => return child.wait_with_output().ok(),
            Ok(None) if start.elapsed() < timeout => {
                std::thread::sleep(Duration::from_millis(20));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

/// What the check says about this login: None to let it in, or the message
/// saying why not
fn refusal(user: &str, service: &str) -> Option<String> {
    refusal_by(CHECK, user, service, CHECK_TIMEOUT)
}

fn refusal_by(check: &str, user: &str, service: &str, timeout: Duration) -> Option<String> {
    let output = output_within(
        Command::new(check)
            .arg("login-check")
            .env_clear()
            .env("PAM_USER", user)
            .env("PAM_SERVICE", service)
            .env("PATH", "/usr/bin:/usr/sbin"),
        timeout,
    )?;
    if output.status.code() != Some(1) {
        return None;
    }
    let message = on_one_line(&output.stdout);
    if !message.is_empty() {
        return Some(message);
    }
    // No reason given: the general message, in the system's language. The
    // check said no, so the login stays refused even without it
    let general = output_within(Command::new(check).arg("refusal").env_clear(), timeout)
        .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned())
        .filter(|message| !message.is_empty());
    Some(general.unwrap_or_else(|| REFUSED.to_owned()))
}

/// What the check printed, as the login screen shows it
pub(crate) fn on_one_line(printed: &[u8]) -> String {
    String::from_utf8_lossy(printed)
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// # Safety
/// Called by libpam with a valid handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pam_sm_acct_mgmt(
    pamh: *mut c_void,
    _flags: c_int,
    _argc: c_int,
    _argv: *const *const c_char,
) -> c_int {
    // SAFETY: libpam's handle, as it gave it
    unsafe { account(pamh, refusal) }
}

/// The answer to libpam for the account that logs in, and what the login
/// screen shows, from what `refusal` says of this account and this way in
///
/// # Safety
/// `pamh` is a valid handle of libpam.
pub(crate) unsafe fn account(
    pamh: *mut c_void,
    refusal: impl Fn(&str, &str) -> Option<String> + std::panic::RefUnwindSafe,
) -> c_int {
    let mut user: *const c_char = std::ptr::null();
    // SAFETY: valid handle from libpam. The user name stays libpam's
    if unsafe { pam_get_user(pamh, &mut user, std::ptr::null()) } != PAM_SUCCESS || user.is_null() {
        return PAM_IGNORE;
    }
    // SAFETY: a NUL-terminated string from libpam
    let user = unsafe { CStr::from_ptr(user) }
        .to_string_lossy()
        .into_owned();
    let mut service: *const c_void = std::ptr::null();
    // SAFETY: valid handle from libpam. The name stays libpam's
    let known = unsafe { pam_get_item(pamh, PAM_SERVICE, &mut service) } == PAM_SUCCESS;
    let service = if known && !service.is_null() {
        // SAFETY: a NUL-terminated string from libpam
        unsafe { CStr::from_ptr(service.cast()) }.to_string_lossy()
    } else {
        Default::default()
    };
    let Ok(refused) = std::panic::catch_unwind(|| refusal(&user, &service)) else {
        return PAM_IGNORE;
    };
    let Some(message) = refused else {
        return PAM_SUCCESS;
    };
    let message = CString::new(message.replace('\0', "")).unwrap_or_default();
    let log =
        CString::new(format!("login refused for {user}").replace('\0', "")).unwrap_or_default();
    // SAFETY: "%s" with one NUL-terminated string
    unsafe {
        pam_syslog(pamh, LOG_NOTICE, c"%s".as_ptr(), log.as_ptr());
        if !message.as_bytes().is_empty() {
            pam_prompt(
                pamh,
                PAM_ERROR_MSG,
                std::ptr::null_mut(),
                c"%s".as_ptr(),
                message.as_ptr(),
            );
        }
    }
    PAM_PERM_DENIED
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn output_within_returns_the_output() {
        let output = output_within(Command::new("echo").arg("hello"), CHECK_TIMEOUT).unwrap();
        assert!(output.status.success());
        assert_eq!(output.stdout, b"hello\n");
    }

    #[test]
    fn output_within_stops_a_slow_command() {
        let start = Instant::now();
        assert!(
            output_within(Command::new("sleep").arg("10"), Duration::from_millis(200)).is_none()
        );
        assert!(start.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn each_answer_of_the_check() {
        // A stand-in for the daemon: its answer to login-check, and its
        // general message
        let dir = std::env::temp_dir().join(format!("sterenn-pam-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let check = |name: &str, body: &str| {
            let path = dir.join(name);
            std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
            path.to_string_lossy().into_owned()
        };
        let refused = |script: &str, timeout| refusal_by(script, "lea", "login", timeout);
        let short = Duration::from_millis(300);
        // Allowed, no rules, or the check failing: the login goes on
        assert_eq!(refused(&check("allowed", "exit 0"), CHECK_TIMEOUT), None);
        assert_eq!(
            refused(&check("failed", "echo oops; exit 2"), CHECK_TIMEOUT),
            None
        );
        assert_eq!(refused(&check("slow", "sleep 5; exit 1"), short), None);
        assert_eq!(refused("/nonexistent/check", CHECK_TIMEOUT), None);
        // Refused: its reason on one line, for this account and this way in
        let reason = check(
            "reason",
            "[ \"$1\" = login-check ] && [ \"$PAM_USER$PAM_SERVICE\" = lealogin ] || exit 0\n\
             printf 'It is bedtime.\\n\\n  Back at 07:00. \\n'; exit 1",
        );
        assert_eq!(
            refused(&reason, CHECK_TIMEOUT).as_deref(),
            Some("It is bedtime. Back at 07:00.")
        );
        // Refused without a reason: the general message
        let general = check(
            "general",
            "[ \"$1\" = refusal ] && { echo 'Ask a parent.'; exit 0; }; exit 1",
        );
        assert_eq!(
            refused(&general, CHECK_TIMEOUT).as_deref(),
            Some("Ask a parent.")
        );
        // Refused, and the general message does not come: still refused
        let silent = check(
            "silent",
            "[ \"$1\" = refusal ] && { sleep 5; exit 0; }; exit 1",
        );
        assert_eq!(refused(&silent, short).as_deref(), Some(REFUSED));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn output_within_missing_program() {
        assert!(output_within(&mut Command::new("/nonexistent/check"), CHECK_TIMEOUT).is_none());
    }
}
