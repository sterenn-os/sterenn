// The parental controls' service: what counts as time used, the sessions it
// locks or closes, the files it writes, the login check and its commands.

use super::*;
use std::os::unix::fs::PermissionsExt;
use sterenn_core::host::Host;
use sterenn_core::login_sessions::session;

/// Screen time only counts for the session on screen, not locked by
/// the lock screen
#[test]
fn counts_only_the_session_on_screen() {
    let props = |state: &str, locked: &str, class: &str| {
        format!("State={state}\nLockedHint={locked}\nClass={class}\nType=wayland\n")
    };
    let on_screen = |props: &str| counts(&[session("2", props)], true);
    assert!(on_screen(&props("active", "no", "user")));
    // Whatever order loginctl prints them in
    assert!(on_screen("Class=user\nLockedHint=no\nState=active\n"));
    // Locked: the lock screen is up
    assert!(!on_screen(&props("active", "yes", "user")));
    // Behind another account's session ("Switch user"), or ending
    assert!(!on_screen(&props("online", "no", "user")));
    assert!(!on_screen(&props("closing", "no", "user")));
    // The login screen's own session, or a background one
    assert!(!on_screen(&props("active", "no", "greeter")));
    assert!(!on_screen(&props("active", "no", "manager")));
    assert!(!on_screen(&props("active", "no", "background")));
    // Nothing read (the session just ended): not on screen
    assert!(!on_screen(""));
    // A property is found by its whole name
    assert!(!on_screen("StateX=active\nLockedHint=no\nClass=user\n"));
}

/// The login screen always says why a login is refused, and when the
/// child can come back
#[test]
fn says_why_and_until_when_a_login_is_refused() {
    if i18n::language().is_some() {
        return;
    }
    assert_eq!(
        refusal_message(Block::Bedtime, 7 * 60),
        "It is bedtime.\nYou can log in again at 07:00."
    );
    assert_eq!(
        refusal_message(Block::Limit, 0),
        "Screen time is over for today.\nYou can log in again tomorrow."
    );
    // Tomorrow starts in bedtime hours
    assert_eq!(
        refusal_message(Block::Limit, 6 * 60 + 30),
        "Screen time is over for today.\nYou can log in again tomorrow at 06:30."
    );
}

/// A session, on screen or not, locked or not
fn test_session(shown: bool, locked: bool) -> Session {
    Session {
        id: "2".to_owned(),
        shown,
        locked,
        desktop: true,
    }
}

/// A text console on screen that says it is locked, while the lock screen
/// runs for the desktop behind it: no lock screen holds it, its time counts
#[test]
fn a_text_console_is_never_locked() {
    let console = |shown, locked| Session {
        desktop: false,
        ..test_session(shown, locked)
    };
    assert!(counts(&[console(true, true)], true));
    assert!(counts(
        &[console(true, true), test_session(false, true)],
        true
    ));
    // Back on the locked desktop, the console left open behind it
    assert!(!counts(
        &[console(false, true), test_session(true, true)],
        true
    ));
}

#[test]
fn screen_time_counts() {
    // On screen, unlocked: counts, whether the lock screen runs or not
    assert!(counts(&[test_session(true, false)], true));
    assert!(counts(&[test_session(true, false)], false));
    // Locked by the lock screen: does not count
    assert!(!counts(&[test_session(true, true)], true));
    // Says it is locked, but no lock screen runs: counts
    assert!(counts(&[test_session(true, true)], false));
    // Not on screen (another console, another account's turn)
    assert!(!counts(&[test_session(false, false)], true));
    assert!(!counts(&[test_session(false, true)], false));
    assert!(!counts(&[], false));
    // One of two sessions on screen
    assert!(counts(
        &[test_session(false, false), test_session(true, false)],
        true
    ));
}

#[test]
fn keeps_the_time_used_while_it_cannot_be_written() {
    let mut applied = Applied::default();
    let mut usage = Usage::default();
    usage.today.seconds = 600;
    // The first failure is told, the next ones not. The last time kept
    assert!(applied.note_written("lea", &usage, false));
    usage.today.seconds = 630;
    assert!(!applied.note_written("lea", &usage, false));
    assert_eq!(
        applied.unsaved.get("lea").map(|u| u.today.seconds),
        Some(630)
    );
    // Written again: nothing kept, and a new failure is told
    assert!(!applied.note_written("lea", &usage, true));
    assert!(applied.unsaved.is_empty());
    assert!(applied.note_written("lea", &usage, false));
}

/// A full disk, where no new file can be written: the time used goes on
/// from where it was after a restart of the service, and is written in its
/// file as soon as there is room, even for a child away from the screen
#[test]
fn a_full_disk_gives_no_time_back() {
    let host = family("disk-full");
    let file = |user: &str| format!("/var/lib/sterenn/parental-controls/{user}.json");
    // (stands in the way of the file written first)
    let full = |user: &str| host.path(&format!("{}.tmp/full", file(user)));
    let in_file = |user: &str| {
        let text = std::fs::read_to_string(host.path(&file(user))).unwrap_or_default();
        Usage::from_json(&text).today.seconds
    };
    set_used(&host, "lea", 600);
    for user in ["lea", "tom"] {
        std::fs::create_dir_all(full(user)).unwrap();
    }
    for restart in 1..=3 {
        for user in ["lea", "tom"] {
            logged_in(&host, user, true, false);
        }
        tick(&now(), 15, &mut Applied::default());
        assert_eq!(Usage::load("lea").today.seconds, 600 + 15 * restart);
        // Tom had no file yet
        assert_eq!(Usage::load("tom").today.seconds, 15 * restart);
    }
    assert_eq!((in_file("lea"), in_file("tom")), (600, 0));
    assert_eq!(refusal("lea"), None);
    let mut applied = Applied::default();
    tick(&now(), 7200, &mut applied);
    assert!(refusal("lea").is_some());
    // Room again, Léa away from the screen
    logged_in(&host, "lea", false, false);
    for user in ["lea", "tom"] {
        std::fs::remove_dir_all(full(user).parent().unwrap()).unwrap();
    }
    tick(&now(), 15, &mut applied);
    assert_eq!(in_file("lea"), 600 + 45 + 7200);
    assert_eq!(Usage::load("lea").today.seconds, in_file("lea"));
    assert!(applied.unsaved.is_empty());
}

/// The rules of an account are let go only once it is known not to exist,
/// two ticks in a row
#[test]
fn lets_go_of_the_rules_of_a_missing_account_only() {
    let mut applied = Applied::default();
    assert!(!applied.gone("lea", Some(false)));
    assert!(applied.gone("lea", Some(false)));
    // Counted from zero again after that
    assert!(!applied.gone("lea", Some(false)));
    // The account is there again, or nothing is known: not counted
    assert!(!applied.gone("lea", Some(true)));
    assert!(!applied.gone("lea", Some(false)));
    assert!(!applied.gone("lea", None));
    assert!(!applied.gone("lea", Some(false)));
    // Each account is counted apart
    assert!(!applied.gone("tom", Some(false)));
    assert!(applied.gone("lea", Some(false)));
}

/// A session that says it is locked is locked for real at every tick
/// while its lock screen runs (logged once per lock), and seen anew once
/// its lock screen runs again after being stopped
#[test]
fn locks_for_real_while_the_lock_screen_runs() {
    let mut applied = Applied::default();
    let locked = [test_session(true, true)];
    let first = ("2".to_owned(), true);
    let again = ("2".to_owned(), false);
    assert_eq!(applied.sessions_to_lock(&locked, true), vec![first.clone()]);
    // Still saying it is locked, even if it was unlocked and said so
    // again between two ticks: asked again
    assert_eq!(applied.sessions_to_lock(&locked, true), vec![again.clone()]);
    assert_eq!(applied.sessions_to_lock(&locked, true), vec![again]);
    // The lock screen stopped, then running again
    assert!(applied.sessions_to_lock(&locked, false).is_empty());
    assert_eq!(applied.sessions_to_lock(&locked, true), vec![first.clone()]);
    // Unlocked, then locked again
    applied.forget_locks(&BTreeSet::new());
    assert_eq!(applied.sessions_to_lock(&locked, true), vec![first]);
    // Not on screen, or not locked
    let mut applied = Applied::default();
    let others = [test_session(false, true), test_session(true, false)];
    assert!(applied.sessions_to_lock(&others, true).is_empty());
}

/// The user id the tests run as: Léa's, so that the processes and files
/// the tests make are hers
pub(crate) fn me() -> u32 {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata("/proc/self").map_or(0, |meta| meta.uid())
}

/// 2026-12-17, a Thursday, 16:00
pub(crate) const NOW: &str = "2026-12-17 16 00 4 1797523200";

pub(crate) fn now() -> Now {
    Now::parse(NOW).unwrap()
}

/// The words of the notifications a child got, once there are as many
pub(crate) fn told(host: &Host, count: usize) -> Vec<String> {
    let told = || -> Vec<String> {
        std::fs::read_to_string(host.path("/told"))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    };
    sterenn_core::host::wait_for("the notifications", || told().len() >= count);
    told()
}

/// A computer with a parent, Marie (1000, an administrator), and two
/// children with the rules a new child gets, Léa (the tests' own user id)
/// and Tom (1003), neither logged in. Léa is in the children's group, and
/// so is Max, a child no more.
pub(crate) fn family(name: &str) -> Host {
    let host = Host::new(name);
    let me = me();
    host.program(
        "id",
        &format!(
            "case \"$2\" in marie) echo 1000;; lea) echo {me};; tom) echo 1003;; *) exit 1;; esac"
        ),
    );
    host.program(
        "getent",
        &format!(
            r#"case "$1 $2" in
  "group wheel") echo "wheel:x:10:marie";;
  "group sterenn-children") echo "sterenn-children:x:980:lea,max";;
  "passwd marie") echo "marie:x:1000:1000::/home/marie:/bin/bash";;
  "passwd lea") echo "lea:x:{me}:{me}::/home/lea:/bin/bash";;
  "passwd tom") echo "tom:x:1003:1003::/home/tom:/bin/bash";;
  *) exit 2;;
esac"#
        ),
    );
    host.program("date", &format!("echo '{NOW}'"));
    host.program(
        "loginctl",
        r#"case "$1" in
  show-user) cat "$ROOT/sessions/$2" 2>/dev/null;;
  show-session) cat "$ROOT/sessions/session-$2" 2>/dev/null;;
esac
exit 0"#,
    );
    for program in ["timedatectl", "setfacl", "gpasswd", "systemctl", "chcon"] {
        host.program(program, "exit 0");
    }
    // (starts the notifications, whose words are on its standard input)
    host.program(
        "timeout",
        r#"printf '%s\n' "$(tr '\n' ' ')" >> "$ROOT/told""#,
    );
    host.program(
        "nft",
        r#"[ "$1" = "-f" ] && cat > "$ROOT/nft-rules"
[ "$1" = "list" ] && [ ! -e "$ROOT/nft-rules" ] && exit 1
exit 0"#,
    );
    for user in ["lea", "tom"] {
        set_rules(&host, user, &Rules::default());
    }
    std::fs::create_dir_all(host.path("/home/lea")).unwrap();
    host
}

pub(crate) fn set_rules(host: &Host, user: &str, rules: &Rules) {
    host.write(
        &format!("/var/lib/sterenn/parental-rules/{user}.json"),
        &rules.to_json(),
    );
}

/// The time a child used today
pub(crate) fn set_used(host: &Host, user: &str, seconds: u64) {
    let mut usage = Usage::default();
    usage.today.date = "2026-12-17".to_owned();
    usage.today.seconds = seconds;
    host.write(
        &format!("/var/lib/sterenn/parental-controls/{user}.json"),
        &usage.to_json(),
    );
}

/// A child logged in, its session on screen (or behind another account's),
/// saying it is locked or not
pub(crate) fn logged_in(host: &Host, user: &str, shown: bool, locked: bool) {
    host.write(&format!("/sessions/{user}"), "3\n");
    host.write(
        "/sessions/session-3",
        &format!(
            "State={}\nLockedHint={}\nClass=user\n",
            if shown { "active" } else { "online" },
            if locked { "yes" } else { "no" }
        ),
    );
}

/// The programs started that change something: not those only asked
fn changes(host: &Host) -> Vec<String> {
    host.calls()
        .into_iter()
        .filter(|call| {
            ![
                "id ",
                "getent ",
                "date ",
                "loginctl show-",
                "nft list",
                "systemctl is-active",
            ]
            .iter()
            .any(|asked| call.starts_with(asked))
        })
        .collect()
}

fn used(host: &Host, user: &str) -> u64 {
    let text = std::fs::read_to_string(
        host.path(&format!("/var/lib/sterenn/parental-controls/{user}.json")),
    )
    .unwrap_or_default();
    Usage::from_json(&text).used_today(&now())
}

#[test]
fn reads_the_system_through_its_programs() {
    let host = family("system");
    assert_eq!(uid("lea"), Some(me()));
    assert_eq!(uid("nobody"), None);
    assert_eq!(admins(), BTreeSet::from(["marie".to_owned()]));
    assert_eq!(gid(ADMINS), Some(10));
    assert_eq!(gid("audio"), None);
    assert_eq!(account_exists("lea"), Some(true));
    assert_eq!(account_exists("max"), Some(false));
    // getent could not tell (status 1, 3...): not known
    host.program("getent", "exit 3");
    assert_eq!(account_exists("lea"), None);
    assert!(admins().is_empty());
    host.program("timedatectl", "echo yes");
    assert!(clock_set());
    host.program("timedatectl", "echo no");
    assert!(!clock_set());
    assert_eq!(
        host.calls().last().unwrap(),
        "timedatectl show -p NTPSynchronized --value"
    );
    // The children: the accounts with rules that are not administrators
    set_rules(&host, "marie", &Rules::default());
    host.program("getent", "echo wheel:x:10:marie,");
    assert_eq!(children(), ["lea", "tom"]);
}

#[test]
fn reads_a_child_s_sessions() {
    let host = family("sessions");
    assert!(sessions("lea").is_empty());
    logged_in(&host, "lea", true, false);
    let found = sessions("lea");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].id, "3");
    assert!(found[0].shown && !found[0].locked);
    host.write("/sessions/lea", "3 4\n");
    host.write(
        "/sessions/session-4",
        "State=online\nLockedHint=yes\nClass=user\n",
    );
    let found = sessions("lea");
    assert_eq!(found.len(), 2);
    assert!(!found[1].shown && found[1].locked);
    // loginctl not there
    host.program("loginctl", "");
    std::fs::remove_file(host.path("/bin/loginctl")).unwrap();
    assert!(sessions("lea").is_empty());
}

/// A child on screen uses its time. One not logged in does not. Each tick
/// writes it for the child and the parents only, applies the web filter,
/// keeps the children's group and says the service runs.
#[test]
fn a_tick_counts_and_applies_the_rules() {
    let host = family("tick");
    let me = me();
    set_used(&host, "lea", 600);
    logged_in(&host, "lea", true, false);
    let mut applied = Applied::default();
    tick(&now(), 15, &mut applied);
    assert_eq!(used(&host, "lea"), 615);
    assert_eq!(used(&host, "tom"), 0);
    let usage = "/var/lib/sterenn/parental-controls/lea.json";
    let calls = changes(&host);
    assert!(calls.contains(&format!("setxattr system.posix_acl_access {usage}.tmp")));
    assert!(calls.contains(&format!("chown 0:10 {usage}.tmp")));
    let mode = std::fs::metadata(host.path(usage))
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(mode, 0o640);
    // The web filter of both, as new children get it
    let rules = std::fs::read_to_string(host.path("/nft-rules")).unwrap();
    assert!(rules.contains(&format!("meta skuid {me} ")));
    assert!(rules.contains("meta skuid 1003 "));
    assert!(calls.contains(&format!(
        "systemctl restart sterenn-family-dns@{me}.service"
    )));
    assert!(host.exists(&format!("/run/sterenn/parental-dns/{me}.conf")));
    assert!(applied.filter_working());
    // Tom joins the children's group, Max leaves it
    assert!(calls.contains(&"gpasswd -a tom sterenn-children".to_owned()));
    assert!(calls.contains(&"gpasswd -d max sterenn-children".to_owned()));
    assert!(!calls.iter().any(|call| call.contains("gpasswd -a lea")));
    let alive = std::fs::read_to_string(host.path("/run/sterenn/parental-alive")).unwrap();
    assert_eq!(alive, "1797523200 1 1\n");
    // The next tick changes only what changed
    let before = host.calls().len();
    tick(&now(), 15, &mut applied);
    assert_eq!(used(&host, "lea"), 630);
    assert!(
        !host.calls()[before..]
            .iter()
            .any(|call| call.starts_with("nft -f") || call.starts_with("systemctl restart"))
    );
}

/// The boot menu is locked by its own unit, which can write in /boot, once
/// for the first rules, and unlocked with the last ones
#[test]
fn the_boot_menu_follows_the_rules() {
    let host = family("boot-menu");
    let grub = "source ${prefix}/user.cfg\nblscfg\n";
    host.write("/boot/grub2/grub.cfg", grub);
    let mut applied = Applied::default();
    let asked = |action: &str| {
        let start = format!("systemctl start sterenn-boot-menu@{action}.service");
        host.calls().iter().filter(|call| **call == start).count()
    };
    tick(&now(), 15, &mut applied);
    tick(&now(), 15, &mut applied);
    assert_eq!((asked("lock"), asked("unlock")), (1, 0));
    host.program("mount", "exit 0");
    let lock = ["boot-menu", "lock"].map(str::to_owned);
    assert_eq!(command(&lock), 0);
    for user in ["lea", "tom"] {
        std::fs::remove_file(host.path(&format!("/var/lib/sterenn/parental-rules/{user}.json")))
            .unwrap();
    }
    tick(&now(), 15, &mut applied);
    assert_eq!((asked("lock"), asked("unlock")), (1, 1));
}

/// A boot menu that cannot be locked is said to the check-up, from the turn
/// after the one that tried
#[test]
fn the_check_up_knows_an_open_boot_menu() {
    let said = |host: &host::Host| {
        let mut applied = Applied::default();
        tick(&now(), 15, &mut applied);
        tick(&now(), 15, &mut applied);
        std::fs::read_to_string(host.path("/run/sterenn/parental-alive")).unwrap()
    };
    let host = family("boot-menu-open");
    let grub = "source ${prefix}/user.cfg\nblscfg\n";
    host.write("/boot/grub2/grub.cfg", grub);
    assert_eq!(said(&host), "1797523200 1 1\n");
    // Another system's entry would ask for the password to start
    host.write("/boot/grub2/custom.cfg", "menuentry 'Other' {\n");
    assert_eq!(said(&host), "1797523200 1 0\n");
    // Its unit fails
    std::fs::remove_file(host.path("/boot/grub2/custom.cfg")).unwrap();
    host.program(
        "systemctl",
        "case \"$2\" in sterenn-boot-menu@*) exit 1 ;; esac",
    );
    assert_eq!(said(&host), "1797523200 1 0\n");
    // An administrator chose the password
    host.write(
        "/boot/grub2/user.cfg",
        "GRUB2_PASSWORD=grub.pbkdf2.sha512.1.A.B\n",
    );
    assert_eq!(said(&host), "1797523200 1 1\n");
}

/// Screen time used up: the child's sessions close, unless a parent chose
/// only a warning
#[test]
fn the_time_up_closes_the_sessions() {
    let host = family("time-up");
    set_used(&host, "lea", 120 * 60);
    logged_in(&host, "lea", true, false);
    let mut applied = Applied::default();
    tick(&now(), 15, &mut applied);
    assert!(changes(&host).contains(&"loginctl terminate-user lea".to_owned()));
    // Not logged in: nothing to close
    let host = family("time-up-away");
    set_used(&host, "lea", 120 * 60);
    tick(&now(), 15, &mut Applied::default());
    assert!(
        !host
            .calls()
            .iter()
            .any(|call| call.contains("terminate-user"))
    );
    // Only a warning
    let host = family("time-up-warning");
    set_rules(
        &host,
        "lea",
        &Rules {
            warn_only: true,
            ..Rules::default()
        },
    );
    set_used(&host, "lea", 120 * 60);
    logged_in(&host, "lea", true, false);
    let mut applied = Applied::default();
    tick(&now(), 15, &mut applied);
    assert!(
        !host
            .calls()
            .iter()
            .any(|call| call.contains("terminate-user"))
    );
    assert!(applied.over.contains("lea"));
    // A parent gave more time since: no longer over
    set_rules(
        &host,
        "lea",
        &Rules {
            warn_only: true,
            limits: [240; 7],
            ..Rules::default()
        },
    );
    tick(&now(), 15, &mut applied);
    assert!(!applied.over.contains("lea"));
}

/// A session that says it is locked while no lock screen runs counts. One
/// behind another account's does not
#[test]
fn a_session_said_locked_still_counts() {
    let host = family("said-locked");
    set_used(&host, "lea", 600);
    logged_in(&host, "lea", true, true);
    let mut applied = Applied::default();
    tick(&now(), 15, &mut applied);
    assert_eq!(used(&host, "lea"), 615);
    assert!(
        !host
            .calls()
            .iter()
            .any(|call| call.contains("lock-session"))
    );
    assert_eq!(applied.on_screen.get("lea"), Some(&true));
    logged_in(&host, "lea", false, false);
    tick(&now(), 15, &mut applied);
    assert_eq!(used(&host, "lea"), 615);
    assert_eq!(applied.on_screen.get("lea"), Some(&false));
}

/// An account with rules made an administrator is never held by them.
/// One deleted loses them, two ticks after
#[test]
fn administrators_and_deleted_accounts() {
    let host = family("admins");
    set_rules(&host, "marie", &Rules::default());
    set_rules(&host, "max", &Rules::default());
    let mut applied = Applied::default();
    tick(&now(), 15, &mut applied);
    assert!(applied.admins.contains("marie"));
    assert!(!host.exists("/var/lib/sterenn/parental-controls/marie.json"));
    assert!(host.exists("/var/lib/sterenn/parental-rules/max.json"));
    tick(&now(), 15, &mut applied);
    assert!(!host.exists("/var/lib/sterenn/parental-rules/max.json"));
    assert!(host.exists("/var/lib/sterenn/parental-rules/marie.json"));
    // A child again
    host.program(
        "getent",
        "case \"$1 $2\" in \"group wheel\") echo wheel:x:10:;; *) exit 2;; esac",
    );
    tick(&now(), 15, &mut applied);
    assert!(!applied.admins.contains("marie"));
}

/// The rules of an account removed are erased. Those of an account that
/// only another version of the system has are set aside
#[test]
fn a_missing_account_was_removed_or_not() {
    use sterenn_core::accounts_seen::{Accounts, start_version};
    use sterenn_core::family_board::Person;
    let host = family("missing");
    let rules = |user: &str| format!("/var/lib/sterenn/parental-rules/{user}.json");
    let aside =
        |user: &str| format!("/var/lib/sterenn/parental-aside/{user}/parental-rules/{user}.json");
    let gone = |users: &[&str]| {
        for user in users {
            set_rules(&host, user, &Rules::default());
        }
        let mut applied = Applied::default();
        for _ in 0..parental_who::GONE_TICKS {
            tick(&now(), 15, &mut applied);
        }
        for user in users {
            assert!(!host.exists(&rules(user)));
        }
    };
    start_version(&host, "", "new");
    let max = Person {
        user: "max".into(),
        uid: 1004,
        gid: 1004,
    };
    let none = Accounts::default();
    none.with(&[max], now().unix).save(&none).unwrap();
    gone(&["max"]);
    assert!(!host.exists(&aside("max")));
    // In the version before, and an account never noted
    start_version(&host, "new", "old");
    gone(&["max", "zoe"]);
    assert!(host.exists(&aside("max")) && host.exists(&aside("zoe")));
    // What is aside goes with the rest when a parent erases it
    assert_eq!(forget(Some(&"max".to_owned())), 0);
    assert!(!host.exists(&aside("max")) && host.exists(&aside("zoe")));
}

/// Without a web filter for anyone, the service's nftables table goes
#[test]
fn no_filter_no_table() {
    let host = family("no-filter");
    let off = Rules {
        web_filter: false,
        ..Rules::default()
    };
    set_rules(&host, "lea", &off);
    set_rules(&host, "tom", &off);
    let mut applied = Applied::default();
    tick(&now(), 15, &mut applied);
    assert!(changes(&host).contains(&"nft delete table inet sterenn_parental".to_owned()));
    assert!(applied.filter_working());
    // A filter that cannot be applied is said so to the check-up
    set_rules(&host, "lea", &Rules::default());
    host.program("nft", "[ \"$1\" = -f ] && cat > /dev/null\nexit 1");
    tick(&now(), 15, &mut applied);
    assert!(!applied.filter_working());
    let alive = std::fs::read_to_string(host.path("/run/sterenn/parental-alive")).unwrap();
    assert_eq!(alive, "1797523200 0 0\n");
    // Once it can, every child's filter is in place
    host.program(
        "nft",
        "[ \"$1\" = -f ] && cat > \"$ROOT/nft-rules\"\nexit 0",
    );
    tick(&now(), 15, &mut applied);
    assert!(applied.filter_working());
}

/// Files for root alone, or for a child and the parents, written whole
#[test]
fn writes_files_for_their_readers_only() {
    let host = family("write");
    let mode = |path: &str| {
        std::fs::metadata(host.path(path))
            .unwrap()
            .permissions()
            .mode()
            & 0o777
    };
    write_root_only(&host.path("/run/x/secret"), "a").unwrap();
    assert_eq!(mode("/run/x/secret"), 0o600);
    assert!(!host.exists("/run/x/secret.tmp"));
    write_root_only(&host.path("/run/x/secret"), "b").unwrap();
    assert_eq!(
        std::fs::read_to_string(host.path("/run/x/secret")).unwrap(),
        "b"
    );
    write_private(&host.path("/var/x/notes"), "c").unwrap();
    assert_eq!(mode("/var/x/notes"), 0o640);
    assert_eq!(changes(&host), ["chown 0:10 /var/x/notes.tmp"]);
    // Read by the child through an ACL. Without ACLs, through its own group
    write_for(&host.path("/var/x/used"), "d", 0o640, ADMINS, Some(1003)).unwrap();
    assert_eq!(mode("/var/x/used"), 0o640);
    host.set_xattrs(false);
    host.program("id", "echo 1500");
    write_for(&host.path("/var/x/used"), "e", 0o640, ADMINS, Some(1003)).unwrap();
    assert_eq!(mode("/var/x/used"), 0o640);
    assert_eq!(
        changes(&host).last().unwrap(),
        "chown 0:1500 /var/x/used.tmp"
    );
    // A file in place: its rights only change where ACLs work
    let open = std::fs::Permissions::from_mode(0o644);
    std::fs::set_permissions(host.path("/var/x/used"), open).unwrap();
    restrict(&host.path("/var/x/used"), 10, 1003).unwrap();
    assert_eq!(mode("/var/x/used"), 0o644);
    host.set_xattrs(true);
    restrict(&host.path("/var/x/used"), 10, 1003).unwrap();
    assert_eq!(mode("/var/x/used"), 0o640);
    assert_eq!(changes(&host).last().unwrap(), "chown 0:10 /var/x/used");
    // A folder in the way: an error, nothing written
    std::fs::create_dir_all(host.path("/var/x/dir.tmp")).unwrap();
    assert!(write_private(&host.path("/var/x/dir"), "f").is_err());
    assert!(write_root_only(&host.path("/var/x/dir"), "f").is_err());
}

/// The ACL is the one setfacl writes: `setfacl -m u:1001:r` on files of
/// these modes, read back with `getfattr -e hex`
#[test]
fn acls_as_setfacl_writes_them() {
    let hex = |acl: Vec<u8>| -> String { acl.iter().map(|byte| format!("{byte:02x}")).collect() };
    let start = "0200000001000600ffffffff02000400e9030000";
    for (mode, rest) in [
        (0o640, "04000400ffffffff10000400ffffffff20000000ffffffff"),
        (0o600, "04000000ffffffff10000400ffffffff20000000ffffffff"),
        (0o644, "04000400ffffffff10000400ffffffff20000400ffffffff"),
    ] {
        assert_eq!(
            hex(reader_acl(mode, 1001)),
            format!("{start}{rest}"),
            "{mode:o}"
        );
    }
}

/// Files written before the parents' group was used are given to it
#[test]
fn protects_the_files_of_earlier_versions() {
    let host = family("protect");
    set_used(&host, "lea", 60);
    host.write("/var/lib/sterenn/parental-controls/lea.extra", "");
    let history = host.path("/var/lib/sterenn/parental-controls/lea.history");
    std::fs::create_dir_all(&history).unwrap();
    protect_usage();
    let calls = changes(&host);
    for done in [
        "chown 0:10 /var/lib/sterenn/parental-controls/lea.json.tmp",
        "chown 0:10 /var/lib/sterenn/parental-rules/lea.json",
        "chown 0:10 /var/lib/sterenn/parental-controls/lea.extra",
        "chown 0:10 /var/lib/sterenn/parental-controls/lea.history",
    ] {
        assert!(calls.iter().any(|call| call == done), "{done}: {calls:?}");
    }
    // Tom has no time used yet: nothing to write
    assert!(!host.exists("/var/lib/sterenn/parental-controls/tom.json"));
    // No parents' group: nothing done
    let host = family("protect-none");
    host.program("getent", "exit 2");
    protect_usage();
    assert!(changes(&host).is_empty());
}

/// The login screen asks the service whether a child may log in, and why
/// not
#[test]
fn the_login_check() {
    let host = family("login");
    // Not called by PAM, or an adult: let in
    assert_eq!(login_check(), 0);
    host.set_env("PAM_USER", "marie");
    assert_eq!(login_check(), 0);
    host.set_env("PAM_USER", "lea");
    assert_eq!(login_check(), 0);
    assert_eq!(refusal("lea"), None);
    set_used(&host, "lea", 120 * 60);
    assert_eq!(login_check(), 1);
    if i18n::language().is_none() {
        assert_eq!(
            refusal("lea").unwrap(),
            "Screen time is over for today.\nYou can log in again tomorrow at 07:00."
        );
    }
    // Bedtime, from 20:30 on a school night
    set_used(&host, "lea", 0);
    host.program("date", "echo '2026-12-17 21 00 4 1797541200'");
    assert_eq!(login_check(), 1);
    if i18n::language().is_none() {
        assert_eq!(
            refusal("lea").unwrap(),
            "It is bedtime.\nYou can log in again at 07:00."
        );
    }
    // No rules, or no clock: let in
    host.set_env("PAM_USER", "max");
    assert_eq!(login_check(), 0);
    host.set_env("PAM_USER", "lea");
    host.program("date", "exit 1");
    assert_eq!(login_check(), 0);
}

/// The clock ahead once, then put right by an administrator without the
/// internet: the days count again at once. A clock found behind at the
/// start gives nothing back.
#[test]
fn an_administrator_sets_the_clock() {
    let host = family("clock-set");
    host.program("timedatectl", "echo no");
    let at = |date: &str, unix: i64| Now {
        date: date.into(),
        unix,
        ..now()
    };
    let day = 24 * 3600;
    let (right, ahead) = (now(), at("2027-12-17", now().unix + 365 * day));
    host.write(
        "/var/lib/sterenn/parental-controls/lea.json",
        r#"{"today":{"date":"2027-12-17","weekday":5,"seconds":3600},"history":[]}"#,
    );
    // At the start: nothing says which date is right
    let mut applied = Applied::default();
    applied.note_clock(&right, 0);
    tick(&right, 15, &mut applied);
    assert_eq!(Usage::load("lea").today.date, "2027-12-17");
    // While the computer runs: an administrator says so
    let mut applied = Applied::default();
    applied.note_clock(&ahead, 0);
    applied.note_clock(&at("2027-12-17", ahead.unix + 15), 15);
    assert!(!applied.clock_set);
    applied.note_clock(&right, 15);
    tick(&right, 15, &mut applied);
    let usage = Usage::load("lea");
    assert_eq!((usage.today.date, usage.today.seconds), (right.date, 3600));
}

/// A text console opens a shell: only for a child allowed a terminal
#[test]
fn a_text_console_only_with_a_terminal_allowed() {
    let host = family("console");
    for (id, kind) in [
        ("com.system76.CosmicTerm", "TerminalEmulator"),
        ("org.gnome.Chess", "Game"),
    ] {
        host.write(
            &format!("/usr/share/applications/{id}.desktop"),
            &format!("[Desktop Entry]\nType=Application\nName={id}\nExec=x\nCategories={kind};\n"),
        );
    }
    let rules = |apps_enabled: bool, allowed: &str| Rules {
        limit_enabled: false,
        apps_enabled,
        allowed_apps: BTreeSet::from([allowed.to_owned()]),
        ..Rules::default()
    };
    for (apps_enabled, allowed, service, refused) in [
        (true, "org.gnome.Chess", "login", 1),
        (true, "org.gnome.Chess", "sshd", 1),
        (true, "org.gnome.Chess", "cosmic-greeter", 0),
        (true, "com.system76.CosmicTerm", "login", 0),
        // Every application is allowed
        (false, "org.gnome.Chess", "login", 0),
    ] {
        set_rules(&host, "lea", &rules(apps_enabled, allowed));
        host.set_env("PAM_USER", "lea");
        host.set_env("PAM_SERVICE", service);
        assert_eq!(login_check(), refused, "{apps_enabled} {allowed} {service}");
    }
    // An adult keeps the console
    host.set_env("PAM_USER", "marie");
    host.set_env("PAM_SERVICE", "login");
    assert_eq!(login_check(), 0);
}

#[test]
fn forgets_an_account() {
    let host = family("forget");
    set_used(&host, "lea", 60);
    assert_eq!(forget(Some(&"lea".to_owned())), 0);
    assert!(!host.exists("/var/lib/sterenn/parental-rules/lea.json"));
    assert!(!host.exists("/var/lib/sterenn/parental-controls/lea.json"));
    // Nothing kept: nothing to do
    assert_eq!(forget(Some(&"lea".to_owned())), 0);
    assert_eq!(forget(Some(&"../etc".to_owned())), 2);
    assert_eq!(forget(None), 2);
    // A file that cannot be removed
    let tom = host.path("/var/lib/sterenn/parental-rules/tom.json");
    std::fs::remove_file(&tom).unwrap();
    std::fs::create_dir_all(tom.join("x")).unwrap();
    assert_eq!(forget(Some(&"tom".to_owned())), 1);
}

#[test]
fn says_what_the_rules_allow_now() {
    let host = family("status");
    set_used(&host, "lea", 600);
    set_rules(
        &host,
        "tom",
        &Rules {
            limit_enabled: false,
            web_filter: false,
            apps_enabled: true,
            allowed_apps: BTreeSet::from(["org.gnome.Chess".to_owned()]),
            ..Rules::default()
        },
    );
    assert_eq!(
        status_lines(&now()),
        [
            "lea: used 600s, allowed 7200s, remaining 6600s, blocked no, web filter on",
            "lea: sites: 0 blocked, social networks not blocked, 0 filter exception(s), 0 allowed, only allowed sites off",
            "tom: used 0s, allowed unlimited, remaining 16200s, blocked no, web filter off",
            "tom: applications validated by a parent: 1",
        ]
    );
    assert_eq!(status(), 0);
    set_used(&host, "lea", 7200);
    assert!(status_lines(&now())[0].contains("blocked limit"));
    host.program("date", "exit 1");
    assert_eq!(status(), 1);
}

/// The login check runs without the session's language: it reads the
/// system's
#[test]
fn reads_the_system_s_language() {
    let host = family("language");
    assert_eq!(language_to_set(), None);
    host.write("/etc/locale.conf", "# comment\nLANG=\"fr_FR.UTF-8\"\n");
    assert_eq!(language_to_set().as_deref(), Some("fr_FR.UTF-8"));
    host.set_env("LANG", "de_DE.UTF-8");
    assert_eq!(language_to_set(), None);
}

/// Each command reaches its part, and says how it went
#[test]
fn commands() {
    let host = family("commands");
    let run = |words: &[&str]| command(&words.iter().map(|w| (*w).to_owned()).collect::<Vec<_>>());
    assert_eq!(run(&[]), 2);
    assert_eq!(run(&["help"]), 2);
    assert_eq!(run(&["refusal"]), 0);
    assert_eq!(run(&["status"]), 0);
    assert_eq!(run(&["login-check"]), 0);
    assert_eq!(run(&["forget"]), 2);
    assert_eq!(run(&["forget", "tom"]), 0);
    assert!(!host.exists("/var/lib/sterenn/parental-rules/tom.json"));
    assert_eq!(run(&["code-set"]), 1);
    assert_eq!(run(&["code-check", "lea"]), 12);
    assert_eq!(run(&["password-check", "lea", "marie"]), 13);
    assert_eq!(run(&["code-waits"]), 0);
    assert_eq!(run(&["ask", "lea", "site", "games.example"]), 20);
    assert_eq!(run(&["answer", "lea", "site", "games.example", "no"]), 0);
}

/// Files already the parents' and closed to others are left as they are
#[test]
fn leaves_protected_files_alone() {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let host = family("protect-done");
    set_used(&host, "lea", 60);
    let usage = host.path("/var/lib/sterenn/parental-controls/lea.json");
    // Here the parents' group is the one the tests' files get
    let gid = std::fs::metadata(&usage).unwrap().gid();
    host.program("getent", &format!("echo 'wheel:x:{gid}:marie'"));
    let rewritten = |host: &Host| {
        changes(host)
            .iter()
            .any(|call| call.contains("lea.json.tmp"))
    };
    std::fs::set_permissions(&usage, std::fs::Permissions::from_mode(0o640)).unwrap();
    protect_usage();
    assert!(!rewritten(&host));
    // Readable by others: written again
    std::fs::set_permissions(&usage, std::fs::Permissions::from_mode(0o644)).unwrap();
    protect_usage();
    assert!(rewritten(&host));
}

/// A session that says it is locked while no lock screen runs is counted,
/// and not locked by the service
#[test]
fn a_session_locked_without_its_lock_screen_counts() {
    let host = family("tick-locked");
    set_used(&host, "lea", 600);
    logged_in(&host, "lea", true, true);
    tick(&now(), 15, &mut Applied::default());
    assert_eq!(used(&host, "lea"), 615);
    assert!(
        !host
            .calls()
            .iter()
            .any(|call| call.starts_with("loginctl lock-session"))
    );
}
