// Parental controls' service: the parental code (parental_code.rs) saved
// for sterenn-parental-helper set-code, and checked for
// sterenn-parental-extend-code, as root. libxcrypt's yescrypt, as for the
// accounts' passwords.

use super::write_private;
use std::ffi::{CStr, CString, c_char, c_int, c_ulong, c_void};
use std::io::BufRead;
use sterenn_core::parental_code::{self, Attempt, Lock, Outcome};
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

/// The code on the first line of the standard input
fn read_code() -> Option<String> {
    let mut line = String::new();
    std::io::stdin().lock().read_line(&mut line).ok()?;
    let code = line.trim_end_matches(['\n', '\r']).to_owned();
    parental_code::valid(&code).then_some(code)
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
    if let Lock::Until(at) = parental_code::lock(&attempts, now) {
        println!("{at}");
        return WAIT;
    }
    let stored = stored.trim();
    let right = match (read_code(), CString::new(stored)) {
        (Some(code), Ok(setting)) => {
            crypt(&code, &setting).is_some_and(|hashed| same(hashed.as_bytes(), stored.as_bytes()))
        }
        _ => false,
    };
    let attempt = Attempt {
        at: now,
        user: user.clone(),
        outcome: if right {
            Outcome::Right
        } else {
            Outcome::Wrong
        },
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
    match parental_code::lock(&parental_code::parse(&text), now) {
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

    #[test]
    fn a_code_is_hashed_and_checked() {
        let hashed = hash("2468").expect("a hash");
        assert!(hashed.starts_with("$y$"));
        let setting = CString::new(hashed.clone()).expect("no zero");
        assert_eq!(crypt("2468", &setting).as_deref(), Some(hashed.as_str()));
        assert_ne!(crypt("2469", &setting).as_deref(), Some(hashed.as_str()));
        // A new salt each time
        assert_ne!(hash("2468"), Some(hashed));
        assert!(same(b"abc", b"abc") && !same(b"abc", b"abd") && !same(b"abc", b"ab"));
    }
}
