// Parental controls, used as a person does (use_check.rs)

use super::*;
use cosmic::iced::keyboard::{Modifiers, key::Named};
use press_check::nothing_goes_wrong;
use sterenn_apps::host::Host;
use use_check::{Person, gives, on_a_new_account};

pub(super) const PARENT: Mode = Mode::Parent {
    user: None,
    tab: None,
    family: false,
    add: false,
    checkup: false,
    apps: false,
};

/// What the root helper keeps of a child: the account, then its rules
pub(super) const HELPER_DOES: &str = r#"
    rules="$ROOT/var/lib/sterenn/parental-rules"
    mkdir -p "$rules"
    case $2 in
        add-child)
            read -r password
            [ "${#password}" -ge 4 ] || exit 1
            echo "$3:x:1001:1001:$4:/home/$3:/bin/bash" >> "$ROOT/etc/passwd"
            cat > "$rules/$3.json" ;;
        set) read -r new && echo "$new" | tee "$rules/$3.json" ;;
    esac"#;

/// Léa's child Tom has limits
pub(super) fn tom(host: &Host) {
    i18n::init(&i18n::PARENTAL);
    host.write(
        "/etc/passwd",
        "lea:x:1000:1000:Léa:/home/lea:/bin/bash\ntom:x:1001:1001:Tom:/home/tom:/bin/bash\n",
    );
    let rules = Rules::default().to_json();
    host.write("/var/lib/sterenn/parental-rules/tom.json", &rules);
    links(host);
}

/// Another computer answers at once when a parent links it
fn links(host: &Host) {
    let does = r#"[ "$2" != link ] || echo "linked Office""#;
    use_check::gives(host, "pkexec", does);
}

#[test]
fn a_family_can_press_everything() {
    let test = "use_tests::a_family_can_press_everything";
    nothing_goes_wrong::<App>(test, SIZE, tom, || PARENT);
}

#[test]
fn a_new_parent_can_press_everything() {
    let test = "use_tests::a_new_parent_can_press_everything";
    let nobody = |host: &Host| {
        i18n::init(&i18n::PARENTAL);
        links(host);
    };
    nothing_goes_wrong::<App>(test, SIZE, nobody, || PARENT);
}

#[test]
fn more_time_can_be_pressed() {
    let test = "use_tests::more_time_can_be_pressed";
    let tom_and_a_code = |host: &Host| {
        tom(host);
        host.write("/var/lib/sterenn/parental-rules/code.hash", "");
    };
    nothing_goes_wrong::<App>(test, SMALL, tom_and_a_code, || Mode::MoreTime);
}

/// The accounts are slow to read: the child's window does not call him by
/// his user name meanwhile
#[test]
fn a_child_is_called_by_name() {
    on_a_new_account("use_tests::a_child_is_called_by_name", |host| {
        use_check::gives_all(host);
        tom(host);
        gives(
            host,
            "getent",
            r#"while [ ! -e "$ROOT/read" ] && [ -d "$ROOT" ]; do sleep 0.02; done
            cat "$ROOT/etc/$1""#,
        );
        for (mode, title) in [
            (Mode::MoreTime, "More time for {}"),
            (
                Mode::Ask(parental_requests::Item::time(
                    parental_requests::Time::Minutes(30, false),
                )),
                "{} asks for more time",
            ),
        ] {
            let _ = std::fs::remove_file(host.path("/read"));
            let mut lea = Person::<App>::opens(mode, SMALL);
            assert!(!lea.shows(&title.replace("{}", "lea")));
            host.write("/read", "");
            lea.sees(&title.replace("{}", "Léa"));
        }
    });
}

/// In the child's session, a parent types their password or the code without
/// a click in its field, a second time too
#[test]
fn a_parent_types_at_once_for_more_time() {
    let test = "use_tests::a_parent_types_at_once_for_more_time";
    on_a_new_account(test, |host| {
        use_check::gives_all(host);
        tom(host);
        // The service: what was typed is wrong
        gives(host, "pkexec", r#"cat > "$ROOT/typed"; echo 1; exit 10"#);
        let gives_time = |secrets: [&str; 2], wrong: &str| {
            let mut tom = Person::<App>::opens(Mode::MoreTime, SMALL);
            tom.clicks("Give 30 min");
            for secret in secrets {
                tom.types(secret);
                tom.presses(Named::Enter);
                tom.sees(wrong);
                let typed = std::fs::read_to_string(host.path("/typed")).expect("a secret");
                assert!(typed.contains(secret), "{typed}");
            }
        };
        gives_time(["moonlight", "sunshine"], "Wrong password. 1 try left.");
        host.write("/var/lib/sterenn/parental-rules/code.hash", "");
        gives_time(["1234", "5678"], "Wrong code. 1 try left.");
    });
}

/// Too many wrong codes: none for a while, a parent's password still works
#[test]
fn a_password_goes_after_too_many_codes() {
    let test = "use_tests::a_password_goes_after_too_many_codes";
    on_a_new_account(test, |host| {
        use_check::gives_all(host);
        tom(host);
        host.write("/var/lib/sterenn/parental-rules/code.hash", "");
        gives(host, "date", r#"exec /usr/bin/date "$@""#);
        let until = parental_code_view::now_unix() + 600;
        gives(
            host,
            "pkexec",
            &format!(
                r#"
                case "$*" in
                    *--waits*) echo 0 0 ;;
                    *--parent*) cat > "$ROOT/typed" ;;
                    *) echo {until}; exit 11 ;;
                esac"#
            ),
        );
        let mut tom = Person::<App>::opens(Mode::MoreTime, SMALL);
        tom.clicks("Give 30 min");
        tom.types("1234");
        tom.clicks("Confirm");
        let clock = Now::read().expect("the time").clock_of(until);
        let wait = format!("Too many tries. A new code is possible at {clock}.");
        tom.sees(&wait);
        // Back and forth between the two steps
        tom.clicks("Use a parent’s password");
        tom.clicks("Back");
        tom.sees(&wait);
        tom.clicks("Use a parent’s password");
        tom.types("moonlight");
        tom.presses(Named::Enter);
        tom.until(|tom| tom.left());
        let typed = std::fs::read_to_string(host.path("/typed")).expect("a password");
        assert!(typed.ends_with("moonlight\n"), "{typed}");
    });
}

#[test]
fn a_child_is_added() {
    on_a_new_account("use_tests::a_child_is_added", |host| {
        i18n::init(&i18n::PARENTAL);
        use_check::gives_all(host);
        gives(host, "pkexec", HELPER_DOES);
        let mut lea = Person::<App>::opens(PARENT, SIZE);
        lea.clicks("Add…");
        lea.sees("The name and the password are missing.");
        lea.fills("Name", "Tom");
        lea.sees("The password is missing.");
        lea.fills("Password", "moonlight");
        lea.clicks("Next");
        // Tom's page, with the limits that a new child gets, and never with
        // his user name
        lea.never_back("tom", |lea| {
            lea.clicks("Create");
            lea.sees("Limit screen time");
            lea.sees("Monday, 2 h");
        });
        let rules = || Rules::load("tom").expect("Tom's rules");
        assert!(!rules().warn_only);

        lea.clicks("Only warn");
        lea.sees("Only a warning. The extra time shows in the history.");
        lea.until(|_| rules().warn_only);

        lea.clicks("More time…");
        lea.clicks("1 h");
        lea.clicks("Give 1 h");
        lea.sees("Limit screen time");
        let given = |call: &String| call.starts_with("pkexec ") && call.contains("-extend tom 60 ");
        lea.until(|_| host.calls().iter().any(given));
    });
}

/// Another parent turned the web filter off while Tom's page is open here:
/// the helper is told what the rules were made from, and what it wrote is
/// what the next change is made from
#[test]
fn what_another_parent_changed_stays() {
    let test = "use_tests::what_another_parent_changed_stays";
    on_a_new_account(test, |host| {
        use_check::gives_all(host);
        tom(host);
        let writes = r#"[ "$2" != set ] || { cat > "$ROOT/new" && mv "$ROOT/new" "$ROOT/given"
            head -n 1 "$ROOT/given" | sed 's/"web_filter":true/"web_filter":false/' \
                | tee "$ROOT/var/lib/sterenn/parental-rules/tom.json"; }"#;
        gives(host, "pkexec", writes);
        let given = || {
            let given = std::fs::read_to_string(host.path("/given")).unwrap_or_default();
            given
                .lines()
                .filter_map(Rules::from_json)
                .collect::<Vec<_>>()
        };
        let mut lea = Person::<App>::opens(PARENT, SIZE);
        lea.clicks("Tom");
        lea.clicks("Only warn");
        lea.until(|_| given().len() == 2);
        let (new, before) = (&given()[0], &given()[1]);
        assert!(new.warn_only && new.web_filter);
        assert_eq!(*before, Rules::default());
        lea.clicks("Close the session");
        lea.until(|_| given().first().is_some_and(|new| !new.warn_only));
        let (new, before) = (&given()[0], &given()[1]);
        assert!(!new.web_filter);
        assert!(before.warn_only && !before.web_filter);
    });
}

/// The cross of a site removes it at once. Undo brings it back, to the same
/// child and the same list, whatever page shows by then
#[test]
fn a_site_removed_comes_back() {
    let test = "use_tests::a_site_removed_comes_back";
    on_a_new_account(test, |host| {
        use_check::gives_all(host);
        tom(host);
        gives(host, "pkexec", HELPER_DOES);
        let ecole = "xn--cole-9oa.fr";
        let rules = Rules {
            blocked_sites: [ecole, "games.com"].map(str::to_owned).into(),
            ..Rules::default()
        };
        host.write("/var/lib/sterenn/parental-rules/tom.json", &rules.to_json());
        let blocked = || Rules::load("tom").expect("Tom's rules").blocked_sites;
        let mut lea = Person::<App>::opens(PARENT, SIZE);
        lea.clicks("Tom");
        lea.clicks_tab(1, 4, 5);
        lea.sees("games.com, école.fr");
        lea.clicks_in("Other blocked sites", "Change…");
        lea.sees("Sites blocked for Tom");
        assert!(lea.presses_named("Remove école.fr"));
        lea.until(|_| !blocked().contains(ecole));
        lea.presses(Named::Escape);
        lea.presses(Named::Escape);
        lea.sees("Add a child account");
        lea.clicks_in_message();
        lea.until(|_| blocked() == rules.blocked_sites);
    });
}

/// "Block browser VPNs" shows with a filter that a VPN gets around, and says
/// what turning it off means. The list of applications then warns about a
/// browser whose VPN nothing blocks.
#[test]
fn a_parent_allows_the_vpns_of_browsers() {
    let test = "use_tests::a_parent_allows_the_vpns_of_browsers";
    on_a_new_account(test, |host| {
        use_check::gives_all(host);
        tom(host);
        gives(host, "pkexec", HELPER_DOES);
        let opera = "com.opera.Opera";
        host.write(
            &format!("/var/lib/flatpak/exports/share/applications/{opera}.desktop"),
            &format!(
                "[Desktop Entry]\nType=Application\nName=Opera\nExec={opera}\nX-Flatpak={opera}\n"
            ),
        );
        let vpns = "Block browser VPNs";
        let rules = || Rules::load("tom").expect("Tom's rules");
        let mut lea = Person::<App>::opens(PARENT, SIZE);
        lea.clicks("Tom");
        lea.clicks_tab(1, 4, 5);
        lea.sees("Built-in VPN and VPN extensions. Other extensions stay allowed.");
        lea.clicks(vpns);
        lea.sees("Off: a VPN gets around the web filter.");
        lea.until(|_| rules().browser_vpns);
        lea.clicks(vpns);
        lea.sees("Built-in VPN and VPN extensions. Other extensions stay allowed.");
        lea.until(|_| !rules().browser_vpns);

        // With the filter, with only a list of sites, without any of them
        for (web_filter, only_allowed) in [(true, false), (true, true), (false, false)] {
            let around = web_filter && !only_allowed;
            let rules = Rules {
                web_filter,
                only_allowed,
                apps_enabled: true,
                ..Rules::default()
            };
            host.write("/var/lib/sterenn/parental-rules/tom.json", &rules.to_json());
            let mut lea = Person::<App>::opens(PARENT, SIZE);
            lea.clicks("Tom");
            lea.clicks_tab(1, 4, 5);
            lea.sees("Block unsuitable websites");
            assert_eq!(lea.shows(vpns), around, "{web_filter} {only_allowed}");
            lea.clicks_tab(1, 3, 5);
            lea.clicks("Choose…");
            lea.sees("Opera");
            let warned = lea.shows("A VPN in it gets around the web filter.");
            assert_eq!(warned, around, "{web_filter} {only_allowed}");
        }
    });
}

/// The narrowest window has the whole width of a page: a child's five tabs
/// have the room their names need (tests::tab_names_fit)
#[test]
fn the_tabs_keep_their_room() {
    on_a_new_account("use_tests::the_tabs_keep_their_room", |host| {
        use_check::gives_all(host);
        tom(host);
        let mut lea = Person::<App>::opens(PARENT, parental_view::NARROW);
        lea.clicks("Tom");
        lea.sees("Limit screen time");
        assert_eq!(lea.tabs_width(1), 640.0);
    });
}

/// The "?" of the first page: the parents' part of the guide
#[test]
fn the_guide_opens_from_the_first_page() {
    on_a_new_account("use_tests::the_guide_opens_from_the_first_page", |host| {
        use_check::gives_all(host);
        tom(host);
        let mut lea = Person::<App>::opens(PARENT, SIZE);
        assert!(lea.presses_named("Help on this app"));
        let guide = "sterenn-docs docs/parental/".to_owned();
        lea.until(|_| host.calls().iter().any(|call| call.ends_with(&guide)));
    });
}

/// The password window closed without a password: the rules stay, and the
/// page says so
#[test]
fn no_password_changes_nothing() {
    on_a_new_account("use_tests::no_password_changes_nothing", |host| {
        use_check::gives_all(host);
        tom(host);
        gives(host, "pkexec", "exit 126");
        let mut lea = Person::<App>::opens(PARENT, SIZE);
        lea.clicks("Tom");
        lea.clicks("Only warn");
        lea.sees("Close the session, current choice");
        // Neither does a toast say that something changed
        let rules = Rules {
            blocked_sites: ["games.com".to_owned()].into(),
            ..Rules::default()
        };
        host.write("/var/lib/sterenn/parental-rules/tom.json", &rules.to_json());
        gives(
            host,
            "pkexec",
            "until [ -e $ROOT/dismissed ]; do sleep 0.1; done; exit 126",
        );
        let mut lea = Person::<App>::opens(PARENT, SIZE);
        lea.clicks("Tom");
        lea.clicks_tab(1, 4, 5);
        lea.clicks_in("Other blocked sites", "Change…");
        assert!(lea.presses_named("Remove games.com"));
        let toasts = |lea: &mut Person<App>| {
            // (they are known once drawn)
            lea.texts();
            lea.window.app.toasts.undos().len()
        };
        lea.until(|lea| toasts(lea) == 1);
        host.write("/dismissed", "");
        lea.until(|lea| toasts(lea) == 0);
        lea.sees("games.com");
        assert_eq!(Rules::load("tom"), Some(rules));
    });
}

/// Saturday 26 December 2026, 17:00
const NOW: u64 = 1_798_304_400;
const TODAY: &str = "2026-12-26";

/// What Tom asks for, the oldest first. Each answer that the helper gives
/// takes the first one away, "undo" puts it back
fn tom_asks(host: &Host, items: &[(&str, &str)]) {
    use parental_requests::{Item, Requests};
    let mut requests = Requests::default();
    for (index, (kind, name)) in items.iter().enumerate() {
        let item = Item::new(kind, name).expect("a request");
        let asked = NOW - 3600 + 60 * index as u64;
        requests.ask(item, asked, TODAY).expect("a request");
    }
    let state = "/var/lib/sterenn/parental-controls";
    for answered in 0..=items.len() {
        let left = Requests {
            waiting: requests.waiting[answered..].to_vec(),
            answered: Vec::new(),
        };
        host.write(&format!("{state}/left-{answered}"), &left.to_json());
    }
    host.write(&format!("{state}/tom.requests"), &requests.to_json());
    host.write(&format!("{state}/answered"), "0");
    gives(host, "date", &format!("echo {TODAY} 17 00 6 {NOW}"));
    gives(
        host,
        "pkexec",
        r#"
        cd "$ROOT/var/lib/sterenn/parental-controls"
        cat > name
        answered="$(cat answered)"
        for word; do :; done
        case $word in
            undo) answered=$((answered - 1)) ;;
            *) answered=$((answered + 1)) ;;
        esac
        echo "$answered" > answered
        cp "left-$answered" tom.requests"#,
    );
}

/// The parent answers each request of the first page: no, then taken back,
/// for good, for today, and more time
#[test]
fn a_childs_requests_are_answered() {
    let test = "use_tests::a_childs_requests_are_answered";
    on_a_new_account(test, |host| {
        use_check::gives_all(host);
        tom(host);
        let asks = [
            ("site", "scratch.mit.edu"),
            ("app", "org.kde.gcompris"),
            ("time", "60"),
        ];
        tom_asks(host, &asks);
        let last = || {
            let mut calls = host.calls();
            calls.retain(|call| call.starts_with("pkexec "));
            calls.pop().unwrap_or_default()
        };
        let named = || {
            std::fs::read_to_string(host.path("/var/lib/sterenn/parental-controls/name"))
                .expect("a name")
        };
        let mut lea = Person::<App>::opens(PARENT, SIZE);
        lea.sees("Tom asks for scratch.mit.edu");
        lea.clicks("Refuse");
        lea.sees("Tom asks for Gcompris");
        lea.until(|_| last().ends_with(" answer tom site - no"));
        assert_eq!(named(), "scratch.mit.edu\n");
        lea.clicks_in_message();
        lea.sees("Tom asks for scratch.mit.edu");
        lea.until(|_| last().ends_with(" answer tom site - undo"));

        lea.clicks("Allow…");
        lea.sees("Allow scratch.mit.edu for Tom?");
        lea.clicks("Always");
        lea.sees(
            "The site joins Tom’s allowed sites. You can remove it on their page, Internet tab.",
        );
        lea.never_back("Tom asks for scratch.mit.edu", |lea| {
            lea.clicks("Allow");
            lea.sees("Tom asks for Gcompris");
        });
        lea.until(|_| last().ends_with(" answer tom site - always"));

        lea.clicks("Allow…");
        lea.sees("Allow Gcompris for Tom?");
        lea.clicks("Cancel");
        lea.clicks("Allow…");
        lea.clicks("Allow");
        lea.sees("Tom asks for 1 h more");
        lea.until(|_| last().ends_with(" answer tom app - today"));
        assert_eq!(named(), "org.kde.gcompris\n");

        // Half of what he asks for
        lea.clicks("Give…");
        lea.clicks("30 min");
        lea.clicks("Give 30 min");
        lea.sees("2 points to check");
        lea.until(|_| last().ends_with(" answer tom time - today"));
        assert_eq!(named(), "30\n");
    });
}

/// Tom asks at bedtime for a day without a limit: the 30 min that his mother
/// gives instead are for tonight
#[test]
fn an_amount_given_at_bedtime_is_for_tonight() {
    let test = "use_tests::an_amount_given_at_bedtime_is_for_tonight";
    on_a_new_account(test, |host| {
        use_check::gives_all(host);
        tom(host);
        tom_asks(host, &[("time", "day")]);
        gives(
            host,
            "date",
            &format!("echo {TODAY} 22 00 6 {}", NOW + 5 * 3600),
        );
        let mut lea = Person::<App>::opens(PARENT, SIZE);
        lea.clicks("Give…");
        lea.clicks("30 min");
        lea.sees("Bedtime (21:30) does not apply to this time.");
        lea.clicks("Give 30 min");
        let name = host.path("/var/lib/sterenn/parental-controls/name");
        lea.until(|_| std::fs::read_to_string(&name).is_ok_and(|name| name == "30-late\n"));
    });
}

/// With 500 sites allowed already, a site asked for opens today only: for
/// good, there is no room and the dialog says so
#[test]
fn a_full_list_takes_no_site_for_good() {
    let test = "use_tests::a_full_list_takes_no_site_for_good";
    on_a_new_account(test, |host| {
        use_check::gives_all(host);
        tom(host);
        tom_asks(host, &[("site", "scratch.mit.edu")]);
        let full = Rules {
            only_allowed: true,
            allowed_sites: (0..parental_sites::MAX_SITES)
                .map(|site| format!("s{site}.example"))
                .collect(),
            ..Rules::default()
        };
        host.write("/var/lib/sterenn/parental-rules/tom.json", &full.to_json());
        let answers = || {
            let mut calls = host.calls();
            calls.retain(|call| call.starts_with("pkexec ") && call.contains(" answer "));
            calls
        };
        let full = "500 sites at most. Remove one to add another.";
        let mut lea = Person::<App>::opens(PARENT, SIZE);
        lea.clicks("Allow…");
        lea.clicks("Always");
        lea.sees(full);
        lea.is_answered(Message::Answer(AnswerMessage::Allow));
        lea.sees(full);
        assert_eq!(answers(), Vec::<String>::new());
        lea.clicks("Today");
        lea.sees("Until midnight. Tomorrow, the site is blocked again.");
        lea.clicks("Allow");
        lea.until(|_| !answers().is_empty());
        assert!(answers()[0].ends_with(" answer tom site - today"));
    });
}

/// What the service wrote of Tom's screen time, on a Saturday: today, the
/// two days it used the computer this week, one of the month before
fn tom_played(host: &Host) {
    let state = "/var/lib/sterenn/parental-controls";
    let hours: Vec<u32> = (0..24)
        .map(|hour| match hour {
            10 => 1800,
            14 => 3600,
            _ => 0,
        })
        .collect();
    host.write(
        &format!("{state}/tom.json"),
        &serde_json::json!({
            "today": {
                "date": TODAY, "weekday": 6, "seconds": 5400, "hours": hours,
                "apps": {"org.mozilla.firefox": 3600, "org.kde.gcompris": 900, "org.example.short": 30},
            },
            "history": [
                {"date": "2026-12-22", "weekday": 2, "seconds": 3600, "apps": {}},
                {"date": "2026-12-25", "weekday": 5, "seconds": 8400, "over": 1200,
                 "apps": {"org.kde.krita": 8400}},
            ],
        })
        .to_string(),
    );
    host.write(
        &format!("{state}/tom.history/2026-11.json"),
        r#"[{"date": "2026-11-30", "weekday": 1, "seconds": 7200, "apps": {}}]"#,
    );
    // An hour given from the parent's account, half an hour on Tom's screen
    let (hour, half) = (NOW - 7200, NOW - 3600);
    host.write(
        &format!("{state}/tom.extra"),
        &format!("{hour} 60\n{half} 30\n"),
    );
    host.write(
        &format!("{state}/code-attempts"),
        &format!("{} tom right password\n", half - 5),
    );
    gives(host, "date", &format!("echo {TODAY} 17 00 6 {NOW}"));
}

/// The parent looks back at what Tom did: today, the week, a day of it, the
/// month, the months before
#[test]
fn a_childs_history_is_looked_at() {
    let test = "use_tests::a_childs_history_is_looked_at";
    on_a_new_account(test, |host| {
        use_check::gives_all(host);
        tom(host);
        let rules = Rules {
            limit_enabled: true,
            limits: [120; 7],
            warn_only: true,
            ..Rules::default()
        };
        host.write("/var/lib/sterenn/parental-rules/tom.json", &rules.to_json());
        tom_played(host);
        let mut lea = Person::<App>::opens(PARENT, SIZE);
        lea.clicks("Tom");
        lea.clicks_tab(1, 5, 5);
        lea.sees("Total: 1 h 30 min of 3 h 30 min");
        // The applications, then what was in front less than a minute
        lea.sees("Firefox");
        lea.sees("Desktop, menus and other apps");
        lea.sees("Today at 15:00 · From a parent’s account");
        lea.sees("Today at 16:00 · Typed on the child’s screen");

        assert!(lea.presses_named("Previous period"));
        lea.sees("Yesterday");
        lea.sees("Total: 2 h 20 min");
        lea.sees(" · 20 min over");
        lea.sees("No detail by hour for this day.");
        assert!(!lea.shows("More time given"));

        // The week of that day, and another of its days
        lea.clicks_tab(2, 2, 3);
        lea.sees("This week");
        lea.sees("Total: 4 h 50 min · Average: 1 h 36 min a day");
        lea.sees(" · 1 day over the limit, 20 min in all");
        assert!(lea.presses_named("Tue 22, 1 h"));
        lea.sees("Tue, December 22");
        lea.sees("Total: 1 h");

        // The month before, where the history starts
        lea.clicks_tab(2, 3, 3);
        lea.sees("December 2026");
        assert!(lea.presses_named("Previous period"));
        lea.sees("November 2026");
        lea.sees("Total: 2 h · Average: 2 h a day");
        assert!(!lea.presses_named("Previous period"));
        lea.clicks("Today");
        lea.sees("December 2026");
        assert!(!lea.presses_named("Next period"));
    });
}

/// The parental code, from the choice of one to its removal
#[test]
fn a_parental_code_is_chosen() {
    let test = "use_tests::a_parental_code_is_chosen";
    on_a_new_account(test, |host| {
        use_check::gives_all(host);
        tom(host);
        gives(
            host,
            "pkexec",
            r#"
            code="$ROOT/var/lib/sterenn/parental-rules/code.hash"
            case $2 in
                set-code) cat > "$ROOT/typed"; echo hash > "$code" ;;
                remove-code) rm "$code" ;;
            esac"#,
        );
        let typed = || std::fs::read_to_string(host.path("/typed")).unwrap_or_default();
        let mut lea = Person::<App>::opens(PARENT, SIZE);
        lea.clicks("Choose…");
        lea.sees("Choose a parental code");
        lea.types("1234");
        lea.fills("Once more", "1243");
        lea.sees("The two codes are not the same.");
        lea.clicks("Save");
        assert_eq!(typed(), "");
        lea.fills("Once more", "");
        lea.presses_letter(Modifiers::CTRL, "a");
        // (a letter is not a digit)
        lea.types("12a34");
        lea.sees("Avoid your phone’s code and birth dates.");
        lea.clicks("Save");
        lea.clicks("Change…");
        assert_eq!(typed(), "1234\n");
        lea.sees("A code is chosen. It only gives more time to a child.");
        lea.types("654321");
        lea.fills("Once more", "654321");
        lea.presses(Named::Enter);
        lea.until(|_| typed() == "654321\n");

        lea.clicks("Change…");
        lea.clicks("Remove the code");
        lea.sees("Choose…");
    });
}

/// The code could not be saved while the parent went on to another page,
/// which has a field too
#[test]
fn a_code_is_tried_again_over_another_page() {
    let test = "use_tests::a_code_is_tried_again_over_another_page";
    on_a_new_account(test, |host| {
        use_check::gives_all(host);
        tom(host);
        let fails = r#"until [ -e "$ROOT/went-on" ]; do sleep 0.01; done; exit 1"#;
        gives(host, "pkexec", fails);
        let mut lea = Person::<App>::opens(PARENT, SIZE);
        lea.clicks("Choose…");
        lea.types("1234");
        lea.presses(Named::Tab);
        lea.types("1234");
        lea.presses(Named::Enter);
        lea.clicks("Add…");
        lea.sees("The name and the password are missing.");
        host.write("/went-on", "");
        lea.clicks("Try again");
        lea.sees("Choose a parental code");
        lea.types("12");
        lea.presses(Named::Escape);
        lea.sees("The name and the password are missing.");
        lea.fills("Name", "Paul");
        lea.sees("The password is missing.");
    });
}

/// Two parents: the one chosen, with the mouse or the keyboard alone, types
/// their password
#[test]
fn a_parent_is_chosen() {
    let test = "use_tests::a_parent_is_chosen";
    on_a_new_account(test, |host| {
        use_check::gives_all(host);
        tom(host);
        let accounts = std::fs::read_to_string(host.path("/etc/passwd")).expect("accounts");
        let marie = "marie:x:1002:1002:Marie:/home/marie:/bin/bash\n";
        host.write("/etc/passwd", &(accounts + marie));
        host.write("/etc/group", "wheel:x:10:lea,marie\n");
        let answers = r#"echo "$*" > "$ROOT/asked"; cat > "$ROOT/typed"; echo 2; exit 10"#;
        gives(host, "pkexec", answers);
        let read = |file: &str| std::fs::read_to_string(host.path(file)).expect("an answer");

        let mut tom = Person::<App>::opens(Mode::MoreTime, SMALL);
        tom.clicks("Give 30 min");
        tom.clicks("Marie");
        tom.types("moonlight");
        tom.clicks("Confirm");
        tom.sees("Wrong password. 2 tries left.");
        assert!(
            read("/asked").contains("--parent marie "),
            "{}",
            read("/asked")
        );
        assert!(read("/typed").ends_with("moonlight\n"));
        tom.clicks("Back");
        tom.sees("Give 30 min");

        let mut tom = Person::<App>::opens(Mode::MoreTime, SMALL);
        tom.presses(Named::Enter);
        tom.sees("Confirm");
        for _ in 0..20 {
            let mut controls = tom.all_controls();
            controls.retain(|control| control.focused && control.words == "Marie");
            if !controls.is_empty() {
                break;
            }
            tom.presses_with(Modifiers::SHIFT, Named::Tab);
        }
        tom.presses(Named::Enter);
        tom.types("sunshine");
        tom.presses(Named::Enter);
        tom.sees("Wrong password. 2 tries left.");
        assert!(
            read("/asked").contains("--parent marie "),
            "{}",
            read("/asked")
        );
        assert!(read("/typed").ends_with("sunshine\n"));
    });
}

/// A site that the child asks for, on their screen: the parental code, then
/// a password once there is no code any more
#[test]
fn a_site_is_allowed_on_the_childs_screen() {
    let test = "use_tests::a_site_is_allowed_on_the_childs_screen";
    on_a_new_account(test, |host| {
        use_check::gives_all(host);
        tom(host);
        host.write("/var/lib/sterenn/parental-rules/code.hash", "");
        gives(
            host,
            "pkexec",
            r#"
            case "$*" in
                *--waits*) echo 0 0 ;;
                *--parent*) echo "$*" > "$ROOT/asked"; cat > "$ROOT/typed" ;;
                *) exit 12 ;;
            esac"#,
        );
        let item = parental_requests::Item::new("site", "scratch.mit.edu").expect("a site");
        let mut tom = Person::<App>::opens(Mode::Ask(item), SMALL);
        tom.presses(Named::Enter);
        tom.sees("A parent types their code.");
        tom.types("1234");
        tom.presses(Named::Enter);
        tom.sees("A parent’s password");
        tom.types("moonlight");
        tom.presses(Named::Enter);
        tom.until(|tom| tom.left());
        let read = |file: &str| std::fs::read_to_string(host.path(file)).expect("an answer");
        assert_eq!(read("/typed"), "scratch.mit.edu\nmoonlight\n");
    });
}
