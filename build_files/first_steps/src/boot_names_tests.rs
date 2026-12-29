use super::*;
use sterenn_core::host::Host;
use sterenn_core::i18n::speaking;

const MOUNTS: &str = "\
23 1 0:21 / /sysroot ro,relatime shared:1 - btrfs /dev/vda3 ro,subvol=/root
31 1 253:2 / /boot ro,relatime shared:2 - ext4 /dev/vda2 ro,seclabel
32 1 253:1 / /boot/efi rw,relatime shared:3 - vfat /dev/vda1 rw
";

/// The program, which waits for nobody
fn named_now() -> std::io::Result<()> {
    run(&Work::Names, 1)
}

fn without_now(option: &str) -> std::io::Result<()> {
    run(&Work::Without(option.to_owned()), 1)
}

/// A computer with these versions on its disk, the one that starts by
/// itself first: (image, version). Its entries have libostree's titles.
fn computer(name: &str, versions: &[(&str, &str)]) -> Host {
    let host = Host::new(name);
    i18n::init(&i18n::BOOT);
    // /boot is made writable only under the lock
    host.program(
        "mount",
        "[ \"$3\" != /boot ] || [ -e \"$ROOT/sysroot/ostree/lock\" ]",
    );
    host.write("/proc/self/mountinfo", MOUNTS);
    host.write("/sys/firmware/efi/fw_platform_size", "64\n");
    host.write("/boot/loader.1/entries/other.conf", "title Another\n");
    std::os::unix::fs::symlink("loader.1", host.path("/boot/loader")).unwrap();
    host.write("/sysroot/ostree/boot.1.1/default/c0/0/x", "");
    for (at, (image, version)) in versions.iter().enumerate() {
        let deploy = format!("/sysroot/ostree/deploy/default/deploy/{at}.0");
        host.write(
            &format!("{deploy}/usr/lib/os-release"),
            &format!("NAME=\"X\"\nIMAGE_ID=\"{image}\"\nIMAGE_VERSION=\"{version}\"\n"),
        );
        let link = host.path(&format!("/sysroot/ostree/boot.1.1/default/c{at}"));
        std::fs::create_dir_all(&link).unwrap();
        let link = link.join("7");
        std::os::unix::fs::symlink(format!("../../../deploy/default/deploy/{at}.0"), link).unwrap();
        host.write(&entry_path(versions.len() - at), &entry_text(at, versions));
    }
    std::os::unix::fs::symlink("boot.1.1", host.path("/sysroot/ostree/boot.1")).unwrap();
    host
}

fn entry_path(place: usize) -> String {
    format!("/boot/loader.1/entries/ostree-{place}.conf")
}

/// An entry as libostree writes it
fn entry_text(at: usize, versions: &[(&str, &str)]) -> String {
    let (place, version) = (versions.len() - at, versions[at].1);
    format!(
        "title Sterenn OS Polaris (F{version}) (ostree:{at})\nversion {place}\n\
         options rw quiet ostree=/ostree/boot.1/default/c{at}/7 rhgb\n\
         linux /boot/ostree/default-c{at}/vmlinuz\ninitrd /boot/ostree/default-c{at}/initramfs.img\n"
    )
}

/// The titles in the boot menu, the one that starts by itself first
fn titles(host: &Host, count: usize) -> Vec<String> {
    (1..=count)
        .rev()
        .map(|place| std::fs::read_to_string(host.path(&entry_path(place))).unwrap())
        .map(|text| field(&text, "title").unwrap().to_owned())
        .collect()
}

/// The titles once the entries of a computer with these versions are named
fn named(name: &str, versions: &[(&str, &str)]) -> Vec<String> {
    let host = computer(name, versions);
    speaking("en", named_now).unwrap();
    titles(&host, versions.len())
}

#[test]
fn every_text_has_its_translations() {
    let texts: Vec<&str> = [
        "Sterenn OS, current version of {} ({version})",
        "Sterenn OS, previous version of {} ({version})",
        "Sterenn OS, older version of {} ({version})",
        "Sterenn OS, newer version of {} ({version})",
    ]
    .into_iter()
    .chain(sterenn_core::days::TEXTS.iter().copied())
    .chain(sterenn_core::calendar::MONTHS)
    .collect();
    assert!(i18n::check(&i18n::BOOT, &texts));
}

#[test]
fn after_an_update() {
    let versions = [("sterenn", "45.20261227.2"), ("sterenn", "45.20261225.2")];
    let host = computer("names-update", &versions);
    speaking("fr", named_now).unwrap();
    assert_eq!(
        titles(&host, 2),
        [
            "Sterenn OS, version actuelle du 27 décembre (F45.20261227.2)",
            "Sterenn OS, version précédente du 25 décembre (F45.20261225.2)",
        ]
    );
    // Nothing else of an entry changes, nor the files that are not libostree's
    for (at, _) in versions.iter().enumerate() {
        let text = std::fs::read_to_string(host.path(&entry_path(2 - at))).unwrap();
        let rest = |text: &str| text.split_once('\n').unwrap().1.to_owned();
        assert_eq!(rest(&text), rest(&entry_text(at, &versions)));
    }
    let mut files: Vec<_> = std::fs::read_dir(host.path("/boot/loader/entries"))
        .unwrap()
        .map(|file| file.unwrap().file_name().into_string().unwrap())
        .collect();
    files.sort();
    assert_eq!(files, ["ostree-1.conf", "ostree-2.conf", "other.conf"]);
    // Whole on the disk before they are listed, listed before the earlier
    // ones go
    let entry = |place| format!("/boot/loader/entries/ostree-{place}.conf");
    assert_eq!(
        host.calls(),
        [
            "mount -o remount,bind,rw /sysroot".to_owned(),
            "lock".to_owned(),
            "mount -o remount,rw /boot".to_owned(),
            "settle Ext4".to_owned(),
            format!("exchange {0}.new {0}", entry(2)),
            format!("exchange {0}.new {0}", entry(1)),
            "settle Ext4".to_owned(),
        ]
    );
    assert!(!host.exists(LOCK));
    // The next start has nothing to write
    let before = host.calls().len();
    speaking("fr", named_now).unwrap();
    assert_eq!(host.calls().len(), before);
    // The system's language changed since
    speaking("en", named_now).unwrap();
    assert_eq!(
        titles(&host, 2),
        [
            "Sterenn OS, current version of December 27 (F45.20261227.2)",
            "Sterenn OS, previous version of December 25 (F45.20261225.2)",
        ]
    );
}

#[test]
fn the_name_says_which_version_is_which() {
    // Right after the install
    assert_eq!(
        named("names-one", &[("sterenn", "45.20261227.2")]),
        ["Sterenn OS, current version of December 27 (F45.20261227.2)"]
    );
    // Gone back: the version left is not called an earlier one
    assert_eq!(
        named(
            "names-back",
            &[("sterenn", "45.20261225.2"), ("sterenn", "45.20261227.2")]
        ),
        [
            "Sterenn OS, current version of December 25 (F45.20261225.2)",
            "Sterenn OS, newer version of December 27 (F45.20261227.2)",
        ]
    );
    // One kept on the disk by hand
    assert_eq!(
        named(
            "names-kept",
            &[
                ("sterenn", "45.20261225.2"),
                ("sterenn", "45.20261227.2"),
                ("sterenn", "45.20261225.1"),
                ("sterenn", "44.20261001"),
            ]
        ),
        [
            "Sterenn OS, current version of December 25 (F45.20261225.2)",
            "Sterenn OS, newer version of December 27 (F45.20261227.2)",
            "Sterenn OS, previous version of December 25 (F45.20261225.1)",
            "Sterenn OS, older version of October 1 (F44.20261001)",
        ]
    );
    // A test build
    assert_eq!(
        named(
            "names-test-build",
            &[
                ("sterenn", "45.20261225.2"),
                ("sterenn", "45.20261226-dev.abc1234")
            ]
        ),
        [
            "Sterenn OS, current version of December 25 (F45.20261225.2)",
            "Sterenn OS, newer version of December 26 (F45.20261226-dev.abc1234)",
        ]
    );
    // The other edition of the same version
    assert_eq!(
        named(
            "names-edition",
            &[
                ("sterenn-nvidia", "45.20261227.2"),
                ("sterenn", "45.20261227.2")
            ]
        ),
        [
            "Sterenn OS, current version of December 27 (F45.20261227.2)",
            "Sterenn OS, previous version of December 27 (F45.20261227.2)",
        ]
    );
}

#[test]
fn what_is_not_a_dated_version_of_ours_keeps_its_name() {
    // Another system between two of ours, and one without a date
    assert_eq!(
        named(
            "names-other",
            &[
                ("sterenn", "45.20261227.2"),
                ("other", "45.20261226.1"),
                ("sterenn", "45.abc1234"),
                ("sterenn", "45.20261225.2"),
            ]
        ),
        [
            "Sterenn OS, current version of December 27 (F45.20261227.2)",
            "Sterenn OS Polaris (F45.20261226.1) (ostree:1)",
            "Sterenn OS Polaris (F45.abc1234) (ostree:2)",
            "Sterenn OS, previous version of December 25 (F45.20261225.2)",
        ]
    );
    // Another system starts by itself: nothing is written
    let versions = [("other", "45.20261227.1"), ("sterenn", "45.20261225.2")];
    let host = computer("names-left", &versions);
    speaking("en", named_now).unwrap();
    assert!(host.calls().is_empty());
    // Its name only starts like ours
    let versions = [("sterennova", "45.20261227.1")];
    let host = computer("names-alike", &versions);
    speaking("en", named_now).unwrap();
    assert!(host.calls().is_empty());
}

/// The letters of each language on each kind of screen, and no name cut:
/// GRUB's menu shows 74 characters on the smallest screen
#[test]
fn every_name_can_be_read_in_every_language() {
    let host = Host::new("names-languages");
    i18n::init(&i18n::BOOT);
    let at = |version: String| Entry {
        path: host.path("/x"),
        text: String::new(),
        place: 0,
        version: Some(version),
    };
    let codes = i18n::LANGUAGES.iter().map(|language| language.code);
    for code in codes.chain(["en"]) {
        for (month, day) in (1..=12).flat_map(|month| (1..=31).map(move |day| (month, day))) {
            let entries = [
                at(format!("45.2026{month:02}{day:02}.10")),
                at(format!("45.2026{month:02}{day:02}.11")),
                at(format!("45.2026{month:02}{day:02}.9")),
                at(format!("45.2026{month:02}{day:02}.8")),
            ];
            let names = speaking(code, || names(&entries));
            let names: Vec<String> = names.into_iter().map(Option::unwrap).collect();
            for name in &names {
                assert!(!name.contains(['{', '}']), "{code}: {name}");
                assert!(name.starts_with("Sterenn OS, "), "{code}: {name}");
                assert!(name.contains(&format!("(F45.2026{month:02}{day:02}.")));
                let uefi = drawn(name, true);
                assert!(uefi.chars().all(|c| c <= '\u{ff}'), "{code}: {uefi}");
                let bios = drawn(name, false);
                assert!(bios.is_ascii(), "{code}: {bios}");
                assert!(bios.len() <= 74 && uefi.chars().count() <= 74, "{uefi}");
            }
            let kinds: std::collections::HashSet<_> = names
                .iter()
                .map(|name| name.rsplit_once('(').unwrap().0)
                .collect();
            assert_eq!(kinds.len(), 4, "{code}: {names:?}");
        }
    }
    let in_language = |code, version: &str, accents| {
        let name = speaking(code, || {
            names(&[at(version.to_owned())])[0].clone().unwrap()
        });
        drawn(&name, accents)
    };
    for (code, version, accents, name) in [
        ("fr", "45.20260801", true, "version actuelle du 1er août"),
        ("fr", "45.20260801", false, "version actuelle du 1er aout"),
        ("pt_BR", "45.20260301", true, "versão atual de 1º de março"),
        ("pt_BR", "45.20260301", false, "versao atual de 1o de marco"),
        (
            "it",
            "45.20261208",
            true,
            "versione attuale dell'8 dicembre",
        ),
        ("de", "45.20260302", true, "aktuelle Version vom 2. März"),
        ("de", "45.20260302", false, "aktuelle Version vom 2. Maerz"),
        ("pl", "45.20260927", true, "obecna wersja z 27 wrzesnia"),
    ] {
        let name = format!("Sterenn OS, {name} (F{version})");
        assert_eq!(in_language(code, version, accents), name);
    }
}

#[test]
fn a_computer_without_uefi_has_no_accents() {
    let host = computer("names-bios", &[("sterenn", "45.20261227.2")]);
    std::fs::remove_dir_all(host.path("/sys/firmware")).unwrap();
    speaking("fr", named_now).unwrap();
    assert_eq!(
        titles(&host, 1),
        ["Sterenn OS, version actuelle du 27 decembre (F45.20261227.2)"]
    );
}

/// Whatever fails, GRUB finds each entry whole, and nothing is left beside
/// once the disk is known to list the right one
#[test]
fn a_failure_leaves_every_entry_whole() {
    let versions = [("sterenn", "45.20261227.2"), ("sterenn", "45.20261225.2")];
    let was = [
        "Sterenn OS Polaris (F45.20261227.2) (ostree:0)",
        "Sterenn OS Polaris (F45.20261225.2) (ostree:1)",
    ];
    let now = [
        "Sterenn OS, current version of December 27 (F45.20261227.2)",
        "Sterenn OS, previous version of December 25 (F45.20261225.2)",
    ];
    let left = |host: &Host| {
        (1..=2)
            .filter(|place| host.exists(&format!("{}.new", entry_path(*place))))
            .count()
    };
    let second = "exchange /boot/loader/entries/ostree-1.conf";
    for (name, call, passes, titles_after, left_after) in [
        ("names-full", "settle", 0, [was[0], was[1]], 0),
        ("names-first", "exchange", 0, [was[0], was[1]], 0),
        // One is named, the other cannot be: the first gets its name back,
        // or keeps it when that fails too
        ("names-second", second, 0, [was[0], was[1]], 0),
        ("names-stuck", "exchange", 1, [now[0], was[1]], 0),
        // The disk may still list the earlier files: they stay
        ("names-unsettled", "settle", 1, [now[0], now[1]], 2),
    ] {
        let host = computer(name, &versions);
        host.refuse(call, passes);
        assert!(speaking("en", named_now).is_err(), "{name}");
        assert_eq!(titles(&host, 2), titles_after, "{name}");
        assert_eq!(left(&host), left_after, "{name}");
        // The next start finishes it
        host.refuse("nothing", 0);
        speaking("en", named_now).unwrap();
        assert_eq!(titles(&host, 2), now, "{name}");
    }
    // One of the two stays read-only
    for folder in ["/boot", "/sysroot"] {
        let host = computer("names-read-only", &versions);
        host.program("mount", &format!("[ \"$3\" != {folder} ]"));
        assert!(speaking("en", named_now).is_err());
        assert_eq!(titles(&host, 2), was);
        assert_eq!(left(&host), 0);
        assert!(!host.exists(LOCK));
    }
}

/// A version that cannot be read keeps every name: without it, another one
/// would take its place in the menu. One that is not there is another system's
#[test]
fn a_version_that_cannot_be_read_changes_no_name() {
    let versions = [("sterenn", "45.20261227.2"), ("sterenn", "45.20261225.2")];
    let host = computer("names-unreadable", &versions);
    let release = "/sysroot/ostree/deploy/default/deploy/0.0/usr/lib/os-release";
    std::fs::remove_file(host.path(release)).unwrap();
    std::fs::create_dir(host.path(release)).unwrap();
    let error = speaking("en", named_now).unwrap_err().to_string();
    assert!(error.contains("os-release: "), "{error}");
    assert_eq!(
        titles(&host, 2),
        [
            "Sterenn OS Polaris (F45.20261227.2) (ostree:0)",
            "Sterenn OS Polaris (F45.20261225.2) (ostree:1)",
        ]
    );
    let host = computer("names-no-release", &versions);
    let release = "/sysroot/ostree/deploy/default/deploy/1.0/usr/lib/os-release";
    std::fs::remove_file(host.path(release)).unwrap();
    speaking("en", named_now).unwrap();
    assert_eq!(
        titles(&host, 2),
        [
            "Sterenn OS, current version of December 27 (F45.20261227.2)",
            "Sterenn OS Polaris (F45.20261225.2) (ostree:1)",
        ]
    );
}

/// "Go back" at the same time: libostree makes a new set of entries and
/// removes the earlier one, after our first look at them. Its entries must
/// not get the texts of the earlier ones, whose folders are gone.
#[test]
fn what_libostree_wrote_meanwhile_is_named() {
    let versions = [("sterenn", "45.20261227.2"), ("sterenn", "45.20261225.2")];
    let host = computer("names-meanwhile", &versions);
    for (place, at) in [(2, 1), (1, 0)] {
        let text = entry_text(at, &versions)
            .replace("ostree/boot.1/", "ostree/boot.0/")
            .replace(
                &format!("version {}\n", 2 - at),
                &format!("version {place}\n"),
            );
        host.write(
            &format!("/boot/loader.0/entries/ostree-{place}.conf"),
            &text,
        );
    }
    std::os::unix::fs::symlink("boot.1.1", host.path("/sysroot/ostree/boot.0")).unwrap();
    let lock = held(&host);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            // (ours is the first call, the program's comes once it has looked)
            let asked = || host.calls().iter().filter(|call| *call == "lock").count();
            host::wait_for("the program asks for the lock", || asked() > 1);
            std::fs::remove_file(host.path("/boot/loader")).unwrap();
            std::os::unix::fs::symlink("loader.0", host.path("/boot/loader")).unwrap();
            std::fs::remove_dir_all(host.path("/boot/loader.1")).unwrap();
            std::fs::remove_file(host.path("/sysroot/ostree/boot.1")).unwrap();
            std::fs::remove_file(host.path(LOCK)).unwrap();
            drop(lock);
        });
        speaking("en", || run(&Work::Names, 600)).unwrap();
    });
    let entry = |place| {
        let path = host.path(&format!("/boot/loader/entries/ostree-{place}.conf"));
        std::fs::read_to_string(path).unwrap()
    };
    for (place, title, folder) in [
        (2, "current version of December 25 (F45.20261225.2)", "c1/7"),
        (1, "newer version of December 27 (F45.20261227.2)", "c0/7"),
    ] {
        let text = entry(place);
        assert!(text.starts_with(&format!("title Sterenn OS, {title}\n")));
        assert!(text.contains(&format!("ostree=/ostree/boot.0/default/{folder} ")));
    }
}

/// libostree's lock, held by another program
fn held(host: &Host) -> File {
    let file = File::create(host.path(LOCK)).unwrap();
    assert!(host::try_lock(&file).unwrap());
    file
}

#[test]
fn nothing_is_written_while_another_program_changes_the_versions() {
    let versions = [("sterenn", "45.20261227.2")];
    let host = computer("names-held", &versions);
    let file = held(&host);
    let error = speaking("en", || run(&Work::Names, 2)).unwrap_err();
    assert_eq!(
        error.to_string(),
        "another program is changing the versions"
    );
    assert_eq!(
        titles(&host, 1),
        ["Sterenn OS Polaris (F45.20261227.2) (ostree:0)"]
    );
    // (the lock is still the other program's)
    assert!(host.exists(LOCK));
    // It ends: its file goes first, then its lock
    let path = host.path(LOCK);
    let end = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(150));
        std::fs::remove_file(path).unwrap();
        drop(file);
    });
    speaking("en", || run(&Work::Names, 600)).unwrap();
    end.join().unwrap();
    assert_eq!(
        titles(&host, 1),
        ["Sterenn OS, current version of December 27 (F45.20261227.2)"]
    );
}

#[test]
fn the_lock_keeps_the_others_out_until_the_end() {
    let host = computer("names-lock", &[("sterenn", "45.20261227.2")]);
    let lock = Lock::take(1).unwrap();
    let path = host.path(LOCK);
    let open = || File::options().write(true).open(&path).unwrap();
    assert!(Lock::on(open(), &path).unwrap().is_none());
    // Opened before the end: its lock would keep nobody out
    let before = open();
    drop(lock);
    assert!(!host.exists(LOCK));
    // (a program that another test starts can keep it for a moment)
    host::wait_for("the lock is free", || host::try_lock(&before).unwrap());
    assert!(Lock::on(before, &path).unwrap().is_none());
    // One left by a power cut does not stop the names
    host.write(LOCK, "");
    speaking("en", named_now).unwrap();
    assert!(!host.exists(LOCK));
}

#[test]
fn only_on_a_file_system_known_to_settle() {
    let versions = [("sterenn", "45.20261227.2")];
    for (name, mounts, kind) in [
        (
            "names-btrfs",
            MOUNTS.replace("ext4", "btrfs"),
            Some("settle Btrfs"),
        ),
        ("names-xfs", MOUNTS.replace("ext4", "xfs"), None),
        (
            "names-unmounted",
            MOUNTS.replace("/ /boot ", "/ /mnt "),
            None,
        ),
        // Mounted again over the first one
        (
            "names-twice",
            format!("{MOUNTS}40 31 0:40 / /boot rw - tmpfs tmpfs rw\n"),
            None,
        ),
    ] {
        let host = computer(name, &versions);
        host.write("/proc/self/mountinfo", &mounts);
        assert_eq!(speaking("en", named_now).is_ok(), kind.is_some(), "{name}");
        match kind {
            Some(kind) => assert_eq!(host.calls()[3], kind),
            // (not even made writable)
            None => assert!(host.calls().is_empty(), "{name}"),
        }
    }
}

#[test]
fn without_a_boot_menu_of_libostree() {
    let host = Host::new("names-none");
    assert!(named_now().is_err());
    drop(host);
    let host = computer("names-empty", &[]);
    speaking("en", named_now).unwrap();
    assert!(host.calls().is_empty());
}

/// The entries' whole texts, the one that starts by itself first
fn texts(host: &Host, count: usize) -> Vec<String> {
    (1..=count)
        .rev()
        .map(|place| std::fs::read_to_string(host.path(&entry_path(place))).unwrap())
        .collect()
}

/// The version that runs, as its own files say
fn runs(host: &Host, version: &str) {
    host.write(
        "/usr/lib/os-release",
        &format!("IMAGE_ID=\"sterenn\"\nIMAGE_VERSION=\"{version}\"\n"),
    );
}

#[test]
fn an_option_leaves_the_version_that_runs_alone() {
    let versions = [("sterenn", "45.20261230"), ("sterenn", "45.20261227.2")];
    // After an update, then once a person went back: the version that runs is
    // not always the first one
    for (at, (_, version)) in versions.iter().enumerate() {
        let host = computer("without", &versions);
        runs(&host, version);
        let mut expected = texts(&host, 2);
        expected[at] = expected[at].replace("rw quiet ostree=", "rw ostree=");
        without_now("quiet").unwrap();
        assert_eq!(texts(&host, 2), expected);
        let entry = format!("/boot/loader/entries/ostree-{}.conf", 2 - at);
        assert_eq!(
            host.calls(),
            [
                "mount -o remount,bind,rw /sysroot".to_owned(),
                "lock".to_owned(),
                "mount -o remount,rw /boot".to_owned(),
                "settle Ext4".to_owned(),
                format!("exchange {entry}.new {entry}"),
                "settle Ext4".to_owned(),
            ]
        );
        assert!(!host.exists(LOCK));
        // The last one of the line, then what is no option of its own
        without_now("rhgb").unwrap();
        expected[at] = expected[at].replace("/7 rhgb\n", "/7\n");
        assert_eq!(texts(&host, 2), expected);
        let before = host.calls().len();
        for absent in ["quiet", "ostree", "r", ""] {
            without_now(absent).unwrap();
        }
        assert_eq!(texts(&host, 2), expected);
        assert_eq!(host.calls().len(), before);
    }
}

#[test]
fn no_option_leaves_when_the_version_that_runs_is_not_in_the_menu() {
    let versions = [("sterenn", "45.20261230"), ("other", "45.20261227.2")];
    let host = computer("without-other", &versions);
    let before = texts(&host, 2);
    // (its files say nothing, or it was erased from the menu)
    for unknown in [None, Some("45.20261225"), Some("45.20261227.2")] {
        if let Some(version) = unknown {
            runs(&host, version);
        }
        let error = without_now("quiet").unwrap_err();
        assert_eq!(
            error.to_string(),
            "it does not have the version that runs",
            "{unknown:?}"
        );
        assert_eq!(texts(&host, 2), before);
    }
}

#[test]
fn what_the_program_is_asked() {
    let asked = |words: &str| {
        let words = words.split_whitespace().map(str::to_owned);
        asked(words.collect::<Vec<_>>().into_iter())
    };
    assert!(matches!(asked(""), Some(Work::Names)));
    assert!(matches!(asked("--without quiet"), Some(Work::Without(option)) if option == "quiet"));
    for wrong in ["--without", "--with quiet", "--without quiet rhgb", "quiet"] {
        assert!(asked(wrong).is_none(), "{wrong}");
    }
}
