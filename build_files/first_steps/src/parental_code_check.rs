// Parental controls' service: the parental code (parental_code.rs) saved
// for sterenn-parental-helper set-code, and checked for
// sterenn-parental-extend-code, as root, with a parent's password instead
// when the parent chooses it (tries of its own). libxcrypt's yescrypt, as
// for the accounts' passwords.

use super::write_private;
use std::ffi::{CStr, CString, c_char, c_int, c_ulong, c_void};
use std::io::{BufRead, Read};
use std::time::Duration;
use sterenn_core::host;
use sterenn_core::parental_code::{self, Attempt, Kind, Lock, Outcome};
use sterenn_core::parental_rules;

#[link(name = "crypt")]
unsafe extern "C" {
    fn crypt_gensalt_ra(
        prefix: *const c_char,
        count: c_ulong,
        rbytes: *const c_char,
        nrbytes: c_int,
    ) -> *mut c_char;
    fn crypt_ra(
        phrase: *const c_char,
        setting: *const c_char,
        data: *mut *mut c_void,
        size: *mut c_int,
    ) -> *mut c_char;
}

unsafe extern "C" {
    fn free(pointer: *mut c_void);
}

/// The hash of a phrase with a setting (a new salt, or a hash to check
/// against)
fn crypt(phrase: &str, setting: &CStr) -> Option<String> {
    let phrase = CString::new(phrase).ok()?;
    let mut data: *mut c_void = std::ptr::null_mut();
    let mut size: c_int = 0;
    // SAFETY: both strings end with a zero. crypt_ra allocates `data`,
    // freed below, and returns a string inside it (or null)
    unsafe {
        let hashed = crypt_ra(phrase.as_ptr(), setting.as_ptr(), &mut data, &mut size);
        let result = (!hashed.is_null())
            .then(|| CStr::from_ptr(hashed).to_string_lossy().into_owned())
            // A failure is a string starting with "*"
            .filter(|hashed| hashed.starts_with('$'));
        free(data);
        result
    }
}

/// A new yescrypt hash of a code
fn hash(code: &str) -> Option<String> {
    let prefix = CString::new("$y$").ok()?;
    // SAFETY: a zero-terminated prefix, the default cost, random bytes from
    // the system (null). The setting is allocated, freed below
    let setting = unsafe { crypt_gensalt_ra(prefix.as_ptr(), 0, std::ptr::null(), 0) };
    if setting.is_null() {
        return None;
    }
    // SAFETY: crypt_gensalt_ra returns a zero-terminated string
    let result = crypt(code, unsafe { CStr::from_ptr(setting) });
    // SAFETY: allocated by crypt_gensalt_ra
    unsafe { free(setting.cast()) };
    result
}

/// Compares in a time that does not depend on where they differ
fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0, |diff, (x, y)| diff | (x ^ y)) == 0
}

/// The first line of the standard input
fn read_line() -> Option<String> {
    first_line(host::stdin())
}

fn first_line(input: impl Read) -> Option<String> {
    let mut line = String::new();
    std::io::BufReader::new(input.take(4096))
        .read_line(&mut line)
        .ok()?;
    Some(line.trim_end_matches(['\n', '\r']).to_owned())
}

/// How long a check waits for what was typed: the window writes it at once
const TYPED_WITHIN: Duration = Duration::from_secs(10);

/// The first line of `input`, within `limit` (None: nothing came in time).
/// Read before a check takes its lock, so that a caller that keeps its
/// input open holds up nobody else's check.
fn line_within<R: Read + Send + 'static>(input: R, limit: Duration) -> Option<Option<String>> {
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = send.send(first_line(input));
    });
    receive.recv_timeout(limit).ok()
}

/// The code on the first line of the standard input
fn read_code() -> Option<String> {
    read_line().filter(|code| parental_code::valid(code))
}

/// Whether a phrase gives a stored hash
fn matches(phrase: Option<String>, stored: &str) -> bool {
    match (phrase, CString::new(stored)) {
        (Some(phrase), Ok(setting)) => crypt(&phrase, &setting)
            .is_some_and(|hashed| same(hashed.as_bytes(), stored.as_bytes())),
        _ => false,
    }
}

/// The members of a group, from a group file
fn members<'a>(groups: &'a str, group: &str) -> Vec<&'a str> {
    groups
        .lines()
        .find(|line| line.split(':').next() == Some(group))
        .and_then(|line| line.split(':').nth(3))
        .map(|list| list.split(',').filter(|name| !name.is_empty()).collect())
        .unwrap_or_default()
}

/// A parent's password hash: an administrator who is not a child, with a
/// password (not locked)
fn parent_hash(parent: &str, groups: &str, shadow: &str) -> Option<String> {
    if !members(groups, super::ADMINS).contains(&parent)
        || members(groups, super::GROUP).contains(&parent)
    {
        return None;
    }
    shadow
        .lines()
        .find(|line| line.split(':').next() == Some(parent))
        .and_then(|line| line.split(':').nth(1))
        .filter(|hash| hash.starts_with('$'))
        .map(str::to_owned)
}

fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() as i64)
}

/// `code-set`: saves the code on the standard input (its hash, for root
/// alone). The wrong codes typed before it no longer lead to a wait
pub(super) fn set() -> i32 {
    use std::os::unix::fs::OpenOptionsExt;
    let Some(hashed) = read_code().and_then(|code| hash(&code)) else {
        eprintln!("Not a parental code (4 to 6 digits), or it could not be hashed");
        return 1;
    };
    let path = parental_code::hash_path();
    let tmp = path.with_extension("tmp");
    let _ = std::fs::remove_file(&tmp);
    let written = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp)
        .and_then(|mut file| std::io::Write::write_all(&mut file, format!("{hashed}\n").as_bytes()))
        .and_then(|()| std::fs::rename(&tmp, &path));
    if let Err(error) = written {
        eprintln!("Could not save the parental code: {error}");
        return 1;
    }
    let new = Attempt {
        at: unix_now(),
        user: "-".to_owned(),
        outcome: Outcome::New,
        kind: Kind::Code,
    };
    if let Err(error) = write_private(
        &parental_code::attempts_path(),
        &parental_code::with(&parental_code::load(), new),
    ) {
        eprintln!("Could not note the new code: {error}");
    }
    0
}

/// What `code-check` exits with, beside 0 (right) and 1 (could not check)
const WRONG: i32 = 10;
const WAIT: i32 = 11;
const NO_CODE: i32 = 12;
const NOT_A_PARENT: i32 = 13;

/// `code-check <user>`: checks the code on the standard input, typed in
/// that account's session, and notes it. Prints the tries left after a
/// wrong one, or when a code can be typed again (unix time).
pub(super) fn check(user: Option<&String>) -> i32 {
    let Some(user) = user.filter(|user| parental_rules::valid_user(user)) else {
        eprintln!("Usage: sterenn-parental-daemon code-check <user>");
        return 2;
    };
    let Ok(stored) = std::fs::read_to_string(parental_code::hash_path()) else {
        eprintln!("No parental code");
        return NO_CODE;
    };
    let Some(typed) = line_within(host::stdin(), TYPED_WITHIN) else {
        eprintln!("Nothing typed in time");
        return 1;
    };
    let code = typed.filter(|code| parental_code::valid(code));
    attempt(user, Kind::Code, || matches(code, stored.trim()))
}

/// `password-check <user> <parent>`: as code-check, with that parent's
/// password on the standard input, and tries of its own
pub(super) fn check_password(user: Option<&String>, parent: Option<&String>) -> i32 {
    let (Some(user), Some(parent)) = (
        user.filter(|user| parental_rules::valid_user(user)),
        parent.filter(|parent| parental_rules::valid_user(parent)),
    ) else {
        eprintln!("Usage: sterenn-parental-daemon password-check <user> <parent>");
        return 2;
    };
    let read = |path: &str| std::fs::read_to_string(host::file(path)).unwrap_or_default();
    let Some(stored) = parent_hash(parent, &read("/etc/group"), &read("/etc/shadow")) else {
        eprintln!("{parent} is not a parent with a password");
        return NOT_A_PARENT;
    };
    let Some(typed) = line_within(host::stdin(), TYPED_WITHIN) else {
        eprintln!("Nothing typed in time");
        return 1;
    };
    attempt(user, Kind::Password, || matches(typed, &stored))
}

/// `code-waits`: when a code, then a parent's password, can be typed again
/// (unix times, 0: now), for the child's window to show it when it opens
pub(super) fn waits(out: &mut impl std::io::Write) -> i32 {
    let _ = writeln!(out, "{}", waits_at(&parental_code::load(), unix_now()));
    0
}

fn waits_at(attempts: &[Attempt], now: i64) -> String {
    let until = |kind| match parental_code::lock(attempts, kind, now) {
        Lock::Until(at) => at,
        Lock::Open(_) => 0,
    };
    format!("{} {}", until(Kind::Code), until(Kind::Password))
}

/// How long a check waits for another one to end
const OTHER_WITHIN: Duration = Duration::from_secs(10);

/// One check at a time, until the file is dropped: two at once would both
/// be let in by the count. None when another still holds it after `limit`.
fn alone(limit: Duration) -> Option<std::fs::File> {
    let _ = std::fs::create_dir_all(parental_rules::state_dir());
    let path = parental_code::attempts_path().with_extension("lock");
    let lock = match lock_file(&path) {
        Ok(lock) => lock,
        Err(error) => {
            eprintln!("Could not open {}: {error}", path.display());
            return None;
        }
    };
    let started = std::time::Instant::now();
    while lock.try_lock().is_err() {
        if started.elapsed() >= limit {
            eprintln!("Another check of a code or a password has not ended");
            return None;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Some(lock)
}

/// The lock's file, which root alone can open: whoever opens it can hold it.
/// One that others could open is replaced, they may hold it already.
fn lock_file(path: &std::path::Path) -> std::io::Result<std::fs::File> {
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let open = || {
        std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .open(path)
    };
    let lock = open()?;
    if lock.metadata()?.permissions().mode() & 0o077 == 0 {
        return Ok(lock);
    }
    std::fs::remove_file(path)?;
    open()
}

/// The tries typed while the clock was ahead, once it is right again
/// (parental_code.rs), at the service's turns
pub(super) fn date_right(now: i64) {
    if parental_code::dated_right(&parental_code::load(), now).is_none() {
        return;
    }
    // (a check runs: at the next turn)
    let Some(_lock) = alone(Duration::ZERO) else {
        return;
    };
    if let Some(text) = parental_code::dated_right(&parental_code::load(), now)
        && let Err(error) = write_private(&parental_code::attempts_path(), &text)
    {
        eprintln!("Could not put the dates of the codes typed right: {error}");
    }
}

/// Checks what was typed in that account's session and notes it: right, or
/// the tries left, or a wait
fn attempt(user: &str, kind: Kind, right: impl FnOnce() -> bool) -> i32 {
    let Some(_lock) = alone(OTHER_WITHIN) else {
        return 1;
    };
    let now = unix_now();
    let attempts = parental_code::load();
    if let Lock::Until(at) = parental_code::lock(&attempts, kind, now) {
        println!("{at}");
        return WAIT;
    }
    let right = right();
    let attempt = Attempt {
        at: now,
        user: user.to_owned(),
        outcome: if right {
            Outcome::Right
        } else {
            Outcome::Wrong
        },
        kind,
    };
    let text = parental_code::with(&attempts, attempt);
    if let Err(error) = write_private(&parental_code::attempts_path(), &text) {
        // Not noted: not checked either, or the tries would not count
        eprintln!("Could not note the code typed: {error}");
        return 1;
    }
    if right {
        return 0;
    }
    match parental_code::lock(&parental_code::parse(&text), kind, now) {
        Lock::Until(at) => {
            println!("{at}");
            WAIT
        }
        Lock::Open(tries) => {
            println!("{tries}");
            WRONG
        }
    }
}

#[cfg(test)]
#[path = "parental_code_check_tests.rs"]
mod tests;
