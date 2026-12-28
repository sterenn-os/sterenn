// Getting files back: the dates of someone's copies, one of them opened
// for the person who asked, and closed.

use super::*;

#[test]
fn device_names_keep_their_backslashes() {
    assert_eq!(
        unit_word(r"dev-disk-by\x2duuid-1B2C\x2d3D4E.device"),
        r"dev-disk-by\\x2duuid-1B2C\\x2d3D4E.device"
    );
}

#[test]
fn restic_times_are_read() {
    assert_eq!(unix_time("1970-01-01T00:00:00Z"), Some(0));
    assert_eq!(
        unix_time("2026-12-06T17:40:12.123456789+01:00"),
        Some(1_796_575_212)
    );
    assert_eq!(unix_time("2026-12-06T16:40:12Z"), Some(1_796_575_212));
    assert_eq!(unix_time("2026-12-06T11:40:12-05:00"), Some(1_796_575_212));
    assert_eq!(unix_time("2026-12-06T22:10:12+05:30"), Some(1_796_575_212));
    assert_eq!(unix_time("yesterday"), None);
}

#[test]
fn copies_are_listed_newest_first() {
    let json = br#"[
        {"time":"2026-12-05T18:15:00+01:00","short_id":"aaaa1111","hostname":"marie-pc_3f9a1c","paths":["/var/home/lea"],"tags":["account-lea"]},
        {"time":"2026-12-07T18:02:00+01:00","short_id":"bbbb2222","hostname":"marie-pc_3f9a1c","paths":["/var/home/lea"],"tags":["account-lea"]}
    ]"#;
    let listed = snapshots(json);
    assert_eq!(listed[0].id, "bbbb2222");
    assert_eq!(listed[1].path, "/var/home/lea");
    assert_eq!(listed[1].host, "marie-pc_3f9a1c");
    assert_eq!(listed[1].tag(), tag("lea", &Accounts::default()));
    assert_eq!(tag(FAMILY, &Accounts::default()), "family-folder");
}

#[test]
fn the_other_copies_are_another_computers_or_of_someone_gone() {
    let _host = backup_host("own");
    let config = Config {
        disk: "1b2c-3d4e".to_owned(),
        name: "SanDisk".to_owned(),
        capacity: 0,
        left_out: vec!["paul".to_owned()],
        family: true,
        protected: true,
        computer: HERE.to_owned(),
    };
    let names = ours(&config, &Accounts::default());
    assert_eq!(names, ["account-marie", "account-lea", FAMILY]);
    let copy = |host: &str, tag: &str| Snapshot {
        time: 0,
        id: "aaaa1111".to_owned(),
        host: host.to_owned(),
        path: String::new(),
        tags: vec![tag.to_owned()],
    };
    assert!(copy(HERE, "account-lea").own(&config, &names));
    assert!(copy(HERE, FAMILY).own(&config, &names));
    // Left out, an account removed (another now has its name, or none),
    // another computer
    assert!(!copy(HERE, "account-paul").own(&config, &names));
    assert!(!copy(HERE, "account-lea@1797523200").own(&config, &names));
    assert!(!copy(HERE, "account-zoe").own(&config, &names));
    assert!(!copy("old-pc_77aa01", "account-lea").own(&config, &names));
    assert!(!copy("old-pc_77aa01", FAMILY).own(&config, &names));
}

use std::os::unix::fs::{MetadataExt, PermissionsExt};

use crate::host::Host;
use crate::tests::{DISK as DRIVE, backup_host, restic_answers, set_up_backup};

/// A copy as restic lists it
fn copy(time: &str, id: &str, host: &str, path: &str, tag: &str) -> String {
    format!(
        r#"{{"time":"{time}","short_id":"{id}","hostname":"{host}","paths":["{path}"],"tags":["{tag}"]}}"#
    )
}

const HERE: &str = "marie-pc_3f9a1c";

/// A computer whose backup is set up, the drive plugged in. The caller is
/// the user running the tests, so that the folder of their copy is theirs
fn restore_host(name: &str) -> (Host, u32) {
    let host = backup_host(name);
    set_up_backup(&host, false);
    let uid = std::fs::metadata(&host.root).unwrap().uid();
    host.set_env("PKEXEC_UID", &uid.to_string());
    host.program(
        "systemd-escape",
        r"printf '%s\n' 'dev-disk-by\x2duuid-1234\x2dabcd.device'",
    );
    // (the copy shows up as restic mount would show it)
    host.program(
        "systemd-run",
        r#"for a in "$@"; do last="$a"; done; mkdir -p "$last/ids/$(cat "$ROOT/shown")""#,
    );
    (host, uid)
}

#[test]
fn the_dates_are_someones_copies_made_here() {
    let (host, _) = restore_host("dates");
    let listed = [
        copy(
            "2026-12-05T18:15:00Z",
            "aaaa1111",
            HERE,
            "/var/home/lea",
            "account-lea",
        ),
        copy(
            "2026-12-07T18:00:00Z",
            "bbbb2222",
            HERE,
            "/var/home/lea",
            "account-lea",
        ),
    ];
    restic_answers(&host, "snapshots", &format!("[{}]", listed.join(",")), 0);
    let time = |text: &str| unix_time(text).unwrap();
    assert_eq!(
        date_lines("lea"),
        Ok(format!(
            "{} bbbb2222\n{} aaaa1111\n",
            time("2026-12-07T18:00:00Z"),
            time("2026-12-05T18:15:00Z")
        ))
    );
    let call = host
        .calls()
        .into_iter()
        .find(|call| call.contains(" snapshots "))
        .unwrap();
    assert!(call.ends_with(&format!(
        "snapshots --json --no-lock --host {HERE} --tag account-lea"
    )));
    assert_eq!(dates("lea"), 0);
    // The drive let go: no copy is open
    assert!(
        host.calls()
            .iter()
            .any(|call| call.starts_with("umount --lazy "))
    );
    restic_answers(&host, "snapshots", "", 1);
    assert_eq!(dates("lea"), 1);
    std::fs::remove_file(host.path("/bin/restic")).unwrap();
    assert_eq!(dates("lea"), 1);
}

#[test]
fn the_other_copies_are_listed_with_their_computer() {
    let (host, _) = restore_host("others");
    let listed = [
        copy(
            "2026-12-07T18:00:00Z",
            "bbbb2222",
            HERE,
            "/var/home/lea",
            "account-lea",
        ),
        copy(
            "2026-12-06T18:00:00Z",
            "cccc3333",
            HERE,
            "/var/home/Family",
            FAMILY,
        ),
        copy(
            "2026-11-01T10:00:00Z",
            "dddd4444",
            "old-pc_77aa01",
            "/var/home/lea",
            "account-lea",
        ),
        copy(
            "2026-12-01T10:00:00Z",
            "eeee5555",
            HERE,
            "/var/home/paul",
            "account-paul",
        ),
        copy(
            "2026-12-02T10:00:00Z",
            "ffff6666",
            HERE,
            "/x",
            "not-a-copy-of-ours",
        ),
    ];
    restic_answers(&host, "snapshots", &format!("[{}]", listed.join(",")), 0);
    let time = |text: &str| unix_time(text).unwrap();
    assert_eq!(
        date_lines(OTHERS),
        Ok(format!(
            "{} eeee5555 {HERE} account-paul\n{} dddd4444 old-pc_77aa01 account-lea\n",
            time("2026-12-01T10:00:00Z"),
            time("2026-11-01T10:00:00Z")
        ))
    );
    let call = host
        .calls()
        .into_iter()
        .find(|call| call.contains(" snapshots "))
        .unwrap();
    assert!(call.ends_with("snapshots --json --no-lock"));
}

#[test]
fn no_dates_without_a_set_up_or_the_drive() {
    let host = backup_host("dates-nothing");
    assert_eq!(dates("lea"), 1);
    set_up_backup(&host, false);
    std::fs::remove_file(host.path(&format!("/dev/disk/by-uuid/{DRIVE}"))).unwrap();
    assert_eq!(dates("lea"), NOT_PLUGGED);
    // A copy open: the drive stays mounted
    let host = backup_host("dates-open");
    set_up_backup(&host, false);
    host.program(
        "systemctl",
        "echo sterenn-backup-open-1002.service loaded active running",
    );
    restic_answers(&host, "snapshots", "[]", 0);
    assert_eq!(date_lines("lea"), Ok(String::new()));
    assert!(!host.calls().iter().any(|call| call.starts_with("umount ")));
}

#[test]
fn a_copy_opens_in_a_folder_only_the_caller_reaches() {
    let (host, uid) = restore_host("open");
    let listed = copy(
        "2026-12-07T18:00:00Z",
        "bbbb2222",
        HERE,
        "/var/home/lea",
        "account-lea",
    );
    restic_answers(&host, "snapshots", &format!("[{listed}]"), 0);
    host.write("/shown", "bbbb2222/var/home/lea");
    host.program(
        "systemctl",
        r#"[ "$1" != list-units ] || echo sterenn-backup-open.service"#,
    );
    assert_eq!(open("lea", "bbbb2222"), 0);
    let own = host.path(OPEN).join(uid.to_string());
    // (root's: the links of its person are not followed)
    assert_eq!(
        std::fs::metadata(&own).unwrap().permissions().mode() & 0o777,
        0o700
    );
    for done in ["chown 0:0", "setxattr system.posix_acl_access"] {
        let done = format!("{done} {OPEN}/{uid}");
        assert!(host.calls().contains(&done), "{:?}", host.calls());
    }
    assert_eq!(
        std::fs::read_to_string(own.join("about")).unwrap(),
        format!("lea\n{}\n", unix_time("2026-12-07T18:00:00Z").unwrap())
    );
    let calls = host.calls();
    let unit = format!("sterenn-backup-open-{uid}.service");
    assert!(calls.contains(&format!("systemctl stop {unit}")));
    assert!(!calls.iter().any(|call| call.starts_with("umount ")));
    let run = calls
        .iter()
        .find(|call| call.starts_with("systemd-run "))
        .unwrap();
    for part in [
        format!("--collect --unit={unit}"),
        format!(r"--property=BindsTo=user@{uid}.service dev-disk-by\\x2duuid-1234\\x2dabcd.device"),
        format!("--property=ExecStopPost=/usr/libexec/sterenn-backup closed {uid}"),
        "--property=NoNewPrivileges=yes".to_owned(),
        "--property=IPAddressDeny=any".to_owned(),
        "--setenv HOME=/root".to_owned(),
        format!("mount --host {HERE} --tag account-lea --allow-other --no-default-permissions"),
        format!("--path-template ids/%i {}", own.join("copy").display()),
    ] {
        assert!(run.contains(&part), "{run}");
    }
}

/// An account made after another of the same name was removed
#[test]
fn a_new_account_does_not_get_the_copies_of_an_old_one() {
    let (host, _) = restore_host("open-again");
    host.write(
        "/var/lib/sterenn/accounts.json",
        r#"{"v":2,"accounts":{"lea":{"uid":1001,"version":"a","since":1797523200}}}"#,
    );
    let old = copy(
        "2026-12-07T18:00:00Z",
        "bbbb2222",
        HERE,
        "/var/home/lea",
        "account-lea",
    );
    let new = copy(
        "2026-12-18T18:00:00Z",
        "cccc3333",
        HERE,
        "/var/home/lea",
        "account-lea@1797523200",
    );
    restic_answers(&host, "snapshots", &format!("[{old}]"), 0);
    assert_eq!(open("lea", "bbbb2222"), NOT_YOURS);
    host.write("/shown", "bbbb2222/var/home/lea");
    assert_eq!(open(OTHERS, "bbbb2222"), 0);
    restic_answers(&host, "snapshots", &format!("[{new}]"), 0);
    host.write("/shown", "cccc3333/var/home/lea");
    assert_eq!(open("lea", "cccc3333"), 0);
    assert_eq!(open(OTHERS, "cccc3333"), NOT_YOURS);
    // Only hers are asked for, and shown
    assert!(date_lines("lea").is_ok());
    let calls = host.calls();
    assert!(
        calls
            .iter()
            .any(|call| call.ends_with("--tag account-lea@1797523200"))
    );
    let mount = "mount --host marie-pc_3f9a1c --tag account-lea@1797523200 --allow-other";
    assert!(calls.iter().any(|call| call.contains(mount)));
}

#[test]
fn only_the_callers_copies_open() {
    let (host, _) = restore_host("open-refused");
    let pauls = copy(
        "2026-12-01T10:00:00Z",
        "eeee5555",
        HERE,
        "/var/home/paul",
        "account-paul",
    );
    restic_answers(&host, "snapshots", &format!("[{pauls}]"), 0);
    assert_eq!(open("lea", "eeee5555"), NOT_YOURS);
    // Another computer's copy of Léa: one of the other copies
    let old = copy(
        "2026-11-01T10:00:00Z",
        "dddd4444",
        "old-pc_77aa01",
        "/var/home/lea",
        "account-lea",
    );
    restic_answers(&host, "snapshots", &format!("[{old}]"), 0);
    assert_eq!(open("lea", "dddd4444"), NOT_YOURS);
    host.write("/shown", "dddd4444/var/home/lea");
    assert_eq!(open(OTHERS, "dddd4444"), 0);
    // Not a copy of an account or of the Family folder
    let odd = copy(
        "2026-12-02T10:00:00Z",
        "ffff6666",
        "old-pc_77aa01",
        "/x",
        "something",
    );
    restic_answers(&host, "snapshots", &format!("[{odd}]"), 0);
    assert_eq!(open(OTHERS, "ffff6666"), NOT_YOURS);
    // restic could not list it
    restic_answers(&host, "snapshots", "", 1);
    assert_eq!(open("lea", "bbbb2222"), NOT_YOURS);
}

#[test]
fn a_copy_that_cannot_open_is_let_go() {
    let (host, uid) = restore_host("open-failed");
    let listed = copy(
        "2026-12-07T18:00:00Z",
        "bbbb2222",
        HERE,
        "/var/home/lea",
        "account-lea",
    );
    restic_answers(&host, "snapshots", &format!("[{listed}]"), 0);
    host.program("systemd-run", "exit 1");
    assert_eq!(open("lea", "bbbb2222"), 1);
    let calls = host.calls();
    let stop = format!("systemctl stop sterenn-backup-open-{uid}.service");
    let started = calls
        .iter()
        .position(|call| call.starts_with("systemd-run "))
        .unwrap();
    assert!(calls[started..].contains(&stop));
    assert!(!host.path(DISK).join(".mounted").exists());
    // Its service ended: said at once, not after a minute
    host.program("systemd-run", "exit 0");
    host.program("systemctl", r#"[ "$1" != is-active ]"#);
    host.write("/shown", "");
    let asked = std::time::Instant::now();
    assert_eq!(open("lea", "bbbb2222"), 1);
    assert!(asked.elapsed() < Duration::from_secs(20));
    assert!(!host.path(DISK).join(".mounted").exists());
    std::fs::remove_file(host.path("/bin/systemd-escape")).unwrap();
    assert_eq!(open("lea", "bbbb2222"), 1);
    std::fs::remove_file(host.path(&format!("/dev/disk/by-uuid/{DRIVE}"))).unwrap();
    assert_eq!(open("lea", "bbbb2222"), NOT_PLUGGED);
    std::fs::remove_file(host.path(backup_files::CONFIG)).unwrap();
    assert_eq!(open("lea", "bbbb2222"), 1);
}

/// A second copy asked for while one is open, or still opening: the first
/// closes, which lets the drive go, and the second finds the drive there
#[test]
fn a_second_copy_takes_the_place_of_the_first() {
    let (host, uid) = restore_host("open-twice");
    let day = |id| {
        copy(
            "2026-12-07T18:00:00Z",
            id,
            HERE,
            "/var/home/lea",
            "account-lea",
        )
    };
    // The service of a copy, as systemd runs it: its folder there while it
    // is active, and what follows its end
    host.program(
        "systemctl",
        r#"case "$1" in
            is-active) [ -e "$ROOT/open" ] ;;
            list-units) [ ! -e "$ROOT/open" ] || echo sterenn-backup-open.service ;;
            stop) [ ! -e "$ROOT/open" ] || { rm "$ROOT/open" "$ROOT/run/sterenn-backup/disk/.mounted"; } ;;
        esac"#,
    );
    host.program(
        "systemd-run",
        r#"for a in "$@"; do last="$a"; done; rm -rf "$last/ids"; touch "$ROOT/open"
        [ ! -e "$ROOT/run/sterenn-backup/disk/.mounted" ] || mkdir -p "$last/ids/$(cat "$ROOT/shown")""#,
    );
    for id in ["bbbb2222", "aaaa1111"] {
        restic_answers(&host, "snapshots", &format!("[{}]", day(id)), 0);
        host.write("/shown", &format!("{id}/var/home/lea"));
        assert_eq!(open("lea", id), 0);
        let shown = format!("{OPEN}/{uid}/copy/ids/{id}/var/home/lea");
        assert!(host.exists(&shown));
        assert!(host.exists(&format!("{DISK}/.mounted")));
    }
}

/// The dates and a copy asked for while another program uses the drive come
/// after it
#[test]
fn the_drive_is_used_in_turn() {
    let (host, _) = restore_host("turns");
    restic_answers(&host, "snapshots", "[]", 0);
    let after_another = |what: &dyn Fn() -> u8| {
        let used = alone::hold(&host.path(TURN), Duration::from_secs(5)).expect("its turn");
        let wait = Duration::from_millis(100);
        let asked = std::time::Instant::now();
        let other = std::thread::spawn(move || {
            std::thread::sleep(wait);
            drop(used);
        });
        let code = what();
        assert!(asked.elapsed() >= wait);
        other.join().unwrap();
        code
    };
    assert_eq!(after_another(&|| dates("lea")), 0);
    assert_eq!(after_another(&|| open("lea", "bbbb2222")), NOT_YOURS);
    assert!(!host.exists(&format!("{DISK}/.mounted")));
}

/// A program still has a file of the copy open: its folder cannot be read
/// any more, by mountpoint neither. It is taken away all the same.
#[test]
fn a_copy_closes_with_a_file_of_it_open() {
    let (host, uid) = restore_host("close-busy");
    host.write(&format!("{OPEN}/{uid}/copy/.mounted"), "");
    host.program("mountpoint", "exit 1");
    assert_eq!(closed(uid), 0);
    assert!(!host.exists(&format!("{OPEN}/{uid}/copy/.mounted")));
}

/// The drive is let go by the last program that uses it
#[test]
fn a_copy_that_closes_leaves_the_drive_to_who_uses_it() {
    let (host, uid) = restore_host("turn");
    host.write(&format!("{DISK}/.mounted"), "");
    let used = alone::hold(&host.path(TURN), Duration::ZERO).expect("its turn");
    assert_eq!(closed(uid), 0);
    assert!(host.exists(&format!("{DISK}/.mounted")));
    drop(used);
    // (a program that another test starts holds the turn too until it runs)
    let let_go = (0..100).any(|_| {
        std::thread::sleep(Duration::from_millis(20));
        closed(uid) == 0 && !host.exists(&format!("{DISK}/.mounted"))
    });
    assert!(let_go);
}

#[test]
fn a_closed_copy_leaves_nothing_behind() {
    let (host, uid) = restore_host("close");
    assert_eq!(close(uid), 0);
    assert_eq!(
        host.calls(),
        [format!("systemctl stop sterenn-backup-open-{uid}.service")]
    );
    let own = host.path(OPEN).join(uid.to_string());
    host.write(&format!("{OPEN}/{uid}/copy/.mounted"), "");
    host.write(&format!("{OPEN}/{uid}/about"), "lea\n1\n");
    host.write(&format!("{DISK}/.mounted"), "");
    assert_eq!(closed(uid), 0);
    assert!(!own.join("about").exists() && !own.join("copy/.mounted").exists());
    assert!(!host.path(DISK).join(".mounted").exists());
}
