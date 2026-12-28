// The parental code and a parent's password, checked as root: the hash,
// what was typed, the tries and the waits.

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

const HASH: &str = "/var/lib/sterenn/parental-rules/code.hash";

fn lea() -> Option<String> {
    Some("lea".to_owned())
}

/// A parent sets the code: only its hash is kept, for root alone, and the
/// wrong codes typed before it no longer count
#[test]
fn sets_the_code() {
    let host = crate::tests::family("code-set");
    host.set_input("12a4\n");
    assert_eq!(set(), 1);
    assert!(!host.exists(HASH));
    host.set_input("2468\n");
    assert_eq!(set(), 0);
    use std::os::unix::fs::PermissionsExt;
    let meta = std::fs::metadata(host.path(HASH)).unwrap();
    assert_eq!(meta.permissions().mode() & 0o777, 0o600);
    let stored = std::fs::read_to_string(host.path(HASH)).unwrap();
    assert!(stored.starts_with("$y$") && stored.ends_with('\n'));
    assert!(!stored.contains("2468"));
    let attempts = parental_code::load();
    assert_eq!(attempts.last().map(|a| a.outcome), Some(Outcome::New));
    // A folder where it goes: not saved
    std::fs::remove_file(host.path(HASH)).unwrap();
    std::fs::create_dir_all(host.path(HASH).join("x")).unwrap();
    assert_eq!(set(), 1);
}

/// The code typed in the child's session: right, wrong with the tries
/// left, then a wait
#[test]
fn checks_the_code_and_counts_the_tries() {
    let host = crate::tests::family("code-check");
    assert_eq!(check(lea().as_ref()), NO_CODE);
    host.set_input("2468\n");
    assert_eq!(set(), 0);
    assert_eq!(check(lea().as_ref()), 0);
    host.set_input("1357\n");
    assert_eq!(check(lea().as_ref()), WRONG);
    assert_eq!(check(lea().as_ref()), WRONG);
    assert_eq!(check(lea().as_ref()), WAIT);
    // Even the right one waits now
    host.set_input("2468\n");
    assert_eq!(check(lea().as_ref()), WAIT);
    let now = unix_now();
    let until = waits_at(&parental_code::load(), now);
    let (code, password) = until.split_once(' ').unwrap();
    assert!(code.parse::<i64>().unwrap() > now);
    assert_eq!(password, "0");
    let mut out = Vec::new();
    assert_eq!(waits(&mut out), 0);
    let written = String::from_utf8(out).unwrap();
    assert_eq!(written.trim_end().split_once(' ').unwrap().1, "0");
    assert!(written.split_once(' ').unwrap().0.parse::<i64>().unwrap() > 1_700_000_000);
    // Not a code: wrong, never checked against the hash
    let host = crate::tests::family("code-not-a-code");
    host.set_input("2468\n");
    assert_eq!(set(), 0);
    host.set_input("24680000\n");
    assert_eq!(check(lea().as_ref()), WRONG);
    assert_eq!(check(None), 2);
    assert_eq!(check(Some(&"../lea".to_owned())), 2);
    assert_eq!(waits_at(&[], 0), "0 0");
}

/// A parent's password instead of the code: tries of its own
#[test]
fn checks_a_parent_s_password() {
    let host = crate::tests::family("code-password");
    let marie = Some("marie".to_owned());
    assert_eq!(check_password(lea().as_ref(), marie.as_ref()), NOT_A_PARENT);
    host.write(
        "/etc/group",
        "wheel:x:10:marie\nsterenn-children:x:980:lea\n",
    );
    host.write(
        "/etc/shadow",
        &format!("marie:{}:20000::::::\n", hash("correct horse").unwrap()),
    );
    host.set_input("correct horse\n");
    assert_eq!(check_password(lea().as_ref(), marie.as_ref()), 0);
    host.set_input("wrong\n");
    assert_eq!(check_password(lea().as_ref(), marie.as_ref()), WRONG);
    // The code's tries are apart
    assert_eq!(check(lea().as_ref()), NO_CODE);
    assert_eq!(check_password(lea().as_ref(), None), 2);
    assert_eq!(check_password(None, marie.as_ref()), 2);
    // Not noted, not checked: the tries must count
    let attempts = parental_code::attempts_path();
    std::fs::remove_file(&attempts).unwrap();
    std::fs::create_dir_all(attempts.join("x")).unwrap();
    host.set_input("correct horse\n");
    assert_eq!(check_password(lea().as_ref(), marie.as_ref()), 1);
}

/// Two codes are the same only where every byte is
#[test]
fn compares_every_byte() {
    assert!(same(b"2468", b"2468"));
    assert!(!same(b"2468", b"2469"));
    assert!(!same(b"2468", b"24680"));
    // (two differences never cancel each other)
    assert!(!same(&[1, 1], &[0, 0]));
}

/// Whoever can open the lock can hold it: root alone, also where an older
/// version made it for everyone. A held one never holds up the service.
#[test]
fn the_lock_is_root_s_alone() {
    use std::os::unix::fs::PermissionsExt;
    let host = crate::tests::family("code-lock");
    let path = parental_code::attempts_path().with_extension("lock");
    host.write("/var/lib/sterenn/parental-controls/code-attempts.lock", "");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
    let child = std::fs::File::open(&path).unwrap();
    child.lock().unwrap();
    let held = one_check(Duration::ZERO).expect("the child's hold is on the old file");
    let mode = std::fs::metadata(&path).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    // Another check runs: the service goes on, and dates them later
    let now = unix_now();
    let ahead = format!("{} lea wrong\n", now + 7200);
    std::fs::write(parental_code::attempts_path(), &ahead).unwrap();
    let started = std::time::Instant::now();
    date_right(now);
    assert!(started.elapsed() < Duration::from_secs(5));
    assert_eq!(parental_code::load()[0].at, now + 7200);
    drop(held);
    // (a program that another test starts holds it too until it runs)
    let dated = (0..100).any(|_| {
        date_right(now);
        std::thread::sleep(Duration::from_millis(20));
        parental_code::load()[0].at == now
    });
    assert!(dated);
}
