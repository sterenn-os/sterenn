// The tours and their windows, used as a person does (use_check.rs)

use super::*;
use cosmic::iced::keyboard::{Modifiers, key::Named};
use press_check::nothing_goes_wrong;

/// A laptop with all that the tours speak of: an NVIDIA card, a battery that
/// can stop at 80%, a firmware update, no network yet, and the pictures of
/// Sterenn OS
fn a_laptop(host: &sterenn_apps::host::Host) {
    i18n::init(&i18n::TOUR);
    let picture = |path: String, side: u32| {
        let file = host.write(&path, "");
        image::RgbImage::from_pixel(side, side, image::Rgb([79, 141, 255]))
            .save(file)
            .expect("a picture");
    };
    for name in ["sterenn-45-polaris", "sterenn-comet", "sterenn-aurora"] {
        picture(format!("{}/{name}.jpg", system::WALLPAPERS), 8);
        picture(format!("{}/{name}.jpg", system::THUMBNAILS), 8);
    }
    for name in ["comet", "rocket"] {
        picture(format!("{}/{name}.png", system::AVATARS), 8);
    }
    for (place, class, vendor, device) in [
        ("0000:01:00.0", "0x030000", "0x10de", "0x2786"),
        ("0000:02:00.0", "0x028000", "0x8086", "0x2725"),
    ] {
        host.write(&format!("/sys/bus/pci/devices/{place}/class"), class);
        host.write(&format!("/sys/bus/pci/devices/{place}/vendor"), vendor);
        host.write(&format!("/sys/bus/pci/devices/{place}/device"), device);
    }
    host.write("/etc/pki/akmods/certs/akmods-ublue.der", "");
    host.write(system::UPDATES_HELPER, "");
    host.write(PARENTAL, "");
    host.write(tour_live::INSTALLERS[0], "");
    host.write(
        "/proc/asound/cards",
        " 0 [PCH]: HDA-Intel - HDA Intel PCH\n",
    );
    host.write("/proc/meminfo", "MemTotal:       16000000 kB\n");
    use_check::gives(host, "nmcli", "echo none");
    use_check::gives(host, "mokutil", "echo 'SecureBoot enabled'");
    use_check::gives(
        host,
        "timeout",
        "shift; name=$1; shift; exec \"$ROOT/bin/$name\" \"$@\"",
    );
    use_check::gives(
        host,
        "fwupdmgr",
        r#"echo '{"Devices": [{"Name": "System Firmware", "Releases": [{}]}]}'"#,
    );
    use_check::gives(
        host,
        "lsblk",
        r#"echo '{"blockdevices": [{"name": "nvme0n1", "type": "disk", "size": 512000000000}]}'"#,
    );
    use_check::gives(
        host,
        "cosmic-randr",
        r#"[ "$1" = list ] || exec cat >"$ROOT/screens"
           echo 'output "eDP-1" enabled=#true {'
           echo '  position 0 0'
           echo '  scale 1.0'
           echo '  mode 2560 1440 60000 current=#true'
           echo '}'"#,
    );
    use_check::gives(
        host,
        "upower",
        "echo /org/freedesktop/UPower/devices/battery_BAT0",
    );
    use_check::gives(
        host,
        "busctl",
        r#"case "$*" in
             *FindUserById*) echo 'o "/org/freedesktop/Accounts/User1000"' ;;
             *IconFile) echo "s \"$ROOT/usr/share/pixmaps/faces/comet.png\"" ;;
             *PowerSupply | *ChargeThresholdSupported) echo b true ;;
             *ChargeThresholdEnabled) echo b false ;;
           esac"#,
    );
}

#[test]
fn the_first_steps_can_be_pressed() {
    nothing_goes_wrong::<App<FirstStepsTour>>(
        "use_tests::the_first_steps_can_be_pressed",
        TOUR_SIZE,
        a_laptop,
        || Mode::FirstSteps,
    );
}

/// The screens are slow to answer: the first page waits to say what they
/// allow, instead of showing another row for a moment
#[test]
fn the_screens_are_read_first() {
    use_check::on_a_new_account("use_tests::the_screens_are_read_first", |host| {
        use_check::gives_all(host);
        a_laptop(host);
        use_check::gives(
            host,
            "cosmic-randr",
            r#"while [ ! -e "$ROOT/read" ] && [ -d "$ROOT" ]; do sleep 0.02; done"#,
        );
        let mut lea = use_check::Person::<App<FirstStepsTour>>::opens(Mode::FirstSteps, TOUR_SIZE);
        lea.sees("Display");
        assert!(!lea.shows("Screen scale"));
        // (no screen is named: Large is not offered)
        host.write("/read", "");
        lea.sees("Screen scale");
    });
}

#[test]
fn the_live_tour_can_be_pressed() {
    nothing_goes_wrong::<App<LiveTour>>(
        "use_tests::the_live_tour_can_be_pressed",
        TOUR_SIZE,
        a_laptop,
        || Mode::Live,
    );
}

#[test]
fn the_language_screen_can_be_pressed() {
    nothing_goes_wrong::<live_start::LanguageScreen>(
        "use_tests::the_language_screen_can_be_pressed",
        live_start::WINDOW_SIZE,
        a_laptop,
        || true,
    );
}

#[test]
fn the_missions_can_be_pressed() {
    nothing_goes_wrong::<missions::Missions>(
        "use_tests::the_missions_can_be_pressed",
        missions::SIZE,
        a_laptop,
        || (),
    );
}

/// A child's seven missions, each one done, from the notification to the
/// last star
#[test]
fn the_little_bear_is_complete() {
    use_check::on_a_new_account("use_tests::the_little_bear_is_complete", |host| {
        a_laptop(host);
        host.write("/etc/group", "wheel:x:10:marie\n");
        use_check::gives(host, "id", "echo lea");
        let rules = sterenn_apps::parental_rules::Rules::default();
        host.write("/var/lib/sterenn/parental-rules/lea.json", &rules.to_json());
        let launcher = "applications/io.github.sterenn_os.Missions.desktop";
        host.write(&format!("/usr/share/{launcher}"), "NoDisplay=true\n");
        // Told once, and the notification opens the window
        use_check::gives(host, "notify-send", "echo open");
        use_check::gives(host, "systemd-run", "");
        for _ in 0..2 {
            missions::command_line(&["--missions-login".to_owned()]);
        }
        let calls = host.calls();
        let told = |call: &&String| call.starts_with("notify-send ");
        assert_eq!(calls.iter().filter(told).count(), 1);
        assert!(
            calls
                .iter()
                .any(|call| call.ends_with("sterenn-tour --missions"))
        );
        let home = crate::system::home();
        assert!(home.join(".local/share").join(launcher).exists());

        let mut lea = use_check::Person::<missions::Missions>::opens((), missions::SIZE);
        lea.sees("7 missions to feel at home. Each one lights a star.");
        lea.clicks("Continue");
        let lit = |lea: &mut use_check::Person<missions::Missions>, star: &str, left: usize| {
            // (back in the window: it looks at once)
            lea.is_answered(missions::Message::Tick);
            lea.sees(&format!(
                "Mission completed. {star} now shines on your sky map. {left} more to reach Polaris."
            ));
            lea.clicks("Next mission");
        };
        lea.sees("Choose your profile picture");
        host.write("/var/lib/AccountsService/icons/lea", "a cat");
        lit(&mut lea, "Kochab", 6);
        lea.sees("Change your wallpaper");
        crate::system::set_wallpaper(std::path::Path::new("/a.jpg")).expect("a wallpaper");
        lit(&mut lea, "Pherkad", 5);
        lea.sees("Take a screenshot");
        std::fs::create_dir_all(home.join("Pictures")).expect("Pictures");
        std::fs::write(home.join("Pictures/Screenshot_1.png"), "").expect("a screenshot");
        lit(&mut lea, "The 3rd star of the Little Bear", 4);
        lea.sees("Rename a file");
        let folder = home.join("Documents/Missions");
        let saturn = folder.join("Saturn.png");
        std::fs::rename(folder.join("mystery-planet.png"), &saturn).expect("the planet");
        lit(&mut lea, "The 4th star of the Little Bear", 3);
        lea.sees("Put a file in a folder");
        std::fs::create_dir(folder.join("Planets")).expect("a folder");
        std::fs::rename(&saturn, folder.join("Planets/Saturn.png")).expect("the planet");
        lit(&mut lea, "The 5th star of the Little Bear", 2);
        lea.sees("Rescue a file from the trash");
        let (comet, trash) = (
            folder.join("comet.png"),
            home.join(".local/share/Trash/files"),
        );
        std::fs::create_dir_all(&trash).expect("the trash");
        std::fs::rename(&comet, trash.join("comet.png")).expect("the comet");
        let state = home.join(sterenn_apps::missions_progress::STATE);
        lea.is_answered(missions::Message::Tick);
        lea.until(|_| std::fs::read_to_string(&state).is_ok_and(|kept| kept.contains("trashed")));
        std::fs::rename(trash.join("comet.png"), &comet).expect("the comet");
        lit(&mut lea, "Yildun", 1);
        lea.sees("Lock your session");
        use_check::gives(host, "loginctl", "echo yes");
        lea.is_answered(missions::Message::Tick);
        lea.sees(
            "Mission completed. Polaris now shines on your sky map. The Little Bear is complete.",
        );
        lea.clicks("Close");
        lea.presses(Named::Escape);
        lea.sees(
            "The Little Bear is complete. Polaris, at the tip of its tail, always shows north.",
        );
    });
}

#[test]
fn the_small_windows_can_be_pressed() {
    nothing_goes_wrong::<App<BelongingsDialog>>(
        "use_tests::the_small_windows_can_be_pressed",
        BELONGINGS_SIZE,
        a_laptop,
        || Mode::Belongings,
    );
}

/// Thunderbird is asked for while the first apps still install: the card says
/// that it comes. There and broken: a problem to report
#[test]
fn an_app_that_still_installs_comes_by_itself() {
    let test = "use_tests::an_app_that_still_installs_comes_by_itself";
    use_check::on_a_new_account(test, |host| {
        use_check::gives_all(host);
        a_laptop(host);
        use_check::gives(host, "flatpak", "echo 'nicht installiert' >&2; exit 1");
        host.write(
            "/usr/share/flatpak/preinstall.d/sterenn.preinstall",
            "[Flatpak Preinstall org.mozilla.thunderbird]\n",
        );
        let mut lea =
            use_check::Person::<App<BelongingsDialog>>::opens(Mode::Belongings, BELONGINGS_SIZE);
        lea.clicks("Open Thunderbird");
        lea.sees("This app is not installed yet. On a new computer, it comes by itself in a few minutes, once online. Otherwise, Repair in Control Center puts it back.");
        assert!(!lea.shows("Report the problem"));
        lea.clicks("Close");

        host.write("/var/lib/flatpak/app/org.mozilla.thunderbird/current", "");
        // (Flatseal does not come with this system)
        for app in ["Open Thunderbird", "Open Flatseal"] {
            lea.clicks(app);
            lea.sees("Something unexpected went wrong. Nothing was changed.");
            lea.sees("Report the problem");
            lea.clicks("Close");
        }
    });
}

#[test]
fn the_shortcuts_can_be_pressed() {
    nothing_goes_wrong::<App<ShortcutsApp>>(
        "use_tests::the_shortcuts_can_be_pressed",
        SHORTCUTS_SIZE,
        a_laptop,
        || Mode::Shortcuts,
    );
}

/// From the first page to the last, as someone who comes from Windows: the
/// computer looks as they like and has what it needs. The tour does not come
/// back after it
#[test]
fn the_first_steps_end() {
    use_check::on_a_new_account("use_tests::the_first_steps_end", |host| {
        use_check::gives_all(host);
        a_laptop(host);
        system::tour_write(PENDING, "");
        let first_boot = "/usr/share/flatpak/preinstall.d/sterenn.preinstall";
        host.write(first_boot, "[Flatpak Preinstall org.gnome.Loupe]\n");
        let mut lea = use_check::Person::<App<FirstStepsTour>>::opens(Mode::FirstSteps, TOUR_SIZE);
        lea.clicks("Windows");
        let mut titles = Vec::new();
        while !lea.shows("Get started") {
            titles.push(lea.texts().swap_remove(0));
            assert!(titles.len() < 20, "no last page: {titles:?}");
            if lea.shows("Layout") {
                lea.clicks("Light");
                assert!(!system::is_dark());
                lea.presses_named("Bar at the bottom");
                assert!(layout::bottom_bar());
                lea.clicks("Wallpaper: comet");
                let comet = system::current_wallpaper().expect("a wallpaper");
                assert!(comet.ends_with("sterenn-comet.jpg"), "{comet:?}");
                lea.sees("Your picture: comet, current choice");
                lea.clicks("Your picture: rocket");
                let asked = |call: &String| call.contains("SetIconFile") && call.contains("rocket");
                lea.until(|_| host.calls().iter().any(asked));
                lea.sees("Your picture: rocket, current choice");
            }
            lea.clicks("Next");
        }
        assert!(titles.contains(&"Your bearings from Windows".to_owned()));

        // What this computer needs, in one row until it is asked for
        lea.sees("3 things to look at on this computer");
        // (NVIDIA's driver has its own row, always in sight)
        lea.sees("NVIDIA’s own driver is available");
        assert!(!lea.shows("System Firmware"));
        lea.clicks("Show");
        lea.sees("No internet connection");
        lea.sees("System Firmware");
        lea.clicks("Take care of the battery");
        let capped = |call: &String| call.ends_with("EnableChargeThreshold b true");
        lea.until(|_| host.calls().iter().any(capped));
        // The NVIDIA edition: the password not given, then an error, then done
        use_check::gives(host, "pkexec", "exit 126");
        lea.clicks("Install");
        lea.until(|_| host.calls().iter().any(|call| call.starts_with("pkexec ")));
        lea.sees("Install");
        use_check::gives(host, "pkexec", "echo 'No space left on device' >&2; exit 1");
        lea.clicks("Install");
        lea.sees("Try again");
        use_check::gives(host, "pkexec", "");
        lea.clicks("Try again");
        lea.until(|lea| !lea.shows("Install"));
        lea.sees("Show the steps");
        // The Wi-Fi chosen meanwhile: the row goes, and the first-boot apps
        // show once they come, a moment later
        let looked = |host: &crate::host::Host| {
            let looks = |call: &&String| call.starts_with("systemctl is-active");
            host.calls().iter().filter(looks).count()
        };
        // (offline, the end of what was installing is seen too)
        lea.window.app.preinstall_running = true;
        lea.until(|lea| lea.window.app.preinstall_progress().is_none());
        lea.is_answered(Message::Online(None));
        lea.sees("No internet connection");
        let before = looked(host);
        use_check::gives(host, "nmcli", "echo full");
        lea.until(|lea| !lea.shows("No internet connection"));
        lea.until(|_| looked(host) > before);
        use_check::gives(host, "systemctl", "echo activating");
        lea.until(|lea| lea.window.app.preinstall_progress() == Some((0, 1)));

        lea.clicks("Get started");
        assert!(lea.left());
        assert_eq!(system::tour_read(PENDING), None);
    });
}

/// A standard account is not offered NVIDIA's driver, which it cannot install
#[test]
fn a_standard_account_installs_no_driver() {
    let test = "use_tests::a_standard_account_installs_no_driver";
    use_check::on_a_new_account(test, |host| {
        use_check::gives_all(host);
        a_laptop(host);
        use_check::gives(host, "id", "echo tom");
        let mut tom = use_check::Person::<App<FirstStepsTour>>::opens(Mode::FirstSteps, TOUR_SIZE);
        while tom.shows("Next") {
            tom.clicks("Next");
        }
        tom.sees("3 things to look at on this computer");
        assert!(!tom.shows("NVIDIA’s own driver is available"));
    });
}

/// Something did not work: Escape and Alt+Left close what says so, on the
/// page where it happened
#[test]
fn a_page_stays_under_what_did_not_work() {
    let test = "use_tests::a_page_stays_under_what_did_not_work";
    use_check::on_a_new_account(test, |host| {
        use_check::gives_all(host);
        a_laptop(host);
        let mut lea = use_check::Person::<App<FirstStepsTour>>::opens(Mode::FirstSteps, TOUR_SIZE);
        lea.clicks("Windows");
        lea.clicks("Next");
        let page = lea.window.app.page_i;
        for back in [Modifiers::empty(), Modifiers::ALT] {
            let failure = failure::local("No space left on device");
            let failed = Failed::new("Dark", failure, Message::Turn(1));
            lea.is_answered(Message::Failed(Box::new(failed)));
            lea.sees("“Dark” did not work");
            lea.presses_with(Modifiers::ALT, Named::ArrowRight);
            lea.sees("“Dark” did not work");
            match back {
                Modifiers::ALT => lea.presses_with(back, Named::ArrowLeft),
                _ => lea.presses(Named::Escape),
            }
            assert!(!lea.shows("“Dark” did not work"));
            assert_eq!(lea.window.app.page_i, page);
        }
    });
}

/// Someone who double-clicks everything, as on their old computer: the first
/// choice stays, and no page is missed. Someone quick goes as fast as they
/// like, back too
#[test]
fn a_double_click_turns_one_page() {
    let test = "use_tests::a_double_click_turns_one_page";
    use_check::on_a_new_account(test, |host| {
        use_check::gives_all(host);
        a_laptop(host);
        let mut lea = use_check::Person::<App<FirstStepsTour>>::opens(Mode::FirstSteps, TOUR_SIZE);
        let pages = lea.window.app.pages.len();
        lea.clicking = use_check::Clicking::TwiceAtOnce;
        lea.clicks("Windows");
        assert_eq!(system::tour_read("tour-origin").as_deref(), Some("windows"));
        let turned = |lea: &use_check::Person<App<FirstStepsTour>>| lea.window.app.page_i;
        while !lea.shows("Get started") {
            let before = turned(&lea);
            lea.clicks("Next");
            assert_eq!(turned(&lea), before + 1, "of {pages}");
        }
        lea.clicks("Back");
        assert!(lea.shows("Next"));
        let last = turned(&lea);
        let (back, next) = (lea.sees("Back").at.center(), lea.sees("Next").at.center());
        lea.clicks_fast(&[back; 3], 250);
        assert_eq!(turned(&lea), last - 3);
        lea.clicks_fast(&[next, back], 300);
        assert_eq!(turned(&lea), last - 3);
        for _ in 0..3 {
            lea.presses(Named::Enter);
        }
        assert_eq!(turned(&lea), last);
        // Held down, Enter turns one page
        lea.clicking = use_check::Clicking::Once;
        lea.clicks("Back");
        lea.holds_enter();
        assert_eq!(turned(&lea), last);
        // Later, a click on the chosen card still takes the choice back
        let mut lea = use_check::Person::<App<FirstStepsTour>>::opens(Mode::FirstSteps, TOUR_SIZE);
        lea.clicks("Windows");
        assert_eq!(system::tour_read("tour-origin").as_deref(), Some(""));
    });
}

/// The language screen: a double click in the list of keyboards does not
/// choose the language that is behind it, and Enter answers each dialog
#[test]
fn a_language_and_a_keyboard_are_chosen() {
    let test = "use_tests::a_language_and_a_keyboard_are_chosen";
    use_check::on_a_new_account(test, |host| {
        use_check::gives_all(host);
        a_laptop(host);
        let mut lea =
            use_check::Person::<live_start::LanguageScreen>::opens(true, live_start::WINDOW_SIZE);
        lea.clicking = use_check::Clicking::TwiceAtOnce;
        lea.clicks("Deutsch");
        lea.clicks_in("Tastatur", "Deutsch");
        lea.clicks("Deutsch (Schweiz)");
        lea.sees("Weiter");
        lea.sees("Deutsch (Schweiz)");
        // Enter goes on, then answers the question that comes
        lea.presses(Named::Enter);
        lea.sees("Neu starten");
        lea.presses(Named::Enter);
        let restarted = |call: &String| call.starts_with("pkexec ");
        lea.until(|_| host.calls().iter().any(restarted));
        // On the first screen of the live system, it closes the dialog too
        let mut lea =
            use_check::Person::<live_start::LanguageScreen>::opens(false, live_start::WINDOW_SIZE);
        assert!(lea.whole_screen);
        lea.clicks("Accessibility");
        lea.clicks("Screen reader");
        lea.until(|_| host.calls().iter().any(|call| call.starts_with("orca")));
        lea.presses(Named::Enter);
        assert!(!lea.shows("Screen reader"));
        // The country, found a moment later, picks the language
        host.write(live_locale::COUNTRY, "DE\n");
        lea.sees("Weiter");
        // Bigger text that the screen refuses says so, there too
        let randr = host.path("/bin/cosmic-randr");
        let screens = std::fs::read_to_string(&randr).expect("the screens");
        lea.clicks("Barrierefreiheit");
        use_check::gives(host, "cosmic-randr", "echo 'No such mode' >&2; exit 1");
        lea.clicks("Groß");
        lea.sees("Erneut versuchen");
        std::fs::write(&randr, screens).expect("the screens");
        lea.clicks("Erneut versuchen");
        lea.until(|lea| !lea.shows("Erneut versuchen"));
        lea.until(|_| std::fs::exists(host.path("/screens")).unwrap_or_default());
        lea.presses(Named::Enter);
        lea.clicks("Weiter");
        assert!(lea.left());
    });
}

/// Large asked twice at once (a double click): one step bigger, not two
#[test]
fn a_double_click_on_large_is_one_step() {
    let test = "use_tests::a_double_click_on_large_is_one_step";
    use_check::on_a_new_account(test, |host| {
        use_check::gives_all(host);
        a_laptop(host);
        let asks = || std::thread::spawn(|| display_size::set(true));
        for asked in [asks(), asks()] {
            assert_eq!(asked.join().expect("an answer"), Ok(()));
        }
        let applies = |call: &&String| {
            call.starts_with("cosmic-randr ") && !call.starts_with("cosmic-randr list")
        };
        assert_eq!(host.calls().iter().filter(applies).count(), 1);
    });
}

/// The language screen: a keyboard, a language or a screen reader that the
/// session does not take says so, and nothing restarts
#[test]
fn a_language_that_is_not_kept_says_so() {
    let test = "use_tests::a_language_that_is_not_kept_says_so";
    use_check::on_a_new_account(test, |host| {
        use_check::gives_all(host);
        a_laptop(host);
        // (a folder in the place of the file being written)
        let refused = |file: &str| {
            let file = system::config_dir().join(file);
            std::fs::create_dir_all(&file).expect("a folder in the way");
            file
        };
        let keyboard = refused("cosmic/com.system76.CosmicComp/.xkb_config.tmp");
        let language = refused(&format!("sterenn/.{}.tmp", live_locale::CHOSEN));
        let mut lea =
            use_check::Person::<live_start::LanguageScreen>::opens(true, live_start::WINDOW_SIZE);
        lea.clicks("Deutsch");
        lea.sees("Erneut versuchen");
        std::fs::remove_dir(keyboard).expect("the way is free");
        lea.clicks("Erneut versuchen");
        lea.until(|lea| !lea.shows("Erneut versuchen"));
        assert!(system::cosmic_read("com.system76.CosmicComp", "xkb_config").is_some());
        lea.clicks("Weiter");
        lea.clicks("Neu starten");
        lea.sees("Erneut versuchen");
        assert!(!host.calls().iter().any(|call| call.starts_with("pkexec ")));
        std::fs::remove_dir(language).expect("the way is free");
        lea.clicks("Erneut versuchen");
        lea.until(|_| host.calls().iter().any(|call| call.starts_with("pkexec ")));
        // The first screen of the live system: no screen reader there
        let mut lea =
            use_check::Person::<live_start::LanguageScreen>::opens(false, live_start::WINDOW_SIZE);
        lea.clicks("Accessibility");
        std::fs::remove_file(host.path("/bin/orca")).expect("the screen reader");
        lea.clicks("Screen reader");
        lea.sees("Try again");
        use_check::gives(host, "orca", "");
        lea.clicks("Try again");
        lea.until(|_| host.calls().iter().any(|call| call.starts_with("orca")));
        assert!(!lea.shows("Try again"));
    });
}

/// Someone who tries Sterenn OS from a USB stick: the computer is checked,
/// then the installer opens in the tour's place
#[test]
fn the_live_tour_opens_the_installer() {
    let test = "use_tests::the_live_tour_opens_the_installer";
    use_check::on_a_new_account(test, |host| {
        use_check::gives_all(host);
        a_laptop(host);
        host.write("/usr/share/sounds/freedesktop/stereo/bell.oga", "");
        use_check::gives(host, "pw-play", "");
        let mut lea = use_check::Person::<App<LiveTour>>::opens(Mode::Live, TOUR_SIZE);
        lea.clicks("Large");
        let bigger = |_: &mut _| std::fs::exists(host.path("/screens")).unwrap_or_default();
        lea.until(bigger);
        lea.clicks("Next");
        lea.sees("Wi-Fi");
        lea.clicks("Test the sound");
        lea.until(|_| host.calls().iter().any(|call| call.starts_with("pw-play ")));
        lea.clicks("Copy the report");
        while !lea.shows("Installation guide") {
            if lea.shows("Turn on") {
                lea.clicks("Turn on");
                lea.sees("Turn off");
                assert!(system::tiling());
            }
            lea.clicks("Next");
        }
        lea.clicks("Install Sterenn OS");
        lea.until(|lea| lea.left());
        let installer = |call: &String| call.starts_with("gio launch ");
        assert!(host.calls().iter().any(installer));
    });
}

/// A program downloaded for Windows: an app of the same name to look for,
/// or Bottles, which the computer has
#[test]
fn a_windows_program_is_opened() {
    let test = "use_tests::a_windows_program_is_opened";
    use_check::on_a_new_account(test, |host| {
        use_check::gives_all(host);
        a_laptop(host);
        use_check::gives(
            host,
            "flatpak",
            "[ \"$1\" = run ] || echo com.usebottles.bottles",
        );
        let file = || Mode::Open("/home/lea/Downloads/SpotifySetup.exe".into());
        let mut lea = use_check::Person::<App<OpenDialog>>::opens(file(), OPEN_SIZE);
        lea.sees("“SpotifySetup.exe” does not install here");
        lea.clicks("Open with Bottles");
        lea.until(|lea| lea.left());
        let mut lea = use_check::Person::<App<OpenDialog>>::opens(file(), OPEN_SIZE);
        lea.clicks("Search for “spotify” in COSMIC Store");
        lea.until(|lea| lea.left());
        let calls = host.calls();
        for call in [
            "flatpak run com.usebottles.bottles /home/lea/Downloads/SpotifySetup.exe",
            "cosmic-store spotify",
        ] {
            assert!(calls.iter().any(|said| said == call), "{calls:#?}");
        }
    });
}
