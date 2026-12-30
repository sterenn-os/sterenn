// The applications check: which children it watches, how a program that
// may not run is stopped, and what the child is told.

use super::*;
use parental_apps::Stop;

#[test]
fn checks_only_the_children_it_should() {
    let rules = |apps_enabled| Rules {
        apps_enabled,
        ..Rules::default()
    };
    let load = |user: &str| match user {
        "lea" | "admin" => Some(rules(true)),
        "tom" | "zoe" => Some(rules(false)),
        _ => None,
    };
    let users = ["lea", "tom", "zoe", "admin", "gone"]
        .map(String::from)
        .to_vec();
    let admins = BTreeSet::from(["admin".to_owned()]);
    // Zoe's time is up and she keeps the applications for school: only
    // those, whatever her other rules say
    let school = BTreeSet::from(["zoe".to_owned()]);
    let found = watched(users, &admins, &school, load);
    let names: Vec<_> = found
        .iter()
        .map(|(user, _, usual)| (user.as_str(), usual.is_some()))
        .collect();
    assert_eq!(names, [("lea", false), ("tom", false), ("zoe", true)]);
    assert!(!found[1].1.apps_enabled);
    assert!(found[2].1.apps_enabled && found[2].1.only_allowed);
    // (what applies the rest of the day comes with them)
    assert_eq!(found[2].2, Some(rules(false)));
}

#[test]
fn an_app_open_when_the_time_ran_out_is_asked_to_quit_first() {
    // (an editor too, which runs any code)
    assert!(asked_first(&Stop::App("Minecraft".to_owned()), true, false));
    assert!(asked_first(&Stop::Code("vim".to_owned()), true, false));
}

/// The time to quit is the child's: a program that starts itself again, or
/// takes another name, has no more
#[test]
fn what_is_asked_to_quit_has_ten_seconds_in_all() {
    let _host = crate::tests::family("watch-quit");
    let mut watcher = Watcher::default();
    let lea = (1001, false);
    let later = |watcher: &mut Watcher, seconds| {
        for asked in watcher.quitting.values_mut() {
            for at in [&mut asked.first, &mut asked.seen] {
                *at = at.checked_sub(Duration::from_secs(seconds)).unwrap();
            }
        }
        watcher.scan();
    };
    assert_eq!(watcher.quit(lea, 1), How::Quit);
    assert_eq!(watcher.quit(lea, 1), How::Wait);
    later(&mut watcher, 8);
    assert_eq!(watcher.quit(lea, 1), How::Wait);
    assert_eq!(watcher.quit(lea, 2), How::Quit);
    // As long as it comes back
    for pid in 2..20 {
        later(&mut watcher, 2);
        assert_eq!(watcher.quit(lea, pid), How::Kill);
    }
    // Not another child's, nor its browsers
    assert_eq!(watcher.quit((1002, false), 1), How::Quit);
    assert_eq!(watcher.quit((1001, true), 1), How::Quit);
    // Gone, then opened again another day
    later(&mut watcher, 10);
    assert_eq!(watcher.quit(lea, 1), How::Quit);
}

#[test]
fn a_child_is_told_once_what_was_stopped() {
    let lea = |school| {
        let policy = parental_apps::Policy::new(&[], &BTreeSet::new());
        Watcher {
            children: BTreeMap::from([(1001, ("lea".to_owned(), policy, school))]),
            ..Watcher::default()
        }
    };
    let game = parental_apps::Process {
        pid: 4242,
        cgroup: "0::/user.slice/user-1001.slice/user@1001.service/app.slice/\
                 app-flatpak-org.example.Game-1234.scope"
            .to_owned(),
        ..Default::default()
    };
    let told = |user: &str, school| Some((user.to_owned(), Stop::App("Game".to_owned()), school));
    // Not allowed: stopped at once, the child told once
    let mut watcher = lea(false);
    assert_eq!(
        watcher.decide(1001, &game, true),
        Some((How::Kill, told("lea", false)))
    );
    assert_eq!(watcher.decide(1001, &game, false), Some((How::Kill, None)));
    // Not a child's process: nothing
    assert_eq!(watcher.decide(1000, &game, false), None);
    // Open when the time ran out: asked to quit, given time, then
    // stopped (told once)
    let mut watcher = lea(true);
    assert_eq!(
        watcher.decide(1001, &game, false),
        Some((How::Quit, told("lea", true)))
    );
    assert_eq!(watcher.decide(1001, &game, false), Some((How::Wait, None)));
    let long_ago = Instant::now().checked_sub(QUIT_WITHIN).unwrap();
    watcher.quitting.get_mut(&(1001, false)).unwrap().first = long_ago;
    assert_eq!(watcher.decide(1001, &game, false), Some((How::Kill, None)));
    // (under another name too)
    let renamed = parental_apps::Process {
        cgroup: game.cgroup.replace("Game", "Notes"),
        ..Default::default()
    };
    let (how, _) = watcher.decide(1001, &renamed, false).unwrap();
    assert_eq!(how, How::Kill);
    // Once the message is old, told again
    watcher.told.values_mut().for_each(|at| *at = long_ago);
    assert_eq!(
        watcher.decide(1001, &game, false),
        Some((How::Kill, told("lea", true)))
    );
}

#[test]
fn what_should_not_run_at_all_is_stopped_at_once() {
    let app = Stop::App("Minecraft".to_owned());
    // Not allowed by a parent, whatever the time
    assert!(!asked_first(&app, false, false));
    // Started once the time is up
    assert!(!asked_first(&app, true, true));
    let vim = Stop::Code("vim".to_owned());
    assert!(!asked_first(&vim, false, false));
    assert!(!asked_first(&vim, true, true));
    // A downloaded program, even while only the applications for school are
    // left
    let game = Stop::Downloaded("game".to_owned());
    assert!(!asked_first(&game, true, false));
}

/// A process of the tests' /proc, owned by the tests' user (Léa): its
/// program is `exe` (a link), run with `args`
pub(crate) fn process(host: &sterenn_core::host::Host, pid: u32, exe: &Path, args: &[&str]) {
    let dir = host.path(&format!("/proc/{pid}"));
    std::fs::create_dir_all(&dir).unwrap();
    let _ = std::fs::remove_file(dir.join("exe"));
    std::os::unix::fs::symlink(exe, dir.join("exe")).unwrap();
    let mut cmdline = Vec::new();
    for arg in args {
        cmdline.extend(arg.as_bytes());
        cmdline.push(0);
    }
    std::fs::write(dir.join("cmdline"), cmdline).unwrap();
    std::fs::write(dir.join("cgroup"), "0::/user.slice/app.scope\n").unwrap();
    let _ = std::os::unix::fs::symlink(&host.root, dir.join("root"));
}

/// What was started without being waited for, once it ran
fn calls_soon(host: &sterenn_core::host::Host, starting: &str) -> Vec<String> {
    let mut calls = Vec::new();
    for _ in 0..200 {
        calls = host
            .calls()
            .into_iter()
            .filter(|call| call.starts_with(starting))
            .collect();
        if !calls.is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    calls
}

/// With the applications validated by a parent, a program the child
/// downloaded is stopped at once, and the child told. Without, it runs
#[test]
fn stops_a_downloaded_program() {
    let host = crate::tests::family("watch-downloaded");
    let game = host.write("/home/lea/game", "");
    process(&host, 4242, &game, &["./game"]);
    Watching::new("en".to_owned()).turn();
    assert!(!host.calls().iter().any(|call| call.starts_with("kill")));
    crate::tests::set_rules(
        &host,
        "lea",
        &Rules {
            apps_enabled: true,
            ..Rules::default()
        },
    );
    process(&host, 4242, &game, &["./game"]);
    let mut watching = Watching::new("en".to_owned());
    watching.turn();
    assert!(host.calls().contains(&"kill -9 4242".to_owned()));
    let told = calls_soon(&host, "timeout ");
    assert_eq!(told.len(), 1);
    assert!(told[0].starts_with(&format!(
        "timeout 5 runuser -u lea -- env DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/{}/bus /usr/libexec/sterenn-notify",
        crate::tests::me()
    )));
    // Started again within 10 s: stopped, the child not told again
    watching.watcher.started(4242);
    assert_eq!(
        host.calls()
            .iter()
            .filter(|call| *call == "kill -9 4242")
            .count(),
        2
    );
    assert_eq!(calls_soon(&host, "timeout ").len(), 1);
    // Another account's process, or one gone: left alone
    watching.watcher.started(1);
    watching.watcher.started(999_999);
    assert_eq!(
        host.calls()
            .iter()
            .filter(|call| call.starts_with("kill"))
            .count(),
        2
    );
}

/// An application a parent did not allow is stopped, and the child can
/// ask for it (its agent is not there: told by a notification)
#[test]
fn stops_an_application_not_allowed() {
    let host = crate::tests::family("watch-app");
    let program = std::fs::canonicalize("/usr/bin/true").unwrap();
    host.write(
        "/usr/share/applications/org.example.Game.desktop",
        "[Desktop Entry]\nType=Application\nName=Game\nExec=/usr/bin/true\n",
    );
    crate::tests::set_rules(
        &host,
        "lea",
        &Rules {
            apps_enabled: true,
            ..Rules::default()
        },
    );
    process(&host, 4243, &program, &["true"]);
    let mut watching = Watching::new("en".to_owned());
    watching.turn();
    assert!(host.calls().contains(&"kill -9 4243".to_owned()));
    let blocked =
        std::fs::read_to_string(host.path("/var/lib/sterenn/parental-controls/lea.blocked"))
            .unwrap();
    assert!(blocked.contains("org.example.Game"));
    assert_eq!(calls_soon(&host, "timeout ").len(), 1);
    // Allowed since: it runs
    crate::tests::set_rules(
        &host,
        "lea",
        &Rules {
            apps_enabled: true,
            allowed_apps: BTreeSet::from(["org.example.Game".to_owned()]),
            ..Rules::default()
        },
    );
    watching.turn();
    assert_eq!(
        host.calls()
            .iter()
            .filter(|call| call.starts_with("kill"))
            .count(),
        1
    );
}

/// Every 2 seconds all day long: a turn where nothing changed starts no
/// program, whatever the child has open. (But for `date` once a parent has
/// answered a request, and the accounts, asked again once a minute)
#[test]
fn a_quiet_turn_starts_no_program() {
    let host = crate::tests::family("watch-quiet");
    let program = std::fs::canonicalize("/usr/bin/true").unwrap();
    for pid in 5000..5050 {
        process(&host, pid, &program, &["true"]);
    }
    let mut watching = Watching::new("en".to_owned());
    watching.turn();
    let before = host.calls().len();
    watching.turn();
    assert_eq!(host.calls()[before..], [] as [String; 0]);
}

/// No children: nothing watched
#[test]
fn watches_no_one_without_children() {
    let host = crate::tests::family("watch-none");
    let game = host.write("/home/lea/game", "");
    process(&host, 4244, &game, &["./game"]);
    for user in ["lea", "tom"] {
        std::fs::remove_file(host.path(&format!("/var/lib/sterenn/parental-rules/{user}.json")))
            .unwrap();
    }
    let mut watching = Watching::new("en".to_owned());
    watching.watcher.quit((1001, false), 4244);
    watching.turn();
    assert!(watching.watcher.children.is_empty() && watching.watcher.quitting.is_empty());
    assert!(!host.calls().iter().any(|call| call.starts_with("kill")));
}

/// What it told a child is forgotten after a minute
#[test]
fn forgets_after_a_minute() {
    let _host = crate::tests::family("watch-forget");
    let ago = |seconds| {
        Instant::now()
            .checked_sub(Duration::from_secs(seconds))
            .unwrap()
    };
    let mut watcher = Watcher::default();
    watcher
        .told
        .insert((1001, Stop::App("Old".to_owned())), ago(61));
    watcher
        .told
        .insert((1001, Stop::App("New".to_owned())), ago(50));
    watcher.scan();
    let told: Vec<_> = watcher.told.keys().map(|(_, stop)| stop.clone()).collect();
    assert_eq!(told, [Stop::App("New".to_owned())]);
}

/// A process is a child's when the child's ids own it
#[test]
fn a_process_is_the_child_s_its_ids_own() {
    let host = crate::tests::family("watch-owner");
    let me = crate::tests::me();
    process(&host, 4245, Path::new("/usr/bin/true"), &["true"]);
    let mut watcher = Watcher::default();
    assert_eq!(watcher.child_of(4245), None);
    watcher.ids = vec![Ids::parse("", "lea", me)];
    assert_eq!(watcher.child_of(4245), Some((me, me)));
    assert_eq!(watcher.child_of(4246), None);
}

/// The children's ids and the applications are read again after a minute,
/// not at every turn, but at once when an application was installed
#[test]
fn reads_ids_and_apps_again_after_a_minute() {
    let host = crate::tests::family("watch-again");
    let me = crate::tests::me();
    host.write(
        "/usr/share/applications/org.example.Game.desktop",
        "[Desktop Entry]\nType=Application\nName=Game\nExec=/usr/bin/true\n",
    );
    let rules = Rules {
        apps_enabled: true,
        ..Rules::default()
    };
    crate::tests::set_rules(&host, "lea", &rules);
    let mut watching = Watching::new("en".to_owned());
    watching.ids = (
        Instant::now(),
        BTreeMap::from([("lea".to_owned(), Ids::parse("", "lea", 4321))]),
    );
    watching.apps = Some(Installed {
        read: Instant::now(),
        changes: changes(),
        list: Vec::new(),
        flatpaks: BTreeSet::new(),
    });
    let listed = |watching: &Watching| {
        let apps = watching.apps.as_ref().unwrap();
        (apps.list.len(), apps.flatpaks.len())
    };
    watching.turn();
    assert_eq!(watching.ids.1["lea"].uid, 4321);
    assert_eq!(listed(&watching), (0, 0));
    let ago = Instant::now()
        .checked_sub(APPS_AGAIN + Duration::from_secs(1))
        .unwrap();
    watching.ids.0 = ago;
    watching.apps.as_mut().unwrap().read = ago;
    watching.turn();
    assert_eq!(watching.ids.1["lea"].uid, me);
    assert_eq!(listed(&watching), (1, 0));
    // A Flatpak a parent installs is known at the next turn
    std::fs::create_dir_all(host.path("/var/lib/flatpak/app/org.example.New")).unwrap();
    watching.turn();
    assert_eq!(listed(&watching), (1, 1));
}

/// With the applications validated, KDE Connect runs only for a child
/// allowed to link a phone
#[test]
fn kde_connect_needs_the_phone_allowed() {
    let host = crate::tests::family("watch-phone");
    let me = crate::tests::me();
    let kde_connect = parental_apps::Process {
        pid: 4246,
        exe: Some(std::path::PathBuf::from("/usr/bin/kdeconnectd")),
        host_root: true,
        host_program: true,
        ..Default::default()
    };
    for (apps_enabled, phone, stopped) in [
        (true, false, true),
        (true, true, false),
        (false, false, false),
    ] {
        let rules = Rules {
            apps_enabled,
            phone,
            ..Rules::default()
        };
        crate::tests::set_rules(&host, "lea", &rules);
        let mut watching = Watching::new("en".to_owned());
        watching.turn();
        let (_, policy, _) = &watching.watcher.children[&me];
        let stop = policy.check(&kde_connect, &|_| parental_apps::Place::System);
        assert_eq!(
            stop.is_some(),
            stopped,
            "apps {apps_enabled}, phone {phone}"
        );
    }
}

/// The child is told why: not allowed, or closed with the time up
#[test]
fn tells_the_child_why() {
    let host = crate::tests::family("watch-tell");
    let me = crate::tests::me();
    tell_child("lea", me, &Stop::App("Game".to_owned()), true);
    crate::tests::told(&host, 1);
    tell_child("lea", me, &Stop::App("Game".to_owned()), false);
    crate::tests::told(&host, 2);
    tell_child("lea", me, &Stop::Code("Game".to_owned()), true);
    let told = crate::tests::told(&host, 3);
    assert_eq!(told.len(), 3);
    assert!(told.iter().all(|words| words.contains("Game")));
    assert_ne!(told[0], told[1]);
    assert_eq!(told[0], told[2]);
    // (never on the command line)
    assert!(!host.calls().iter().any(|call| call.contains("Game")));
    assert!(unix_now() > 1_700_000_000);
}

/// With no child logged in, every program is looked for once a minute only
#[test]
fn looks_seldom_while_nobody_is_in() {
    let host = crate::tests::family("watch-nobody");
    let mut watching = Watching::new("en".into());
    let looked = |watching: &mut Watching| {
        watching.watcher.scanned = Some(Instant::now() - Duration::from_secs(2));
        watching.turn();
        watching
            .watcher
            .scanned
            .is_some_and(|at| at.elapsed() < Duration::from_secs(1))
    };
    // Where systemd keeps them cannot be read: as if someone was in
    assert!(looked(&mut watching));
    std::fs::create_dir_all(host.path(SLICES)).unwrap();
    assert!(!looked(&mut watching));
    watching.watcher.scanned = Some(Instant::now() - SCAN_AGAIN - Duration::from_secs(1));
    watching.turn();
    assert!(watching.watcher.scanned.unwrap().elapsed() < SCAN_AGAIN);
    // Tom logs in
    std::fs::create_dir_all(host.path(&format!("{SLICES}/user-1003.slice"))).unwrap();
    assert!(looked(&mut watching));
}

/// A browser open when its rules came is asked to quit, so that it keeps
/// its pages, then stopped. Started again without them, stopped at once
#[test]
fn a_browser_without_its_rules_is_closed() {
    let host = crate::tests::family("watch-browser");
    let me = crate::tests::me();
    let firefox = Path::new("/app/lib/firefox/firefox");
    let command = [firefox.to_str().unwrap()];
    process(&host, 4247, firefox, &command);
    // (its sandbox is the tests' system: its root folder)
    host.write(
        "/.flatpak-info",
        "[Application]\nname=org.mozilla.firefox\n",
    );
    let kills = |signal: i32| {
        let kill = format!("kill -{signal} 4247");
        host.calls().iter().filter(|call| **call == kill).count()
    };
    let mut watching = Watching::new("en".to_owned());
    // The rules are being written: left alone
    watching.turn();
    assert_eq!((kills(SIGTERM), kills(SIGKILL)), (0, 0));
    let late = |watching: &mut Watching| {
        let since = Instant::now().checked_sub(RULES_WITHIN).unwrap();
        watching.watcher.browsing.insert(me, since);
    };
    late(&mut watching);
    watching.turn();
    assert_eq!((kills(SIGTERM), kills(SIGKILL)), (1, 0));
    let told = crate::tests::told(&host, 1);
    assert!(told[0].starts_with("Firefox was closed"), "{told:?}");
    // Time to quit, then no more
    watching.turn();
    assert_eq!((kills(SIGTERM), kills(SIGKILL)), (1, 0));
    let long_ago = Instant::now().checked_sub(QUIT_WITHIN).unwrap();
    // (a look that comes late too)
    let asked = watching.watcher.quitting.get_mut(&(me, true)).unwrap();
    (asked.first, asked.seen) = (long_ago, long_ago);
    watching.turn();
    assert_eq!((kills(SIGTERM), kills(SIGKILL)), (1, 1));
    // At its start
    watching.watcher.started(4247);
    assert_eq!((kills(SIGTERM), kills(SIGKILL)), (1, 2));
    // With its rules, it runs
    let rules = "/var/lib/sterenn/browser-rules/firefox/policies/policies.json";
    let rules = host.write(rules, "{}");
    let seen = host.path("/app/etc/firefox/policies/policies.json");
    std::fs::create_dir_all(seen.parent().unwrap()).unwrap();
    std::fs::hard_link(rules, &seen).unwrap();
    watching.watcher.started(4247);
    watching.turn();
    assert_eq!((kills(SIGTERM), kills(SIGKILL)), (1, 2));
    // VPNs allowed by a parent, or no filter: no rules to have
    std::fs::remove_file(&seen).unwrap();
    for free in [
        Rules {
            browser_vpns: true,
            ..Rules::default()
        },
        Rules {
            web_filter: false,
            ..Rules::default()
        },
    ] {
        crate::tests::set_rules(&host, "lea", &free);
        watching.turn();
        watching.watcher.started(4247);
    }
    assert_eq!((kills(SIGTERM), kills(SIGKILL)), (1, 2));
}

/// The time up with the applications for school kept, a browser is not
/// closed for rules that it did not have
#[test]
fn school_time_brings_no_rules_to_a_browser() {
    let free = Rules {
        web_filter: false,
        ..Rules::default()
    };
    assert!(free.for_school().filters_web());
    assert!(!free.for_school().blocks_browser_vpns());
    let allowed = Rules {
        browser_vpns: true,
        ..Rules::default()
    };
    assert!(!allowed.for_school().blocks_browser_vpns());
    assert!(Rules::default().for_school().blocks_browser_vpns());
    // Only what was open before gets the time to quit
    let browser = Stop::Browser("Firefox".to_owned());
    assert!(asked_first(&browser, false, false));
    assert!(!asked_first(&browser, false, true));
}
