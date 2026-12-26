// Parental controls, used as a person does (use_check.rs)

use super::*;
use press_check::nothing_goes_wrong;
use sterenn_apps::host::Host;
use use_check::{Person, gives, on_a_new_account};

const PARENT: Mode = Mode::Parent {
    user: None,
    tab: None,
    family: false,
    add: false,
    checkup: false,
    apps: false,
};

/// What the root helper keeps of a child: the account, then its rules
const HELPER_DOES: &str = r#"
    rules="$ROOT/var/lib/sterenn/parental-rules"
    mkdir -p "$rules"
    case $2 in
        add-child)
            read -r password
            [ "${#password}" -ge 4 ] || exit 1
            echo "$3:x:1001:1001:$4:/home/$3:/bin/bash" >> "$ROOT/etc/passwd"
            cat > "$rules/$3.json" ;;
        set) cat > "$rules/$3.json" ;;
    esac"#;

/// Léa's child Tom has limits
fn tom(host: &Host) {
    i18n::init(&i18n::PARENTAL);
    host.write(
        "/etc/passwd",
        "lea:x:1000:1000:Léa:/home/lea:/bin/bash\ntom:x:1001:1001:Tom:/home/tom:/bin/bash\n",
    );
    let rules = Rules::default().to_json();
    host.write("/var/lib/sterenn/parental-rules/tom.json", &rules);
}

#[test]
fn a_family_can_press_everything() {
    let test = "use_tests::a_family_can_press_everything";
    nothing_goes_wrong::<App>(test, SIZE, tom, || PARENT);
}

#[test]
fn a_new_parent_can_press_everything() {
    let test = "use_tests::a_new_parent_can_press_everything";
    nothing_goes_wrong::<App>(test, SIZE, |_| i18n::init(&i18n::PARENTAL), || PARENT);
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
                tom.presses(cosmic::iced::keyboard::key::Named::Enter);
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
        tom.presses(cosmic::iced::keyboard::key::Named::Enter);
        for _ in 0..500 {
            if tom.left() {
                break;
            }
            tom.waits::<()>();
        }
        assert!(tom.left());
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
        lea.clicks("Create");
        // Tom's page, with the limits that a new child gets
        lea.sees("Limit screen time");
        lea.sees("Monday, 2 h");
        let rules = || Rules::load("tom").expect("Tom's rules");
        assert!(!rules().warn_only);

        lea.clicks("Only warn");
        lea.sees("Only a warning. The extra time shows in the history.");
        assert!(rules().warn_only);

        lea.clicks("More time…");
        lea.clicks("1 h");
        lea.clicks("Give 1 h");
        lea.sees("Limit screen time");
        let last = host.calls().pop().expect("a call");
        assert!(last.starts_with("pkexec "), "{last}");
        assert!(last.contains("-extend tom 60 "), "{last}");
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
        assert!(!Rules::load("tom").expect("Tom's rules").warn_only);
    });
}
