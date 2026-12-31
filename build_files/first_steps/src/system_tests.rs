// What the tour reads from the system and changes in it: settings files,
// wallpapers, avatars, accounts, apps and the computer, against a stand-in
// for the system.

use super::*;
use crate::host::Host;
use cosmic::cosmic_config::ConfigGet;
use std::time::Duration;

#[test]
fn names_an_administrator_by_first_name() {
    assert_eq!(
        first_name("marie:x:1000:1000:Marie Dupont:/home/marie:/bin/bash"),
        Some("Marie")
    );
    assert_eq!(
        first_name("paul:x:1001:1001:Paul,,,:/home/paul:/bin/bash"),
        Some("Paul")
    );
    assert_eq!(first_name("admin:x:1002:1002::/home/admin:/bin/bash"), None);
    assert_eq!(first_name(""), None);
}

/// COSMIC's settings service tells the theme to the apps at each change it
/// hears of: one for the setting, none for a file on the side
#[test]
fn cosmic_hears_of_the_new_theme_once() {
    let host = Host::new("theme-heard");
    host.set_env("XDG_CONFIG_HOME", &host.path("/settings").to_string_lossy());
    set_dark(false).unwrap();
    let mode = "com.system76.CosmicTheme.Mode";
    let settings = host.path("/settings");
    let config = cosmic::cosmic_config::Config::with_custom_path(mode, 1, settings).unwrap();
    let (tells, hears) = std::sync::mpsc::channel();
    let watcher = config.watch(move |config, keys| {
        let _ = tells.send((keys.to_vec(), config.get::<bool>("is_dark").ok()));
    });
    let _watcher = watcher.unwrap();
    set_dark(true).unwrap();
    let within = Duration::from_secs(1);
    let heard: Vec<_> = std::iter::from_fn(|| hears.recv_timeout(within).ok()).collect();
    assert_eq!(heard, [(vec!["is_dark".to_owned()], Some(true))]);
}

#[test]
fn knows_the_first_steps_tour_by_its_command_line() {
    assert!(is_tour(b"/usr/libexec/sterenn-tour\0"));
    assert!(is_tour(b"/usr/libexec/sterenn-tour\0--first-login\0"));
    assert!(!is_tour(b"/usr/libexec/sterenn-tour\0--missions\0"));
    assert!(!is_tour(
        b"/usr/libexec/sterenn-tour\0--first-login\0--missions\0"
    ));
    assert!(!is_tour(b"/usr/libexec/sterenn-tools\0"));
    assert!(!is_tour(b""));
}

#[test]
fn tour_offers_the_newest_release_wallpaper_first() {
    let pair = |name: &str| {
        (
            PathBuf::from(format!("/bg/{name}")),
            PathBuf::from(format!("/th/{name}")),
        )
    };
    let found = [
        "sterenn-supernova.jpg",
        "sterenn-46-arcturus.jpg",
        "sterenn-aurora.jpg",
        "sterenn-45-polaris.jpg",
    ]
    .map(pair)
    .to_vec();
    let names: Vec<PathBuf> = tour_wallpapers(found)
        .into_iter()
        .map(|(wallpaper, _)| wallpaper)
        .collect();
    assert_eq!(
        names,
        [
            "/bg/sterenn-46-arcturus.jpg",
            "/bg/sterenn-aurora.jpg",
            "/bg/sterenn-supernova.jpg"
        ]
        .map(PathBuf::from)
    );
    assert!(release_wallpaper(Path::new("/bg/sterenn-45-polaris.jpg")));
    assert!(!release_wallpaper(Path::new("/bg/sterenn-star-trails.jpg")));
    assert_eq!(
        crate::style::image_name(Path::new("/bg/sterenn-45-polaris.jpg")),
        "polaris"
    );
}

#[test]
fn wallpaper_entry() {
    let entry = "(\n    output: \"all\",\n    source: Path(\"/a/b.jpg\"),\n    new_field: 3,\n)";
    assert_eq!(
        with_source(entry, "Path(\"/c d.jpg\")").as_deref(),
        Some("(\n    output: \"all\",\n    source: Path(\"/c d.jpg\"),\n    new_field: 3,\n)")
    );
    assert_eq!(
        with_source("(source: Color(Single([0.0, 0.0, 0.0])))", "x"),
        None
    );
    assert_eq!(with_source("(output: \"all\")", "x"), None);
    assert!(
        with_source(
            "(source: Path(\"/q\\\"uote.jpg\"), x: 1)",
            "Path(\"/n.jpg\")"
        )
        .is_some_and(|e| e == "(source: Path(\"/n.jpg\"), x: 1)")
    );
}

#[test]
fn lists_the_apps_of_the_first_boot() {
    let dir = std::env::temp_dir().join(format!("sterenn-preinstall-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    assert!(preinstall_in(&dir).is_empty());
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("sterenn.preinstall"),
        "[Flatpak Preinstall org.mozilla.firefox]\nBranch=stable\nIsRuntime=false\n\n\
         # A theme for older apps: not an app the person waits for\n\
         [Flatpak Preinstall org.gtk.Gtk3theme.adw-gtk3-dark]\nIsRuntime=true\n\n\
         \t[Flatpak Preinstall com.github.tchx84.Flatseal]  \n\
         [Flatpak Preinstall]\n[Other org.example.App]\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("more.preinstall"),
        "[Flatpak Preinstall be.alexandervanhee.gradia]\n\
         [Flatpak Preinstall org.mozilla.firefox]\n",
    )
    .unwrap();
    assert_eq!(
        preinstall_in(&dir),
        [
            "be.alexandervanhee.gradia",
            "com.github.tchx84.Flatseal",
            "org.mozilla.firefox",
        ]
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn search_terms() {
    for (file, term) in [
        ("SpotifySetup.exe", "spotify"),
        ("setup-spotify.exe", "spotify"),
        ("google-chrome-stable_current_amd64.deb", "google chrome"),
        ("code_1.95.3-1731513102_amd64.deb", "code"),
        ("ZoomInstallerFull.exe", "zoom"),
        ("discord-0.0.75.deb", "discord"),
        ("vlc-3.0.21-win64.exe", "vlc"),
        ("steam_latest.deb", "steam"),
        ("teamviewer.x86_64.rpm", "teamviewer"),
        ("Photoshop_Set-Up.exe", "photoshop"),
        ("FirefoxSetUp.exe", "firefox"),
    ] {
        assert_eq!(search_term(Path::new(file)), term, "{file}");
    }
}

/// A stand-in system with Léa's home folder
fn lea(name: &str) -> Host {
    let host = Host::new(name);
    host.set_env("HOME", &host.path("/home/lea").to_string_lossy());
    std::fs::create_dir_all(host.path("/home/lea")).unwrap();
    host
}

#[test]
fn reads_and_writes_settings() {
    let host = lea("system-settings");
    // The person's value, else the system's
    let comp = "com.system76.CosmicComp";
    assert_eq!(cosmic_read(comp, "autotile"), None);
    host.write(
        "/usr/share/cosmic/com.system76.CosmicComp/v1/autotile",
        "false\n",
    );
    assert!(!tiling());
    set_tiling(true).unwrap();
    assert!(tiling());
    let own = host.path("/home/lea/.config/cosmic/com.system76.CosmicComp/v1/autotile");
    assert_eq!(std::fs::read_to_string(own).unwrap(), "true");
    // XDG_CONFIG_HOME, when it is a full path
    host.set_env("XDG_CONFIG_HOME", "settings");
    assert_eq!(config_dir(), host.path("/home/lea/.config"));
    host.set_env("XDG_CONFIG_HOME", &host.path("/settings").to_string_lossy());
    assert_eq!(config_dir(), host.path("/settings"));
    // Dark or light: the switch at sunrise and sunset turned off
    let mode = "com.system76.CosmicTheme.Mode";
    host.write(
        "/settings/cosmic/com.system76.CosmicTheme.Mode/v1/auto_switch",
        "true",
    );
    assert!(is_dark());
    set_dark(false).unwrap();
    assert!(!is_dark());
    assert_eq!(cosmic_read(mode, "auto_switch").as_deref(), Some("false"));
    // A setting that cannot be written: which file, and why
    host.write("/settings/cosmic/com.example.Broken/v1", "");
    let error = cosmic_write("com.example.Broken", "key", "1").unwrap_err();
    assert!(error.contains("com.example.Broken/v1/key"), "{error}");
    // The tour's own memory
    tour_write("theme", "dark\n");
    assert_eq!(tour_read("theme").as_deref(), Some("dark"));
    tour_forget("theme");
    tour_forget("theme");
    assert_eq!(tour_read("theme"), None);
    // A file written whole, nothing left beside it
    let file = host.path("/settings/whole.txt");
    write_whole(&file, "a").unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "a");
    assert!(!host.exists("/settings/.whole.txt.tmp"));
    // Several at once: each written, one after the other
    std::thread::scope(|scope| {
        let write = || (0..200).try_for_each(|n| write_whole(&file, n.to_string()));
        let writers: Vec<_> = (0..4).map(|_| scope.spawn(write)).collect();
        for writer in writers {
            writer.join().unwrap().unwrap();
        }
    });
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "199");
    // The tour opens at a first start, or is open: seen in the processes
    assert!(!tour_opens());
    host.write("/proc/4321/cmdline", "/usr/libexec/sterenn-tour\0");
    assert!(tour_opens());
    host.write("/proc/4321/cmdline", "/usr/libexec/sterenn-tools\0");
    assert!(!tour_opens());
    host.write("/settings/sterenn/first-steps-pending", "");
    assert!(tour_opens());
}

#[test]
fn wallpapers_and_avatars_of_the_system() {
    let host = lea("system-pictures");
    for name in [
        "sterenn-45-polaris.jpg",
        "sterenn-44-x.jpg",
        "arcs.jpg",
        "lonely.jpg",
    ] {
        host.write(&format!("{WALLPAPERS}/{name}"), "");
        if name != "lonely.jpg" {
            host.write(&format!("{THUMBNAILS}/{name}"), "");
        }
    }
    host.write(&format!("{THUMBNAILS}/gone.jpg"), "");
    let names: Vec<String> = wallpapers()
        .iter()
        .map(|(wallpaper, _)| {
            wallpaper
                .file_name()
                .unwrap()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    assert_eq!(names, ["sterenn-45-polaris.jpg", "arcs.jpg"]);
    // The same in both themes, on every screen
    let arcs = host.path(&format!("{WALLPAPERS}/arcs.jpg"));
    set_wallpaper(&arcs).unwrap();
    assert_eq!(current_wallpaper(), Some(arcs.clone()));
    set_dark(false).unwrap();
    assert_eq!(current_wallpaper(), Some(arcs.clone()));
    assert_eq!(
        cosmic_read(BACKGROUNDS[0], "same-on-all").as_deref(),
        Some("true")
    );
    // The other fields of a setting stay as they are
    host.write(
        "/home/lea/.config/cosmic/com.system76.CosmicBackground.Light/v1/all",
        "(\n    output: \"all\",\n    source: Path(\"/old.jpg\"),\n    rotation_frequency: 600,\n)",
    );
    let polaris = host.path(&format!("{WALLPAPERS}/sterenn-45-polaris.jpg"));
    set_wallpaper(&polaris).unwrap();
    let light = cosmic_read(BACKGROUNDS[1], "all").unwrap();
    assert!(light.contains("rotation_frequency: 600"), "{light}");
    assert_eq!(current_wallpaper(), Some(polaris));
    // The avatars: PNG files, sorted, links left out
    for name in ["planet.png", "comet.png", "notes.txt"] {
        host.write(&format!("{AVATARS}/{name}"), "");
    }
    std::os::unix::fs::symlink("planet.png", host.path(&format!("{AVATARS}/pop-robot.png")))
        .unwrap();
    let avatars: Vec<_> = avatars()
        .iter()
        .map(|path| path.file_name().unwrap().to_owned())
        .collect();
    assert_eq!(avatars, ["comet.png", "planet.png"]);
}

#[test]
fn accounts_and_their_pictures() {
    let host = lea("system-accounts");
    host.program(
        "getent",
        r#"case "$1 $2" in
  "group wheel") echo "wheel:x:10:marie,paul" ;;
  "passwd marie") echo "marie:x:1000:1000:Marie Dupont,,,:/home/marie:/bin/bash" ;;
  *) exit 2 ;;
esac"#,
    );
    assert_eq!(admins(), ["Marie", "paul"]);
    host.set_env("USER", "marie");
    assert_eq!(own_first_name(), "Marie");
    host.program("id", "echo lea wheel users");
    assert!(in_wheel());
    host.program("id", "echo lea users");
    assert!(!in_wheel());
    // Not known: the parental controls are offered, they ask themselves
    std::fs::remove_file(host.path("/bin/id")).unwrap();
    assert!(in_wheel());
    // The picture, through AccountsService
    let rocket = host.write(&format!("{AVATARS}/rocket.png"), "");
    let photo = host.write("/home/lea/me.png", "");
    host.program(
        "busctl",
        r#"case "$1 $5" in
  "call FindUserById") echo 'o "/org/freedesktop/Accounts/User1000"' ;;
  "call SetIconFile") ;;
  "get-property IconFile") echo "s \"$(cat "$ROOT/icon")\"" ;;
  *) echo "Unknown method" >&2; exit 1 ;;
esac"#,
    );
    set_avatar(&rocket).unwrap();
    assert!(host.calls().contains(&format!(
        "busctl call org.freedesktop.Accounts /org/freedesktop/Accounts/User1000 \
         org.freedesktop.Accounts.User SetIconFile s {}",
        rocket.display()
    )));
    host.write("/icon", &rocket.to_string_lossy());
    assert_eq!(current_avatar(), Some(rocket));
    host.write("/icon", &photo.to_string_lossy());
    assert_eq!(current_avatar(), None);
    // AccountsService away: what busctl said
    host.program("busctl", "echo 'Unit not found' >&2; exit 1");
    assert_eq!(current_avatar(), None);
    let error = busctl(&["call", "x"]).unwrap_err();
    assert!(
        error.contains("Unit not found") && error.contains("busctl call x"),
        "{error}"
    );
    assert!(set_avatar(&photo).is_err());
}

#[test]
fn apps_and_the_computer() {
    let host = lea("system-computer");
    host.program("flatpak", "printf 'org.a.App\\n\\n org.b.App\\n'");
    assert_eq!(
        installed_apps(),
        BTreeSet::from(["org.a.App".to_owned(), "org.b.App".to_owned()])
    );
    host.write(
        &format!("{PREINSTALL_DIR}/a.preinstall"),
        "[Flatpak Preinstall org.c.App]\n",
    );
    assert_eq!(preinstall_apps(), ["org.c.App"]);
    // (the store's catalog, then the apps)
    for (states, running) in [
        ("activating inactive", true),
        ("inactive activating", true),
        ("inactive active", false),
        ("failed failed", false),
    ] {
        host.program("systemctl", &format!("printf '%s\\n' {states}; exit 3"));
        assert_eq!(preinstall_running(), running, "{states}");
    }
    // The driver's key: asked for with Secure Boot on only, until it is
    // enrolled (some versions of mokutil then end with a failure). One that
    // the blue screen did not take is missing again, not queued.
    let key = "/etc/pki/akmods/certs/akmods-ublue.der";
    let queue = "/sys/firmware/efi/efivars/MokNew-605dab50-e046-4300-abb6-3dd810dd8b23";
    let (missing, queued) = (Some(DriverKey::Missing), Some(DriverKey::Queued));
    for (state, known, asked) in [
        ("enabled", "is not enrolled", missing),
        ("enabled", "is already enrolled", None),
        ("enabled", "is already in db", None),
        ("disabled", "is not enrolled", None),
    ] {
        host.program(
            "mokutil",
            &format!(r#"if [ "$1" = --sb-state ]; then echo "SecureBoot {state}"; else echo "$2 {known}"; exit 1; fi"#),
        );
        std::fs::remove_file(host.path(key)).ok();
        assert_eq!(driver_key(), None);
        host.write(key, "");
        assert_eq!(driver_key(), asked, "{state}, {known}");
        // (only root reads what is queued: mokutil says the same here)
        host.write(queue, "");
        assert_eq!(driver_key(), asked.and(queued), "{state}, {known}, queued");
        std::fs::remove_file(host.path(queue)).unwrap();
    }
    std::fs::remove_file(host.path("/bin/mokutil")).unwrap();
    // Firmware updates: the devices that have one, in an answer that is
    // longer than a pipe holds
    host.program(
        "timeout",
        r#"printf '{"Devices": [{"Name": "System Firmware", "Releases": [{}]}, {"Name": "Mouse", "Releases": []}]%100000s}' ''"#,
    );
    assert_eq!(firmware(9), Some(vec!["System Firmware".to_owned()]));
    host.program("timeout", "exit 2");
    assert_eq!(firmware(9), Some(Vec::new()));
    host.program("timeout", "exit 124");
    assert_eq!(firmware(9), None);
    // The laptop's own battery, when its charge can be capped
    let bat0 = "/org/freedesktop/UPower/devices/battery_BAT0";
    host.program(
        "upower",
        "echo /org/freedesktop/UPower/devices/battery_hidpp; \
         echo /org/freedesktop/UPower/devices/battery_BAT0",
    );
    host.program(
        "busctl",
        r#"case "$3 $5" in
  *BAT0\ PowerSupply|*BAT0\ ChargeThresholdSupported) echo "b true" ;;
  *BAT0\ ChargeThresholdEnabled) cat "$ROOT/capped" ;;
  *hidpp\ PowerSupply) echo "b false" ;;
  *EnableChargeThreshold) ;;
  *) exit 1 ;;
esac"#,
    );
    host.write("/capped", "b false\n");
    assert_eq!(battery(), Some((bat0.to_owned(), false)));
    host.write("/capped", "b true\n");
    assert_eq!(battery(), Some((bat0.to_owned(), true)));
    set_battery_limit(bat0, true).unwrap();
    assert!(host.calls().contains(&format!(
        "busctl call org.freedesktop.UPower {bat0} org.freedesktop.UPower.Device \
         EnableChargeThreshold b true"
    )));
    host.program(
        "upower",
        "echo /org/freedesktop/UPower/devices/battery_hidpp",
    );
    assert_eq!(battery(), None);
}
