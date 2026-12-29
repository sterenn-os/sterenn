// The parental rules: files damaged, from an older version or a newer one.
// Their JSON, new children's rules, what the limits, bedtime, sites and
// school time give, the time used and what each switch asks of the service.

use super::*;

#[test]
fn damaged_rules() {
    // Cut or not an object: no rules (the caller keeps the last ones)
    for text in ["", "{", "[1]", "\"x\""] {
        assert_eq!(Rules::from_json(text), None, "{text}");
    }
    // Wrong types and numbers out of range: each value falls back or
    // is capped, the others are kept
    let rules = Rules::from_json(
        r#"{"limit": {"enabled": true, "weekdays": 99999999999999, "weekend": -4,
            "days": [-5, "x", null, 1.5, 30, 30, 30]},
            "bedtime": {"enabled": "yes", "start": 5000, "end": [1]},
            "apps": {"enabled": true, "allowed": [1, {"a": 1}, "org.ok.App"]},
            "sites": {"blocked": ["exa mple.com", "-x.com", "ok.example", 3]},
            "school": {"apps": "none"}}"#,
    )
    .unwrap();
    let default = Rules::default();
    assert!(rules.limit_enabled);
    assert_eq!(rules.limits, [1440, 1440, 1440, 1440, 30, 30, 30]);
    assert!(!rules.bedtime_enabled);
    assert_eq!(rules.bedtime_start, 24 * 60 - 1);
    assert_eq!(rules.bedtime_end, default.bedtime_end);
    assert_eq!(
        rules.allowed_apps.iter().collect::<Vec<_>>(),
        ["org.ok.App"]
    );
    assert_eq!(
        rules.blocked_sites.iter().collect::<Vec<_>>(),
        ["ok.example"]
    );
    assert_eq!(rules.school_apps, default.school_apps);
    // Each time of the evening, the last minute of the day at most
    let late =
        Rules::from_json(r#"{"bedtime": {"start": 1440, "start_weekend": 1440, "end": 1440}}"#)
            .unwrap();
    assert_eq!(
        (
            late.bedtime_start,
            late.bedtime_start_weekend,
            late.bedtime_end
        ),
        (1439, 1439, 1439)
    );
    // A file without both switches is damaged: the default rules, not none
    for text in [
        r#"{"limit": {"enabled": false}, "bedtime": {}}"#,
        r#"{"limit": {}, "bedtime": {"enabled": false}}"#,
    ] {
        assert_eq!(Rules::from_file(text), None, "{text}");
    }
    let none = Rules::none();
    assert!(!none.limit_enabled && !none.bedtime_enabled && !none.web_filter);
}

/// The window says which account's file is damaged, while a new child's
/// rules apply
#[test]
fn a_damaged_file_is_known() {
    let host = crate::host::Host::new("rules-damaged");
    let file = "/var/lib/sterenn/parental-rules/lea.json";
    assert_eq!((Rules::load("lea"), Rules::damaged("lea")), (None, false));
    // (cut, or handed over empty by the helper, which could not read it)
    for text in ["{\"limit\": {\"enab", ""] {
        host.write(file, text);
        assert_eq!(Rules::load("lea"), Some(Rules::default()));
        assert!(Rules::damaged("lea"));
    }
    host.write(file, &Rules::none().to_json());
    assert_eq!(Rules::load("lea"), Some(Rules::none()));
    assert!(!Rules::damaged("lea"));
}

#[test]
fn the_time_and_the_time_used() {
    let host = crate::host::Host::new("parental-rules-now");
    host.program("date", "echo 2025-12-03 21 04 3 1764792245");
    let now = Now::read().unwrap();
    assert_eq!(
        (now.date.as_str(), now.minute, now.weekday),
        ("2025-12-03", 21 * 60 + 4, 3)
    );
    // Read again a second later, not at each redraw
    host.program("date", "echo 2025-12-03 21 05 3 1764792305");
    assert_eq!(Now::read().unwrap().minute, 21 * 60 + 4);
    assert_eq!(Now::date().unwrap().minute, 21 * 60 + 5);
    assert!(Now::parse("2025-12-03 21 60 3 1764792245").is_none());
    assert!(Now::parse("2025-12-03 24 00 3 1764792245").is_none());
    // The service wrote 600 s five seconds ago
    let path = host.write(
        &format!("{STATE_DIR}/lea.json"),
        r#"{"today": {"date": "2025-12-03", "seconds": 600}}"#,
    );
    std::fs::File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_764_792_240))
        .unwrap();
    assert_eq!(used_now("lea", &now), 605);
    assert_eq!(used_now("tom", &now), 0);
}

#[test]
fn the_end_is_the_same_minute_whenever_asked() {
    // 21:04:05 with 20 min 25 s left, then 21:04:58 with 19 min 32 s:
    // both end at 21:24:30
    let early = Now::parse("2025-12-03 21 04 3 1764792245").unwrap();
    let late = Now::parse("2025-12-03 21 04 3 1764792298").unwrap();
    assert_eq!(early.minute_in(1225), 21 * 60 + 24);
    assert_eq!(late.minute_in(1172), 21 * 60 + 24);
    // Past midnight
    assert_eq!(late.minute_in(3 * 3600), 4);
    // The time since the service counted, at most a tick
    assert_eq!(uncounted(1764792240, &early), 5);
    assert_eq!(uncounted(1764792240, &late), TICK_SECONDS);
    assert_eq!(uncounted(1764792300, &late), 0);
    // Out of range: nothing, rather than a sum that overflows
    assert!(Now::parse("2025-12-03 4294967295 04 3 1764792245").is_none());
    assert!(Now::parse("2025-12-03 21 60 3 1764792245").is_none());
    assert!(Now::parse("2025-12-03 21 04 8 1764792245").is_none());
    assert_eq!(day_number("9223372036854775807-12-31"), None);
    assert_eq!(day_number("0-01-01"), None);
    assert_eq!(day_number("9999-12-31"), Some(2_932_896));
}

#[test]
fn the_time_used_up_to_now() {
    let now = Now::parse("2025-12-03 21 04 3 1764792245").unwrap();
    let usage = Usage::from_json(r#"{"today": {"date": "2025-12-03", "seconds": 600}}"#);
    // Written 5 s ago: 5 s more. Long ago: a tick at most
    assert_eq!(used_at(&usage, Some(1764792240), &now), 605);
    assert_eq!(used_at(&usage, Some(1764790000), &now), 600 + TICK_SECONDS);
    assert_eq!(used_at(&usage, None, &now), 600);
    // Yesterday's count: nothing used today yet
    let yesterday = Usage::from_json(r#"{"today": {"date": "2025-12-02", "seconds": 600}}"#);
    assert_eq!(used_at(&yesterday, Some(1764792240), &now), 0);
}

#[test]
fn what_takes_the_web_filter() {
    assert!(!Rules::none().filters_web());
    let with = |change: fn(&mut Rules)| {
        let mut rules = Rules::none();
        change(&mut rules);
        rules.filters_web()
    };
    assert!(with(|r| r.web_filter = true));
    assert!(with(|r| r.only_allowed = true));
    assert!(with(|r| r.block_social = true));
    assert!(with(|r| {
        r.blocked_sites.insert("example.org".to_owned());
    }));
    // Screen time alone does not
    assert!(!with(|r| r.limit_enabled = true));
}

#[test]
fn account_names() {
    for user in ["lea", "tom2", "_x", "anne-marie", "a_b", &"a".repeat(32)] {
        assert!(valid_user(user), "{user}");
    }
    for user in [
        "",
        "Lea",
        "2tom",
        "-x",
        "a b",
        "a/b",
        "../x",
        "léa",
        &"a".repeat(33),
    ] {
        assert!(!valid_user(user), "{user}");
    }
}

#[test]
fn app_ids_from_the_child_are_checked() {
    assert_eq!(
        clean_app_id(" org.mozilla.firefox\n").as_deref(),
        Some("org.mozilla.firefox")
    );
    assert_eq!(clean_app_id("steam").as_deref(), Some("steam"));
    assert_eq!(clean_app_id(""), None);
    assert_eq!(clean_app_id("../../etc"), None);
    assert_eq!(clean_app_id("a b"), None);
    assert_eq!(clean_app_id("a-b").as_deref(), Some("a-b"));
    assert_eq!(clean_app_id("-me"), None);
    assert_eq!(clean_app_id(&"x".repeat(129)), None);
}

#[test]
fn for_school() {
    let mut rules = Rules::default();
    rules.school_sites.insert("vikidia.org".to_owned());
    // Every application allowed: the applications for school picked
    let school = rules.for_school();
    assert!(school.apps_enabled && school.only_allowed);
    assert_eq!(school.allowed_apps, rules.school_apps);
    assert_eq!(school.allowed_sites, rules.school_sites);
    // Only some allowed: those of them
    rules.apps_enabled = true;
    rules.allowed_apps = ["org.kde.gcompris", "org.mozilla.firefox"]
        .map(str::to_owned)
        .into();
    assert_eq!(
        rules.school_apps_kept(),
        ["org.kde.gcompris".to_owned()].into()
    );
    assert_eq!(rules.for_school().allowed_apps, rules.school_apps_kept());
}

#[test]
fn new_child_from_the_rules_offered() {
    let usual: BTreeSet<String> = ["org.mozilla.firefox".to_owned()].into();
    let rules = Rules::new_child_from(&Rules::to_start_with(), usual.clone());
    assert!(rules.apps_enabled && rules.allowed_apps == usual);
    assert!(rules.limit_enabled && rules.bedtime_enabled && rules.web_filter);
    // No application found: every application
    let none = Rules::new_child_from(&Rules::to_start_with(), BTreeSet::new());
    assert!(!none.apps_enabled);
}

#[test]
fn new_child_from_the_rules_set() {
    let usual: BTreeSet<String> = ["org.mozilla.firefox".to_owned()].into();
    let mut start = Rules::to_start_with();
    start.limits = [60, 60, 60, 60, 60, 90, 90];
    start.bedtime_start = 20 * 60;
    start.bedtime_start_weekend = 21 * 60;
    start.web_filter = false;
    start.apps_enabled = false;
    let rules = Rules::new_child_from(&start, usual.clone());
    assert_eq!(rules.limits, start.limits);
    assert_eq!(
        (
            rules.bedtime_start,
            rules.bedtime_start_weekend,
            rules.bedtime_end
        ),
        (20 * 60, 21 * 60, 7 * 60)
    );
    assert!(rules.limit_enabled && rules.bedtime_enabled);
    assert!(!rules.web_filter);
    // Not validated: every application, the ticks kept for later
    assert!(!rules.apps_enabled && rules.allowed_apps == usual);
}

#[test]
fn json() {
    let mut rules = Rules::default();
    rules.limits[2] = 180;
    rules.bedtime_start_weekend = 30;
    assert_eq!(Rules::from_json(&rules.to_json()), Some(rules.clone()));
    // Rules from before the days: two limits and one start
    let old = Rules::from_json(
        r#"{"limit":{"enabled":true,"weekdays":90,"weekend":150},"bedtime":{"enabled":true,"start":1230,"end":420}}"#,
    )
    .expect("rules");
    assert_eq!(old.limits, [90, 90, 90, 90, 90, 150, 150]);
    assert_eq!(old.bedtime_start_weekend, 1230);
    let mut apps = rules;
    apps.apps_enabled = true;
    apps.allowed_apps = [
        "org.mozilla.firefox".to_owned(),
        "com.system76.CosmicFiles".to_owned(),
    ]
    .into();
    assert_eq!(Rules::from_json(&apps.to_json()), Some(apps.clone()));
    // The three lists of sites stay apart
    let mut sites = apps;
    sites.blocked_sites = ["roblox.com".to_owned()].into();
    sites.exception_sites = ["vikidia.org".to_owned()].into();
    sites.allowed_sites = ["lumni.fr".to_owned()].into();
    sites.block_social = true;
    assert_eq!(Rules::from_json(&sites.to_json()), Some(sites.clone()));
    // The Family folder: open only, and writable in rules made before it
    let mut family = sites;
    family.family_folder = false;
    assert_eq!(Rules::from_json(&family.to_json()), Some(family.clone()));
    assert!(Rules::from_json("{}").is_some_and(|rules| rules.family_folder));
    // Linking a phone: off, and allowed in rules made before it
    let mut phone = family.clone();
    phone.phone = false;
    assert_eq!(Rules::from_json(&phone.to_json()), Some(phone.clone()));
    assert!(Rules::from_json("{}").is_some_and(|rules| rules.phone));
    // The family board: off, and on in rules made before it
    let mut board = phone.clone();
    board.board = false;
    assert_eq!(Rules::from_json(&board.to_json()), Some(board.clone()));
    assert!(Rules::from_json("{}").is_some_and(|rules| rules.board));
    // Videos of web pages: on, and off in rules made before them
    let mut videos = board.clone();
    videos.videos = true;
    assert_eq!(Rules::from_json(&videos.to_json()), Some(videos.clone()));
    assert!(Rules::from_json("{}").is_some_and(|rules| !rules.videos));
    assert!(!Rules::default().videos);
    // Torrents: the same
    let mut torrents = videos.clone();
    torrents.torrents = true;
    assert_eq!(
        Rules::from_json(&torrents.to_json()),
        Some(torrents.clone())
    );
    assert!(Rules::from_json("{}").is_some_and(|rules| !rules.torrents));
    assert!(!Rules::default().torrents);
    // The browsers' VPNs: blocked with a filter, until a parent allows them
    let mut vpns = torrents.clone();
    vpns.browser_vpns = true;
    assert_eq!(Rules::from_json(&vpns.to_json()), Some(vpns.clone()));
    assert!(!vpns.blocks_browser_vpns());
    assert!(Rules::from_json("{\"web_filter\": true}").is_some_and(|r| r.blocks_browser_vpns()));
    assert!(Rules::from_json("{}").is_some_and(|r| !r.blocks_browser_vpns()));
    // With "Only allowed sites" that switch does not show: blocked
    vpns.only_allowed = true;
    let read = Rules::from_json(&vpns.to_json());
    assert!(read.is_some_and(|rules| rules.blocks_browser_vpns()));
    // A file that is not JSON, or JSON of another shape: the default
    // rules, never none
    for damaged in [
        "",
        "{",
        "{}",
        "[]",
        r#"{"limit":{},"bedtime":{}}"#,
        r#"{"web_filter":false}"#,
    ] {
        assert_eq!(Rules::from_file(damaged), None, "{damaged}");
    }
    let off = r#"{"limit":{"enabled":false},"bedtime":{"enabled":false},"web_filter":false}"#;
    let off = Rules::from_file(off).unwrap();
    assert!(!off.limit_enabled && !off.bedtime_enabled && !off.web_filter);
    assert_eq!(Rules::from_file(&family.to_json()), Some(family));
    // The applications and sites for school. Rules from before: off,
    // with the first applications
    let mut school = Rules {
        school_enabled: true,
        ..Rules::default()
    };
    school.school_apps.remove("edu.mit.Scratch");
    school.school_sites.insert("vikidia.org".to_owned());
    assert_eq!(Rules::from_json(&school.to_json()), Some(school.clone()));
    let old = Rules::from_json("{}").unwrap();
    assert!(!old.school_enabled && old.school_sites.is_empty());
    // Only a warning once the time is up. Rules from before: closed
    let mut warn = school.clone();
    warn.set_limit_end(LimitEnd::Warn);
    assert!(warn.warn_only && !warn.school_enabled);
    assert_eq!(Rules::from_json(&warn.to_json()), Some(warn.clone()));
    assert_eq!(warn.limit_end(), LimitEnd::Warn);
    assert_eq!(old.limit_end(), LimitEnd::Close);
    assert_eq!(school.limit_end(), LimitEnd::School);
    assert_eq!(old.school_apps, Rules::default().school_apps);
    let mut usage = Usage::default();
    for day in 1..=9 {
        let n = Now {
            date: format!("2026-11-{day:02}"),
            minute: 0,
            weekday: 1,
            unix: 0,
        };
        usage.roll(&n, || true);
        usage.today.seconds = day;
    }
    assert_eq!(usage.history.len(), HISTORY_DAYS - 1);
    assert_eq!(Usage::from_json(&usage.to_json()), usage);
    assert!(valid_user("lea"));
    assert_eq!(day_number("1970-01-01"), Some(0));
    assert_eq!(
        day_number("2026-03-01"),
        day_number("2026-02-28").map(|d| d + 1)
    );
    assert_eq!(
        day_number("2024-03-01"),
        day_number("2024-02-28").map(|d| d + 2)
    );
    assert_eq!(day_number("2026-11-21"), Some(20_778));
    assert_eq!(day_number("nonsense"), None);
    assert!(!valid_user("../etc"));
    assert!(!valid_user("Lea"));
}

/// A rules file that cannot be read never lifts the limits. No file means
/// no rules, and one of another account stays its own.
#[test]
fn a_damaged_file_keeps_limits() {
    let host = crate::host::Host::new("damaged-rules");
    let path = "/var/lib/sterenn/parental-rules/lea.json";
    assert_eq!(Rules::load("lea"), None);
    let mine = Rules {
        limits: [30; 7],
        ..Rules::default()
    };
    host.write(path, &mine.to_json());
    assert_eq!(Rules::load("lea"), Some(mine));
    for damaged in [&b""[..], b"{\"limit\":", b"\xff\xfe\x00\x9c"] {
        std::fs::write(host.path(path), damaged).unwrap();
        assert_eq!(Rules::load("lea"), Some(Rules::default()));
        // (a parent can choose rules again)
        assert!(!Rules::unreadable("lea"));
        // Left as it is, for someone to look at
        assert_eq!(std::fs::read(host.path(path)).unwrap(), damaged);
    }
    std::fs::remove_file(host.path(path)).unwrap();
    std::fs::create_dir(host.path(path)).unwrap();
    assert_eq!(Rules::load("lea"), Some(Rules::default()));
}

/// After going back a version, a parent's change keeps what the newer
/// version set: its flags come back as they were, other unknown values not
#[test]
fn a_newer_version_s_rules() {
    let newer = r#"{"limit":{"enabled":true,"days":[60,60,60,60,60,90,90]},"phone":false,
        "board":false,"later":false,"note":"x","school":{"enabled":false,"more":true}}"#;
    let mut rules = Rules::from_json(newer).expect("rules");
    assert!(!rules.phone && !rules.board);
    rules.limits[0] = 30;
    let saved: Value = serde_json::from_str(&rules.to_json()).expect("json");
    assert_eq!(saved["later"], json!(false));
    assert_eq!(saved["limit"]["days"][0], json!(30));
    assert_eq!(
        (saved["phone"].clone(), saved["board"].clone()),
        (json!(false), json!(false))
    );
    assert!(saved.get("note").is_none());
    assert_eq!(Rules::from_json(&rules.to_json()), Some(rules));
}

#[test]
fn what_the_service_said() {
    let now = 1_765_000_000;
    let said = |stuck, filter_working, menu_locked| {
        Some(Alive {
            stuck,
            filter_working,
            menu_locked,
            time_saved: true,
        })
    };
    assert_eq!(alive("1765000000 1 1 1\n", now), said(false, true, true));
    assert_eq!(alive("1764999950 0 1 1", now), said(false, false, true));
    assert_eq!(alive("1764999950 1 0 1", now), said(false, true, false));
    assert!(!alive("1764999950 1 1 0", now).unwrap().time_saved);
    // Late by more than four ticks: stuck
    assert_eq!(alive("1764999900 1 1 1", now), said(true, true, true));
    // Clock put back since: not late
    assert_eq!(alive("1765000300 1 1 1", now), said(false, true, true));
    for unread in ["", "soon 1 1", "1765000000", "1765000000 1 1"] {
        assert_eq!(alive(unread, now), None, "{unread}");
    }
    assert_eq!(
        alive("-9223372036854775808 1 1 1", now),
        said(true, true, true)
    );
    // Four ticks exactly: still on time
    assert_eq!(
        alive(&format!("{} 1 1 1", now - 4 * TICK_SECONDS as i64), now),
        said(false, true, true)
    );
    // Nothing said yet: nothing to report
    assert_eq!(Some(Alive::default()), said(false, true, true));
}
