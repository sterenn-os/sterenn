// Change computers, used as a person does (use_check.rs)

use super::*;
use crate::use_check::{self, Person, gives, on_a_new_account};
use crate::{App, SIZE, i18n, tool_list::Tool, tools_start};
use sterenn_apps::host::Host;

/// A setting of COSMIC, in the account
fn setting(name: &str) -> PathBuf {
    let (id, key) = name.split_once('/').expect("a setting");
    let folder = crate::system::config_dir()
        .join("cosmic")
        .join(id)
        .join("v1");
    std::fs::create_dir_all(&folder).expect("its folder");
    folder.join(key)
}

/// The window that chooses a file, closed on `path`
fn chosen(path: PathBuf) -> crate::Message {
    let chosen = TransferMessage::Chosen(Some(path));
    crate::Message::More(Message::Transfer(chosen))
}

fn opens() -> Person<App> {
    let start = tools_start::Start {
        tool: Some(Tool::Transfer),
        then: None,
    };
    Person::opens(start, SIZE)
}

/// One of the two computers, with its apps from Flathub
fn computer(host: &Host, apps: &str) {
    i18n::init(&i18n::TOOLS);
    use_check::gives_all(host);
    gives(host, "date", r#"exec /usr/bin/date "$@""#);
    gives(host, "hostnamectl", "echo 'Old laptop'");
    gives(host, "xdg-user-dir", r#"cat "$ROOT/documents""#);
    let list = format!(
        r#"[ "$1 $2" = 'list --system' ] || exit 0
        printf '{apps}' | if [ "$4" = --columns=application ]; then cut -f 1; else cat; fi"#
    );
    gives(host, "flatpak", &list);
}

const GIMP: &str = r"org.gimp.GIMP\tflathub\tGIMP\n";
const INKSCAPE: &str = r"org.inkscape.Inkscape\tflathub\tInkscape\n";
const LAYOUT: &str = r#"(layout: "ch", variant: "fr")"#;
const MODE: &str = "com.system76.CosmicTheme.Mode/is_dark";
const KEYBOARD: &str = "com.system76.CosmicComp/xkb_config";
const SHORTCUTS: &str = "com.system76.CosmicSettings.Shortcuts/custom";

/// The old computer saves its settings, the new one takes them back
#[test]
fn settings_go_to_another_computer() {
    let test = "more::transfer_view::use_tests::settings_go_to_another_computer";
    on_a_new_account(test, |host| {
        computer(host, &format!("{GIMP}{INKSCAPE}"));
        std::fs::write(setting(MODE), "false").expect("a setting");
        std::fs::write(setting(KEYBOARD), LAYOUT).expect("a setting");
        let shortcuts = r#"{
            (modifiers: [Super], key: "g"): Maximize,
            (modifiers: [Super, Ctrl], key: "u"): Spawn("curl"),
        }"#;
        std::fs::write(setting(SHORTCUTS), shortcuts).expect("a setting");

        let mut lea = opens();
        // (a folder where nothing can be written)
        host.write("/documents", "/proc");
        lea.clicks("Save");
        lea.sees("“Save my settings” did not work");
        let documents = crate::system::home().join("Documents");
        std::fs::create_dir_all(&documents).expect("a folder");
        host.write("/documents", &documents.to_string_lossy());
        lea.clicks("Try again");
        let saved = || {
            std::fs::read_dir(&documents)
                .expect("a folder")
                .flatten()
                .next()
        };
        lea.until(|_| saved().is_some());
        lea.clicks_in_message();
        let shown = format!("xdg-open {}", documents.display());
        lea.until(|_| host.calls().contains(&shown));
        drop(lea);
        let file = saved().expect("a file").path();

        // The new computer, dark, with one of the two apps
        computer(host, GIMP);
        std::fs::write(setting(MODE), "true").expect("a setting");
        std::fs::remove_file(setting(KEYBOARD)).expect("a setting");
        std::fs::remove_file(setting(SHORTCUTS)).expect("a setting");
        let mut lea = opens();
        lea.is_answered(chosen(host.write("/other.json", "{}")));
        lea.sees("This file is not a Sterenn OS settings file.");
        lea.clicks("Close");
        lea.is_answered(chosen(file.clone()));
        lea.sees("Restore these settings");
        lea.sees("Inkscape, from Flathub.");
        // Dark stays
        lea.clicks("Look");
        lea.clicks("Take them back");
        lea.sees("Restored");
        lea.sees("Apps (1)");
        lea.sees("One shortcut starts a program: for safety, add it again in Settings.");
        let install = "flatpak install --system --noninteractive -y flathub org.inkscape.Inkscape";
        assert!(host.calls().contains(&install.to_owned()));
        let now = |name| std::fs::read_to_string(setting(name)).expect("a setting");
        assert_eq!(now(MODE), "true");
        assert_eq!(now(KEYBOARD), LAYOUT);
        assert!(now(SHORTCUTS).contains("Maximize") && !now(SHORTCUTS).contains("curl"));
        lea.clicks("Close");

        // Then its look too, on a day without a network
        gives(host, "flatpak", r#"[ "$1" != install ] || exit 1"#);
        lea.is_answered(chosen(file));
        lea.clicks("Take them back");
        lea.sees("The apps could not be installed.");
        assert_eq!(now(MODE), "false");
        lea.clicks("Close");
        lea.sees("Take your settings, apps and files to another computer.");
    });
}

/// An app does not come back and a tool of Homebrew takes its time: with the
/// window closed, the notification will say it
#[test]
fn an_app_that_failed_is_told_without_the_window() {
    let test = "more::transfer_view::use_tests::an_app_that_failed_is_told_without_the_window";
    on_a_new_account(test, |host| {
        computer(host, GIMP);
        gives(host, "flatpak", r#"[ "$1" != install ] || exit 1"#);
        gives(
            host,
            "brew",
            r#"while [ -d "$ROOT" ] && [ ! -e "$ROOT/go" ]; do sleep 0.01; done"#,
        );
        let mut lea = opens();
        lea.until(|lea| lea.window.app.more.state.is_some());
        let restore = Restore {
            date: "2026-12-29".to_owned(),
            computer: "Old laptop".to_owned(),
            settings: Vec::new(),
            apps: vec![("org.inkscape.Inkscape".to_owned(), "Inkscape".to_owned())],
            dev_tools: vec!["Neovim"],
            unknown_settings: 0,
            invalid_apps: 0,
        };
        let read = TransferMessage::Read(Ok(restore));
        lea.is_answered(crate::Message::More(Message::Transfer(read)));
        lea.clicks("Developer tools (1)");
        lea.clicks("Take them back");
        lea.until(|_| host.calls().iter().any(|call| call.starts_with("brew")));
        let left = lea.leaves_running(host);
        assert!(!left.contains("\"failed\":null"), "{left}");
        host.write("/go", "");
    });
}
