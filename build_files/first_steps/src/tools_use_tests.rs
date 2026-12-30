// Control Center, used as a person does (use_check.rs)

use super::*;
use cosmic::iced::keyboard::{Modifiers, key::Named};
use cosmic::iced::{Point, Rectangle, Size};
use press_check::nothing_goes_wrong;
use sterenn_apps::host::Host;
use use_check::{Person, gives, on_a_new_account};

#[test]
fn an_administrator_can_press_everything() {
    nothing_goes_wrong::<App>(
        "use_tests::an_administrator_can_press_everything",
        SIZE,
        |host| {
            i18n::init(&i18n::TOOLS);
            gives(host, "id", "echo lea wheel");
            gives(host, "lsblk", backup_use_tests::A_DRIVE);
            gives(host, "busctl", way_back_use_tests::A_PHONE);
        },
        || {
            // (the tablet asks each time the window opens)
            let asks = sterenn_apps::host::file("/tablet");
            std::fs::write(asks, "2").expect("the tablet");
            tools_start::Start::default()
        },
    );
}

/// On a system that has none of the programs its pages start
#[test]
fn everything_can_fail() {
    nothing_goes_wrong::<App>(
        "use_tests::everything_can_fail",
        SIZE,
        |host| {
            i18n::init(&i18n::TOOLS);
            use_check::takes_all(host);
        },
        tools_start::Start::default,
    );
}

/// A dialog that opens from the menu at the side: Tab goes through its
/// buttons, not through the menu behind it
#[test]
fn a_dialog_keeps_the_keyboard() {
    on_a_new_account("use_tests::a_dialog_keeps_the_keyboard", |host| {
        i18n::init(&i18n::TOOLS);
        use_check::gives_all(host);
        use_check::takes(host, "cosmic-settings");
        let start = tools_start::Start::default();
        let mut lea = Person::<App>::opens(start, SIZE);
        assert!(lea.presses_named("Settings"));
        lea.sees("“Open Settings” did not work");
        let mut reached = Vec::new();
        for _ in 0..4 {
            lea.presses(Named::Tab);
            let focused = lea.all_controls().into_iter().find(|it| it.focused);
            reached.push(focused.expect("a control").words);
        }
        let buttons = [
            "Technical details",
            "Report the problem",
            "Close",
            "Try again",
        ];
        assert_eq!(reached, buttons);
        lea.presses_with(Modifiers::SHIFT, Named::Tab);
        lea.holds_enter();
        // (long enough for Settings to be started once more)
        for _ in 0..20 {
            lea.waits::<()>();
            assert!(!lea.shows("Close"));
        }
        assert_eq!(lea.window.app.section, Section::Essentials);
    });
}

#[test]
fn the_quick_menu_can_be_pressed() {
    nothing_goes_wrong::<quick::App>(
        "use_tests::the_quick_menu_can_be_pressed",
        quick::SIZE,
        |_| i18n::init(&i18n::TOOLS),
        || (),
    );
}

/// The quick menu with the keyboard alone, as it is made for
#[test]
fn the_quick_menu_starts_what_is_typed() {
    on_a_new_account("use_tests::the_quick_menu_starts_what_is_typed", |host| {
        i18n::init(&i18n::TOOLS);
        use_check::gives_all(host);
        let locked = || {
            let calls = host.calls();
            calls
                .iter()
                .filter(|call| *call == "loginctl lock-session")
                .count()
        };
        let mut lea = Person::<quick::App>::opens((), quick::SIZE);
        lea.types("lock");
        lea.presses(Named::Enter);
        assert!(lea.left());
        // (started aside)
        lea.until(|_| locked() == 1);

        let mut lea = Person::<quick::App>::opens((), quick::SIZE);
        for key in [Named::ArrowDown, Named::ArrowDown, Named::ArrowUp] {
            lea.presses(key);
        }
        lea.presses(Named::Enter);
        assert!(lea.left());
        lea.until(|_| locked() == 2);

        let mut lea = Person::<quick::App>::opens((), quick::SIZE);
        lea.presses(Named::Escape);
        assert!(lea.left());
        assert_eq!(locked(), 2);
    });
}

/// The theme, as the ujust command changes it (60-custom.just)
const THEME: &str = r#"
    [ "$1" = toggle-dark-mode ] || exit 0
    mode="$HOME/.config/cosmic/com.system76.CosmicTheme.Mode/v1"
    mkdir -p "$mode"
    if [ "$2" = dark ]; then echo true; else echo false; fi > "$mode/is_dark""#;

#[test]
fn a_setting_is_found_changed_and_undone() {
    let test = "use_tests::a_setting_is_found_changed_and_undone";
    on_a_new_account(test, |host| {
        i18n::init(&i18n::TOOLS);
        use_check::gives_all(host);
        gives(host, "ujust", THEME);
        let mut lea = Person::<App>::opens(tools_start::Start::default(), SIZE);
        lea.clicks_field();
        lea.types("dark");
        lea.presses(Named::Enter);
        lea.sees("Make it yours");
        lea.clicks("Light");
        lea.sees("Light, current choice");
        lea.clicks_in_message();
        lea.sees("Dark, current choice");
        // With the keyboard
        lea.clicks("Light");
        lea.sees("Light, current choice");
        lea.presses_letter(Modifiers::CTRL, "z");
        lea.sees("Dark, current choice");
    });
}

/// On the page of tiles, the button of a warning names what it opens. Where a
/// padlock is before it, a standard account reads whose password it asks for
#[test]
fn the_tiles_say_what_asks_for_a_password() {
    let test = "use_tests::the_tiles_say_what_asks_for_a_password";
    on_a_new_account(test, |host| {
        i18n::init(&i18n::TOOLS);
        use_check::gives_all(host);
        gives(host, "id", "echo tom");
        let mut tom = Person::<App>::opens(tools_start::Start::default(), SIZE);
        tom.clicks("Tiles");
        // (after the system's version, which says nothing here)
        tom.clicks("Later");
        tom.sees("Set up the backup");
        tom.sees("Asks for Léa’s password.");
    });
}

/// A warning's buttons are beside its words, on the same card, and the tiles
/// under it stay where they are when it is put aside, when the next one takes
/// its place and once all is well
#[test]
fn a_warning_has_its_buttons_and_moves_nothing() {
    let test = "use_tests::a_warning_has_its_buttons_and_moves_nothing";
    on_a_new_account(test, |host| {
        i18n::init(&i18n::TOOLS);
        use_check::gives_all(host);
        gives(host, "id", "echo lea wheel");
        let mut lea = Person::<App>::opens(tools_start::Start::default(), SIZE);
        lea.clicks("Tiles");
        lea.sees("Later");
        let tiles = lea.sees("The essentials").at.y;
        // (the system's version, which says nothing here)
        lea.sees("See updates");
        lea.clicks("Later");
        let middle = |shown: &use_check::Shown| shown.at.center_y();
        let act = lea.sees("Set up the backup");
        let later = lea.sees("Later");
        let words = lea.sees("Your files are not protected yet").at;
        assert!((middle(&act) - middle(&later)).abs() < 1.0);
        assert!(act.at.y < words.y + words.height && words.y < act.at.y + act.at.height);
        assert_eq!(lea.sees("The essentials").at.y, tiles);
        lea.clicks("Later");
        lea.sees("Put aside for a week.");
        assert!(lea.shows("Set up the backup") && !lea.shows("Later"));
        assert_eq!(lea.sees("The essentials").at.y, tiles);
        lea.is_answered(Message::Section(Section::Trouble));
        lea.presses(Named::Escape);
        lea.sees("All is well: nothing to do for now.");
        assert_eq!(lea.sees("The essentials").at.y, tiles);
    });
}

const OFFER: &str = "NVIDIA’s own driver is available";

fn an_nvidia_card(host: &Host) {
    let card = "/sys/bus/pci/devices/0000:01:00.0";
    for (file, value) in [
        ("vendor", "0x10de"),
        ("class", "0x030000"),
        ("device", "0x2786"),
    ] {
        host.write(&format!("{card}/{file}"), value);
    }
}

/// NVIDIA's driver is offered to an administrator on the first page, in both
/// layouts, until "No thanks", which holds for the next window
#[test]
fn nvidias_driver_is_offered_until_no_thanks() {
    let test = "use_tests::nvidias_driver_is_offered_until_no_thanks";
    on_a_new_account(test, |host| {
        i18n::init(&i18n::TOOLS);
        use_check::gives_all(host);
        gives(host, "id", "echo lea wheel");
        an_nvidia_card(host);
        let opens = || Person::<App>::opens(tools_start::Start::default(), SIZE);
        let mut lea = opens();
        lea.sees(OFFER);
        lea.sees("No thanks");
        // The tiles: their card has a warning first, the theme's tile the
        // offer, then the card too
        lea.clicks("Tiles");
        lea.sees(OFFER);
        assert!(!lea.shows("No thanks"));
        lea.clicks("Later");
        lea.clicks("Later");
        lea.sees("No thanks");
        lea.clicks("No thanks");
        lea.sees("You will find it in Your computer.");
        let later =
            system::xdg("XDG_STATE_HOME", ".local/state").join("sterenn/toolbox-later.json");
        let turned_down = || std::fs::read_to_string(&later).is_ok_and(|it| it.contains("offer"));
        lea.until(|_| turned_down());
        lea.clicks("Menu");
        drop(lea);
        let mut lea = opens();
        lea.sees("Set up");
        assert!(!lea.shows(OFFER));
        // (its page keeps it)
        lea.clicks_field();
        lea.types("nvidia");
        lea.presses(Named::Enter);
        lea.sees(OFFER);
        lea.sees("Use it");
    });
}

/// Not to a standard account, which cannot install it
#[test]
fn nvidias_driver_is_not_offered_to_a_standard_account() {
    let test = "use_tests::nvidias_driver_is_not_offered_to_a_standard_account";
    on_a_new_account(test, |host| {
        i18n::init(&i18n::TOOLS);
        use_check::gives_all(host);
        gives(host, "id", "echo tom");
        an_nvidia_card(host);
        let mut tom = Person::<App>::opens(tools_start::Start::default(), SIZE);
        tom.sees("Set up");
        assert!(!tom.shows(OFFER));
    });
}

/// Where the pixels that changed are, but in `button`
fn changed(size: Size, button: Rectangle, before: &[u8], after: &[u8]) -> Option<Rectangle> {
    let line = size.width as usize;
    let pixels = before.chunks(4).zip(after.chunks(4)).enumerate();
    pixels
        .filter(|(_, (before, after))| before != after)
        .map(|(at, _)| Point::new((at % line) as f32, (at / line) as f32))
        .filter(|at| !button.expand(4.0).contains(*at))
        .map(|at| Rectangle::new(at, Size::new(1.0, 1.0)))
        .reduce(|one, other| one.union(&other))
}

/// The words beside a button of the header bar leave what is around it to
/// see and to press
#[test]
fn the_header_bars_tooltips_cover_nothing() {
    let test = "use_tests::the_header_bars_tooltips_cover_nothing";
    on_a_new_account(test, |host| {
        i18n::init(&i18n::TOOLS);
        use_check::gives_all(host);
        gives(host, "id", "echo lea wheel");
        for tiles in [false, true] {
            let mut lea = Person::<App>::opens(tools_start::Start::default(), SIZE);
            if tiles {
                lea.clicks("Tiles");
            }
            let controls = lea.all_controls();
            for name in ["Menu", "Tiles"] {
                let named = |it: &&use_check::Shown| it.words.starts_with(name);
                let button = controls.iter().find(named).expect(name);
                lea.moves_to(Point::new(1.0, lea.size.height - 1.0));
                let before = lea.pixels();
                let comes = std::time::Instant::now();
                lea.moves_to(button.at.center());
                let passing = lea.pixels();
                // (a busy computer can draw it too late to tell)
                if comes.elapsed() < sterenn_apps::tip::A_MOMENT {
                    assert_eq!(changed(lea.size, button.at, &before, &passing), None);
                }
                std::thread::sleep(sterenn_apps::tip::A_MOMENT);
                let after = lea.pixels();
                let words = changed(lea.size, button.at, &before, &after).expect(name);
                for other in controls.iter().filter(|it| it.at != button.at) {
                    let over = other.at.intersection(&words);
                    assert_eq!(over, None, "{name}, over {} (tiles: {tiles})", other.words);
                }
            }
            // (over the menu, so not for a pointer on its way there)
            let picture = controls.iter().find(|it| it.words == "Your picture");
            let picture = picture.expect("the picture").at;
            lea.moves_to(Point::new(1.0, lea.size.height - 1.0));
            let before = lea.pixels();
            lea.moves_to(picture.center());
            assert_eq!(changed(lea.size, picture, &before, &lea.pixels()), None);
        }
    });
}
