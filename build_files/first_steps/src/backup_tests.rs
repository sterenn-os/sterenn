// The family backup's own decisions: what its arguments may ask, who may
// open whose copies, and how its files are written.

use std::os::unix::fs::PermissionsExt;

use super::*;
use crate::host::Host;

/// The drive of the tests, and the id of the copies on it
pub(crate) const DISK: &str = "1234-abcd";
pub(crate) const ID: &str = "5b1e0c5f2a7d4e9b8c3a6f1d0e2b4c7a9f8e6d5c4b3a2f1e0d9c8b7a6f5e4d3c";

/// restic, answering from files of the host: <command>.out on its output,
/// .err on its errors, .code as its exit code, after running .sh. init
/// makes the folder of copies, as restic would
const RESTIC: &str = r#"repo=""; sub=""; prev=""
for a in "$@"; do
  [ "$prev" = "--repo" ] && repo="$a"
  case "$a" in init|cat|snapshots|backup|forget|prune|check|unlock|mount) [ -z "$sub" ] && sub="$a";; esac
  prev="$a"
done
d="$ROOT/restic"
if [ "$sub" = init ] && [ ! -e "$d/init.code" ]; then mkdir -p "$repo" && echo '{}' > "$repo/config"; fi
[ -e "$d/$sub.sh" ] && . "$d/$sub.sh"
[ -e "$d/$sub.out" ] && cat "$d/$sub.out"
[ -e "$d/$sub.err" ] && cat "$d/$sub.err" >&2
exit "$(cat "$d/$sub.code" 2>/dev/null || echo 0)""#;

/// A computer for the family backup: Marie (an administrator), Paul and
/// Léa (a child), each with a home. The drive plugged in, empty, with
/// 500 GB free. restic answering that its copies' id is ID
pub(crate) fn backup_host(name: &str) -> Host {
    let host = Host::new(name);
    let passwd = [
        "root:x:0:0::/root:/bin/bash",
        "marie:x:1000:1000::/var/home/marie:/bin/bash",
        "paul:x:1001:1001::/var/home/paul:/bin/bash",
        "lea:x:1002:1002::/var/home/lea:/bin/bash",
    ];
    host.write("/etc/passwd", &passwd.join("\n"));
    host.write(
        "/etc/group",
        "wheel:x:10:marie\nsterenn-children:x:1500:lea\n",
    );
    for user in ["marie", "paul", "lea"] {
        host.write(&format!("/var/home/{user}/Documents/note.txt"), "hello");
    }
    host.write(&format!("/dev/disk/by-uuid/{DISK}"), "");
    host.write("/etc/machine-id", "3f9a1c0d9e8f7a6b5c4d3e2f1a0b9c8d\n");
    host.write("/proc/sys/kernel/hostname", "marie-pc\n");
    host.program(
        "getent",
        r#"case "$1" in passwd) cat "$ROOT/etc/passwd";; group) grep "^$2:" "$ROOT/etc/group";; esac"#,
    );
    host.program("mountpoint", r#"test -e "$2/.mounted" || exit 32"#);
    host.program("mount", r#"touch "$4/.mounted""#);
    host.program("umount", r#"rm -f "$2/.mounted""#);
    host.program(
        "df",
        r#"printf 'Avail\n%s\n' "$(cat "$ROOT/free" 2>/dev/null || echo 500000000000)""#,
    );
    host.program("findmnt", "exit 1");
    host.program(
        "lsblk",
        r#"case "$5" in SIZE) echo 64000000000;; PKNAME) echo sdb;; *) echo "SanDisk  Ultra";; esac"#,
    );
    host.program("blkid", "exit 2");
    host.program("systemctl", "exit 0");
    host.program("date", "echo 2026-12-17");
    host.program("chown", "exit 0");
    host.program("restic", RESTIC);
    restic_answers(&host, "cat", &format!(r#"{{"id":"{ID}"}}"#), 0);
    host
}

/// What restic answers to one of its commands
pub(crate) fn restic_answers(host: &Host, command: &str, output: &str, code: i32) {
    host.write(&format!("/restic/{command}.out"), output);
    host.write(&format!("/restic/{command}.code"), &code.to_string());
}

/// The backup set up on the drive, as set-up leaves it
pub(crate) fn set_up_backup(host: &Host, protected: bool) -> Config {
    let config = Config {
        disk: DISK.to_owned(),
        name: "SanDisk Ultra".to_owned(),
        capacity: 64_000_000_000,
        left_out: vec!["paul".to_owned()],
        family: true,
        protected,
        computer: "marie-pc_3f9a1c".to_owned(),
    };
    host.write(backup_files::CONFIG, &config.to_json().to_string());
    host.write(backup_files::REPOSITORY, ID);
    if protected {
        host.write(PASSWORD, "correct horse");
    }
    let drive = host.path("/drive");
    std::fs::create_dir_all(drive.join(backup_files::FOLDER)).unwrap();
    std::fs::write(drive.join(backup_files::FOLDER).join("config"), "{}").unwrap();
    config
}

#[test]
fn this_computer_has_a_name_for_its_copies() {
    let host = backup_host("computer");
    assert_eq!(computer(), "marie-pc_3f9a1c");
    host.write("/proc/sys/kernel/hostname", "--marie's PC!\n");
    assert_eq!(computer(), "mariesPC_3f9a1c");
    host.write("/proc/sys/kernel/hostname", "");
    host.write("/etc/machine-id", "");
    assert_eq!(computer(), "computer_");
    assert!(backup_files::valid_host(&computer()));
}

#[test]
fn snapshot_ids_are_checked() {
    assert!(valid_id("4f2a91c0") && valid_id(&"a".repeat(64)));
    assert!(!valid_id("4f2a91") && !valid_id("--help00") && !valid_id("../../x0"));
}

/// The caller may open Léa's copies and the Family folder's, no one else's
fn lea(who: &str) -> bool {
    who == "lea" || who == FAMILY
}

#[test]
fn each_request_takes_its_own_arguments() {
    let plain = [
        ("run", Ask::Run),
        ("due", Ask::Due),
        ("ended", Ask::Ended),
        ("sizes", Ask::Sizes),
        ("password", Ask::Password),
        ("now", Ask::Now),
        ("stop", Ask::Stop),
        ("renew", Ask::Renew),
        ("close", Ask::Close),
    ];
    for (word, asked) in plain {
        assert_eq!(ask(&[word], lea), asked, "{word}");
        assert_eq!(ask(&[word, "more"], lea), Ask::Usage, "{word} more");
    }
    assert_eq!(ask(&["closed", "1002"], lea), Ask::Closed("1002"));
    assert_eq!(ask(&[], lea), Ask::Usage);
    assert_eq!(ask(&["format"], lea), Ask::Usage);
}

#[test]
fn set_up_and_who_take_only_their_words() {
    assert_eq!(
        ask(&["set-up", "1234-ABCD", "password", "family"], lea),
        Ask::SetUp {
            disk: "1234-ABCD",
            protected: true,
            family: true,
            left_out: &[],
        }
    );
    assert_eq!(
        ask(
            &["set-up", "1234-abcd", "no-password", "no-family", "paul"],
            lea
        ),
        Ask::SetUp {
            disk: "1234-abcd",
            protected: false,
            family: false,
            left_out: &["paul"],
        }
    );
    for refused in [
        &["set-up", "../sda1", "password", "family"][..],
        &["set-up", "1234-abcd", "yes", "family"],
        &["set-up", "1234-abcd", "password", "everyone"],
        &["set-up", "1234-abcd", "password", "family", "--all"],
        &["set-up", "1234-abcd", "password"],
    ] {
        assert_eq!(ask(refused, lea), Ask::Usage, "{refused:?}");
    }
    assert_eq!(
        ask(&["who", "family"], lea),
        Ask::Who {
            family: true,
            left_out: &[],
        }
    );
    assert_eq!(
        ask(&["who", "no-family", "lea"], lea),
        Ask::Who {
            family: false,
            left_out: &["lea"],
        }
    );
    assert_eq!(ask(&["who", "everyone"], lea), Ask::Usage);
    assert_eq!(ask(&["who", "family", "../root"], lea), Ask::Usage);
}

#[test]
fn copies_open_only_for_whom_the_caller_may() {
    assert_eq!(ask(&["dates", "lea"], lea), Ask::Dates("lea"));
    assert_eq!(ask(&["dates", FAMILY], lea), Ask::Dates(FAMILY));
    assert_eq!(ask(&["dates", "paul"], lea), Ask::NotYours);
    assert_eq!(
        ask(&["open", "lea", "4f2a91c0"], lea),
        Ask::Open("lea", "4f2a91c0")
    );
    assert_eq!(ask(&["open", "paul", "4f2a91c0"], lea), Ask::NotYours);
    assert_eq!(ask(&["open", "lea", "../../x0"], lea), Ask::NotYours);
    assert_eq!(ask(&["dates"], lea), Ask::NotYours);
}

#[test]
fn whose_copies_each_one_may_open() {
    let groups = Groups {
        admins: vec!["marie".to_owned()],
        children: vec!["lea".to_owned()],
    };
    let accounts: Vec<String> = ["marie", "paul", "lea"].map(str::to_owned).to_vec();
    let may = |user: &str, uid: u32, who: &str| may_open(user, uid, who, &groups, &accounts);
    // Root and an administrator: every account's, the family's, the others'
    for (user, uid) in [("root", 0), ("marie", 1000)] {
        for who in ["marie", "paul", "lea", FAMILY, OTHERS] {
            assert!(may(user, uid, who), "{user} {who}");
        }
        assert!(!may(user, uid, "nobody-here"), "{user}");
    }
    // Another adult: their own and the family's
    assert!(may("paul", 1001, "paul") && may("paul", 1001, FAMILY));
    for who in ["marie", "lea", OTHERS] {
        assert!(!may("paul", 1001, who), "paul {who}");
    }
    // A child: none, not even their own
    for who in ["lea", FAMILY, "paul", OTHERS] {
        assert!(!may("lea", 1002, who), "lea {who}");
    }
}

#[test]
fn group_lines_and_user_names_are_read() {
    assert_eq!(group_members("wheel:x:10:marie,paul\n"), ["marie", "paul"]);
    assert!(group_members("sterenn-children:x:1500:\n").is_empty());
    assert!(group_members("").is_empty());
    let people = [
        ("marie".to_owned(), 1000, PathBuf::from("/var/home/marie")),
        ("lea".to_owned(), 1002, PathBuf::from("/var/home/lea")),
    ];
    assert_eq!(name_of(1002, &people), "lea");
    assert_eq!(name_of(4242, &people), "root");
}

/// An empty folder of its own under the temporary folder
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("sterenn-backup-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn files_are_written_whole_with_their_mode() {
    let top = scratch("write");
    let dir = top.join("backup");
    std::fs::create_dir(&dir).unwrap();
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
    let path = dir.join("password");
    let path = path.as_path();
    // (a link left where the new file goes is not followed)
    let elsewhere = top.join("elsewhere");
    std::fs::write(&elsewhere, "keep").unwrap();
    let new = dir.join("password.new");
    std::os::unix::fs::symlink(&elsewhere, &new).unwrap();
    assert!(write_in(&dir, path, b"secret", 0o600));
    assert_eq!(std::fs::read_to_string(path).unwrap(), "secret");
    let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(path), 0o600);
    assert_eq!(mode(&dir), 0o755);
    assert_eq!(std::fs::read_to_string(&elsewhere).unwrap(), "keep");
    assert!(!new.exists());
    // Written again: the new contents, whole
    assert!(write_in(&dir, path, b"other", 0o644));
    assert_eq!(std::fs::read_to_string(path).unwrap(), "other");
    // A folder that cannot be made: nothing written
    let blocked = top.join("file");
    std::fs::write(&blocked, "").unwrap();
    let inside = blocked.join("config.json");
    assert!(!write_in(&blocked, &inside, b"{}", 0o644));
    std::fs::remove_dir_all(&top).unwrap();
}

#[test]
fn the_accounts_their_groups_and_the_caller_are_read() {
    let host = backup_host("people");
    let people = people();
    let names: Vec<&str> = people.iter().map(|(user, ..)| user.as_str()).collect();
    assert_eq!(names, ["marie", "paul", "lea"]);
    assert_eq!(people[2].1, 1002);
    assert_eq!(people[2].2, host.path("/var/home/lea"));
    assert_eq!(members("wheel"), ["marie"]);
    assert!(members("nobody").is_empty());
    assert_eq!(caller(), ("root".to_owned(), 0));
    host.set_env("PKEXEC_UID", "1002");
    assert_eq!(caller(), ("lea".to_owned(), 1002));
}

#[test]
fn a_child_and_another_adult_are_refused_others_copies() {
    let host = backup_host("allowed");
    assert!(allowed("lea") && allowed(OTHERS) && !allowed("nobody-here"));
    host.set_env("PKEXEC_UID", "1001");
    assert!(allowed("paul") && allowed(FAMILY));
    assert!(!allowed("lea") && !allowed(OTHERS));
    host.set_env("PKEXEC_UID", "1002");
    assert!(!allowed("lea") && !allowed(FAMILY));
    host.set_env("PKEXEC_UID", "1000");
    assert!(allowed("lea") && allowed(OTHERS));
}

#[test]
fn sizes_name_each_account_and_the_family_folder() {
    let host = backup_host("sizes");
    assert_eq!(size_lines(), "marie 5\npaul 5\nlea 5\n");
    host.write("/var/home/Family/photo.jpg", "1234567");
    assert_eq!(size_lines(), "marie 5\npaul 5\nlea 5\nfamily-folder 7\n");
    let mut out = Vec::new();
    assert_eq!(sizes(&mut out), 0);
    assert_eq!(String::from_utf8(out).unwrap(), size_lines());
}

#[test]
fn who_is_in_the_copy_changes_only_once_set_up() {
    let host = backup_host("who");
    assert_eq!(who(true, &[]), 1);
    set_up_backup(&host, false);
    assert_eq!(who(false, &["lea"]), 0);
    let config = config().unwrap();
    assert!(!config.family);
    assert_eq!(config.left_out, ["lea"]);
    assert_eq!(config.disk, DISK);
    // What a newer version added stays, once back on this one
    let text = std::fs::read_to_string(host.path(backup_files::CONFIG)).unwrap();
    host.write(
        backup_files::CONFIG,
        &text.replacen('{', r#"{"v":2,"hours":[9],"#, 1),
    );
    assert_eq!(who(true, &[]), 0);
    let text = std::fs::read_to_string(host.path(backup_files::CONFIG)).unwrap();
    assert!(text.contains(r#""hours":[9]"#) && text.contains(r#""family":true"#));
}

#[test]
fn the_chosen_drive_is_the_only_one_marked() {
    let host = backup_host("mark");
    host.write("/var/lib/sterenn/backup/disks/0000-1111", "");
    assert!(mark_disk(DISK));
    let marked: Vec<String> = std::fs::read_dir(host.path(DISKS))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(marked, [DISK]);
}

#[test]
fn the_password_comes_from_the_standard_input() {
    let host = backup_host("password");
    assert_eq!(read_password(), None);
    host.set_input("\n");
    assert_eq!(read_password(), None);
    host.set_input("correct horse\n");
    assert_eq!(read_password().as_deref(), Some("correct horse"));
}

#[test]
fn restic_reads_the_drive_with_the_password_or_none() {
    let host = backup_host("restic");
    let config = set_up_backup(&host, true);
    let disk = Path::new("/run/sterenn-backup/copy");
    let args = |command: &Command| -> Vec<String> {
        command
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect()
    };
    let pair = |args: &[String], key: &str, value: &str| {
        args.windows(2)
            .any(|pair| pair[0] == key && pair[1] == value)
    };
    let with = args(&restic(disk, &config));
    let password = host.path(PASSWORD);
    assert!(pair(&with, "--password-file", &password.to_string_lossy()));
    assert!(pair(
        &with,
        "--repo",
        "/run/sterenn-backup/copy/Sterenn backup"
    ));
    let without = args(&restic(
        disk,
        &Config {
            protected: false,
            ..config
        },
    ));
    assert!(without.iter().any(|arg| arg == "--insecure-no-password"));
    assert!(!without.iter().any(|arg| arg == "--password-file"));
}

#[test]
fn stop_tells_the_copy_and_stops_its_service() {
    let host = backup_host("stop");
    assert_eq!(stop(), 0);
    assert!(host.exists(backup_copy::STOPPING));
    assert_eq!(host.calls(), ["systemctl stop sterenn-backup.service"]);
    host.program("systemctl", "exit 5");
    assert_eq!(systemctl(&["start", "x"]), 1);
}

/// Each request reaches its part, and says how it went
#[test]
fn requests_exit_with_what_they_did() {
    let host = backup_host("commands");
    assert_eq!(command(&["help"]), 2);
    assert_eq!(command(&[]), 2);
    assert_eq!(command(&["sizes"]), 0);
    // Not set up: no copy is due, nothing ended
    assert_eq!(command(&["due"]), 1);
    assert_eq!(command(&["closed", "x"]), 2);
    assert_eq!(command(&["password"]), 1);
    host.write(PASSWORD, "secret");
    assert_eq!(command(&["password"]), 0);
    let mut out = Vec::new();
    assert_eq!(password(&mut out), 0);
    assert_eq!(out, b"secret\n");
    host.set_env("PKEXEC_UID", "1002");
    assert_eq!(command(&["dates", "paul"]), NOT_YOURS);
    assert_eq!(command(&["open", "paul", ID]), NOT_YOURS);
    assert_eq!(command(&["now"]), 0);
    assert_eq!(command(&["stop"]), 0);
    assert_eq!(
        host.calls().last().unwrap(),
        "systemctl stop sterenn-backup.service"
    );
}

/// Back up now ends once the copy says that it is under way, and does not
/// wait for ever for one that never does
#[test]
fn a_copy_asked_for_is_under_way_once_it_answers() {
    let host = backup_host("start-copy");
    let state = State {
        copying: true,
        ..State::default()
    };
    host.write("/under-way", &state.to_json());
    host.program(
        "systemctl",
        &format!(
            r#"(sleep 0.3; mkdir -p "$ROOT/run/sterenn-backup" "$ROOT/var/lib/sterenn/backup"
            : > "$ROOT{}"; cp "$ROOT/under-way" "$ROOT{}") > /dev/null 2>&1 &"#,
            backup_files::COPYING,
            backup_files::STATE
        ),
    );
    assert_eq!(start_copy(), 0);
    assert!(crate::state().copying);
    let _ = std::fs::remove_file(host.path(backup_files::COPYING));
    host.program("systemctl", "");
    assert_eq!(start_copy(), 0);
    host.program("systemctl", "exit 1");
    let asked = Instant::now();
    assert_eq!(start_copy(), 1);
    assert!(asked.elapsed() < UNDER_WAY_WITHIN);
}
