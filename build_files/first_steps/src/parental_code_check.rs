// Parental controls' service: the parental code (parental_code.rs) saved
// for sterenn-parental-helper set-code, and checked for
// sterenn-parental-extend-code, as root, with a parent's password instead
// when the parent chooses it (tries of its own). libxcrypt's yescrypt, as
// for the accounts' passwords.

use super::write_private;
use std::ffi::{CStr, CString, c_char, c_int, c_ulong, c_void};
use std::io::{BufRead, Read};
use std::time::Duration;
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
    // SAFETY: both strings end with a zero; crypt_ra allocates `data`,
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
    // the system (null); the setting is allocated, freed below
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
    first_line(std::io::stdin())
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
/// alone); the wrong codes typed before it no longer lead to a wait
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
    let Some(typed) = line_within(std::io::stdin(), TYPED_WITHIN) else {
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
    let read = |path: &str| std::fs::read_to_string(path).unwrap_or_default();
    let Some(stored) = parent_hash(parent, &read("/etc/group"), &read("/etc/shadow")) else {
        eprintln!("{parent} is not a parent with a password");
        return NOT_A_PARENT;
    };
    let Some(typed) = line_within(std::io::stdin(), TYPED_WITHIN) else {
        eprintln!("Nothing typed in time");
        return 1;
    };
    attempt(user, Kind::Password, || matches(typed, &stored))
}

/// `code-waits`: when a code, then a parent's password, can be typed again
/// (unix times, 0: now), for the child's window to show it when it opens
pub(super) fn waits() -> i32 {
    let attempts = parental_code::load();
    let now = unix_now();
    let until = |kind| match parental_code::lock(&attempts, kind, now) {
        Lock::Until(at) => at,
        Lock::Open(_) => 0,
    };
    println!("{} {}", until(Kind::Code), until(Kind::Password));
    0
}

/// Checks what was typed in that account's session and notes it: right, or
/// the tries left, or a wait
fn attempt(user: &str, kind: Kind, right: impl FnOnce() -> bool) -> i32 {
    // One check at a time: two at once would both be let in by the count
    let _ = std::fs::create_dir_all(parental_rules::STATE_DIR);
    let lock_path = parental_code::attempts_path().with_extension("lock");
    let Ok(lock) = std::fs::File::create(&lock_path) else {
        eprintln!("Could not open {}", lock_path.display());
        return 1;
    };
    if lock.lock().is_err() {
        return 1;
    }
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
mod tests {
    use super::*;

    /// What was typed is read in time, or the check gives up: a caller
    /// that keeps its input open holds nobody up
    #[test]
    fn reads_what_was_typed_in_time() {
        let typed = std::io::Cursor::new(b"1234\nmore".to_vec());
        assert_eq!(
            line_within(typed, Duration::from_secs(5)),
            Some(Some("1234".to_owned()))
        );
        let (open, _writer) = std::io::pipe().expect("a pipe");
        let started = std::time::Instant::now();
        assert_eq!(line_within(open, Duration::from_millis(200)), None);
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn a_code_is_hashed_and_checked() {
        let hashed = hash("2468").expect("a hash");
        assert!(hashed.starts_with("$y$"));
        let setting = CString::new(hashed.clone()).expect("no zero");
        assert_eq!(crypt("2468", &setting).as_deref(), Some(hashed.as_str()));
        assert_ne!(crypt("2469", &setting).as_deref(), Some(hashed.as_str()));
        // A new salt each time
        assert_ne!(hash("2468").as_ref(), Some(&hashed));
        assert!(same(b"abc", b"abc") && !same(b"abc", b"abd") && !same(b"abc", b"ab"));
        assert!(matches(Some("2468".into()), &hashed) && !matches(None, &hashed));
    }

    #[test]
    fn a_damaged_or_old_hash_lets_no_code_in() {
        // Empty, cut, an unknown method, a zero inside, a locked password,
        // an old DES hash (no "$")
        let stored = [
            "",
            "*",
            "*0",
            "$y$",
            "$y$j9T$",
            "$zz$j9T$a$b",
            "$y$j9T$a\0$b",
            "!$y$j9T$a$b",
            "abJnggxhB/yWI",
        ];
        for stored in stored {
            for phrase in ["", "2468", stored] {
                assert!(
                    !matches(Some(phrase.into()), stored),
                    "{stored:?} {phrase:?}"
                );
            }
        }
    }

    #[test]
    fn only_a_parent_with_a_password_can_give_time() {
        let groups = "wheel:x:10:marie,alex,tom\nsterenn-children:x:975:lea,tom\n";
        let shadow = "marie:$y$j9T$salt$hash:20000::::::\nalex:!$y$locked:20000::::::\n\
                      tom:$y$j9T$x$y:20000::::::\nlea:$y$j9T$a$b:20000::::::\n";
        assert_eq!(
            parent_hash("marie", groups, shadow).as_deref(),
            Some("$y$j9T$salt$hash")
        );
        // Locked, a child made administrator, a child, nobody
        for user in ["alex", "tom", "lea", "bob"] {
            assert_eq!(parent_hash(user, groups, shadow), None, "{user}");
        }
        assert_eq!(members(groups, "wheel"), ["marie", "alex", "tom"]);
        assert!(members("wheel:x:10:\n", "wheel").is_empty());
    }
}
