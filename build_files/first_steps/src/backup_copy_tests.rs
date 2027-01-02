// One copy of the family backup: what it leaves out, when it is due,
// how far it is, how it ends, and the room it needs.

use super::*;

#[test]
fn games_caches_and_machines_are_left_out() {
    let home = Path::new("/var/home/lea");
    let out = excluded(home);
    let left_out = |path: &str| out.iter().any(|pattern| matches(pattern, path));
    assert!(left_out("/var/home/lea/.cache"));
    assert!(left_out("/var/home/lea/.var/app/org.mozilla.firefox/cache"));
    assert!(left_out("/var/home/lea/vm/windows.qcow2"));
    assert!(!left_out("/var/home/lea/Documents"));
    assert!(!left_out("/var/home/lea/.var/app/org.mozilla.firefox/data"));
    assert!(!left_out("/var/home/lea/Pictures/cache"));
    // (an old home kept in this one)
    assert!(!left_out("/var/home/lea/old/var/home/lea/.cache"));
    // Steam: the games and Steam itself go, the saves and settings stay
    assert!(left_out(
        "/var/home/lea/.local/share/Steam/steamapps/common"
    ));
    assert!(left_out("/var/home/lea/.local/share/Steam/ubuntu12_64"));
    assert!(left_out(
        "/var/home/lea/.local/share/Steam/steamapps/compatdata/620/pfx/drive_c/windows"
    ));
    assert!(!left_out("/var/home/lea/.local/share/Steam/userdata"));
    assert!(!left_out(
        "/var/home/lea/.local/share/Steam/steamapps/compatdata/620/pfx/drive_c/users"
    ));
    assert!(left_out("/var/home/lea/.local/share/llmman"));
    assert!(left_out("/var/home/lea/.config/heroic/tools"));
}

#[test]
fn downloads_keep_all_but_disks_images_and_installers() {
    let kept = ["Downloads/invoice.pdf", "Documents/disk.iso"];
    let left_out = ["Downloads/Fedora.ISO", "Downloads/old/setup.exe"];
    let home = home_with("downloads", &[&kept[..], &left_out[..]].concat());
    assert_eq!(measure(&home), 2);
    std::fs::remove_dir_all(&home).unwrap();
}

/// The home folders are read through before each copy: finding what is left
/// out takes a few times a bare walk, not a hundred, or a large home would
/// keep the processor busy for minutes
#[test]
fn a_large_home_is_measured_in_a_few_walks() {
    fn walk(folder: &Path) -> u64 {
        let entries = std::fs::read_dir(folder).unwrap().flatten();
        entries
            .map(|entry| match entry.metadata().unwrap() {
                about if about.is_dir() => walk(&entry.path()),
                about => about.len(),
            })
            .sum()
    }
    let files: Vec<_> = (0..4000)
        .map(|n| format!("Documents/{}/{}/file {n}.txt", n % 10, n % 100))
        .collect();
    let files: Vec<_> = files.iter().map(String::as_str).collect();
    let home = home_with("large", &files);
    let time = |rounds: u32, read: &dyn Fn(&Path) -> u64| {
        let start = std::time::Instant::now();
        for _ in 0..rounds {
            assert_eq!(read(&home), 4000);
        }
        start.elapsed().as_secs_f64() / f64::from(rounds)
    };
    // (side by side, and the middle of several rounds: the other tests take
    // the processor now and then)
    let mut times: Vec<_> = (0..11)
        .map(|_| time(1, &measure) / time(15, &walk))
        .collect();
    times.sort_by(f64::total_cmp);
    std::fs::remove_dir_all(&home).unwrap();
    // (17 as the tests are built, without optimisation)
    assert!(times[5] < 45.0, "times a bare walk: {times:.0?}");
}

/// restic gets the Downloads folder as it is called
#[test]
fn the_downloads_folder_is_no_pattern() {
    let host = copy_host("downloads-name");
    let dirs = "XDG_DOWNLOAD_DIR=\"$HOME/Got [all]\"\n";
    host.write("/var/home/marie/.config/user-dirs.dirs", dirs);
    assert_eq!(run(), 0);
    let calls = restic_calls(&host, "backup").join("\n");
    assert!(calls.contains(r"marie/Got \[all\]/**/*.iso"));
}

/// Neither the folders that programs mark as their cache are counted, nor
/// are they copied. The mark is not opened: a pipe would keep root waiting
#[test]
fn a_marked_cache_is_left_out() {
    let files = [
        "project/a",
        "project/target/CACHEDIR.TAG",
        "project/target/b",
    ];
    let home = home_with("caches", &files);
    assert_eq!(measure(&home), 1);
    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn a_part_of_the_copies_is_read_again_each_month() {
    let state = |checked: Option<u64>, damaged: Option<u64>| State {
        checked,
        damaged,
        ..State::default()
    };
    assert!(checks_due(&state(None, None)));
    assert!(checks_due(&state(Some(now() - 31 * 86_400), None)));
    assert!(!checks_due(&state(Some(now() - 86_400), None)));
    assert!(!checks_due(&state(Some(now() - 29 * 86_400), None)));
    // Known to be damaged: nothing more to learn
    assert!(!checks_due(&state(None, Some(now()))));
}

#[test]
fn a_try_that_did_not_end_waits_before_the_next() {
    assert_eq!(retry_after(None), 0);
    assert_eq!(retry_after(Some(Problem::Failed)), 3 * 3600);
    assert_eq!(retry_after(Some(Problem::Stopped)), DAY);
    assert_eq!(retry_after(Some(Problem::Full)), DAY);
    // The computer or the drive is back: at once
    assert_eq!(retry_after(Some(Problem::Cut)), 0);
    assert_eq!(retry_after(Some(Problem::Gone)), 0);
}

/// Files of a home, each of one byte
fn home_with(name: &str, files: &[&str]) -> PathBuf {
    let home = std::env::temp_dir().join(format!("backup-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    for file in files {
        let path = home.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "1").unwrap();
    }
    home
}

/// Each launcher keeps its saves in its Wine prefixes, next to the games or
/// among them: they are copied, and nothing else of the folders of games
#[test]
fn the_saves_of_every_launcher_are_copied_without_the_games() {
    const BOTTLES: &str = ".var/app/com.usebottles.bottles/data/bottles";
    let prefixes = [
        "Games/umu/umu-default".to_owned(),
        "Jeux/Heroic/Prefixes/shared".to_owned(),
        "Jeux/Heroic/Prefixes/default/Hades/pfx".to_owned(),
        "Jeux/the-witness".to_owned(),
        "Jeux/Braid [GOG]".to_owned(),
        "Jeux/celeste/pfx".to_owned(),
        format!("{BOTTLES}/bottles/Old games"),
        // (a prefix in another one)
        "Jeux/Heroic/Prefixes/default/Hades".to_owned(),
        "Jeux".to_owned(),
    ];
    let mut files = vec![
        "Documents/letter.txt".to_owned(),
        "Jeux/setup.exe".to_owned(),
        "Jeux/Heroic/Hades/drive.pak".to_owned(),
        "Jeux/freeciv/data/a/b/c.pak".to_owned(),
        // (too deep for a prefix, and one without its "users")
        "Jeux/freeciv/data/a/drive_c/users/lea/save.dat".to_owned(),
        "Jeux/tetris/drive_c/data.pak".to_owned(),
        format!("{BOTTLES}/runners/soda/bin/wine"),
    ];
    let mut wanted = vec!["Documents/letter.txt".to_owned()];
    for prefix in &prefixes {
        let save = format!("{prefix}/drive_c/users/lea/AppData/save.dat");
        files.push(save.clone());
        wanted.push(save);
        for left_out in ["windows/system32/a.dll", "Program Files/Game/data.pak"] {
            files.push(format!("{prefix}/drive_c/{left_out}"));
        }
        files.push(format!("{prefix}/system.reg"));
    }
    let files: Vec<&str> = files.iter().map(String::as_str).collect();
    let home = home_with("saves", &files);
    std::fs::create_dir_all(home.join(".config")).unwrap();
    let dirs = "XDG_DOCUMENTS_DIR=\"$HOME/Documents\"\nXDG_GAMES_DIR=\"$HOME/Jeux\"\n";
    std::fs::write(home.join(".config/user-dirs.dirs"), dirs).unwrap();
    // Links are not followed: a folder of games that is one, a prefix
    std::os::unix::fs::symlink(home.join("Jeux/celeste"), home.join("Jeux/again")).unwrap();
    std::os::unix::fs::symlink("../Jeux/Heroic", home.join("Games/Heroic")).unwrap();
    let users: BTreeSet<PathBuf> = prefixes
        .iter()
        .map(|prefix| home.join(prefix).join("drive_c/users"))
        .collect();
    assert_eq!(saves(&home), users);
    let bytes = wanted.len() + dirs.len();
    assert_eq!(measure(&home), u64::try_from(bytes).unwrap());
    std::fs::remove_dir_all(&home).unwrap();
}

/// restic does not look into a folder left out: every folder on the way to
/// a save is taken back before what it holds goes
#[test]
fn the_way_to_a_save_stays_open() {
    let home = home_with("way", &["Games/Braid [GOG]/drive_c/users/lea/save"]);
    let patterns: Vec<String> = games_excluded(&home)
        .iter()
        .map(|pattern| {
            pattern
                .to_str()
                .unwrap()
                .replace(home.to_str().unwrap(), "~")
        })
        .collect();
    assert_eq!(
        patterns,
        [
            "~/.var/app/com.usebottles.bottles/data/bottles/*",
            "~/Games/*",
            r"!~/Games/Braid \[GOG\]",
            r"~/Games/Braid \[GOG\]/*",
            r"!~/Games/Braid \[GOG\]/drive_c",
            r"~/Games/Braid \[GOG\]/drive_c/*",
            r"!~/Games/Braid \[GOG\]/drive_c/users",
        ]
    );
    std::fs::remove_dir_all(&home).unwrap();
    assert_eq!(literal(Path::new(r"/a*b?c\d")), br"/a\*b\?c\\d");
    let not_text = std::ffi::OsStr::from_bytes(b"/caf\xe9/x");
    assert_eq!(literal(Path::new(not_text)), b"/caf\xe9/x");
}

/// More games than restic's command line can name: the first ones only
#[test]
fn the_saves_named_fit_on_a_command_line() {
    let name = "g".repeat(200);
    let files: Vec<String> = (0..400)
        .map(|n| format!("Games/{name}{n}/drive_c/users/save"))
        .collect();
    let files: Vec<&str> = files.iter().map(String::as_str).collect();
    let home = home_with("many", &files);
    let found = saves(&home).len();
    assert!((200..400).contains(&found), "{found}");
    let patterns = games_excluded(&home);
    assert!(patterns.iter().map(|pattern| pattern.len()).sum::<usize>() < 1024 * 1024);
    std::fs::remove_dir_all(&home).unwrap();
}

/// The Family folder is copied whole, whatever its folders are called and
/// whatever a child writes there
#[test]
fn nothing_is_left_out_of_the_family_folder() {
    let host = copy_host("family-whole");
    for file in [
        "Games/final.mp4",
        "Downloads/disk.iso",
        "old.qcow2",
        "Films/1.mp4",
    ] {
        host.write(&format!("/var/home/Family/{file}"), "1");
    }
    let dirs = "XDG_GAMES_DIR=\"$HOME/Films\"\n";
    host.write("/var/home/Family/.config/user-dirs.dirs", dirs);
    let folder = host::file(FAMILY_FOLDER);
    // (photo.jpg: 7 bytes)
    assert_eq!(measure(&folder), 4 + 7 + dirs.len() as u64);
    assert_eq!(run(), 0);
    let calls = restic_calls(&host, "backup");
    let (family, homes): (Vec<&String>, Vec<&String>) = calls
        .iter()
        .partition(|call| call.contains(&format!("--tag {FAMILY} ")));
    assert!(family.len() == 1 && !family[0].contains("exclude"));
    assert!(
        homes
            .iter()
            .all(|call| call.contains("--exclude-if-present CACHEDIR.TAG"))
    );
}

#[test]
fn a_home_is_measured_without_what_is_left_out() {
    let home = std::env::temp_dir().join(format!("backup-measure-{}", std::process::id()));
    std::fs::create_dir_all(home.join("Documents")).unwrap();
    std::fs::create_dir_all(home.join(".cache/thumbnails")).unwrap();
    std::fs::write(home.join("Documents/letter.txt"), [0u8; 1000]).unwrap();
    std::fs::write(home.join(".cache/thumbnails/big.png"), [0u8; 5000]).unwrap();
    assert_eq!(measure(&home), 1000);
    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn restic_says_how_far_it_is() {
    let status =
        r#"{"message_type":"status","percent_done":0.5,"total_bytes":2000,"bytes_done":1000}"#;
    assert_eq!(bytes_done(status), Some(1000));
    assert_eq!(bytes_done(r#"{"message_type":"summary"}"#), None);
    assert_eq!(seconds_left(100, 300, 60), Some(120));
    assert_eq!(seconds_left(100, 300, 10), None);
}

#[test]
fn a_week_of_copies_then_weeks_then_months() {
    assert_eq!(
        KEEP.join(" "),
        "--group-by host,tags --keep-daily 7 --keep-weekly 4 --keep-monthly 12"
    );
}

use crate::host::Host;
use crate::tests::{DISK, ID, backup_host, restic_answers, set_up_backup};

/// A computer whose backup is set up (Paul left out, the Family folder in)
/// on the drive plugged in. The drive holds its copies once mounted
fn copy_host(name: &str) -> Host {
    let host = backup_host(name);
    set_up_backup(&host, false);
    let folder = host.path(MOUNTED).join(backup_files::FOLDER);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("config"), "{}").unwrap();
    host.write("/var/home/Family/photo.jpg", "1234567");
    // (nothing old enough to go)
    restic_answers(&host, "forget", "[]", 0);
    host
}

/// restic's calls for one of its commands (the word after the drive, the
/// cache and the password)
fn restic_calls(host: &Host, command: &str) -> Vec<String> {
    let word = |call: &str| -> Option<String> {
        let mut words = call.split_once(" --cache-dir ")?.1.split(' ').skip(1);
        if words.next()? == "--password-file" {
            words.next();
        }
        words.next().map(str::to_owned)
    };
    host.calls()
        .into_iter()
        .filter(|call| word(call).as_deref() == Some(command))
        .collect()
}

#[test]
fn a_folder_of_the_account_stays_in_its_home() {
    let home = std::env::temp_dir().join(format!("backup-dirs-{}", std::process::id()));
    std::fs::create_dir_all(home.join(".config")).unwrap();
    let dirs = |line: &str| {
        std::fs::write(home.join(".config/user-dirs.dirs"), format!("{line}\n")).unwrap();
        user_folder(&home, "XDG_GAMES_DIR")
    };
    assert_eq!(
        dirs(r#"XDG_GAMES_DIR="$HOME/Jeux""#),
        Some(home.join("Jeux"))
    );
    assert_eq!(dirs(r#"XDG_GAMES_DIR="$HOME/../marie""#), None);
    assert_eq!(dirs(r#"XDG_GAMES_DIR="$HOME/""#), None);
    assert_eq!(dirs(r#"XDG_GAMES_DIR="/var/home/marie""#), None);
    assert_eq!(dirs(r#"XDG_DOWNLOAD_DIR="$HOME/Downloads""#), None);
    // (after more comments than any system writes there)
    let long = format!("{}XDG_GAMES_DIR=\"$HOME/Jeux\"", "# Games\n".repeat(1000));
    assert_eq!(dirs(&long), Some(home.join("Jeux")));
    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn a_copy_is_due_once_a_day_and_after_a_wait_when_one_failed() {
    let host = backup_host("due");
    assert!(!due());
    set_up_backup(&host, false);
    assert!(due());
    let state = |last: Option<u64>, tried: Option<u64>, problem| State {
        last,
        tried,
        problem,
        ..State::default()
    };
    let hours = |n: u64| Some(now() - n * 3600);
    for (last, tried, problem, is_due) in [
        (hours(1), None, None, false),
        (hours(23), None, None, true),
        (Some(now() + 3600), None, None, true),
        (hours(48), hours(1), Some(Problem::Failed), false),
        (hours(48), hours(4), Some(Problem::Failed), true),
        (hours(48), hours(2), Some(Problem::Stopped), false),
        (hours(48), hours(1), Some(Problem::Gone), true),
    ] {
        crate::save(&state(last, tried, problem));
        assert_eq!(due(), is_due, "{last:?} {tried:?} {problem:?}");
    }
    // A copy under way, or the drive not plugged in
    crate::save(&State {
        copying: true,
        ..State::default()
    });
    host.write(backup_files::COPYING, "");
    assert!(!due());
    std::fs::remove_file(host.path(backup_files::COPYING)).unwrap();
    crate::save(&State::default());
    std::fs::remove_file(host.path(&format!("/dev/disk/by-uuid/{DISK}"))).unwrap();
    assert!(!due());
}

#[test]
fn a_copy_takes_each_account_chosen_then_the_family_folder() {
    let host = copy_host("run");
    let status = r#"{"message_type":"status","bytes_done":3}"#;
    restic_answers(&host, "backup", &format!("{status}\nnot json\n"), 0);
    assert_eq!(run(), 0);
    let backups = restic_calls(&host, "backup");
    assert_eq!(backups.len(), 3);
    for (call, tag) in backups.iter().zip(["account-marie", "account-lea", FAMILY]) {
        assert!(
            call.contains(&format!("--host marie-pc_3f9a1c --tag {tag} ")),
            "{call}"
        );
        assert!(call.contains("--one-file-system"));
    }
    assert!(backups[0].contains("--exclude") && backups[0].contains("--iexclude"));
    assert_eq!(restic_calls(&host, "unlock").len(), 1);
    let forget = restic_calls(&host, "forget");
    assert!(forget[0].ends_with("--dry-run --json") && forget[1].ends_with("--prune"));
    assert_eq!(forget.len(), 2);
    let state = crate::state();
    assert!(state.last.is_some() && state.tried.is_some());
    assert_eq!(state.problem, None);
    assert!(!state.copying && !state.checking && state.left.is_none());
    assert_eq!((state.count, state.index), (3, 3));
    assert_eq!((state.total, state.done, state.size), (17, 17, 17));
    assert_eq!(state.free, Some(500_000_000_000));
    // The first copy: its first check in a month
    assert!(state.checked.is_some() && restic_calls(&host, "check").is_empty());
    assert!(!host.exists(backup_files::COPYING) && host.exists(backup_files::ENDED));
    assert!(host.exists(PRUNED));
    assert!(!host.path(MOUNTED).join(".mounted").exists());
    assert!(host.path(MOUNTED).join(backup_disk::READ_ME).is_file());
}

/// A child can put anything in place of its folders' names: root does not
/// wait for it
#[test]
fn a_pipe_does_not_hold_the_copy() {
    let home = std::env::temp_dir().join(format!("backup-pipe-{}", std::process::id()));
    std::fs::create_dir_all(home.join(".config")).unwrap();
    let made = std::process::Command::new("mkfifo")
        .arg(home.join(".config/user-dirs.dirs"))
        .status();
    assert!(made.unwrap().success());
    assert_eq!(user_folder(&home, "XDG_GAMES_DIR"), None);
    std::fs::remove_dir_all(&home).unwrap();
}

/// A disk that fails: the copy of the rest is made, and says what it misses
#[test]
fn the_files_the_disk_cannot_read_are_counted() {
    let host = copy_host("unread");
    let error = |item: &str, during: &str, words: &str| {
        format!(
            r#"{{"message_type":"error","error":{{"message":"{words}"}},"during":"{during}","item":"{item}"}}"#
        )
    };
    let errors = [
        error("/a.jpg", "scan", "lstat /a.jpg: input/output error"),
        error("/a.jpg", "archival", "read /a.jpg: input/output error"),
        error(
            "/b.jpg",
            "archival",
            "open /b.jpg: structure needs cleaning",
        ),
        error(
            "/c.jpg",
            "archival",
            "lstat /c.jpg: no such file or directory",
        ),
        error("/mnt", "archival", "lstat /mnt: permission denied"),
        "Warning: at least one source file could not be read".to_owned(),
    ]
    .join("\n");
    assert_eq!(unread_files(&errors), 2);
    restic_answers(&host, "backup", "", 3);
    host.write("/restic/backup.err", &errors);
    assert_eq!(run(), 0);
    // (in each of the three parts)
    let state = crate::state();
    assert_eq!((state.unread, state.problem), (6, None));
    assert!(state.last.is_some());
    // Until a copy that misses nothing
    restic_answers(&host, "backup", "", 0);
    host.write("/restic/backup.err", "");
    assert_eq!(run(), 0);
    assert_eq!(crate::state().unread, 0);
}

#[test]
fn the_copy_tells_how_far_it_is() {
    let host = copy_host("progress");
    // restic says 3 bytes of the part are done, then waits for the state
    // the copy saves and notes it
    host.write(
        "/restic/backup.sh",
        r#"s="$ROOT/var/lib/sterenn/backup/state.json"; old="$(cat "$s" 2>/dev/null)"
echo '{"message_type":"status","bytes_done":3}'
i=0
while [ "$(cat "$s" 2>/dev/null)" = "$old" ] && [ "$i" -lt 100 ]; do sleep 0.05; i=$((i+1)); done
cat "$s" >> "$ROOT/seen"; echo >> "$ROOT/seen""#,
    );
    assert_eq!(run(), 0);
    let seen = std::fs::read_to_string(host.path("/seen")).unwrap();
    let done: Vec<u64> = seen
        .lines()
        .filter_map(|line| State::parse(line).map(|state| state.done))
        .collect();
    // After the parts before it: 5, 5 and 7 bytes
    assert_eq!(done, [3, 8, 13]);
}

/// From the drive's mount on, before anything is measured: the window shows
/// it, and a copy cut short there says so (ended)
#[test]
fn a_copy_that_gets_ready_shows_at_once() {
    let host = copy_host("ready");
    crate::save(&State {
        who: "paul".to_owned(),
        index: 3,
        count: 3,
        total: 9,
        done: 9,
        ..State::default()
    });
    host.program(
        "mount",
        r#"cp "$ROOT/var/lib/sterenn/backup/state.json" "$ROOT/seen"; exit 32"#,
    );
    assert_eq!(run(), 1);
    let seen = std::fs::read_to_string(host.path("/seen")).unwrap();
    let ready = State {
        copying: true,
        ..State::default()
    };
    assert_eq!(State::parse(&seen), Some(ready));
    let state = crate::state();
    assert!(!state.copying && state.problem == Some(Problem::Failed));
}

#[test]
fn a_month_after_the_last_check_a_twelfth_is_read_again() {
    let host = copy_host("check");
    let month_ago = Some(now() - 31 * 86_400);
    crate::save(&State {
        last: Some(now() - 2 * 86_400),
        checked: month_ago,
        check_part: 12,
        ..State::default()
    });
    assert_eq!(run(), 0);
    assert!(restic_calls(&host, "check")[0].ends_with("--read-data-subset=1/12"));
    let state = crate::state();
    assert_eq!(state.check_part, 1);
    assert!(state.checked > month_ago && state.damaged.is_none());
    // Damage found twice in a row is kept
    crate::save(&State {
        last: Some(1),
        checked: month_ago,
        check_part: 1,
        ..State::default()
    });
    restic_answers(&host, "check", "", 1);
    host.write("/restic/check.err", "Fatal: repository contains errors");
    assert_eq!(run(), 0);
    assert_eq!(restic_calls(&host, "check").len(), 3);
    let state = crate::state();
    assert!(state.damaged.is_some() && state.check_part == 2);
    // Damaged: no check until a new backup
    assert_eq!(run(), 0);
    assert_eq!(restic_calls(&host, "check").len(), 3);
    // A check that could not run is made after the next copy
    crate::save(&State {
        last: Some(1),
        checked: month_ago,
        check_part: 4,
        ..State::default()
    });
    host.write("/restic/check.err", "Fatal: unable to create lock");
    assert_eq!(run(), 0);
    let state = crate::state();
    assert_eq!(
        (state.checked, state.check_part, state.damaged),
        (month_ago, 4, None)
    );
}

#[test]
fn check_keeps_damage_only_when_seen_twice() {
    let config = Config::parse(&format!(r#"{{"disk":"{DISK}"}}"#)).unwrap();
    let host = backup_host("check-twice");
    let disk = host.path("/drive");
    let mut state = State::default();
    // Once damaged, then sound: the drive's hiccup
    host.write("/restic/check.sh", r#"[ -e "$d/seen" ] && exit 0; touch "$d/seen"; echo "repository contains errors" >&2; exit 1"#);
    check(&disk, &config, &mut state);
    assert!(state.damaged.is_none() && state.checked.is_some() && state.check_part == 1);
}

#[test]
fn a_copy_that_cannot_end_says_why() {
    let host = copy_host("problems");
    let problem = || crate::state().problem;
    // Other copies on the drive: no copy at all
    host.write(backup_files::REPOSITORY, &"0".repeat(64));
    assert_eq!(run(), 1);
    assert_eq!(problem(), Some(Problem::Other));
    assert!(restic_calls(&host, "backup").is_empty());
    host.write(backup_files::REPOSITORY, ID);
    // No room, even after the old copies went
    host.write("/free", "500");
    assert_eq!(run(), 1);
    assert_eq!(problem(), Some(Problem::Full));
    assert!(restic_calls(&host, "forget")[0].ends_with("--prune"));
    assert_eq!(restic_calls(&host, "prune").len(), 1);
    assert!(restic_calls(&host, "backup").is_empty());
    std::fs::remove_file(host.path("/free")).unwrap();
    // restic stops on a full drive, on Stop, or when the drive goes
    restic_answers(&host, "backup", "", 1);
    host.write("/restic/backup.err", "Fatal: no space left on device");
    assert_eq!(run(), 1);
    assert_eq!(problem(), Some(Problem::Full));
    host.write("/restic/backup.err", "Fatal: something else");
    assert_eq!(run(), 1);
    assert_eq!(problem(), Some(Problem::Failed));
    assert_eq!(restic_calls(&host, "backup").len(), 2);
    host.write(
        "/restic/backup.sh",
        r#"touch "$ROOT/run/sterenn-backup/stopping""#,
    );
    assert_eq!(run(), 1);
    assert_eq!(problem(), Some(Problem::Stopped));
    let device = format!("$ROOT/dev/disk/by-uuid/{DISK}");
    host.write("/restic/backup.sh", &format!(r#"rm -f "{device}""#));
    assert_eq!(run(), 1);
    assert_eq!(problem(), Some(Problem::Gone));
    host.write(&format!("/dev/disk/by-uuid/{DISK}"), "");
    // A file that could not be read: the copy of the rest was made
    std::fs::remove_file(host.path("/restic/backup.sh")).unwrap();
    restic_answers(&host, "backup", "", 3);
    assert_eq!(run(), 0);
    assert_eq!(problem(), None);
    // The drive does not mount
    host.program("mount", "exit 32");
    assert_eq!(run(), 1);
    assert_eq!(problem(), Some(Problem::Failed));
}

#[test]
fn no_copy_without_a_set_up_or_a_drive() {
    let host = backup_host("run-nothing");
    assert_eq!(run(), 0);
    host.write(backup_files::CONFIG, "damaged");
    assert_eq!(run(), 1);
    let host = copy_host("run-unplugged");
    std::fs::remove_file(host.path(&format!("/dev/disk/by-uuid/{DISK}"))).unwrap();
    assert_eq!(run(), 0);
    assert!(host.calls().iter().all(|call| !call.starts_with("restic ")));
}

#[test]
fn a_backup_without_a_computer_name_gets_one() {
    let host = copy_host("run-name");
    let mut config = crate::config().unwrap();
    config.computer = String::new();
    host.write(backup_files::CONFIG, &config.to_json().to_string());
    assert_eq!(run(), 0);
    assert_eq!(crate::config().unwrap().computer, "marie-pc_3f9a1c");
}

#[test]
fn old_copies_take_their_room_back_once_a_week() {
    let host = copy_host("forget");
    let config = crate::config().unwrap();
    let disk = host.path(MOUNTED);
    host.write(PRUNED, &(now() - 6 * 86_400).to_string());
    forget(&disk, &config, false);
    assert!(!restic_calls(&host, "forget")[0].ends_with("--prune"));
    forget(&disk, &config, true);
    assert!(restic_calls(&host, "forget")[1].ends_with("--prune"));
    let week_ago = (now() - 7 * 86_400).to_string();
    host.write(PRUNED, &week_ago);
    restic_answers(&host, "forget", "", 1);
    forget(&disk, &config, false);
    assert!(restic_calls(&host, "forget")[2].ends_with("--prune"));
    assert_eq!(
        std::fs::read_to_string(host.path(PRUNED)).unwrap(),
        week_ago
    );
    restic_answers(&host, "forget", "[]", 0);
    forget(&disk, &config, false);
    assert_ne!(
        std::fs::read_to_string(host.path(PRUNED)).unwrap(),
        week_ago
    );
    assert!(restic_calls(&host, "forget")[3].contains("--keep-daily 7"));
    // Noted by a clock that was ahead: not known, so again
    host.write(PRUNED, &(now() + 86_400).to_string());
    forget(&disk, &config, false);
    assert!(restic_calls(&host, "forget")[4].ends_with("--prune"));
}

#[test]
fn a_copy_made_while_the_clock_is_behind_stays() {
    let host = copy_host("late-clock");
    let made = r#"{"message_type":"summary","snapshot_id":"67a660de6bf4"}"#;
    restic_answers(&host, "backup", made, 0);
    let remove = |id: &str| format!(r#"[{{"remove":[{{"id":"{id}"}}]}},{{"remove":null}}]"#);
    let removals = || {
        let calls = restic_calls(&host, "forget");
        calls
            .iter()
            .filter(|call| !call.contains("--dry-run"))
            .count()
    };
    // The rules would take the copy just made: none goes
    restic_answers(&host, "forget", &remove("67a660de6bf4bef7a745"), 0);
    assert_eq!(run(), 0);
    assert_eq!(removals(), 0);
    // An answer that says nothing: none either
    restic_answers(&host, "forget", "", 1);
    assert_eq!(run(), 0);
    assert_eq!(removals(), 0);
    // Refused (a copy open in Files locks them): not said of the clock
    restic_answers(&host, "forget", "", 11);
    let (disk, config) = (host.path(MOUNTED), crate::config().unwrap());
    let made = ["67a660de6bf4".to_owned()];
    assert_eq!(would_lose(&disk, &config, &made), None);
    restic_answers(&host, "forget", &remove("67a660de6bf4bef7a745"), 0);
    assert_eq!(would_lose(&disk, &config, &made), Some(true));
    // An older one: as usual
    restic_answers(&host, "forget", &remove("2427687c9d31"), 0);
    assert_eq!(run(), 0);
    assert_eq!(removals(), 1);
}

#[test]
fn what_a_copy_cut_short_left_on_the_drive_is_freed() {
    let host = copy_host("left-behind");
    host.write("/free", "600000000");
    host.write("/restic/prune.sh", r#"echo 700000000000 > "$ROOT/free""#);
    assert_eq!(run(), 0);
    assert!(restic_calls(&host, "prune")[0].ends_with("prune --max-repack-size=300000000"));
    assert_eq!(restic_calls(&host, "backup").len(), 3);
    // Little room, but enough for a copy: the old copies alone go
    host.write("/free", "2000000000");
    assert_eq!(run(), 0);
    assert_eq!(restic_calls(&host, "prune").len(), 1);
}

#[test]
fn a_copy_cut_short_says_if_it_was_stopped() {
    let host = copy_host("ended");
    let copying = || {
        host.write(backup_files::COPYING, "");
        crate::save(&State {
            copying: true,
            ..State::default()
        });
    };
    copying();
    assert_eq!(ended(), 0);
    assert_eq!(crate::state().problem, Some(Problem::Failed));
    assert!(!host.exists(backup_files::COPYING));
    copying();
    host.write(STOPPING, "");
    assert_eq!(ended(), 0);
    assert_eq!(crate::state().problem, Some(Problem::Stopped));
    assert!(!host.exists(STOPPING));
    // The computer goes off: not someone who pressed Stop
    copying();
    host.program("systemctl", "echo stopping");
    assert_eq!(ended(), 0);
    assert_eq!(crate::state().problem, Some(Problem::Cut));
    // Not copying: where it stands is left alone
    crate::save(&State::default());
    host.program("systemctl", "echo running");
    host.write(&format!("{MOUNTED}/.mounted"), "");
    assert_eq!(ended(), 0);
    assert_eq!(crate::state(), State::default());
    assert!(!host.path(MOUNTED).join(".mounted").exists());
}

/// The Family folder is copied only when chosen. There must be room for
/// more than the floor. No time left is told before half a minute, nor
/// before anything was copied
#[test]
fn the_family_folder_room_and_time_left() {
    let host = copy_host("family-room");
    host.write("/var/home/Family/photo.jpg", "1234567");
    let mut config = crate::config().unwrap();
    assert!(parts(&config).iter().any(|part| part.who == FAMILY));
    config.family = false;
    assert!(!parts(&config).iter().any(|part| part.who == FAMILY));
    let disk = host.path(MOUNTED);
    host.write("/free", &backup_files::ROOM_FLOOR.to_string());
    assert_eq!(room(&disk, &config, 1), None);
    host.write("/free", &(backup_files::ROOM_FLOOR - 1).to_string());
    assert_eq!(room(&disk, &config, 1), Some(Problem::Full));
    assert_eq!(seconds_left(50, 100, 60), Some(60));
    assert_eq!(seconds_left(50, 100, 29), None);
    assert_eq!(seconds_left(0, 100, 60), None);
}
