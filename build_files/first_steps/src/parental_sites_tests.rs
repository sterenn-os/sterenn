// The websites a parent blocks or allows (parental_sites.rs)

use super::*;

fn rules(json: &str) -> Rules {
    Rules::from_json(json).unwrap()
}

#[test]
fn sites() {
    for (typed, expected) in [
        ("roblox.com", Some("roblox.com")),
        ("  https://www.Roblox.com/games?x=1 ", Some("roblox.com")),
        (
            "http://user@m.youtube.com:8080/watch",
            Some("m.youtube.com"),
        ),
        ("*.tiktok.com.", Some("tiktok.com")),
        ("www.com", Some("www.com")),
        ("fr.wikipedia.org#top", Some("fr.wikipedia.org")),
        ("roblox", None),
        ("192.168.1.10", None),
        ("[::1]", None),
        ("-bad.com", None),
        ("exa mple.com", None),
        ("élysée.fr", None),
        ("a.com/x\n--server=1.2.3.4", Some("a.com")),
        ("a.com\n--server=1.2.3.4", None),
        ("", None),
    ] {
        assert_eq!(site(typed).as_deref(), expected, "{typed}");
    }
    assert!(under("m.youtube.com", "youtube.com"));
    assert!(under("youtube.com", "youtube.com"));
    assert!(!under("notyoutube.com", "youtube.com"));
    for (name, expected) in [
        ("upload.wikimedia.org", "wikimedia.org"),
        ("www.bbc.co.uk", "bbc.co.uk"),
        ("lea.github.io", "lea.github.io"),
        ("a.b.lea.github.io", "lea.github.io"),
        ("github.io", "github.io"),
        ("youtube.com", "youtube.com"),
        ("service-public.gouv.fr", "service-public.gouv.fr"),
        ("www.lumni.fr", "lumni.fr"),
    ] {
        assert_eq!(base(name), expected, "{name}");
    }
    // Five labels: the country's second level is two from the end
    assert_eq!(base("a.b.example.co.uk"), "example.co.uk");
    assert_eq!(address(1000), Ipv4Addr::new(127, 100, 3, 232));
    assert_eq!(address(70000), Ipv4Addr::new(127, 101, 17, 112));
}

#[test]
fn filter_options() {
    let log = "/run/sterenn/parental-dns/1001.log";
    // The family filter, a blocked site, the social networks, an
    // exception to the filter (and one also blocked). The allowed sites
    // only count with "Only allowed sites"
    let normal = dnsmasq_args(
        &rules(
            r#"{"web_filter":true,"sites":{"blocked":["roblox.com","twitch.tv"],"exceptions":["vikidia.org","twitch.tv"],"allowed":["google.com"],"social":true}}"#,
        ),
        1001,
        log,
    );
    assert_eq!(normal[0], "--listen-address=127.100.3.233");
    assert!(normal.contains(&"--server=185.228.168.168".to_owned()));
    let address = normal
        .iter()
        .find(|a| a.starts_with("--address=/") && a.contains("/roblox.com/"))
        .unwrap();
    assert!(address.contains("/tiktok.com/") && address.contains("/twitch.tv/"));
    assert!(normal.contains(&"--server=/vikidia.org/127.0.0.53".to_owned()));
    assert!(!normal.iter().any(|a| a.contains("google.com")));
    // No other filter by its name
    assert!(normal.iter().any(|a| a.contains("/dns.quad9.net/")));
    assert!(!normal.iter().any(|a| a.contains("#")));
    // Its queries are logged, to tell the child about a blocked site.
    // Without a list of blocked sites, they are not
    assert!(normal.contains(&format!("--log-facility={log}")));
    let filter_only = dnsmasq_args(&rules(r#"{"web_filter":true}"#), 1001, log);
    assert!(!filter_only.iter().any(|a| a.contains("log")));
    // Without the family filter: the usual DNS, no exceptions needed
    let unfiltered = dnsmasq_args(
        &rules(
            r#"{"web_filter":false,"sites":{"blocked":["roblox.com"],"exceptions":["vikidia.org"]}}"#,
        ),
        1001,
        log,
    );
    assert!(unfiltered.contains(&"--server=127.0.0.53".to_owned()));
    assert!(!unfiltered.iter().any(|a| a.contains("vikidia")));
    // Only allowed sites: nothing else answered, the allowed ones (and
    // what they need) through the filter, into the sets
    let strict = dnsmasq_args(
        &rules(
            r#"{"web_filter":true,"sites":{"blocked":["roblox.com"],"exceptions":["vikidia.org"],"allowed":["fr.wikipedia.org"],"only_allowed":true}}"#,
        ),
        1001,
        log,
    );
    assert!(strict.contains(&"--address=/#/".to_owned()));
    assert!(
        !strict
            .iter()
            .any(|a| a.contains("roblox") || a.contains("vikidia"))
    );
    let server = strict
        .iter()
        .find(|a| a.ends_with("/185.228.169.168"))
        .unwrap();
    assert!(server.contains("/fr.wikipedia.org/") && server.contains("/wikimedia.org/"));
    assert!(server.contains("/fonts.gstatic.com/"));
    assert!(strict.iter().any(|a| a.starts_with("--nftset=/")
        && a.ends_with(
            "/4#inet#sterenn_parental#allowed4_1001,6#inet#sterenn_parental#allowed6_1001"
        )));
    assert!(strict.contains(&format!("--log-facility={log}")));
    // No option of a parent's list can be anything but a site's name
    let odd = rules(r#"{"sites":{"blocked":["a.com --server=1.2.3.4","b.com/c"]}}"#);
    assert!(odd.blocked_sites.is_empty());
}

/// "Only allowed sites", once the time for school too: what a parent
/// blocked stays so, among what opens with every list as well
#[test]
fn what_a_child_cannot_open() {
    let blocked = rules(r#"{"sites":{"blocked":["roblox.com"],"social":true}}"#);
    assert!(closed(&blocked, "www.roblox.com") && closed(&blocked, "tiktok.com"));
    assert!(!closed(&blocked, "vikidia.org"));
    let only = rules(
        r#"{"sites":{"blocked":["roblox.com","games.vikidia.org"],
            "allowed":["vikidia.org"],"only_allowed":true}}"#,
    );
    assert!(!closed(&only, "fr.vikidia.org"));
    assert!(closed(&only, "www.games.vikidia.org"));
    assert!(closed(&only, "example.org") && closed(&only, "roblox.com"));
    assert!(!closed(&rules("{}"), "example.org"));
    // Five labels: the country's second level is two from the end
    assert_eq!(base("a.b.example.co.uk"), "example.co.uk");
}

#[test]
fn a_blocked_site_stays_blocked_with_only_allowed_sites() {
    let sites = r#""blocked":["unpkg.com","jsdelivr.net","wikimedia.org","games.lumni.fr","fr.vikidia.org"]"#;
    let youngest = rules(&format!(
        r#"{{"sites":{{{sites},"allowed":["lumni.fr","wikipedia.org","fr.vikidia.org"],"only_allowed":true}}}}"#
    ));
    let school = rules(&format!(
        r#"{{"sites":{{{sites}}},"school":{{"sites":["lumni.fr","wikipedia.org","fr.vikidia.org"]}}}}"#
    ))
    .for_school();
    for rules in [youngest, school] {
        let reachable = reachable(&rules);
        for closed in ["unpkg.com", "cdn.jsdelivr.net", "wikimedia.org"] {
            assert!(!reachable.contains(closed), "{closed}");
        }
        // On both lists: the one of the sites that open decides
        for open in ["lumni.fr", "fr.vikidia.org", "code.jquery.com"] {
            assert!(reachable.contains(open), "{open}");
        }
        let args = dnsmasq_args(&rules, 1001, "log");
        let refused: Vec<_> = args
            .iter()
            .filter(|arg| arg.starts_with("--address=/") && arg.contains("lumni"))
            .collect();
        assert_eq!(refused, ["--address=/games.lumni.fr/"]);
        assert!(!args.iter().any(|arg| arg.contains("unpkg")));
    }
    assert!(LOADED_ONLY.iter().all(|site| TECHNICAL.contains(site)));
}

#[test]
fn long_lists_of_sites() {
    // The most a parent can add, for each kind of list
    let sites: Vec<String> = (0..500)
        .map(|i| format!("a-rather-long-name-{i}.example.org"))
        .collect();
    let list = serde_json::to_string(&sites).unwrap();
    for (kind, more, lists) in [
        ("blocked", "", 1),
        ("exceptions", "", 1),
        // One for each server and one for the firewall
        (
            "allowed",
            r#","only_allowed":true"#,
            FAMILY_SERVERS.len() + 1,
        ),
    ] {
        let args = dnsmasq_args(
            &rules(&format!(
                r#"{{"web_filter":true,"sites":{{"{kind}":{list}{more}}}}}"#
            )),
            4_294_967_294,
            "/run/sterenn/parental-dns/4294967294.log",
        );
        // dnsmasq's limit for a line
        assert!(args.iter().all(|arg| arg.len() < 1000), "{kind}");
        for site in &sites {
            let name = format!("/{site}/");
            let given = args.iter().filter(|arg| arg.contains(&name)).count();
            assert_eq!(given, lists, "{kind}: {site}");
        }
    }
}

#[test]
fn blocked_asked() {
    // A blocked site typed alone. Blocked parts of two other pages. Two
    // next to the lookups of the browser, of its add-ons and of its
    // address bar only
    let log = "Dec  6 10:00:00 dnsmasq[812]: query[A] www.roblox.com from 127.0.0.1\n\
        Dec  6 10:00:00 dnsmasq[812]: config www.roblox.com is NXDOMAIN\n\
        Dec  6 10:05:00 dnsmasq[812]: query[A] www.lemonde.fr from 127.0.0.1\n\
        Dec  6 10:05:01 dnsmasq[812]: query[A] connect.facebook.net from 127.0.0.1\n\
        Dec  6 10:06:00 dnsmasq[812]: query[A] firefox.settings.services.mozilla.com from 127.0.0.1\n\
        Dec  6 10:06:01 dnsmasq[812]: query[AAAA] www.tiktok.com from 127.0.0.1\n\
        Dec  6 10:06:59 dnsmasq[812]: query[A] cdn.jsdelivr.net from 127.0.0.1\n\
        Dec  6 10:07:00 dnsmasq[812]: query[A] www.google.com from 127.0.0.1\n\
        Dec  6 10:07:00 dnsmasq[812]: query[A] www.twitch.tv from 127.0.0.1\n\
        Dec  6 10:07:30 dnsmasq[812]: query[A] accounts.google.com from 127.0.0.1\n\
        Dec  6 10:07:31 dnsmasq[812]: query[A] accounts.youtube.com from 127.0.0.1\n\
        Dec  6 10:08:00 dnsmasq[812]: query[A] roblox.com from 127.0.0.1";
    let blocked = "roblox.com facebook.net tiktok.com twitch.tv youtube.com";
    let blocked: BTreeSet<String> = blocked.split(' ').map(str::to_owned).collect();
    assert_eq!(
        asked_blocked(&queries(log), &blocked),
        ["roblox.com", "tiktok.com", "twitch.tv"]
    );
    // The search engine blocked too
    let both = ["google.com", "twitch.tv"].map(str::to_owned).into();
    assert_eq!(asked_blocked(&queries(log), &both), ["twitch.tv"]);
}

#[test]
fn refused() {
    let log = "Nov 30 16:42:01 dnsmasq[812]: query[A] upload.wikimedia.org from 127.0.0.1\n\
        Nov 30 16:42:01 dnsmasq[812]: config upload.wikimedia.org is NXDOMAIN\n\
        Nov 30 16:42:02 dnsmasq[812]: 7 127.0.0.1/40112 query[AAAA] WWW.YouTube.com from 127.0.0.1\n\
        Nov 30 16:42:02 dnsmasq[812]: query[HTTPS] www.youtube.com from 127.0.0.1\n\
        Nov 30 16:42:03 dnsmasq[812]: query[A] firefox.settings.services.mozilla.com from 127.0.0.1\n\
        Nov 30 16:42:03 dnsmasq[812]: query[A] ciscobinary.openh264.org from 127.0.0.1\n\
        Nov 30 16:42:03 dnsmasq[812]: query[A] vikidia.org from 127.0.0.1\n\
        Nov 30 16:42:04 dnsmasq[812]: query[A] 4.3.2.1.in-addr.arpa from 127.0.0.1";
    let names: Vec<String> = queries(log).into_iter().map(|(_, name)| name).collect();
    assert_eq!(names.len(), 6);
    let reachable = reachable(&rules(
        r#"{"sites":{"allowed":["vikidia.org"],"only_allowed":true}}"#,
    ));
    let refused: BTreeSet<String> = names
        .iter()
        .filter_map(|name| refused_site(name, &reachable))
        .collect();
    assert_eq!(
        refused,
        ["wikimedia.org".to_owned(), "youtube.com".to_owned()].into()
    );
    let mut attempts = vec![
        Attempt {
            site: "old.com".into(),
            unix: 1000,
        },
        Attempt {
            site: "youtube.com".into(),
            unix: 90_000,
        },
        Attempt {
            site: "vikidia.org".into(),
            unix: 90_000,
        },
    ];
    assert!(record(&mut attempts, &refused, &reachable, 100_000));
    assert_eq!(
        attempts,
        vec![
            Attempt {
                site: "wikimedia.org".into(),
                unix: 100_000
            },
            Attempt {
                site: "youtube.com".into(),
                unix: 100_000
            },
        ]
    );
    assert!(!record(
        &mut attempts,
        &BTreeSet::new(),
        &reachable,
        100_001
    ));
    let json = attempts_json(&attempts);
    assert!(json.contains("wikimedia.org") && json.contains("100000"));
}

#[test]
fn refused_lately() {
    let host = crate::host::Host::new("parental-sites-attempts");
    assert!(load_attempts("lea").is_empty());
    host.write(
        &format!("{}/lea.refused", crate::parental_rules::STATE_DIR),
        r#"[{"site": "roblox.com", "unix": 5}, {"site": "not a site", "unix": 6}, {"site": "a.org"}]"#,
    );
    assert_eq!(
        load_attempts("lea"),
        [Attempt {
            site: "roblox.com".into(),
            unix: 5
        }]
    );
    // Kept a day: two hours old stays, a day old goes
    let at = |site: &str, unix: u64| Attempt {
        site: site.into(),
        unix,
    };
    let mut attempts = vec![
        at("hours.org", 100_000 - 7200),
        at("day.org", 100_000 - ATTEMPTS_FOR),
    ];
    assert!(record(
        &mut attempts,
        &BTreeSet::new(),
        &BTreeSet::new(),
        100_000
    ));
    assert_eq!(attempts, [at("hours.org", 100_000 - 7200)]);
}

#[test]
fn tells_the_child_about_a_site_it_tried_to_open() {
    let log = "Nov 30 16:42:01 dnsmasq[812]: query[A] vikidia.org from 127.0.0.1\n\
        Nov 30 16:42:03 dnsmasq[812]: query[A] cdn.adverts.net from 127.0.0.1\n\
        Nov 30 16:50:00 dnsmasq[812]: query[A] www.roblox.com from 127.0.0.1\n\
        Nov 30 16:50:00 dnsmasq[812]: query[AAAA] roblox.com from 127.0.0.1\n\
        Nov 30 16:51:08 dnsmasq[812]: query[A] cdn.jsdelivr.net from 127.0.0.1\n\
        Nov 30 16:51:10 dnsmasq[812]: query[A] youtube.com from 127.0.0.1\n\
        Nov 30 16:51:12 dnsmasq[812]: query[A] sterenn-os.org from 127.0.0.1\n\
        query[A] odd.com from 127.0.0.1";
    let queries = queries(log);
    assert_eq!(queries[0], (Some(60_121), "vikidia.org".to_owned()));
    let reachable = reachable(&rules(
        r#"{"sites":{"allowed":["vikidia.org"],"only_allowed":true}}"#,
    ));
    // The advert of an allowed page, and a line without a time, are not
    // told about
    let asked = asked_for(&queries, &reachable);
    assert_eq!(asked, ["roblox.com", "youtube.com"]);
    // What the address bar asks as an address is typed hides nothing, and
    // is told alone only. Another page of the same site explains its parts
    let typed = |names: &[&str], allowed: &str| {
        let names = names.iter().map(|name| (Some(60_121), (*name).to_owned()));
        let reachable = BTreeSet::from([allowed.to_owned()]);
        asked_for(&names.collect::<Vec<_>>(), &reachable)
    };
    for engine in SUGGESTIONS {
        let names = [engine, "www.roblox.com"];
        assert_eq!(typed(&names, "vikidia.org"), ["roblox.com"]);
        assert_eq!(typed(&names, &base(engine)), ["roblox.com"]);
    }
    let names = ["www.google.com", "filters.adtidy.org"];
    assert_eq!(typed(&names[..1], "vikidia.org"), ["google.com"]);
    let names = ["docs.google.com", "www.youtube.com"];
    assert!(typed(&names, "google.com").is_empty());
}
