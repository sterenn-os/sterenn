// The capsule of the day, used as a person does (use_check.rs)

use super::*;
use crate::use_check::{Person, gives, gives_all, on_a_new_account};
use cosmic::iced::keyboard::{Modifiers, key::Named};
use sterenn_apps::host::Host;
use sterenn_apps::parental_rules::Rules;

#[test]
fn everything_can_be_pressed() {
    press_check::nothing_goes_wrong::<App>(
        "use_tests::everything_can_be_pressed",
        SIZE,
        |_| i18n::init(&i18n::CAPSULE),
        || (),
    );
}

/// The account logs in on a day of December 2026
fn logs_in(host: &Host, day: usize) {
    gives(host, "date", &format!("echo 2026-12-{day:02}"));
    notice();
}

fn told(host: &Host) -> usize {
    let told = |call: &&String| call.starts_with("notify-send ");
    host.calls().iter().filter(told).count()
}

/// A child's album, from its first picture to its second page
#[test]
fn an_album_grows() {
    on_a_new_account("use_tests::an_album_grows", |host| {
        i18n::init(&i18n::CAPSULE);
        gives_all(host);
        host.write("/etc/group", "wheel:x:10:marie\n");
        gives(host, "id", "echo lea");
        let mut rules = Rules {
            apps_enabled: true,
            ..Default::default()
        };
        let file = "/var/lib/sterenn/parental-rules/lea.json";
        host.write(file, &rules.to_json());
        let all = capsule_data::all();

        // Not among the apps that a parent allows, then among them
        logs_in(host, 13);
        assert_eq!((told(host), capsule_store::days().len()), (0, 0));
        rules.allowed_apps.insert(APP_ID.to_owned());
        host.write(file, &rules.to_json());
        // Told once a day, and the notification opens the window
        gives(host, "notify-send", "echo look");
        logs_in(host, 14);
        logs_in(host, 14);
        assert_eq!(told(host), 1);
        let opens = "systemd-run --user --quiet --collect -- /usr/libexec/sterenn-capsule";
        assert!(host.calls().contains(&opens.to_owned()));
        gives(host, "notify-send", "");
        logs_in(host, 15);
        assert_eq!(told(host), 2);

        let mut lea = Person::<App>::opens((), SIZE);
        lea.sees(all[1].title);
        lea.sees("Tuesday, December 15");
        // The wallpaper, on a disk that refuses it first
        let settings = system::config_dir().join("cosmic/com.system76.CosmicBackground.Dark");
        std::fs::write(&settings, "").expect("a file in its place");
        lea.clicks("Set as wallpaper");
        lea.sees("“Set as wallpaper” did not work");
        std::fs::remove_file(&settings).expect("the file");
        lea.clicks("Try again");
        lea.sees("This is your wallpaper.");
        // Yesterday's, from the album, then not after all
        lea.clicks("My album");
        let count = format!(
            "2 capsules out of {}. A new one each day you log in.",
            all.len()
        );
        lea.sees(&count);
        lea.clicks(all[0].title);
        lea.sees(&format!("Monday, December 14. Capsule 1 of {}.", all.len()));
        lea.clicks("Set as wallpaper");
        lea.sees("This is your wallpaper.");
        lea.presses_letter(Modifiers::CTRL, "z");
        lea.sees("Set as wallpaper");
        assert_eq!(system::current_wallpaper(), Some(all[1].picture()));
        lea.clicks("My album");
        lea.sees(&count);
        assert!(lea.presses_named("Capsule of the day"));
        lea.sees(all[1].title);
        // No more notifications: the pictures go on coming
        // (refused first: only what says so closes, not the settings)
        lea.clicks("Settings…");
        let settings = system::config_dir().join("sterenn");
        std::fs::write(&settings, "").expect("a file in its place");
        for keys in [
            |lea: &mut Person<App>| lea.presses(Named::Escape),
            |lea: &mut Person<App>| lea.presses_with(Modifiers::ALT, Named::ArrowLeft),
        ] {
            lea.clicks("Tell me when a new capsule is there");
            lea.sees("Technical details");
            keys(&mut lea);
            lea.sees("Tell me when a new capsule is there");
        }
        std::fs::remove_file(&settings).expect("the file");
        lea.clicks("Tell me when a new capsule is there");
        lea.clicks("Close");
        drop(lea);
        for day in 16..=27 {
            logs_in(host, day);
        }
        assert_eq!(told(host), 2);

        let mut lea = Person::<App>::opens((), SIZE);
        lea.sees(all[13].title);
        lea.clicks("My album");
        lea.sees("1 / 2");
        assert!(!lea.shows(all[0].title));
        assert!(lea.presses_named("Earlier capsules"));
        lea.sees("2 / 2");
        lea.clicks(all[0].title);
        lea.sees(&format!("Monday, December 14. Capsule 1 of {}.", all.len()));
        drop(lea);

        // The last picture came
        let days: Vec<String> = (0..all.len()).map(|n| format!("2027-{n}")).collect();
        capsule_store::save_days(&days).expect("the album");
        let mut lea = Person::<App>::opens((), SIZE);
        lea.sees(all[all.len() - 1].title);
        lea.clicks("My album");
        lea.sees(&format!("{} capsules. Your album is complete.", all.len()));
    });
}
