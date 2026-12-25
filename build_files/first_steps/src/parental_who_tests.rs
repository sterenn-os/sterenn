use super::*;
use sterenn_core::host::Host;
use sterenn_core::parental_rules::Rules;

use crate::tests::{family, now, set_rules};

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
