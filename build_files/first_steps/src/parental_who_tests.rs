use super::*;
use sterenn_core::host::Host;
use sterenn_core::parental_rules::Rules;

use crate::tests::{family, now, set_rules};
use crate::tick;

fn asked(host: &Host) -> usize {
    host.calls().len()
}

/// The same question is not asked twice while the accounts stay the same
#[test]
fn remembers_the_accounts() {
    let host = family("who-known");
    assert_eq!(uid("tom"), Some(1003));
    assert_eq!(uid("tom"), Some(1003));
    assert_eq!(asked(&host), 2, "the accounts' files cannot be read");
    host.write("/etc/passwd", "tom");
    host.write("/etc/group", "wheel");
    for _ in 0..3 {
        assert_eq!(uid("tom"), Some(1003));
        assert!(admins().contains("marie"));
    }
    assert_eq!(asked(&host), 4);
    // An account that does not exist: asked again each time
    for _ in 0..2 {
        assert_eq!(account_exists("alex"), Some(false));
    }
    assert_eq!(asked(&host), 6);
    // Made an administrator
    host.program("getent", "echo wheel:x:10:marie,tom");
    assert!(!admins().contains("tom"));
    host.write("/etc/group", "wheel, with tom");
    assert!(admins().contains("tom"));
    // The accounts of a directory change no file: asked again after a while
    host.program("getent", "echo wheel:x:10:marie");
    assert!(admins().contains("tom"));
    KNOWN.with_borrow_mut(|known| {
        known.since = Instant::now().checked_sub(AGAIN + Duration::from_secs(1));
    });
    assert!(!admins().contains("tom"));
}

#[test]
fn an_account_s_line() {
    let _host = family("who-passwd");
    assert_eq!(passwd("tom", 5).as_deref(), Some("/home/tom"));
    assert_eq!(passwd("alex", 5), None);
    assert_eq!(passwd("tom", 9), None);
}

/// An account renamed keeps its rules, unless the name has some already
#[test]
fn rules_follow_a_new_name() {
    let host = family("who-renamed");
    let accounts = |lines: &str| {
        host.program(
            "getent",
            &format!("case \"$*\" in passwd) printf '{lines}';; *) exit 2;; esac"),
        );
    };
    let rules = |user: &str| format!("/var/lib/sterenn/parental-rules/{user}.json");
    let aside = |user: &str| host.exists(&format!("/var/lib/sterenn/parental-aside/{user}"));
    set_rules(&host, "alex", &Rules::default());
    // Its home folder kept its name
    accounts(
        "marie:x:1000:1000::/home/marie:/bin/bash\\nalexandra:x:1004:1004::/var/home/alex:/bin/bash\\n",
    );
    assert_eq!(new_name("alex").as_deref(), Some("alexandra"));
    assert_eq!(new_name("marie"), None);
    let_go("alex", &now());
    assert!(host.exists(&rules("alexandra")) && !host.exists(&rules("alex")) && !aside("alex"));
    // Two accounts with that folder, or another folder of that name
    accounts("a:x:1:1::/home/alex:/bin/sh\\nb:x:2:2::/home/alex:/bin/sh\\n");
    assert_eq!(new_name("alex"), None);
    accounts("alex2:x:1:1::/srv/alex:/bin/sh\\n");
    assert_eq!(new_name("alex"), None);
    // The other name has rules: set aside, as for any account not there
    accounts("tom:x:1003:1003::/home/alex:/bin/bash\\n");
    set_rules(&host, "alex", &Rules::default());
    let_go("alex", &now());
    assert!(host.exists(&rules("tom")) && !host.exists(&rules("alex")) && aside("alex"));
}

/// Renamed twice, given its first name back, or renamed with its home
/// folder: the rules follow the account
#[test]
fn rules_follow_every_new_name() {
    let host = family("who-renamed-again");
    let rules = |user: &str| host.exists(&format!("/var/lib/sterenn/parental-rules/{user}.json"));
    let passwd = |name: &str, home: &str| {
        let line = format!("{name}:x:1004:1004::/home/{home}:/bin/bash");
        host.program(
            "getent",
            &format!("case \"$*\" in passwd) echo '{line}';; *) exit 2;; esac"),
        );
        family_board::people(&line)
    };
    // (noted by the Family folder's service)
    let note = |people: &[family_board::Person], later: i64| {
        let before = Accounts::load();
        before
            .with(people, now().unix + later)
            .save(&before)
            .unwrap();
    };
    std::fs::create_dir_all(host.path("/home/alex")).unwrap();
    note(&passwd("alex", "alex"), 0);
    set_rules(&host, "alex", &Rules::default());
    let mut old = "alex";
    // (the last one is noted before its folder moves, as usermod does it)
    for (name, home, moved, late) in [
        ("max", "alex", false, false),
        ("nina", "alex", false, false),
        ("alex", "alex", false, false),
        ("paul", "paul", true, false),
        ("alex", "alex", true, true),
    ] {
        if late {
            note(&passwd(name, home), 60);
        }
        if moved {
            let from = if home == "alex" { "paul" } else { "alex" };
            std::fs::rename(
                host.path(&format!("/home/{from}")),
                host.path(&format!("/home/{home}")),
            )
            .unwrap();
        }
        if !late {
            note(&passwd(name, home), 60);
        }
        let_go(old, &now());
        assert!(rules(name) && !rules(old), "{old} is {name} now");
        old = name;
    }
    // Removed, then its user id is another account's: not the rules
    // (its folder is made first: the number of a removed one can serve again)
    std::fs::create_dir_all(host.path("/home/tom")).unwrap();
    std::fs::remove_dir_all(host.path("/home/alex")).unwrap();
    note(&passwd("max", "tom"), 120);
    let_go("alex", &now());
    assert!(!rules("max") && !rules("alex"));
}

/// An account deleted and made again between two ticks, with the same name
/// and number: not the rules of the one before, nor its time. The same home
/// folder, one moved while the account stays, or rules written since (a child
/// added again): they stay
#[test]
fn a_name_given_again_at_once() {
    let host = family("who-again");
    let people = |users: &[&str]| -> Vec<family_board::Person> {
        let lines: Vec<String> = users
            .iter()
            .map(|user| format!("{user}:x:1003:1003::/home/{user}:/bin/bash"))
            .collect();
        family_board::people(&lines.join("\n"))
    };
    let note = |people: &[family_board::Person], unix: i64| {
        let before = Accounts::load();
        before.with(people, unix).save(&before).unwrap();
    };
    let written = |ago: u64| {
        let rules = std::fs::File::open(host.path("/var/lib/sterenn/parental-rules/tom.json"));
        let date = std::time::SystemTime::now() - Duration::from_secs(ago);
        rules.unwrap().set_modified(date).unwrap();
    };
    let rules = || host.exists("/var/lib/sterenn/parental-rules/tom.json");
    let extra = || host.exists("/var/lib/sterenn/parental-controls/tom.extra");
    let home = host.path("/home/tom");
    // Whether the rules are still there, for a name free meanwhile or not, a
    // home folder made again, and rules written this many seconds ago
    let clock = std::cell::Cell::new(0);
    let again = |free: bool, new_home: bool, ago: u64| {
        clock.set(clock.get() + 1000);
        set_rules(&host, "tom", &Rules::default());
        host.write("/var/lib/sterenn/parental-controls/tom.extra", "1 30 late");
        std::fs::create_dir_all(&home).unwrap();
        let mut applied = Applied::default();
        note(&people(&["tom"]), clock.get());
        tick(&now(), 15, &mut applied);
        // The tick may come while it is not there
        if free {
            note(&people(&[]), clock.get() + 100);
            tick(&now(), 15, &mut applied);
        }
        assert!(rules() && extra());
        if new_home {
            // (its number is not the one just freed)
            let old = host.path("/home/gone");
            std::fs::rename(&home, &old).unwrap();
            std::fs::create_dir_all(&home).unwrap();
            std::fs::remove_dir_all(&old).unwrap();
        }
        written(ago);
        note(&people(&["tom"]), clock.get() + 200);
        tick(&now(), 15, &mut applied);
        assert_eq!(rules(), extra());
        rules()
    };
    assert!(!again(true, true, 3600));
    assert!(again(true, true, 0));
    assert!(again(true, false, 3600));
    assert!(again(false, true, 3600));
}

/// What was being written about a child at the moment its rules were erased
/// goes too, not what a child has
#[test]
fn nothing_is_left_of_a_child() {
    let host = family("who-late");
    let time = |user: &str| format!("/var/lib/sterenn/parental-controls/{user}.json");
    let mut applied = Applied::default();
    let mut turn = || tick(&now(), 15, &mut applied);
    set_rules(&host, "lea", &Rules::default());
    set_rules(&host, "tom", &Rules::default());
    turn();
    parental_rules::forget("tom").unwrap();
    for late in 0..2 {
        host.write(&time("tom"), "{}");
        host.write(
            "/var/lib/sterenn/parental-controls/tom.history/2026-12.json",
            "[]",
        );
        host.write(&time("lea"), "{}");
        turn();
        assert!(!host.exists(&time("tom")), "tick {late}");
        assert!(!host.exists("/var/lib/sterenn/parental-controls/tom.history"));
        assert!(host.exists(&time("lea")));
    }
    // Rules again meanwhile: they stay, with the time used
    set_rules(&host, "tom", &Rules::default());
    host.write(&time("tom"), "{}");
    parental_rules::forget_late("tom").unwrap();
    assert!(host.exists(&time("tom")));
    assert!(host.exists("/var/lib/sterenn/parental-rules/tom.json"));
}
