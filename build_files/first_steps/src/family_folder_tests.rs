// The Family folder: its group and its rights (as root), its place in each
// session's sidebar, and each session's files in it.

use super::*;

#[test]
fn people_are_the_accounts_to_log_in_with() {
    let passwd = "root:x:0:0:root:/root:/bin/bash\n\
                  lea:x:1001:1001:Léa:/var/home/lea:/bin/bash\n\
                  tom:x:1000:1000:Tom:/home/tom:/usr/bin/zsh\n\
                  gone:x:1002:1002::/var/home/gone:/usr/sbin/nologin\n\
                  nobody:x:65534:65534:Kernel Overflow User:/:/usr/sbin/nologin\n\
                  service:x:1003:1003::/var/lib/service:/bin/bash\n";
    assert_eq!(people(passwd), ["lea", "tom"]);
}

#[test]
fn group_members() {
    let text = "wheel:x:10:tom\nsterenn-family:x:975:lea,tom\nfamily:x:1005:\n";
    let (gid, members) = group(text).unwrap();
    assert_eq!(gid, 975);
    assert_eq!(members.into_iter().collect::<Vec<_>>(), ["lea", "tom"]);
    assert!(group("sterenn-family:x:975:\n").unwrap().1.is_empty());
    assert!(group("wheel:x:10:tom\n").is_none());
}

#[test]
fn names_in_the_website_languages() {
    assert_eq!(folder_name("fr_CH.UTF-8"), "Famille");
    assert_eq!(folder_name("de_AT.UTF-8"), "Familie");
    assert_eq!(folder_name("es_MX.UTF-8"), "Familia");
    assert_eq!(folder_name("it_IT.UTF-8"), "Famiglia");
    assert_eq!(folder_name("nl_BE.UTF-8"), "Familie");
    assert_eq!(folder_name("pl_PL.UTF-8"), "Rodzina");
    assert_eq!(folder_name("pt_BR.UTF-8"), "Família");
    assert_eq!(folder_name("C.UTF-8"), "Family");
    assert_eq!(folder_name(""), "Family");
}

#[test]
fn favorite_after_the_home() {
    let named =
        "    Named(\n        path: \"/var/home/Family\",\n        name: \"Famille\",\n    ),\n";
    // COSMIC Files' own list
    assert_eq!(
        with_favorite(None, "Famille").unwrap(),
        format!(
            "[\n    Home,\n{named}    Documents,\n    Downloads,\n    Music,\n    Pictures,\n    Videos,\n]\n"
        )
    );
    // The user's, as written, with its own places
    let text = "[\n    Home,\n    Path(\"/var/home/tom/Projets, 2026\"),\n    Named(\n        path: \"/mnt/photos\",\n        name: \"Photos (NAS)\",\n    ),\n]";
    assert_eq!(
        with_favorite(Some(text), "Famille").unwrap(),
        format!(
            "[\n    Home,\n{named}    Path(\"/var/home/tom/Projets, 2026\"),\n    Named(\n        path: \"/mnt/photos\",\n        name: \"Photos (NAS)\",\n    ),\n]\n"
        )
    );
    // No home in the list: first
    assert!(
        with_favorite(Some("[Documents]"), "Family")
            .unwrap()
            .starts_with("[\n    Named(")
    );
    // Once, and never in a file not understood
    let added = with_favorite(None, "Famille").unwrap();
    assert_eq!(with_favorite(Some(&added), "Famille"), None);
    assert_eq!(with_favorite(Some("[Home, Path(\"/x\""), "Famille"), None);
    assert_eq!(with_favorite(Some("Home"), "Famille"), None);
    assert_eq!(with_favorite(Some("[Home, Path(\"/x\"]"), "Famille"), None);
    assert_eq!(with_favorite(Some("[Home, \"/x]"), "Famille"), None);
    // (a bracket in a path is no bracket of the list)
    let text = "[\n    Home,\n    Path(\"/mnt/a (b\"),\n]";
    assert!(
        with_favorite(Some(text), "Family")
            .unwrap()
            .contains("Path(\"/mnt/a (b\")")
    );
}

#[test]
fn bookmark_once() {
    assert_eq!(
        with_bookmark("", "Famille").unwrap(),
        "file:///var/home/Family Famille\n"
    );
    let text = with_bookmark("file:///var/home/tom/Projets Projets", "Famille").unwrap();
    assert_eq!(
        text,
        "file:///var/home/tom/Projets Projets\nfile:///var/home/Family Famille\n"
    );
    assert_eq!(with_bookmark(&text, "Family"), None);
}

#[test]
fn groups_of_the_process() {
    let status = "Name:\tsterenn-family\nGid:\t1000\t1000\t1000\t1000\nGroups:\t10 975 1000 \n";
    assert!(in_group(status, 975));
    assert!(!in_group(status, 97));
    assert!(!in_group("Groups:\n", 975));
}

#[test]
fn rights_in_the_folder() {
    assert_eq!(wanted_mode(0o100_644, false), 0o664);
    assert_eq!(wanted_mode(0o600, false), 0o664);
    assert_eq!(wanted_mode(0o755, false), 0o775);
    assert_eq!(wanted_mode(0o6755, false), 0o775);
    assert_eq!(wanted_mode(0o040_755, true), 0o2775);
    assert_eq!(wanted_mode(0o700, true), 0o2775);
    assert_eq!(wanted_mode(0o2775, true), 0o2775);
}

#[test]
fn events_from_the_kernel() {
    let mut buffer = Vec::new();
    for (wd, mask, name) in [(1_i32, IN_CREATE, &b"photo.jpg"[..]), (2, IN_IGNORED, b"")] {
        let length = if name.is_empty() { 0 } else { 16 };
        buffer.extend(wd.to_ne_bytes());
        buffer.extend(mask.to_ne_bytes());
        buffer.extend(0_u32.to_ne_bytes());
        buffer.extend((length as u32).to_ne_bytes());
        let mut padded = name.to_vec();
        padded.resize(length, 0);
        buffer.extend(padded);
    }
    assert_eq!(
        parse_events(&buffer),
        [(1, IN_CREATE, &b"photo.jpg"[..]), (2, IN_IGNORED, &b""[..])]
    );
}

#[test]
fn cut_events() {
    // A header cut short, a name longer than what was read, a length
    // that would go past the end of memory: no panic, nothing past the
    // buffer
    let event = |length: u32, name: &[u8]| {
        let mut bytes = Vec::new();
        bytes.extend(7_i32.to_ne_bytes());
        bytes.extend(IN_CREATE.to_ne_bytes());
        bytes.extend(0_u32.to_ne_bytes());
        bytes.extend(length.to_ne_bytes());
        bytes.extend(name);
        bytes
    };
    assert!(parse_events(&[]).is_empty());
    assert!(parse_events(&event(0, b"")[..10]).is_empty());
    assert_eq!(
        parse_events(&event(16, b"cut")),
        [(7, IN_CREATE, &b"cut"[..])]
    );
    assert_eq!(
        parse_events(&event(u32::MAX, b"x\0")),
        [(7, IN_CREATE, &b"x"[..])]
    );
    let mut two = event(16, b"a.txt\0\0\0\0\0\0\0\0\0\0\0");
    two.extend(&event(0, b"")[..12]);
    assert_eq!(parse_events(&two), [(7, IN_CREATE, &b"a.txt"[..])]);
}

/// Léa's account is gone, Paul's is there
#[test]
fn a_gone_account_s_torrents_and_crashes_go() {
    let host = Host::new("family-left");
    let gone = [
        format!("{TORRENTS}/1002/files/film.mkv"),
        format!("{CORES}/core.firefox.1002.5f1c2ab8.4242.1796575212000000.zst"),
        format!("{CORES}/core.Isolated\\x20Web.1002.5f1c2ab8.77.1796575212000000"),
    ];
    let kept = [
        format!("{TORRENTS}/1001/files/film.mkv"),
        // (not an account's folder)
        format!("{TORRENTS}/config/1002"),
        format!("{CORES}/core.firefox.1001.5f1c2ab8.1002.1796575212000000.zst"),
        // (the system's)
        format!("{CORES}/core.sshd.0.5f1c2ab8.1002.1796575212000000.zst"),
        format!("{CORES}/core.sterenn-download.989.5f1c2ab8.9.1796575212000000.zst"),
        format!("{CORES}/1002"),
    ];
    for file in gone.iter().chain(&kept) {
        host.write(file, "");
    }
    let left = |uid| uid == 1002;
    forget(&host::file(TORRENTS), left, torrents_of);
    forget(&host::file(CORES), left, |name, _| core_of(name));
    assert!(!host.exists(&format!("{TORRENTS}/1002")));
    assert_eq!(gone.iter().find(|file| host.exists(file)), None);
    assert_eq!(kept.iter().find(|file| !host.exists(file)), None);
}

/// Léa's account is gone, Paul's is there: her journal goes, in use or
/// archived. Not Paul's, nor the system's
#[test]
fn a_gone_account_s_journal_goes() {
    let host = Host::new("family-journals");
    host.write("/etc/machine-id", "3f9a1c\n");
    let folder = host.path("/var/log/journal/3f9a1c");
    // (journald archives the ones in use, and starts them again empty)
    host.program(
        "journalctl",
        r#"case "$1" in
            --rotate)
                echo rotate >> "$ROOT/rotated"
                [ ! -e "$ROOT/no-journald" ] || exit 1
                cd "$ROOT/var/log/journal/3f9a1c"
                for name in system user-1001 user-1002; do
                    mv $name.journal $name@now.journal
                    : > $name.journal
                done ;;
            *) for file; do :; done; cat "$file" ;;
        esac"#,
    );
    let journals = [
        "system.journal",
        "system@1.journal",
        "user-1001.journal",
        "user-1001@1.journal",
        "user-1002.journal",
        "user-1002@1.journal",
        "user-1002@2.journal~",
        // (not a person's)
        "user-900@1.journal",
        "user-1002@old",
    ];
    for name in journals {
        host.write(&format!("/var/log/journal/3f9a1c/{name}"), "a line\n");
    }
    let left = |uid| uid == 1002;
    let there = || {
        let mut names: Vec<String> = fs::read_dir(&folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    };
    // journald does not answer: the one that it may have open stays
    host.write("/no-journald", "");
    forget_journals(left);
    let mut stay = journals.to_vec();
    stay.retain(|name| !name.starts_with("user-1002@") || name.ends_with("@old"));
    stay.sort_unstable();
    assert_eq!(there(), stay);
    fs::remove_file(host.path("/no-journald")).unwrap();
    forget_journals(left);
    stay.extend(["system@now.journal", "user-1001@now.journal"]);
    stay.sort_unstable();
    assert_eq!(there(), stay);
    assert_eq!(fs::read(folder.join("user-1002.journal")).unwrap(), b"");
    // Nothing of hers is left: journald is asked nothing more
    forget_journals(left);
    let rotated = fs::read_to_string(host.path("/rotated")).unwrap();
    assert_eq!(rotated.lines().count(), 2);
}

#[test]
fn own_files_get_the_rights() {
    let dir = std::env::temp_dir().join(format!("sterenn-family-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("sub")).unwrap();
    let me = fs::metadata("/proc/self").unwrap().uid();
    // (the user's own group: changing to it needs no other right)
    let group = fs::metadata(&dir).unwrap().gid();
    let file = dir.join("sub/list.txt");
    fs::write(&file, "milk").unwrap();
    fs::set_permissions(&file, Permissions::from_mode(0o600)).unwrap();
    fs::set_permissions(dir.join("sub"), Permissions::from_mode(0o700)).unwrap();
    // A link to a private file is not followed
    let private = dir.join("private.txt");
    fs::write(&private, "secret").unwrap();
    fs::set_permissions(&private, Permissions::from_mode(0o600)).unwrap();
    std::os::unix::fs::symlink(&private, dir.join("sub/link")).unwrap();
    // Nor is a file with another hard link
    let linked = dir.join("sub/linked.txt");
    fs::hard_link(&private, &linked).unwrap();

    // (only the fixes: no watches on /dev/null)
    let watcher = Watcher {
        events: File::open("/dev/null").unwrap(),
        dirs: HashMap::new(),
        me,
        group,
    };
    for path in [dir.join("sub"), file.clone(), dir.join("sub/link"), linked] {
        watcher.fix(&path);
    }
    let mode = |path: &Path| fs::symlink_metadata(path).unwrap().mode() & 0o7777;
    assert_eq!(mode(&file), 0o664);
    assert_eq!(mode(&dir.join("sub")), 0o2775);
    assert_eq!(mode(&private), 0o600);
    // Another account's file: left as it is
    let theirs = dir.join("theirs.txt");
    fs::write(&theirs, "").unwrap();
    fs::set_permissions(&theirs, Permissions::from_mode(0o600)).unwrap();
    fix(&theirs, me + 1, group).unwrap();
    assert_eq!(mode(&theirs), 0o600);
    // Its rights right but not its group: given the group (or refused,
    // without the right to)
    fs::set_permissions(&theirs, Permissions::from_mode(0o664)).unwrap();
    let given = fix(&theirs, me, 4242);
    assert!(given.is_err() || fs::metadata(&theirs).unwrap().gid() == 4242);
    fs::remove_dir_all(&dir).unwrap();
}

/// Only folders are watched, never what a link points to
#[test]
fn watches_folders_only() {
    let dir = std::env::temp_dir().join(format!("sterenn-family-only-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("sub")).unwrap();
    fs::write(dir.join("a.txt"), "").unwrap();
    std::os::unix::fs::symlink(dir.join("sub"), dir.join("link")).unwrap();
    let me = fs::metadata("/proc/self").unwrap().uid();
    let mut watcher = Watcher::new(me, fs::metadata(&dir).unwrap().gid()).unwrap();
    assert!(watcher.add_watch(&dir.join("sub")));
    assert!(!watcher.add_watch(&dir.join("a.txt")));
    assert!(!watcher.add_watch(&dir.join("link")));
    assert_eq!(watcher.dirs.len(), 1);
    fs::remove_dir_all(&dir).unwrap();
}

/// An event as the kernel writes it, its name padded with NULs
fn event(wd: i32, mask: u32, name: &str) -> Vec<u8> {
    let length = (name.len() + 1).next_multiple_of(4);
    let mut bytes = Vec::new();
    for field in [wd as u32, mask, 0, length as u32] {
        bytes.extend(field.to_ne_bytes());
    }
    bytes.extend(name.as_bytes());
    bytes.resize(EVENT_HEADER + length, 0);
    bytes
}

/// Each event asks for its own: a file made or moved in, that file. A
/// folder made, that folder and what it holds. A folder moved in,
/// everything again
#[test]
fn each_event_asks_for_its_own() {
    let dir = std::env::temp_dir().join(format!("sterenn-family-events-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("photos")).unwrap();
    let me = fs::metadata("/proc/self").unwrap().uid();
    let mut watcher = Watcher::new(me, fs::metadata(&dir).unwrap().gid()).unwrap();
    watcher.scan(&dir);
    let wd = *watcher
        .dirs
        .iter()
        .find(|(_, path)| **path == dir)
        .unwrap()
        .0;
    let closed = |name: &str| {
        fs::write(dir.join(name), "").unwrap();
        fs::set_permissions(dir.join(name), Permissions::from_mode(0o600)).unwrap();
    };
    let mode = |name: &str| fs::symlink_metadata(dir.join(name)).unwrap().mode() & 0o7777;
    closed("other.txt");
    closed("a.txt");
    watcher.handle(&event(wd, IN_CREATE, "a.txt"), &dir);
    assert_eq!((mode("a.txt"), mode("other.txt")), (0o664, 0o600));
    // A folder's rights changed: that folder only
    closed("photos/x.txt");
    watcher.handle(&event(wd, IN_ATTRIB | IN_ISDIR, "photos"), &dir);
    assert_eq!(mode("photos/x.txt"), 0o600);
    fs::create_dir(dir.join("new")).unwrap();
    closed("new/y.txt");
    watcher.handle(&event(wd, IN_CREATE | IN_ISDIR, "new"), &dir);
    assert_eq!(
        (mode("new/y.txt"), mode("other.txt"), mode("photos/x.txt")),
        (0o664, 0o600, 0o600)
    );
    closed("moved.txt");
    watcher.handle(&event(wd, IN_MOVED_TO, "moved.txt"), &dir);
    assert_eq!((mode("moved.txt"), mode("other.txt")), (0o664, 0o600));
    // Of no folder watched, or without a name: nothing
    watcher.handle(&event(wd + 100, IN_CREATE, "other.txt"), &dir);
    watcher.handle(&event(wd, IN_CREATE, ""), &dir);
    assert_eq!(mode("other.txt"), 0o600);
    fs::create_dir(dir.join("box")).unwrap();
    watcher.handle(&event(wd, IN_MOVED_TO | IN_ISDIR, "box"), &dir);
    assert_eq!((mode("other.txt"), mode("photos/x.txt")), (0o664, 0o664));
    fs::remove_dir_all(&dir).unwrap();
}

use sterenn_core::host::Host;

const PASSWD: &str = "root:x:0:0:root:/root:/bin/bash\n\
                      marie:x:1000:1000:Marie:/var/home/marie:/bin/bash\n\
                      paul:x:1001:1001:Paul:/var/home/paul:/bin/bash\n\
                      lea:x:1002:1002:Léa:/var/home/lea:/bin/bash\n";

/// A computer with Marie, Paul and Léa. The family group holds Marie only.
/// gpasswd sets the group's members as it would.
fn family_host(name: &str) -> Host {
    let host = Host::new(name);
    host.write("/group", "sterenn-family:x:977:marie\n");
    host.write("/passwd", PASSWD);
    host.program(
        "getent",
        r#"case "$1 $2" in
  "group sterenn-family") cat "$ROOT/group";;
  "passwd ") cat "$ROOT/passwd";;
  *) exit 2;;
esac"#,
    );
    host.program(
        "gpasswd",
        r#"[ "$1" = -M ] && echo "sterenn-family:x:977:$2" > "$ROOT/group""#,
    );
    host.program("restorecon", "exit 0");
    for user in ["marie", "paul", "lea"] {
        fs::create_dir_all(host.path(&format!("/var/home/{user}"))).unwrap();
    }
    host
}

fn rules(host: &Host, user: &str, family_folder: bool, board: bool) {
    host.write(
        &format!("/var/lib/sterenn/parental-rules/{user}.json"),
        &Rules {
            family_folder,
            board,
            ..Rules::default()
        }
        .to_json(),
    );
}

fn mode(host: &Host, path: &str) -> u32 {
    fs::symlink_metadata(host.path(path)).unwrap().mode() & 0o7777
}

/// The folder is made root's, in the group, setgid. The group gets the
/// accounts that may write, under the account files' lock. Each person
/// gets a box on the family board, root's when a parent turned it off
#[test]
fn sync_sets_the_folder_and_its_group() {
    let host = family_host("family-sync");
    rules(&host, "lea", false, false);
    assert_eq!(command(Some("sync")), 0);
    let calls = host.calls();
    assert!(calls.contains(&"lckpwdf".to_owned()) && calls.contains(&"ulckpwdf".to_owned()));
    assert!(calls.contains(&"gpasswd -M marie,paul sterenn-family".to_owned()));
    assert!(calls.contains(&"lchown 0:977 /var/home/Family".to_owned()));
    assert!(calls.iter().any(|call| call.starts_with("restorecon ")));
    assert_eq!(mode(&host, "/var/home/Family"), 0o2775);
    assert!(calls.contains(&"lchown 1000:1000 /var/lib/sterenn/board/marie".to_owned()));
    assert!(host.exists("/var/lib/sterenn/board/paul"));
    assert!(host.exists("/var/lib/sterenn/board/lea"));
    assert!(!calls.contains(&"lchown 1002:1002 /var/lib/sterenn/board/lea".to_owned()));
    assert!(host.exists("/var/lib/sterenn/board-off/lea.1002"));
    assert!(!host.exists("/var/lib/sterenn/board-off/paul.1001"));
    // Nothing changed: the group is left as it is
    let before = calls
        .iter()
        .filter(|call| call.starts_with("gpasswd"))
        .count();
    assert_eq!(command(Some("sync")), 0);
    let after = host
        .calls()
        .iter()
        .filter(|call| call.starts_with("gpasswd"))
        .count();
    assert_eq!(before, after);
    // Its rights changed by someone: set again
    fs::set_permissions(host.path("/var/home/Family"), Permissions::from_mode(0o755)).unwrap();
    assert_eq!(command(Some("sync")), 0);
    assert_eq!(mode(&host, "/var/home/Family"), 0o2775);
}

/// The version of the system before the last update starts, without Léa's
/// account, then the newer one again: she finds her rules, her torrents
/// and her box as they were
#[test]
fn a_child_of_another_version_keeps_everything() {
    use sterenn_core::accounts_seen::start_version;
    let host = family_host("family-versions");
    host.program("systemctl", "exit 0");
    let rules_file = "/var/lib/sterenn/parental-rules/lea.json";
    let torrents = "/var/lib/sterenn-torrent/1002/files";
    start_version(&host, "", "new");
    rules(&host, "lea", false, true);
    fs::create_dir_all(host.path(torrents)).unwrap();
    let journal = "/var/log/journal/3f9a1c/user-1002@1.journal";
    host.write("/etc/machine-id", "3f9a1c\n");
    host.write(journal, "");
    let left_out = r#"{"disk":"1b2c-3d4e","left_out":["lea"]}"#;
    host.write(backup_files::CONFIG, left_out);
    let in_the_backup = || backup_files::Config::load().unwrap().includes("lea");
    assert_eq!(command(Some("sync")), 0);
    let kept = fs::read(host.path(rules_file)).unwrap();
    let everyone = fs::read_to_string(host.path("/passwd")).unwrap();
    // The parental controls' service sets her rules aside there
    start_version(&host, "new", "old");
    host.write("/etc/machine-id", "3f9a1c\n");
    host.write("/passwd", &PASSWD[..PASSWD.find("lea:").unwrap()]);
    let now = unix_time().unwrap();
    parental_aside::set_aside("lea", Accounts::load().uid("lea"), now).unwrap();
    assert_eq!(command(Some("sync")), 0);
    assert!(!host.exists(rules_file) && host.exists(torrents));
    assert!(host.exists(journal) && !in_the_backup());
    assert!(!host.calls().iter().any(|call| call.contains("start")));
    // Back
    start_version(&host, "old", "new");
    host.write("/passwd", &everyone);
    assert_eq!(command(Some("sync")), 0);
    assert_eq!(fs::read(host.path(rules_file)).unwrap(), kept);
    assert!(host.exists(torrents));
    // (they keep her out of the Family folder)
    let group = fs::read_to_string(host.path("/group")).unwrap();
    assert_eq!(group, "sterenn-family:x:977:marie,paul\n");
    let start = "systemctl --no-block start sterenn-parental-controls.service";
    assert!(host.calls().contains(&start.to_owned()));
    assert!(host.exists(journal) && !in_the_backup());
    // Her account removed there: her torrents and her journal go, and the
    // next one of her name is in the backup
    host.write("/passwd", &PASSWD[..PASSWD.find("lea:").unwrap()]);
    assert_eq!(command(Some("sync")), 0);
    assert!(!host.exists(torrents) && !host.exists(journal) && in_the_backup());
}

/// Settings leaves the home folder of an account that it removes: root's
/// alone then. Her own again once she is there again
#[test]
fn a_removed_account_s_home_is_closed() {
    use std::slice::from_ref;
    let host = Host::new("family-homes");
    host.program("getent", "exit 2");
    let folders = ["/var/home/lea", "/var/home/paul", "/var/home/Family"];
    for folder in folders {
        fs::create_dir_all(host.path(folder)).unwrap();
        fs::set_permissions(host.path(folder), Permissions::from_mode(0o750)).unwrap();
    }
    std::os::unix::fs::symlink("lea", host.path("/var/home/zoe")).unwrap();
    std::os::unix::fs::symlink("var/home", host.path("/home")).unwrap();
    // (the tests' files are all of one account)
    let me = fs::metadata(&host.root).unwrap();
    let person = |user: &str, uid: u32| Person {
        user: user.to_owned(),
        uid,
        gid: 100,
        home: format!("/home/{user}"),
    };
    let (lea, paul) = (person("lea", me.uid()), person("paul", me.uid() + 1));
    let before = Accounts::default().with(&[lea.clone(), paul.clone()], 0);
    let gone = |people: &[Person]| before.gone(people, &before.with(people, 60));
    let modes = || folders.map(|folder| mode(&host, folder));
    let changes = || {
        let calls = host.calls();
        let owners = calls.iter().filter(|call| call.starts_with("lchown"));
        owners.cloned().collect::<Vec<_>>()
    };
    // There, or known to the system in another way
    close_homes(&gone(&[lea.clone(), paul.clone()]), |_| false);
    close_homes(&gone(from_ref(&paul)), |_| true);
    open_homes(&[lea, paul.clone()]);
    assert_eq!((modes(), changes()), ([0o750; 3], vec![]));
    close_homes(&gone(from_ref(&paul)), |_| false);
    assert_eq!(modes(), [CLOSED, 0o750, 0o750]);
    let closed = format!("lchown 0:{} /var/home/lea", me.uid());
    assert_eq!(changes(), from_ref(&closed));
    // Not to the next account of her name, with another uid
    open_homes(&[person("lea", me.gid() + 1), paul.clone()]);
    assert_eq!(changes(), from_ref(&closed));
    // (the group of the tests' files is the uid she had)
    open_homes(&[person("lea", me.gid()), paul]);
    let open = format!("lchown {}:100 /home/lea", me.gid());
    assert_eq!(changes(), [closed, open]);
    // Another account has her uid: closed all the same
    let max = person("max", me.uid());
    fs::create_dir_all(host.path("/var/home/max")).unwrap();
    let all = [max, person("lea", 1003)];
    // (unless usermod is giving her account another one)
    close_homes(&gone(&all), |_| true);
    assert_eq!(changes().len(), 2);
    close_homes(&gone(&all[..1]), |_| true);
    assert_eq!(changes().len(), 3);
    assert_ne!(mode(&host, "/var/home/max"), CLOSED);
}

/// Léa is an account of another version, and Max gets her uid in this one:
/// he finds nothing of hers, then keeps what is his
#[test]
fn the_next_account_with_the_same_uid_finds_nothing() {
    use sterenn_core::accounts_seen::start_version;
    let host = family_host("family-same-uid");
    let core = format!("{CORES}/core.firefox.1002.5f1c2ab8.42.1796575212000000.zst");
    start_version(&host, "", "new");
    let paul_s = core.replace(".1002.", ".1001.");
    host.write(&core, "");
    host.write(&paul_s, "");
    assert_eq!(command(Some("sync")), 0);
    start_version(&host, "new", "old");
    let max = PASSWD.replace("lea", "max");
    host.write("/passwd", &PASSWD[..PASSWD.find("lea:").unwrap()]);
    assert_eq!(command(Some("sync")), 0);
    assert!(host.exists(&core));
    fs::create_dir_all(host.path("/var/home/max")).unwrap();
    host.write("/passwd", &max);
    assert_eq!(command(Some("sync")), 0);
    assert!(!host.exists(&core) && host.exists(&paul_s));
    host.write(&core, "");
    assert_eq!(command(Some("sync")), 0);
    assert!(host.exists(&core));
}

/// The accounts change while sync runs: once more, with the new ones
#[test]
fn an_account_removed_meanwhile_is_seen() {
    let host = family_host("family-meanwhile");
    assert_eq!(command(Some("sync")), 0);
    let left = &PASSWD[..PASSWD.find("lea:").unwrap()];
    host.write("/later", left);
    // (Paul goes, then Léa as the group's members are set: refused)
    host.write("/passwd", &PASSWD.replace("paul:", "paulo:"));
    host.program(
        "gpasswd",
        r#"mv "$ROOT/later" "$ROOT/passwd" 2>/dev/null && exit 3
        echo "sterenn-family:x:977:$2" > "$ROOT/group""#,
    );
    assert_eq!(command(Some("sync")), 0);
    let board = |user: &str| host.exists(&format!("{}/{user}", family_board::BOXES));
    assert!(board("marie") && board("paul") && !board("lea"));
}

/// The Family folder cannot be shared: what a removed account leaves goes
/// all the same, and sync tells the problem
#[test]
fn a_problem_with_the_folder_keeps_nothing_open() {
    use sterenn_core::accounts_seen::start_version;
    let core = format!("{CORES}/core.firefox.1002.5f1c2ab8.42.1796575212000000.zst");
    let host = family_host("family-moved");
    assert_eq!(command(Some("sync")), 0);
    host.write(&core, "");
    fs::remove_dir(host.path(FOLDER)).unwrap();
    std::os::unix::fs::symlink("/mnt", host.path(FOLDER)).unwrap();
    host.write("/passwd", &PASSWD[..PASSWD.find("lea:").unwrap()]);
    assert_eq!(command(Some("sync")), 1);
    assert!(!host.exists(&core));
    // Max has Léa's uid in the other version. Once her rules are back, the
    // group cannot be set
    let host = family_host("family-refused");
    host.program("systemctl", "exit 0");
    start_version(&host, "", "new");
    rules(&host, "lea", false, true);
    assert_eq!(command(Some("sync")), 0);
    start_version(&host, "new", "old");
    host.write("/passwd", &PASSWD.replace("lea", "max"));
    fs::create_dir(host.path("/var/home/max")).unwrap();
    let now = unix_time().unwrap();
    parental_aside::set_aside("lea", Some(1002), now).unwrap();
    assert_eq!(command(Some("sync")), 0);
    host.write(&core, "");
    start_version(&host, "old", "new");
    host.write("/passwd", PASSWD);
    host.program(
        "gpasswd",
        r#"[ "$2" = lea,marie,paul ] && echo "sterenn-family:x:977:$2" > "$ROOT/group""#,
    );
    assert_eq!(command(Some("sync")), 1);
    assert!(!host.exists(&core));
}

/// The homes are out of reach, on a disk that is not there, when Max gets
/// the uid of Léa, removed: what she left goes once they are back. Paul's
/// rules, set aside, do not wait for them
#[test]
fn homes_out_of_reach_are_still_told() {
    let host = family_host("family-homes-away");
    host.program("systemctl", "exit 0");
    rules(&host, "paul", true, true);
    assert_eq!(command(Some("sync")), 0);
    parental_aside::set_aside("paul", Some(1001), unix_time().unwrap()).unwrap();
    let core = format!("{CORES}/core.firefox.1002.5f1c2ab8.42.1796575212000000.zst");
    host.write(&core, "");
    let noted = Accounts::load();
    fs::rename(host.path(HOMES), host.path("/away")).unwrap();
    assert_eq!(command(Some("sync")), 1);
    assert!(host.exists("/var/lib/sterenn/parental-rules/paul.json"));
    let max = PASSWD.replace("lea", "max");
    host.write("/passwd", &max);
    assert_eq!(command(Some("sync")), 1);
    assert_eq!(Accounts::load(), noted);
    // (or only the folder that the disk is mounted on)
    fs::create_dir(host.path(HOMES)).unwrap();
    assert_eq!(command(Some("sync")), 0);
    assert_eq!(Accounts::load(), noted);
    fs::remove_dir_all(host.path(HOMES)).unwrap();
    fs::rename(host.path("/away"), host.path(HOMES)).unwrap();
    fs::create_dir(host.path("/var/home/max")).unwrap();
    let gone = noted.gone(&family_board::people(&max), &noted);
    let home = host.path("/var/home/lea");
    assert!(gone.iter().any(|gone| gone.taken && gone.lived_in(&home)));
    assert_eq!(command(Some("sync")), 0);
    assert!(!host.exists(&core));
}

/// The accounts change each time they are read: three rounds and no more,
/// the login screen waits
#[test]
fn sync_follows_the_accounts_three_times() {
    let host = family_host("family-restless");
    host.write("/group", "sterenn-family:x:977:marie,paul,lea\n");
    host.program(
        "getent",
        r#"[ "$1" = passwd ] || exec cat "$ROOT/group"
        [ -z "$2" ] || exit 2
        echo >> "$ROOT/reads"
        cat "$ROOT/passwd"
        echo "gone:x:$(wc -l < "$ROOT/reads"):1::/:/usr/sbin/nologin""#,
    );
    assert_eq!(command(Some("sync")), 0);
    let locks = host.calls().iter().filter(|c| *c == "lckpwdf").count();
    assert_eq!(locks, 3);
}

/// useradd makes the home folder of an account after the account: it is
/// waited for, and noted
#[test]
fn a_new_account_is_noted_with_its_home() {
    let host = family_host("family-late-home");
    let home = host.path("/var/home/lea");
    fs::remove_dir(&home).unwrap();
    let late = std::thread::spawn({
        let home = home.clone();
        move || {
            std::thread::sleep(std::time::Duration::from_millis(300));
            fs::create_dir(home).unwrap();
        }
    });
    assert_eq!(command(Some("sync")), 0);
    late.join().unwrap();
    let people = family_board::people(&PASSWD[..PASSWD.find("lea:").unwrap()]);
    let noted = Accounts::load();
    let gone = noted.gone(&people, &noted);
    assert!(gone.iter().any(|gone| gone.lived_in(&home)));
}

/// An account list read empty, damaged for example, is no account removed
#[test]
fn an_empty_list_removes_nothing() {
    let host = family_host("family-no-one");
    let core = format!("{CORES}/core.firefox.1002.5f1c2ab8.42.1796575212000000.zst");
    host.write(&core, "");
    assert_eq!(command(Some("sync")), 0);
    let seen = Accounts::load();
    host.write("/passwd", "root:x:0:0:root:/root:/bin/bash\n");
    assert_eq!(command(Some("sync")), 0);
    assert!(host.exists(&core) && Accounts::load() == seen);
}

/// Something else keeps changing the group: five tries, then on
#[test]
fn a_folder_already_set_is_left_as_it_is() {
    let host = family_host("family-set");
    let folder = host.path("/var/home/Family");
    fs::create_dir_all(&folder).unwrap();
    fs::set_permissions(&folder, Permissions::from_mode(0o2775)).unwrap();
    let (owner, gid) = (
        fs::metadata(&folder).unwrap().uid(),
        fs::metadata(&folder).unwrap().gid(),
    );
    // (the group is the one the tests' files get)
    host.write(
        "/group",
        &format!("sterenn-family:x:{gid}:marie,paul,lea\n"),
    );
    assert_eq!(command(Some("sync")), 0);
    let given = host
        .calls()
        .iter()
        .any(|call| call.starts_with("lchown 0:") && call.ends_with("/Family"));
    assert_eq!(given, owner != 0);
}

/// getent ends with 2 for what it does not find: nothing found, not a
/// failure
#[test]
fn getent_finds_nothing_or_fails() {
    let host = family_host("family-getent");
    assert!(getent(&["passwd", "nobody-here"]).unwrap().is_empty());
    host.program("getent", "exit 1");
    assert!(getent(&["passwd"]).is_err());
    host.program("getent", "echo found");
    assert_eq!(getent(&["passwd"]).unwrap(), "found\n");
}

#[test]
fn sync_tries_the_group_five_times() {
    let host = family_host("family-five");
    host.program("gpasswd", "exit 0");
    assert_eq!(command(Some("sync")), 0);
    let tries = host
        .calls()
        .iter()
        .filter(|call| call.starts_with("gpasswd"))
        .count();
    assert_eq!(tries, 5);
}

#[test]
fn sync_says_what_it_cannot_do() {
    let host = family_host("family-fails");
    host.program("gpasswd", "exit 1");
    assert_eq!(command(Some("sync")), 1);
    // No group (systemd-sysusers did not make it)
    host.write("/group", "");
    assert_eq!(command(Some("sync")), 1);
    // The account files cannot be read
    host.program("getent", "exit 1");
    assert_eq!(command(Some("sync")), 1);
    // Something else where the folder goes
    let host = family_host("family-not-a-folder");
    host.write("/var/home/Family", "");
    assert_eq!(command(Some("sync")), 1);
    // (also before the first account is made)
    host.write("/passwd", "");
    assert_eq!(command(Some("sync")), 1);
    // Something else where the family board's boxes go
    let host = family_host("family-no-board");
    host.write(family_board::BOXES, "");
    assert_eq!(command(Some("sync")), 1);
    assert_eq!(command(Some("help")), 2);
    assert_eq!(command(None), 2);
}

/// A session puts the folder in the sidebar once there are two people,
/// and watches it only with the group
#[test]
fn a_session_adds_the_folder_to_its_places() {
    let host = family_host("family-session");
    // Not made yet
    assert_eq!(command(Some("session")), 0);
    fs::create_dir_all(host.path("/var/home/Family")).unwrap();
    assert_eq!(command(Some("session")), 1);
    let home = host.path("/var/home/lea");
    host.set_env("HOME", &home.to_string_lossy());
    host.set_env("LANG", "fr_FR.UTF-8");
    fs::create_dir_all(host.path("/proc/self")).unwrap();
    host.write("/proc/self/status", "Name:\tx\nGroups:\t1002 10\n");
    assert_eq!(command(Some("session")), 0);
    let favorites = home.join(".config/cosmic/com.system76.CosmicFiles/v1/favorites");
    assert!(
        fs::read_to_string(&favorites)
            .unwrap()
            .contains("name: \"Famille\"")
    );
    let bookmarks = fs::read_to_string(home.join(".config/gtk-3.0/bookmarks")).unwrap();
    assert_eq!(bookmarks, "file:///var/home/Family Famille\n");
    assert!(
        home.join(".local/state/sterenn/family-folder-places")
            .exists()
    );
    // Once only: a place removed stays removed
    fs::remove_file(&favorites).unwrap();
    assert_eq!(command(Some("session")), 0);
    assert!(!favorites.exists());
    // Elsewhere when the session says so
    host.set_env("XDG_CONFIG_HOME", &host.path("/config").to_string_lossy());
    host.set_env("XDG_STATE_HOME", "relative/state");
    fs::remove_dir_all(home.join(".local/state")).unwrap();
    assert_eq!(command(Some("session")), 0);
    assert!(host.exists("/config/gtk-3.0/bookmarks"));
    // Alone on the computer: no place added
    let host = family_host("family-alone");
    host.write(
        "/passwd",
        "marie:x:1000:1000:Marie:/var/home/marie:/bin/bash\n",
    );
    fs::create_dir_all(host.path("/var/home/Family")).unwrap();
    fs::create_dir_all(host.path("/proc/self")).unwrap();
    host.write("/proc/self/status", "Groups:\t1000\n");
    let home = host.path("/var/home/marie");
    host.set_env("HOME", &home.to_string_lossy());
    assert_eq!(command(Some("session")), 0);
    assert!(!home.join(".config").exists());
}

/// What the folder's events ask for: a file made gets the rights, a folder
/// made is watched and fixed, lost events or a folder moved in: all again
#[test]
fn the_folder_s_events_fix_what_arrives() {
    let dir = std::env::temp_dir().join(format!("sterenn-family-watch-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let me = fs::metadata("/proc/self").unwrap().uid();
    let group = fs::metadata(&dir).unwrap().gid();
    let mut watcher = Watcher::new(me, group).unwrap();
    watcher.scan(&dir);
    assert_eq!(watcher.dirs.len(), 1);
    let mut buffer = vec![0_u8; 64 * 1024];
    let mut next = |watcher: &mut Watcher| {
        let read = watcher.events.read(&mut buffer).unwrap();
        watcher.handle(&buffer[..read], &dir);
    };
    let mode = |path: &Path| fs::symlink_metadata(path).unwrap().mode() & 0o7777;
    let file = dir.join("list.txt");
    fs::write(&file, "milk").unwrap();
    fs::set_permissions(&file, Permissions::from_mode(0o600)).unwrap();
    next(&mut watcher);
    assert_eq!(mode(&file), 0o664);
    fs::create_dir(dir.join("photos")).unwrap();
    next(&mut watcher);
    assert_eq!(watcher.dirs.len(), 2);
    assert_eq!(mode(&dir.join("photos")), 0o2775);
    // A folder moved in, with what it holds
    let outside = std::env::temp_dir().join(format!("sterenn-family-out-{}", std::process::id()));
    let _ = fs::remove_dir_all(&outside);
    fs::create_dir_all(outside.join("inner")).unwrap();
    fs::write(outside.join("inner/a.txt"), "").unwrap();
    fs::set_permissions(outside.join("inner/a.txt"), Permissions::from_mode(0o600)).unwrap();
    fs::rename(&outside, dir.join("moved")).unwrap();
    next(&mut watcher);
    assert_eq!(mode(&dir.join("moved/inner/a.txt")), 0o664);
    assert_eq!(watcher.dirs.len(), 4);
    // A folder gone: no longer watched
    // (told once no process has it open, a program another test starts too)
    fs::remove_dir_all(dir.join("photos")).unwrap();
    for _ in 0..500 {
        fs::set_permissions(&file, Permissions::from_mode(0o600)).unwrap();
        next(&mut watcher);
        if watcher.dirs.len() == 3 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(watcher.dirs.len(), 3);
    // Events lost
    let mut overflow = Vec::new();
    for field in [-1_i32 as u32, IN_Q_OVERFLOW, 0, 0] {
        overflow.extend(field.to_ne_bytes());
    }
    fs::write(dir.join("b.txt"), "").unwrap();
    fs::set_permissions(dir.join("b.txt"), Permissions::from_mode(0o600)).unwrap();
    watcher.handle(&overflow, &dir);
    assert_eq!(mode(&dir.join("b.txt")), 0o664);
    fs::remove_dir_all(&dir).unwrap();
}
