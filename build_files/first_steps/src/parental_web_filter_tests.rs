// The web filter as the service applies it: its nftables rules, each child's
// filter, and the sites refused.

use super::*;

#[test]
fn the_log_is_read_once_then_emptied() {
    use std::io::Write;
    let path = std::env::temp_dir().join(format!("sterenn-filter-log-{}", std::process::id()));
    let open = || {
        std::fs::OpenOptions::new()
            .read(true)
            .append(true)
            .create(true)
            .open(&path)
            .expect("log")
    };
    let mut file = open();
    file.write_all(b"query[A] a.org from 10.0.0.1\nquery[A] b.o")
        .expect("write");
    // The whole lines. The cut one waits
    let (bytes, offset) = read_log(&mut file, 0);
    assert_eq!(bytes, b"query[A] a.org from 10.0.0.1\n");
    assert_eq!(offset, 29);
    assert_eq!(std::fs::metadata(&path).expect("log").len(), 41);
    // The rest of it: read to the end, the log is emptied
    file.write_all(b"rg from 10.0.0.1\n").expect("write");
    let (bytes, offset) = read_log(&mut file, offset);
    assert_eq!(bytes, b"query[A] b.org from 10.0.0.1\n");
    assert_eq!(offset, 0);
    assert_eq!(std::fs::metadata(&path).expect("log").len(), 0);
    // Emptied by someone else meanwhile: from the start again
    file.write_all(b"query[A] c.org from 10.0.0.1\n")
        .expect("write");
    let (bytes, _) = read_log(&mut open(), 500);
    assert_eq!(bytes, b"query[A] c.org from 10.0.0.1\n");
    let _ = std::fs::remove_file(&path);
}

/// The web filter's rules only ever apply to the filtered accounts:
/// every rule that redirects or refuses starts with their ids, and each
/// child's DNS goes to their own filter
/// Children without subordinate ids, user id -> "Only allowed sites"
fn children(list: &[(u32, bool)]) -> BTreeMap<u32, (Ids, bool)> {
    list.iter()
        .map(|&(id, only)| (id, (Ids::parse("", "", id), only)))
        .collect()
}

#[test]
fn filters_only_the_chosen_accounts() {
    let rules = filter_rules(&children(&[(1002, false), (1001, false)]));
    let acting: Vec<&str> = rules
        .lines()
        .map(str::trim)
        .filter(|line| line.contains("reject") || line.contains("dnat"))
        .collect();
    assert_eq!(acting.len(), 9);
    for line in &acting {
        assert!(
            [
                "meta skuid { 1001, 1002 } ",
                "meta skuid 1001 ",
                "meta skuid 1002 "
            ]
            .iter()
            .any(|start| line.starts_with(start)),
            "{line}"
        );
    }
    // Everything else goes through
    assert_eq!(rules.matches("policy accept;").count(), 2);
    assert!(!rules.contains("policy drop"));
    // The table is replaced in one go, whether it was there or not
    assert!(rules.starts_with(&format!(
        "table inet {TABLE}\ndelete table inet {TABLE}\ntable inet {TABLE} {{\n"
    )));
    assert_eq!(rules.matches('{').count(), rules.matches('}').count());
    // Each child's DNS goes to their own filter, and nowhere else
    for id in [1001, 1002] {
        let to = format!("th dport 53 dnat ip to {}:53", parental_sites::address(id));
        let start = format!("meta skuid {id} ");
        let redirected = acting
            .iter()
            .any(|line| line.starts_with(&start) && line.ends_with(&to));
        assert!(redirected, "child {id}");
        // (a brother's filter may let more through)
        let refused = format!(
            "meta skuid {id} ip daddr != {} meta l4proto {{ tcp, udp }} th dport {{ 53, 853 }} reject",
            parental_sites::address(id)
        );
        assert!(acting.contains(&refused.as_str()), "child {id}");
    }
    // Without "Only allowed sites", no other address is refused
    assert!(!rules.contains("@allowed"));
    // One account
    assert!(filter_rules(&children(&[(1001, false)])).contains("meta skuid { 1001 } "));
    // "Only allowed sites" for one of two: only the addresses their
    // filter gave are reachable, for them alone
    let strict = filter_rules(&children(&[(1001, false), (1002, true)]));
    assert!(strict.contains("    set allowed4_1002 {\n        type ipv4_addr\n    }\n"));
    assert!(strict.contains("    set allowed6_1002 {\n        type ipv6_addr\n    }\n"));
    assert!(
        strict.contains(
            "meta skuid 1002 ip daddr != 127.0.0.0/8 ip daddr != @allowed4_1002 reject\n"
        )
    );
    assert!(
        strict.contains("meta skuid 1002 ip6 daddr != ::1 ip6 daddr != @allowed6_1002 reject\n")
    );
    assert!(!strict.contains("_1001"));
    assert_eq!(strict.matches('{').count(), strict.matches('}').count());
    // The programs of a child's containers (subordinate ids) are
    // filtered as the child's own, with its filter
    let subuid = "lea:589824:65536\ntom:524288:65536\n";
    let mut filters = children(&[(1001, false)]);
    filters.insert(1002, (Ids::parse(subuid, "lea", 1002), true));
    filters.insert(1003, (Ids::parse(subuid, "tom", 1003), false));
    let with_ids = filter_rules(&filters);
    assert!(with_ids.contains(
        "meta skuid { 1001, 1002, 1003, 524288-589823, 589824-655359 } ip6 daddr != ::1"
    ));
    assert!(with_ids.contains(&format!(
        "meta skuid {{ 1002, 589824-655359 }} ip daddr {{ 127.0.0.53, 127.0.0.54 }} meta l4proto {{ tcp, udp }} th dport 53 dnat ip to {}:53\n",
        parental_sites::address(1002)
    )));
    assert!(with_ids.contains("meta skuid { 1002, 589824-655359 } ip daddr != 127.0.0.0/8 ip daddr != @allowed4_1002 reject\n"));
    assert!(with_ids.contains("meta skuid { 1003, 524288-589823 } ip daddr { 127.0.0.53"));
    assert!(with_ids.contains("meta skuid 1001 ip daddr { 127.0.0.53"));
    assert_eq!(with_ids.matches('{').count(), with_ids.matches('}').count());
}

/// The lists of public resolvers and VPN ports are well formed (one
/// mistake and nftables refuses the whole table: no filter at all)
#[test]
fn lists_addresses_nftables_accepts() {
    for address in DOH_V4.split(", ") {
        let (ip, prefix) = address.split_once('/').unwrap_or((address, "32"));
        assert!(ip.parse::<std::net::Ipv4Addr>().is_ok(), "{address}");
        assert!(
            prefix.parse::<u8>().is_ok_and(|bits| bits <= 32),
            "{address}"
        );
    }
    for address in DOH_V6.split(", ") {
        let (ip, prefix) = address.split_once('/').unwrap_or((address, "128"));
        assert!(ip.parse::<std::net::Ipv6Addr>().is_ok(), "{address}");
        assert!(
            prefix.parse::<u8>().is_ok_and(|bits| bits <= 128),
            "{address}"
        );
    }
    for port in VPN_UDP.split(", ").chain(VPN_TCP.split(", ")) {
        assert!(port.parse::<u16>().is_ok_and(|port| port > 0), "{port}");
    }
}

use crate::tests::{family, me, now};
use sterenn_core::host::Host;

/// The children filtered, with these rules
fn filtered(rules: &Rules) -> Filtered {
    let me = me();
    BTreeMap::from([(
        me,
        ("lea".to_owned(), rules.clone(), Ids::parse("", "lea", me)),
    )])
}

/// The filter's log, as dnsmasq writes it
fn asked(host: &Host, names: &[&str]) {
    let log: String = names
        .iter()
        .map(|name| format!("Dec 17 16:00:01 dnsmasq[12]: query[A] {name} from 127.0.0.1\n"))
        .collect();
    host.write(&format!("/run/sterenn/parental-dns/{}.log", me()), &log);
}

fn told(host: &Host) -> Vec<String> {
    for _ in 0..200 {
        let calls: Vec<String> = host
            .calls()
            .into_iter()
            .filter(|call| call.starts_with("timeout "))
            .collect();
        if !calls.is_empty() {
            return calls;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    Vec::new()
}

/// "Only allowed sites": a site refused is told to the child, who can ask
/// for it, and kept a day for the parents
#[test]
fn keeps_and_tells_the_sites_refused() {
    let host = family("filter-refused");
    let rules = Rules {
        only_allowed: true,
        allowed_sites: BTreeSet::from(["school.example".to_owned()]),
        ..Rules::default()
    };
    let mut applied = Applied::default();
    applied.web_filter(filtered(&rules), &now());
    let me = me();
    let conf = std::fs::read_to_string(host.path(&format!("/run/sterenn/parental-dns/{me}.conf")))
        .unwrap();
    assert!(conf.contains("school.example"));
    assert!(host.calls().contains(&format!(
        "systemctl restart sterenn-family-dns@{me}.service"
    )));
    asked(&host, &["games.example"]);
    applied.web_filter(filtered(&rules), &now());
    let refused =
        std::fs::read_to_string(host.path("/var/lib/sterenn/parental-controls/lea.refused"))
            .unwrap();
    assert!(refused.contains("games.example"));
    let blocked =
        std::fs::read_to_string(host.path("/var/lib/sterenn/parental-controls/lea.blocked"))
            .unwrap();
    assert!(blocked.contains("games.example"));
    assert_eq!(told(&host).len(), 1);
    // The log was read to its end: emptied. A name asked with an allowed
    // site is a part of its page: not told
    let log = host.path(&format!("/run/sterenn/parental-dns/{me}.log"));
    assert_eq!(std::fs::metadata(log).unwrap().len(), 0);
    asked(&host, &["school.example", "ads.example"]);
    applied.web_filter(filtered(&rules), &now());
    std::thread::sleep(std::time::Duration::from_millis(100));
    assert_eq!(told(&host).len(), 1);
}

/// The filter and the requests work side by side: while a request of the
/// child is written, a site refused is told, kept for the parents, and can
/// be asked for
#[test]
fn a_site_is_refused_while_a_request_is_written() {
    let host = family("filter-request");
    let rules = Rules {
        only_allowed: true,
        ..Rules::default()
    };
    let mut applied = Applied::default();
    applied.web_filter(filtered(&rules), &now());
    let lock = host.path("/run/sterenn/parental-requests-lea.lock");
    let long = std::time::Duration::from_secs(5);
    let held = alone::hold(&lock, long).unwrap();
    asked(&host, &["games.example"]);
    let (ended, end) = std::sync::mpsc::channel();
    let holder = std::thread::spawn(move || {
        let in_time = end.recv_timeout(long).is_ok();
        drop(held);
        in_time
    });
    applied.web_filter(filtered(&rules), &now());
    let _ = ended.send(());
    assert!(holder.join().unwrap(), "the filter's turn ends");
    assert_eq!(told(&host).len(), 1);
    let kept = std::fs::read_to_string(host.path("/var/lib/sterenn/parental-controls/lea.refused"));
    assert!(kept.unwrap().contains("games.example"));
    let item = sterenn_core::parental_requests::Item::new("site", "games.example").unwrap();
    let blocked = sterenn_core::parental_requests::load_blocked("lea");
    assert!(sterenn_core::parental_requests::askable(
        &blocked,
        &item,
        now().unix as u64
    ));
}

/// A site of the parents' block list: the child is told, nothing is kept
#[test]
fn tells_the_sites_blocked() {
    let host = family("filter-blocked");
    let rules = Rules {
        blocked_sites: BTreeSet::from(["games.example".to_owned()]),
        ..Rules::default()
    };
    host.write("/var/lib/sterenn/parental-controls/lea.refused", "[]");
    let mut applied = Applied::default();
    applied.web_filter(filtered(&rules), &now());
    // (the sites refused with "Only allowed sites" before are forgotten)
    assert!(!host.exists("/var/lib/sterenn/parental-controls/lea.refused"));
    asked(&host, &["games.example"]);
    applied.web_filter(filtered(&rules), &now());
    assert_eq!(told(&host).len(), 1);
    let words = crate::tests::told(&host, 1);
    assert!(words[0].contains("games.example"), "{words:?}");
    assert!(!host.exists("/var/lib/sterenn/parental-controls/lea.refused"));
}

/// A child no longer filtered: its filter stops, its files go, and
/// systemd-resolved's socket is open to it again
#[test]
fn a_filter_no_longer_needed_goes() {
    let host = family("filter-gone");
    let me = me();
    let mut applied = Applied::default();
    applied.web_filter(filtered(&Rules::default()), &now());
    assert!(host.calls().contains(&format!(
        "setfacl -m u:{me}:--- /run/systemd/resolve/io.systemd.Resolve"
    )));
    // (no SELinux here: no type to give the options)
    assert!(!host.calls().iter().any(|call| call.starts_with("chcon")));
    applied.web_filter(Filtered::new(), &now());
    let calls = host.calls();
    assert!(calls.contains(&format!("systemctl stop sterenn-family-dns@{me}.service")));
    assert!(calls.contains(&format!(
        "setfacl -x u:{me} /run/systemd/resolve/io.systemd.Resolve"
    )));
    assert!(calls.contains(&"nft delete table inet sterenn_parental".to_owned()));
    assert!(!host.exists(&format!("/run/sterenn/parental-dns/{me}.conf")));
    // Nothing more to do the next time
    let before = host.calls().len();
    applied.web_filter(Filtered::new(), &now());
    assert_eq!(host.calls().len(), before);
}

/// A filter that does not start is started again at the next tick. One
/// whose options cannot be written is not started
#[test]
fn starts_a_filter_again_until_it_runs() {
    let host = family("filter-again");
    let me = me();
    let restart = format!("systemctl restart sterenn-family-dns@{me}.service");
    let restarts = |host: &Host| host.calls().iter().filter(|call| **call == restart).count();
    host.program("systemctl", "[ \"$1\" = restart ] && exit 1\nexit 0");
    let mut applied = Applied::default();
    applied.web_filter(filtered(&Rules::default()), &now());
    applied.web_filter(filtered(&Rules::default()), &now());
    assert_eq!(restarts(&host), 2);
    // Running, but stopped since: started again
    host.program("systemctl", "[ \"$1\" = is-active ] && exit 3\nexit 0");
    applied.web_filter(filtered(&Rules::default()), &now());
    applied.web_filter(filtered(&Rules::default()), &now());
    assert_eq!(restarts(&host), 4);
    // SELinux: the options get dnsmasq's type
    host.write("/sys/fs/selinux/enforce", "1");
    let conf = host.path(&format!("/run/sterenn/parental-dns/{me}.conf"));
    let other = Rules {
        block_social: true,
        ..Rules::default()
    };
    applied.web_filter(filtered(&other), &now());
    assert!(
        host.calls()
            .contains(&format!("chcon -t dnsmasq_var_run_t {}", conf.display()))
    );
    // A folder where the options go
    std::fs::remove_file(&conf).unwrap();
    std::fs::create_dir_all(host.path(&format!("/run/sterenn/parental-dns/{me}.tmp/x"))).unwrap();
    applied.web_filter(filtered(&Rules::default()), &now());
    assert_eq!(restarts(&host), 5);
}

/// A long log is read a piece at a time and kept until it is read to its
/// end, unless it grew past its limit
#[test]
fn reads_a_long_log_in_pieces() {
    use std::io::Write;
    let path = std::env::temp_dir().join(format!("sterenn-filter-long-{}", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .append(true)
        .create(true)
        .open(&path)
        .unwrap();
    let length = |path: &Path| std::fs::metadata(path).unwrap().len();
    // 124 bytes a line, 310,000 in all
    let line = format!("query[A] {}.org from 10.0.0.1\n", "a".repeat(96));
    file.write_all(line.repeat(2500).as_bytes()).unwrap();
    let (first, offset) = read_log(&mut file, 0);
    assert!(first.len() > 250_000 && first.len() <= 262_144);
    assert_eq!(offset, first.len() as u64);
    assert_eq!(length(&path), 310_000);
    let (rest, offset) = read_log(&mut file, offset);
    assert_eq!(first.len() + rest.len(), 310_000);
    assert_eq!((offset, length(&path)), (0, 0));
    // Where it was left at its end: nothing new, emptied
    file.write_all(line.as_bytes()).unwrap();
    assert_eq!(read_log(&mut file, 124), (Vec::new(), 0));
    assert_eq!(length(&path), 0);
    // Past its limit, emptied before it is read to its end
    file.write_all(line.repeat(9000).as_bytes()).unwrap();
    let (_, offset) = read_log(&mut file, 1_048_576 - 1_000);
    assert_eq!((offset, length(&path)), (0, 0));
    let _ = std::fs::remove_file(&path);
}

/// Two sites refused at the same time: the child is told of each, one after
/// the other, and once a day
#[test]
fn each_site_refused_is_told_in_its_turn() {
    let asked = ["roblox.com".to_owned(), "youtube.com".to_owned()];
    let mut told = Told::default();
    let roblox = Some("roblox.com".to_owned());
    assert_eq!(told.next(&asked, 100_000), roblox);
    // The other one is told next, though nobody asks for it again
    assert_eq!(told.next(&[], 100_015).as_deref(), Some("youtube.com"));
    assert_eq!(told.next(&asked, 100_030), None);
    assert_eq!(
        told.next(&asked, 100_000 + parental_sites::ATTEMPTS_FOR),
        roblox
    );
    // Not a minute later, nor once the rules changed
    assert_eq!(
        told.next(&[], 100_000 + parental_sites::ATTEMPTS_FOR + WAITS_FOR),
        None
    );
    told = Told::default();
    assert_eq!(told.next(&asked, 100_000), roblox);
    told.forget_waiting();
    assert_eq!(told.next(&[], 100_015), None);
}

/// The first one looked up by a program, the second one opened by the child:
/// both can be asked for
#[test]
fn a_site_is_told_after_another_one() {
    let host = family("filter-two-sites");
    let rules = Rules {
        only_allowed: true,
        ..Rules::default()
    };
    let mut applied = Applied::default();
    applied.web_filter(filtered(&rules), &now());
    asked(&host, &["mirror.example", "games.example"]);
    applied.web_filter(filtered(&rules), &now());
    applied.web_filter(filtered(&rules), &now());
    let blocked = sterenn_core::parental_requests::load_blocked("lea");
    for site in ["mirror.example", "games.example"] {
        let item = sterenn_core::parental_requests::Item::new("site", site).unwrap();
        let unix = now().unix as u64;
        assert!(sterenn_core::parental_requests::askable(
            &blocked, &item, unix
        ));
    }
}
