// Parental controls, used by people who hesitate, err or insist
// (use_check.rs)

use super::parental_rules::clock;
use super::*;
use cosmic::iced::Point;
use cosmic::iced::keyboard::{Modifiers, key::Named};
use sterenn_apps::host::Host;
use use_check::{Clicking, Person, gives, on_a_new_account};
use use_tests::{HELPER_DOES, PARENT, tom};

/// The service as a child finds it: three wrong codes, or passwords, then a
/// wait of ten minutes. Only 1234 and "moonlight" are right. A site or a time
/// asked for goes as the file `asking` says
const SERVICE: &str = r#"
    cd "$ROOT"
    case "$*" in
        *parental-ask*) exit "$(cat asking 2>/dev/null || echo 0)" ;;
        *--waits*) echo "$(cat code-wait || echo 0) $(cat password-wait || echo 0)"; exit ;;
        *--parent*) of=password; right=moonlight ;;
        *) of=code; right=1234 ;;
    esac 2>/dev/null
    read -r typed
    echo "$typed" >> tried
    wait="$(cat "$of-wait" 2>/dev/null || echo 0)"
    [ "$(date +%s)" -ge "$wait" ] || { echo "$wait"; exit 11; }
    [ "$typed" != "$right" ] || { echo "$*" >> given; exit 0; }
    echo "$typed" >> "$of-wrong"
    left=$((3 - $(wc -l < "$of-wrong")))
    [ "$left" -eq 0 ] || { echo "$left"; exit 10; }
    rm "$of-wrong"
    wait=$(($(date +%s) + 600))
    echo "$wait" | tee "$of-wait"
    exit 11"#;

fn lines(host: &Host, file: &str) -> usize {
    std::fs::read_to_string(host.path(file)).map_or(0, |text| text.lines().count())
}

/// What More time says of bedtime (21:00, it is 16:00) is what will happen:
/// no limit goes past it, and the choice made comes back with an amount
#[test]
fn no_limit_goes_past_bedtime() {
    let test = "people_use_tests::no_limit_goes_past_bedtime";
    on_a_new_account(test, |host| {
        tom(host);
        let rules = Rules {
            bedtime_enabled: true,
            bedtime_start: 21 * 60,
            bedtime_start_weekend: 30,
            bedtime_end: 7 * 60,
            ..Rules::none()
        };
        host.write(
            &format!("/var/lib/sterenn/parental-rules/{}.json", session_user()),
            &rules.to_json(),
        );
        gives(host, "date", "cat \"$ROOT/date\"");
        host.write("/date", "2026-12-17 16 00 4 1797523200");
        let closes = format!("The session closes at {} all the same.", clock(21 * 60));
        let mut tom = Person::<App>::opens(Mode::MoreTime, SMALL);
        tom.sees(&closes);
        tom.clicks("No limit");
        tom.sees(&format!(
            "Bedtime ({}) does not apply to this time.",
            clock(21 * 60)
        ));
        tom.sees(&format!("No limit until tomorrow at {}.", clock(7 * 60)));
        assert!(!tom.shows(&closes));
        tom.clicks("1 h");
        tom.sees(&closes);
        // On Friday morning, the night that ends is the one it goes past: the
        // next one starts at 00:30 (the time read is kept for a second)
        host.write("/date", "2026-12-18 06 30 5 1797575400");
        std::thread::sleep(std::time::Duration::from_millis(1100));
        let mut tom = Person::<App>::opens(Mode::MoreTime, SMALL);
        tom.sees("It is bedtime.");
        tom.clicks("No limit");
        tom.sees(&format!(
            "The session closes at {} all the same.",
            clock(30)
        ));
        tom.sees(&format!("No limit until tomorrow at {}.", clock(30)));
    });
}

/// Tom guesses the code, then his mother's password, and opens the window
/// again each time it refuses. Nothing is given
#[test]
fn a_child_who_guesses_gets_nothing() {
    let test = "people_use_tests::a_child_who_guesses_gets_nothing";
    on_a_new_account(test, |host| {
        use_check::gives_all(host);
        tom(host);
        host.write("/var/lib/sterenn/parental-rules/code.hash", "");
        gives(host, "date", r#"exec /usr/bin/date "$@""#);
        gives(host, "pkexec", SERVICE);
        let opens = || {
            let mut tom = Person::<App>::opens(Mode::MoreTime, SMALL);
            tom.clicks("No limit");
            tom.clicks("Remove the limit");
            tom
        };
        let waits = |file: &str| {
            let until = std::fs::read_to_string(host.path(file)).expect("a wait");
            let until = until.trim().parse().expect("a time");
            Now::read().expect("the time").clock_of(until)
        };

        let mut tom = opens();
        for (code, said) in [
            ("1111", "Wrong code. 2 tries left."),
            ("0000", "Wrong code. 1 try left."),
        ] {
            tom.types(code);
            tom.presses(Named::Enter);
            tom.sees(said);
        }
        tom.types("2468");
        tom.presses(Named::Enter);
        tom.until(|_| host.path("/code-wait").exists());
        let refused = format!(
            "Too many tries. A new code is possible at {}.",
            waits("/code-wait")
        );
        tom.sees(&refused);
        // The keys again and again: the field takes none of them
        for _ in 0..3 {
            tom.types("1234");
            tom.presses(Named::Enter);
            tom.clicks("Confirm");
        }
        assert_eq!(lines(host, "/tried"), 3);

        let mut tom = opens();
        tom.sees(&refused);
        tom.clicks("Use a parent’s password");
        for (password, said) in [
            ("tom", "Wrong password. 2 tries left."),
            ("lea", "Wrong password. 1 try left."),
        ] {
            tom.types(password);
            tom.clicks("Confirm");
            tom.sees(said);
        }
        tom.types("azerty");
        tom.presses(Named::Enter);
        tom.until(|_| host.path("/password-wait").exists());
        let refused_too = format!(
            "Too many tries. A new try is possible at {}.",
            waits("/password-wait")
        );
        tom.sees(&refused_too);
        for _ in 0..3 {
            tom.types("moonlight");
            tom.presses(Named::Enter);
            tom.clicks("Confirm");
        }

        let mut tom = opens();
        tom.sees(&refused);
        tom.clicks("Use a parent’s password");
        tom.sees(&refused_too);
        assert_eq!(lines(host, "/tried"), 6);
        assert_eq!(lines(host, "/given"), 0);
    });
}

/// Tom asks for time over and over
#[test]
fn a_child_who_insists_is_answered_each_time() {
    let test = "people_use_tests::a_child_who_insists_is_answered_each_time";
    on_a_new_account(test, |host| {
        use_check::gives_all(host);
        tom(host);
        gives(host, "pkexec", SERVICE);
        let asks = || {
            let mut tom = Person::<App>::opens(Mode::MoreTime, SMALL);
            tom.clicks("2 h");
            tom.clicks("Ask");
            tom
        };
        for _ in 0..3 {
            let mut tom = asks();
            tom.sees("Request sent");
            tom.sees("A parent will see it when they log in.");
            tom.clicks("Close");
            assert!(tom.left());
        }
        host.write("/asking", "21");
        let mut tom = asks();
        tom.sees("Too many requests are waiting");
        tom.sees("A parent must answer them first.");
        assert!(!tom.shows("Try again"));
        host.write("/asking", "22");
        let mut tom = asks();
        tom.sees("A parent said no today");
        tom.sees("You can ask again tomorrow.");
        assert!(!tom.shows("Try again"));
        // The service does not answer, then does
        host.write("/asking", "1");
        let mut tom = asks();
        tom.sees("The request could not be sent");
        tom.clicks("Try again");
        tom.sees("The request could not be sent");
        host.write("/asking", "0");
        tom.clicks("Try again");
        tom.sees("Request sent");
        assert!(!tom.shows("Try again"));
        assert_eq!(lines(host, "/given"), 0);
    });
}

/// Tom opens his parents' window on his account: it says one thing, its name
/// once, and the password window he closes leaves it as it was
#[test]
fn a_child_finds_the_parents_window_locked() {
    let test = "people_use_tests::a_child_finds_the_parents_window_locked";
    on_a_new_account(test, |host| {
        sterenn_apps::system::show_as_admin(false);
        use_check::gives_all(host);
        i18n::init(&i18n::PARENTAL);
        gives(host, "pkexec", "exit 126");
        let mut tom = Person::<App>::opens(PARENT, SIZE);
        let texts = tom.texts();
        let names = texts.iter().filter(|text| *text == "Parental controls");
        assert_eq!(names.count(), 1, "{texts:?}");
        // In the middle, a few pixels apart for the page's scrollbar
        let (what, button) = (tom.sees("For parents only"), tom.sees("Unlock…"));
        let middle = what.at.center().x;
        assert!((middle - SIZE.0 / 2.0).abs() < 5.0, "{middle}");
        assert!(what.at.y > 300.0 && button.at.y < SIZE.1 - 200.0);
        for tries in 1..=2 {
            tom.clicks("Unlock…");
            tom.until(|_| lines(host, "/calls") >= tries);
            tom.sees("For parents only");
        }
        assert!(
            host.calls()
                .iter()
                .any(|call| call.starts_with("pkexec ") && call.ends_with(" read"))
        );
        assert!(!tom.shows("Add…"));
    });
}

/// Léa adds her first child: she forgets the password, goes back to change
/// the name, closes the system's password window, and starts again
#[test]
fn a_parent_who_hesitates_adds_one_child() {
    let test = "people_use_tests::a_parent_who_hesitates_adds_one_child";
    on_a_new_account(test, |host| {
        use_check::gives_all(host);
        i18n::init(&i18n::PARENTAL);
        gives(host, "pkexec", "exit 126");
        let mut lea = Person::<App>::opens(PARENT, SIZE);
        lea.clicks("Add…");
        lea.fills("Name", "Tm");
        lea.clicks("Next");
        lea.sees("The password is missing.");
        // Cancelled: nothing is left of what was typed
        lea.clicks("Cancel");
        lea.clicks("Add…");
        lea.sees("The name and the password are missing.");
        lea.fills("Name", "Tm");
        lea.fills("Password", "moonlight");
        lea.presses(Named::Enter);
        lea.sees("Create");
        lea.clicks("Back");
        // Back to the first step, with what was typed
        lea.sees("Next");
        lea.clicks_field();
        lea.presses(Named::Backspace);
        lea.types("om");
        lea.clicks("Next");
        lea.clicks("Create");
        lea.until(|_| host.calls().iter().any(|call| call.contains("add-child")));
        // No password given: still there, and it can go again
        lea.sees("Create");
        assert!(!lea.shows("Tom"));
        gives(host, "pkexec", use_tests::HELPER_DOES);
        lea.clicks("Create");
        lea.sees("Limit screen time");
        lea.sees("Tom");
        let accounts = std::fs::read_to_string(host.path("/etc/passwd")).expect("accounts");
        assert_eq!(accounts.matches(":Tom:").count(), 1);

        // The rules removed by mistake: twice she thinks better of it
        for cancels in [true, false] {
            lea.clicks("More actions");
            lea.clicks("Remove the rules…");
            lea.sees("Remove the rules of Tom?");
            if cancels {
                lea.clicks("Cancel");
            } else {
                lea.presses(Named::Escape);
            }
            assert!(!lea.shows("Remove the rules of Tom?"));
        }
        assert!(Rules::load("tom").is_some());
        assert!(!host.calls().iter().any(|call| call.contains(" remove ")));
    });
}

/// The window closed while the account is made: what was chosen for it does
/// not come by itself, and that is what will be said
#[test]
fn a_window_closed_leaves_an_account_to_finish() {
    let test = "people_use_tests::a_window_closed_leaves_an_account_to_finish";
    on_a_new_account(test, |host| {
        use_check::gives_all(host);
        i18n::init(&i18n::PARENTAL);
        let makes = r#"while [ -d "$ROOT" ] && [ ! -e "$ROOT/go" ]; do sleep 0.02; done"#;
        for (picked, more) in [(false, "false"), (true, "true")] {
            gives(host, "pkexec", makes);
            let mut lea = Person::<App>::opens(PARENT, SIZE);
            lea.clicks("Add…");
            lea.fills("Name", "Tom");
            lea.fills("Password", "moonlight");
            lea.clicks("Next");
            if picked {
                let (app, ..) = parental_kids::KIDS_APPS[0];
                lea.window.app.kids.insert(app.to_owned());
            }
            let before = host.calls().len();
            lea.clicks("Create");
            lea.until(|_| {
                host.calls()[before..]
                    .iter()
                    .any(|call| call.contains("add-child"))
            });
            let left = lea.leaves_running(host);
            assert!(left.contains("\"title\":\"Add a child account\""), "{left}");
            assert!(left.contains(&format!("\"more\":{more}")), "{left}");
        }
        host.write("/go", "");
    });
}

/// The link above the title of "Add a child account": the first step again,
/// with what was typed, then the first page
#[test]
fn the_link_leads_out_of_adding_a_child() {
    let test = "people_use_tests::the_link_leads_out_of_adding_a_child";
    on_a_new_account(test, |host| {
        use_check::gives_all(host);
        i18n::init(&i18n::PARENTAL);
        let mut lea = Person::<App>::opens(PARENT, SIZE);
        lea.clicks("Add…");
        lea.fills("Name", "Tom");
        lea.fills("Password", "moonlight");
        lea.clicks("Next");
        lea.sees("Step 2 of 2: Tom’s rules, to start with");
        assert!(lea.presses_named("Step 1 of 2: the account"));
        lea.sees("Next");
        lea.clicks("Next");
        // On a small screen the end of the page is further down, but its
        // buttons are there
        lea.resizes(cosmic::iced::Size::new(SIZE.0, 600.0));
        assert_eq!(lea.sees("Create").hidden_by(), 0.0);
        assert_eq!(lea.sees("Back").hidden_by(), 0.0);
        lea.presses(Named::Escape);
        lea.sees("Next");
        assert!(lea.presses_named("Parental controls"));
        lea.sees("Each child gets an account with their own limits.");
        assert!(!host.calls().iter().any(|call| call.contains("add-child")));
    });
}

/// Léa double-clicks everything: her second click does nothing on the page,
/// the dialog or the menu that the first one opened or closed
#[test]
fn a_parent_who_double_clicks_changes_nothing_else() {
    let test = "people_use_tests::a_parent_who_double_clicks_changes_nothing_else";
    on_a_new_account(test, |host| {
        use_check::gives_all(host);
        tom(host);
        gives(host, "pkexec", use_tests::HELPER_DOES);
        let changes = || {
            let calls = host.calls();
            calls.iter().filter(|call| call.contains(" set ")).count()
        };
        let mut lea = Person::<App>::opens(PARENT, SIZE);
        lea.clicking = Clicking::TwiceAtOnce;
        lea.clicks("Tom");
        lea.sees("Limit screen time");
        lea.clicks("More actions");
        lea.clicks("Remove the rules…");
        lea.sees("Remove the rules of Tom?");
        lea.clicks("Cancel");
        lea.clicks("More time…");
        lea.clicks("Cancel");
        assert_eq!(changes(), 0);
        assert!(Rules::load("tom").expect("Tom's rules").limit_enabled);
        // The same button takes each click: twice 15 minutes, or an hour
        let limit = || Rules::load("tom").expect("Tom's rules").limits[0];
        let before = limit();
        lea.clicking = Clicking::Once;
        lea.clicks("More time");
        lea.until(|_| changes() == 1);
        let step = limit() - before;
        lea.clicking = Clicking::TwiceAtOnce;
        lea.clicks("More time");
        lea.until(|_| limit() == before + 3 * step);
        // One site less: the next one took its place under the pointer
        let mut rules = Rules::load("tom").expect("Tom's rules");
        rules.blocked_sites = ["one.org", "three.org", "two.org"].map(String::from).into();
        host.write("/var/lib/sterenn/parental-rules/tom.json", &rules.to_json());
        let mut lea = Person::<App>::opens(PARENT, SIZE);
        lea.clicks("Tom");
        lea.clicks_tab(1, 4, 5);
        lea.clicks_in("Other blocked sites", "Change…");
        lea.clicking = Clicking::TwiceSoon;
        lea.clicks("Remove one.org");
        lea.until(|_| Rules::load("tom").is_some_and(|rules| rules.blocked_sites.len() < 3));
        lea.sees("Remove three.org");
        let left = Rules::load("tom").expect("Tom's rules").blocked_sites;
        assert_eq!(
            left.into_iter().collect::<Vec<_>>(),
            ["three.org", "two.org"]
        );
    });
}

/// "More time…", then Enter: the time suggested is given, without a click on
/// its button. Held down, Enter gives it once
#[test]
fn enter_gives_the_time_suggested() {
    let test = "people_use_tests::enter_gives_the_time_suggested";
    on_a_new_account(test, |host| {
        use_check::gives_all(host);
        tom(host);
        let given = || {
            let calls = host.calls();
            calls.iter().filter(|call| call.contains("extend")).count()
        };
        let mut lea = Person::<App>::opens(PARENT, SIZE);
        lea.clicks("Tom");
        lea.clicks("More time…");
        lea.sees("Give 30 min");
        lea.holds_enter();
        lea.until(|lea| !lea.shows("Give 30 min"));
        assert_eq!(given(), 1);
    });
}

/// Léa gives more time, then tries to take it back behind the system's
/// password window: the time given goes on, and she stays on Tom's page
#[test]
fn more_time_under_way_cannot_be_left() {
    let test = "people_use_tests::more_time_under_way_cannot_be_left";
    on_a_new_account(test, |host| {
        use_check::gives_all(host);
        tom(host);
        let ways: [fn(&mut Person<App>); 3] = [
            |lea| lea.clicks("Cancel"),
            |lea| lea.presses(Named::Escape),
            |lea| lea.presses_with(Modifiers::ALT, Named::ArrowLeft),
        ];
        for way in ways {
            let typed = host.path("/typed");
            let _ = std::fs::remove_file(&typed);
            gives(
                host,
                "pkexec",
                r#"while [ ! -e "$ROOT/typed" ] && [ -d "$ROOT" ]; do sleep 0.02; done"#,
            );
            let mut lea = Person::<App>::opens(PARENT, SIZE);
            lea.clicks("Tom");
            lea.clicks("More time…");
            lea.clicks("Give 30 min");
            way(&mut lea);
            lea.sees("Give 30 min");
            std::fs::write(&typed, "").expect("the password");
            lea.until(|lea| lea.left() || !lea.shows("Give 30 min"));
            assert!(!lea.left(), "the window closes");
            lea.sees("Limit screen time");
        }
    });
}

/// The rules of a child are being erased while the parent goes on to add
/// another one: that page stays, with what was typed
#[test]
fn rules_erased_later_leave_the_page() {
    let test = "people_use_tests::rules_erased_later_leave_the_page";
    on_a_new_account(test, |host| {
        use_check::gives_all(host);
        tom(host);
        let erases = r#"until [ -e "$ROOT/went-on" ] || [ ! -d "$ROOT" ]; do sleep 0.01; done
            rm "$ROOT/var/lib/sterenn/parental-rules/tom.json""#;
        gives(host, "pkexec", erases);
        let mut lea = Person::<App>::opens(PARENT, SIZE);
        lea.clicks("Tom");
        lea.presses_named("More actions");
        lea.clicks("Remove the rules…");
        lea.clicks("Remove the rules");
        lea.presses(Named::Escape);
        lea.clicks("Add…");
        lea.fills("Name", "Paul");
        lea.sees("The password is missing.");
        host.write("/went-on", "");
        lea.until(|lea| {
            lea.window
                .app
                .accounts
                .iter()
                .all(|account| account.rules.is_none())
        });
        lea.sees("The password is missing.");
        // On the child's page, there is nothing left to show
        tom(host);
        let _ = std::fs::remove_file(host.path("/went-on"));
        gives(host, "pkexec", erases);
        let mut lea = Person::<App>::opens(PARENT, SIZE);
        lea.clicks("Tom");
        lea.presses_named("More actions");
        lea.clicks("Remove the rules…");
        lea.clicks("Remove the rules");
        let moments = lea.moments(|lea| {
            host.write("/went-on", "");
            lea.sees("Other accounts");
        });
        let first = moments
            .iter()
            .find(|texts| texts.contains(&"Add…".to_owned()));
        assert!(first.is_some_and(|texts| texts.contains(&"Other accounts".to_owned())));
    });
}

/// The rules could not be saved while the parent chooses a code: Escape
/// closes what says so, and the code typed stays
#[test]
fn a_code_typed_stays_under_what_did_not_work() {
    let test = "people_use_tests::a_code_typed_stays_under_what_did_not_work";
    on_a_new_account(test, |host| {
        use_check::gives_all(host);
        tom(host);
        let fails =
            r#"until [ -e "$ROOT/went-on" ] || [ ! -d "$ROOT" ]; do sleep 0.01; done; exit 1"#;
        gives(host, "pkexec", fails);
        let ways: [fn(&mut Person<App>); 2] = [
            |lea| lea.presses(Named::Escape),
            |lea| lea.presses_with(Modifiers::ALT, Named::ArrowLeft),
        ];
        for way in ways {
            let _ = std::fs::remove_file(host.path("/went-on"));
            let mut lea = Person::<App>::opens(PARENT, SIZE);
            lea.clicks("Tom");
            lea.clicks("Limit screen time");
            lea.presses(Named::Escape);
            lea.clicks("Choose…");
            lea.types("1234");
            lea.fills("Once more", "1243");
            host.write("/went-on", "");
            lea.sees("“Saving the settings” did not work");
            way(&mut lea);
            assert!(!lea.shows("“Saving the settings” did not work"));
            lea.sees("The two codes are not the same.");
        }
        // Over the ⋯ menu, which closes with it
        let _ = std::fs::remove_file(host.path("/went-on"));
        let mut lea = Person::<App>::opens(PARENT, SIZE);
        lea.clicks("Tom");
        lea.clicks("Limit screen time");
        lea.presses_named("More actions");
        assert!(lea.window.app.menu.is_some());
        host.write("/went-on", "");
        lea.sees("“Saving the settings” did not work");
        lea.presses(Named::Escape);
        assert!(lea.window.app.menu.is_none() && lea.window.app.card.is_none());
    });
}

/// 500 sites in a list: one more is not taken, said, and stays typed. A
/// site removed makes room for it
#[test]
fn a_full_list_of_sites_says_so() {
    let test = "people_use_tests::a_full_list_of_sites_says_so";
    on_a_new_account(test, |host| {
        use_check::gives_all(host);
        tom(host);
        gives(host, "pkexec", HELPER_DOES);
        gives(host, "date", r#"exec /usr/bin/date "$@""#);
        let full = Rules {
            only_allowed: true,
            allowed_sites: (0..parental_sites::MAX_SITES)
                .map(|site| format!("s{site}.example"))
                .collect(),
            ..Rules::default()
        };
        host.write("/var/lib/sterenn/parental-rules/tom.json", &full.to_json());
        let refused = parental_sites::Attempt {
            site: "games.example".to_owned(),
            unix: u64::try_from(Now::read().expect("the time").unix).expect("a time"),
        };
        host.write(
            "/var/lib/sterenn/parental-controls/tom.refused",
            &parental_sites::attempts_json(&[refused]),
        );
        let allowed = || Rules::load("tom").expect("Tom's rules").allowed_sites;
        let mut lea = Person::<App>::opens(PARENT, SIZE);
        lea.is_answered(Message::OpenSites(
            "tom".to_owned(),
            parental_pages::SiteList::Allowed,
        ));
        lea.sees("500 sites at most. Remove one to add another.");
        lea.types("atlas.example");
        lea.presses(Named::Enter);
        lea.is_answered(Message::AllowRefused("games.example".to_owned()));
        assert_eq!(allowed(), full.allowed_sites);
        lea.sees("games.example");
        lea.is_answered(Message::RemoveSite("s7.example".to_owned()));
        assert!(!lea.shows("500 sites at most. Remove one to add another."));
        lea.clicks("Add");
        lea.until(|_| allowed().contains("atlas.example"));
        assert_eq!(allowed().len(), parental_sites::MAX_SITES);
    });
}

/// A finger that flicks the page up again from the same place goes on
/// scrolling it: this is no double click
#[test]
fn a_finger_scrolls_again_at_once() {
    let test = "people_use_tests::a_finger_scrolls_again_at_once";
    on_a_new_account(test, |host| {
        use_check::gives_all(host);
        tom(host);
        let scrolled = |times: u64| {
            let mut lea = Person::<App>::opens(PARENT, (760.0, 400.0));
            lea.clicks("Tom");
            let top = lea.sees("Limit screen time").at.y;
            // (on the words of a row, which its switch takes)
            lea.flicks(Point::new(100.0, 330.0), times, 300);
            top - lea.sees("Limit screen time").at.y
        };
        let once = scrolled(1);
        assert!(once > 20.0, "{once}");
        assert_eq!(scrolled(2), 2.0 * once);
    });
}

/// Three apps: one to draw, a game from 12 years, and a terminal. Tom has
/// installed one more for himself
fn apps(host: &Host) {
    let shared = "/usr/share/applications";
    for (id, name, kind) in [
        ("org.tuxpaint.Tuxpaint", "Tux Paint", "Education;"),
        (
            "com.system76.CosmicTerm",
            "Terminal",
            "System;TerminalEmulator;",
        ),
    ] {
        host.write(
            &format!("{shared}/{id}.desktop"),
            &format!(
                "[Desktop Entry]\nType=Application\nName={name}\nExec={id}\nCategories={kind}\n"
            ),
        );
    }
    let game = "org.supertuxkart.SuperTuxKart";
    host.write(
        &format!("/var/lib/flatpak/exports/share/applications/{game}.desktop"),
        &format!("[Desktop Entry]\nType=Application\nName=Kart\nExec=flatpak run {game}\nX-Flatpak={game}\nCategories=Game;\n"),
    );
    host.write(
        &format!(
            "/var/lib/flatpak/app/{game}/current/active/files/share/metainfo/{game}.metainfo.xml"
        ),
        r#"<component><content_rating type="oars-1.1">
            <content_attribute id="violence-realistic">moderate</content_attribute>
        </content_rating></component>"#,
    );
    host.write(
        "/var/lib/sterenn/parental-controls/tom.own-flatpaks",
        r#"["net.sourceforge.chromium-bsu"]"#,
    );
}

/// The apps of a child: the usual ones at first, then those that the parent
/// chooses, a mistake taken back
#[test]
fn a_parent_chooses_the_apps() {
    let test = "people_use_tests::a_parent_chooses_the_apps";
    on_a_new_account(test, |host| {
        use_check::gives_all(host);
        tom(host);
        apps(host);
        gives(host, "pkexec", HELPER_DOES);
        let allowed = || {
            let rules = Rules::load("tom").expect("Tom's rules");
            assert!(rules.apps_enabled);
            rules.allowed_apps.into_iter().collect::<Vec<_>>()
        };
        let (paint, kart) = ("org.tuxpaint.Tuxpaint", "org.supertuxkart.SuperTuxKart");
        let mut lea = Person::<App>::opens(PARENT, SIZE);
        lea.clicks("Tom");
        lea.clicks_tab(1, 3, 5);
        lea.clicks("Apps validated by a parent");
        lea.sees("2 of 4.");
        assert_eq!(allowed(), [kart, paint]);

        lea.clicks("Choose…");
        lea.sees("2 allowed out of 4");
        lea.sees("Can run commands that the rules do not check.");
        lea.clicks("Terminal");
        lea.sees("3 allowed out of 4");
        lea.presses(Named::Escape);
        lea.sees("A terminal is allowed");
        lea.clicks("Block it");
        lea.sees("2 of 4.");
        assert_eq!(allowed(), [kart, paint]);

        // All of them at once, or those found by their name, then a mistake
        // undone
        lea.clicks("Choose…");
        lea.sees("2 allowed out of 4");
        lea.clicks("Block all");
        lea.until(|_| allowed().is_empty());
        lea.clicks_in_message();
        lea.until(|_| allowed() == [kart, paint]);
        lea.clicks_field();
        lea.types("kart");
        lea.sees("One app found");
        lea.sees("9+");
        lea.clicks("Block all");
        lea.until(|_| allowed() == [paint]);
        lea.clicks_in_message();
        lea.until(|_| allowed() == [kart, paint]);
    });
}
