// Update, Go back and the older versions, used as a person does
// (use_check.rs)

use crate::use_check::{self, Person, gives, on_a_new_account};
use crate::{App, SIZE, i18n, tool_list::Tool, tools_start};
use cosmic::iced::keyboard::{Modifiers, key::Named};
use sterenn_apps::host::Host;

/// What the system's helpers do, once the file `waits` is gone: they fail
/// with the words of the file `fails` (once), else the versions on the disk
/// become those of the file `next`
const CHANGES: &str = r#"
    while [ -e "$ROOT/waits" ]; do sleep 0.02; done
    if [ -e "$ROOT/fails" ]; then
        cat "$ROOT/fails" >&2
        rm "$ROOT/fails"
        exit 1
    fi
    [ ! -e "$ROOT/next" ] || mv "$ROOT/next" "$ROOT/status""#;

/// The versions on the disk, in the order they would start: each its
/// number, its channel, then "booted" or "staged"
fn versions(list: &[(&str, &str, &str)]) -> String {
    let list = list.iter().map(|(version, tag, state)| {
        format!(
            r#"{{"version": "{version}", "booted": {}, "staged": {},
                "container-image-reference": "ostree-image-signed:docker://ghcr.io/sterenn-os/sterenn:{tag}",
                "container-image-reference-digest": "sha256:{version}"}}"#,
            *state == "booted",
            *state == "staged",
        )
    });
    format!(
        r#"{{"deployments": [{}]}}"#,
        list.collect::<Vec<_>>().join(",")
    )
}

/// 26 December 2026, the last check included
const TODAY: &str = r#"
    [ "$1" != -r ] || shift 2
    exec /usr/bin/date -u -d '2026-12-26 14:05' "$@""#;

fn computer(host: &Host) {
    computer_of(host, "lea wheel");
}

fn computer_of(host: &Host, groups: &str) {
    i18n::init(&i18n::TOOLS);
    use_check::gives_all(host);
    gives(host, "id", &format!("echo {groups}"));
    gives(host, "date", TODAY);
    gives(host, "rpm-ostree", r#"cat "$ROOT/status""#);
    gives(host, "pkexec", CHANGES);
    gives(
        host,
        "systemctl",
        &format!("[ \"$1\" = start ] || exit 0\n{CHANGES}"),
    );
}

fn on(tool: Tool) -> Person<App> {
    let start = tools_start::Start {
        tool: Some(tool),
        then: None,
    };
    Person::opens(start, SIZE)
}

/// Go back to it: the row waits in its place, and nothing moves under it
fn goes_back(lea: &mut Person<App>, host: &Host) {
    let under = lea.sees("How it works").at;
    let waits = host.write("/waits", "");
    lea.clicks("Go back to it");
    lea.until(|lea| {
        let mut all = lea.all_controls().into_iter();
        all.any(|control| control.words == "Go back to it" && control.disabled)
    });
    assert_eq!(lea.sees("How it works").at, under);
    std::fs::remove_file(waits).expect("a file");
    lea.sees("Going back at the next restart");
}

const OLD: &str = "45.20261215";
const NEW: &str = "45.20261222";
const EARLY: &str = "45.20261226";

/// A new version, from the check to the return to the one before
#[test]
fn a_version_comes_and_is_left() {
    let test = "updates_page::use_tests::a_version_comes_and_is_left";
    on_a_new_account(test, |host| {
        computer(host);
        host.write("/status", &versions(&[(OLD, "stable", "booted")]));
        host.write("/var/lib/sterenn/update-checked", "");
        let mut lea = on(Tool::Update);
        lea.sees("Your computer is up to date");
        lea.sees("Checked today at 14:05.");
        host.write("/fails", "Temporary failure in name resolution");
        lea.clicks("Check now");
        lea.sees("“Check now” did not work");
        let found = format!(r#"{{"version": "{NEW}", "digest": "sha256:{NEW}"}}"#);
        host.write("/run/sterenn/update-found.json", &found);
        lea.clicks("Try again");
        lea.sees("Version of December 22. It also arrives by itself.");

        let waits = host.write("/waits", "");
        lea.clicks("Download");
        let bytes = r#"{"type": "ProgressBytes", "bytes": 750000000, "bytesTotal": 3000000000}"#;
        let progress = host.write("/run/sterenn/update-progress.jsonl", bytes);
        lea.sees("Downloading the new version");
        lea.sees("25% · 750\u{a0}MB of 3.0\u{a0}GB");
        let step = r#"{"type": "ProgressSteps", "task": "staging", "steps": 1, "stepsTotal": 3}"#;
        std::fs::write(&progress, step).expect("its progress");
        lea.sees("Step 3 of 4 · You can keep using the computer.");
        host.write(
            "/next",
            &versions(&[(NEW, "stable", "staged"), (OLD, "stable", "booted")]),
        );
        std::fs::remove_file(progress).expect("its progress");
        std::fs::remove_file(waits).expect("a file");
        lea.sees("Version of December 22. It starts at the next restart.");
        lea.clicks("Restart");
        lea.sees("The computer restarts now. Save your work first.");
        lea.clicks("Cancel");
        lea.clicks("Restart");
        lea.clicks("Restart now");
        lea.until(|_| host.calls().contains(&"systemctl reboot".to_owned()));
        drop(lea);

        // The new one runs, and does not suit
        host.write(
            "/status",
            &versions(&[(NEW, "stable", "booted"), (OLD, "stable", "")]),
        );
        let mut lea = on(Tool::Rollback);
        lea.sees("Version of December 15 (F45.20261215)");
        // (the password is not given)
        gives(host, "pkexec", "exit 126");
        lea.clicks("Go back to it");
        lea.sees("Go back to it");
        gives(host, "pkexec", CHANGES);
        host.write(
            "/next",
            &versions(&[(OLD, "stable", ""), (NEW, "stable", "booted")]),
        );
        let hold = format!("sha256:{NEW} {NEW}");
        host.write("/var/lib/sterenn/update-hold", &hold);
        goes_back(&mut lea, host);
        lea.sees("To the version of December 15.");
        // Not after all, then yes
        host.write(
            "/next",
            &versions(&[(NEW, "stable", "booted"), (OLD, "stable", "")]),
        );
        lea.clicks("Cancel");
        lea.sees("Go back to it");
        drop(lea);

        // Back on the old one: the new one does not come again by itself
        host.write(
            "/status",
            &versions(&[(OLD, "stable", "booted"), (NEW, "stable", "")]),
        );
        host.write("/run/sterenn/update-found.json", "{}");
        let mut lea = on(Tool::Update);
        lea.sees("Your computer is up to date");
        drop(lea);
        let mut lea = on(Tool::Rollback);
        lea.sees("The version of December 22 (F45.20261222) is set aside");
        lea.sees("You went back from it: it will not be installed again.");
        // ... unless one asks for it: that is no going back
        assert!(!lea.shows("Go back to it") && !lea.shows("How it works"));
        lea.sees("Changed your mind?");
        host.write("/fails", "Another change of version is under way");
        lea.clicks("Use it again");
        lea.sees("“Use it again” did not work");
        host.write(
            "/next",
            &versions(&[(NEW, "stable", ""), (OLD, "stable", "booted")]),
        );
        host.write(
            "/var/lib/sterenn/update-hold",
            &format!("sha256:{NEW} {NEW} again"),
        );
        lea.clicks("Try again");
        lea.sees("To the version of December 22.");
        drop(lea);

        // The new one runs again: the old one can be gone back to
        host.write(
            "/status",
            &versions(&[(NEW, "stable", "booted"), (OLD, "stable", "")]),
        );
        let mut lea = on(Tool::Rollback);
        lea.sees("Version of December 15 (F45.20261215)");
        assert!(!lea.shows("Changed your mind?"));
        assert!(!lea.shows("You went back from it: it will not be installed again."));
        host.write(
            "/next",
            &versions(&[(OLD, "stable", ""), (NEW, "stable", "booted")]),
        );
        host.write("/var/lib/sterenn/update-hold", &hold);
        goes_back(&mut lea, host);
    });
}

/// On an account that is not an administrator's: the padlock and the line
/// that explains it stay while the row waits
#[test]
fn an_account_without_rights_goes_back() {
    let test = "updates_page::use_tests::an_account_without_rights_goes_back";
    on_a_new_account(test, |host| {
        computer_of(host, "lea");
        host.write(
            "/status",
            &versions(&[(NEW, "stable", "booted"), (OLD, "stable", "")]),
        );
        host.write(
            "/next",
            &versions(&[(OLD, "stable", ""), (NEW, "stable", "booted")]),
        );
        let hold = format!("sha256:{NEW} {NEW}");
        host.write("/var/lib/sterenn/update-hold", &hold);
        goes_back(&mut on(Tool::Rollback), host);
    });
}

/// For those who know: the updates off, sooner, or a version that stays
#[test]
fn an_older_version_is_kept() {
    let test = "updates_page::use_tests::an_older_version_is_kept";
    on_a_new_account(test, |host| {
        computer(host);
        host.write("/status", &versions(&[(NEW, "stable", "booted")]));
        host.write("/var/lib/sterenn/update-checked", "");
        // (the list of the registry comes in two pages)
        gives(
            host,
            "curl",
            r#"case "$*" in
                *token*) echo '{"token": "t"}' ;;
                *"%header{link}"*"https://ghcr.io/v2/sterenn-os/sterenn/tags/list?last=dev&n=1000")
                   echo '{"tags": ["stable-20261215", "stable-20261222"]}' ;;
                *) [ -e "$ROOT/online" ] || { echo "Could not resolve host: ghcr.io" >&2; exit 6; }
                   echo '{"tags": ["stable-20261208", "dev"]}'
                   printf %s '</v2/sterenn-os/sterenn/tags/list?last=dev&n=1000>; rel="next"' ;;
            esac"#,
        );
        let mut lea = on(Tool::Advanced);
        let early = &[(EARLY, "testing", "staged"), (NEW, "stable", "booted")];
        host.write("/next", &versions(early));
        lea.clicks("Get new features early");
        lea.sees("Version of December 26. You can restart now or later.");
        host.write("/next", &versions(&[(NEW, "stable", "booted")]));
        lea.clicks("Get new features early");
        lea.until(|lea| !lea.shows("Takes effect at the next restart"));

        lea.clicks("Choose…");
        lea.sees("“An older version” did not work");
        host.write("/online", "");
        lea.clicks("Try again");
        lea.sees("Version of December 8");
        assert!(!lea.shows("Version of December 22"));
        let older = &[
            (OLD, "stable-20261215", "staged"),
            (NEW, "stable", "booted"),
        ];
        host.write("/next", &versions(older));
        lea.clicks("Use this one");
        lea.sees("Updates are paused");
        host.write("/next", &versions(&[(NEW, "stable", "booted")]));
        lea.clicks("Resume updates");
        lea.sees("Get new features early");
        lea.clicks("Show technical details");
        drop(lea);

        // No update by itself any more, said each time, then updates again
        let mut lea = on(Tool::Update);
        lea.clicks("Technical details");
        lea.sees("F45.20261222, ghcr.io/sterenn-os/sterenn:stable");
        lea.sees("Nothing in the log yet, or only an administrator can read it.");
        lea.clicks("Technical details");
        let line = "Dec 26 14:02:11 uupd[812]: System updated";
        gives(host, "journalctl", &format!("echo '{line}'"));
        lea.clicks("Technical details");
        lea.sees(line);
        lea.clicks("Copy");
        let timer = |state: &str| {
            let answer =
                format!(r#"case "$*" in "show uupd.timer"*) echo UnitFileState={state} ;; esac"#);
            gives(host, "systemctl", &answer);
        };
        timer("masked");
        lea.clicks("Automatic updates");
        lea.sees("Automatic updates are turned off");
        lea.sees("Update them yourself in COSMIC Store.");
        timer("enabled");
        lea.clicks("Turn them back on");
        lea.sees("Your computer is up to date");
        let asked: Vec<String> = host
            .calls()
            .iter()
            .filter_map(|call| Some(call.split_once("sterenn-updates-helper ")?.1.to_owned()))
            .collect();
        let expected = [
            "channel testing",
            "channel stable",
            "pin stable-20261215",
            "channel stable",
            "automatic off",
            "automatic on",
        ];
        assert_eq!(asked, expected);
    });
}

/// Léa asks to go back, then looks at something else: the row says that it is
/// still under way. She closes the window: a notification will tell the end.
/// What the system does by itself, such as a check, tells nothing
#[test]
fn a_change_goes_on_elsewhere_and_without_its_window() {
    let test = "updates_page::use_tests::a_change_goes_on_elsewhere_and_without_its_window";
    on_a_new_account(test, |host| {
        computer(host);
        let both = versions(&[(NEW, "stable", "booted"), (OLD, "stable", "")]);
        host.write("/status", &both);
        host.write("/var/lib/sterenn/update-checked", "");
        host.write("/waits", "");
        let up = |lea: &mut Person<App>| lea.presses_with(Modifiers::ALT, Named::ArrowLeft);
        let mut lea = on(Tool::Rollback);
        lea.clicks("Go back to it");
        up(&mut lea);
        lea.sees("Changing version…");
        let left = lea.leaves_running(host);
        assert!(left.contains("\"title\":\"Change of version\""), "{left}");
        assert!(left.contains("\"done\":\"Takes effect at the next restart\""));

        let mut lea = on(Tool::Update);
        lea.clicks("Check now");
        up(&mut lea);
        lea.sees("Checking…");
        assert!(!lea.shows("Changing version…"));
        let before = host.calls().len();
        lea.closes();
        let after = host.calls().split_off(before);
        assert!(!after.iter().any(|call| call.starts_with("sterenn-notify")));
        assert!(!host.exists("/left"));

        // (Advanced has a tile, and no row on the menu)
        let mut lea = on(Tool::Advanced);
        lea.clicks("Get new features early");
        lea.clicks("Tiles");
        lea.sees("Changing version…");
        lea.leaves_running(host);
    });
}
