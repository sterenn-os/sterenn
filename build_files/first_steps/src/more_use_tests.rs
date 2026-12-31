// Control Center's pages about the computer and what is plugged in, used as
// a person does (use_check.rs)

use crate::use_check::{self, Person, gives, on_a_new_account};
use crate::{App, SIZE, i18n, tool_list::Tool, tools_start};

fn on(tool: Tool) -> Person<App> {
    let start = tools_start::Start {
        tool: Some(tool),
        then: None,
    };
    Person::opens(start, SIZE)
}

/// Whether the button is only there again once `before` no longer shows
fn comes_back_with(button: &str, before: &str, moments: &[Vec<String>]) -> bool {
    let shows = |texts: &Vec<String>, words: &str| texts.iter().any(|text| text == words);
    moments
        .iter()
        .skip_while(|texts| shows(texts, button))
        .all(|texts| !(shows(texts, button) && shows(texts, before)))
}

/// A disk for games and the one Windows runs from
const LSBLK: &str = r#"echo '{"blockdevices": [
    {"name": "sda", "type": "disk", "rm": false, "rota": true, "tran": "sata", "children": [
        {"name": "sda1", "type": "part", "fstype": "ext4", "label": "Games", "uuid": "games",
         "size": 1000000000000, "mountpoints": ["/var/mnt/Games"]},
        {"name": "sda2", "type": "part", "fstype": "ntfs", "label": "Old", "uuid": "old",
         "size": 500000000000, "mountpoints": [null]}]}]}'"#;

/// Two disks to open at startup: a file is open on one, and Windows runs
/// from the other
#[test]
fn other_disks_open_at_startup() {
    let test = "more::use_tests::other_disks_open_at_startup";
    on_a_new_account(test, |host| {
        i18n::init(&i18n::TOOLS);
        use_check::gives_all(host);
        gives(host, "id", "echo lea wheel");
        let open_by_hand = LSBLK.replace("/var/mnt/Games", "/run/media/lea/Games");
        gives(host, "lsblk", &open_by_hand);
        let mut lea = on(Tool::Disks);
        lea.sees("1 TB hard disk, Linux format (ext4). Good for a Steam library.");
        lea.clicks("Games");
        lea.clicks("Old");
        // (the password is not given, then it is)
        gives(host, "pkexec", "exit 126");
        lea.clicks("Apply");
        lea.sees("Apply");
        gives(host, "pkexec", "echo games busy; echo old windows");
        lea.clicks("Apply");
        lea.sees("“Other disks” did not work");
        lea.sees(concat!(
            "Games: a file on it is open. Close it, then try again.\n",
            "Old: Windows' own disk stays closed, so that nothing can harm it.",
        ));
        // The file is closed
        let fstab = "UUID=games /var/mnt/Games ext4 defaults,nofail,x-sterenn-disk 0 2\n";
        host.write("/fstab", fstab);
        gives(host, "pkexec", r#"mv "$ROOT/fstab" "$ROOT/etc/fstab""#);
        gives(host, "lsblk", LSBLK);
        lea.clicks("Try again");
        lea.sees("1 TB hard disk, Linux format (ext4). In Files and in /mnt/Games.");
        lea.sees("Apply");
        lea.sees("500 GB. Windows’ own disk: it stays closed, to keep it safe.");
        // Not any more
        host.write("/fstab", "");
        gives(host, "lsblk", &open_by_hand);
        lea.clicks("Games");
        let open = "1 TB hard disk, Linux format (ext4). In Files and in /mnt/Games.";
        let moments = lea.moments(|lea| {
            lea.clicks("Apply");
            lea.sees("1 TB hard disk, Linux format (ext4). Good for a Steam library.");
        });
        // (Apply comes back with the list as it is now)
        assert!(comes_back_with("Apply", open, &moments));
        let asked: Vec<String> = host
            .calls()
            .iter()
            .filter_map(|call| Some(call.split_once("helper disks ")?.1.to_owned()))
            .collect();
        let both = "games=on old=on";
        assert_eq!(asked, [both, both, "games=on", "games=off"]);
    });
}

/// A drawing tablet that Linux does not know
#[test]
fn a_tablet_gets_its_driver() {
    let test = "more::use_tests::a_tablet_gets_its_driver";
    on_a_new_account(test, |host| {
        i18n::init(&i18n::TOOLS);
        use_check::gives_all(host);
        gives(host, "id", "echo lea wheel");
        let mut lea = on(Tool::Tablet);
        lea.sees("No tablet plugged in");
        drop(lea);
        let usb = "/sys/bus/usb/devices/1-1";
        for (file, says) in [
            ("idVendor", "256c"),
            ("manufacturer", "HUION"),
            ("product", "Huion H640P"),
        ] {
            host.write(&format!("{usb}/{file}"), says);
        }
        let mut lea = on(Tool::Tablet);
        lea.sees("Huion H640P");
        lea.sees("Linux’s own driver does not know this tablet. OpenTabletDriver may.");
        gives(host, "ujust", "echo 'Could not resolve host' >&2; exit 1");
        lea.clicks("Install");
        lea.sees("“OpenTabletDriver” did not work");
        let app = "net.opentabletdriver.OpenTabletDriver";
        gives(
            host,
            "ujust",
            &format!(
                r#"case $1 in
                    install-*) echo {app} >"$ROOT/apps" ;;
                    remove-*) rm "$ROOT/apps" ;;
                esac"#
            ),
        );
        gives(host, "flatpak", r#"[ "$1" != list ] || cat "$ROOT/apps""#);
        lea.never_back("Install", |lea| {
            lea.clicks("Try again");
            lea.sees("OpenTabletDriver runs it, in every account.");
        });
        lea.never_back("Remove", |lea| {
            lea.clicks("Remove");
            lea.sees("Linux’s own driver does not know this tablet. OpenTabletDriver may.");
        });
    });
}

/// A disk that fills up: a clean up, the trash, then the apps removed by
/// mistake
#[test]
fn a_full_disk_is_tidied() {
    let test = "more::use_tests::a_full_disk_is_tidied";
    on_a_new_account(test, |host| {
        i18n::init(&i18n::TOOLS);
        use_check::gives_all(host);
        gives(host, "id", "echo lea wheel");
        let disk = |used: u64, free: u64| {
            let (used, free) = (used * 1_000_000_000, free * 1_000_000_000);
            gives(
                host,
                "df",
                &format!("echo size; echo 250000000000 {used} {free}"),
            );
        };
        disk(236, 14);
        gives(
            host,
            "flatpak",
            r#"case $1 in list) echo org.gnome.baobab; cat "$ROOT/apps" ;; install) echo org.gnome.Loupe >"$ROOT/apps" ;; esac"#,
        );
        let trash = crate::system::xdg("XDG_DATA_HOME", ".local/share").join("Trash/files");
        std::fs::create_dir_all(&trash).expect("a trash");
        std::fs::write(trash.join("film.mkv"), vec![0; 3_000_000]).expect("a film");
        let mut lea = on(Tool::Space);
        lea.sees("236\u{a0}GB used of 250\u{a0}GB");
        lea.sees("Almost full: 14.0\u{a0}GB free.");
        lea.clicks("See what takes space");
        lea.until(|_| {
            host.calls()
                .contains(&"flatpak run org.gnome.baobab".to_owned())
        });
        // (the password is not given, then no more room, then all goes well)
        gives(host, "sterenn-clean", "exit 126");
        lea.clicks("Clean up");
        lea.sees("Clean up");
        gives(
            host,
            "sterenn-clean",
            "echo 'No space left on device' >&2; exit 1",
        );
        lea.clicks("Clean up");
        lea.sees("“Clean up” did not work");
        disk(210, 40);
        gives(host, "sterenn-clean", "");
        let moments = lea.moments(|lea| {
            lea.clicks("Try again");
            lea.sees("40.0\u{a0}GB free");
        });
        let full = "Almost full: 14.0\u{a0}GB free.";
        assert!(comes_back_with("Clean up", full, &moments));

        lea.sees("3.0\u{a0}MB in the trash");
        lea.clicks("Empty");
        lea.sees("The files in it are deleted for good.");
        lea.clicks("Cancel");
        lea.sees("3.0\u{a0}MB in the trash");
        gives(host, "gio", &format!("rm '{}/film.mkv'", trash.display()));
        lea.clicks("Empty");
        lea.clicks("Empty");
        lea.sees("The trash is empty.");
        // Never by itself from now on, kept for the next time
        lea.clicks("Delete files that stayed in the trash for more than 30 days");
        lea.until(|_| !crate::housekeeping::trash_auto());
        assert!(crate::housekeeping::disk_warning());
        drop(lea);

        host.write(
            "/usr/share/flatpak/preinstall.d/sterenn.preinstall",
            "[Flatpak Preinstall org.gnome.Loupe]\n[Flatpak Preinstall org.gnome.baobab]\n",
        );
        let mut lea = on(Tool::Repair);
        lea.sees("One of them is missing. Put it back?");
        lea.presses_named("Repair");
        lea.sees("All of them are installed.");
        let install = "flatpak install --system --noninteractive -y flathub org.gnome.Loupe";
        assert!(host.calls().contains(&install.to_owned()));
        drop(lea);

        // The first start installs them once the internet is there: nothing to
        // repair any more, and the page follows
        gives(host, "flatpak", "echo org.gnome.baobab");
        let mut lea = on(Tool::Repair);
        lea.sees("One of them is missing. Put it back?");
        gives(host, "systemctl", "echo activating");
        lea.until(|lea| lea.shows("They come by themselves in a few minutes."));
        assert!(!lea.shows("Repair puts it back in one click."));
        let mut tom = use_check::Person::<App>::opens(tools_start::Start::default(), SIZE);
        tom.sees("Update");
        assert!(!tom.shows("An app that comes with Sterenn OS is missing"));
        gives(
            host,
            "flatpak",
            "printf 'org.gnome.Loupe\\norg.gnome.baobab\\n'",
        );
        gives(host, "systemctl", "echo active");
        lea.until(|lea| lea.shows("All of them are installed."));
    });
}

/// Léa closes the window while it cleans up. The cleaning goes on, and a
/// notification will tell its end
#[test]
fn a_window_closed_leaves_what_it_does() {
    let test = "more::use_tests::a_window_closed_leaves_what_it_does";
    on_a_new_account(test, |host| {
        i18n::init(&i18n::TOOLS);
        use_check::gives_all(host);
        gives(
            host,
            "sterenn-clean",
            r#"while [ -d "$ROOT" ] && [ ! -e "$ROOT/go" ]; do sleep 0.01; done"#,
        );
        let mut lea = on(Tool::Space);
        lea.clicks("Clean up");
        lea.sees("Cleaning up…");
        let left = lea.leaves_running(host);
        assert!(left.contains("\"title\":\"Clean up\""), "{left}");
        host.write("/go", "");
        // Nothing runs: nobody waits
        let before = host.calls().len();
        on(Tool::Space).closes();
        let after = host.calls().split_off(before);
        assert!(
            !after.iter().any(|call| call.starts_with("sterenn-notify")),
            "{after:?}"
        );
    });
}

/// Léa closes the window while her apps are installed: what nobody starts any
/// more then, or what did not work before, is what will be said
#[test]
fn a_list_left_is_not_told_as_done() {
    let test = "more::use_tests::a_list_left_is_not_told_as_done";
    on_a_new_account(test, |host| {
        use crate::apps::{DEVELOPMENT, GAMES};
        use crate::devtools::ToolKind;
        i18n::init(&i18n::TOOLS);
        use_check::gives_all(host);
        let waits = r#"case "$1" in install|uninstall)
            [ ! -e "$ROOT/fails" ] || { rm "$ROOT/fails"; exit 1; }
            while [ -d "$ROOT" ] && [ ! -e "$ROOT/go" ]; do sleep 0.01; done ;; esac"#;
        gives(host, "flatpak", waits);
        let theirs = crate::apps::CATEGORIES[GAMES].tools().position(|tool| {
            matches!(tool.kind, ToolKind::Flatpak(app) if crate::flatpaks::repo(app).is_some())
        });
        let theirs = theirs.expect("an app from its publisher");
        // An app to add and one to remove, or one that comes after it. The
        // first one that does not work, or a tool without Homebrew, then an app
        for (list, installed, chosen, more, failed) in [
            (GAMES, vec![0], vec![1], true, false),
            (GAMES, vec![], vec![1, theirs], true, false),
            (GAMES, vec![], vec![1], false, false),
            (GAMES, vec![], vec![1, theirs], false, true),
            (DEVELOPMENT, vec![], vec![0, 1], false, true),
        ] {
            let mut lea = on(Tool::Apps);
            lea.until(|lea| lea.window.app.more.state.is_some());
            let page = &mut lea.window.app.more;
            page.state.as_mut().unwrap().installed[list] = installed.into_iter().collect();
            page.chosen[list] = chosen.into_iter().collect();
            let before = host.calls().len();
            let fails = failed && list == GAMES;
            if fails {
                host.write("/fails", "");
            }
            lea.is_answered(crate::Message::More(super::Message::ListApply(list)));
            let installs = |call: &&String| call.starts_with("flatpak install");
            let installs = || host.calls()[before..].iter().filter(installs).count();
            lea.until(|_| installs() > usize::from(fails));
            let left = lea.leaves_running(host);
            assert!(left.contains(&format!("\"more\":{more}")), "{left}");
            assert_eq!(!left.contains("\"failed\":null"), failed, "{left}");
        }
        host.write("/go", "");
    });
}
