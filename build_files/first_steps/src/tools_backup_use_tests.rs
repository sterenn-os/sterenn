// Protect your files, used as a parent does (use_check.rs), with a helper
// that answers as the real one (backup.rs)

use super::*;
use cosmic::iced::keyboard::{Modifiers, key::Named};
use sterenn_apps::backup_status::backup_files::{CONFIG, Config, Problem, STATE, State};
use sterenn_apps::host::Host;
use use_check::{Person, gives, on_a_new_account};

const DAY: u64 = 86_400;

const PAGE: fn() -> tools_start::Start = || tools_start::Start {
    tool: Some(Tool::Backup),
    then: None,
};

/// What every answer of the helper starts with: its first word in `$did`,
/// the others in `$@`
const HELPER: &str = r#"
    shift
    did="$1"
    shift
    backup="$ROOT/var/lib/sterenn/backup"
    [ "$did" != sizes ] || printf 'lea 48000000000\npaul 9000000000\ntom 3000000000\nfamily-folder 0\n'
"#;

/// A USB drive plugged in, as lsblk shows it
pub(super) const A_DRIVE: &str = r#"echo '{"blockdevices": [{"name": "sdb", "type": "disk",
    "tran": "usb", "hotplug": true, "size": 1000204886016, "vendor": "SanDisk",
    "model": "Extreme", "children": [{"name": "sdb1", "type": "part", "uuid": "1b2c-3d4e",
        "fstype": "exfat", "label": null, "size": 1000203837440, "fsavail": 800000000000,
        "mountpoints": ["/run/media/lea/1b2c-3d4e"]}]}]}'"#;

fn helper_does(host: &Host, answers: &str) {
    gives(host, "pkexec", &format!("{HELPER}{answers}"));
}

/// A family of three, with a Family folder. Léa is the administrator
fn family(host: &Host) {
    i18n::init(&i18n::TOOLS);
    use_check::gives_all(host);
    gives(host, "id", "echo lea wheel");
    gives(host, "date", r#"exec /usr/bin/date "$@""#);
    host.write(
        "/etc/passwd",
        "lea:x:1000:1000:Léa:/home/lea:/bin/bash\n\
         paul:x:1001:1001:Paul:/home/paul:/bin/bash\n\
         tom:x:1002:1002:Tom:/home/tom:/bin/bash\n",
    );
    host.write("/var/home/Family/list.txt", "");
    helper_does(host, "");
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("a clock")
        .as_secs()
}

fn config() -> Config {
    Config {
        disk: "1b2c-3d4e".to_owned(),
        name: "SanDisk Extreme".to_owned(),
        capacity: 1_000_000_000_000,
        left_out: Vec::new(),
        family: true,
        protected: true,
        computer: "lea-pc_3f9a1c".to_owned(),
    }
}

/// The backup set up, its drive plugged in, the last copy three days ago
pub(super) fn backed_up(host: &Host) -> State {
    family(host);
    host.write(CONFIG, &config().to_json().to_string());
    host.write("/dev/disk/by-uuid/1b2c-3d4e", "");
    let state = State {
        last: Some(now() - 3 * DAY),
        size: 60_000_000_000,
        ..State::default()
    };
    host.write(STATE, &state.to_json());
    state
}

/// The last thing asked of the helper
fn asked(host: &Host, word: &str) -> String {
    let mut calls = host.calls();
    let start = format!("pkexec /usr/libexec/sterenn-backup {word}");
    calls.retain(|call| call.starts_with(&start));
    calls.pop().unwrap_or_else(|| panic!("{word}: never asked"))
}

/// From no drive to the first copy, through everything the helper refuses
#[test]
fn a_parent_sets_the_backup_up() {
    let test = "backup_use_tests::a_parent_sets_the_backup_up";
    on_a_new_account(test, |host| {
        family(host);
        let mut lea = Person::<App>::opens(PAGE(), SIZE);
        lea.sees("The family’s files are only on this computer.");
        lea.clicks("Set up");
        lea.sees("Waiting for a USB drive.");
        gives(host, "lsblk", A_DRIVE);
        lea.sees("SanDisk Extreme");
        lea.sees("Type a password.");
        lea.fills("Password", "moonlight");
        lea.fills("Once more", "moonligh");
        lea.sees("The two passwords are not the same.");
        lea.types("t");

        // All the family but Tom
        lea.sees("Léa, Paul, Tom and the Family folder · 60.0\u{a0}GB");
        lea.clicks("Choose…");
        lea.clicks("Tom");
        lea.clicks("Done");
        lea.sees("Part of the family");
        lea.sees("Léa, Paul and the Family folder · 57.0\u{a0}GB");

        let refusals = [
            (
                "echo 900000000000; exit 23",
                "Not enough room on this drive: the first copy needs 900\u{a0}GB.",
            ),
            (
                "exit 24",
                "This drive already holds a family backup with another password.",
            ),
            ("exit 30", "The drive was unplugged."),
        ];
        for (answer, said) in refusals {
            helper_does(host, answer);
            lea.clicks("Start the first copy");
            lea.sees(said);
        }

        let copying = State {
            copying: true,
            who: "lea".to_owned(),
            index: 1,
            count: 3,
            done: 14_000_000_000,
            total: 57_000_000_000,
            left: Some(600),
            ..State::default()
        };
        host.write("/started", &copying.to_json());
        host.write("/chosen", &config().to_json().to_string());
        helper_does(
            host,
            r#"cat > "$ROOT/typed"
            mkdir -p "$backup" "$ROOT/run/sterenn-backup"
            cp "$ROOT/started" "$backup/state.json"
            : > "$ROOT/run/sterenn-backup/copying"
            cp "$ROOT/chosen" "$backup/config.json""#,
        );
        lea.never_back("Not set up yet", |lea| {
            lea.clicks("Start the first copy");
            lea.sees("First copy under way · Léa’s files · 1 of 3");
        });
        let set_up = asked(host, "set-up");
        assert!(
            set_up.ends_with(" 1b2c-3d4e password family tom"),
            "{set_up}"
        );
        let typed = std::fs::read_to_string(host.path("/typed")).expect("the password");
        assert_eq!(typed, "moonlight");

        helper_does(
            host,
            r#"rm "$ROOT/run/sterenn-backup/copying" "$backup/state.json""#,
        );
        lea.clicks("Stop");
        lea.sees("The family backup has no copy yet");
    });
}

/// While the drive is made ready, the page stays, whatever Léa presses: she
/// reads why the first copy does not start
#[test]
fn a_set_up_under_way_cannot_be_left() {
    let test = "backup_use_tests::a_set_up_under_way_cannot_be_left";
    on_a_new_account(test, |host| {
        family(host);
        gives(host, "lsblk", A_DRIVE);
        helper_does(
            host,
            r#"[ "$did" != set-up ] || while [ ! -e "$ROOT/ready" ] && [ -d "$ROOT" ]; do sleep 0.02; done
            [ "$did" != set-up ] || exit 24"#,
        );
        let mut lea = Person::<App>::opens(PAGE(), SIZE);
        lea.clicks("Set up");
        lea.sees("Type a password.");
        lea.fills("Password", "moonlight");
        lea.fills("Once more", "moonlight");
        lea.presses(Named::Enter);
        lea.sees("Getting the drive ready…");
        lea.presses(Named::Enter);
        lea.clicks("Cancel");
        lea.clicks("Protect your files");
        lea.presses(Named::Escape);
        lea.presses_with(Modifiers::ALT, Named::ArrowLeft);
        lea.sees("Getting the drive ready…");
        host.write("/ready", "");
        lea.sees("This drive already holds a family backup with another password.");
        let set_ups = |call: &&String| call.contains(" set-up ");
        assert_eq!(host.calls().iter().filter(set_ups).count(), 1);
        lea.clicks("Cancel");
        lea.sees("The family’s files are only on this computer.");
    });
}

/// She waits on another page, comes back with The essentials' Set up: the
/// set-up under way is still there. What must change is said where she is
#[test]
fn a_set_up_refused_is_said_on_another_page() {
    let test = "backup_use_tests::a_set_up_refused_is_said_on_another_page";
    on_a_new_account(test, |host| {
        family(host);
        gives(host, "lsblk", A_DRIVE);
        helper_does(
            host,
            r#"[ "$did" != set-up ] || while [ ! -e "$ROOT/ready" ] && [ -d "$ROOT" ]; do sleep 0.02; done
            [ "$did" != set-up ] || exit 30"#,
        );
        let mut lea = Person::<App>::opens(PAGE(), SIZE);
        lea.clicks("Set up");
        lea.sees("Type a password.");
        lea.fills("Password", "moonlight");
        lea.fills("Once more", "moonlight");
        lea.presses(Named::Enter);
        lea.sees("Getting the drive ready…");
        lea.is_answered(Message::Overview(overview::Message::Backups));
        lea.sees("Getting the drive ready…");
        lea.is_answered(Message::Open(Some(Tool::Help)));
        assert!(!lea.shows("Getting the drive ready…"));
        host.write("/ready", "");
        lea.sees("“Start the first copy” did not work");
        lea.sees("The drive was unplugged.");
        lea.clicks("Try again");
        lea.sees("Set up the backup");
        lea.sees("The drive was unplugged.");
        assert!(!lea.shows("“Start the first copy” did not work"));
    });
}

/// Léa asks for a past day, then goes on without it: the page she is on
/// stays, and the copy closes again
#[test]
fn a_copy_that_opens_late_leaves_the_page() {
    let test = "backup_use_tests::a_copy_that_opens_late_leaves_the_page";
    on_a_new_account(test, |host| {
        backed_up(host);
        host.write("/dates", &format!("{} 1aaa1111\n", now() - DAY));
        helper_does(
            host,
            r#"case $did in
                dates) cat "$ROOT/dates" ;;
                open)
                    while [ ! -e "$ROOT/ready" ] && [ -d "$ROOT" ]; do sleep 0.02; done
                    echo /run/media/copy ;;
            esac"#,
        );
        let mut lea = Person::<App>::opens(PAGE(), SIZE);
        lea.clicks("Get back…");
        lea.sees("Choose a date.");
        let texts = lea.texts();
        let yesterday = texts.iter().find(|text| text.starts_with("Yesterday at "));
        lea.clicks(yesterday.expect("yesterday's copy"));
        lea.clicks("Open in Files");
        lea.presses(Named::Escape);
        lea.sees("Where the copies go");
        lea.presses_named("Change… (2)");
        lea.sees("Who is backed up");
        // (closed as she leaves, and again if it opened all the same)
        let closed = |times| {
            let close = |call: &&String| call.ends_with(" close");
            host.calls().iter().filter(close).count() == times
        };
        lea.until(|_| closed(1));
        host.write("/ready", "");
        lea.until(|_| closed(2));
        lea.waits::<()>();
        lea.sees("Who is backed up");
        let files = |call: &String| call.starts_with("cosmic-files ");
        assert!(!host.calls().iter().any(files));
    });
}

/// Léa picks a day, changes her mind and opens another one: that one shows
/// in Files, even when the first is only ready then
#[test]
fn the_last_day_asked_opens() {
    let test = "backup_use_tests::the_last_day_asked_opens";
    on_a_new_account(test, |host| {
        backed_up(host);
        let line = |day| format!("{} {day}aaa1111\n", now() - day * DAY);
        host.write("/dates", &(line(1) + &line(2)));
        helper_does(
            host,
            r#"case $did in
                dates) cat "$ROOT/dates" ;;
                open)
                    while [ ! -e "$ROOT/$2" ] && [ -d "$ROOT" ]; do sleep 0.02; done
                    echo "/run/media/$2"
                    touch "$ROOT/$2-given" ;;
                sizes)
                    while [ ! -e "$ROOT/sizes" ] && [ -d "$ROOT" ]; do sleep 0.02; done
                    touch "$ROOT/sizes-given"
                    exit 126 ;;
            esac"#,
        );
        let mut lea = Person::<App>::opens(PAGE(), SIZE);
        lea.presses_named("Change… (2)");
        lea.sees("Who is backed up");
        lea.presses(Named::Escape);
        for day in 0..2 {
            lea.clicks("Get back…");
            lea.sees("Choose a date.");
            let texts = lea.texts();
            let mut days = texts.iter().filter(|text| text.contains(" at "));
            lea.clicks(days.nth(day).expect("a copy"));
            lea.clicks("Open in Files");
            if day == 0 {
                lea.presses(Named::Escape);
                lea.sees("Where the copies go");
            }
        }
        // The first one is ready, and the sizes are given up
        host.write("/1aaa1111", "");
        host.write("/sizes", "");
        lea.until(|_| host.exists("/1aaa1111-given") && host.exists("/sizes-given"));
        for _ in 0..20 {
            lea.waits::<()>();
        }
        lea.sees("Opening the copy…");
        host.write("/2aaa1111", "");
        lea.sees("Where the copies go");
        let files = |call: &&String| call.starts_with("cosmic-files ");
        lea.until(|_| host.calls().iter().any(|call| files(&call)));
        let calls = host.calls();
        assert_eq!(
            calls.iter().filter(files).collect::<Vec<_>>(),
            ["cosmic-files /run/media/2aaa1111"]
        );
        // The first one closed as she left it, the second one stays
        let last = |end: &str| calls.iter().rposition(|call| call.ends_with(end));
        assert!(last(" close").is_some() && last(" close") < last(" 2aaa1111"));
    });
}

/// A file as it was on a past day, then the drive's other copies
#[test]
fn a_past_day_opens_in_files() {
    let test = "backup_use_tests::a_past_day_opens_in_files";
    on_a_new_account(test, |host| {
        backed_up(host);
        let days = [0, 1, 2, 3, 9, 20, 40];
        let lines = |tail: &str| -> String {
            days.iter()
                .map(|day| format!("{} {day}aaa1111{tail}\n", now() - day * DAY))
                .collect()
        };
        host.write("/dates", &lines(""));
        host.write("/others", &lines(" old-pc_77aa01 account-tom"));
        helper_does(
            host,
            r#"open="$ROOT/run/sterenn-backup/open/$(/usr/bin/id -u)"
            case $did in
                dates) if [ "$1" = :others ]; then cat "$ROOT/others"; else cat "$ROOT/dates"; fi ;;
                open)
                    mkdir -p "$open"
                    printf '%s\n%s\n' "$1" "$(sed -n 's/ '"$2"'$//p' "$ROOT/dates")" > "$open/about"
                    echo /run/media/copy ;;
                close) rm -r "$open" ;;
            esac"#,
        );
        let mut lea = Person::<App>::opens(PAGE(), SIZE);
        lea.clicks("Get back…");
        // (the pictures, each with its name)
        lea.sees("Choose a date.");
        lea.presses_named("Paul");
        lea.sees("Older copies");
        lea.sees("3 more");
        lea.clicks("Show");
        let texts = lea.texts();
        let yesterday = texts.iter().find(|text| text.starts_with("Yesterday at "));
        lea.clicks(yesterday.expect("yesterday's copy"));
        lea.clicks("Open in Files");
        lea.sees("Copy what you want back from it, then close it.");
        assert!(asked(host, "open").ends_with(" paul 1aaa1111"));
        assert!(
            host.calls()
                .contains(&"cosmic-files /run/media/copy".to_owned())
        );
        lea.clicks("Close the copy");
        lea.sees("The family’s files are protected");
        assert!(!lea.shows("Close the copy"));

        lea.clicks("Get back…");
        lea.sees("Others");
        lea.presses_named("Others");
        lea.sees("Tom’s files, from the computer “old-pc”");

        helper_does(host, "exit 30");
        lea.presses_named("Tom");
        lea.sees("Plug in the drive “SanDisk Extreme”");
        lea.sees("The copies are on it.");
    });
}

/// Who is in the copy, and its password, as an administrator
#[test]
fn what_is_backed_up_changes() {
    let test = "backup_use_tests::what_is_backed_up_changes";
    on_a_new_account(test, |host| {
        backed_up(host);
        let mut lea = Person::<App>::opens(PAGE(), SIZE);
        lea.clicks_in("What is backed up", "Change…");
        lea.clicks("Paul");
        lea.clicks("Family folder");
        lea.clicks("Done");
        lea.sees("What is backed up");
        assert!(asked(host, "who").ends_with(" no-family paul"));

        helper_does(host, "echo olive-lantern-42");
        lea.clicks("Show");
        lea.sees("olive-lantern-42");
        lea.clicks("Copy");
        lea.clicks("Close");
        assert!(!lea.shows("olive-lantern-42"));

        // The password window closed: nothing happens, nothing is said
        helper_does(host, "exit 126");
        lea.clicks("Back up now");
        lea.sees("The family’s files are protected");
        // It did not work: said, with what to do
        helper_does(host, "echo 'the drive went away' >&2; exit 30");
        lea.clicks("Back up now");
        lea.sees("The drive is not plugged in.");
        lea.clicks("Close");

        // The copy starts: the button does not come back in between
        let copying = State {
            copying: true,
            ..State::default()
        };
        host.write("/started", &copying.to_json());
        helper_does(
            host,
            r#"mkdir -p "$ROOT/run/sterenn-backup"
            cp "$ROOT/started" "$backup/state.json"
            : > "$ROOT/run/sterenn-backup/copying""#,
        );
        lea.never_back("Back up now", |lea| {
            lea.clicks("Back up now");
            lea.sees("Stop");
        });
    });
}

/// Everything that can happen to a backup says what to do
#[test]
fn each_problem_says_what_to_do() {
    let test = "backup_use_tests::each_problem_says_what_to_do";
    on_a_new_account(test, |host| {
        let good = backed_up(host);
        let problem = |problem| State {
            problem: Some(problem),
            ..good.clone()
        };
        let days = |days: u64| State {
            last: Some(now() - days * DAY),
            ..good.clone()
        };
        let states = [
            (
                good.clone(),
                "Last copy 3 days ago. The drive is plugged in.",
                "Back up now",
            ),
            (days(0), "The family’s files are protected", "Back up now"),
            (days(15), "Your last backup is 15 days old", "Back up now"),
            (
                State {
                    last: None,
                    ..good.clone()
                },
                "Plug in the drive “SanDisk Extreme”: the copy starts by itself.",
                "Back up now",
            ),
            (
                problem(Problem::Failed),
                "The last copy did not work",
                "Back up now",
            ),
            (
                problem(Problem::Other),
                "“SanDisk Extreme” holds no copies of this backup",
                "Start a new backup",
            ),
            (
                State {
                    damaged: Some(now()),
                    ..good.clone()
                },
                "The copies on “SanDisk Extreme” are damaged",
                "Start a new backup",
            ),
            (
                problem(Problem::Full),
                "Free up room on “SanDisk Extreme”, or choose another drive.",
                "Get back…",
            ),
            (
                State {
                    free: Some(2_000_000_000),
                    ..good.clone()
                },
                "2.0\u{a0}GB left on “SanDisk Extreme”: free up room on it, or choose a bigger drive.",
                "Back up now",
            ),
            (
                State {
                    unread: 3,
                    ..good.clone()
                },
                "3 files could not be copied",
                "Back up now",
            ),
        ];
        for (state, said, button) in states {
            host.write(STATE, &state.to_json());
            let mut lea = Person::<App>::opens(PAGE(), SIZE);
            lea.sees(said);
            lea.clicks(button);
        }
        let mut renewed = host.calls();
        renewed.retain(|call| call.ends_with(" renew"));
        assert_eq!(renewed.len(), 2);

        // A copy that starts: the drive wakes up, the homes are measured
        host.write("/run/sterenn-backup/copying", "");
        let ready = State {
            copying: true,
            ..good.clone()
        };
        host.write(STATE, &ready.to_json());
        let mut lea = Person::<App>::opens(PAGE(), SIZE);
        lea.sees("Getting ready…");
        lea.sees("Stop");
        assert!(!lea.shows("Backing up · The Family folder"));

        // Part of the copies read again
        let checking = State {
            copying: true,
            checking: true,
            ..good
        };
        host.write(STATE, &checking.to_json());
        let mut lea = Person::<App>::opens(PAGE(), SIZE);
        lea.sees("Part of the copies is checked once a month.");
        lea.sees("Stop");

        // Its settings damaged
        host.write(CONFIG, "{");
        let mut lea = Person::<App>::opens(PAGE(), SIZE);
        lea.sees("The backup’s settings could not be read");
        lea.clicks("Set up");
        lea.sees("Set up the backup");
    });
}
