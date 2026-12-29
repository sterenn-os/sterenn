// The backup's drive: mounted without following links, refused when the
// system uses it, set up with or without a password, checked to hold this
// backup's copies, and started again when they are damaged.

use std::os::unix::fs::PermissionsExt;

use super::*;
use crate::host::Host;
use crate::tests::{DISK, ID, backup_host, restic_answers, set_up_backup};

/// The programs started, mountpoint's checks aside
fn changes(host: &Host) -> Vec<String> {
    host.calls()
        .into_iter()
        .filter(|call| !call.starts_with("mountpoint "))
        .collect()
}

fn mode(path: &Path) -> u32 {
    std::fs::metadata(path).unwrap().permissions().mode() & 0o777
}

/// The drive as the tests mount it: a folder of the host
fn drive(host: &Host) -> PathBuf {
    let drive = host.path("/drive");
    std::fs::create_dir_all(&drive).unwrap();
    drive
}

#[test]
fn the_drive_is_mounted_where_only_root_goes_without_its_links() {
    let host = backup_host("mount");
    let at = host.path(SETTING_UP);
    assert_eq!(mount(Path::new("/dev/sdb1"), &at), Some(at.clone()));
    assert_eq!(
        changes(&host),
        [format!(
            "mount -o nosuid,nodev,noexec,nosymfollow /dev/sdb1 {}",
            at.display()
        )]
    );
    assert_eq!(mode(&at), 0o700);
    assert_eq!(mode(at.parent().unwrap()), 0o755);
    assert!(mounted(&at));
    // Already there: used as it is
    assert_eq!(mount(Path::new("/dev/sdb1"), &at), Some(at.clone()));
    assert_eq!(changes(&host).len(), 1);
    unmount(&at);
    assert!(!mounted(&at));
    assert_eq!(changes(&host)[1], format!("umount --lazy {}", at.display()));
    // Not mounted: nothing to undo
    unmount(&at);
    assert_eq!(changes(&host).len(), 2);
    host.program("mount", "exit 32");
    assert_eq!(mount(Path::new("/dev/sdb1"), &at), None);
}

#[test]
fn free_room_and_the_drive_name_are_read() {
    let host = backup_host("free");
    assert_eq!(free(Path::new("/drive")), Some(500_000_000_000));
    host.write("/free", "garbage");
    assert_eq!(free(Path::new("/drive")), None);
    host.program("df", "exit 1");
    assert_eq!(free(Path::new("/drive")), None);
    let device = host.path(&format!("/dev/disk/by-uuid/{DISK}"));
    assert_eq!(name(&device), ("SanDisk Ultra".to_owned(), 64_000_000_000));
    host.program("blkid", "echo 'Family  photos'");
    assert_eq!(name(&device).0, "Family photos");
}

#[test]
fn a_drive_the_system_uses_is_refused() {
    let host = backup_host("system");
    // Not mounted, or only where Files and the backup mount drives
    assert!(!system_disk(DISK));
    host.program(
        "findmnt",
        "echo /run/media/marie/USB; echo /run/sterenn-backup/copy",
    );
    assert!(!system_disk(DISK));
    for target in ["/", "/var/home", "/run/medias"] {
        host.program(
            "findmnt",
            &format!("echo /run/media/marie/USB; echo {target}"),
        );
        assert!(system_disk(DISK), "{target}");
    }
    assert!(host.calls()[0].ends_with(&format!("--source UUID={DISK}")));
    std::fs::remove_file(host.path("/bin/findmnt")).unwrap();
    assert!(system_disk(DISK));
}

#[test]
fn set_up_makes_the_copies_folder_and_starts_the_first_copy() {
    let host = backup_host("set-up");
    host.write(PASSWORD, "old");
    assert_eq!(set_up(DISK, false, true, &["paul"]), 0);
    let config = crate::config().unwrap();
    assert_eq!(config.disk, DISK);
    assert_eq!(config.name, "SanDisk Ultra");
    assert_eq!(config.capacity, 64_000_000_000);
    assert_eq!(config.left_out, ["paul"]);
    assert!(config.family && !config.protected);
    assert_eq!(config.computer, "marie-pc_3f9a1c");
    assert_eq!(std::fs::read_to_string(host.path(REPOSITORY)).unwrap(), ID);
    assert!(!host.exists(PASSWORD));
    assert!(host.exists(&format!("/var/lib/sterenn/backup/disks/{DISK}")));
    assert_eq!(crate::state(), State::default());
    let calls = host.calls();
    let setting_up = host.path(SETTING_UP);
    assert!(
        setting_up
            .join(backup_files::FOLDER)
            .join("config")
            .is_file()
    );
    assert!(setting_up.join(READ_ME).is_file());
    assert!(!mounted(&setting_up));
    assert!(calls.iter().any(|call| call.contains(" init")));
    assert_eq!(
        calls.last().unwrap(),
        "systemctl start --no-block sterenn-backup.service"
    );
}

#[test]
fn set_up_with_a_password_keeps_it_for_root_alone() {
    let host = backup_host("set-up-password");
    host.set_input("correct horse\n");
    assert_eq!(set_up(DISK, true, false, &[]), 0);
    let password = host.path(PASSWORD);
    assert_eq!(std::fs::read_to_string(&password).unwrap(), "correct horse");
    assert_eq!(mode(&password), 0o600);
    assert!(!host.exists(NEW_PASSWORD));
    let init = host
        .calls()
        .into_iter()
        .find(|call| call.contains(" init"))
        .unwrap();
    assert!(init.contains(&format!(
        "--password-file {}",
        host.path(NEW_PASSWORD).display()
    )));
    // Set up again, nothing typed: the password already set stays
    host.set_input("");
    assert_eq!(set_up(DISK, true, false, &[]), 0);
    assert_eq!(std::fs::read_to_string(&password).unwrap(), "correct horse");
    // A computer keeps its name in the copies, whatever its name now
    host.write("/proc/sys/kernel/hostname", "renamed");
    assert_eq!(set_up(DISK, true, false, &[]), 0);
    assert_eq!(crate::config().unwrap().computer, "marie-pc_3f9a1c");
}

#[test]
fn set_up_refuses_what_it_cannot_do() {
    let host = backup_host("set-up-refused");
    assert_eq!(set_up("0000-0000", false, true, &[]), NOT_PLUGGED);
    host.program("findmnt", "echo /");
    assert_eq!(set_up(DISK, false, true, &[]), 2);
    host.program("findmnt", "exit 1");
    // A password asked for, none typed and none set
    assert_eq!(set_up(DISK, true, true, &[]), 2);
    // No room for the first copy: nothing set up
    host.write("/free", "8");
    assert_eq!(set_up(DISK, false, true, &[]), NO_ROOM);
    assert!(crate::config().is_none() && !host.exists(REPOSITORY));
    // The drive does not mount
    host.write("/free", "500000000000");
    host.program("mount", "exit 32");
    assert_eq!(set_up(DISK, false, true, &[]), 1);
    assert!(crate::config().is_none());
}

/// Another drive chosen while a copy goes to the first one: that copy
/// stops, so that its end is not taken for a copy on the new drive
#[test]
fn another_drive_chosen_during_a_copy() {
    const OTHER: &str = "5678-ef01";
    let host = backup_host("set-up-copying");
    let first = set_up_backup(&host, true);
    host.write(&format!("/dev/disk/by-uuid/{OTHER}"), "");
    let under_way = State {
        copying: true,
        ..State::default()
    };
    host.write(backup_files::COPYING, "");
    crate::save(&under_way);
    // It cannot be stopped: nothing changes
    host.program("systemctl", "exit 1");
    host.set_input("new one\n");
    assert_eq!(set_up(OTHER, true, true, &[]), 1);
    assert_eq!(crate::config(), Some(first));
    assert_eq!(crate::state(), under_way);
    let password = || std::fs::read_to_string(host.path(PASSWORD)).unwrap();
    assert_eq!(password(), "correct horse");
    assert!(!host.exists(NEW_PASSWORD));
    // As the copy's service ends once stopped (backup_copy::ended)
    host.program(
        "systemctl",
        r#"[ "$1" != stop ] || rm "$ROOT/run/sterenn-backup/copying""#,
    );
    host.set_input("new one\n");
    assert_eq!(set_up(OTHER, true, true, &[]), 0);
    assert_eq!(crate::config().unwrap().disk, OTHER);
    assert_eq!(crate::state(), State::default());
    assert_eq!(password(), "new one");
    let calls = host.calls();
    let service: Vec<&String> = calls
        .iter()
        .filter(|call| call.ends_with(" sterenn-backup.service"))
        .skip(1)
        .collect();
    assert_eq!(
        service,
        [
            "systemctl stop sterenn-backup.service",
            "systemctl start --no-block sterenn-backup.service"
        ]
    );
}

/// Cut between restic's first files and its "config": set up again, a new
/// folder takes the place of that one, which stays beside it
#[test]
fn a_set_up_cut_short_starts_again() {
    let host = backup_host("set-up-cut");
    let at = host.path(SETTING_UP);
    let folder = at.join(backup_files::FOLDER);
    std::fs::create_dir_all(folder.join("keys")).unwrap();
    std::fs::write(folder.join("keys/1a2b"), "key").unwrap();
    // (restic makes no copies in a folder that has a key)
    host.write(
        "/restic/init.sh",
        r#"[ ! -e "$repo/keys" ] || { rm "$repo/config"; exit 1; }"#,
    );
    host.set_env("PKEXEC_UID", "1000");
    assert_eq!(set_up(DISK, false, true, &[]), 0);
    assert!(folder.join("config").is_file() && !folder.join("keys").exists());
    let aside = at.join(format!("{} - set aside 2026-12-17", backup_files::FOLDER));
    assert!(aside.join("keys/1a2b").is_file());
    let given = format!("chown -R --no-dereference 1000 {}", aside.display());
    assert!(changes(&host).contains(&given));
}

#[test]
fn copies_made_with_another_password_are_left_as_they_are() {
    let host = backup_host("other-password");
    host.write(PASSWORD, "old");
    let folder = host.path(SETTING_UP).join(backup_files::FOLDER);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("config"), "{}").unwrap();
    restic_answers(&host, "cat", "", 12);
    host.set_input("new one\n");
    assert_eq!(set_up(DISK, true, true, &[]), OTHER_PASSWORD);
    assert_eq!(std::fs::read_to_string(host.path(PASSWORD)).unwrap(), "old");
    assert!(!host.exists(NEW_PASSWORD) && crate::config().is_none());
    // The right password: the copies there are kept, none made
    restic_answers(&host, "cat", &format!(r#"{{"id":"{ID}"}}"#), 0);
    assert_eq!(set_up(DISK, true, true, &[]), 0);
    assert_eq!(
        std::fs::read_to_string(host.path(PASSWORD)).unwrap(),
        "new one"
    );
    assert!(!host.calls().iter().any(|call| call.contains(" init")));
    // restic broke: not another password, a failure
    restic_answers(&host, "cat", "", 1);
    assert_eq!(set_up(DISK, true, true, &[]), 1);
}

#[test]
fn the_room_for_the_first_copy_counts_whom_it_takes() {
    let host = backup_host("room");
    host.write("/var/home/Family/photo.jpg", "1234567");
    let at = drive(&host);
    let config = |left_out: &[&str], family| Config {
        disk: DISK.to_owned(),
        name: String::new(),
        capacity: 0,
        left_out: left_out.iter().map(|user| (*user).to_owned()).collect(),
        family,
        protected: false,
        computer: String::new(),
    };
    // 3 homes of 5 bytes and the Family folder's 7: 22 bytes
    host.write("/free", "21");
    assert_eq!(make_folder(&at, &config(&[], true), None), Err(NO_ROOM));
    assert_eq!(
        make_folder(&at, &config(&["lea"], true), None),
        Ok(ID.to_owned())
    );
    std::fs::remove_dir_all(at.join(backup_files::FOLDER)).unwrap();
    assert_eq!(
        make_folder(&at, &config(&[], false), None),
        Ok(ID.to_owned())
    );
    std::fs::remove_dir_all(at.join(backup_files::FOLDER)).unwrap();
    host.write("/free", "22");
    assert_eq!(
        make_folder(&at, &config(&[], true), None),
        Ok(ID.to_owned())
    );
    // init failing: nothing made
    std::fs::remove_dir_all(at.join(backup_files::FOLDER)).unwrap();
    restic_answers(&host, "init", "", 1);
    assert_eq!(make_folder(&at, &config(&[], true), None), Err(1));
}

#[test]
fn the_copies_id_is_read_only_from_a_real_folder_of_copies() {
    let host = backup_host("repository");
    let at = drive(&host);
    let folder = at.join(backup_files::FOLDER);
    // No folder, a file in its place, a link in its place, no config
    assert_eq!(repository(&at, None), Err(Problem::Other));
    std::fs::write(&folder, "").unwrap();
    assert_eq!(repository(&at, None), Err(Problem::Other));
    std::fs::remove_file(&folder).unwrap();
    let elsewhere = host.path("/elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    std::fs::write(elsewhere.join("config"), "{}").unwrap();
    std::os::unix::fs::symlink(&elsewhere, &folder).unwrap();
    assert_eq!(repository(&at, None), Err(Problem::Other));
    std::fs::remove_file(&folder).unwrap();
    std::fs::create_dir(&folder).unwrap();
    assert_eq!(repository(&at, None), Err(Problem::Other));
    std::fs::create_dir(folder.join("config")).unwrap();
    assert_eq!(repository(&at, None), Err(Problem::Other));
    std::fs::remove_dir(folder.join("config")).unwrap();
    std::fs::write(folder.join("config"), "{}").unwrap();
    assert_eq!(repository(&at, None), Ok(ID.to_owned()));
    // What restic says
    for (output, code, error, read) in [
        ("", 12, "", Err(Problem::Other)),
        (
            "",
            1,
            "Fatal: wrong password or no key found",
            Err(Problem::Other),
        ),
        (
            "",
            1,
            "Fatal: unable to open config file",
            Err(Problem::Failed),
        ),
        ("not json", 0, "", Err(Problem::Failed)),
        (r#"{"id":"5b1e0c5f"}"#, 0, "", Err(Problem::Failed)),
        (
            &format!(r#"{{"id":"{}"}}"#, "z".repeat(64)),
            0,
            "",
            Err(Problem::Failed),
        ),
    ] {
        restic_answers(&host, "cat", output, code);
        host.write("/restic/cat.err", error);
        assert_eq!(repository(&at, None), read, "{output} {code} {error}");
    }
    std::fs::remove_file(host.path("/bin/restic")).unwrap();
    assert_eq!(repository(&at, None), Err(Problem::Failed));
}

#[test]
fn only_this_backups_copies_are_ours() {
    let host = backup_host("ours");
    let config = set_up_backup(&host, true);
    let at = host.path("/drive");
    assert_eq!(ours(&at, &config), Ok(()));
    let cat = host.calls().pop().unwrap();
    assert!(cat.contains(&format!(
        "--password-file {}",
        host.path(PASSWORD).display()
    )));
    host.write(REPOSITORY, &"0".repeat(64));
    assert_eq!(ours(&at, &config), Err(Problem::Other));
    // A backup set up before the id was kept: written down now
    std::fs::remove_file(host.path(REPOSITORY)).unwrap();
    assert_eq!(ours(&at, &config), Ok(()));
    assert_eq!(std::fs::read_to_string(host.path(REPOSITORY)).unwrap(), ID);
    // The id cannot be read, or written down
    std::fs::remove_file(host.path(REPOSITORY)).unwrap();
    std::fs::create_dir(host.path(REPOSITORY)).unwrap();
    assert_eq!(ours(&at, &config), Err(Problem::Failed));
    std::fs::remove_dir(host.path(REPOSITORY)).unwrap();
    std::fs::create_dir(host.path(&format!("{REPOSITORY}.new"))).unwrap();
    assert_eq!(ours(&at, &config), Err(Problem::Failed));
}

#[test]
fn the_note_is_never_written_over_what_is_there() {
    let host = backup_host("read-me");
    let at = drive(&host);
    read_me(&at);
    let note = std::fs::read_to_string(at.join(READ_ME)).unwrap();
    assert_eq!(note, READ_ME_TEXT);
    assert_eq!(mode(&at.join(READ_ME)), 0o644);
    std::fs::write(at.join(READ_ME), "mine").unwrap();
    read_me(&at);
    assert_eq!(std::fs::read_to_string(at.join(READ_ME)).unwrap(), "mine");
    // A link where the note goes, even to nothing: not followed
    std::fs::remove_file(at.join(READ_ME)).unwrap();
    let target = host.path("/etc/shadow-like");
    std::os::unix::fs::symlink(&target, at.join(READ_ME)).unwrap();
    read_me(&at);
    assert!(!target.exists());
}

#[test]
fn a_new_backup_sets_the_damaged_copies_aside() {
    let host = backup_host("renew");
    assert_eq!(renew(1000), 1);
    set_up_backup(&host, false);
    let at = host.path(SETTING_UP);
    let folder = at.join(backup_files::FOLDER);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("config"), "{}").unwrap();
    let state = State {
        last: Some(1),
        tried: Some(2),
        checked: Some(3),
        damaged: Some(4),
        check_part: 5,
        problem: Some(Problem::Other),
        size: 6,
        ..State::default()
    };
    crate::save(&state);
    assert_eq!(renew(1000), 0);
    let aside = at.join(format!("{} - set aside 2026-12-17", backup_files::FOLDER));
    assert!(aside.join("config").is_file());
    assert!(folder.join("config").is_file());
    let calls = changes(&host);
    assert!(calls.contains(&"systemctl stop sterenn-backup-open-*.service".to_owned()));
    assert!(calls.contains(&format!(
        "chown -R --no-dereference 1000 {}",
        aside.display()
    )));
    assert_eq!(
        calls.last().unwrap(),
        "systemctl start --no-block sterenn-backup.service"
    );
    assert_eq!(
        crate::state(),
        State {
            size: 6,
            ..State::default()
        }
    );
    assert!(!mounted(&at));
    // Again the same day: a second name. No folder at all: one made
    assert_eq!(renew(1000), 0);
    assert!(
        at.join(format!(
            "{} - set aside 2026-12-17 (2)",
            backup_files::FOLDER
        ))
        .is_dir()
    );
    std::fs::remove_dir_all(&folder).unwrap();
    assert_eq!(renew(1000), 0);
    assert!(folder.join("config").is_file());
    // A link in its place is set aside as it is
    std::fs::remove_dir_all(&folder).unwrap();
    std::os::unix::fs::symlink("/", &folder).unwrap();
    assert_eq!(renew(1000), 0);
    let third = at.join(format!(
        "{} - set aside 2026-12-17 (3)",
        backup_files::FOLDER
    ));
    assert!(third.symlink_metadata().unwrap().file_type().is_symlink());
}

/// Nothing of the copies there moves until the new folder is ready and its
/// id kept: the next copies go on with them
#[test]
fn a_new_backup_that_fails_leaves_the_copies_there() {
    let host = backup_host("renew-fails");
    set_up_backup(&host, false);
    let at = host.path(SETTING_UP);
    let folder = at.join(backup_files::FOLDER);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("config"), "the old one").unwrap();
    let on_the_drive = || std::fs::read_dir(&at).unwrap().count();
    let old = || std::fs::read_to_string(folder.join("config")).unwrap() == "the old one";
    // (a full drive: restic wrote a part)
    host.write("/restic/init.sh", r#"rm "$repo/config"; exit 1"#);
    assert_eq!(renew(1000), 1);
    assert!(old() && on_the_drive() == 1);
    std::fs::remove_file(host.path("/restic/init.sh")).unwrap();
    std::fs::write(at.join(NEW), "a file of someone").unwrap();
    // The id cannot be written
    let id = host.path(REPOSITORY);
    std::fs::remove_file(&id).unwrap();
    std::fs::create_dir_all(id.join("in the way")).unwrap();
    assert_eq!(renew(1000), 1);
    assert!(old() && on_the_drive() == 1);
    std::fs::remove_dir_all(&id).unwrap();
    assert!(!at.join(NEW).exists());
    // The computer went off while the new one was made, a link has the name
    // for the old one
    std::fs::create_dir_all(at.join(NEW).join("keys")).unwrap();
    let aside = format!("{} - set aside 2026-12-17", backup_files::FOLDER);
    std::os::unix::fs::symlink("nothing", at.join(aside)).unwrap();
    assert_eq!(renew(1000), 0);
    assert!(!old() && !at.join(NEW).exists());
    assert_eq!(std::fs::read_to_string(id).unwrap().trim(), ID);
}

#[test]
fn a_new_backup_waits_for_the_drive_and_the_copy() {
    let host = backup_host("renew-refused");
    set_up_backup(&host, false);
    host.write(backup_files::COPYING, "");
    crate::save(&State {
        copying: true,
        ..State::default()
    });
    assert_eq!(renew(1000), 1);
    std::fs::remove_file(host.path(&format!("/dev/disk/by-uuid/{DISK}"))).unwrap();
    assert_eq!(renew(1000), NOT_PLUGGED);
    host.write(&format!("/dev/disk/by-uuid/{DISK}"), "");
    std::fs::remove_file(host.path(backup_files::COPYING)).unwrap();
    host.program("mount", "exit 32");
    assert_eq!(renew(1000), 1);
    // No room for a new one: the copies are back in their place, still
    // root's, without what restic could write
    host.program("mount", r#"touch "$4/.mounted""#);
    let at = host.path(SETTING_UP);
    let folder = at.join(backup_files::FOLDER);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("config"), "old").unwrap();
    restic_answers(&host, "init", "", 1);
    host.write("/restic/init.sh", r#"mkdir -p "$repo/keys""#);
    assert_eq!(renew(1000), 1);
    let there = |folder: &Path| -> Vec<String> {
        let entries = std::fs::read_dir(folder).unwrap().flatten();
        let mut names: Vec<String> = entries
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    };
    assert_eq!(there(&folder), ["config"]);
    assert_eq!(
        std::fs::read_to_string(folder.join("config")).unwrap(),
        "old"
    );
    assert_eq!(there(&at), [backup_files::FOLDER]);
    assert!(!host.calls().iter().any(|call| call.starts_with("chown ")));
}

/// Without a password, set up where none was kept before
#[test]
fn set_up_without_a_password_where_none_was() {
    let host = backup_host("set-up-no-password");
    assert!(!host.exists(PASSWORD));
    assert_eq!(set_up(DISK, false, true, &[]), 0);
    assert!(!host.exists(PASSWORD));
}
